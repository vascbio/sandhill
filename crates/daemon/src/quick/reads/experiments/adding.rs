//! Each experiment's counts added up from its own samples' Salmon results
//! (`docs/design/experiment-groups-plan.md`, section 3.3), into
//! `results/experiments/<experiment>/` in the run. tximport's
//! lengthScaledTPM scales each gene by its length averaged over the
//! samples imported together, so an experiment's table is made from its
//! samples alone: the table counting that experiment on its own would give.
//! The run's table of all samples stays, for its Read quality only.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use sandhill_proto::{PIPELINE_COUNTS, PIPELINE_RESULTS, READS_COUNTS, ReadsRoute};
use serde::{Deserialize, Serialize};

use crate::agents::shell_quote;
use crate::quick::guided;

/// The run's folder of experiments' tables.
pub(crate) const FOLDER: &str = "results/experiments";
const SETTINGS: &str = "results/experiments/adding-up.json";
/// An experiment's adding-up script, in its folder in the run and at the
/// top of its own analysis beside `count-reads.sh`.
pub(crate) const SCRIPT: &str = "add-up-counts.sh";
/// The samples an experiment is added up from, with their Salmon results.
pub(crate) const LIST: &str = "quant.tsv";
/// Each listed Salmon results file's size and time when the table was
/// added up: a sample counted again makes the table out of date though the
/// list is the same.
const STAMP: &str = "quant.stamp";
const LOG: &str = "add-up.log";

/// The R and the annotation a way of counting added up with: each
/// experiment is added up the same way, when counting ends and after
/// Move to….
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Settings {
    pub rscript: PathBuf,
    pub annotation: PathBuf,
}

/// Each way's settings: the quick count's and the full pipeline's.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quick: Option<Settings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pipeline: Option<Settings>,
}

fn saved(project: &Path) -> Saved {
    fs::read(project.join(SETTINGS))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

pub(crate) fn save_settings(project: &Path, route: ReadsRoute, settings: Settings) -> Result<()> {
    let mut all = saved(project);
    match route {
        ReadsRoute::Pipeline => all.pipeline = Some(settings),
        ReadsRoute::Quick | ReadsRoute::SingleCell => all.quick = Some(settings),
    }
    fs::create_dir_all(project.join(FOLDER))?;
    crate::files::write_atomic(&project.join(SETTINGS), &serde_json::to_vec_pretty(&all)?)
}

pub(crate) fn settings(project: &Path, route: ReadsRoute) -> Result<Settings> {
    let all = saved(project);
    match route {
        ReadsRoute::Pipeline => all.pipeline,
        ReadsRoute::Quick | ReadsRoute::SingleCell => all.quick,
    }
    .context("The experiments are added up once the reads are counted.")
}

/// The table of all samples a way of counting makes.
pub(crate) fn run_table(route: ReadsRoute) -> &'static str {
    match route {
        ReadsRoute::Pipeline => PIPELINE_COUNTS,
        ReadsRoute::Quick | ReadsRoute::SingleCell => READS_COUNTS,
    }
}

/// The R the full pipeline's experiments are added up with: Sandhill's
/// counting R, which has tximport, else the analysis's, else one on the
/// server.
pub(crate) fn rscript_with_tximport(project: &Path) -> Option<PathBuf> {
    let rnaseq = &crate::quick::reads::tools::RNASEQ;
    rnaseq
        .environment()
        .ok()
        .map(|environment| rnaseq.prefix(&environment).join("bin/Rscript"))
        .filter(|program| crate::own_env::executable(program))
        .or_else(|| crate::jobs::project_rscript(project))
        .or_else(|| crate::agents::find("Rscript"))
}

/// An experiment's folder in the run.
pub(crate) fn folder(project: &Path, experiment: &str) -> PathBuf {
    project.join(FOLDER).join(experiment)
}

/// The columns of a count table: its samples.
pub(crate) fn table_samples(table: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(table)
        .with_context(|| format!("The count table {} can't be read.", table.display()))?;
    let header = text.lines().next().context("The count table is empty.")?;
    Ok(header.split('\t').skip(2).map(str::to_owned).collect())
}

