//! Guided bulk and single-cell RNA-seq against real R kernels, with
//! locally generated inputs and optional read-only PBMC3k and Kang inputs.
//! Reports render when Quarto is available. Single-cell GO uses local
//! annotations or a saved GMT.

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    BLOB_KEY, Call, ChipMethod, ChipSpikeIn, ChipTarget, GUIDED_RECORD, GeneIds, GuidedAnalysis,
    GuidedCheck, GuidedFigure, GuidedInputRole, GuidedInputsStatus, GuidedKind, GuidedLeftOut,
    GuidedOutcome, GuidedReportWritten, GuidedStatus, GuidedStep, GuidedStepId, QuickComparison,
    QuickCutoffs, QuickDeBatch, QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput,
    QuickDeSettings, QuickEnrichChoices, QuickEnrichMethod, QuickEnrichSettings, QuickFactor,
    QuickGeneSets, QuickPlot, QuickRequest, QuickResult, QuickSettings, QuickTableKind,
    QuickValues, ScClusterName, ScClusterSettings, ScCompareSettings, ScCutoffs, ScEnrichMethod,
    ScPathwaysSettings, ScSample, SessionInfo, StepRunStart, TrustedFolder, skips,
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
    /// The site library in place of R's own, when a test must not read
    /// the packages installed there (Homebrew's holds Juanjose's own).
    site_libs: Option<std::ffi::OsString>,
    quarto: Option<PathBuf>,
}

#[tokio::test]
async fn a_named_guide_figure_reports_missing_packages_as_a_problem() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "a missing Guide figure package").await else {
        return;
    };
    let code = r#"
environment(sandhill_quick)$requireNamespace <- function(package, ...)
  !package %in% c("ggsci", "PubOmixR")
result <- sandhill_quick(list(action = "plot", plot = "library_sizes",
                             figure_label = "Library sizes", settings = list(groups = c("A", "B"))))
stopifnot(identical(result$problem$missing_packages, I("ggsci")),
          identical(result$problem$message, "Library sizes was not drawn. Missing R packages: ggsci."),
          is.null(result$figures))
"#;
    r.passes(dir.path(), code).await;
}

/// A figure with nothing past the cutoffs (Q1228, Q1231) comes back as a
/// result, not a problem, so its step finishes; any other skipped figure
/// is still a problem, and the report says either as a sentence.
#[tokio::test]
async fn a_figure_with_nothing_changed_is_a_result_not_a_problem() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "a figure with nothing changed").await else {
        return;
    };
    let code = r#"
env <- environment(sandhill_quick)
env$run_request <- function(request, template) {
  if (identical(request$plot, "results_heatmap")) env$nothing_changed("Heatmap skipped because no genes pass the cutoffs with a direction.")
  env$skip_figure("PCA skipped because it needs at least two genes and some variation across samples.")
}
none <- sandhill_quick(list(action = "plot", plot = "results_heatmap", figure_label = "Heatmap"))
stopifnot(is.null(none$problem), isTRUE(none$facts$nothing_changed),
          identical(none$sentence, "Heatmap skipped because no genes pass the cutoffs with a direction."))
other <- sandhill_quick(list(action = "plot", plot = "pca", figure_label = "PCA"))
stopifnot(identical(other$problem$message,
                    "PCA was not drawn. PCA skipped because it needs at least two genes and some variation across samples."))
said <- sandhill_quick(list(action = "plot", plot = "results_heatmap", figure_label = "Heatmap", report = TRUE))
stopifnot(is.null(said$problem), grepl("no genes pass the cutoffs", said$sentence))
"#;
    r.passes(dir.path(), code).await;
}

