//! A guided analysis (`docs/design/guided-analysis-plan.md`, section 3): the
//! folder Start an Analysis makes, its record in `.sandhill/analysis.json`,
//! and the report written from that record. The app runs the steps as
//! Quick Tools templates in the project's R session and saves the record.

use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    GUIDED_RECORD, GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedOutcome,
    GuidedReportWritten, GuidedStatus, GuidedStep, GuidedStepId, QuickCard, QuickRequest, hex,
};
use sha2::{Digest, Sha256};

use super::folder::{self, inside};
use super::run;

/// The record's version this daemon reads and writes.
const VERSION: u32 = 1;
const REPORT: &str = "report.qmd";
/// Rendering runs every step again, DESeq2 and enrichGO included.
const RENDER_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// How much of Quarto's output a failed render gives back.
const RENDER_LINES: usize = 20;

/// Makes `parent/name` for a `kind` analysis of `counts` and an optional
/// sample `sheet`: `data/` with their copies, `results/`, the Explore card
/// and the record. Returns the folder's canonical path.
pub fn create(
    kind: GuidedKind,
    parent: &str,
    name: &str,
    counts: &str,
    sheet: Option<&str>,
) -> Result<PathBuf> {
    let mut inputs = vec![(GuidedInputRole::Counts, folder::table_path(counts)?)];
    if let Some(sheet) = sheet {
        inputs.push((GuidedInputRole::SampleSheet, folder::table_path(sheet)?));
    }
    // Compared without case: a Mac's disk usually ignores it.
    if let [(_, counts), (_, sheet)] = inputs.as_slice()
        && counts
            .file_name()
            .zip(sheet.file_name())
            .is_some_and(|(a, b)| {
                a.to_string_lossy()
                    .eq_ignore_ascii_case(&b.to_string_lossy())
            })
    {
        bail!(
            "The count table and the sample sheet have the same file name. Rename one of them first."
        );
    }
    let dest = folder::make_named(parent, name)?;
    let made = (|| {
        let data = dest.join("data");
        fs::create_dir(&data)?;
        fs::create_dir(dest.join("results"))?;
        fs::create_dir(dest.join(".sandhill"))?;
        let mut copied = Vec::with_capacity(inputs.len());
        for (role, source) in &inputs {
            let file_name = source
                .file_name()
                .context("an input has no file name")?
                .to_string_lossy()
                .into_owned();
            let to = data.join(&file_name);
            fs::copy(source, &to)
                .with_context(|| format!("cannot copy {} into the analysis", source.display()))?;
            copied.push(GuidedInput {
                role: *role,
                file: format!("data/{file_name}"),
                sha256: file_sha256(&to)?,
                source: source.to_string_lossy().into_owned(),
            });
        }
        // The app recognises the tables when it loads `data/`.
        folder::save_card(
            &dest,
            &QuickCard {
                sources: copied.iter().map(|input| input.source.clone()).collect(),
                ..QuickCard::default()
            },
        )?;
        save_record(
            &dest,
            &GuidedAnalysis {
                version: VERSION,
                kind,
                name: name.trim().to_string(),
                inputs: copied,
                steps: kind.steps().iter().map(|&id| GuidedStep::new(id)).collect(),
                report_file: None,
                report_sha256: None,
            },
        )?;
        Ok(fs::canonicalize(&dest)?)
    })();
    if made.is_err() {
        let _ = fs::remove_dir_all(&dest);
    }
    made
}

