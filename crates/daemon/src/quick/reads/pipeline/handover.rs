//! The counts handed on. nf-core's `salmon.merged.gene_counts_length_scaled.tsv`
//! holds tximport's length-scaled counts, the kind the quick count uses;
//! Sandhill rounds them (the settled rule) and writes them in the quick
//! count's shape. As the only count, the table becomes the analysis's
//! counts; beside a quick count it waits for Use These Counts (4b).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    GuidedInput, GuidedInputRole, GuidedLeftOut, GuidedPipeline, GuidedStatus, GuidedStepId,
    PIPELINE_COUNTS, PIPELINE_MULTIQC, PIPELINE_RESULTS, READS_COUNTS, ReadsQuality,
};

use super::{PIN, Work, update_record};
use crate::quick::guided;

pub(crate) const NFCORE_COUNTS: &str = "star_salmon/salmon.merged.gene_counts_length_scaled.tsv";

/// The rounded table, and the samples it holds.
pub(crate) fn round_counts(source: &Path, target: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(source)
        .with_context(|| format!("nf-core's count table {} can't be read.", source.display()))?;
    let mut lines = text.lines();
    let header: Vec<&str> = lines
        .next()
        .context("nf-core's count table is empty.")?
        .split('\t')
        .collect();
    ensure!(
        header.len() > 2 && header[0] == "gene_id" && header[1] == "gene_name",
        "nf-core's count table doesn't start with gene_id and gene_name."
    );
    let samples: Vec<String> = header[2..].iter().map(|s| (*s).to_owned()).collect();
    let mut out = header.join("\t");
    out.push('\n');
    for (row, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        ensure!(
            fields.len() == header.len(),
            "Row {} of nf-core's count table has {} fields, not {}.",
            row + 2,
            fields.len(),
            header.len()
        );
        let id = fields[0];
        let symbol = match fields[1] {
            "" | "NA" => id,
            name => name,
        };
        let _ = write!(out, "{id}\t{symbol}");
        for value in &fields[2..] {
            let n: f64 = value
                .parse()
                .ok()
                .filter(|n: &f64| n.is_finite() && *n >= 0.)
                .with_context(|| format!("nf-core's count table has an invalid count: {value}"))?;
            // R's round(), as the quick count uses: halves to even.
            let _ = write!(out, "\t{}", n.round_ties_even() as u64);
        }
        out.push('\n');
    }
    crate::files::write_atomic(target, out.as_bytes())?;
    Ok(samples)
}