/// CUT&RUN's and CUT&Tag's spike-in normalising (Q1218): each sample's E.
/// coli read pairs from the hand-over's second column, refused with a way
/// out when the run counted none or a sample has none.
#[tokio::test]
async fn find_changed_regions_normalises_by_the_spike_in_reads() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "the spike-in's library sizes").await else {
        return;
    };
    let sizes = dir.path().join("library_sizes.tsv");
    let bare = dir.path().join("bare.tsv");
    fs::write(
        &sizes,
        "sample\tusable_fragments\tspike_in_reads\nDHT_rep1\t5000000\t1200\nEtOH_rep1\t6000000\t3400\nDHT_rep2\t5500000\t0\n",
    )
    .unwrap();
    fs::write(&bare, "sample\tusable_fragments\nDHT_rep1\t5000000\n").unwrap();
    let code = format!(
        r#"
spike <- environment(sandhill_quick)$spike_libraries
said <- function(expr) tryCatch({{ expr; "" }}, error = function(e) conditionMessage(e))
got <- spike(list(library_sizes = "{sizes}"), c("EtOH_rep1", "DHT_rep1"))
stopifnot(identical(unname(got), c(3400, 1200)), identical(names(got), c("EtOH_rep1", "DHT_rep1")))
stopifnot(grepl("DHT_rep2 has no E. coli spike-in reads", said(spike(list(library_sizes = "{sizes}"), c("DHT_rep1", "DHT_rep2")))))
stopifnot(grepl("counted no E. coli spike-in reads", said(spike(list(library_sizes = "{bare}"), c("DHT_rep1")))))
"#,
        sizes = sizes.display(),
        bare = bare.display()
    );
    r.passes(dir.path(), &code).await;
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
            Ok(output) => panic!(
                "{test}: {} failed to start R: {}",
                rscript.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                skips::test(skips::r());
                return None;
            }
            Err(error) => panic!("{test}: cannot run {}: {error}", rscript.display()),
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
            site_libs: None,
            quarto: sandhill_daemon::preview::find_quarto(
                &sandhill_daemon::kernelspecs::Search::from_env(),
            ),
        })
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = isolated_command(program, &self.home);
        command.env("R_LIBS_USER", &self.user_libs);
        if let Some(site) = &self.site_libs {
            command.env("R_LIBS_SITE", site);
        }
        // Keep the caller's R_LIBS, including any temporary test library.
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

    /// Runs `code` after the Guide's own. R reads that with `source`, in one
    /// go: the script that `Rscript` itself is given it reads line by line,
    /// which takes a minute for the Guide's.
    async fn passes(&self, folder: &Path, code: &str) {
        fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
        fs::write(
            folder.join("check.R"),
            format!("source(\"quick.R\")\n{code}"),
        )
        .unwrap();
        let mut script = self.script();
        script.current_dir(folder).arg("check.R");
        let output = script.output().await.unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{said}");
    }

    /// Which of these R lacks. They are looked for, not loaded, which takes
    /// seconds: one that is there but broken fails the test that uses it.
    async fn missing(&self, packages: &[&str]) -> Vec<String> {
        let names: Vec<String> = packages.iter().map(|p| format!("'{p}'")).collect();
        let script = format!(
            "cat(Filter(function(p) !nzchar(system.file(package = p)) || (p == 'PubOmixR' && packageVersion(p) < '0.2.0'), c({})), sep = '\\n')",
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
            .envs(common::daemon_env(self.home.parent().unwrap(), false))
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
        .env("R_USER_CACHE_DIR", home.join("r-cache"))
        .env("R_ENVIRON_USER", "/dev/null")
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"));
    command
}

pub(crate) fn rscript() -> PathBuf {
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
        skips::part(test, skips::r_packages(missing.join(", ")));
        return false;
    }
    let found = quarto_found(r).await;
    if !found {
        skips::part(test, skips::program("Quarto"));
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

/// The Bulk Guides' report from what the steps saved
/// (`docs/design/report-slides-plan.md`): report.qmd runs nothing heavy,
/// the slides' source and the scripts sit beside it, and once rendered the
/// deck holds one slide per heading of its source, in order, with every
/// figure's picture.
fn assert_report_files(project: &Path, written: &GuidedReportWritten, rendered: bool) {
    use std::io::Read as _;

    let report = fs::read_to_string(project.join(&written.file)).unwrap();
    assert!(report.contains("Code (not run here)"), "{report}");
    for chunk in report.split("```{r}").skip(1) {
        let chunk = chunk.split("```").next().unwrap();
        assert!(
            chunk.contains("#| eval: false") || chunk.contains("knitr::kable("),
            "only the tables' first rows run:\n{chunk}"
        );
    }
    let slides_source = written.file.replace(".qmd", "-slides.qmd");
    let slides = fs::read_to_string(project.join(&slides_source)).unwrap();
    assert!(slides.contains("format:\n  pptx:"), "{slides}");
    assert!(!slides.contains("```{"), "the slides run no code");
    for file in [
        "methods.txt",
        "scripts/sandhill-figures.R",
        "scripts/00-whole-analysis.R",
        "scripts/README.txt",
    ] {
        assert!(project.join(file).is_file(), "{file} beside the report");
    }
    let whole = fs::read_to_string(project.join("scripts/00-whole-analysis.R")).unwrap();
    assert!(whole.contains("results-again"), "{whole}");
    let mut pictures = Vec::new();
    let mut titles = Vec::new();
    for line in slides.lines() {
        if let Some(title) = line.strip_prefix("## ").or_else(|| line.strip_prefix("# ")) {
            titles.push(title.replace('\\', ""));
        }
        if let Some(rest) = line.strip_prefix("![") {
            let (caption, file) = rest.split_once("](").unwrap();
            let file = file.trim_end_matches(')');
            assert_png(project, file);
            pictures.push(file.to_owned());
            if let Some(script) = caption
                .split(" · ")
                .find(|part| part.starts_with("scripts/"))
            {
                let script = script.replace('\\', "");
                let text = fs::read_to_string(project.join(&script))
                    .unwrap_or_else(|err| panic!("{script}: {err}"));
                assert!(text.contains("source(\"scripts/"), "{text}");
            }
        }
    }
    assert!(!pictures.is_empty(), "{slides}");
    assert!(
        titles.iter().any(|t| t.starts_with("Methods")),
        "{titles:?}"
    );
    assert!(titles.iter().any(|t| t == "References"), "{titles:?}");
    if let Some(quality) = titles.iter().position(|t| t == "Quality") {
        assert!(quality > 0, "results come before quality: {titles:?}");
    }
    if !rendered {
        return;
    }
    assert_eq!(written.rendered.as_deref(), Some("report.html"));
    assert_eq!(written.slides.as_deref(), Some("report-slides.pptx"));
    assert_eq!(written.note, None);
    let file = fs::File::open(project.join("report-slides.pptx")).unwrap();
    let mut deck = zip::ZipArchive::new(file).unwrap();
    fn read(deck: &mut zip::ZipArchive<fs::File>, name: &str) -> String {
        let mut text = String::new();
        deck.by_name(name)
            .unwrap_or_else(|err| panic!("{name}: {err}"))
            .read_to_string(&mut text)
            .unwrap();
        text
    }
    assert!(
        read(&mut deck, "ppt/presentation.xml").contains("type=\"screen16x9\""),
        "16:9 slides"
    );
    let count = (1..)
        .take_while(|n| deck.by_name(&format!("ppt/slides/slide{n}.xml")).is_ok())
        .count();
    assert_eq!(
        count,
        1 + titles.len(),
        "the title slide, then one per heading"
    );
    let first_text = |xml: &str| {
        xml.split("<a:t>")
            .nth(1)
            .and_then(|rest| rest.split("</a:t>").next())
            .unwrap_or_default()
            .replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
    };
    for (at, title) in titles.iter().enumerate() {
        let slide = read(&mut deck, &format!("ppt/slides/slide{}.xml", at + 2));
        assert_eq!(&first_text(&slide), title, "slide {}", at + 2);
    }
    let media = deck
        .file_names()
        .filter(|name| {
            name.as_ref()
                .is_ok_and(|name| name.starts_with("ppt/media/"))
        })
        .count();
    assert_eq!(media, pictures.len(), "every figure slide has its picture");
}

fn assert_png(project: &Path, file: &str) {
    use std::io::Read as _;

    // Motifs against the genome is shorter for fewer motifs, 4 inches at least.
    let height = if file.contains("motifs-genome-") {
        800
    } else {
        1200
    };

    let mut header = [0; 24];
    fs::File::open(project.join(file))
        .unwrap_or_else(|err| panic!("{file}: {err}"))
        .read_exact(&mut header)
        .unwrap();
    assert_eq!(&header[..8], b"\x89PNG\r\n\x1a\n", "{file}");
    assert_eq!(&header[12..16], b"IHDR", "{file}");
    assert!(
        u32::from_be_bytes(header[16..20].try_into().unwrap()) >= 1600,
        "{file}"
    );
    assert!(
        u32::from_be_bytes(header[20..24].try_into().unwrap()) >= height,
        "{file}"
    );
}

#[tokio::test]
async fn a_guided_analysis_checks_quality_finds_pathways_and_writes_its_report() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "the guided bulk analysis").await else {
        return;
    };
    let base = r.missing(&["IRkernel", "jsonlite"]).await;
    if !base.is_empty() {
        skips::test(skips::r_packages(base.join(", ")));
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
        skips::part("the figures", skips::r_packages(plot_packages.join(", ")));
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

    // Made beside the count table, with links to the inputs, and trusted
    // alone.
    let folder: String = client
        .call(Call::GuidedCreate {
            language: Default::default(),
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
    for file in ["counts.csv", "samples.csv"] {
        assert_eq!(
            fs::read_link(project.join("data").join(file)).unwrap(),
            canonical(&downloads.join(file))
        );
    }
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
            language: Default::default(),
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

    // Move the original before R reads it; Locate must restore the same
    // data without making R or the later report use a different path.
    let original = canonical(&downloads.join("counts.csv"));
    let moved = downloads.join("renamed counts.csv");
    fs::rename(&original, &moved).unwrap();
    let inputs: GuidedInputsStatus = client
        .call(Call::GuidedInputs {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert!(inputs.linked);
    let [missing] = inputs.missing.as_slice() else {
        panic!("expected one missing input, got {inputs:?}");
    };
    assert_eq!(
        missing.message(),
        format!("The count table isn't at {} any more.", original.display())
    );
    let locate = |replacement: &Path| {
        client.call::<GuidedInputsStatus>(Call::GuidedLocate {
            project: folder.clone(),
            file: missing.file.clone(),
            replacement: replacement.to_string_lossy().into_owned(),
        })
    };
    let wrong = locate(&downloads.join("samples.csv")).await.unwrap_err();
    assert!(
        wrong
            .to_string()
            .contains("This isn't the same file the analysis started with."),
        "{wrong:#}"
    );
    assert_eq!(
        fs::read_link(project.join("data/counts.csv")).unwrap(),
        original
    );
    let restored = locate(&moved).await.unwrap();
    assert!(restored.linked && restored.missing.is_empty());
    assert_eq!(
        fs::read_link(project.join("data/counts.csv")).unwrap(),
        canonical(&moved)
    );

    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let run_for = |guided_step, request: QuickRequest| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request,
            guided_step,
        })
    };
    let run = |request| run_for(None, request);
    // Experiment design comes first, skipped: made from a count table.
    let step = |id: GuidedStepId| {
        1 + GuidedKind::BulkRnaseq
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
    let symbol_packages = r.missing(&["AnnotationDbi", "org.Hs.eg.db"]).await;
    if symbol_packages.is_empty() {
        let symbols = QuickRequest::Symbols {
            table: "counts".into(),
            column: "gene".into(),
            ids: GeneIds::Ensembl,
            organism: "human".into(),
            output: None,
        };
        let added = run(symbols.clone()).await.unwrap();
        assert_eq!(added.facts["column"], "gene_symbol");
        assert!(added.facts["mapped"].as_u64().unwrap() > 0);
        let table = client
            .table_rows(&session.id, &["counts".into()], 0, Some(1), &[], &[], "")
            .await
            .unwrap();
        assert_eq!(table.columns[0].name, "gene_symbol");
        assert_eq!(table.columns[1].name, "gene");
        assert!(
            table.columns[2..]
                .iter()
                .map(|column| &column.name)
                .eq(&samples)
        );
        samples_step.requests.push(symbols);
    } else {
        skips::part(
            "Add Gene Symbols",
            skips::r_packages(symbol_packages.join(", ")),
        );
    }
    samples_step.sentence = Some("6 samples: 3 control and 3 treated.".into());

    // Quality check: save its plots, a small library and a sample like the other group.
    let settings = QuickSettings {
        samples: samples.clone(),
        values: Some(QuickValues::Counts),
        groups: groups.clone(),
        group_levels: vec!["control".into(), "treated".into()],
        group_name: Some("group".into()),
        ..QuickSettings::default()
    };
    let mut quality_requests = Vec::new();
    let mut quality_figures = Vec::new();
    if plots {
        for (plot, file) in [
            (
                QuickPlot::LibrarySizes,
                "results/figures/quality-check-library-sizes.png",
            ),
            (
                QuickPlot::CountDistribution,
                "results/figures/quality-check-count-distribution.png",
            ),
            (QuickPlot::Pca, "results/figures/quality-check-pca.png"),
            (
                QuickPlot::Correlation,
                "results/figures/quality-check-sample-correlation.png",
            ),
        ] {
            let request = QuickRequest::Plot {
                plot,
                table: "counts".into(),
                settings: Box::new(settings.clone()),
                output: None,
            };
            let result = run_for(Some(GuidedStepId::Quality), request.clone())
                .await
                .unwrap();
            let [figure] = result.figures.as_slice() else {
                panic!(
                    "expected one saved figure for {plot:?}: {:?}",
                    result.figures
                );
            };
            assert_eq!(figure.file, file);
            assert_eq!(figure.plot, Some(plot));
            assert_eq!(figure.table.as_deref(), Some("counts"));
            assert_png(project, file);
            let plot_run = result
                .plot_run
                .as_deref()
                .expect("the figure's journal run");
            let history: sandhill_proto::SessionPlots = client
                .call(Call::SessionPlots {
                    session: session.id.clone(),
                    limit: Some(12),
                })
                .await
                .unwrap();
            assert_eq!(
                history.plots.iter().filter(|p| p.run == plot_run).count(),
                1,
                "{plot:?} must match its own plot in the session's history"
            );
            if plot == QuickPlot::CountDistribution {
                assert_eq!(figure.label, "Count distribution");
                assert_eq!(result.facts["genes"], Value::from(1580));
                assert_eq!(result.facts["samples"], Value::from(6));
                assert!(
                    result
                        .sentence
                        .as_deref()
                        .unwrap()
                        .contains("log2(raw count + 1)")
                );
            }
            if plot == QuickPlot::LibrarySizes {
                fs::write(project.join(file), b"old figure").unwrap();
                let rerun = run_for(Some(GuidedStepId::Quality), request.clone())
                    .await
                    .unwrap();
                assert_eq!(rerun.figures, result.figures);
                assert_ne!(rerun.plot_run, result.plot_run);
                assert_png(project, file);
            }
            quality_figures.extend(result.figures);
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
    quality_step.set_figures(quality_figures);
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
        skips::part(
            "changed genes and pathways",
            skips::r_packages(de_packages.join(", ")),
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
                chip: false,
                fragments: false,
                method: QuickDeMethod::Deseq2,
                design: QuickDeDesign {
                    formula: "~ group".into(),
                    factors: vec![factor.clone()],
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
                samples: kept.clone(),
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
                library_sizes: None,
                normalise: None,
                annotation_file: None,
            }),
        };
        let found = run(differential.clone()).await.unwrap();
        let methods = found.differential[0].info.methods.clone();
        let mut changed_requests = vec![differential];
        let mut changed_figures = Vec::new();
        if plots {
            for (plot, name) in [
                (QuickPlot::Volcano, "volcano"),
                (QuickPlot::Ma, "ma"),
                (QuickPlot::ResultsHeatmap, "heatmap"),
            ] {
                let request = QuickRequest::Plot {
                    plot,
                    table: "treated_vs_control".into(),
                    settings: Box::new(QuickSettings {
                        gene: Some("gene".into()),
                        fc: Some("log2FoldChange".into()),
                        padj: Some("padj".into()),
                        mean: Some("baseMean".into()),
                        expression_table: Some("normalized".into()),
                        samples: kept.clone(),
                        values: Some(QuickValues::Logged),
                        groups: factor.assignments.clone(),
                        group_levels: factor.levels.clone(),
                        group_name: Some(factor.name.clone()),
                        comparison: Some(QuickComparison {
                            higher: "treated".into(),
                            lower: "control".into(),
                        }),
                        // This comparison carries Ensembl IDs only. Draw
                        // those IDs so the heatmap can show all 80 hits.
                        figure: (plot == QuickPlot::ResultsHeatmap).then(|| {
                            sandhill_proto::QuickFigure {
                                only_named_genes: Some(false),
                                ..Default::default()
                            }
                        }),
                        ..QuickSettings::default()
                    }),
                    output: None,
                };
                let drawn = run_for(Some(GuidedStepId::Changed), request.clone())
                    .await
                    .unwrap();
                let [figure] = drawn.figures.as_slice() else {
                    panic!(
                        "expected one saved figure for {plot:?}: {:?}",
                        drawn.figures
                    );
                };
                assert_eq!(
                    figure.file,
                    format!("results/figures/find-changed-genes-{name}-treated-vs-control.png")
                );
                assert_eq!(figure.plot, Some(plot));
                assert_eq!(figure.table.as_deref(), Some("treated_vs_control"));
                assert_png(project, &figure.file);
                if plot == QuickPlot::ResultsHeatmap {
                    assert_eq!(drawn.facts["samples"], 5);
                    assert_eq!(drawn.facts["up"], 40);
                    assert_eq!(drawn.facts["down"], 40);
                    assert_eq!(drawn.facts["genes"], 80);
                }
                changed_figures.extend(drawn.figures);
                changed_requests.push(request);
            }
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
        changed_step.set_figures(changed_figures);
        changed = true;

        if !pathway_packages.is_empty() {
            skips::part("pathways", skips::r_packages(pathway_packages.join(", ")));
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
                        regions: None,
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
                &format!(
                    "PubOmixR {}",
                    String::from_utf8(
                        r.script()
                            .args(["-e", "cat(as.character(packageVersion('PubOmixR')))"])
                            .output()
                            .await
                            .unwrap()
                            .stdout
                    )
                    .unwrap()
                ),
            ] {
                assert!(methods.contains(said), "{said}: {methods}");
            }
            let sentence = enriched.sentence.unwrap();
            assert!(sentence.contains("for the genes higher and "), "{sentence}");
            assert!(sentence.ends_with(" genes tested."), "{sentence}");
            let steps_r = std::fs::read_to_string(project.join("steps.R")).unwrap();
            assert!(steps_r.contains(r#""action":"enrich""#), "{steps_r}");

            let mut pathway_requests = vec![load_results, ora];
            let mut pathway_figures = Vec::new();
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
                for (plot, name) in [
                    (QuickPlot::EnrichmentDot, "dot"),
                    (QuickPlot::EnrichmentBar, "bar"),
                ] {
                    let drawn = plot_of(plot, "go");
                    let result = run_for(Some(GuidedStepId::Pathways), drawn.clone())
                        .await
                        .unwrap();
                    assert_eq!(result.sentence, None);
                    assert_eq!(result.figures.len(), 1);
                    let file = &result.figures[0].file;
                    assert_eq!(
                        file,
                        &format!("results/figures/pathways-{name}-treated-vs-control.png")
                    );
                    assert_png(project, file);
                    pathway_figures.extend(result.figures);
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
                for (plot, name) in [
                    (QuickPlot::GseaVolcano, "gsea-volcano"),
                    (QuickPlot::GseaRidge, "gsea-ridge"),
                    (QuickPlot::GseaBar, "gsea-bar"),
                ] {
                    let drawn = plot_of(plot, "gsea");
                    let result = run_for(Some(GuidedStepId::Pathways), drawn.clone())
                        .await
                        .unwrap();
                    assert_eq!(result.figures.len(), 1);
                    let file = &result.figures[0].file;
                    assert_eq!(
                        file,
                        &format!("results/figures/pathways-{name}-treated-vs-control.png")
                    );
                    assert_png(project, file);
                    pathway_figures.extend(result.figures);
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
            pathways_step.set_figures(pathway_figures);
            pathways = true;
        }
    }

    client
        .call::<Value>(Call::GuidedSave {
            project: folder.clone(),
            analysis: Box::new(analysis.clone()),
        })
        .await
        .unwrap();
    // The agent's guide_state says each step as the record has it: its
    // sentence, its checks and its figures, and never a table's rows
    // (`docs/design/ai-guide-plan.md`, Q1318).
    let saved: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    // On a connection of its own, as the tools have: on an agent's the report
    // below would be refused.
    let agent = Client::connect_unix(&dir.path().join("s/sandhilld.sock"))
        .await
        .unwrap();
    for step in &saved.steps {
        let state: Value = agent
            .call(Call::GuideAgent {
                project: folder.clone(),
                tool: sandhill_proto::GuideAgentTool::State,
                params: serde_json::json!({"step": step.id}),
                agent: None,
                conversation: None,
            })
            .await
            .unwrap();
        let said = &state["step"];
        assert_eq!(said["step"], serde_json::json!(step.id));
        assert_eq!(
            said["result"],
            serde_json::json!(step.sentence),
            "{:?}",
            step.id
        );
        let checks: Vec<&str> = said["checks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|check| check["text"].as_str())
            .collect();
        assert_eq!(
            checks,
            step.checks
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            "{:?}",
            step.id
        );
        let figures: Vec<&str> = said["figures"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|figure| figure["file"].as_str())
            .collect();
        assert_eq!(
            figures,
            step.figures
                .iter()
                .map(|f| f.file.as_str())
                .collect::<Vec<_>>(),
            "{:?}",
            step.id
        );
        // The fixture's genes are in its tables only.
        assert!(!state.to_string().contains("ENSG0000"), "{:?}", step.id);
    }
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
    let quality_section = report
        .split_once("## Quality check\n")
        .unwrap()
        .1
        .split("\n## ")
        .next()
        .unwrap();
    assert_eq!(
        quality_section.contains(r#""plot":"count_distribution""#),
        plots
    );
    assert!(report.contains("- **Warning:** trt_3 is more like the control samples"));
    assert!(report.contains("- trt_3: It looks like a control sample."));
    assert_eq!(report.contains("## Find changed genes"), changed);
    assert_eq!(
        report.contains(r#""plot":"results_heatmap""#),
        changed && plots
    );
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
    assert!(!report.contains("figure_directory"), "{report}");
    let saved: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let quality_step = &saved.steps[step(GuidedStepId::Quality)];
    assert_eq!(quality_step.figures.len(), if plots { 4 } else { 0 });
    assert_eq!(
        quality_step
            .outputs
            .iter()
            .any(|file| file == "results/figures/quality-check-count-distribution.png"),
        plots
    );
    let changed_step = &saved.steps[step(GuidedStepId::Changed)];
    assert_eq!(
        changed_step.figures.len(),
        if changed && plots { 3 } else { 0 }
    );
    if changed && plots {
        let ma = changed_step
            .figures
            .iter()
            .find(|figure| figure.plot == Some(QuickPlot::Ma))
            .expect("saved MA plot");
        let slides = fs::read_to_string(project.join("report-slides.qmd")).unwrap();
        let picture = format!("]({})", ma.file);
        assert!(
            report.contains(&picture),
            "report places the Guide's MA plot"
        );
        assert!(
            slides.contains(&picture),
            "slides place the Guide's MA plot"
        );
    }
    assert_eq!(
        changed_step
            .outputs
            .iter()
            .any(|file| file == "results/figures/find-changed-genes-heatmap-treated-vs-control.png"),
        changed && plots
    );
    for id in [
        GuidedStepId::Quality,
        GuidedStepId::Changed,
        GuidedStepId::Pathways,
    ] {
        let saved_step = &saved.steps[step(id)];
        let before = &analysis.steps[step(id)];
        assert_eq!(saved_step.figures, before.figures);
        assert_eq!(saved_step.outputs, before.outputs);
        for figure in &saved_step.figures {
            assert!(saved_step.outputs.contains(&figure.file));
        }
    }
    let report_step = &saved.steps[step(GuidedStepId::Report)];
    assert_eq!(report_step.status, GuidedStatus::Done);
    assert_eq!(report_step.outputs[0], "report.qmd");
    for beside in [
        "report-slides.qmd",
        "methods.txt",
        "scripts/00-whole-analysis.R",
    ] {
        assert!(
            report_step.outputs.iter().any(|file| file == beside),
            "{:?}",
            report_step.outputs
        );
    }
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
    assert_report_files(project, &rendered, true);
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
    let outputs = &saved.steps[step(GuidedStepId::Report)].outputs;
    for made in ["report.qmd", "report.html", "report-slides.pptx"] {
        assert!(outputs.iter().any(|file| file == made), "{outputs:?}");
    }
}

const SC_PACKAGES: &[&str] = &[
    "PubOmixR",
    "IRkernel",
    "jsonlite",
    "Matrix",
    "Seurat",
    "SeuratObject",
    "scop",
    "ggplot2",
    "geomtextpath",
    "patchwork",
    "proxyC",
    "ggsci",
];
const SC_FILTERED: &str = "results/sc_filtered.rds";
const SC_CLUSTERED: &str = "results/sc_clustered.rds";
const SC_INTEGRATED: &str = "results/sc_integrated.rds";
const SC_MARKERS: &str = "sc_markers";
const SC_MARKERS_CSV: &str = "results/sc_markers.csv";
const SC_NAMED: &str = "results/sc_named.rds";
const SC_NAMES_CSV: &str = "results/sc_cluster_names.csv";
const SC_COMPARED: &str = "results/sc_compared.rds";
const SC_PSEUDOBULK: &str = "results/pseudobulk";
const SC_SUMMARY: &str = "results/pseudobulk/summary.csv";
const SC_SHARES: &str = "results/pseudobulk/shares.csv";
const SC_PATHWAYS: &str = "results/pathways";
const SC_ABUNDANCE_WARNING: &str = "Genes changed in a cell type say what changed inside those cells. A change in how many cells there are of a type is not tested here; the shares figure only shows it.";
const SC_ONE_CONDITION: &str = "Your samples are all in one condition, so there is nothing to compare. Give each sample its condition in Your samples to compare them.";
const SC_TWO_SINGLETONS: &str = "Comparing conditions needs at least 2 samples in each condition; control has 1, treated has 1. With one sample, a difference between conditions can't be told apart from a difference between samples. The figure shows each sample's share of each cell type.";
const TENX_GZ_FILES: [&str; 3] = ["matrix.mtx.gz", "features.tsv.gz", "barcodes.tsv.gz"];
const SC_MTX: &str = "filtered_feature_bc_matrix";
const SC_FIXTURE_GMT: &str = "results/genesets/GO_BP-human-fixture.gmt";
const SC_FIXTURE_SETS: &str = concat!(
    "GO:FIXTURE1\tFixture interferon response\tISG15\tIFI6\tMX1\tOAS1\tIFIT1\tIFIT3\tRSAD2\tIFI44L\n",
    "GO:FIXTURE2\tFixture unchanged genes\tBackground152\tBackground153\tBackground154\tBackground155",
    "\tBackground156\tBackground157\tBackground158\tBackground159\tBackground160\tBackground161",
    "\tBackground162\tBackground163\n",
);

fn synthetic_sc_cutoffs() -> ScCutoffs {
    ScCutoffs {
        // This fixture gives each bad droplet a known set of fixed-cutoff
        // failures; keep the statistical limits outside those values.
        lower_mads: 1000.0,
        upper_mads: 100.0,
        max_mito: 15.0,
        doublets: false,
        min_genes: Some(60.0),
        min_counts: Some(100.0),
        ..ScCutoffs::default()
    }
}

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
populations <- rep(1:3, each = 96L)
mode <- commandArgs(trailingOnly = TRUE)[1L]
compare_genes <- c('ISG15', 'IFI6', 'MX1', 'OAS1', 'IFIT1', 'IFIT3', 'RSAD2', 'IFI44L')
if (mode == 'compare') genes[background[seq_along(compare_genes)]] <- compare_genes

counts <- function(populations, response = 0L, variation = NULL) {
  x <- matrix(0L, length(genes), length(barcodes), dimnames = list(genes, barcodes))
  # Retain gene-specific replicate variation without planting effects in
  # the background genes.
  if (mode == 'compare') {
    responding <- background[seq_along(compare_genes)]
    null_set <- setdiff(background, responding)
    baseline <- seq(2, 10, length.out = length(null_set))
    rate <- baseline * variation
  }
  for (j in seq_along(populations)) {
    group <- (populations[j] - 1L) * 24L + seq_len(24L)
    x[group, j] <- 30L + rpois(24, 4)
    if (mode == 'compare') {
      x[null_set, j] <- rpois(length(rate), rate)
      x[responding, j] <- 1L + rpois(length(responding), if (populations[j] == response) 15 else 1)
    } else {
      selected <- sample(background, sample(85:95, 1))
      x[selected, j] <- sample(1:5, length(selected), replace = TRUE)
    }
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

if (mode == 'compare') {
  samples <- c('ctrl_1', 'ctrl_2', 'rec_1', 'rec_2', 'trt_1', 'trt_2')
  conditions <- rep(c('control', 'recovery', 'treated'), each = 2L)
  variation <- replicate(2, rlnorm(length(background) - length(compare_genes), sdlog = 0.22))
  annotation <- lapply(seq_along(samples), function(i) {
    population <- populations
    # Vary composition within each condition so propeller can estimate variance.
    if (samples[i] %in% c('ctrl_2', 'rec_2')) population[c(1:4, 193:195)] <- 2L
    if (samples[i] == 'trt_1') population[97:100] <- 1L
    if (samples[i] == 'trt_2') population[193:280] <- 2L # only 8 C cells
    response <- c(control = 0L, treated = 1L, recovery = 2L)[[conditions[i]]]
    write_mtx(counts(population, response, variation[, 1L + (i - 1L) %% 2L]),
              file.path(samples[i], 'filtered_feature_bc_matrix'))
    data.frame(sample = samples[i], barcode = barcodes[seq_along(population)],
               cell_type = paste('Population', LETTERS[population]))
  })
  con <- gzfile('cells.tsv.gz', 'wt')
  write.table(do.call(rbind, annotation), con, sep = '\t', row.names = FALSE, quote = FALSE)
  close(con)
  write.csv(data.frame(sample = samples, condition = conditions), 'samples.csv', row.names = FALSE)
} else if (mode == 'hb_ribo') {
  genes[background[1:6]] <- c('HBA1', 'HBEGF', 'HBS1L', 'RPL3', 'MRPL3', 'MRPS5')
  x <- counts(populations)
  # All four sets are good cells under the other quality rules.
  x['HBA1', 1:4] <- 900
  x['RPL3', 5:8] <- 2000
  x[c('HBEGF', 'HBS1L'), 9:12] <- 500
  x[c('MRPL3', 'MRPS5'), 13:16] <- 500
  write_mtx(x, 'hb_ribo/filtered_feature_bc_matrix')
} else {
  write_mtx(counts(populations), 'batch_a/filtered_feature_bc_matrix')
  writeLines('synthetic sample A', 'batch_a/notes.txt')
  x <- counts(populations)
  write_mtx(x, 'batch_b/outs/filtered_feature_bc_matrix')
  if (mode == 'h5') write_h5(x, 'batch_b/outs/filtered_feature_bc_matrix.h5')
  writeLines('not part of the matrix', 'batch_b/outs/possorted_genome_bam.bam')
  writeLines(c('sample,condition', 'batch_a,baseline', 'batch_b,stimulated'), 'samples.csv')
}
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
        skips::test(skips::r_packages(missing.join(", ")));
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
        skips::test(skips::r_packages(format!(
            "Seurat 5 or newer (it has {installed})"
        )));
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
                language: Default::default(),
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

    async fn save(&self, analysis: GuidedAnalysis) {
        self.client
            .call::<Value>(Call::GuidedSave {
                project: self.folder.clone(),
                analysis: Box::new(analysis),
            })
            .await
            .unwrap();
    }

    async fn quick(&self, request: QuickRequest) -> Result<QuickResult, ClientError> {
        self.quick_for(None, request).await
    }

    async fn quick_for(
        &self,
        guided_step: Option<GuidedStepId>,
        request: QuickRequest,
    ) -> Result<QuickResult, ClientError> {
        self.client
            .call(Call::QuickRun {
                session: self.session.clone(),
                project: self.folder.clone(),
                request,
                guided_step,
            })
            .await
    }

    async fn run_step(
        &self,
        analysis: &mut GuidedAnalysis,
        id: GuidedStepId,
        request: QuickRequest,
        outputs: &[&str],
    ) -> QuickResult {
        let result = self
            .quick_for(Some(id), request.clone())
            .await
            .unwrap_or_else(|error| panic!("{}: {error}", id.label()));
        record_sc_step(analysis, id, request, &result, outputs);
        result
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

/// As Quarto embeds a picture in a page.
fn base64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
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
    step.set_figures(result.figures.clone());
    step.facts.clone_from(&result.facts);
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
async fn guided_single_cell_hemoglobin_and_ribosomal_filters_are_opt_in() {
    let dir = common::tempdir().unwrap();
    let Some(r) = single_cell_r(dir.path(), "the hemoglobin and ribosomal QC test").await else {
        return;
    };
    let inputs = dir.path().join("inputs");
    fs::create_dir(&inputs).unwrap();
    let fixture = dir.path().join("make-10x.R");
    fs::write(&fixture, SC_FIXTURE).unwrap();
    let made = r
        .script()
        .arg(fixture)
        .arg("hb_ribo")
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
        "Hemoglobin and ribosomal QC",
        &[inputs.join("hb_ribo/filtered_feature_bc_matrix")],
        None,
    )
    .await;
    let analysis = project.read().await;
    let input = &analysis.inputs[0];
    let name = input.sample.as_deref().unwrap();
    let cutoffs = synthetic_sc_cutoffs();
    let filtered = "results/with_hb_and_ribo.rds";
    for (output, remove_hb, max_ribo) in [(SC_FILTERED, false, None), (filtered, true, Some(50.0))]
    {
        let result = project
            .quick(QuickRequest::ScQuality {
                samples: vec![ScSample {
                    name: name.into(),
                    path: input.file.clone(),
                    condition: None,
                }],
                cutoffs: ScCutoffs {
                    remove_hb,
                    max_ribo,
                    ..cutoffs
                },
                output: output.into(),
            })
            .await
            .unwrap();
        let facts = sample_facts(&result, name);
        // Three low-gene cells also contain >5% HBA1; the reasons overlap.
        assert_eq!(facts["high_hb"], 7, "{facts}");
        assert_eq!(facts["max_hb"], 5.0, "{facts}");
        assert_eq!(facts["kept"], if remove_hb { 280 } else { 288 }, "{facts}");
        assert_eq!(
            facts["high_ribo"].as_u64(),
            remove_hb.then_some(4),
            "{facts}"
        );
        assert_eq!(facts["max_ribo"].as_f64(), max_ribo, "{facts}");
        let checks: Vec<GuidedCheck> =
            serde_json::from_value(result.facts["checks"].clone()).unwrap();
        let hb_warning = checks.iter().any(|check| {
            check.outcome == GuidedOutcome::Warning
                && check.text.contains("Consider Remove red blood cells.")
        });
        assert_eq!(hb_warning, !remove_hb, "{checks:?}");
    }
    offline_sc(&r, project.path(), r"
        suppressPackageStartupMessages(library(Seurat))
        args <- commandArgs(trailingOnly = TRUE)
        original <- readRDS(args[1L])
        filtered <- readRDS(args[2L])
        barcodes <- function(sc) sub('^.*_', '', colnames(sc))
        stopifnot(identical(setdiff(barcodes(original), barcodes(filtered)), sprintf('ACCT%04d-1', 1:8)))
        stopifnot(all(filtered$percent.hb <= 5),
                  all(filtered$percent.ribo <= 50),
                  all(filtered$hb_qc == 'Pass'), all(filtered$ribo_qc == 'Pass'))
    ", &[SC_FILTERED, filtered]).await;
}

#[tokio::test]
async fn guided_single_cell_runs_qc_clustering_markers_naming_and_report() {
    let dir = common::tempdir().unwrap();
    let Some(r) = single_cell_r(dir.path(), "the synthetic single-cell analysis").await else {
        return;
    };
    let missing = r.missing(&["ComplexHeatmap"]).await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return;
    }
    let optional = r.missing(&["hdf5r", "harmony"]).await;
    let h5 = !optional.iter().any(|p| p == "hdf5r");
    if !h5 {
        skips::part("10x H5", skips::r_packages("hdf5r"));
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
                for file in TENX_GZ_FILES {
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
        // batch_b is the .h5 sample, which carries two antibody rows.
        let antibodies = if sample.name == "batch_b" { 2 } else { 0 };
        assert_eq!(
            *sample_facts(&result, &sample.name),
            serde_json::json!({
                "sample": sample.name, "cells": 300, "genes": 240, "raw": true, "mito_genes": 5,
                "antibody_rows_set_aside": antibodies, "other_feature_rows_set_aside": 0,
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
        cutoffs: synthetic_sc_cutoffs(),
        output: SC_FILTERED.into(),
    };
    let qc = project
        .quick_for(Some(GuidedStepId::Quality), quality.clone())
        .await
        .unwrap();
    for sample in &samples {
        let facts = sample_facts(&qc, &sample.name);
        for (key, expected) in [
            ("cells", 300.0),
            ("kept", 288.0),
            ("low_genes", 6.0),
            ("low_counts", 6.0),
            ("high_mito", 6.0),
            ("high_genes", 0.0),
            ("high_counts", 0.0),
            ("low_genes_for_counts", 0.0),
            ("min_genes", 60.0),
            ("min_counts", 100.0),
            ("max_mito", 15.0),
        ] {
            assert_eq!(facts[key].as_f64(), Some(expected), "{facts}");
        }
        assert!(facts["doublets"].is_null(), "{facts}");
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
    assert_eq!(after_qc, 2, "QC violins and exclusion reasons");
    assert_eq!(
        qc.figures
            .iter()
            .map(|figure| figure.file.as_str())
            .collect::<Vec<_>>(),
        [
            "results/figures/quality-check-quality-metrics.png",
            "results/figures/quality-check-filter-outcomes.png",
        ],
    );
    for figure in &qc.figures {
        assert_png(project.path(), &figure.file);
    }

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
    let result = project
        .quick_for(Some(GuidedStepId::Clusters), cluster.clone())
        .await
        .unwrap();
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
    assert_eq!(result.figures.len(), 4);
    for figure in &result.figures {
        assert_png(project.path(), &figure.file);
    }
    record_sc_step(
        &mut analysis,
        GuidedStepId::Clusters,
        cluster,
        &result,
        &[SC_CLUSTERED],
    );
    if optional.iter().any(|p| p == "harmony") {
        skips::part("Harmony integration", skips::r_packages("harmony"));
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
    let marked = project
        .quick_for(Some(GuidedStepId::Markers), markers.clone())
        .await
        .unwrap();
    let table = marked
        .table
        .as_ref()
        .expect("marker table for the Data Explorer");
    assert_eq!(table.name, SC_MARKERS);
    assert_eq!(table.file, SC_MARKERS_CSV);
    assert!(table.rows > 0);
    assert_eq!(project.plots().await - before, 1, "marker heatmap");
    assert_eq!(marked.figures.len(), 1);
    assert_png(project.path(), &marked.figures[0].file);
    let methods = marked.facts["methods"].as_str().unwrap();
    assert!(methods.contains("Bonferroni"), "{methods}");
    // Each step's methods end by naming the matrix library and the threads
    // its run used (Juanjose, 2026-12-12, Q1277).
    for result in [&qc, &result, &marked] {
        let methods = result.facts["methods"].as_str().unwrap();
        let (_, library) = methods
            .split_once("This R session ")
            .unwrap_or_else(|| panic!("no matrix library in the methods: {methods}"));
        assert!(
            (library.starts_with("found ")
                && library.contains(" first as its matrix library, with threads "))
                || library
                    .starts_with("could not tell which matrix library it uses, with threads "),
            "{library}"
        );
        assert!(
            library.contains("threads not limited") || library.contains("threads limited by "),
            "{library}"
        );
        assert!(
            library.ends_with(").") || library.ends_with("limited."),
            "{library}"
        );
    }
    offline_sc(&r, project.path(), SC_MATRIX_LIBRARY_WORDS, &[]).await;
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
    let named = project
        .quick_for(Some(GuidedStepId::Names), name_clusters.clone())
        .await
        .unwrap();
    assert_eq!(project.plots().await - before, 1, "named UMAP");
    assert_eq!(named.figures.len(), 1);
    assert_png(project.path(), &named.figures[0].file);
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
            analysis: Box::new(analysis),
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
        "more than 15% mitochondrial; doublets not checked",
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
    assert!(
        references.contains("Single-cell and Spatial omics"),
        "{references}"
    );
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
    // The report places what the steps saved and runs no step (Juanjose,
    // 2026-12-12, Q1271): making it leaves every result file as it was.
    assert!(
        qmd.contains("code-summary: \"Code (not run here)\""),
        "{qmd}"
    );
    assert!(!qmd.contains("source(\".sandhill/quick.R\")"), "{qmd}");
    let outputs = [
        SC_FILTERED,
        SC_CLUSTERED,
        SC_MARKERS_CSV,
        SC_NAMES_CSV,
        SC_NAMED,
    ];
    let bytes = |file: &str| fs::read(project.path().join(file)).unwrap();
    let before: Vec<Vec<u8>> = outputs.iter().map(|file| bytes(file)).collect();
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
        "Code (not run here)",
    ] {
        assert!(html.contains(text), "missing rendered section {text}");
    }
    // Each figure in the page is the file its step saved, byte for byte.
    let figures: Vec<String> = project
        .read()
        .await
        .steps
        .iter()
        .flat_map(|step| step.figures.iter().map(|figure| figure.file.clone()))
        .collect();
    assert!(figures.len() >= 4, "{figures:?}");
    for file in &figures {
        assert!(
            qmd.contains(&format!("]({file})")),
            "{file} not placed:\n{qmd}"
        );
        assert!(
            html.contains(&base64(&bytes(file))),
            "{file} is not in the page as it was saved"
        );
    }
    assert_eq!(
        html.matches("data:image/png;base64").count(),
        figures.len(),
        "only the saved figures are in the page"
    );
    assert!(
        html.contains("avg_log2FC</th>"),
        "the marker table was not rendered"
    );
    assert!(
        html.contains("markers</th>"),
        "the cluster names table was not rendered"
    );
    for (file, before) in outputs.iter().zip(&before) {
        assert!(bytes(file) == *before, "making the report rewrote {file}");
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
    let Some(source) = std::env::var_os("SANDHILL_PBMC3K_MATRIX")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home).join("Documents/projects/sandhill-sample-real/data/pbmc3k/filtered_gene_bc_matrices/hg19")
            })
        })
        .filter(|source| source.is_dir())
    else {
        skips::test(skips::data("PBMC3k", "SANDHILL_PBMC3K_MATRIX"));
        return;
    };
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
    let project = ScProject::create(
        &client,
        dir.path(),
        "PBMC3k",
        std::slice::from_ref(&source),
        None,
    )
    .await;
    let mut analysis = project.read().await;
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

    let missing = r.missing(&["scDblFinder"]).await;
    if !missing.is_empty() {
        skips::part(
            "quality and clustering",
            skips::r_packages(missing.join(", ")),
        );
        return;
    }

    let request = QuickRequest::ScQuality {
        samples: samples.clone(),
        cutoffs: ScCutoffs::default(),
        output: SC_FILTERED.into(),
    };
    let quality = project.quick(request.clone()).await.unwrap();
    let qc = sample_facts(&quality, "pbmc3k");
    let kept = qc["kept"].as_u64().unwrap();
    let cells = qc["cells"].as_u64().unwrap();
    let doublets = qc["doublets"].as_u64().unwrap();
    let rate = doublets as f64 / cells as f64;
    let expected_rate = 0.01 * cells as f64 / 1000.0;
    eprintln!(
        "PBMC3k pbmc3k: kept {kept}/{cells}; {doublets} doublets ({:.2}%, scop target {:.2}%)",
        100.0 * rate,
        100.0 * expected_rate
    );
    assert_eq!(cells, 2700);
    assert!((1350..cells).contains(&kept), "{qc}");
    assert!(
        (0.5 * expected_rate..=1.75 * expected_rate).contains(&rate),
        "{qc}"
    );
    assert_eq!(qc["max_mito"], 20.0);
    let limits = offline_sc(
        &r,
        project.path(),
        r"
        args <- commandArgs(trailingOnly = TRUE)
        counts <- Seurat::Read10X(args[1L])
        filtered <- readRDS(args[2L])
        stopifnot(ncol(filtered) == as.integer(args[3L]), !is.null(filtered$db_qc),
                  all(filtered$db_qc == 'Pass'))
        limits <- function(x) {
          x <- log10(x[x > 0])
          10 ^ (median(x) + c(-2.5, 5) * mad(x))
        }
        lower_upper_genes <- limits(Matrix::colSums(counts > 0))
        lower_upper_counts <- limits(Matrix::colSums(counts))
        symbols <- read.delim(file.path(args[1L], 'genes.tsv'), header = FALSE, colClasses = 'character')[, 2L]
        globins <- symbols %in% c('HBA1', 'HBA2', 'HBB', 'HBD', 'HBE1', 'HBG1', 'HBG2', 'HBM', 'HBQ1', 'HBZ')
        cytosolic <- grepl('^RP[SL][0-9]', symbols)
        excluded_hb <- symbols %in% c('HBEGF', 'HBS1L')
        excluded_ribo <- grepl('^MRP[SL][0-9]', symbols)
        totals <- Matrix::colSums(counts)
        h <- Matrix::colSums(counts[globins, ])/totals*100
        r <- Matrix::colSums(counts[cytosolic, ])/totals*100
        at <- match(sub('^pbmc3k_', '', colnames(filtered)), colnames(counts))
        stopifnot(!anyNA(at),
                  any(Matrix::colSums(counts[excluded_hb, at]) > 0),
                  any(Matrix::colSums(counts[excluded_ribo, at]) > 0),
                  isTRUE(all.equal(unname(filtered$percent.hb), unname(h[at]))),
                  isTRUE(all.equal(unname(filtered$percent.ribo), unname(r[at]))))
        jsonlite::write_json(as.list(setNames(c(lower_upper_genes, lower_upper_counts, median(h), median(r), sum(h > 5)),
          c('min_genes', 'max_genes', 'min_counts', 'max_counts', 'median_hb', 'median_ribo', 'high_hb'))),
          stdout(), auto_unbox = TRUE, digits = NA)
        ",
        &[input.file.as_str(), SC_FILTERED, &kept.to_string()],
    )
    .await;
    let limits: Value = serde_json::from_slice(&limits).unwrap();
    for key in [
        "min_genes",
        "max_genes",
        "min_counts",
        "max_counts",
        "median_hb",
        "median_ribo",
    ] {
        let got = qc[key].as_f64().unwrap();
        let want = limits[key].as_f64().unwrap();
        assert!((got - want).abs() <= 1e-10 * want, "{key}: {got} vs {want}");
    }
    assert_eq!(qc["max_hb"], 5.0);
    assert!(qc["max_ribo"].is_null() && qc["high_ribo"].is_null());
    assert_eq!(qc["high_hb"].as_f64(), limits["high_hb"].as_f64());
    eprintln!(
        "PBMC3k QC: median hemoglobin {:.4}%, median ribosomal {:.4}%, {} cells above 5% hemoglobin",
        qc["median_hb"].as_f64().unwrap(),
        qc["median_ribo"].as_f64().unwrap(),
        qc["high_hb"]
    );
    let failed = [
        "low_genes",
        "low_counts",
        "high_genes",
        "high_counts",
        "low_genes_for_counts",
        "high_mito",
        "doublets",
    ]
    .map(|key| qc[key].as_u64().unwrap());
    assert!(failed.iter().all(|n| *n <= cells - kept), "{qc}");
    assert!(failed.iter().sum::<u64>() >= cells - kept, "{qc}");
    let checks: Vec<GuidedCheck> = serde_json::from_value(quality.facts["checks"].clone()).unwrap();
    assert!(
        checks
            .iter()
            .all(|check| !check.text.contains("Doublets weren't checked")),
        "{checks:?}"
    );
    assert!(
        quality.facts["methods"]
            .as_str()
            .unwrap()
            .contains("scDblFinder"),
        "{}",
        quality.facts
    );
    assert!(project.path().join(SC_FILTERED).is_file());
    record_sc_step(
        &mut analysis,
        GuidedStepId::Quality,
        request,
        &quality,
        &[SC_FILTERED],
    );
    project.save(analysis).await;
    let report = project.report(false).await;
    let qmd = fs::read_to_string(project.path().join(report.file)).unwrap();
    assert!(!qmd.contains("Doublets weren't checked"), "{qmd}");
    assert!(
        qmd.contains(&format!("{doublets} called as doublets")),
        "{qmd}"
    );
    assert!(qmd.contains("10.12688/f1000research.73600.2"), "{qmd}");
    assert!(
        qmd.contains("hemoglobin and cytosolic ribosomal percentages"),
        "{qmd}"
    );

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
    let ids = assert_cluster_facts(&clustered, &samples, kept);
    assert!(ids.len() > 1);
    assert_eq!(
        project.plots().await - before_cluster,
        2,
        "elbow and cluster UMAP"
    );
    assert!(project.path().join(SC_CLUSTERED).is_file());
    project
        .quick(QuickRequest::ScNames {
            input: SC_CLUSTERED.into(),
            names: ids
                .into_iter()
                .map(|id| ScClusterName {
                    cluster: id.to_string(),
                    name: "Unknown".into(),
                    markers: Vec::new(),
                })
                .collect(),
            output: SC_NAMED.into(),
        })
        .await
        .unwrap();
    assert_sc_compare_gated(&project, SC_NAMED, &samples, &[], SC_ONE_CONDITION, 0).await;
    assert_eq!(source_metadata(), before, "the 10x source was modified");
}

const SC_ANNOTATE: &str = r#"
suppressPackageStartupMessages(library(Seurat))
args <- commandArgs(trailingOnly = TRUE)
meta <- readRDS(args[1L])[[]]
annotations <- read.delim(gzfile(args[2L]), colClasses = 'character')
key <- with(annotations, paste(sample, barcode, sep = '_'))
i <- match(rownames(meta), key)
stopifnot(!anyDuplicated(key), !anyNA(i), all(meta$sample == annotations$sample[i]))
labels <- annotations$cell_type[i]
stopifnot(all(nzchar(labels[!is.na(labels)])))
votes <- table(meta$cluster, labels)
stopifnot(all(rowSums(votes) > 0))
jsonlite::write_json(lapply(seq_len(nrow(votes)), function(i) {
  list(cluster = rownames(votes)[i], name = colnames(votes)[which.max(votes[i, ])])
}), stdout(), auto_unbox = TRUE)
"#;

/// The words for each matrix library and thread setting, from the
/// function in the project's own `.sandhill/quick.R`.
const SC_MATRIX_LIBRARY_WORDS: &str = r#"
src <- readLines('.sandhill/quick.R')
from <- grep('^  sc_matrix_library <- function', src)
stopifnot(length(from) == 1L)
to <- from + which(src[from:length(src)] == '  }')[1L] - 1L
eval(parse(text = src[from:to]))
none <- c(OMP_NUM_THREADS = '', OPENBLAS_NUM_THREADS = '', VECLIB_MAXIMUM_THREADS = '', MKL_NUM_THREADS = '')
said <- function(...) sc_matrix_library(...)
stopifnot(
  identical(said('/System/Library/Frameworks/Accelerate.framework/Versions/A/Frameworks/vecLib.framework/Versions/A/libBLAS.dylib', none, 20L),
            "This R session found Apple's Accelerate first as its matrix library, with threads not limited (20 processor cores)."),
  identical(said('/opt/homebrew/Cellar/openblas/0.3.34/lib/libopenblasp-r0.3.34.dylib', replace(none, 'OMP_NUM_THREADS', '4'), 20L),
            'This R session found OpenBLAS 0.3.34 first as its matrix library, with threads limited by OMP_NUM_THREADS=4 (20 processor cores).'),
  identical(said('/usr/lib/x86_64-linux-gnu/openblas-pthread/libopenblas.so.0', replace(none, c('OMP_NUM_THREADS', 'OPENBLAS_NUM_THREADS'), c('1', '1')), 1L),
            'This R session found OpenBLAS first as its matrix library, with threads limited by OMP_NUM_THREADS=1, OPENBLAS_NUM_THREADS=1 (1 processor core).'),
  identical(said('/usr/lib/R/lib/libRblas.so', none, 8L),
            "This R session found R's own BLAS first as its matrix library, with threads not limited (8 processor cores)."),
  identical(said('/opt/intel/mkl/lib/libmkl_rt.so', none, NA_integer_),
            'This R session found Intel MKL first as its matrix library, with threads not limited.'),
  identical(said('', none, 4L),
            'This R session could not tell which matrix library it uses, with threads not limited (4 processor cores).'),
  # The session's own answer is one sentence of the same form.
  grepl('^This R session .+, with threads .+[.]$', said()))
"#;

const SC_COMPARE_SUBSETS: &str = r#"
suppressPackageStartupMessages(library(Seurat))
sc <- readRDS('results/sc_named.rds')
restrict <- function(samples, file) {
  sub <- subset(sc, cells = colnames(sc)[sc$sample %in% samples])
  # Seurat drops unused identity levels but retains them in metadata.
  sub$cluster <- droplevels(sub$cluster)
  saveRDS(sub, file)
}
restrict(c('ctrl_1', 'trt_1'), 'results/sc_singletons.rds')
restrict(c('ctrl_1', 'ctrl_2'), 'results/sc_controls.rds')
"#;

// Verify exact pseudobulk sums against the linked matrices, not the
// normalized layers used for clustering, and check BH separately.
const SC_COMPARE_VERIFY: &str = r#"
suppressPackageStartupMessages(library(Seurat))
args <- commandArgs(trailingOnly = TRUE)
annotation <- read.delim(gzfile(args[1L]), colClasses = 'character')
meta <- readRDS('results/sc_named.rds')[[]]
key <- with(annotation, paste(sample, barcode, sep = '_'))
i <- match(rownames(meta), key)
stopifnot(!anyNA(i), nrow(meta) == nrow(annotation),
          all(meta$cell_type == annotation$cell_type[i]),
          sum(meta$sample == 'trt_2' & meta$cell_type == 'Population C') == 8L)
samples <- unique(meta$sample)
raw <- setNames(lapply(samples, function(s) {
  Read10X(file.path('data', s, 'filtered_feature_bc_matrix'))
}), samples)
root <- 'results/pseudobulk'
for (type in c('Population A', 'Population B')) {
  at <- file.path(root, sub(' ', '_', type, fixed = TRUE))
  counts <- read.csv(file.path(at, 'counts.csv'), check.names = FALSE)
  sheet <- read.csv(file.path(at, 'samples.csv'), colClasses = 'character')
  condition <- c(ctrl = 'control', rec = 'recovery', trt = 'treated')
  stopifnot(identical(names(counts), c('gene', sheet$sample)),
            identical(names(sheet), c('sample', 'condition')),
            setequal(sheet$sample, samples),
            all(sheet$condition == condition[sub('_.*', '', sheet$sample)]))
  for (s in samples) {
    barcodes <- annotation$barcode[annotation$sample == s & annotation$cell_type == type]
    expected <- Matrix::rowSums(raw[[s]][, barcodes, drop = FALSE])
    stopifnot(all(names(expected)[expected > 0] %in% counts$gene),
              all(counts[[s]] == expected[counts$gene]))
  }
}
for (folder in c('Population_A', 'Population_B')) {
  for (higher in c('treated', 'recovery')) {
    de <- read.csv(file.path(root, folder, paste0('changed_', higher, '_vs_control.csv')))
    stopifnot(!anyDuplicated(de$gene),
              isTRUE(all.equal(de$padj, p.adjust(de$pvalue, method = 'BH'),
                               tolerance = 1e-10, scale = 1)))
  }
}
summary <- read.csv(file.path(root, 'summary.csv'))
stopifnot(identical(names(summary), c('cell_type', 'comparison', 'samples', 'cells',
                                     'tested', 'higher', 'lower', 'reason')),
          setequal(summary$cell_type, c('Population A', 'Population B', 'Population C')),
          nrow(summary) == 5L)
"#;

const SC_GENE_RESULTS: &str = r#"
args <- commandArgs(trailingOnly = TRUE)
de <- read.csv(args[1L], check.names = FALSE)
i <- match(args[-1L], de$gene)
stopifnot(!anyNA(i))
jsonlite::write_json(de[i, c('gene', 'log2FoldChange', 'padj')], stdout(), digits = NA)
"#;

/// The Quality check hands scDblFinder's PCA its matrix worked out once
/// (`sc_pca_once` in quick.R; docs/design/performance-plan.md, Q1264).
/// That may change no result: with it off and with it on, PBMC3k keeps
/// the same cells, with every value of their table the same to the last
/// bit, the doublet scores among them, and counts the same doublets.
#[tokio::test]
async fn guided_single_cell_quality_is_the_same_with_the_pca_worked_out_once() {
    let Some(source) = std::env::var_os("SANDHILL_PBMC3K_MATRIX")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home).join("Documents/projects/sandhill-sample-real/data/pbmc3k/filtered_gene_bc_matrices/hg19")
            })
        })
        .filter(|source| source.is_dir())
    else {
        skips::test(skips::data("PBMC3k", "SANDHILL_PBMC3K_MATRIX"));
        return;
    };
    let dir = common::tempdir().unwrap();
    let Some(r) = single_cell_r(dir.path(), "the Quality check's two ways").await else {
        return;
    };
    let missing = r.missing(&["scDblFinder", "scater", "scrapper"]).await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return;
    }
    let (_daemon, client) = r.start(dir.path()).await;
    let mut watcher = Client::connect_unix(dir.path().join("s/sandhilld.sock"))
        .await
        .unwrap();
    let mut saved = Vec::new();
    let mut counted = Vec::new();
    for (name, as_it_is) in [("as-it-is", "TRUE"), ("worked-out-once", "FALSE")] {
        let project = ScProject::create(
            &client,
            dir.path(),
            name,
            std::slice::from_ref(&source),
            None,
        )
        .await;
        let analysis = project.read().await;
        let samples = vec![ScSample {
            name: "pbmc3k".into(),
            path: analysis.inputs[0].file.clone(),
            condition: None,
        }];
        watcher.subscribe(&project.session, None).await.unwrap();
        let set = watcher
            .execute_quietly(
                &project.session,
                &format!("options(sandhill.quality.as_it_is = {as_it_is})"),
            )
            .await
            .unwrap();
        while let Some(event) = watcher.next_event().await {
            if event.run.as_deref() == Some(set.run.as_str())
                && event.msg_type == sandhill_proto::EVENT_RUN_FINISHED
            {
                break;
            }
        }
        let quality = project
            .quick(QuickRequest::ScQuality {
                samples,
                cutoffs: ScCutoffs::default(),
                output: SC_FILTERED.into(),
            })
            .await
            .unwrap();
        let facts = sample_facts(&quality, "pbmc3k");
        counted.push((
            facts["cells"].clone(),
            facts["kept"].clone(),
            facts["doublets"].clone(),
        ));
        saved.push(project.path().join(SC_FILTERED));
    }
    assert_eq!(counted[0], counted[1], "cells, kept and doublets");
    assert!(counted[0].2.as_u64().unwrap() > 0, "{counted:?}");
    let same = offline_sc(
        &r,
        dir.path(),
        r"
        args <- commandArgs(trailingOnly = TRUE)
        a <- readRDS(args[1L]); b <- readRDS(args[2L])
        stopifnot(!is.null(a$db.scDblFinder_score), identical(colnames(a), colnames(b)),
                  identical(a$db.scDblFinder_score, b$db.scDblFinder_score),
                  identical(a[[]], b[[]]))
        cat('same')
        ",
        &[saved[0].to_str().unwrap(), saved[1].to_str().unwrap()],
    )
    .await;
    assert_eq!(same, b"same");
}

async fn offline_sc(r: &TestR, cwd: &Path, script: &str, args: &[&str]) -> Vec<u8> {
    let output = r
        .script()
        .args(["-e", script])
        .args(args)
        .current_dir(cwd)
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "offline R for {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

async fn compare_r(root: &Path, test: &str) -> Option<TestR> {
    let r = single_cell_r(root, test).await?;
    let missing = r
        .missing(&["ComplexHeatmap", "DESeq2", "ggrepel", "speckle", "statmod"])
        .await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return None;
    }
    Some(r)
}

async fn annotated_sc_steps(
    r: &TestR,
    project: &ScProject<'_>,
    analysis: &mut GuidedAnalysis,
    samples: &[ScSample],
    cutoffs: ScCutoffs,
    settings: ScClusterSettings,
    annotations: &Path,
) {
    let read = project
        .run_step(
            analysis,
            GuidedStepId::Samples,
            QuickRequest::ScRead {
                samples: samples.to_vec(),
            },
            &[],
        )
        .await;
    assert!(
        samples
            .iter()
            .all(|s| sample_facts(&read, &s.name)["raw"] == true)
    );
    let quality = project
        .run_step(
            analysis,
            GuidedStepId::Quality,
            QuickRequest::ScQuality {
                samples: samples.to_vec(),
                cutoffs,
                output: SC_FILTERED.into(),
            },
            &[SC_FILTERED],
        )
        .await;
    let kept = samples
        .iter()
        .map(|s| sample_facts(&quality, &s.name)["kept"].as_u64().unwrap())
        .sum();
    let clustered = project
        .run_step(
            analysis,
            GuidedStepId::Clusters,
            QuickRequest::ScCluster {
                input: SC_FILTERED.into(),
                settings,
                output: SC_CLUSTERED.into(),
            },
            &[SC_CLUSTERED],
        )
        .await;
    let ids = assert_cluster_facts(&clustered, samples, kept);
    project
        .run_step(
            analysis,
            GuidedStepId::Markers,
            QuickRequest::ScMarkers {
                input: SC_CLUSTERED.into(),
                table: SC_MARKERS.into(),
            },
            &[SC_MARKERS_CSV],
        )
        .await;
    let json = offline_sc(
        r,
        project.path(),
        SC_ANNOTATE,
        &[SC_CLUSTERED, annotations.to_str().unwrap()],
    )
    .await;
    let names: Vec<ScClusterName> = serde_json::from_slice(&json).unwrap();
    assert!(
        names
            .iter()
            .map(|name| name.cluster.parse::<u64>().unwrap())
            .eq(ids),
        "{names:?}"
    );
    project
        .run_step(
            analysis,
            GuidedStepId::Names,
            QuickRequest::ScNames {
                input: SC_CLUSTERED.into(),
                names,
                output: SC_NAMED.into(),
            },
            &[SC_NAMES_CSV, SC_NAMED],
        )
        .await;
}

fn sc_compare(
    input: &str,
    directory: &str,
    output: &str,
    samples: &[ScSample],
    conditions: &[&str],
) -> QuickRequest {
    QuickRequest::ScCompare {
        input: input.into(),
        directory: directory.into(),
        samples: samples.to_vec(),
        conditions: conditions.iter().map(|s| (*s).into()).collect(),
        settings: ScCompareSettings::default(),
        output: output.into(),
    }
}

async fn assert_sc_compare_gated(
    project: &ScProject<'_>,
    input: &str,
    samples: &[ScSample],
    conditions: &[&str],
    message: &str,
    figures: usize,
) {
    let steps_r = project.path().join("steps.R");
    let recorded = fs::read(&steps_r).unwrap();
    let before = project.plots().await;
    let result = project
        .quick(sc_compare(
            input,
            SC_PSEUDOBULK,
            SC_COMPARED,
            samples,
            conditions,
        ))
        .await
        .unwrap();
    let checks: Vec<GuidedCheck> = serde_json::from_value(result.facts["checks"].clone()).unwrap();
    let failures: Vec<_> = checks
        .iter()
        .filter(|check| check.outcome == GuidedOutcome::Fail)
        .map(|check| check.text.as_str())
        .collect();
    assert_eq!(failures, [message]);
    assert!(result.tables.is_empty(), "{:?}", result.tables);
    assert_eq!(result.facts["shares"], serde_json::json!([]));
    assert!(!project.path().join(SC_SHARES).exists());
    assert_eq!(project.plots().await - before, figures);
    let after = fs::read(steps_r).unwrap();
    if figures == 0 {
        assert!(result.table.is_none());
        assert!(sc_outputs(project, &result).is_empty());
        assert!(!project.path().join(SC_COMPARED).exists());
        assert!(!project.path().join(SC_SUMMARY).exists());
        assert_eq!(after, recorded, "the one-condition check was recorded");
    } else {
        assert!(
            checks.iter().any(|check| {
                check.outcome == GuidedOutcome::Warning && check.text == SC_ABUNDANCE_WARNING
            }),
            "{checks:?}"
        );
        let table = result.table.as_ref().unwrap();
        assert_eq!(table.name, "pb_summary");
        assert_eq!(table.file, SC_SUMMARY);
        assert!(sc_outputs(project, &result).contains(&SC_SUMMARY));
        let appended = after.strip_prefix(recorded.as_slice()).unwrap();
        let appended = std::str::from_utf8(appended).unwrap();
        assert!(appended.contains(r#""action":"sc_compare""#), "{appended}");
        assert!(appended.contains(input), "{appended}");
    }
}

fn guided_step(analysis: &GuidedAnalysis, id: GuidedStepId) -> &GuidedStep {
    analysis.steps.iter().find(|step| step.id == id).unwrap()
}

fn cell_type_facts<'a>(types: &'a [Value], name: &str) -> &'a Value {
    types
        .iter()
        .find(|facts| facts["cell_type"] == name)
        .unwrap_or_else(|| panic!("no facts for {name}: {types:?}"))
}

fn only_comparison(cell_type: &Value) -> &Value {
    let [comparison] = cell_type["comparisons"].as_array().unwrap().as_slice() else {
        panic!("expected one comparison: {cell_type}");
    };
    assert_eq!(cell_type["compared"], true, "{cell_type}");
    comparison
}

async fn sc_gene_results(
    r: &TestR,
    project: &ScProject<'_>,
    file: &str,
    genes: &[&str],
) -> Vec<Value> {
    let args = std::iter::once(file)
        .chain(genes.iter().copied())
        .collect::<Vec<_>>();
    let json = offline_sc(r, project.path(), SC_GENE_RESULTS, &args).await;
    let rows: Vec<Value> = serde_json::from_slice(&json).unwrap();
    assert_eq!(rows.len(), genes.len());
    rows
}

fn sc_outputs<'a>(project: &ScProject<'_>, result: &'a QuickResult) -> Vec<&'a str> {
    let outputs = result.facts["outputs"].as_array().unwrap();
    let mut paths = Vec::with_capacity(outputs.len());
    for output in outputs {
        let file = output.as_str().unwrap();
        let path = Path::new(file);
        assert!(
            path.starts_with("results"),
            "nonportable result path: {file}"
        );
        assert!(
            path.components()
                .all(|part| matches!(part, std::path::Component::Normal(_))),
            "nonportable result path: {file}"
        );
        assert!(!paths.contains(&file), "duplicate result path: {file}");
        assert!(project.path().join(path).is_file(), "missing {file}");
        paths.push(file);
    }
    paths
}

async fn assert_sc_shares(
    r: &TestR,
    project: &ScProject<'_>,
    result: &QuickResult,
    conditions: &[&str],
) {
    let facts = result.facts["shares"].as_array().unwrap();
    let types = result.facts["cell_types"].as_array().unwrap();
    assert_eq!(
        facts.len(),
        types.len() * (conditions.len() - 1),
        "{facts:?}"
    );
    let csv = offline_sc(
        r,
        project.path(),
        r"
        tab <- read.csv(commandArgs(trailingOnly = TRUE)[1L], check.names = FALSE)
        cols <- c('cell_type', 'higher', 'lower', 'log2_ratio', 'padj')
        stopifnot(!anyDuplicated(tab[cols[1:3]]), all(is.finite(tab$log2_ratio)),
                  all(tab$padj >= 0 & tab$padj <= 1))
        jsonlite::write_json(tab[cols], stdout(), digits = NA)
        ",
        &[SC_SHARES],
    )
    .await;
    let rows: Vec<Value> = serde_json::from_slice(&csv).unwrap();
    assert_eq!(rows.len(), facts.len());
    for kind in types {
        let name = kind["cell_type"].as_str().unwrap();
        for higher in &conditions[1..] {
            let share = sc_contrast_facts(facts, name, higher);
            let row = sc_contrast_facts(&rows, name, higher);
            assert_eq!(share["lower"], conditions[0], "{share}");
            assert_eq!(share["lower"], row["lower"], "{share}: {row}");
            for key in ["log2_ratio", "padj"] {
                let expected = row[key].as_f64().unwrap();
                let actual = share[key].as_f64().unwrap();
                assert!((expected - actual).abs() <= 1e-12, "{share}: {row}");
            }
        }
    }
}

fn sc_contrast_facts<'a>(rows: &'a [Value], name: &str, higher: &str) -> &'a Value {
    rows.iter()
        .find(|row| row["cell_type"] == name && row["higher"] == higher)
        .unwrap_or_else(|| panic!("no {higher} contrast for {name}: {rows:?}"))
}

fn sc_pathways(settings: ScPathwaysSettings) -> QuickRequest {
    QuickRequest::ScPathways {
        input: SC_COMPARED.into(),
        organism: "human".into(),
        cutoffs: QuickCutoffs::default(),
        settings,
        directory: SC_PATHWAYS.into(),
    }
}

fn sc_pathway_table<'a>(facts: &'a Value, direction: &str, expected: &str) -> &'a str {
    let table = facts["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|table| table["direction"] == direction)
        .unwrap_or_else(|| panic!("missing {direction} pathway table: {facts}"));
    assert_eq!(table["table"], expected, "{table}");
    let file = table["file"].as_str().unwrap();
    let folder = facts["folder"].as_str().unwrap();
    let higher = facts["higher"].as_str().unwrap();
    let lower = facts["lower"].as_str().unwrap();
    assert_eq!(
        file,
        format!("{SC_PATHWAYS}/{folder}/{higher}_vs_{lower}_{direction}.csv")
    );
    file
}

fn sc_samples(
    analysis: &GuidedAnalysis,
    condition: impl Fn(&str) -> &'static str,
) -> Vec<ScSample> {
    analysis
        .inputs
        .iter()
        .filter(|input| input.role == GuidedInputRole::CellRanger)
        .map(|input| {
            let name = input.sample.clone().unwrap();
            ScSample {
                condition: Some(condition(&name).into()),
                name,
                path: input.file.clone(),
            }
        })
        .collect()
}

#[tokio::test]
async fn guided_single_cell_compares_summed_samples_and_places_pathways_in_the_report() {
    let dir = common::tempdir().unwrap();
    let Some(r) = compare_r(dir.path(), "the synthetic Compare conditions analysis").await else {
        return;
    };
    let inputs = dir.path().join("inputs");
    fs::create_dir(&inputs).unwrap();
    offline_sc(&r, &inputs, SC_FIXTURE, &["compare"]).await;
    let annotations = inputs.join("cells.tsv.gz");
    let names = ["ctrl_1", "ctrl_2", "rec_1", "rec_2", "trt_1", "trt_2"];
    let (_daemon, client) = r.start(dir.path()).await;
    let project = ScProject::create(
        &client,
        dir.path(),
        "Synthetic Compare conditions",
        &names.map(|name| inputs.join(name).join(SC_MTX)),
        Some(&inputs.join("samples.csv")),
    )
    .await;

    let mut legacy = project.read().await;
    legacy
        .steps
        .retain(|step| !matches!(step.id, GuidedStepId::Compare | GuidedStepId::Pathways));
    fs::write(
        project.path().join(GUIDED_RECORD),
        serde_json::to_vec(&legacy).unwrap(),
    )
    .unwrap();
    let mut analysis = project.read().await;
    assert!(
        analysis
            .steps
            .iter()
            .map(|step| step.id)
            .eq(GuidedKind::SingleCell.steps().iter().copied())
    );
    for id in [GuidedStepId::Compare, GuidedStepId::Pathways] {
        assert_eq!(guided_step(&analysis, id), &GuidedStep::new(id));
    }

    let conditions = ["control", "treated", "recovery"];
    let samples = sc_samples(&analysis, |name| match name {
        "ctrl_1" | "ctrl_2" => "control",
        "rec_1" | "rec_2" => "recovery",
        "trt_1" | "trt_2" => "treated",
        _ => panic!("unexpected sample {name}"),
    });
    assert!(samples.iter().map(|s| s.name.as_str()).eq(names));
    annotated_sc_steps(
        &r,
        &project,
        &mut analysis,
        &samples,
        synthetic_sc_cutoffs(),
        ScClusterSettings {
            dims: 2,
            resolution: 0.15,
            integrate: false,
        },
        &annotations,
    )
    .await;
    offline_sc(&r, project.path(), SC_COMPARE_SUBSETS, &[]).await;
    assert_sc_compare_gated(
        &project,
        "results/sc_controls.rds",
        &samples[..2],
        &conditions[..1],
        SC_ONE_CONDITION,
        0,
    )
    .await;
    project.save(analysis.clone()).await;
    let skipped_report = project.report(false).await;
    let qmd = fs::read_to_string(project.path().join(skipped_report.file)).unwrap();
    assert!(!qmd.contains("## Compare conditions") && !qmd.contains("## Pathways"));
    assert_sc_compare_gated(
        &project,
        "results/sc_singletons.rds",
        &[samples[0].clone(), samples[4].clone()],
        &conditions[..2],
        SC_TWO_SINGLETONS,
        1,
    )
    .await;

    let compare = sc_compare(
        project.path().join(SC_NAMED).to_str().unwrap(),
        project.path().join(SC_PSEUDOBULK).to_str().unwrap(),
        project.path().join(SC_COMPARED).to_str().unwrap(),
        &samples,
        &conditions,
    );
    let before = project.plots().await;
    let result = project
        .quick_for(Some(GuidedStepId::Compare), compare.clone())
        .await
        .unwrap();
    assert_eq!(
        project.plots().await - before,
        8,
        "4 volcanoes, gene summary, sample PCA, shares bars and propeller results"
    );
    assert_eq!(result.figures.len(), 8);
    for figure in &result.figures {
        assert_png(project.path(), &figure.file);
    }
    let sentence = result.sentence.as_deref().unwrap();
    assert!(
        sentence.contains("2 of 3 cell types") && sentence.contains("Population"),
        "{sentence}"
    );
    let summary = result.table.as_ref().unwrap();
    assert_eq!(summary.name, "pb_summary");
    assert_eq!(summary.file, SC_SUMMARY);
    assert_eq!(summary.rows, 5);
    assert_sc_shares(&r, &project, &result, &conditions).await;
    let shares = result.facts["shares"].as_array().unwrap();
    let rare_share = sc_contrast_facts(shares, "Population C", "treated");
    assert!(
        rare_share["log2_ratio"].as_f64().unwrap() < -0.5,
        "{rare_share}"
    );

    let types = result.facts["cell_types"].as_array().unwrap();
    assert_eq!(types.len(), 3, "{types:?}");
    let rare = cell_type_facts(types, "Population C");
    assert_eq!(rare["compared"], false, "{rare}");
    let reason = rare["reason"].as_str().unwrap();
    assert!(
        reason.contains("only 1 treated sample has 10 or more of them"),
        "{reason}"
    );
    assert_eq!(
        rare["samples"],
        serde_json::json!({ "control": 2, "treated": 1, "recovery": 2 })
    );
    assert_eq!(rare["left_out"], serde_json::json!(["trt_2"]));
    assert_eq!(rare["comparisons"], serde_json::json!([]));
    assert!(
        !project
            .path()
            .join(SC_PSEUDOBULK)
            .join("Population_C/changed_treated_vs_control.csv")
            .exists()
    );
    let checks: Vec<GuidedCheck> = serde_json::from_value(result.facts["checks"].clone()).unwrap();
    assert!(
        checks
            .iter()
            .all(|check| check.outcome != GuidedOutcome::Fail),
        "{checks:?}"
    );
    assert!(
        checks.iter().any(|check| {
            check.outcome == GuidedOutcome::Warning
                && check.text.contains("Population C")
                && check.text.contains(reason)
        }),
        "{checks:?}"
    );
    assert!(
        checks
            .iter()
            .all(|check| check.text != SC_ABUNDANCE_WARNING),
        "{checks:?}"
    );

    let genes = [
        "ISG15", "IFI6", "MX1", "OAS1", "IFIT1", "IFIT3", "RSAD2", "IFI44L",
    ];
    let outputs = sc_outputs(&project, &result);
    for file in [SC_SUMMARY, SC_COMPARED, SC_SHARES] {
        assert!(outputs.contains(&file), "missing {file}: {outputs:?}");
    }
    for (cell_type, response) in [("Population A", "treated"), ("Population B", "recovery")] {
        let facts = cell_type_facts(types, cell_type);
        assert_eq!(
            facts["samples"],
            serde_json::json!({ "control": 2, "treated": 2, "recovery": 2 })
        );
        assert_eq!(facts["left_out"], serde_json::json!([]));
        let folder = facts["folder"].as_str().unwrap();
        assert_eq!(folder, cell_type.replace(' ', "_"));
        assert_eq!(facts["compared"], true, "{facts}");
        let comparisons = facts["comparisons"].as_array().unwrap();
        assert_eq!(comparisons.len(), 2, "{comparisons:?}");
        for higher in &conditions[1..] {
            let comp = comparisons
                .iter()
                .find(|comp| comp["higher"] == *higher)
                .unwrap();
            let lower = comp["lower"].as_str().unwrap();
            assert_eq!(lower, "control");
            let file = comp["file"].as_str().unwrap();
            assert_eq!(
                file,
                format!("{SC_PSEUDOBULK}/{folder}/changed_{higher}_vs_{lower}.csv")
            );
            let table = result
                .tables
                .iter()
                .find(|table| table.file == file)
                .unwrap();
            assert_eq!(comp["table"], format!("pb_{folder}_{higher}_vs_{lower}"));
            assert_eq!(comp["table"], table.name);
            assert_eq!(table.recognition.kind, QuickTableKind::Results);
            assert!(table.rows >= comp["tested"].as_u64().unwrap());
            assert!(comp["tested"].as_u64().unwrap() > 100, "{comp}");
            let rows = sc_gene_results(&r, &project, file, &genes).await;
            if *higher == response {
                assert!(comp["up"].as_u64().unwrap() >= genes.len() as u64, "{comp}");
                assert!(
                    rows.iter().all(|row| {
                        row["log2FoldChange"].as_f64().unwrap() > 2.0
                            && row["padj"].as_f64().unwrap() < 0.05
                    }),
                    "{rows:?}"
                );
            } else {
                assert_eq!(comp["up"], 0, "{comp}");
                assert_eq!(comp["down"], 0, "{comp}");
                assert!(
                    rows.iter()
                        .all(|row| row["log2FoldChange"].as_f64().unwrap().abs() < 1.0),
                    "{rows:?}"
                );
            }
            assert!(outputs.contains(&file), "missing {file}: {outputs:?}");
        }
    }
    offline_sc(
        &r,
        project.path(),
        SC_COMPARE_VERIFY,
        &[annotations.to_str().unwrap()],
    )
    .await;
    let steps_r = fs::read_to_string(project.path().join("steps.R")).unwrap();
    assert_eq!(steps_r.matches(r#""action":"sc_compare""#).count(), 2);
    assert!(
        steps_r.contains(r#""input":"results/sc_named.rds""#),
        "{steps_r}"
    );
    assert!(
        steps_r.contains(r#""directory":"results/pseudobulk""#),
        "{steps_r}"
    );
    assert!(
        steps_r.contains(r#""output":"results/sc_compared.rds""#),
        "{steps_r}"
    );
    assert!(!steps_r.contains(project.folder.as_str()), "{steps_r}");
    record_sc_step(
        &mut analysis,
        GuidedStepId::Compare,
        compare,
        &result,
        &outputs,
    );
    // A project containing the saved GMT must not ask scop to fetch or
    // recompute GO. An unmistakable fixture term verifies which GMT ran.
    let gmt = project.path().join(SC_FIXTURE_GMT);
    fs::create_dir_all(gmt.parent().unwrap()).unwrap();
    fs::write(&gmt, SC_FIXTURE_SETS).unwrap();
    let request = sc_pathways(ScPathwaysSettings {
        min_size: 3,
        ..ScPathwaysSettings::default()
    });
    let before = project.plots().await;
    let pathways = project
        .quick_for(Some(GuidedStepId::Pathways), request.clone())
        .await
        .unwrap();
    assert_eq!(
        project.plots().await - before,
        2,
        "one plot for each direction with genes"
    );
    // One figure for each direction (Juanjose, 2026-12-12, Q1274), named
    // for it; only "higher" has genes here.
    assert_eq!(
        pathways
            .figures
            .iter()
            .map(|figure| figure.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Pathway enrichment, higher in treated: Population A: treated vs control",
            "Pathway enrichment, higher in recovery: Population B: recovery vs control",
        ]
    );
    for figure in &pathways.figures {
        assert!(
            figure.file.contains("pathways-enrichment-up-"),
            "{figure:?}"
        );
        assert_png(project.path(), &figure.file);
    }
    assert_eq!(
        pathways.facts["genesets"],
        serde_json::json!([SC_FIXTURE_GMT])
    );
    let pathways_by_type = pathways.facts["pathways"].as_array().unwrap();
    let a_file = "results/pathways/Population_A/treated_vs_control_up.csv";
    let b_file = "results/pathways/Population_B/recovery_vs_control_up.csv";
    for (cell_type, response, expected) in [
        ("Population A", "treated", a_file),
        ("Population B", "recovery", b_file),
    ] {
        for higher in &conditions[1..] {
            let facts = sc_contrast_facts(pathways_by_type, cell_type, higher);
            assert_eq!(facts["lower"], "control", "{facts}");
            assert_eq!(facts["down"], 0, "{facts}");
            if *higher == response {
                assert_eq!(facts["up"], 1, "{facts}");
                assert_eq!(facts["tables"].as_array().unwrap().len(), 1, "{facts}");
                let folder = facts["folder"].as_str().unwrap();
                let file =
                    sc_pathway_table(facts, "up", &format!("pw_{folder}_{higher}_vs_control_up"));
                assert_eq!(file, expected);
                let up = fs::read_to_string(project.path().join(file)).unwrap();
                assert!(up.contains("Fixture interferon response"), "{up}");
            } else {
                assert_eq!(facts["up"], 0, "{facts}");
                assert_eq!(facts["tables"], serde_json::json!([]), "{facts}");
                let no_genes = format!("{cell_type}: {higher} vs control: no genes were higher");
                assert!(
                    pathways.facts["checks"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|check| {
                            check["text"]
                                .as_str()
                                .unwrap()
                                .starts_with(no_genes.as_str())
                        }),
                    "missing explanation for {cell_type}, {higher}: {facts}"
                );
            }
        }
    }
    assert_eq!(pathways_by_type.len(), 4, "{pathways_by_type:?}");
    let pathway_outputs = sc_outputs(&project, &pathways);
    assert!(pathway_outputs.contains(&a_file) && pathway_outputs.contains(&b_file));
    record_sc_step(
        &mut analysis,
        GuidedStepId::Pathways,
        request.clone(),
        &pathways,
        &pathway_outputs,
    );
    project.save(analysis).await;
    let saved = project.read().await;
    let compared = guided_step(&saved, GuidedStepId::Compare);
    assert_eq!(compared.status, GuidedStatus::Warning);
    assert_eq!(compared.facts, result.facts);
    assert_eq!(compared.figures, result.figures);
    assert_eq!(&compared.outputs[..outputs.len()], outputs);
    assert!(
        compared
            .figures
            .iter()
            .all(|figure| compared.outputs.contains(&figure.file))
    );
    assert_eq!(
        compared.requests,
        [sc_compare(
            SC_NAMED,
            SC_PSEUDOBULK,
            SC_COMPARED,
            &samples,
            &conditions,
        )]
    );
    let pathway_step = guided_step(&saved, GuidedStepId::Pathways);
    assert_eq!(pathway_step.requests, [request]);
    assert_eq!(pathway_step.facts, pathways.facts);
    assert_eq!(pathway_step.figures, pathways.figures);
    assert_eq!(
        &pathway_step.outputs[..pathway_outputs.len()],
        pathway_outputs
    );
    assert!(
        pathway_step
            .figures
            .iter()
            .all(|figure| pathway_step.outputs.contains(&figure.file))
    );

    let written = project.report(false).await;
    assert_eq!(written.file, "report.qmd");
    let qmd = fs::read_to_string(project.path().join(written.file)).unwrap();
    for text in [
        "## Compare conditions",
        "### Population A\n",
        "### Population B\n",
        SC_SUMMARY,
        SC_SHARES,
        "### Cell-type shares",
        "propeller tests whether each cell type's share changed",
        "10.1038/s41467-020-19894-4",
        "10.1093/bioinformatics/btac582",
    ] {
        assert!(qmd.contains(text), "missing {text}:\n{qmd}");
    }
    let (_, pathway_report) = qmd.split_once("## Pathways").unwrap();
    for text in [
        "### Population A: treated vs control\n",
        "### Population B: treated vs control\n",
        "### Population A: recovery vs control\n",
        "### Population B: recovery vs control\n",
        "No terms table was made for this comparison.",
        r#""action":"sc_pathways""#,
        a_file,
        b_file,
        "#| eval: false",
    ] {
        assert!(
            pathway_report.contains(text),
            "missing {text}:\n{pathway_report}"
        );
    }
    assert!(!pathway_report.contains("### Population C:"));
    assert!(!pathway_report.contains(r#""action":"enrich""#));
    assert!(!qmd.contains(project.folder.as_str()), "{qmd}");
    // The report places each saved figure and replays nothing (Juanjose,
    // 2026-12-12, Q1271): a volcano under its cell type, a pathway figure
    // under its comparison and direction.
    assert!(
        !qmd.contains("request$report") && !qmd.contains("_report$"),
        "{qmd}"
    );
    let placed: Vec<&GuidedFigure> = compared
        .figures
        .iter()
        .chain(&pathway_step.figures)
        .collect();
    assert_eq!(placed.len(), 10);
    for figure in &placed {
        assert_eq!(
            qmd.matches(&format!("]({})", figure.file)).count(),
            1,
            "{} is not placed once:\n{qmd}",
            figure.file
        );
    }
    let after = |heading: &str, label: &str| {
        let (_, rest) = qmd.split_once(heading).unwrap();
        let next = rest.find("\n### ").unwrap_or(rest.len());
        assert!(
            rest[..next].contains(&format!("![{label}](")),
            "{label} is not under {heading}:\n{qmd}"
        );
    };
    after(
        "### Population A\n",
        "Volcano: Population A: treated vs control",
    );
    after(
        "### Population B: recovery vs control\n",
        "Pathway enrichment, higher in recovery: Population B: recovery vs control",
    );

    if can_render(&r, "the Compare conditions report").await {
        // Making the page leaves every file the steps saved as it was.
        let kept: Vec<&str> = [SC_NAMED, SC_COMPARED, SC_FIXTURE_GMT]
            .into_iter()
            .chain(outputs.iter().copied())
            .chain(pathway_step.outputs.iter().map(String::as_str))
            .collect();
        let bytes = |file: &str| fs::read(project.path().join(file)).unwrap();
        let before: Vec<Vec<u8>> = kept.iter().map(|file| bytes(file)).collect();
        let rendered = project.report(true).await;
        assert_eq!(rendered.rendered.as_deref(), Some("report.html"));
        let html = fs::read_to_string(project.path().join("report.html")).unwrap();
        for text in [
            "Compare conditions",
            "Population A",
            "Cell-type shares",
            "log2_ratio</th>",
            "Population A: treated vs control",
            "Population B: recovery vs control",
            "Fixture interferon response",
            "log2FoldChange</th>",
            "cell_type</th>",
            "Code (not run here)",
        ] {
            assert!(html.contains(text), "missing rendered content: {text}");
        }
        for (file, before) in kept.iter().zip(&before) {
            assert!(bytes(file) == *before, "making the report rewrote {file}");
        }
        for figure in &placed {
            assert!(
                html.contains(&base64(&bytes(&figure.file))),
                "{} is not in the page as it was saved",
                figure.file
            );
        }
        let rerun = project.read().await;
        let report = guided_step(&rerun, GuidedStepId::Report);
        assert_eq!(report.status, GuidedStatus::Done);
        assert_eq!(report.outputs, ["report.qmd", "report.html"]);
    }

    let missing = r.missing(&["clusterProfiler", "fgsea"]).await;
    if !missing.is_empty() {
        skips::part("gene set enrichment", skips::r_packages(missing.join(", ")));
        return;
    }
    let before = project.plots().await;
    let ranked = project
        .quick(sc_pathways(ScPathwaysSettings {
            method: ScEnrichMethod::Gsea,
            min_size: 3,
            ..ScPathwaysSettings::default()
        }))
        .await
        .unwrap();
    assert_eq!(
        project.plots().await - before,
        4,
        "GSEA ranks every compared group"
    );
    assert_eq!(
        ranked.facts["genesets"],
        serde_json::json!([SC_FIXTURE_GMT])
    );
    let outputs = sc_outputs(&project, &ranked);
    let rows = ranked.facts["pathways"].as_array().unwrap();
    assert_eq!(rows.len(), 4, "{rows:?}");
    for (cell_type, signal) in [("Population A", "treated"), ("Population B", "recovery")] {
        for higher in &conditions[1..] {
            let facts = sc_contrast_facts(rows, cell_type, higher);
            let folder = facts["folder"].as_str().unwrap();
            let file = sc_pathway_table(
                facts,
                "gsea",
                &format!("pw_{folder}_{higher}_vs_control_gsea"),
            );
            assert!(outputs.contains(&file), "{outputs:?}");
            if *higher == signal {
                assert!(facts["up"].as_u64().unwrap() > 0, "{facts}");
                let csv = fs::read_to_string(project.path().join(file)).unwrap();
                assert!(csv.contains("Fixture interferon response"), "{csv}");
            }
        }
    }
}

#[tokio::test]
async fn guided_single_cell_kang2018_finds_stimulated_interferon_genes_in_cd14_monocytes() {
    let filtered = std::env::var_os("SANDHILL_KANG2018_FILTERED")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                PathBuf::from(home)
                    .join("Documents/projects/sandhill-sample-real/data/kang2018/filtered")
            })
        })
        .unwrap_or_default();
    let annotations = filtered.with_file_name("cells.tsv.gz");
    if !filtered.is_dir() || !annotations.is_file() {
        skips::test(skips::data("Kang 2018", "SANDHILL_KANG2018_FILTERED"));
        return;
    }
    let dir = common::tempdir().unwrap();
    let Some(r) = compare_r(dir.path(), "the Kang 2018 analysis").await else {
        return;
    };
    let mut runs: Vec<_> = fs::read_dir(&filtered)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    runs.sort_unstable();
    assert_eq!(runs.len(), 16, "{runs:?}");
    let condition = |sample: &str| match sample.rsplit_once('_') {
        Some((donor, "ctrl")) if donor.starts_with("donor_") => "control",
        Some((donor, "stim")) if donor.starts_with("donor_") => "stimulated",
        _ => panic!("unexpected Kang sample {sample}"),
    };
    let controls: Vec<_> = runs
        .iter()
        .filter_map(|name| name.strip_suffix("_ctrl"))
        .collect();
    assert_eq!(controls.len(), 8, "{runs:?}");
    for donor in controls {
        assert!(
            runs.binary_search(&format!("{donor}_stim")).is_ok(),
            "missing paired sample: {donor}"
        );
    }

    let mut sheet = String::from("sample,condition\n");
    let paths: Vec<_> = runs
        .iter()
        .map(|sample| {
            use std::fmt::Write as _;
            writeln!(sheet, "{sample},{}", condition(sample)).unwrap();
            let path = filtered.join(sample).join(SC_MTX);
            for file in TENX_GZ_FILES {
                let file = path.join(file);
                assert!(file.is_file(), "missing {}", file.display());
            }
            path
        })
        .collect();
    let samples_csv = dir.path().join("samples.csv");
    fs::write(&samples_csv, sheet).unwrap();
    let (_daemon, client) = r.start(dir.path()).await;
    let project =
        ScProject::create(&client, dir.path(), "Kang 2018", &paths, Some(&samples_csv)).await;
    let mut analysis = project.read().await;
    let samples = sc_samples(&analysis, condition);
    assert!(samples.iter().map(|s| &s.name).eq(&runs));
    annotated_sc_steps(
        &r,
        &project,
        &mut analysis,
        &samples,
        ScCutoffs {
            doublets: false,
            ..ScCutoffs::default()
        },
        ScClusterSettings {
            dims: 20,
            resolution: 0.5,
            integrate: false,
        },
        &annotations,
    )
    .await;
    let conditions = ["control", "stimulated"];
    let request = sc_compare(SC_NAMED, SC_PSEUDOBULK, SC_COMPARED, &samples, &conditions);
    let result = project.quick(request).await.unwrap();
    let outputs = sc_outputs(&project, &result);
    assert!(outputs.contains(&SC_COMPARED) && outputs.contains(&SC_SHARES));
    let types = result.facts["cell_types"].as_array().unwrap();
    assert_sc_shares(&r, &project, &result, &conditions).await;
    let shares = result.facts["shares"].as_array().unwrap();
    let share = cell_type_facts(shares, "CD14+ Monocytes");
    assert_eq!(share["higher"], "stimulated");
    assert_eq!(share["lower"], "control");
    let log2_ratio = share["log2_ratio"].as_f64().unwrap();
    let share_padj = share["padj"].as_f64().unwrap();
    eprintln!(
        "Kang 2018 CD14+ Monocytes propeller (stimulated/control): log2 share ratio {log2_ratio:.3}, padj {share_padj:.3e}"
    );
    let cd14 = cell_type_facts(types, "CD14+ Monocytes");
    let comp = only_comparison(cd14);
    assert_eq!(comp["higher"], "stimulated");
    assert_eq!(comp["lower"], "control");
    eprintln!(
        "Kang 2018 CD14+ Monocytes: {} genes higher and {} lower in stimulated cells",
        comp["up"], comp["down"]
    );
    for gene in sc_gene_results(
        &r,
        &project,
        comp["file"].as_str().unwrap(),
        &["ISG15", "IFI6"],
    )
    .await
    {
        let lfc = gene["log2FoldChange"].as_f64().unwrap();
        let padj = gene["padj"].as_f64().unwrap();
        eprintln!(
            "Kang 2018 CD14+ Monocytes {}: log2FC {lfc:.3}, padj {padj:.3e}",
            gene["gene"].as_str().unwrap()
        );
        assert!(
            lfc > 1.0 && padj < 0.05,
            "not higher after stimulation: {gene}"
        );
    }

    // Opt-in measurement: give the Python Guide these exact cells and
    // raw counts so clustering and quality filters do not affect the comparison.
    if let Some(folder) = std::env::var_os("SANDHILL_KANG2018_PARITY") {
        let folder = PathBuf::from(folder);
        assert!(folder.is_dir());
        offline_sc(&r, project.path(), r#"
        suppressPackageStartupMessages(library(Seurat))
        folder <- commandArgs(trailingOnly = TRUE)[1L]
        sc <- JoinLayers(readRDS('results/sc_named.rds'), assay = 'RNA', layers = 'counts', new = 'counts')
        counts <- LayerData(sc, assay = 'RNA', layer = 'counts')
        meta <- sc[[]][colnames(counts), c('sample', 'cluster', 'cell_type'), drop = FALSE]
        features <- sc[['RNA']][[]][rownames(counts), c('gene_id', 'gene_symbol'), drop = FALSE]
        Matrix::writeMM(counts, file.path(folder, 'matrix.mtx'))
        write.table(data.frame(cell = rownames(meta), meta), file.path(folder, 'cells.tsv'), sep = '\t', row.names = FALSE)
        write.table(data.frame(gene = rownames(features), features), file.path(folder, 'genes.tsv'), sep = '\t', row.names = FALSE)
        "#, &[folder.to_str().unwrap()]).await;
        for file in outputs
            .iter()
            .filter(|file| file.starts_with(SC_PSEUDOBULK) && file.ends_with(".csv"))
        {
            let dest = folder.join("r").join(file);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(project.path().join(file), dest).unwrap();
        }
        fs::write(
            folder.join("r-facts.json"),
            serde_json::to_vec_pretty(&result.facts).unwrap(),
        )
        .unwrap();
        return;
    }

    // PrepareDB can build human GO BP entirely from installed annotation
    // packages. The synthetic test separately exercises a saved GMT.
    let missing = r
        .missing(&[
            "AnnotationDbi",
            "GO.db",
            "GOSemSim",
            "org.Hs.eg.db",
            "R.cache",
        ])
        .await;
    if !missing.is_empty() {
        skips::part(
            "GO biological processes",
            skips::r_packages(missing.join(", ")),
        );
        return;
    }
    let before = project.plots().await;
    let pathways = project
        .quick(sc_pathways(ScPathwaysSettings::default()))
        .await
        .unwrap();
    assert!(project.plots().await > before, "missing GO BP figures");
    let outputs = sc_outputs(&project, &pathways);
    let genesets = pathways.facts["genesets"].as_array().unwrap();
    assert_eq!(genesets.len(), 1, "{genesets:?}");
    let gmt = genesets[0].as_str().unwrap();
    assert!(
        gmt.starts_with("results/genesets/GO_BP-human-") && gmt.ends_with(".gmt"),
        "{gmt}"
    );
    assert!(
        project.path().join(gmt).is_file(),
        "missing saved GO BP GMT: {gmt}"
    );

    let rows = pathways.facts["pathways"].as_array().unwrap();
    let cd14 = cell_type_facts(rows, "CD14+ Monocytes");
    assert_eq!(cd14["higher"], "stimulated");
    assert_eq!(cd14["lower"], "control");
    assert!(cd14["up"].as_u64().unwrap() > 0, "{cd14}");
    let folder = cd14["folder"].as_str().unwrap();
    let file = sc_pathway_table(cd14, "up", &format!("pw_{folder}_stimulated_vs_control_up"));
    assert!(outputs.contains(&file), "{outputs:?}");
    let json = offline_sc(
        &r,
        project.path(),
        r"
        tab <- read.csv(commandArgs(trailingOnly = TRUE)[1L], check.names = FALSE)
        tab <- tab[order(tab$p.adjust, tab$pvalue), ]
        tab <- head(tab[tab$p.adjust < 0.05, c('term_name', 'p.adjust')], 50L)
        jsonlite::write_json(tab, stdout(), digits = NA)
        ",
        &[file],
    )
    .await;
    let terms: Vec<Value> = serde_json::from_slice(&json).unwrap();
    eprintln!(
        "Kang 2018 R CD14+ monocytes: {} higher GO BP terms passed. First term: {}",
        cd14["up"], terms[0]
    );
    let top: Vec<_> = terms
        .iter()
        .map(|row| row["term_name"].as_str().unwrap())
        .collect();
    eprintln!(
        "Kang 2018 CD14+ Monocytes top stimulated GO BP terms: {}",
        top.iter().take(10).copied().collect::<Vec<_>>().join("; ")
    );
    let (rank, term) = top
        .iter()
        .enumerate()
        .find(|(_, term)| term.to_ascii_lowercase().contains("interferon"))
        .unwrap_or_else(|| {
            panic!("no interferon term in the first 50 significant GO BP results: {top:?}")
        });
    let padj = terms[rank]["p.adjust"].as_f64().unwrap();
    eprintln!(
        "Kang 2018 CD14+ Monocytes interferon GO BP term #{}: {term}, padj {padj:.3e}",
        rank + 1
    );
}

/// Exercise the actual installed namespace, daemon and kernel output together.
/// Set SANDHILL_PUBOMIXR_SOURCE if the checkout is not beside Sandhill.
#[tokio::test]
async fn pubomixr_styles_a_grouped_plot_in_a_real_r_session() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "the PubOmixR plot").await else {
        return;
    };
    let source = std::env::var_os("SANDHILL_PUBOMIXR_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../PubOmixR"));
    if !source.join("DESCRIPTION").is_file() {
        skips::test(skips::data("PubOmixR's source", "SANDHILL_PUBOMIXR_SOURCE"));
        return;
    }
    let missing = r
        .missing(&[
            "IRkernel",
            "ggplot2",
            "ggsci",
            "ComplexHeatmap",
            "circlize",
            "png",
        ])
        .await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return;
    }
    let library = dir.path().join("library");
    fs::create_dir(&library).unwrap();
    let mut install = r.command(&r.r);
    install
        .args(["CMD", "INSTALL", "-l"])
        .arg(&library)
        .arg(source)
        .kill_on_drop(true);
    let installed = tokio::time::timeout(Duration::from_secs(180), install.output())
        .await
        .expect("R package installation timed out")
        .unwrap();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let project = dir.path().join("project");
    fs::create_dir(&project).unwrap();
    let (mut daemon, mut client) = r.start(dir.path()).await;
    client
        .trust_folder(project.to_str().unwrap())
        .await
        .unwrap();
    let session = client
        .start_session("ir", project.to_str())
        .await
        .unwrap()
        .id;
    client.subscribe(&session, None).await.unwrap();
    let code = format!(
        r##"lib <- {}
.libPaths(c(lib, .libPaths()))
stopifnot(normalizePath(find.package("PubOmixR")) == normalizePath(file.path(lib, "PubOmixR")),
          getNamespaceVersion("PubOmixR") == {})
# Example human PCA scores, with samples in two groups.
scores <- data.frame(PC1 = c(-4, -3, 3, 4), PC2 = c(1, -1, -1, 1),
                     group = rep(c("Control", "Treated"), each = 2L))
p <- ggplot2::ggplot(scores, ggplot2::aes(PC1, PC2, colour = group)) +
  ggplot2::geom_point() + PubOmixR::theme_pubomixr() + PubOmixR::scale_colour_pubomixr()
stopifnot(identical(substr(ggplot2::ggplot_build(p)$data[[1L]]$colour, 1L, 7L),
                    rep(c("#E64B35", "#4DBBD5"), each = 2L)))
p"##,
        serde_json::json!(library),
        serde_json::json!(sandhill_daemon::quick::setup::PUBOMIXR_VERSION)
    );
    let run = client.execute(&session, &code, None).await.unwrap().run;
    tokio::time::timeout(Duration::from_secs(90), async {
        loop {
            let event = client.next_event().await.unwrap();
            if event.run.as_ref() == Some(&run) {
                assert_ne!(event.msg_type, "error", "{}", event.content);
                if event.msg_type == sandhill_proto::EVENT_RUN_FINISHED {
                    assert_eq!(event.content["status"], "ok");
                    break;
                }
            }
        }
    })
    .await
    .expect("the grouped plot timed out");
    let plots = client.session_plots(&session, None).await.unwrap().plots;
    let plot = plots
        .iter()
        .find(|p| p.run == run)
        .expect("the grouped plot");
    let png = client
        .get_blob(plot.data["image/png"][BLOB_KEY].as_str().unwrap())
        .await
        .unwrap();
    assert!(
        png.data.starts_with("iVBORw0KGgo"),
        "the plot contains a PNG"
    );
    client.shutdown(&session).await.unwrap();
    daemon.kill().await.unwrap();
}

/// Bulk ATAC-seq after the peaks, made up: chr1 (60,000 bases) and chr2
/// (40,000) with 40 genes, 300 consensus regions of 300 bases in 3 against
/// 3, the first 60 (all on chr1) six times as open with R1881 and every
/// 15th of chr2's twenty times less open, and the motif TGTTCTAGAACA
/// planted three times around each opened region's summit. Library sizes
/// are the usable fragments, which the counts follow.
const PEAKS_FIXTURE: &str = r#"
set.seed(7)
dir.create("results/peaks", recursive = TRUE, showWarnings = FALSE)
dir.create("results/pipeline/genome", recursive = TRUE, showWarnings = FALSE)
reference <- commandArgs(trailingOnly = TRUE)[1]
dir.create(file.path(reference, "atacseq"), recursive = TRUE, showWarnings = FALSE)
lengths <- c(chr1 = 60000L, chr2 = 40000L)
genome <- lapply(lengths, function(n) sample(c("A", "C", "G", "T"), n, replace = TRUE, prob = c(.3, .2, .2, .3)))
regions <- data.frame(chr = c(rep("chr1", 180L), rep("chr2", 120L)),
                      start = c(seq(200L, by = 330L, length.out = 180L), seq(200L, by = 330L, length.out = 120L)),
                      stringsAsFactors = FALSE)
regions$end <- regions$start + 300L
regions$id <- sprintf("%s:%d-%d", regions$chr, regions$start + 1L, regions$end)
regions$summit <- regions$start + 150L
opened <- 1:60
closed <- 180L + seq(3L, 120L, by = 6L)
motif <- strsplit("TGTTCTAGAACA", "")[[1]]
for (i in opened) for (offset in c(-60L, 0L, 50L)) {
  at <- regions$summit[i] + offset
  genome[[regions$chr[i]]][(at + 1L):(at + length(motif))] <- motif
}
con <- file("results/pipeline/genome/genome.fa", "w")
for (chr in names(genome)) {
  s <- paste(genome[[chr]], collapse = "")
  starts <- seq(1L, nchar(s), 60L)
  writeLines(c(paste0(">", chr), substring(s, starts, pmin(starts + 59L, nchar(s)))), con)
}
close(con)
write.table(data.frame(regions$chr, regions$start, regions$end, regions$id, 0L, ".", regions$summit, regions$summit + 1L),
            "results/peaks/regions.bed", sep = "\t", quote = FALSE, row.names = FALSE, col.names = FALSE)
samples <- c("Vehicle_1", "Vehicle_2", "Vehicle_3", "R1881_1", "R1881_2", "R1881_3")
library <- c(1, 1.15, 0.9, 1.2, 1, 0.85) * 2e6
mu <- stats::rgamma(nrow(regions), shape = 4, rate = 4 / 300)
counts <- sapply(seq_along(samples), function(j) {
  fold <- rep(1, nrow(regions))
  if (j > 3L) { fold[opened] <- 6; fold[closed] <- 1 / 6 }
  stats::rnbinom(nrow(regions), size = 30, mu = mu * fold * library[j] / mean(library))
})
colnames(counts) <- samples
write.table(cbind(data.frame(region_id = regions$id), counts), "results/peaks/region_counts.tsv",
            sep = "\t", quote = FALSE, row.names = FALSE)
write.table(data.frame(sample = samples, usable_fragments = library), "results/peaks/library_sizes.tsv",
            sep = "\t", quote = FALSE, row.names = FALSE)
genes <- data.frame(chr = c(rep("chr1", 24L), rep("chr2", 16L)),
                    start = c(seq(500L, by = 2500L, length.out = 24L), seq(500L, by = 2500L, length.out = 16L)))
genes$end <- genes$start + 1200L
genes$strand <- rep(c("+", "-"), 20L)
genes$id <- sprintf("ENSG%011d.1", seq_len(40L))
genes$name <- sprintf("GENE%02d", seq_len(40L))
lines <- unlist(lapply(seq_len(nrow(genes)), function(i) {
  g <- genes[i, ]
  attr <- sprintf('gene_id "%s"; gene_name "%s";', g$id, g$name)
  tx <- sprintf('%s transcript_id "%s"; transcript_name "%s-201";', attr, sub("ENSG", "ENST", g$id), g$name)
  c(paste(g$chr, "test", "gene", g$start, g$end, ".", g$strand, ".", attr, sep = "\t"),
    paste(g$chr, "test", "transcript", g$start, g$end, ".", g$strand, ".", tx, sep = "\t"),
    paste(g$chr, "test", "exon", g$start, g$start + 300L, ".", g$strand, ".", paste(tx, 'exon_number "1";'), sep = "\t"),
    paste(g$chr, "test", "exon", g$end - 300L, g$end, ".", g$strand, ".", paste(tx, 'exon_number "2";'), sep = "\t"))
}))
writeLines(lines, file.path(reference, "atacseq", "genes.on_assembly.gtf"))
# Gene sets of symbols: the genes beside the opened regions, and others.
writeLines(c(paste(c("OPENED_SET", "test", sprintf("GENE%02d", 1:9)), collapse = "\t"),
             paste(c("OTHER_SET", "test", sprintf("GENE%02d", 25:34)), collapse = "\t")),
           "data/sets.gmt")
if (length(commandArgs(trailingOnly = TRUE)) > 1L) {
  # CUT&RUN and CUT&Tag with E. coli DNA named: read pairs for each sample,
  # not in step with the library sizes.
  sizes <- read.delim("results/peaks/library_sizes.tsv")
  sizes$spike_in_reads <- c(5200L, 4100L, 6000L, 4700L, 5600L, 5000L)
  write.table(sizes, "results/peaks/library_sizes.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
}
# A chromosome with no open region, for Motifs' random stretches of the rest
# of the genome: between the regions above only four gaps hold one. Drawn
# last, so nothing before it changes.
con <- file("results/pipeline/genome/genome.fa", "a")
s <- paste(sample(c("A", "C", "G", "T"), 300000L, replace = TRUE, prob = c(.3, .2, .2, .3)), collapse = "")
writeLines(c(">chr3", substring(s, seq(1L, nchar(s), 60L), seq(60L, nchar(s), 60L))), con)
close(con)
"#;

/// What the steps after the peaks call in R.
const PEAKS_PACKAGES: [&str; 24] = [
    "IRkernel",
    "jsonlite",
    "DESeq2",
    "ggplot2",
    "ggrepel",
    "ggsci",
    "pheatmap",
    "ChIPseeker",
    "txdbmaker",
    "rtracklayer",
    "AnnotationDbi",
    "monaLisa",
    "TFBSTools",
    "Biostrings",
    "Rsamtools",
    "GenomicRanges",
    "SummarizedExperiment",
    "BiocParallel",
    "RSQLite",
    "PubOmixR",
    "clusterProfiler",
    "org.Hs.eg.db",
    "tibble",
    "patchwork",
];

const PEAK_SAMPLES: [&str; 6] = [
    "Vehicle_1",
    "Vehicle_2",
    "Vehicle_3",
    "R1881_1",
    "R1881_2",
    "R1881_3",
];

/// Which of the two peaks Guides the made-up study is in, and for ChIP-seq,
/// CUT&RUN and CUT&Tag what Your reads chose.
#[derive(Clone, Copy)]
struct Study(Option<(ChipMethod, ChipTarget, ChipSpikeIn)>);

impl Study {
    const ATAC: Self = Self(None);

    fn chip(self) -> bool {
        self.0.is_some()
    }

    fn spike_in(self) -> bool {
        self.0
            .is_some_and(|(_, _, spike)| spike == ChipSpikeIn::EColi)
    }

    /// What Your reads keeps of the choices.
    fn choice(self) -> Option<Value> {
        self.0.map(|(method, target, spike_in)| {
            serde_json::json!({"method": method, "antibody": "AR", "target": target, "spike_in": spike_in})
        })
    }

    fn groups() -> Vec<(String, String)> {
        PEAK_SAMPLES
            .iter()
            .map(|s| ((*s).to_owned(), s.split('_').next().unwrap().to_owned()))
            .collect()
    }

    fn comparison() -> QuickComparison {
        QuickComparison {
            higher: "R1881".into(),
            lower: "Vehicle".into(),
        }
    }

    /// Quality check: usable fragments as library sizes, the part in
    /// regions inside each bar.
    fn quality(self) -> QuickSettings {
        QuickSettings {
            samples: PEAK_SAMPLES.map(String::from).to_vec(),
            values: Some(QuickValues::Counts),
            groups: Self::groups(),
            group_levels: vec!["Vehicle".into(), "R1881".into()],
            group_name: Some("Group".into()),
            library_sizes: Some(sandhill_proto::ATAC_LIBRARY_SIZES.into()),
            regions: true,
            chip: self.chip(),
            fragments: self.chip(),
            ..QuickSettings::default()
        }
    }

    fn nearby(self) -> QuickRequest {
        QuickRequest::AtacNearby {
            table: "region_counts".into(),
            settings: Box::new(sandhill_proto::AtacNearbySettings {
                chip: self.chip(),
                wide: self.0.is_some_and(|(_, target, _)| !target.narrow()),
                gene: "region_id".into(),
                promoter: 0,
                output: "regions_nearby".into(),
                regions: String::new(),
                gtf: String::new(),
                gene_table: String::new(),
                directory: String::new(),
            }),
        }
    }

    /// Find changed regions: DESeq2 normalised by the usable fragments, or
    /// by the spike-in where one was named (Q1218).
    fn changed(self) -> QuickRequest {
        QuickRequest::Differential {
            table: "region_counts".into(),
            settings: Box::new(QuickDeSettings {
                chip: self.chip(),
                fragments: self.chip(),
                method: QuickDeMethod::Deseq2,
                design: QuickDeDesign {
                    formula: "~ Group".into(),
                    factors: vec![QuickFactor::from_pairs("Group".into(), Self::groups())],
                    numeric: None,
                    combined: None,
                },
                reduced: None,
                batch: QuickDeBatch::None,
                shrink: false,
                quality_weights: false,
                low_expression: None,
                gene: "region_id".into(),
                label: Some("nearest_gene".into()),
                samples: PEAK_SAMPLES.map(String::from).to_vec(),
                cutoffs: QuickCutoffs::default(),
                outputs: vec![QuickDeOutput {
                    name: "changed_r1881".into(),
                    comparison: Self::comparison(),
                    contrast: QuickDeContrast::Levels {
                        factor: "Group".into(),
                        higher: "R1881".into(),
                        lower: "Vehicle".into(),
                        at: vec![],
                    },
                }],
                normalized: "normalized_regions".into(),
                directory: "results".into(),
                library_sizes: Some(sandhill_proto::ATAC_LIBRARY_SIZES.into()),
                normalise: self
                    .spike_in()
                    .then_some(sandhill_proto::QuickNormalise::Spike),
                annotation_file: Some("results/nearby/regions_nearby.csv".into()),
            }),
        }
    }

    /// Find changed regions' figures of its result.
    fn plot(self, plot: QuickPlot, cutoffs: QuickCutoffs) -> QuickRequest {
        QuickRequest::Plot {
            plot,
            table: "changed_r1881".into(),
            settings: Box::new(QuickSettings {
                gene: Some("region_id".into()),
                label: Some("nearest_gene".into()),
                fc: Some("log2FoldChange".into()),
                padj: Some("padj".into()),
                mean: Some("baseMean".into()),
                comparison: Some(Self::comparison()),
                regions: true,
                chip: self.chip(),
                cutoffs,
                ..QuickSettings::default()
            }),
            output: None,
        }
    }

    /// Motifs, from a small list made for the test.
    fn motifs(self) -> QuickRequest {
        let matrix = |word: &str| -> Vec<Vec<f64>> {
            "ACGT"
                .chars()
                .map(|base| {
                    word.chars()
                        .map(|c| if c == base { 97.0 } else { 1.0 })
                        .collect()
                })
                .collect()
        };
        let motif = |id: &str, name: &str, word: &str| sandhill_proto::AtacMotif {
            id: id.into(),
            name: name.into(),
            matrix: matrix(word),
        };
        QuickRequest::AtacMotifs {
            table: "changed_r1881".into(),
            settings: Box::new(sandhill_proto::AtacMotifSettings {
                chip: self.chip(),
                gene: "region_id".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                human: false,
                cutoffs: QuickCutoffs::default(),
                per_bin: 2000,
                genome_regions: sandhill_proto::ATAC_MOTIFS_GENOME_REGIONS,
                seed: 1,
                width: 200,
                cores: 1,
                output: "motifs_r1881".into(),
                comparison: Some(Self::comparison()),
                regions: String::new(),
                genome: String::new(),
                jaspar: String::new(),
                jaspar_url: String::new(),
                jaspar_bytes: 0,
                jaspar_md5: String::new(),
                directory: String::new(),
                pwms: Some(vec![
                    motif("T1", "PLANTED", "TGTTCTAGAACA"),
                    motif("T2", "DECOY_GC", "GGGCGGGGC"),
                    motif("T3", "DECOY_EBOX", "CCACGTGG"),
                    motif("T4", "DECOY_AT", "TTAATTAAT"),
                ]),
            }),
        }
    }

    fn pathways(self) -> QuickRequest {
        QuickRequest::Enrich {
            table: "changed_r1881".into(),
            settings: Box::new(QuickEnrichSettings {
                gene: "nearest_gene".into(),
                ids: GeneIds::Symbol,
                organism: "human".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                pvalue: Some("pvalue".into()),
                cutoffs: QuickCutoffs::default(),
                choices: QuickEnrichChoices {
                    method: QuickEnrichMethod::ClusterProfiler,
                    sets: QuickGeneSets::Gmt,
                    gmt: Some("data/sets.gmt".into()),
                    min_size: 2,
                    ..QuickEnrichChoices::default()
                },
                comparison: Some(Self::comparison()),
                object: "pathways_r1881".into(),
                tables: vec!["opened_terms".into(), "closed_terms".into()],
                directory: "results".into(),
                regions: Some(sandhill_proto::QuickEnrichRegions {
                    chip: self.chip(),
                    place: "place".into(),
                    promoters_only: false,
                }),
            }),
        }
    }
}

/// The analysis record a finished Find the peaks leaves, for the made-up
/// study: the region counts as its counts input, the run's GTF and
/// nf-core's genome copy.
fn peaks_record(reference: &Path, study: Study) -> Value {
    let samples = PEAK_SAMPLES;
    let group = |s: &str| s.split('_').next().unwrap().to_owned();
    let outputs = serde_json::json!({
        "regions": "results/peaks/regions.bed",
        "library_sizes": "results/peaks/library_sizes.tsv",
        "region_count": 300, "peaks": [], "tracks": [], "ataqv_report": null,
        "genome": {"path": "results/pipeline/genome/genome.fa", "label": "Genome",
                   "sample": null, "group": null, "bytes": 100000}
    });
    let gtf = serde_json::json!({
        "label": "Filtered annotation", "path": reference.join("atacseq/genes.on_assembly.gtf"),
        "source": "made-up.gtf", "sha256": null, "bytes": null, "ready": true
    });
    let atac = serde_json::json!({
        "bwa_index": null, "bwa_version": "0.7.19", "bwa_built_here": false,
        "reference_files": [gtf], "macs_gsize": 100000, "mito_name": null, "samples": [],
        "group_tracks_skipped": false, "outputs": outputs
    });
    let used = serde_json::json!({
        "organism": "human", "release": "50", "genome": "GRCh38.p14", "index": "full",
        "folder": reference.join("full-salmon-2.12.0"), "salmon_version": "2.12.0"
    });
    let pipeline = serde_json::json!({
        "name": "nf-core/atacseq", "release": "2.2.0dev",
        "commit": "73155d2b59d37f521e3f00228d559031d2e7847f",
        "nextflow_version": "26.10.7", "java_version": "21.0.13.1", "container": null,
        "reference": used, "gencode": false, "star_index": null, "star_built_here": false,
        "counts": "results/peaks/region_counts.tsv", "samples": samples, "atac": atac
    });
    let selection: Vec<Value> = samples
        .iter()
        .map(|s| serde_json::json!({"name": s, "included": true, "lanes": []}))
        .collect();
    let assignments: Vec<Value> = samples
        .iter()
        .map(|s| {
            let replicate: u32 = s.rsplit('_').next().unwrap().parse().unwrap();
            serde_json::json!({"sample": s, "group": group(s), "replicate": replicate})
        })
        .collect();
    let reads = serde_json::json!({
        "selection": {"organism": "human", "sample_sheet": null, "samples": selection},
        "reference": null, "tools": [], "counts": "results/peaks/region_counts.tsv",
        "atac": {"assignments": assignments, "needs_confirmation": false,
                 "chip": study.choice()},
        "pipeline": pipeline
    });
    let kind = if study.chip() {
        "chip-cut"
    } else {
        "bulk-atacseq"
    };
    serde_json::json!({
        "version": 1, "kind": kind, "language": "r", "name": "Made-up peaks",
        "inputs": [{"role": "counts", "file": "results/peaks/region_counts.tsv", "sha256": "",
                    "source": "results/peaks/region_counts.tsv", "bytes": 0}],
        "reads": reads,
        "steps": [{"id": "reads", "status": "done"}, {"id": "find-peaks", "status": "done"},
                  {"id": "read-quality", "status": "done"}]
    })
}

/// The made-up study's folder, its peaks found, with nothing run after
/// them.
async fn peaks_project(
    r: &TestR,
    root: &Path,
    name: &str,
    reference: &Path,
    study: Study,
) -> PathBuf {
    let project = root.join(name);
    fs::create_dir_all(project.join("data")).unwrap();
    let fixture = root.join("peaks-fixture.R");
    fs::write(&fixture, PEAKS_FIXTURE).unwrap();
    let made = r
        .script()
        .arg(&fixture)
        .arg(reference)
        .args(study.spike_in().then_some("spike-in"))
        .current_dir(&project)
        .status()
        .await
        .unwrap();
    assert!(made.success(), "the peaks fixture script failed");
    let record = project.join(sandhill_proto::GUIDED_RECORD);
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    fs::write(
        record,
        serde_json::to_vec_pretty(&peaks_record(reference, study)).unwrap(),
    )
    .unwrap();
    project
}

/// Every file under `project`'s `results/`, by its path there.
fn results_of(project: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut folders = vec![project.join("results")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(project).unwrap();
                files.insert(
                    name.to_string_lossy().into_owned(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    files
}

/// The runs `ran` made, twice more in fresh copies of the same study: by hand,
/// then as an agent's approved steps (`docs/design/ai-guide-plan.md`, “Bulk
/// ATAC-seq” and “ChIP-seq, CUT&RUN and CUT&Tag”). They leave the same
/// results, and `steps.R` with the same lines under one note for each step,
/// naming the agent that asked. Both sessions begin each step at the same
/// random numbers: where a figure puts its labels follows them, whoever
/// asked.
async fn an_agents_runs_leave_the_same(
    r: &TestR,
    client: &Client,
    root: &Path,
    reference: &Path,
    study: Study,
    ran: &[(GuidedStepId, QuickRequest, QuickResult)],
) {
    let by_hand = peaks_project(r, root, "Made-up peaks by hand", reference, study).await;
    let nobody = runs_again(client, &by_hand, ran, false).await;
    assert!(nobody.is_empty());
    let project = peaks_project(r, root, "Made-up peaks for an agent", reference, study).await;
    let asked = runs_again(client, &project, ran, true).await;
    left_as_by_hand(&by_hand, &project, &asked, async |_| false).await;
}

/// Two copies of an analysis, `asked`'s steps run for an agent in the
/// second: the same results, and `steps.R` with the same lines under one
/// note for each step, naming the agent that asked. `alike` compares a file
/// whose bytes differ (saved R objects keep the time they were made).
async fn left_as_by_hand(
    by_hand: &Path,
    project: &Path,
    asked: &[(GuidedStepId, &str)],
    alike: impl AsyncFn(&str) -> bool,
) {
    let hand = results_of(by_hand);
    let agents = results_of(project);
    assert!(agents.len() > 8, "{:?}", agents.keys());
    assert!(
        agents.keys().eq(hand.keys()),
        "{:?} not {:?}",
        agents.keys(),
        hand.keys()
    );
    let (mut differ, mut within) = (Vec::new(), 0);
    for (name, bytes) in &agents {
        if hand.get(name) != Some(bytes) {
            if alike(name).await {
                within += 1;
            } else {
                differ.push(name);
            }
        }
    }
    assert!(differ.is_empty(), "not as by hand: {differ:?}");
    eprintln!(
        "{} steps for an agent left the same {} files as by hand, {within} by their contents",
        asked.len(),
        agents.len()
    );

    let lines = |project: &Path| -> Vec<String> {
        fs::read_to_string(project.join("steps.R"))
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let (notes, script): (Vec<String>, Vec<String>) = lines(project)
        .into_iter()
        .partition(|line| line.ends_with("approved in Sandhill"));
    assert_eq!(script, lines(by_hand));
    assert_eq!(notes.len(), asked.len(), "{notes:?}");
    // Single-cell's requests take no choices from the agent, so no line
    // says it proposed any.
    let analysis = sandhill_daemon::quick::guided::read(project).unwrap();
    let did = if analysis.kind == GuidedKind::SingleCell {
        "run asked for"
    } else {
        "choices proposed"
    };
    for (note, (_, agent)) in notes.iter().zip(asked) {
        assert!(
            note.contains(&format!(" · {did} by {agent} (Test Model), ")),
            "{note}"
        );
    }
}

/// Sends `ran`'s requests again in a new session of `project`, a step's
/// together. For an agent the daemon carries them, as it does every step's
/// Run, but for the steps no agent may ask for (single-cell's names) and
/// those whose figures the daemon chooses itself from their tables
/// (`step_runs.rs` has these). The steps an agent asked for, with its name.
async fn runs_again(
    client: &Client,
    project: &Path,
    ran: &[(GuidedStepId, QuickRequest, QuickResult)],
    for_an_agent: bool,
) -> Vec<(GuidedStepId, &'static str)> {
    let folder = project.to_string_lossy().into_owned();
    let _: Value = client
        .call(Call::TrustFolder {
            path: folder.clone(),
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
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let theirs = analysis.agent_steps();
    let mut asked: Vec<(GuidedStepId, &str)> = Vec::new();
    for requests in ran.chunk_by(|one, next| one.0 == next.0) {
        let step = requests[0].0;
        // Requests wait their turn in the session, so this runs first.
        client
            .execute_quietly(&session.id, "set.seed(1)")
            .await
            .unwrap();
        let chooses = sandhill_daemon::quick::step_kept::two_parts(analysis.kind, step);
        if for_an_agent && theirs.contains(&step) && !chooses {
            // Both agents, in turn.
            let agent = ["Claude Code", "Codex"][asked.len() % 2];
            asked.push((step, agent));
            let requests = requests.iter().map(|(_, request, _)| request.clone());
            let run = StepRunStart {
                session: session.id.clone(),
                step: Some(step),
                words: "Running it for an agent…".into(),
                requests: requests.collect(),
                author: Some(sandhill_proto::GuideAuthor {
                    agent: agent.into(),
                    conversation: "one".into(),
                    model: Some("Test Model".into()),
                }),
                ..StepRunStart::default()
            };
            // The window has the steps before it down as done: those that the
            // analyst confirmed, and those sent again below.
            let mut before = sandhill_daemon::quick::guided::read(project).unwrap();
            for earlier in before.steps.iter_mut().take_while(|s| s.id != step) {
                if earlier.status == GuidedStatus::NotRun {
                    earlier.status = GuidedStatus::Done;
                }
            }
            sandhill_daemon::quick::guided::save(project, before).unwrap();
            common::steps::carried(client, &folder, run).await;
            continue;
        }
        for (_, request, before) in requests {
            let call = Call::QuickRun {
                session: session.id.clone(),
                project: folder.clone(),
                request: request.clone(),
                guided_step: Some(step),
            };
            let result: QuickResult = client.call(call).await.unwrap();
            assert!(result.problem.is_none(), "{step:?}: {:?}", result.problem);
            assert_eq!(result.sentence, before.sentence, "{step:?}");
            assert_eq!(result.figures, before.figures, "{step:?}");
        }
    }
    client.shutdown(&session.id).await.unwrap();
    asked
}

/// Two saved cell objects hold the same cells, but for the times Seurat and
/// scop write into them as they run.
const SC_SAME_OBJECT: &str = r"
suppressPackageStartupMessages(library(SeuratObject))
timeless <- function(x) {
  if (inherits(x, 'POSIXt')) return(as.POSIXct(0, origin = '1970-01-01', tz = 'UTC'))
  if (isS4(x)) {
    for (name in slotNames(x)) slot(x, name, check = FALSE) <- timeless(slot(x, name))
  } else if (is.list(x) && !inherits(x, c('data.frame', 'numeric_version'))) {
    x[] <- lapply(x, timeless)
  }
  x
}
files <- commandArgs(trailingOnly = TRUE)
same <- all.equal(timeless(readRDS(files[1L])), timeless(readRDS(files[2L])), tolerance = 0)
if (!isTRUE(same)) stop(paste(same, collapse = '; '))
cat('same')
";

/// Single-cell's steps for an agent in real R leave what they leave by hand
/// (`docs/design/ai-guide-plan.md`, “Single-cell, in R and Python”): on
/// made-up cells of six samples in three conditions, Quality check,
/// Clusters, Markers, Compare conditions and Pathways as an agent's approved
/// runs, and the names saved by hand in both copies.
#[tokio::test]
async fn an_agents_single_cell_runs_leave_the_same_as_by_hand() {
    let dir = common::tempdir().unwrap();
    let test = "single-cell's steps for an agent";
    let Some(r) = compare_r(dir.path(), test).await else {
        return;
    };
    let inputs = dir.path().join("inputs");
    fs::create_dir(&inputs).unwrap();
    offline_sc(&r, &inputs, SC_FIXTURE, &["compare"]).await;
    let names = ["ctrl_1", "ctrl_2", "rec_1", "rec_2", "trt_1", "trt_2"];
    let paths = names.map(|name| inputs.join(name).join(SC_MTX));
    let sheet = inputs.join("samples.csv");
    let (_daemon, client) = r.start(dir.path()).await;
    let by_hand =
        ScProject::create(&client, dir.path(), "Cells by hand", &paths, Some(&sheet)).await;
    let agents = ScProject::create(
        &client,
        dir.path(),
        "Cells for an agent",
        &paths,
        Some(&sheet),
    )
    .await;
    // Its own session starts in `runs_again`.
    client.shutdown(&agents.session).await.unwrap();
    for project in [&by_hand, &agents] {
        // The gene sets are here, so nothing is fetched.
        let gmt = project.path().join(SC_FIXTURE_GMT);
        fs::create_dir_all(gmt.parent().unwrap()).unwrap();
        fs::write(gmt, SC_FIXTURE_SETS).unwrap();
    }

    let samples = sc_samples(&by_hand.read().await, |name| match &name[..3] {
        "ctr" => "control",
        "rec" => "recovery",
        _ => "treated",
    });
    let mut ran: Vec<(GuidedStepId, QuickRequest, QuickResult)> = Vec::new();
    let mut run = async |step, request: QuickRequest| {
        client
            .execute_quietly(&by_hand.session, "set.seed(1)")
            .await
            .unwrap();
        let result = by_hand.quick_for(Some(step), request.clone()).await;
        let result = result.unwrap_or_else(|error| panic!("{}: {error}", step.label()));
        assert!(result.problem.is_none(), "{step:?}: {:?}", result.problem);
        ran.push((step, request, result));
    };
    run(
        GuidedStepId::Quality,
        QuickRequest::ScQuality {
            samples: samples.clone(),
            cutoffs: synthetic_sc_cutoffs(),
            output: SC_FILTERED.into(),
        },
    )
    .await;
    let settings = ScClusterSettings {
        dims: 2,
        resolution: 0.15,
        integrate: false,
    };
    run(
        GuidedStepId::Clusters,
        QuickRequest::ScCluster {
            input: SC_FILTERED.into(),
            settings,
            output: SC_CLUSTERED.into(),
        },
    )
    .await;
    run(
        GuidedStepId::Markers,
        QuickRequest::ScMarkers {
            input: SC_CLUSTERED.into(),
            table: SC_MARKERS.into(),
        },
    )
    .await;
    let annotations = inputs.join("cells.tsv.gz");
    let json = offline_sc(
        &r,
        by_hand.path(),
        SC_ANNOTATE,
        &[SC_CLUSTERED, annotations.to_str().unwrap()],
    )
    .await;
    run(
        GuidedStepId::Names,
        QuickRequest::ScNames {
            input: SC_CLUSTERED.into(),
            names: serde_json::from_slice(&json).unwrap(),
            output: SC_NAMED.into(),
        },
    )
    .await;
    let conditions = ["control", "treated", "recovery"];
    run(
        GuidedStepId::Compare,
        sc_compare(SC_NAMED, SC_PSEUDOBULK, SC_COMPARED, &samples, &conditions),
    )
    .await;
    run(
        GuidedStepId::Pathways,
        sc_pathways(ScPathwaysSettings {
            min_size: 3,
            ..ScPathwaysSettings::default()
        }),
    )
    .await;

    let asked = runs_again(&client, agents.path(), &ran, true).await;
    assert!(
        asked.iter().map(|(step, _)| *step).eq([
            GuidedStepId::Quality,
            GuidedStepId::Clusters,
            GuidedStepId::Markers,
            GuidedStepId::Compare,
            GuidedStepId::Pathways
        ]),
        "{asked:?}"
    );
    left_as_by_hand(by_hand.path(), agents.path(), &asked, async |name| {
        let files = [by_hand.path(), agents.path()].map(|project| project.join(name));
        name.ends_with(".rds")
            && offline_sc(
                &r,
                dir.path(),
                SC_SAME_OBJECT,
                &[files[0].to_str().unwrap(), files[1].to_str().unwrap()],
            )
            .await
            .ends_with(b"same")
    })
    .await;
}

/// The rows of a CSV the R steps wrote, by column name.
fn csv_rows(file: &Path) -> Vec<std::collections::HashMap<String, String>> {
    let text = fs::read_to_string(file).unwrap_or_else(|err| panic!("{}: {err}", file.display()));
    let mut lines = text.lines();
    let split = |line: &str| -> Vec<String> {
        line.split(',')
            .map(|cell| cell.trim_matches('"').to_owned())
            .collect()
    };
    let header = split(lines.next().unwrap());
    lines
        .map(|line| header.iter().cloned().zip(split(line)).collect())
        .collect()
}

/// Bulk ATAC-seq's Guide after the peaks against a real R kernel
/// (Juanjose, 2026-12-06; `docs/design/atacseq-plan.md`, Checks), on the
/// made-up study above. The Quality check takes the usable fragments as
/// library sizes; Nearby genes makes the release's gene table once and
/// names each region's nearest gene (needs ChIPseeker); Find changed
/// regions, with DESeq2 normalised by usable fragments, finds the planted
/// regions and labels them by their nearest gene; Motifs finds the planted
/// motif in the most opened bin from a small list made for the test (the
/// real JASPAR database is never fetched here); Pathways tests the genes
/// near opened and closed regions apart. Steps whose packages are missing
/// are skipped with a message.
#[tokio::test]
async fn bulk_atac_seq_finds_changed_regions_their_genes_and_a_planted_motif() {
    let dir = common::tempdir().unwrap();
    let test = "the ATAC-seq Guide after the peaks";
    let Some(r) = TestR::find(dir.path(), test).await else {
        return;
    };
    let base = r.missing(&PEAKS_PACKAGES).await;
    if !base.is_empty() {
        skips::test(skips::r_packages(base.join(", ")));
        return;
    }
    let nearby_missing = r
        .missing(&["ChIPseeker", "txdbmaker", "rtracklayer", "AnnotationDbi"])
        .await;
    let pathways_missing = r
        .missing(&["PubOmixR", "clusterProfiler", "tibble", "fgsea"])
        .await;

    let reference = dir.path().join("refs/human-50");
    let study = Study::ATAC;
    let project = peaks_project(&r, dir.path(), "Made-up ATAC", &reference, study).await;

    let (_daemon, client) = r.start(dir.path()).await;
    let folder = project.to_string_lossy().into_owned();
    let _: Value = client
        .call(Call::TrustFolder {
            path: folder.clone(),
        })
        .await
        .unwrap();
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert!(
        analysis
            .steps
            .iter()
            .map(|step| step.id)
            .eq(GuidedKind::BulkAtacseq.steps().iter().copied()),
        "phase 2's steps join the record"
    );
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    // Each run, recorded as the app records a step, for the report.
    let ran = std::cell::RefCell::new(Vec::<(GuidedStepId, QuickRequest, QuickResult)>::new());
    let run_for = |guided_step: Option<GuidedStepId>, request: QuickRequest| {
        let call = client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request: request.clone(),
            guided_step,
        });
        let ran = &ran;
        async move {
            let result = call.await;
            if let Ok(done) = &result {
                let step = guided_step.unwrap_or(GuidedStepId::Quality);
                ran.borrow_mut().push((step, request, done.clone()));
            }
            result
        }
    };

    // The region counts load as counts, named by their region IDs.
    let loaded = run_for(
        None,
        QuickRequest::Load {
            file: sandhill_proto::ATAC_COUNTS.into(),
            sheet: None,
            name: "region_counts".into(),
        },
    )
    .await
    .unwrap();
    let table = loaded.table.expect("the region counts");
    assert_eq!(table.recognition.kind, QuickTableKind::Counts);
    assert_eq!(table.recognition.gene.as_deref(), Some("region_id"));

    // Quality check: usable fragments as library sizes, the part in
    // regions inside each bar.
    let quality = study.quality();
    let checked = run_for(
        Some(GuidedStepId::Quality),
        QuickRequest::Quality {
            table: "region_counts".into(),
            settings: Box::new(quality.clone()),
        },
    )
    .await
    .unwrap();
    let checks: Vec<GuidedCheck> = serde_json::from_value(checked.facts["checks"].clone()).unwrap();
    assert!(
        checks
            .iter()
            .any(|check| check.outcome == GuidedOutcome::Pass
                && check.text == "Library sizes are similar: 1.7 to 2.4 million usable fragments."),
        "{checks:?}"
    );
    let drawn = run_for(
        Some(GuidedStepId::Quality),
        QuickRequest::Plot {
            plot: QuickPlot::LibrarySizes,
            table: "region_counts".into(),
            settings: Box::new(quality),
            output: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(drawn.figures.len(), 1, "{drawn:?}");
    assert_png(&project, &drawn.figures[0].file);

    // Nearby genes: the gene table is made once, beside BWA's index.
    let nearby_ran = nearby_missing.is_empty();
    if nearby_ran {
        let nearby = study.nearby();
        let found = run_for(Some(GuidedStepId::NearbyGenes), nearby.clone())
            .await
            .unwrap();
        assert_eq!(found.facts["regions"], 300, "{:?}", found.facts);
        assert!(found.facts["genes"].as_u64().unwrap() <= 40);
        assert_eq!(found.facts["gene_table_built"], true);
        assert!(
            found
                .sentence
                .as_deref()
                .unwrap()
                .starts_with("300 regions near ")
        );
        assert_eq!(found.figures.len(), 2, "{:?}", found.figures);
        for figure in &found.figures {
            assert_png(&project, &figure.file);
        }
        let receipt = reference.join("chipseeker-genes/genes.json");
        assert!(receipt.is_file(), "the gene table is kept with a receipt");
        let rows = csv_rows(&project.join("results/nearby/regions_nearby.csv"));
        assert_eq!(rows.len(), 300);
        assert_eq!(rows[0]["nearest_gene"], "GENE01", "{:?}", rows[0]);
        let again = run_for(Some(GuidedStepId::NearbyGenes), nearby)
            .await
            .unwrap();
        assert_eq!(again.facts["gene_table_built"], false, "made once");
    } else {
        skips::part(
            "Nearby genes and Pathways",
            skips::r_packages(nearby_missing.join(", ")),
        );
    }

    // Find changed regions: DESeq2 normalised by the usable fragments.
    let differential = study.changed();
    let found = run_for(Some(GuidedStepId::Changed), differential)
        .await
        .unwrap();
    let methods = found.differential[0]
        .info
        .methods
        .clone()
        .unwrap_or_default();
    assert!(
        methods.contains("normalised by each sample's usable fragments"),
        "{methods}"
    );
    let rows = csv_rows(&project.join("results/changed_r1881.csv"));
    let called = |row: &std::collections::HashMap<String, String>, sign: f64| {
        let fc: f64 = row["log2FoldChange"].parse().unwrap_or(0.0);
        let padj: f64 = row["padj"].parse().unwrap_or(1.0);
        padj < 0.05 && sign * fc > 1.0
    };
    let opened = rows[..60].iter().filter(|row| called(row, 1.0)).count();
    // R's 180 + seq(3, 120, by = 6), counted from zero.
    let closed = (182..300)
        .step_by(6)
        .filter(|&i| called(&rows[i], -1.0))
        .count();
    let wrong = rows
        .iter()
        .enumerate()
        .filter(|(i, row)| {
            *i >= 60
                && !(*i >= 182 && (*i - 182) % 6 == 0)
                && (called(row, 1.0) || called(row, -1.0))
        })
        .count();
    assert!(opened >= 50, "{opened} of 60 planted opened regions found");
    assert!(closed >= 15, "{closed} of 20 planted closed regions found");
    assert!(wrong <= 5, "{wrong} unchanged regions called changed");
    if nearby_ran {
        assert_eq!(rows[0]["nearest_gene"], "GENE01");
        assert!(rows[0].contains_key("place") && rows[0].contains_key("distance_to_start"));
    }
    for (plot, name) in [(QuickPlot::Ma, "ma"), (QuickPlot::Volcano, "volcano")] {
        let drawn = run_for(
            Some(GuidedStepId::Changed),
            study.plot(plot, QuickCutoffs::default()),
        )
        .await
        .unwrap();
        let [figure] = drawn.figures.as_slice() else {
            panic!("expected one {name} figure: {:?}", drawn.figures);
        };
        assert_png(&project, &figure.file);
        if plot == QuickPlot::Volcano && nearby_ran {
            // Many regions share a nearest gene: each gene is labelled
            // once, and only at a changed region.
            let labels: Vec<&str> = drawn.facts["labels"]
                .as_array()
                .unwrap_or_else(|| panic!("{:?}", drawn.facts))
                .iter()
                .map(|label| label.as_str().unwrap())
                .collect();
            assert!(!labels.is_empty() && labels.len() <= 20, "{labels:?}");
            let mut unique = labels.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), labels.len(), "one label per gene: {labels:?}");
            for label in &labels {
                assert!(
                    rows.iter().any(|row| row["nearest_gene"] == *label
                        && (called(row, 1.0) || called(row, -1.0))),
                    "{label} labels a changed region"
                );
            }
        }
    }

    // Nothing past the cutoffs (Q1228, Q1231): the heat map has nothing to
    // show, said as a result with no problem, so the step still finishes.
    // Called directly: the report's runs stay as the app records them.
    let none: QuickResult = client
        .call(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request: study.plot(
                QuickPlot::ResultsHeatmap,
                QuickCutoffs {
                    padj: 1e-300,
                    lfc: 20.0,
                },
            ),
            guided_step: Some(GuidedStepId::Changed),
        })
        .await
        .unwrap();
    assert!(none.problem.is_none(), "{:?}", none.problem);
    assert!(none.figures.is_empty(), "{:?}", none.figures);
    assert_eq!(none.facts["nothing_changed"], true, "{:?}", none.facts);

    // Motifs: the planted motif stands out in the most opened bin.
    let motifs = run_for(Some(GuidedStepId::Motifs), study.motifs())
        .await
        .unwrap();
    let sentence = motifs.sentence.clone().unwrap_or_default();
    assert!(
        sentence.starts_with("Most opened: PLANTED motifs"),
        "{sentence}"
    );
    // Five bins of changed regions and the unchanged ones between them.
    let bins = motifs.facts["bins"].as_array().unwrap();
    assert_eq!(bins.len(), 6, "{:?}", motifs.facts);
    assert_eq!(bins[2]["label"], "unchanged");
    assert!(
        project
            .join("results/motifs/motifs_r1881/enriched_motifs.csv")
            .is_file()
    );
    assert!(
        !project.join(sandhill_proto::JASPAR_FILE).exists(),
        "nothing downloaded"
    );
    // Motifs by bin, the bins, and Motifs against the genome (Q903-Q908)
    // with its own table.
    assert_eq!(motifs.figures.len(), 3, "{:?}", motifs.figures);
    for figure in &motifs.figures {
        assert_png(&project, &figure.file);
    }
    assert!(
        project
            .join("results/motifs/motifs_r1881/motifs_vs_genome.csv")
            .is_file()
    );
    assert_eq!(
        motifs.tables.first().map(|table| table.file.as_str()),
        Some("results/motifs/motifs_r1881/motifs_vs_genome.csv")
    );
    assert!(motifs.facts["genome"]["regions"].as_u64().unwrap() > 0);

    // Fewer than 10 changed (Q1232): no bins, every region against the
    // genome, and the step says why. Called directly, as above.
    let QuickRequest::AtacMotifs { table, settings } = ran
        .borrow()
        .iter()
        .rev()
        .find_map(|(_, request, _)| {
            matches!(request, QuickRequest::AtacMotifs { .. }).then(|| request.clone())
        })
        .unwrap()
    else {
        unreachable!()
    };
    let mut strict = settings.clone();
    strict.cutoffs = QuickCutoffs {
        padj: 1e-300,
        lfc: 20.0,
    };
    strict.output = "motifs_none".into();
    let alone: QuickResult = client
        .call(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request: QuickRequest::AtacMotifs {
                table,
                settings: strict,
            },
            guided_step: Some(GuidedStepId::Motifs),
        })
        .await
        .unwrap();
    assert!(alone.problem.is_none(), "{:?}", alone.problem);
    assert_eq!(alone.facts["genome_only"], true, "{:?}", alone.facts);
    assert_eq!(alone.facts["changed"], 0);
    let said = alone.sentence.clone().unwrap_or_default();
    assert!(
        said.starts_with("No regions changed, so the changed regions weren't tested in bins"),
        "{said}"
    );
    assert!(alone.table.is_none(), "no bins' table: {:?}", alone.table);
    assert_eq!(
        alone.tables.first().map(|table| table.file.as_str()),
        Some("results/motifs/motifs_none/motifs_vs_genome.csv")
    );
    assert!(alone.figures.len() <= 1, "{:?}", alone.figures);
    assert!(alone.facts["genome"]["regions"].as_u64().unwrap() > 0);

    // Pathways: the genes near opened regions, apart from those near
    // closed ones, against every gene near a tested region.
    if nearby_ran && pathways_missing.is_empty() {
        let enriched = run_for(Some(GuidedStepId::Pathways), study.pathways())
            .await
            .unwrap();
        assert!(
            enriched.facts["up_genes"].as_u64().unwrap() >= 5,
            "{:?}",
            enriched.facts
        );
        let opened_terms = fs::read_to_string(project.join("results/opened_terms.csv")).unwrap();
        assert!(opened_terms.contains("OPENED_SET"), "{opened_terms}");
        let methods = enriched.facts["methods"].as_str().unwrap();
        assert!(methods.contains("nearest to opened regions"), "{methods}");
    } else if nearby_ran {
        skips::part("Pathways", skips::r_packages(pathways_missing.join(", ")));
    }

    // The report, its page, the slides and the scripts, from what the steps
    // saved (docs/design/report-slides-plan.md).
    let mut analysis: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let ran = ran.take();
    an_agents_runs_leave_the_same(&r, &client, dir.path(), &reference, study, &ran).await;
    for (id, request, result) in ran {
        let step = analysis.steps.iter_mut().find(|s| s.id == id).unwrap();
        step.status = GuidedStatus::Done;
        if !step.requests.contains(&request) {
            step.requests.push(request);
        }
        for figure in result.figures {
            if !step.figures.iter().any(|f| f.file == figure.file) {
                step.outputs.push(figure.file.clone());
                step.figures.push(figure);
            }
        }
        if let Some(methods) = result.facts["methods"].as_str() {
            step.methods = Some(methods.to_owned());
        }
        // Motifs' facts by comparison, as the window keeps them: the figure
        // against the genome is drawn again from what they say.
        if id == GuidedStepId::Motifs {
            let mut entry = result.facts;
            entry["table"] = "motifs_r1881".into();
            step.facts = serde_json::json!({ "comparisons": [entry] });
        }
    }
    let changed = analysis
        .steps
        .iter_mut()
        .find(|s| s.id == GuidedStepId::Changed)
        .unwrap();
    changed.outputs.push("results/changed_r1881.csv".into());
    client
        .call::<Value>(Call::GuidedSave {
            project: folder.clone(),
            analysis: Box::new(analysis),
        })
        .await
        .unwrap();
    let render = can_render(&r, "the ATAC-seq report").await;
    let written: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render,
        })
        .await
        .unwrap();
    assert_report_files(&project, &written, render);
}

/// The steps after the peaks of a ChIP-seq, CUT&RUN or CUT&Tag analysis,
/// run by hand and then for an agent on the made-up study
/// (`docs/design/ai-guide-plan.md`, “ChIP-seq, CUT&RUN and CUT&Tag”): the
/// analysis's own steps, in its own words, and the same files whoever
/// asked. What the run by hand made, by step.
async fn chip_guide_runs_the_same(
    test: &str,
    study: Study,
) -> Option<Vec<(GuidedStepId, QuickRequest, QuickResult)>> {
    use GuidedStepId::*;
    let dir = common::tempdir().unwrap();
    let r = TestR::find(dir.path(), test).await?;
    let missing = r.missing(&PEAKS_PACKAGES).await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return None;
    }
    let reference = dir.path().join("refs/human-50");
    let project = peaks_project(&r, dir.path(), "Made-up peaks", &reference, study).await;
    let folder = project.to_string_lossy().into_owned();
    let (_daemon, client) = r.start(dir.path()).await;
    let _: Value = client
        .call(Call::TrustFolder {
            path: folder.clone(),
        })
        .await
        .unwrap();
    let analysis: GuidedAnalysis = client
        .call(Call::GuidedRead {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let load = QuickRequest::Load {
        file: sandhill_proto::ATAC_COUNTS.into(),
        sheet: None,
        name: "region_counts".into(),
    };
    let plot = |plot| study.plot(plot, QuickCutoffs::default());
    // The steps an agent is offered here, and no other.
    let mut requests = vec![(Quality, load)];
    for step in analysis.agent_steps() {
        requests.extend(
            match step {
                Quality => vec![
                    QuickRequest::Quality {
                        table: "region_counts".into(),
                        settings: Box::new(study.quality()),
                    },
                    QuickRequest::Plot {
                        plot: QuickPlot::LibrarySizes,
                        table: "region_counts".into(),
                        settings: Box::new(study.quality()),
                        output: None,
                    },
                ],
                NearbyGenes => vec![study.nearby()],
                Changed => vec![
                    study.changed(),
                    plot(QuickPlot::Ma),
                    plot(QuickPlot::Volcano),
                ],
                Motifs => vec![study.motifs()],
                Pathways => vec![study.pathways()],
                other => panic!("{other:?} is not an agent's"),
            }
            .into_iter()
            .map(|request| (step, request)),
        );
    }
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let mut ran = Vec::new();
    for (step, request) in requests {
        let result: QuickResult = client
            .call(Call::QuickRun {
                session: session.id.clone(),
                project: folder.clone(),
                request: request.clone(),
                guided_step: Some(step),
            })
            .await
            .unwrap();
        assert!(result.problem.is_none(), "{step:?}: {:?}", result.problem);
        ran.push((step, request, result));
    }
    client.shutdown(&session.id).await.unwrap();
    an_agents_runs_leave_the_same(&r, &client, dir.path(), &reference, study, &ran).await;
    Some(ran)
}

/// The words a step's run gave: its sentence and its methods.
fn said(ran: &[(GuidedStepId, QuickRequest, QuickResult)], step: GuidedStepId) -> String {
    ran.iter()
        .filter(|(id, _, _)| *id == step)
        .flat_map(|(_, _, result)| {
            let info = result.differential.first();
            [
                result.sentence.clone(),
                result.facts["methods"].as_str().map(str::to_owned),
                info.and_then(|found| found.info.methods.clone()),
            ]
        })
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

/// CUT&RUN of a transcription factor with *E. coli* DNA named: every step
/// ATAC-seq has, normalised by the spike-in (Q1218), its peaks gained and
/// lost.
#[tokio::test]
async fn a_cut_and_run_guide_with_a_spike_in_runs_the_same_for_an_agent() {
    let study = Study(Some((
        ChipMethod::CutRun,
        ChipTarget::Factor,
        ChipSpikeIn::EColi,
    )));
    let test = "CUT&RUN's Guide after the peaks";
    let Some(ran) = chip_guide_runs_the_same(test, study).await else {
        return;
    };
    let changed = said(&ran, GuidedStepId::Changed);
    assert!(changed.contains("E. coli spike-in"), "{changed}");
    let motifs = said(&ran, GuidedStepId::Motifs);
    assert!(
        motifs.starts_with("Most gained: PLANTED motifs"),
        "{motifs}"
    );
    assert!(said(&ran, GuidedStepId::Pathways).contains("gained peaks"));
}

/// ChIP-seq of a wide histone mark: no Motifs (Q981), and Nearby genes says
/// the genes each peak covers.
#[tokio::test]
async fn a_histone_marks_guide_runs_the_same_for_an_agent() {
    let study = Study(Some((
        ChipMethod::ChipSeq,
        ChipTarget::BroadMark,
        ChipSpikeIn::None,
    )));
    let test = "a histone mark's Guide after the peaks";
    let Some(ran) = chip_guide_runs_the_same(test, study).await else {
        return;
    };
    assert!(ran.iter().all(|(step, _, _)| *step != GuidedStepId::Motifs));
    let changed = said(&ran, GuidedStepId::Changed);
    assert!(changed.contains("usable fragments"), "{changed}");
    assert!(said(&ran, GuidedStepId::Pathways).contains("gained peaks"));
}

/// RT-qPCR's Compare groups through the daemon in a real R session
/// (`docs/design/western-qpcr-plan.md`, phase 2): the samples' table read
/// in, the tests run with the fold changes' file filled in by the daemon,
/// and the targets' figure saved under Compare groups' own name, ready for
/// its options. Juanjose's packages are never read: the user and site
/// libraries are an empty folder (Homebrew's site library holds his), so
/// the packages come from a private test library named by `R_LIBS`. Skips
/// without IRkernel or ggplot2 there (the tests are the engine's, R's own).
#[tokio::test]
async fn rtqpcr_compares_its_groups_in_a_real_r_session() {
    use sandhill_proto::{
        GUIDED_RECORD, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStep, ImageComparison,
        QPCR_FOLD_CHANGES, QPCR_SAMPLES, QpcrCompareSettings, QpcrPlotSettings, QuickPlot,
        QuickRequest, QuickResult, QuickSettings,
    };
    let dir = common::tempdir().unwrap();
    let Some(found) = TestR::find(dir.path(), "RT-qPCR's Compare groups").await else {
        return;
    };
    let empty = dir.path().join("no-user-library");
    fs::create_dir(&empty).unwrap();
    let r = TestR {
        user_libs: empty.clone().into_os_string(),
        site_libs: Some(empty.into_os_string()),
        ..found
    };
    let missing = r.missing(&["IRkernel", "ggplot2", "jsonlite"]).await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return;
    }
    let project = dir.path().join("project");
    fs::create_dir_all(project.join(".sandhill")).unwrap();
    fs::create_dir_all(project.join("results/qpcr")).unwrap();
    let analysis = GuidedAnalysis {
        version: 1,
        kind: GuidedKind::Rtqpcr,
        language: GuidedLanguage::R,
        name: "Made-up qPCR".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: Some(Box::default()),
        blots: None,
        geo_symbol_package: None,
        steps: GuidedKind::Rtqpcr
            .steps()
            .iter()
            .map(|id| GuidedStep::new(*id))
            .collect(),
        report_file: None,
        report_sha256: None,
        design: None,
        figure_colours: None,
    };
    fs::write(
        project.join(GUIDED_RECORD),
        serde_json::to_string(&analysis).unwrap(),
    )
    .unwrap();
    // Made-up relative expression, no species: KLK3 32 times higher.
    let mut table = String::from("sample\tgroup\tblock\ttarget\trelative_log2\n");
    for (sample, group, value) in [
        ("V1", "Vehicle", -5.1),
        ("V2", "Vehicle", -4.9),
        ("V3", "Vehicle", -5.0),
        ("R1", "R1881", 0.05),
        ("R2", "R1881", -0.1),
        ("R3", "R1881", 0.08),
    ] {
        table.push_str(&format!("{sample}\t{group}\t\tKLK3\t{value}\n"));
    }
    fs::write(project.join(QPCR_SAMPLES), table).unwrap();
    let (mut daemon, client) = r.start(dir.path()).await;
    let folder = project.to_str().unwrap().to_string();
    client.trust_folder(&folder).await.unwrap();
    let session = client.start_session("ir", Some(&folder)).await.unwrap().id;
    let run = |request: QuickRequest| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.clone(),
            project: folder.clone(),
            request,
            guided_step: Some(GuidedStepId::CompareGroups),
        })
    };
    let levels = vec!["Vehicle".to_string(), "R1881".to_string()];
    run(QuickRequest::Load {
        file: QPCR_SAMPLES.into(),
        sheet: None,
        name: "qpcr_samples".into(),
    })
    .await
    .unwrap();
    let compared = run(QuickRequest::QpcrCompare {
        table: "qpcr_samples".into(),
        settings: Box::new(QpcrCompareSettings {
            output: "qpcr_fold_changes".into(),
            file: String::new(),
            comparison: ImageComparison {
                reference: Some("Vehicle".into()),
                ..ImageComparison::default()
            },
            group_levels: levels.clone(),
            blots: false,
        }),
    })
    .await
    .unwrap();
    assert!(
        compared
            .sentence
            .as_deref()
            .is_some_and(|s| s.starts_with("KLK3 is 32 times Vehicle with R1881")),
        "{:?}",
        compared.sentence
    );
    assert_eq!(compared.facts["rows"][0]["test"], "Welch's t-test");
    assert!(
        compared.facts["methods"]
            .as_str()
            .unwrap()
            .contains("Welch's t-test")
    );
    assert!(project.join(QPCR_FOLD_CHANGES).is_file());
    assert!(project.join("results/qpcr/prism/KLK3.csv").is_file());
    let drawn = run(QuickRequest::Plot {
        plot: QuickPlot::QpcrByGroup,
        table: "qpcr_samples".into(),
        settings: Box::new(QuickSettings {
            group_levels: levels,
            groups: vec![
                ("V1".into(), "Vehicle".into()),
                ("R1".into(), "R1881".into()),
            ],
            qpcr: Some(Box::new(QpcrPlotSettings {
                reference: Some("Vehicle".into()),
                tests: Some("qpcr_fold_changes".into()),
                ..QpcrPlotSettings::default()
            })),
            ..QuickSettings::default()
        }),
        output: None,
    })
    .await
    .unwrap();
    assert!(drawn.problem.is_none(), "{:?}", drawn.problem);
    let figure = drawn.figures.first().expect("the targets' figure");
    assert_eq!(figure.file, "results/figures/compare-groups-by-group.png");
    assert_eq!(figure.label, "Each target, by group");
    assert_eq!(figure.plot, Some(QuickPlot::QpcrByGroup));
    assert_png(&project, &figure.file);
    client.shutdown(&session).await.unwrap();
    daemon.kill().await.unwrap();
}

/// A Western blot's Normalise figure and Compare groups in a real R
/// session (`docs/design/western-qpcr-plan.md`, phase 4): the loading
/// figure saved under Normalise's name, the blots' tests written to
/// `results/blots/compare.tsv` by the daemon's path, and the proteins'
/// figure with each blot on one scale. Packages as RT-qPCR's test: never
/// Juanjose's; skips without IRkernel or ggplot2.
#[tokio::test]
async fn a_western_blot_normalises_and_compares_in_a_real_r_session() {
    use sandhill_proto::{
        BLOTS_COMPARE, BLOTS_LOADING, BLOTS_SAMPLES, GUIDED_RECORD, GuidedAnalysis, GuidedKind,
        GuidedLanguage, GuidedStep, ImageComparison, QpcrCompareSettings, QpcrPlotSettings,
        QuickPlot, QuickRequest, QuickResult, QuickSettings,
    };
    let dir = common::tempdir().unwrap();
    let Some(found) = TestR::find(dir.path(), "Western blot's Compare groups").await else {
        return;
    };
    let empty = dir.path().join("no-user-library");
    fs::create_dir(&empty).unwrap();
    let r = TestR {
        user_libs: empty.clone().into_os_string(),
        site_libs: Some(empty.into_os_string()),
        ..found
    };
    let missing = r.missing(&["IRkernel", "ggplot2", "jsonlite"]).await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return;
    }
    let project = dir.path().join("project");
    fs::create_dir_all(project.join(".sandhill")).unwrap();
    fs::create_dir_all(project.join("results/blots")).unwrap();
    let analysis = GuidedAnalysis {
        version: 1,
        kind: GuidedKind::WesternBlot,
        language: GuidedLanguage::R,
        name: "Made-up blots".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: None,
        blots: Some(Box::default()),
        geo_symbol_package: None,
        steps: GuidedKind::WesternBlot
            .steps()
            .iter()
            .map(|id| GuidedStep::new(*id))
            .collect(),
        report_file: None,
        report_sha256: None,
        design: None,
        figure_colours: None,
    };
    fs::write(
        project.join(GUIDED_RECORD),
        serde_json::to_string(&analysis).unwrap(),
    )
    .unwrap();
    // Two blots, each one experiment, with its own level: PSA 8 times
    // higher with R1881 on both. No species.
    let mut table =
        String::from("sample\tgroup\tblock\tblot\ttarget\trelative_log2\tlanes\tdivided_by\n");
    let mut loading = String::from(
        "membrane\tlane\tsample\tgroup\ttotal\ttotal_share\thousekeeping\thousekeeping_volume\thousekeeping_share\thousekeeping_saturated\tflattened\n",
    );
    for (i, (sample, group, blot, value)) in [
        ("V1", "Vehicle", 1, -5.0),
        ("R1", "R1881", 1, -2.0),
        ("V2", "Vehicle", 1, -5.1),
        ("R2", "R1881", 1, -2.1),
        ("V3", "Vehicle", 2, -2.0),
        ("R3", "R1881", 2, 1.1),
        ("V4", "Vehicle", 2, -1.9),
        ("R4", "R1881", 2, 0.9),
    ]
    .into_iter()
    .enumerate()
    {
        table.push_str(&format!(
            "{sample}\t{group}\t{}\tblot {blot}\tPSA\t{value}\t1\ttotal protein\n",
            i / 2 + 1
        ));
        loading.push_str(&format!(
            "{blot}\t{}\t{sample}\t{group}\t{}\t{}\t\t\t\tfalse\tfalse\n",
            i % 4 + 1,
            40000 + i * 500,
            1.0 + (i as f64 - 3.5) * 0.02
        ));
    }
    fs::write(project.join(BLOTS_SAMPLES), table).unwrap();
    fs::write(project.join(BLOTS_LOADING), loading).unwrap();
    let (mut daemon, client) = r.start(dir.path()).await;
    let folder = project.to_str().unwrap().to_string();
    client.trust_folder(&folder).await.unwrap();
    let session = client.start_session("ir", Some(&folder)).await.unwrap().id;
    let run = |request: QuickRequest, step: GuidedStepId| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.clone(),
            project: folder.clone(),
            request,
            guided_step: Some(step),
        })
    };
    let levels = vec!["Vehicle".to_string(), "R1881".to_string()];
    let settings = |measure: bool, tests: Option<&str>| {
        Box::new(QuickSettings {
            group_levels: levels.clone(),
            groups: vec![
                ("V1".into(), "Vehicle".into()),
                ("R1".into(), "R1881".into()),
            ],
            qpcr: Some(Box::new(QpcrPlotSettings {
                reference: Some("Vehicle".into()),
                tests: tests.map(str::to_owned),
                measure: measure.then(|| "Band ÷ total protein".to_string()),
                ..QpcrPlotSettings::default()
            })),
            ..QuickSettings::default()
        })
    };
    run(
        QuickRequest::Load {
            file: BLOTS_LOADING.into(),
            sheet: None,
            name: "blot_loading".into(),
        },
        GuidedStepId::Normalise,
    )
    .await
    .unwrap();
    let drawn = run(
        QuickRequest::Plot {
            plot: QuickPlot::BlotLoading,
            table: "blot_loading".into(),
            settings: settings(false, None),
            output: None,
        },
        GuidedStepId::Normalise,
    )
    .await
    .unwrap();
    assert!(drawn.problem.is_none(), "{:?}", drawn.problem);
    let figure = drawn.figures.first().expect("the loading figure");
    assert_eq!(figure.file, "results/figures/normalise-loading.png");
    assert_png(&project, &figure.file);
    run(
        QuickRequest::Load {
            file: BLOTS_SAMPLES.into(),
            sheet: None,
            name: "blot_samples".into(),
        },
        GuidedStepId::CompareGroups,
    )
    .await
    .unwrap();
    let compared = run(
        QuickRequest::QpcrCompare {
            table: "blot_samples".into(),
            settings: Box::new(QpcrCompareSettings {
                output: "blot_compare".into(),
                file: String::new(),
                comparison: ImageComparison {
                    reference: Some("Vehicle".into()),
                    test: sandhill_proto::ImageGroupTest::Blocked,
                    ..ImageComparison::default()
                },
                group_levels: levels.clone(),
                blots: true,
            }),
        },
        GuidedStepId::CompareGroups,
    )
    .await
    .unwrap();
    assert!(
        compared
            .sentence
            .as_deref()
            .is_some_and(|s| s.starts_with("PSA is 7.9 times Vehicle with R1881 (95% interval 6.8 to 9.0, p < 0.0001). 4 experiments in each group")),
        "{:?}",
        compared.sentence
    );
    assert_eq!(compared.facts["rows"][0]["test"], "Blocked ANOVA, Dunnett");
    assert!(project.join(BLOTS_COMPARE).is_file());
    assert!(project.join("results/blots/prism/PSA.csv").is_file());
    let drawn = run(
        QuickRequest::Plot {
            plot: QuickPlot::QpcrByGroup,
            table: "blot_samples".into(),
            settings: settings(true, Some("blot_compare")),
            output: None,
        },
        GuidedStepId::CompareGroups,
    )
    .await
    .unwrap();
    assert!(drawn.problem.is_none(), "{:?}", drawn.problem);
    assert_png(&project, &drawn.figures[0].file);
    client.shutdown(&session).await.unwrap();
    daemon.kill().await.unwrap();
}