/// The project's record.
pub fn read(project: &Path) -> Result<GuidedAnalysis> {
    let path = project.join(GUIDED_RECORD);
    let bytes = fs::read(&path).with_context(|| format!("{} can't be read", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("{} can't be read", path.display()))
}

/// Saves what the app ran. The folder's name, its inputs and the report
/// last written stay the daemon's, as they were made.
pub fn save(project: &Path, analysis: GuidedAnalysis) -> Result<()> {
    let stored = read(project)?;
    if analysis.version != VERSION {
        bail!(
            "This analysis is from another version of Sandhill (version {}), so it can't be saved.",
            analysis.version
        );
    }
    if analysis.kind != stored.kind {
        bail!("An analysis can't change its kind.");
    }
    let kind = analysis.kind;
    if !analysis
        .steps
        .iter()
        .map(|step| step.id)
        .eq(kind.steps().iter().copied())
    {
        let labels: Vec<String> = kind
            .steps()
            .iter()
            .map(|id| id.label().to_string())
            .collect();
        bail!(
            "The steps of a {} analysis are {}, in that order.",
            kind.label(),
            run::listed(&labels)
        );
    }
    for output in analysis.steps.iter().flat_map(|step| &step.outputs) {
        if inside(project, output).is_err() {
            bail!("{output} isn't a file in the analysis folder.");
        }
    }
    save_record(
        project,
        &GuidedAnalysis {
            name: stored.name,
            inputs: stored.inputs,
            report_file: stored.report_file,
            report_sha256: stored.report_sha256,
            ..analysis
        },
    )
}

/// Writes the report from the record, dated today, never over a report the
/// user changed, and records it as the Report step's output.
pub fn write_report(project: &Path) -> Result<GuidedReportWritten> {
    let mut analysis = read(project)?;
    run::write_templates(project)?;
    let text = report_text(&analysis, &super::record::today());
    let file = report_target(project, &analysis)?;
    write_atomic(&project.join(&file), text.as_bytes())
        .with_context(|| format!("cannot write {file}"))?;
    analysis.report_sha256 = Some(hex(&Sha256::digest(text.as_bytes())));
    analysis.report_file = Some(file.clone());
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Report)
    {
        step.status = GuidedStatus::Done;
        step.outputs = vec![file.clone()];
    }
    save_record(project, &analysis)?;
    Ok(GuidedReportWritten {
        file,
        rendered: None,
    })
}

/// Adds the rendered page to the Report step's outputs.
pub fn mark_rendered(project: &Path, html: &str) -> Result<()> {
    let mut analysis = read(project)?;
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Report)
        && !step.outputs.iter().any(|output| output == html)
    {
        step.outputs.push(html.to_string());
    }
    save_record(project, &analysis)
}

/// What to say when there is no Quarto to render `file` with.
pub fn no_quarto(file: &str) -> String {
    format!(
        "Quarto isn't installed, so {file} was written but not made into a web page. Install Quarto from https://quarto.org/docs/get-started/, then render again."
    )
}

/// Quarto's environment for rendering: the project's, the `PATH` kernels
/// get, and the R of the project's R kernel when it is known.
pub fn render_env(project: &Path, r: Option<&Path>) -> Vec<(String, String)> {
    let mut env = crate::preview::env(project);
    // As kernels get it: the project's env files first.
    if !env.iter().any(|(key, _)| key == "PATH")
        && let Some(path) = crate::paths::program_path()
    {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    // Quarto runs the Rscript in QUARTO_R's folder.
    if let Some(rscript) = r
        .map(|r| r.with_file_name("Rscript"))
        .filter(|rscript| rscript.is_file())
    {
        env.push(("QUARTO_R".into(), rscript.to_string_lossy().into_owned()));
    }
    env
}

/// Runs `quarto render` of `file` in the project. Returns the page,
/// relative to the project.
pub async fn render(
    project: &Path,
    file: &str,
    quarto: &Path,
    env: Vec<(String, String)>,
) -> Result<String> {
    let mut command = tokio::process::Command::new(quarto);
    command
        .arg("render")
        .arg(file)
        .current_dir(project)
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = match tokio::time::timeout(RENDER_TIMEOUT, command.output()).await {
        Ok(output) => output.with_context(|| format!("cannot run {}", quarto.display()))?,
        Err(_) => {
            bail!("Quarto took more than 30 minutes to render {file}, so Sandhill stopped it.")
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let said = if stderr.trim().is_empty() {
            String::from_utf8_lossy(&output.stdout)
        } else {
            stderr
        };
        bail!(
            "Quarto couldn't render {file}:\n{}",
            last_lines(&said, RENDER_LINES)
        );
    }
    let html = Path::new(file)
        .with_extension("html")
        .to_string_lossy()
        .into_owned();
    if !project.join(&html).is_file() {
        bail!("Quarto finished, but {html} isn't there.");
    }
    Ok(html)
}

fn last_lines(text: &str, most: usize) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(most)..].join("\n")
}

