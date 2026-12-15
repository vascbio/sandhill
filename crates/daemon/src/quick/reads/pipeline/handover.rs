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
    GuidedLeftOut, GuidedPipeline, GuidedStatus, PIPELINE_COUNTS, PIPELINE_MULTIQC,
    PIPELINE_RESULTS, ReadsRoute,
};

use super::{Work, update_record};
use crate::quick::guided;
use crate::quick::reads::counts::{self, Handed};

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
        let symbol = super::super::display_gene_name(id, fields[1]);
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

/// Writes the rounded table and the pipeline's record. Read quality is
/// measured next, then [`take_over`] makes it the analysis's counts.
pub(crate) fn hand_over(
    project: &Path,
    work: &Work,
    nextflow_version: &str,
    java_version: &str,
    star_index: Option<String>,
) -> Result<Vec<String>> {
    let samples = round_counts(
        &project.join(PIPELINE_RESULTS).join(NFCORE_COUNTS),
        &project.join(PIPELINE_COUNTS),
    )?;
    update_record(project, |analysis| {
        let reads = analysis
            .reads
            .as_mut()
            .context("This analysis doesn't start from FASTQ.")?;
        reads.pipeline = Some(Box::new(GuidedPipeline {
            name: work.pipeline().pin().name.clone(),
            release: work.pipeline().pin().release.clone(),
            commit: work.pipeline().pin().commit.clone(),
            nextflow_version: nextflow_version.to_owned(),
            java_version: java_version.to_owned(),
            container: Some(work.container.clone()),
            reference: work.plan.reference.reference.clone(),
            gencode: work.plan.reference.gencode,
            star_index,
            star_built_here: work.star == super::StarUse::Build,
            counts: Some(PIPELINE_COUNTS.into()),
            samples: samples.clone(),
            atac: None,
        }));
        Ok(())
    })?;
    Ok(samples)
}

/// What the full pipeline hands to the analysis, from its record and
/// files: its table, Count the reads' step and its Read quality.
pub(crate) fn handed(project: &Path, work: &Work) -> Result<Option<Handed>> {
    let analysis = guided::read(project)?;
    let recorded = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_ref())
        .is_some_and(|record| record.counts.is_some());
    if !recorded || !project.join(PIPELINE_COUNTS).is_file() {
        return Ok(None);
    }
    let present = super::state::handover_samples(project);
    let expected: BTreeSet<&str> = work
        .samples
        .iter()
        .filter(|s| !work.leave_out.contains_key(&s.name))
        .map(|s| s.name.as_str())
        .collect();
    let progress = super::events::read_progress(project)?;
    let mut left_out: Vec<GuidedLeftOut> = work
        .leave_out
        .iter()
        .map(|(sample, reason)| GuidedLeftOut {
            sample: sample.clone(),
            reason: reason.clone(),
        })
        .collect();
    for name in expected
        .iter()
        .filter(|name| !present.iter().any(|s| s == *name))
    {
        let reason = progress
            .failures
            .iter()
            .find(|issue| issue.sample.as_deref() == Some(*name))
            .map_or_else(
                || "Missing from nf-core's counts.".to_owned(),
                |issue| issue.message.clone(),
            );
        left_out.push(GuidedLeftOut {
            sample: (*name).to_owned(),
            reason,
        });
    }
    let complete = expected
        .iter()
        .all(|name| present.iter().any(|s| s == name));
    Ok(Some(Handed {
        route: ReadsRoute::Pipeline,
        status: if complete && left_out.is_empty() {
            GuidedStatus::Done
        } else {
            GuidedStatus::Warning
        },
        sentence: format!(
            "{} of {} samples counted with {}.",
            present.len(),
            expected.len(),
            work.pipeline().pin().label()
        ),
        outputs: vec![PIPELINE_COUNTS.into()],
        left_out,
        quality: super::quality::saved(project),
        multiqc: project
            .join(PIPELINE_MULTIQC)
            .is_file()
            .then(|| PIPELINE_MULTIQC.into()),
    }))
}

/// The first count becomes the analysis's counts; beside a quick count in
/// use, the table waits for Use These Counts.
pub(crate) fn take_over(project: &Path, work: &Work) -> Result<()> {
    let Some(handed) = handed(project, work)? else {
        return Ok(());
    };
    update_record(project, |analysis| {
        if counts::waits_beside(analysis, ReadsRoute::Pipeline) {
            return Ok(());
        }
        counts::apply(project, analysis, &handed)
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
            "gene_id\tgene_name\tWT_1\tKO_1\nENSG1.1\tTP53\t10.5\t11.5\nENSG2.3\tNA\t0.49999\t2.5000001\nENSG3.1\t\t1e3\t0\nENSG4.2\tENSG4\t1\t2\nENSG5.7\tENSG5.7\t3\t4\n",
        )
        .unwrap();
        let target = dir.path().join("out.tsv");
        let samples = round_counts(&source, &target).unwrap();
        assert_eq!(samples, ["WT_1", "KO_1"]);
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            "gene_id\tgene_name\tWT_1\tKO_1\nENSG1.1\tTP53\t10\t12\nENSG2.3\tENSG2\t0\t3\nENSG3.1\tENSG3\t1000\t0\nENSG4.2\tENSG4\t1\t2\nENSG5.7\tENSG5\t3\t4\n"
        );
        fs::write(&source, "gene_id\tgene_name\tWT_1\nENSG1\tA\t-1\n").unwrap();
        assert!(round_counts(&source, &target).is_err());
        fs::write(&source, "id\tWT_1\nENSG1\t1\n").unwrap();
        assert!(round_counts(&source, &target).is_err());
    }
}