/// Writes the rounded table and records it: the pipeline's record always,
/// and the analysis's counts when no other table is in use.
pub(crate) fn hand_over(
    project: &Path,
    work: &Work,
    nextflow_version: &str,
    java_version: &str,
    star_index: Option<String>,
    left_out: &[GuidedLeftOut],
) -> Result<Vec<String>> {
    let samples = round_counts(
        &project.join(PIPELINE_RESULTS).join(NFCORE_COUNTS),
        &project.join(PIPELINE_COUNTS),
    )?;
    let checksum = guided::file_sha256(&project.join(PIPELINE_COUNTS))?;
    let bytes = fs::metadata(project.join(PIPELINE_COUNTS))?.len();
    let expected: BTreeSet<&str> = work
        .samples
        .iter()
        .filter(|s| !work.leave_out.contains_key(&s.name))
        .map(|s| s.name.as_str())
        .collect();
    let complete = expected
        .iter()
        .all(|name| samples.iter().any(|s| s == name));
    update_record(project, |analysis| {
        let reads = analysis
            .reads
            .as_mut()
            .context("This analysis doesn't start from FASTQ.")?;
        reads.pipeline = Some(Box::new(GuidedPipeline {
            name: PIN.name.clone(),
            release: PIN.release.clone(),
            commit: PIN.commit.clone(),
            nextflow_version: nextflow_version.to_owned(),
            java_version: java_version.to_owned(),
            container: Some(work.container.clone()),
            reference: work.plan.reference.reference.clone(),
            gencode: work.plan.reference.gencode,
            star_index,
            star_built_here: work.star == super::StarUse::Build,
            counts: Some(PIPELINE_COUNTS.into()),
            samples: samples.clone(),
        }));
        let quick_in_use = reads
            .counts
            .as_deref()
            .is_some_and(|file| file != PIPELINE_COUNTS)
            || (reads.counts.is_none()
                && analysis
                    .inputs
                    .iter()
                    .any(|input| input.file == READS_COUNTS));
        if quick_in_use {
            // A second count: it waits beside the first for Use These Counts.
            return Ok(());
        }
        reads.counts = Some(PIPELINE_COUNTS.into());
        let old = analysis
            .inputs
            .iter()
            .find(|input| input.file == PIPELINE_COUNTS)
            .map(|input| input.sha256.clone());
        if old.is_some_and(|sha| sha != checksum) {
            // The counts changed: the steps after them go out of date.
            for step in analysis.steps.iter_mut().skip(3) {
                if step.status != GuidedStatus::NotRun {
                    step.status = GuidedStatus::OutOfDate;
                }
            }
        }
        analysis
            .inputs
            .retain(|input| input.file != PIPELINE_COUNTS);
        analysis.inputs.push(GuidedInput {
            role: GuidedInputRole::Counts,
            file: PIPELINE_COUNTS.into(),
            source: PIPELINE_COUNTS.into(),
            bytes: Some(bytes),
            sha256: checksum.clone(),
            downloaded: None,
            sample: None,
        });
        if let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::CountReads)
        {
            step.status = if complete && left_out.is_empty() {
                GuidedStatus::Done
            } else {
                GuidedStatus::Warning
            };
            step.outputs = vec![PIPELINE_COUNTS.into()];
            step.sentence = Some(format!(
                "{} of {} samples counted with {}.",
                samples.len(),
                expected.len(),
                PIN.label()
            ));
            step.left_out = left_out.to_vec();
        }
        if let Some(step) = analysis
            .steps
            .iter_mut()
            .find(|step| step.id == GuidedStepId::ReadQuality)
        {
            step.outputs = if project.join(PIPELINE_MULTIQC).is_file() {
                vec![PIPELINE_MULTIQC.into()]
            } else {
                Vec::new()
            };
        }
        Ok(())
    })?;
    Ok(samples)
}

/// Records Read quality in its step when the pipeline's counts are the
/// analysis's, so the page and the report read it as the quick count's.
pub(crate) fn record_quality(project: &Path, quality: &ReadsQuality) -> Result<()> {
    update_record(project, |analysis| {
        if analysis.reads_counts() == Some(PIPELINE_COUNTS) {
            crate::quick::reads::summary::record(analysis, quality)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_rounded_halves_to_even_and_symbols_filled() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let source = dir.path().join("in.tsv");
        fs::write(
            &source,
            "gene_id\tgene_name\tWT_1\tKO_1\nENSG1.1\tTP53\t10.5\t11.5\nENSG2.3\tNA\t0.49999\t2.5000001\nENSG3.1\t\t1e3\t0\n",
        )
        .unwrap();
        let target = dir.path().join("out.tsv");
        let samples = round_counts(&source, &target).unwrap();
        assert_eq!(samples, ["WT_1", "KO_1"]);
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            "gene_id\tgene_name\tWT_1\tKO_1\nENSG1.1\tTP53\t10\t12\nENSG2.3\tENSG2.3\t0\t3\nENSG3.1\tENSG3.1\t1000\t0\n"
        );
        fs::write(&source, "gene_id\tgene_name\tWT_1\nENSG1\tA\t-1\n").unwrap();
        assert!(round_counts(&source, &target).is_err());
        fs::write(&source, "id\tWT_1\nENSG1\t1\n").unwrap();
        assert!(round_counts(&source, &target).is_err());
    }
}