/// `report_file` when it is still as Sandhill wrote it (or gone), else the
/// first free `report-N.qmd`.
fn report_target(project: &Path, analysis: &GuidedAnalysis) -> Result<String> {
    let last = analysis
        .report_file
        .as_deref()
        .filter(|file| report_name(file))
        .unwrap_or(REPORT);
    let changed = match fs::read(project.join(last)) {
        Ok(bytes) => {
            analysis.report_sha256.as_deref() != Some(hex(&Sha256::digest(&bytes)).as_str())
        }
        Err(err) if err.kind() == ErrorKind::NotFound => false,
        Err(err) => return Err(err).with_context(|| format!("cannot read {last}")),
    };
    if !changed {
        return Ok(last.to_string());
    }
    let mut n = 2u32;
    loop {
        let name = format!("report-{n}.qmd");
        if fs::symlink_metadata(project.join(&name)).is_err() {
            return Ok(name);
        }
        n += 1;
    }
}

/// `report.qmd` or `report-N.qmd`: the only files a report goes to.
fn report_name(file: &str) -> bool {
    file == REPORT
        || file
            .strip_prefix("report-")
            .and_then(|rest| rest.strip_suffix(".qmd"))
            .is_some_and(|n| n.parse::<u32>().is_ok_and(|n| n >= 2))
}

/// The report, in Quarto markdown: a section for each step done, with its
/// figures drawn again by the templates when it is rendered.
pub fn report_text(analysis: &GuidedAnalysis, date: &str) -> String {
    let mut out = format!(
        "---\ntitle: {}\nformat:\n  html:\n    code-fold: true\n    embed-resources: true\nexecute:\n  warning: false\n  message: false\n---\n\n",
        // JSON's quoting is also YAML's.
        serde_json::to_string(&analysis.name).expect("a string always serializes")
    );
    let inputs: Vec<String> = analysis
        .inputs
        .iter()
        .map(|input| {
            let role = match input.role {
                GuidedInputRole::Counts => "the count table",
                GuidedInputRole::SampleSheet => "the sample sheet",
            };
            let sha = input.sha256.get(..12).unwrap_or(&input.sha256);
            format!("{role} `{}` (SHA-256 `{sha}`)", input.file)
        })
        .collect();
    out.push_str(&format!(
        "A {} analysis made with Sandhill, reported on {date}, from {}.\n\n",
        analysis.kind.label(),
        run::listed(&inputs)
    ));
    out.push_str("```{r}\n#| label: setup\nsource(\".sandhill/quick.R\")\n```\n\n");

    let done: Vec<&GuidedStep> = analysis
        .steps
        .iter()
        .filter(|step| {
            step.id != GuidedStepId::Report
                && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
        })
        .collect();
    let comparisons = comparison_of_tables(analysis);
    for step in &done {
        out.push_str(&format!(
            "## {}\n\n{}\n\n",
            step.id.label(),
            explanation(step.id)
        ));
        if let Some(sentence) = step.sentence.as_deref().filter(|s| !s.trim().is_empty()) {
            out.push_str(&format!("{}\n\n", sentence.trim()));
        }
        if !step.checks.is_empty() {
            for check in &step.checks {
                let label = match check.outcome {
                    GuidedOutcome::Pass => "",
                    GuidedOutcome::Warning => "**Warning:** ",
                    GuidedOutcome::Fail => "**Failed:** ",
                };
                out.push_str(&format!("- {label}{}\n", check.text));
            }
            out.push('\n');
        }
        if !step.left_out.is_empty() {
            out.push_str("Samples left out at this step:\n\n");
            for left in &step.left_out {
                out.push_str(&format!("- {}: {}\n", left.sample, left.reason));
            }
            out.push('\n');
        }
        // Each line as steps.R records it; a step that made two or more
        // comparisons gives each its own heading.
        for (comparison, lines) in step_chunks(&step.requests, &comparisons) {
            if let Some(comparison) = comparison {
                out.push_str(&format!("### {comparison}\n\n"));
            }
            out.push_str(&format!(
                "```{{r}}\n#| results: hide\n{}\n```\n\n",
                lines.join("\n")
            ));
        }
    }

    let methods: Vec<&str> = done
        .iter()
        .filter_map(|step| step.methods.as_deref())
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect();
    if !methods.is_empty() {
        out.push_str(&format!("## Methods\n\n{}\n\n", methods.join("\n\n")));
    }
    let all = methods.join(" ");
    let cited: Vec<&str> = REFERENCES
        .iter()
        .filter(|(package, _)| all.contains(package))
        .map(|(_, reference)| *reference)
        .collect();
    if !cited.is_empty() {
        out.push_str("## References\n\n");
        for reference in cited {
            out.push_str(&format!("- {reference}\n"));
        }
    }
    out
}

