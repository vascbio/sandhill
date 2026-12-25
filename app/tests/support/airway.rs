//! A Bulk RNA-seq Guide on made-up human counts named for GSE52778's
//! airway samples, for Find changed genes' screen tests
//! (`find_changed_genes*.rs`). R's installed libraries are only read.

use std::path::{Path, PathBuf};
use std::process::Child;

use sandhill_proto::{Call, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStepId, skips};

use super::recovery;

/// What that R lacks for Find changed genes' run, as a skipped test says it
/// (read only; looked for, not loaded, which takes seconds).
pub fn no_deseq2(home: &Path) -> Option<String> {
    let check = "cat(Filter(function(p) !nzchar(system.file(package = p)), \
                 c('DESeq2', 'apeglm')), sep = ', ')";
    lacks(check, home)
}

/// The same for the step's volcano and MA plots: PubOmixR at the version
/// Sandhill pins. With an older one the Guide waits for Getting Ready,
/// which a test never presses.
pub fn no_pinned_pubomixr(home: &Path) -> Option<String> {
    let pin = sandhill_daemon::quick::setup::PUBOMIXR_VERSION;
    let check = format!(
        "has <- tryCatch(packageVersion('PubOmixR') >= '{pin}', error = function(e) FALSE); \
         if (!has) cat('PubOmixR {pin}')"
    );
    lacks(&check, home)
}

fn lacks(check: &str, home: &Path) -> Option<String> {
    let said = super::interpreter_probe("Rscript", &["--vanilla", "-e", check], home);
    match said.filter(|output| output.status.success()) {
        None => Some(skips::r()),
        Some(said) if said.stdout.is_empty() => None,
        Some(said) => Some(skips::r_packages(String::from_utf8_lossy(&said.stdout))),
    }
}

pub fn record(project: &Path) -> GuidedAnalysis {
    serde_json::from_str(&std::fs::read_to_string(project.join(".sandhill/analysis.json")).unwrap())
        .unwrap()
}

/// The rail's number of a step (`guided-step-N`), from 1.
pub fn step_index(analysis: &GuidedAnalysis, id: GuidedStepId) -> usize {
    analysis
        .step_order()
        .iter()
        .position(|s| *s == id)
        .expect("the step is in the analysis")
        + 1
}

/// Made-up counts for `samples` (name, treatment, cell line): 300 genes,
/// the first 30 higher with dexamethasone, the next 30 lower. Each gene
/// has its own spread between samples, as real counts do, so DESeq2 can
/// fit its dispersions.
pub fn counts(samples: &[(String, &str, &str)]) -> String {
    let mut text = String::from("gene");
    for (name, _, _) in samples {
        text.push_str(&format!(",{name}"));
    }
    text.push('\n');
    for gene in 0..300u64 {
        text.push_str(&format!("ENSG{:011}", gene + 1));
        // From a few reads to thousands, and from little spread to much.
        let base = 5.0 + (gene * 37 % 97) as f64 * (1.0 + (gene % 7) as f64 * 6.0);
        let spread = 0.05 + (gene % 13) as f64 * 0.06;
        for (i, (_, treatment, _)) in samples.iter().enumerate() {
            let hash = (gene + 1).wrapping_mul(2_654_435_761) ^ (i as u64 + 1).wrapping_mul(40_503);
            let u = (hash % 2001) as f64 / 1000.0 - 1.0;
            let dex = *treatment == "dexamethasone";
            let effect = match gene {
                0..30 if dex => 4.0,
                30..60 if dex => 0.25,
                _ => 1.0,
            };
            let value = (base * effect * (1.0 + spread * u)).round().max(0.0) as u64;
            text.push_str(&format!(",{value}"));
        }
        text.push('\n');
    }
    text
}

/// A test-owned daemon and a Guide made from `samples` (name, treatment,
/// cell line) with their sheet, in `root`: the daemon, its socket's state
/// folder, the home and the project. `None` (with a message) without R and
/// IRkernel.
pub struct Airway {
    pub serve: Child,
    pub home: PathBuf,
    pub state: PathBuf,
    pub project: String,
}

pub fn airway(exe: &Path, root: &Path, samples: &[(String, &str, &str)]) -> Option<Airway> {
    let (home, state, lab) = (root.join("home"), root.join("state"), root.join("lab"));
    for folder in [&home, &lab] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let r = super::r_with(&["IRkernel"], &home)?;
    let kernel = home.join("jupyter/kernels/ir");
    std::fs::create_dir_all(&kernel).unwrap();
    std::fs::write(
        kernel.join("kernel.json"),
        serde_json::json!({
            "argv": [r, "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
            "display_name": "Test IRkernel",
            "language": "R"
        })
        .to_string(),
    )
    .unwrap();
    let table = lab.join("airway_counts.csv");
    std::fs::write(&table, counts(samples)).unwrap();
    let sheet = lab.join("samples.csv");
    let mut sheet_text = String::from("sample,treatment,cell_line\n");
    for (name, treatment, line) in samples {
        sheet_text.push_str(&format!("{name},{treatment},{line}\n"));
    }
    std::fs::write(&sheet, sheet_text).unwrap();
    let serve = recovery::serve(exe, &home, &state, None);
    let socket = state.join("sandhilld.sock");
    let project: String = recovery::call(
        &socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: lab.to_string_lossy().into_owned(),
            name: "Airway".into(),
            inputs: vec![table.to_string_lossy().into_owned()],
            sheet: Some(sheet.to_string_lossy().into_owned()),
        },
    );
    Some(Airway {
        serve,
        home,
        state,
        project,
    })
}

/// The rail's selector for Find changed genes.
pub fn changed_rail(project: &str) -> String {
    let index = step_index(&record(Path::new(project)), GuidedStepId::Changed);
    format!("id:guided-step-{index}")
}
