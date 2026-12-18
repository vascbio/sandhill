//! Which count table the analysis uses (FASTQ phase 4b). The record names it
//! (`reads.counts`), and it is the analysis's one `counts` input. A second
//! count waits beside the first in its own folder until Use These Counts,
//! which keeps the other table, applies its way's Count the reads and Read
//! quality to the record, and marks the steps after them out of date, by
//! the rule the Guide already has when the counts change.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedLeftOut, GuidedStatus, GuidedStep,
    GuidedStepId, PIPELINE_COUNTS, READS_COUNTS, ReadsQuality, ReadsRoute, generated_counts,
};

use crate::quick::guided;

/// The table each way hands over, project-relative.
pub(crate) fn file(route: ReadsRoute) -> &'static str {
    match route {
        // Single-cell counting makes matrices and has one way; it never
        // switches tables.
        ReadsRoute::Quick | ReadsRoute::SingleCell => READS_COUNTS,
        ReadsRoute::Pipeline => PIPELINE_COUNTS,
    }
}

/// The way whose table the analysis uses, once one is its `counts` input.
pub(crate) fn in_use(analysis: &GuidedAnalysis) -> Option<ReadsRoute> {
    match analysis.reads_counts()? {
        PIPELINE_COUNTS => Some(ReadsRoute::Pipeline),
        sandhill_proto::ATAC_COUNTS => None,
        _ => Some(ReadsRoute::Quick),
    }
}

/// What a finished way hands to the record: its table, Count the reads'
/// step and its Read quality.
#[derive(Debug, Clone)]
pub(crate) struct Handed {
    pub route: ReadsRoute,
    pub status: GuidedStatus,
    pub sentence: String,
    pub outputs: Vec<String>,
    pub left_out: Vec<GuidedLeftOut>,
    /// The way's Read quality, once measured.
    pub quality: Option<ReadsQuality>,
    /// MultiQC's report, Read quality's output when its numbers are missing.
    pub multiqc: Option<String>,
}

/// Whether this way's table should wait beside another way's in use.
pub(crate) fn waits_beside(analysis: &GuidedAnalysis, route: ReadsRoute) -> bool {
    in_use(analysis).is_some_and(|used| used != route)
}

/// Makes `handed` the analysis's counts: its table becomes the one `counts`
/// input, the record names it, and Count the reads and Read quality show
/// its way. A different table, or the same one changed, puts the steps
/// after Read quality out of date.
pub(crate) fn apply(project: &Path, analysis: &mut GuidedAnalysis, handed: &Handed) -> Result<()> {
    set_input(project, analysis, file(handed.route))?;
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::CountReads)
    {
        step.status = handed.status;
        step.outputs.clone_from(&handed.outputs);
        step.sentence = Some(handed.sentence.clone());
        step.left_out.clone_from(&handed.left_out);
    }
    if let Some(step) = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::ReadQuality)
    {
        match &handed.quality {
            Some(quality) => super::summary::record_step(step, quality)?,
            None => {
                *step = GuidedStep::new(GuidedStepId::ReadQuality);
                step.outputs = handed.multiqc.iter().cloned().collect();
            }
        }
    }
    Ok(())
}

pub(super) fn set_input(project: &Path, analysis: &mut GuidedAnalysis, file: &str) -> Result<()> {
    let path = project.join(file);
    let checksum = guided::file_sha256(&path)
        .with_context(|| format!("The count table {file} can't be read."))?;
    let bytes = fs::metadata(&path)?.len();
    let previous = analysis.reads_counts().map(str::to_owned).and_then(|old| {
        analysis
            .inputs
            .iter()
            .find(|input| input.role.is_counts() && input.file == old)
            .map(|input| (old, input.sha256.clone()))
    });
    let reads = analysis
        .reads
        .as_mut()
        .context("This analysis doesn't start from FASTQ.")?;
    reads.counts = Some(file.into());
    if previous.is_some_and(|(old, sha)| old != file || sha != checksum) {
        // The counts changed: the steps after them go out of date.
        for step in analysis.steps.iter_mut().skip(3) {
            if step.status != GuidedStatus::NotRun {
                step.status = GuidedStatus::OutOfDate;
            }
        }
    }
    // One counts input: the table in use. The other stays where it is.
    analysis
        .inputs
        .retain(|input| !(input.role.is_counts() && generated_counts(&input.file)));
    analysis.inputs.push(GuidedInput {
        role: GuidedInputRole::Counts,
        file: file.into(),
        source: file.into(),
        bytes: Some(bytes),
        sha256: checksum,
        downloaded: None,
        sample: None,
    });
    Ok(())
}