/// Which comparison each table belongs to, "GBM vs control": the results
/// tables of Find Changed Genes, then the pathway tables made from them.
fn comparison_of_tables(analysis: &GuidedAnalysis) -> HashMap<String, String> {
    let requests = || analysis.steps.iter().flat_map(|step| &step.requests);
    let mut of = HashMap::new();
    for request in requests() {
        if let QuickRequest::Differential { settings, .. } = request {
            for output in &settings.outputs {
                let c = &output.comparison;
                of.insert(output.name.clone(), format!("{} vs {}", c.higher, c.lower));
            }
        }
    }
    for request in requests() {
        if let QuickRequest::Enrich { table, settings } = request
            && let Some(comparison) = of.get(table).cloned()
        {
            of.insert(settings.up.clone(), comparison.clone());
            of.insert(settings.down.clone(), comparison);
        }
    }
    of
}

/// A step's R lines in chunks: one, in order, for a step of one comparison
/// or none; else the lines of no single comparison first (loading the
/// counts, the model), then each comparison's under its name.
fn step_chunks(
    requests: &[QuickRequest],
    comparisons: &HashMap<String, String>,
) -> Vec<(Option<String>, Vec<String>)> {
    let lines: Vec<(Option<&String>, String)> = requests
        .iter()
        .filter_map(|request| {
            let line = run::recorded_line(request).ok()?;
            let table = match request {
                QuickRequest::Load { name, .. } => Some(name),
                QuickRequest::Plot { table, .. } | QuickRequest::Enrich { table, .. } => {
                    Some(table)
                }
                _ => None,
            };
            Some((table.and_then(|t| comparisons.get(t)), line))
        })
        .collect();
    let mut named: Vec<&String> = Vec::new();
    for comparison in lines.iter().filter_map(|(c, _)| *c) {
        if !named.contains(&comparison) {
            named.push(comparison);
        }
    }
    if named.len() < 2 {
        let all: Vec<String> = lines.into_iter().map(|(_, line)| line).collect();
        return if all.is_empty() {
            Vec::new()
        } else {
            vec![(None, all)]
        };
    }
    let of = |wanted: Option<&String>| -> Vec<String> {
        lines
            .iter()
            .filter(|(c, _)| *c == wanted)
            .map(|(_, line)| line.clone())
            .collect()
    };
    let mut chunks = vec![(None, of(None))];
    chunks.extend(named.iter().map(|c| (Some((*c).clone()), of(Some(c)))));
    chunks.retain(|(_, lines)| !lines.is_empty());
    chunks
}

/// What each step is for and how to read its figures, in the report.
fn explanation(id: GuidedStepId) -> &'static str {
    match id {
        GuidedStepId::Samples => {
            "This step reads the count table and says which group each sample belongs to. The groups are what the analysis compares: the first group of each factor is the reference, and fold changes say how much higher or lower a gene is in another group than in the reference."
        }
        GuidedStepId::Quality => {
            "Before looking for changed genes, this step checks that the samples can be compared. The library sizes plot shows how many reads were counted for each sample; a sample with far fewer reads than the others gives less reliable counts. In the PCA plot samples with similar expression lie close together, and the correlation heatmap shows how alike each pair of samples is, redder for more alike: samples of the same group should sit together, apart from the other groups."
        }
        GuidedStepId::Changed => {
            "This step tests every gene for a difference in expression between the groups compared, and adjusts the p-values for testing thousands of genes at once. In the volcano plot each dot is a gene: further from the middle means a larger fold change, higher up means stronger evidence, and the coloured genes pass the cutoffs. The MA plot shows each gene's fold change against its average expression, so you can see whether the changes rest on genes with few reads."
        }
        GuidedStepId::Pathways => {
            "This step asks whether the changed genes include more genes of a Gene Ontology term (a biological process, cellular component or molecular function) than chance would give, against all the genes tested. The genes higher and those lower are tested apart. In the dot plot each row is a term: further right means a larger share of the changed genes belongs to it, a bigger dot means more genes, and a redder dot a smaller adjusted p-value."
        }
        GuidedStepId::Report => "",
    }
}

