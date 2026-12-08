//! Reuse the pinned deepTools container to read the finished indexed BAMs.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{PIPELINE_RESULTS, PipelineContainerKind};

use super::super::nf_core::ATACSEQ;
use super::super::{SheetSample, Work, atac, plan};
use crate::quick::reads::reference::atac::TSS;

const PROGRAM: &str = include_str!("tss.py");
const MOUNT: &str = "/sandhill-atac-results";
const LIBRARY: &str = "bwa/merged_library";
const SUFFIX: &str = ".mLb.clN.sorted.bam";
const DEEPTOOLS_DOCKER: &str = "quay.io/biocontainers/deeptools:3.5.6--pyhdfd78af_0";

pub(super) fn measure(
    project: &Path,
    work: &Work,
    samples: &[SheetSample],
) -> Option<BTreeMap<String, f64>> {
    let review = work.plan.atac.as_ref()?;
    let default_length = review.read_length?;
    let source = Path::new(&review.reference_files.iter().find(|f| f.label == TSS)?.path);
    let name = source.file_name()?.to_str()?;
    let name = name.strip_suffix(".gz").unwrap_or(name);
    let results = project.join(PIPELINE_RESULTS);
    let published = results.join("genome").join(name);
    let genes = if published.is_file() {
        &published
    } else if source.extension().is_some_and(|ext| ext == "bed") && source.is_file() {
        // The workflow uses an uncompressed supplied BED in place.
        source
    } else {
        return None;
    };
    let mut inputs = BTreeMap::new();
    for sample in samples {
        let Some(assignment) = &sample.atac else {
            continue;
        };
        let id = assignment.pipeline_sample();
        let basename = format!("{id}{SUFFIX}");
        if Path::new(&basename)
            .file_name()
            .and_then(|name| name.to_str())
            != Some(&basename)
            || !results.join(LIBRARY).join(&basename).is_file()
            || !results
                .join(LIBRARY)
                .join(format!("{basename}.bai"))
                .is_file()
        {
            continue;
        }
        let read_length = atac::read_length(std::slice::from_ref(sample)).unwrap_or(default_length);
        inputs.insert(basename, read_length);
    }
    if inputs.is_empty() {
        return None;
    }
    match run(work, &results, genes, &inputs) {
        Ok(scores) => Some(scores),
        Err(error) => {
            tracing::warn!(%error, "could not calculate ATAC TSS enrichment");
            None
        }
    }
}

fn run(
    work: &Work,
    results: &Path,
    genes: &Path,
    inputs: &BTreeMap<String, u32>,
) -> Result<BTreeMap<String, f64>> {
    let bind = format!("{}:{MOUNT}:ro", results.display());
    let mut command = Command::new(&work.container.path);
    command.current_dir("/");
    match work.container.kind {
        PipelineContainerKind::Apptainer | PipelineContainerKind::Singularity => {
            let tool = ATACSEQ
                .pin()
                .images
                .iter()
                .find(|image| {
                    image
                        .steps
                        .iter()
                        .any(|step| step == "DEEPTOOLS_COMPUTEMATRIX")
                })
                .context("The ATAC pin has no deepTools image.")?;
            let image = work
                .images
                .as_ref()
                .context("The deepTools image folder is unavailable.")?
                .join(plan::image_file(tool.uri(work.container.kind)));
            ensure!(image.is_file(), "The kept deepTools image is unavailable.");
            command.args([
                "exec",
                "--cleanenv",
                "--contain",
                "--no-home",
                "--bind",
                &bind,
            ]);
            command.arg(image);
        }
        PipelineContainerKind::Docker => {
            command.args([
                "run",
                "-i",
                "--rm",
                "--pull=never",
                "--network=none",
                "--read-only",
                "--volume",
                &bind,
                DEEPTOOLS_DOCKER,
            ]);
        }
        PipelineContainerKind::Podman => anyhow::bail!("The ATAC container is unavailable."),
    }
    command
        .args(["python", "-B", "-c", PROGRAM, "-"])
        .stdin(Stdio::from(File::open(genes)?));
    for (bam, length) in inputs {
        command
            .arg(format!("{MOUNT}/{LIBRARY}/{bam}"))
            .arg(length.to_string());
    }
    let output = command
        .output()
        .context("Could not start the deepTools image.")?;
    let messages = String::from_utf8_lossy(&output.stderr);
    ensure!(
        output.status.success(),
        "TSS calculation exited with {}. {}",
        output.status,
        messages.trim()
    );
    if !messages.trim().is_empty() {
        tracing::warn!("{}", messages.trim());
    }
    let mut scores = BTreeMap::new();
    for line in String::from_utf8(output.stdout)?.lines() {
        let (file, score): (String, Option<f64>) = serde_json::from_str(line)?;
        if let Some(score) = score.filter(|score| score.is_finite() && *score >= 0.)
            && let Some(id) = file.strip_suffix(SUFFIX)
        {
            scores.insert(id.into(), score);
        }
    }
    Ok(scores)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use super::PROGRAM;

    #[test]
    fn tss_score_uses_both_flanks_and_the_highest_oriented_bin() {
        let python = "/usr/bin/python3";
        if !Path::new(python).is_file() {
            eprintln!("Skipping the TSS calculation check: system Python is missing.");
            return;
        }
        let test = r#"
from types import SimpleNamespace

class Alignment:
    references = ("chr1",)
    lengths = (10001,)

    def fetch(self, chrom, start, stop):
        assert (chrom, start, stop) == ("chr1", 3050, 6951)
        def read(position, length, reverse=False):
            return SimpleNamespace(reference_start=position,
                                   is_reverse=reverse, cigartuples=[(0, length)])
        # After the shift, background is 1 at each flank and the
        # off-center peak is 8, with half the reads on each strand.
        return [read(3050, 110), read(6841, 110, True)] + [
            read(5120 if reverse else 5220, 100, reverse)
            for reverse in (False, True) for _ in range(4)
        ]

# The minus-strand interval reverses the off-center peak without changing
# its height. Repeat the forward interval to exercise aggregation.
assert score(Alignment(), [("chr1", 5000, 5001, "+")] * 2, 100) == 8
assert score(Alignment(), [("chr1", 5000, 5001, "-")], 100) == 8
assert score(Alignment(), [("chr1", 5000, 5001, "+"), ("chr1", 5000, 5001, "-")], 100) == 4
"#;
        let (functions, _) = PROGRAM.split_once("\nif __name__").unwrap();
        let program = format!("{functions}\n{test}");
        let result = Command::new(python)
            .args(["-I", "-B", "-c", &program])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