/// Use These Counts: the way's finished table becomes the analysis's counts.
/// The caller holds both ways' locks, so neither is counting.
pub(crate) fn use_counts(project: &Path, handed: &Handed) -> Result<GuidedAnalysis> {
    let _record = guided::record_lock(project)?;
    let mut analysis = guided::read(project)?;
    ensure!(
        analysis.reads.is_some(),
        "This analysis doesn't start from FASTQ."
    );
    if in_use(&analysis) == Some(handed.route) && analysis.reads_counts().is_some() {
        return Ok(analysis);
    }
    apply(project, &mut analysis, handed)?;
    guided::save_record(project, &analysis)?;
    Ok(analysis)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sandhill_proto::{GuidedKind, GuidedLanguage, GuidedReads, ReadsOrganism, ReadsSelection};

    pub(crate) fn analysis() -> GuidedAnalysis {
        let mut analysis = GuidedAnalysis {
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            language: GuidedLanguage::R,
            name: "KO vs WT".into(),
            inputs: Vec::new(),
            reads: Some(GuidedReads {
                selection: ReadsSelection {
                    organism: ReadsOrganism::Human,
                    samples: Vec::new(),
                    sample_sheet: None,
                    reference: None,
                },
                reference: None,
                tools: Vec::new(),
                counts: None,
                pipeline: None,
                compare_in_report: false,
                fastq_checksum_issues: Default::default(),
                atac: None,
                counted_in: None,
                made: Vec::new(),
            }),
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            figure_colours: None,
            steps: Vec::new(),
            report_file: None,
            report_sha256: None,
            design: None,
        };
        analysis.add_missing_steps();
        analysis
    }

    fn handed(route: ReadsRoute, sentence: &str) -> Handed {
        Handed {
            route,
            status: GuidedStatus::Done,
            sentence: sentence.into(),
            outputs: vec![file(route).into()],
            left_out: Vec::new(),
            quality: None,
            multiqc: Some(format!("{}/multiqc.html", route_folder(route))),
        }
    }

    fn route_folder(route: ReadsRoute) -> &'static str {
        match route {
            ReadsRoute::Quick | ReadsRoute::SingleCell => "results/reads",
            ReadsRoute::Pipeline => "results/pipeline",
        }
    }

    #[test]
    fn switching_keeps_one_counts_input_and_outdates_the_later_steps() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let project = dir.path();
        for route in [ReadsRoute::Quick, ReadsRoute::Pipeline] {
            let path = project.join(file(route));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                &path,
                format!("gene_id\tgene_name\tWT_1\nG1\tA\t{route:?}\n"),
            )
            .unwrap();
        }
        let mut analysis = analysis();
        apply(
            project,
            &mut analysis,
            &handed(ReadsRoute::Quick, "12 of 12 samples counted."),
        )
        .unwrap();
        assert_eq!(in_use(&analysis), Some(ReadsRoute::Quick));
        assert!(!waits_beside(&analysis, ReadsRoute::Quick));
        assert!(waits_beside(&analysis, ReadsRoute::Pipeline));
        // The first table puts nothing out of date.
        let samples = analysis
            .steps
            .iter()
            .position(|s| s.id == GuidedStepId::Samples)
            .unwrap();
        analysis.steps[samples].status = GuidedStatus::Done;
        let report = analysis
            .steps
            .iter()
            .position(|s| s.id == GuidedStepId::Report)
            .unwrap();
        assert_eq!(analysis.steps[report].status, GuidedStatus::NotRun);
        apply(
            project,
            &mut analysis,
            &handed(
                ReadsRoute::Pipeline,
                "12 of 12 samples counted with nf-core/rnaseq 3.28.0.",
            ),
        )
        .unwrap();
        assert_eq!(in_use(&analysis), Some(ReadsRoute::Pipeline));
        let counts: Vec<_> = analysis
            .inputs
            .iter()
            .filter(|i| i.role.is_counts())
            .map(|i| i.file.as_str())
            .collect();
        assert_eq!(counts, [PIPELINE_COUNTS]);
        assert_eq!(analysis.steps[samples].status, GuidedStatus::OutOfDate);
        // Steps never run stay so.
        assert_eq!(analysis.steps[report].status, GuidedStatus::NotRun);
        let count = analysis
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::CountReads)
            .unwrap();
        assert_eq!(
            count.sentence.as_deref(),
            Some("12 of 12 samples counted with nf-core/rnaseq 3.28.0.")
        );
        let quality = analysis
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::ReadQuality)
            .unwrap();
        assert_eq!(quality.outputs, ["results/pipeline/multiqc.html"]);
        assert!(quality.facts.is_null());
        // The quick count's table is kept.
        assert!(project.join(READS_COUNTS).is_file());
    }
}