/// The packages the report cites when the methods name them.
const REFERENCES: &[(&str, &str)] = &[
    (
        "DESeq2",
        "Love MI, Huber W and Anders S (2014). Moderated estimation of fold change and dispersion for RNA-seq data with DESeq2. *Genome Biology* 15:550.",
    ),
    (
        "edgeR",
        "Chen Y et al. (2025). edgeR v4: powerful differential analysis of sequencing data with expanded functionality and improved support for small counts and larger datasets. *Nucleic Acids Research* 53:gkaf018.",
    ),
    (
        "limma",
        "Ritchie ME et al. (2015). limma powers differential expression analyses for RNA-sequencing and microarray studies. *Nucleic Acids Research* 43:e47.",
    ),
    (
        "clusterProfiler",
        "Wu T et al. (2021). clusterProfiler 4.0: a universal enrichment tool for interpreting omics data. *The Innovation* 2:100141.",
    ),
];

fn save_record(project: &Path, analysis: &GuidedAnalysis) -> Result<()> {
    write_atomic(
        &project.join(GUIDED_RECORD),
        &serde_json::to_vec_pretty(analysis)?,
    )
    .context("cannot save the analysis")
}

/// Writes `path` whole or not at all, as the card is saved.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let name = path.file_name().context("no file to write")?;
    let tmp = path.with_file_name(format!(".{}.tmp", name.to_string_lossy()));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn file_sha256(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 128 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hex(&hash.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{
        GeneIds, GuidedCheck, GuidedLeftOut, QuickComparison, QuickCutoffs, QuickDeBatch,
        QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput, QuickDeSettings,
        QuickEnrichSettings, QuickPlot, QuickSettings, QuickValues,
    };
    use std::os::unix::fs::PermissionsExt;

    fn inputs(dir: &Path) -> (String, String) {
        let counts = dir.join("counts.csv");
        fs::write(&counts, "gene,a_1,a_2,b_1,b_2\nENSG00000000003,1,2,3,4\n").unwrap();
        let sheet = dir.join("samples.tsv");
        fs::write(&sheet, "sample\tgroup\na_1\ta\n").unwrap();
        (
            counts.to_string_lossy().into_owned(),
            sheet.to_string_lossy().into_owned(),
        )
    }

    fn made(dir: &Path) -> PathBuf {
        let (counts, sheet) = inputs(dir);
        create(
            GuidedKind::BulkRnaseq,
            &dir.to_string_lossy(),
            "Treated vs control",
            &counts,
            Some(&sheet),
        )
        .unwrap()
    }

    #[test]
    fn a_new_analysis_has_its_inputs_card_and_steps() {
        let dir = tempfile::tempdir().unwrap();
        let (counts, sheet) = inputs(dir.path());
        let project = made(dir.path());
        assert_eq!(
            project,
            fs::canonicalize(dir.path().join("Treated vs control")).unwrap()
        );
        assert_eq!(
            fs::read(project.join("data/counts.csv")).unwrap(),
            fs::read(&counts).unwrap()
        );
        assert!(project.join("data/samples.tsv").is_file());
        assert!(project.join("results").is_dir());

        let card = folder::card(&project).unwrap();
        assert!(!card.scratch);
        assert!(card.tables.is_empty());
        assert_eq!(card.sources, vec![counts.clone(), sheet.clone()]);

        let analysis = read(&project).unwrap();
        assert_eq!(analysis.version, 1);
        assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
        assert_eq!(analysis.name, "Treated vs control");
        assert_eq!(analysis.inputs.len(), 2);
        let first = &analysis.inputs[0];
        assert_eq!(first.role, GuidedInputRole::Counts);
        assert_eq!(first.file, "data/counts.csv");
        assert_eq!(first.source, counts);
        assert_eq!(
            first.sha256,
            hex(&Sha256::digest(fs::read(&counts).unwrap()))
        );
        assert_eq!(analysis.inputs[1].role, GuidedInputRole::SampleSheet);
        assert_eq!(analysis.inputs[1].file, "data/samples.tsv");
        let ids: Vec<_> = analysis.steps.iter().map(|s| s.id).collect();
        assert_eq!(ids, GuidedKind::BulkRnaseq.steps());
        assert!(
            analysis
                .steps
                .iter()
                .all(|s| s.status == GuidedStatus::NotRun)
        );
        assert!(analysis.report_file.is_none());
    }

    #[test]
    fn a_taken_name_an_unwritable_folder_and_two_inputs_of_one_name_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (counts, sheet) = inputs(dir.path());
        let parent = dir.path().to_string_lossy().into_owned();
        made(dir.path());
        let taken = create(
            GuidedKind::BulkRnaseq,
            &parent,
            "Treated vs control",
            &counts,
            None,
        )
        .unwrap_err();
        assert!(taken.to_string().contains("already there"), "{taken:#}");
        assert!(
            create(GuidedKind::BulkRnaseq, &parent, "../up", &counts, None).is_err(),
            "a name is one folder"
        );

        let locked = dir.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let unwritable = create(
            GuidedKind::BulkRnaseq,
            &locked.to_string_lossy(),
            "Mine",
            &counts,
            Some(&sheet),
        )
        .unwrap_err();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            unwritable.to_string().contains("can't write"),
            "{unwritable:#}"
        );

        let other = dir.path().join("other");
        fs::create_dir(&other).unwrap();
        let same = other.join("Counts.CSV");
        fs::write(&same, "sample,group\n").unwrap();
        let twice = create(
            GuidedKind::BulkRnaseq,
            &parent,
            "Twice",
            &counts,
            Some(&same.to_string_lossy()),
        )
        .unwrap_err();
        assert!(twice.to_string().contains("same file name"), "{twice:#}");
        assert!(
            !dir.path().join("Twice").exists(),
            "nothing is made when refused"
        );
    }

    #[test]
    fn a_save_keeps_the_kinds_steps_and_outputs_inside() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let stored = read(&project).unwrap();

        let mut newer = stored.clone();
        newer.version = 2;
        assert!(
            save(&project, newer)
                .unwrap_err()
                .to_string()
                .contains("another version")
        );

        let mut reordered = stored.clone();
        reordered.steps.swap(1, 2);
        let err = save(&project, reordered).unwrap_err().to_string();
        assert!(err.contains("in that order"), "{err}");

        let mut fewer = stored.clone();
        fewer.steps.pop();
        assert!(save(&project, fewer).is_err());

        for outside in ["../elsewhere.csv", "/tmp/x.csv"] {
            let mut escaped = stored.clone();
            escaped.steps[2].outputs = vec![outside.into()];
            assert!(save(&project, escaped).is_err(), "{outside}");
        }

        // A good save, which can't move the inputs or the report.
        let mut done = stored.clone();
        done.steps[0].status = GuidedStatus::Done;
        done.steps[2].outputs = vec!["results/treated_vs_control.csv".into()];
        done.inputs.clear();
        done.report_file = Some("data/counts.csv".into());
        save(&project, done).unwrap();
        let saved = read(&project).unwrap();
        assert_eq!(saved.steps[0].status, GuidedStatus::Done);
        assert_eq!(saved.steps[2].outputs, ["results/treated_vs_control.csv"]);
        assert_eq!(saved.inputs, stored.inputs);
        assert_eq!(saved.report_file, None);
    }

    fn worked() -> GuidedAnalysis {
        let settings = QuickSettings {
            samples: vec!["a_1".into(), "a_2".into(), "b_1".into(), "b_2".into()],
            values: Some(QuickValues::Counts),
            ..QuickSettings::default()
        };
        let mut steps: Vec<GuidedStep> = GuidedKind::BulkRnaseq
            .steps()
            .iter()
            .map(|&id| GuidedStep::new(id))
            .collect();
        steps[0].status = GuidedStatus::Done;
        steps[0].requests = vec![QuickRequest::Load {
            file: "data/counts.csv".into(),
            sheet: None,
            name: "counts".into(),
        }];
        steps[0].sentence = Some("4 samples in 2 groups.".into());
        steps[1].status = GuidedStatus::Warning;
        steps[1].requests = vec![QuickRequest::Plot {
            plot: QuickPlot::Pca,
            table: "counts".into(),
            settings: Box::new(settings),
            output: None,
        }];
        steps[1].checks = vec![
            GuidedCheck {
                outcome: GuidedOutcome::Warning,
                text: "b_2 is more like the a samples than the other b samples.".into(),
            },
            GuidedCheck {
                outcome: GuidedOutcome::Pass,
                text: "Library sizes are similar: 21.0 to 26.4 million reads.".into(),
            },
        ];
        steps[1].left_out = vec![GuidedLeftOut {
            sample: "b_2".into(),
            reason: "Its RNA was degraded.".into(),
        }];
        steps[1].methods = Some("Samples were compared by correlation.".into());
        steps[2].status = GuidedStatus::Done;
        steps[2].methods = Some("DESeq2 used ~group with a Wald test.".into());
        // Out of date: not in the report.
        steps[3].status = GuidedStatus::OutOfDate;
        steps[3].methods = Some("clusterProfiler's enrichGO.".into());
        GuidedAnalysis {
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated: \"vs\" control".into(),
            inputs: vec![GuidedInput {
                role: GuidedInputRole::Counts,
                file: "data/counts.csv".into(),
                sha256: "0123456789abcdef0123".into(),
                source: "/Users/a/counts.csv".into(),
            }],
            steps,
            report_file: None,
            report_sha256: None,
        }
    }

    #[test]
    fn the_report_has_the_done_steps_their_checks_and_only_the_references_used() {
        let analysis = worked();
        let text = report_text(&analysis, "2026-11-21");
        assert!(
            text.starts_with("---\ntitle: \"Treated: \\\"vs\\\" control\"\n"),
            "{text}"
        );
        assert!(text.contains("    code-fold: true\n"));
        assert!(text.contains("    embed-resources: true\n"));
        assert!(text.contains("execute:\n  warning: false\n  message: false\n"));
        assert!(text.contains(
            "A Bulk RNA-seq analysis made with Sandhill, reported on 2026-11-21, from the count table `data/counts.csv` (SHA-256 `0123456789ab`)."
        ));
        assert!(text.contains("source(\".sandhill/quick.R\")"));
        for label in [
            "## Your samples",
            "## Quality check",
            "## Find changed genes",
        ] {
            assert!(text.contains(label), "{label}");
        }
        assert!(
            !text.contains("## Pathways"),
            "out of date steps are left out"
        );
        assert!(!text.contains("## Report"));
        assert!(text.contains(
            "- **Warning:** b_2 is more like the a samples than the other b samples.\n- Library sizes are similar"
        ));
        assert!(text.contains("- b_2: Its RNA was degraded."));
        assert!(text.contains("4 samples in 2 groups."));
        let line = run::recorded_line(&analysis.steps[1].requests[0]).unwrap();
        assert!(
            text.contains(&format!("```{{r}}\n#| results: hide\n{line}\n```")),
            "{text}"
        );
        assert!(text.contains(
            "## Methods\n\nSamples were compared by correlation.\n\nDESeq2 used ~group with a Wald test."
        ));
        assert!(text.contains("Genome Biology* 15:550"));
        assert!(!text.contains("clusterProfiler 4.0"), "Pathways didn't run");
        assert!(!text.contains("edgeR v4"));
        assert!(!text.contains('\u{2013}') && !text.contains('\u{2014}'));
    }

    #[test]
    fn a_changed_report_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let project = made(dir.path());
        let first = write_report(&project).unwrap();
        assert_eq!(first.file, "report.qmd");
        assert!(project.join(".sandhill/quick.R").is_file());
        let analysis = read(&project).unwrap();
        assert_eq!(analysis.report_file.as_deref(), Some("report.qmd"));
        let report = analysis
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Report)
            .unwrap();
        assert_eq!(report.status, GuidedStatus::Done);
        assert_eq!(report.outputs, ["report.qmd"]);

        // Unchanged: written again in place.
        assert_eq!(write_report(&project).unwrap().file, "report.qmd");

        fs::write(project.join("report.qmd"), "my notes").unwrap();
        assert_eq!(write_report(&project).unwrap().file, "report-2.qmd");
        assert_eq!(
            fs::read_to_string(project.join("report.qmd")).unwrap(),
            "my notes"
        );
        assert_eq!(write_report(&project).unwrap().file, "report-2.qmd");

        fs::write(project.join("report-2.qmd"), "more notes").unwrap();
        assert_eq!(write_report(&project).unwrap().file, "report-3.qmd");
        assert_eq!(
            fs::read_to_string(project.join("report-2.qmd")).unwrap(),
            "more notes"
        );
        assert_eq!(
            read(&project).unwrap().report_file.as_deref(),
            Some("report-3.qmd")
        );
        mark_rendered(&project, "report-3.html").unwrap();
        let outputs = read(&project).unwrap().steps[4].outputs.clone();
        assert_eq!(outputs, ["report-3.qmd", "report-3.html"]);
    }

    #[test]
    fn reports_go_only_to_report_files() {
        assert!(report_name("report.qmd"));
        assert!(report_name("report-12.qmd"));
        assert!(!report_name("report-1.qmd"));
        assert!(!report_name("data/counts.csv"));
        assert!(!report_name("../report.qmd"));
    }

    #[test]
    fn each_comparison_has_its_own_heading_with_its_own_figures() {
        let output = |higher: &str| QuickDeOutput {
            name: format!("counts_{higher}_vs_control"),
            comparison: QuickComparison {
                higher: higher.into(),
                lower: "control".into(),
            },
            contrast: QuickDeContrast::Levels {
                factor: "group".into(),
                higher: higher.into(),
                lower: "control".into(),
                at: vec![],
            },
        };
        let load = |name: &str| QuickRequest::Load {
            file: format!("results/{name}.csv"),
            sheet: None,
            name: name.into(),
        };
        let plot = |plot, table: &str| QuickRequest::Plot {
            plot,
            table: table.into(),
            settings: Box::default(),
            output: None,
        };
        let enrich = |table: &str| QuickRequest::Enrich {
            table: table.into(),
            settings: Box::new(QuickEnrichSettings {
                gene: "gene".into(),
                ids: GeneIds::Ensembl,
                organism: "human".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                cutoffs: QuickCutoffs::default(),
                up: format!("{table}_go_up"),
                down: format!("{table}_go_down"),
                directory: "results".into(),
            }),
        };
        let differential = QuickRequest::Differential {
            table: "counts".into(),
            settings: Box::new(QuickDeSettings {
                method: QuickDeMethod::Deseq2,
                design: QuickDeDesign {
                    formula: "~ group".into(),
                    factors: vec![],
                    numeric: None,
                    combined: None,
                },
                reduced: None,
                batch: QuickDeBatch::default(),
                shrink: false,
                quality_weights: false,
                gene: "gene".into(),
                label: None,
                samples: vec![],
                cutoffs: QuickCutoffs::default(),
                outputs: vec![output("metastasis"), output("GBM")],
                normalized: "counts_normalized".into(),
                directory: "results".into(),
            }),
        };
        let (m, g) = ("counts_metastasis_vs_control", "counts_GBM_vs_control");
        let mut analysis = worked();
        analysis.steps[2].requests = vec![
            analysis.steps[0].requests[0].clone(),
            differential.clone(),
            plot(QuickPlot::Volcano, m),
            plot(QuickPlot::Volcano, g),
        ];
        analysis.steps[3].status = GuidedStatus::Done;
        analysis.steps[3].requests = vec![
            load(m),
            enrich(m),
            load(g),
            enrich(g),
            plot(QuickPlot::EnrichDot, &format!("{m}_go_up")),
            plot(QuickPlot::EnrichDot, &format!("{g}_go_down")),
        ];
        let text = report_text(&analysis, "2026-11-21");
        let line = |request: &QuickRequest| run::recorded_line(request).unwrap();
        // Everything in this order, each found after the one before.
        let mut from = 0;
        for needle in [
            "## Quality check".to_string(),
            "## Find changed genes".into(),
            line(&analysis.steps[0].requests[0]),
            line(&differential),
            "### metastasis vs control".into(),
            line(&plot(QuickPlot::Volcano, m)),
            "### GBM vs control".into(),
            line(&plot(QuickPlot::Volcano, g)),
            "## Pathways".into(),
            "### metastasis vs control".into(),
            line(&load(m)),
            line(&enrich(m)),
            line(&plot(QuickPlot::EnrichDot, &format!("{m}_go_up"))),
            "### GBM vs control".into(),
            line(&load(g)),
            line(&enrich(g)),
            line(&plot(QuickPlot::EnrichDot, &format!("{g}_go_down"))),
            "## Methods".into(),
        ] {
            let found = text[from..]
                .find(&needle)
                .unwrap_or_else(|| panic!("{needle} missing after byte {from}:\n{text}"));
            from += found + needle.len();
        }
        let quality = &text[text.find("## Quality check").unwrap()..text.find("## Find").unwrap()];
        assert!(!quality.contains("###"), "one chunk without comparisons");
    }
}