#[tokio::test]
async fn differential_design_checks_stop_before_r_and_valid_designs_reach_it() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "differential design checks").await else {
        return;
    };
    let missing = r.missing(&["IRkernel", "jsonlite"]).await;
    if !missing.is_empty() {
        skips::test(skips::r_packages(missing.join(", ")));
        return;
    }
    let project = dir.path().join("project");
    fs::create_dir(&project).unwrap();
    let (_daemon, client) = r.start(dir.path()).await;
    client
        .trust_folder(project.to_str().unwrap())
        .await
        .unwrap();
    let session = client
        .start_session("ir", project.to_str())
        .await
        .unwrap()
        .id;
    let samples: Vec<_> = (1..=8).map(|i| format!("Human_{i:02}")).collect();
    let factor = |name: &str, levels: [&str; 8]| {
        QuickFactor::from_pairs(
            name.into(),
            samples
                .iter()
                .cloned()
                .zip(levels.map(str::to_owned))
                .collect(),
        )
    };
    let design = QuickDeDesign {
        formula: "~ condition + treatment".into(),
        factors: vec![
            factor(
                "condition",
                [
                    "Control", "Control", "Control", "Control", "siZeb2os", "siZeb2os", "siZeb2os",
                    "siZeb2os",
                ],
            ),
            factor(
                "treatment",
                [
                    "dex", "dex", "vehicle", "vehicle", "dex", "dex", "vehicle", "vehicle",
                ],
            ),
            factor("clone", ["a", "a", "a", "a", "b", "b", "b", "b"]),
        ],
        numeric: None,
        combined: None,
    };
    let request = |design| Call::QuickRun {
        session: session.clone(),
        project: project.to_string_lossy().into_owned(),
        guided_step: None,
        request: QuickRequest::DeCoefficients {
            samples: samples.clone(),
            design: Box::new(design),
            batch: QuickDeBatch::None,
        },
    };
    let mut blocked = design.clone();
    blocked.formula = "~ condition + clone".into();
    let result: QuickResult = client.call(request(blocked.clone())).await.unwrap();
    assert!(
        result
            .problem
            .unwrap()
            .message
            .contains("split the samples into the same groups")
    );
    assert!(!project.join("steps.R").exists());
    let result: QuickResult = client.call(request(design)).await.unwrap();
    assert!(result.problem.is_none(), "{result:?}");
    assert_eq!(result.coefficients.len(), 2);

    // The app leaves parenthesized terms to R. Its own error stays plain.
    blocked.formula = "~ (condition + clone)".into();
    let failure = client
        .call::<QuickResult>(request(blocked))
        .await
        .unwrap_err();
    assert!(
        format!("{failure:#}").contains("some sample factors always go together"),
        "{failure:#}"
    );
}