/// Each sample's Salmon results, project-relative, for the way whose
/// counts are in use.
pub(crate) fn quant_file(route: ReadsRoute, sample: &str) -> String {
    match route {
        ReadsRoute::Pipeline => format!("{PIPELINE_RESULTS}/star_salmon/{sample}/quant.sf"),
        ReadsRoute::Quick | ReadsRoute::SingleCell => {
            format!("results/reads/samples/{sample}/salmon/quant.sf")
        }
    }
}

/// The run's counted samples, the columns of the way's table of all
/// samples, each with its Salmon results.
pub(crate) fn counted(project: &Path, route: ReadsRoute) -> Result<Vec<(String, String)>> {
    Ok(table_samples(&project.join(run_table(route)))?
        .into_iter()
        .map(|sample| {
            let file = quant_file(route, &sample);
            (sample, file)
        })
        .collect())
}

/// The list an experiment is added up from: `sample\tquant`, each of its
/// counted samples with its Salmon results, in the run's order.
pub(crate) fn list(counted: &[(String, String)], samples: &[&str]) -> String {
    let mut text = String::from("sample\tquant\n");
    for (sample, file) in counted {
        if samples.contains(&sample.as_str()) {
            text.push_str(&format!("{sample}\t{file}\n"));
        }
    }
    text
}

/// The script adding one experiment up: quick.R's tximport, the run's R
/// and annotation, from the project's top (`up` from the script's folder)
/// into `out`, with the samples in `out`'s `quant.tsv`.
pub(crate) fn script(settings: &Settings, up: &str, out: &str) -> String {
    format!(
        r#"#!/bin/bash
# One experiment's gene counts, added up from its own samples' Salmon
# results only, with tximport's lengthScaledTPM as Count the reads adds up
# the whole run: each gene's length is averaged over these samples alone,
# so the table is the one counting this experiment on its own gives.
# Sandhill wrote this script; it also runs from a terminal.
set -eu
set -o pipefail
cd -- "$(dirname -- "${{BASH_SOURCE[0]}}")/{up}"
export LC_ALL=C
unset R_HOME R_LIBS R_LIBS_USER R_LIBS_SITE R_ENVIRON_USER R_PROFILE_USER
if [ "$(uname -s)" = Linux ]; then
    lower_priority=(nice -n 10)
else
    lower_priority=(/usr/bin/env)
fi
rscript={rscript}
annotation={annotation}
out={out}
# R's temporary folder cannot contain spaces, even when the project does.
scratch_parent="${{TMPDIR:-/tmp}}"
if [[ "$scratch_parent" = *[[:space:]]* || ! -d "$scratch_parent" || ! -w "$scratch_parent" ]]; then
    scratch_parent=/tmp
fi
scratch=$(mktemp -d "$scratch_parent/sandhill-add-up.XXXXXXXX")
export TMPDIR="$scratch"
trap 'rm -rf -- "$scratch"' EXIT
"${{lower_priority[@]}}" "$rscript" --vanilla -e 'args <- commandArgs(TRUE); source(args[1]); invisible(sandhill_quick(list(action = "tximport", annotation = args[2], samples = args[3], directory = args[4])))' \
    .sandhill/quick.R "$annotation" "$out/{LIST}" "$out"
"#,
        rscript = shell_quote(&settings.rscript.to_string_lossy()),
        annotation = shell_quote(&settings.annotation.to_string_lossy()),
        out = shell_quote(out),
    )
}

/// Runs an adding-up script from its folder; its words go to `add-up.log`
/// there, and the end of them into the error when it fails.
pub(crate) fn run_script(project: &Path, folder: &Path, script: &Path) -> Result<()> {
    crate::quick::run::write_templates(project)?;
    let log = folder.join(LOG);
    let output = Command::new("/bin/bash")
        .args(["--noprofile", "--norc"])
        .arg(script)
        .env_remove("BASH_ENV")
        .current_dir(project)
        .output()
        .context("Bash couldn't start to add the counts up.")?;
    let mut words = output.stdout;
    words.extend_from_slice(&output.stderr);
    fs::write(&log, &words)?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&words);
        let tail: Vec<&str> = text.lines().rev().take(6).collect();
        bail!(
            "The counts couldn't be added up: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join(" ")
        );
    }
    Ok(())
}

/// What an experiment is added up from, and how: its list of samples and
/// its script (which names the R and the annotation).
pub(crate) struct Planned {
    pub list: String,
    pub script: String,
}

/// An experiment's list and script, from the way's counted samples; none
/// when no sample of the experiment was counted.
pub(crate) fn planned(
    settings: &Settings,
    counted: &[(String, String)],
    samples: &[&str],
    experiment: &str,
) -> Option<Planned> {
    let list = list(counted, samples);
    if list.lines().count() <= 1 {
        return None;
    }
    let out = Path::new(FOLDER).join(experiment);
    Some(Planned {
        list,
        script: script(settings, "../../..", &out.to_string_lossy()),
    })
}

/// An experiment's table was added up from these samples' results as
/// they are now, this way.
pub(crate) fn is_current(project: &Path, experiment: &str, planned: &Planned) -> bool {
    let at = folder(project, experiment);
    fs::read_to_string(at.join(LIST)).is_ok_and(|done| done == planned.list)
        && fs::read_to_string(at.join(SCRIPT)).is_ok_and(|done| done == planned.script)
        && fs::read_to_string(at.join(STAMP))
            .is_ok_and(|done| done == stamp(project, &planned.list))
        && at.join("gene_counts.tsv").is_file()
}

/// The size and time of each Salmon results file a list names.
fn stamp(project: &Path, list: &str) -> String {
    let mut text = String::new();
    for file in list
        .lines()
        .skip(1)
        .filter_map(|line| line.split('\t').nth(1))
    {
        let seen = fs::metadata(project.join(file)).ok().and_then(|meta| {
            let at = meta
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?;
            Some(format!("{}\t{}", meta.len(), at.as_nanos()))
        });
        text.push_str(&format!("{file}\t{}\n", seen.as_deref().unwrap_or("-")));
    }
    text
}

/// Whether every experiment with a counted sample has its table, added up
/// from its samples as they are now, the way in use.
pub(crate) fn all_current(project: &Path, route: ReadsRoute) -> Result<BTreeMap<String, bool>> {
    let analysis = guided::read(project)?;
    let selection = &analysis
        .reads
        .as_ref()
        .context("This analysis doesn't start from FASTQ.")?
        .selection;
    let settings = settings(project, route)?;
    let counted = counted(project, route)?;
    Ok(selection
        .experiments()
        .into_iter()
        .map(|experiment| {
            let samples = selection.samples_of(experiment);
            let current = planned(&settings, &counted, &samples, experiment)
                .is_some_and(|planned| is_current(project, experiment, &planned));
            (experiment.to_owned(), current)
        })
        .collect())
}

/// Adds up the experiments named (every one when `only` is none) from the
/// way's Salmon results, each from its own counted samples, unless its
/// table is already from the same ones. An experiment with no counted
/// sample gets no table.
pub(crate) fn add_up(project: &Path, route: ReadsRoute, only: Option<&[&str]>) -> Result<()> {
    let analysis = guided::read(project)?;
    if !analysis.splits_experiments() {
        return Ok(());
    }
    let selection = &analysis
        .reads
        .as_ref()
        .context("This analysis doesn't start from FASTQ.")?
        .selection;
    let settings = settings(project, route)?;
    let counted = counted(project, route)?;
    for experiment in selection.experiments() {
        if only.is_some_and(|only| !only.contains(&experiment)) {
            continue;
        }
        let samples = selection.samples_of(experiment);
        let Some(planned) = planned(&settings, &counted, &samples, experiment) else {
            continue;
        };
        if is_current(project, experiment, &planned) {
            continue;
        }
        let at = folder(project, experiment);
        fs::create_dir_all(&at)?;
        // An older table must not pass for this list's.
        let _ = fs::remove_file(at.join("gene_counts.tsv"));
        let _ = fs::remove_file(at.join(STAMP));
        let stamped = stamp(project, &planned.list);
        crate::files::write_atomic(&at.join(LIST), planned.list.as_bytes())?;
        crate::files::write_atomic(&at.join(SCRIPT), planned.script.as_bytes())?;
        run_script(project, &at, &at.join(SCRIPT))
            .with_context(|| format!("{experiment}’s counts weren’t added up."))?;
        if !at.join("gene_counts.tsv").is_file() {
            bail!("{experiment}’s counts weren’t added up: R wrote no table.");
        }
        crate::files::write_atomic(&at.join(STAMP), stamped.as_bytes())?;
    }
    Ok(())
}