#[tokio::test]
async fn sample_size_real_r() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "sample size").await else {
        return;
    };
    let (_daemon, client) = r.start(dir.path()).await;
    let folder: String = client
        .call(Call::GuidedCreatePlan {
            kind: GuidedKind::SampleSize,
            parent: dir.path().display().to_string(),
            name: "Planning".into(),
        })
        .await
        .unwrap();
    client.trust_folder(&folder).await.unwrap();
    let session = client
        .call::<SessionInfo>(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap()
        .id;
    let project = ScProject {
        client: &client,
        folder,
        session,
    };
    let mut analysis = project.read().await;
    assert_eq!(analysis.step_order(), &[GuidedStepId::Quality]);
    let request = QuickRequest::SampleSize {
        plan: serde_json::json!({"unit":"animal","purpose":"next","design":"independent","source":"Synthetic pilot","outcome":"Area","spread":"sd","delta":"10","sd":"10","loss":"10","alpha":"5","power":"80","fixed":"12"}),
    };
    analysis.steps[0].facts = serde_json::json!({"draft":{"delta":"10"}});
    project.save(analysis).await;
    assert_eq!(project.read().await.steps[0].facts["draft"]["delta"], "10");
    common::steps::carried(
        &client,
        &project.folder,
        StepRunStart {
            session: project.session.clone(),
            step: Some(GuidedStepId::Quality),
            words: "Calculating sample size…".into(),
            requests: vec![request],
            ..Default::default()
        },
    )
    .await;
    assert_eq!(project.read().await.steps[0].facts["total"], 38);
    assert_eq!(project.read().await.steps[0].facts["n"], 17);
    for (design, mode, total) in [("qpcr", "automatic", 38), ("blot", "blocked", 24)] {
        let pilot = if design == "qpcr" {
            "a A X 1 0;b A X 2 1;c A X 3 2;d B X 1 0;e B X 2 1;f B X 3 2"
        } else {
            "a A X 1 1;b A X 2 2;c A X 3 3;d B X 1 1;e B X 2 3;f B X 3 5"
        };
        let table = format!(
            "sample\tgroup\ttarget\tblock\trelative_log2\n{}",
            pilot.replace(' ', "\t").replace(';', "\n")
        );
        let plan = serde_json::json!({"design":design,"mode":mode,"across":"holm","purpose":"next","unit":"animal","confirm":"samples","pilot":table,"source":"Synthetic","power":"80","alpha":"5","loss":"10","fixed":"17","spread":"estimate","fold":"2","capacity":"1","pairs":""});
        common::steps::carried(
            &client,
            &project.folder,
            StepRunStart {
                session: project.session.clone(),
                step: Some(GuidedStepId::Quality),
                words: "Calculating sample size…".into(),
                requests: vec![QuickRequest::SampleSize { plan }],
                ..Default::default()
            },
        )
        .await;
        let facts = &project.read().await.steps[0].facts;
        assert_eq!(facts["total"], total);
        assert_eq!(facts["small"], true);
    }
    for (design, package) in [("visits", "nlme"), ("batch", "mvtnorm")] {
        if !r.missing(&[package]).await.is_empty() {
            skips::part(design, skips::r_packages(package));
            continue;
        }
        let plan = serde_json::json!({"design":design,"purpose":"next","unit":"animal","outcome":"Flow","source":"Synthetic","power":"80","alpha":"5","loss":"10","fixed":"20","sd":"10","rho":"0.5","days":"0,7,14","first":"10,20,30","second":"10,25,40","focus":"pace","gaps":"none","goal":"all","count":"2","name1":"Area","name2":"Weight","day1":"14","day2":"14","use1":"share","use2":"share","diff1":"10","diff2":"12.1","spread1":"10","spread2":"10","fail1":"0","fail2":"0"});
        common::steps::carried(
            &client,
            &project.folder,
            StepRunStart {
                session: project.session.clone(),
                step: Some(GuidedStepId::Quality),
                words: "Calculating sample size…".into(),
                requests: vec![QuickRequest::SampleSize { plan }],
                ..Default::default()
            },
        )
        .await;
        let facts = &project.read().await.steps[0].facts;
        if design == "batch" {
            assert!(facts["total"].as_i64().unwrap() >= 38);
            assert!(facts["power"].as_f64().unwrap() >= 0.8);
        } else {
            assert!(facts["power"].as_f64().unwrap() >= 0.8);
            assert!(facts["test"].as_str().unwrap().contains("interaction"));
        }
    }
    for (design, rates, total) in [("binary", "20,80", 28), ("time", "40,75", 62)] {
        if design == "time" && !r.missing(&["survival"]).await.is_empty() {
            skips::part("time to event", skips::r_packages("survival"));
            continue;
        }
        let plan = serde_json::json!({"design":design,"rates":rates,"purpose":"next","unit":"animal","cause":"death","outcome":"Death","origin":"Entry","days":"30","step":"1","hazards":"constant","source":"Synthetic","power":"80","alpha":"5","loss":"10","fixed":"14"});
        common::steps::carried(
            &client,
            &project.folder,
            StepRunStart {
                session: project.session.clone(),
                step: Some(GuidedStepId::Quality),
                words: "Calculating sample size…".into(),
                requests: vec![QuickRequest::SampleSize { plan }],
                ..Default::default()
            },
        )
        .await;
        assert_eq!(project.read().await.steps[0].facts["total"], total);
    }
    for (design, comparison, means, total) in [
        ("groups", "control", "0,10,20", 69),
        ("factor", "interaction", "0,10,0,20", 144),
    ] {
        let plan = serde_json::json!({"unit":"animal","purpose":"next","design":design,"source":"Synthetic pilot","outcome":"Area","sd":"10","loss":"10","alpha":"5","power":"80","fixed":"12","names":"Sham,Low,High","rows":"WT,KO","cols":"Sham,Surgery","means":means,"comparison":comparison});
        common::steps::carried(
            &client,
            &project.folder,
            StepRunStart {
                session: project.session.clone(),
                step: Some(GuidedStepId::Quality),
                words: "Calculating sample size…".into(),
                requests: vec![QuickRequest::SampleSize { plan }],
                ..Default::default()
            },
        )
        .await;
        assert_eq!(project.read().await.steps[0].facts["total"], total);
    }
}

#[tokio::test]
async fn sample_size_known_answers_and_random_inputs() {
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "sample size known answers").await else {
        return;
    };
    for package in ["nlme", "mvtnorm"] {
        if !r.missing(&[package]).await.is_empty() {
            skips::part("dependent measurement checks", skips::r_packages(package));
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = r
        .script()
        .current_dir(root)
        .arg("tools/animal-numbers/answers.R")
        .output()
        .await
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A console can already have objects with the planner's helper names.
/// Check both the kernel's quiet definition and source() from a saved run.
#[tokio::test]
async fn sample_size_helpers_stay_private() {
    use sandhill_daemon::quick::run::{SCRIPT, define_code};
    let dir = common::tempdir().unwrap();
    let Some(r) = TestR::find(dir.path(), "sample size helper scope").await else {
        return;
    };
    fs::write(dir.path().join("quick.R"), SCRIPT).unwrap();
    let code = format!(
        r#"
helpers <- c("size_groups", "size_family", "size_number", "size_prepare",
             "size_sd", "sandhill_size", "sandhill_size_core","size_events","event_time","event_binary","event_rank","size_visits","visit_fit","batch_core","size_assay","assay_core")
size_groups <- function() "mine"
size_sd <- 42
check_names <- function() {{
  stopifnot(identical(size_sd, 42), identical(size_groups(), "mine"),
            !any(helpers[-c(1,5)] %in% ls(globalenv(), all.names=TRUE)))
}}
{}
check_names()
source("quick.R")
check_names()
plan <- list(purpose="next",unit="animal",design="groups",names="A,B,C",
             comparison="every",means="0,10,20",outcome="Area",sd="10",
             source="Synthetic",power="80",alpha="5",loss="10",fixed="12")
answer <- sandhill_quick(list(action="sample_size",plan=plan))
stopifnot(answer$facts$n==22, !is.null(answer$facts$n))
check_names()
requireNamespace <- function(package, ...) if (package %in% c("survival","nlme","mvtnorm")) FALSE else base::requireNamespace(package,...)
missing <- tryCatch(sandhill_quick(list(action="sample_size",plan=list(design="time"))),
                    sandhill_missing_packages=function(e) e$packages)
stopifnot(identical(missing,"survival"))
for (design in c("visits","batch")) {{
  missing <- tryCatch(sandhill_quick(list(action="sample_size",plan=list(design=design,goal="all"))),
                      sandhill_missing_packages=function(e) e$packages)
  stopifnot(identical(missing,if(design=="visits") "nlme" else "mvtnorm"))
}}
"#,
        define_code()
    );
    fs::write(dir.path().join("check.R"), code).unwrap();
    // Read whole, as a kernel reads it: R before 4.4 cuts a long line of the
    // script it is given itself.
    let output = r
        .script()
        .current_dir(dir.path())
        .args(["-e", "source('check.R')"])
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
