//! The ATAC route of the same worker, using human test fixtures.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sandhill_proto::{
    ATAC_COUNTS, ATAC_LIBRARY_SIZES, ATAC_REGIONS, AtacAssignment, GuidedStepId, PIPELINE_PARAMS,
    PIPELINE_RESULTS, PIPELINE_SCRIPT, PIPELINE_SHEET, PipelineContainerKind, PipelineDeleteKind,
    PipelineFailureKind, PipelineSampleStage, PipelineStage, PipelineStarIndexState, ReadsOrganism,
    ReadsReferencePlan, ReadsSelection, ReadsSheet,
};

use super::tests::{file, quiet, reference_used, test_plan};
use super::*;
use crate::quick::reads::{self, reference::pipeline::Sources};
use crate::quick::test_common::{TempDir, tempdir};

struct Fixture {
    folder: TempDir,
    project: PathBuf,
    sources: Sources,
    work: Work,
}

fn copy(path: &Path, data: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn project(root: &Path, single_end: bool, pending: bool) -> PathBuf {
    let fastq = Path::new(crate::quick::reads::reference::tests::FIXTURE).join("fastq");
    let samples = reads::find::find(&fastq, false).unwrap().samples;
    let choice = [
        ("control1", "Control arm", 1),
        ("control2", "Control arm", 2),
        ("treated1", "Test arm", 1),
    ];
    let choice = if single_end { &choice[..1] } else { &choice };
    let samples = samples
        .into_iter()
        .filter(|row| choice.iter().any(|(sample, _, _)| row.name == *sample))
        .map(|mut row| {
            if single_end {
                for lane in &mut row.lanes {
                    lane.read2 = None;
                }
            }
            row
        })
        .collect();
    let assignments = choice
        .iter()
        .map(|&(sample, group, replicate)| AtacAssignment {
            sample: sample.into(),
            group: group.into(),
            replicate,
            ..AtacAssignment::default()
        })
        .collect();
    reads::create_atac(
        root.to_str().unwrap(),
        "Human ATAC",
        ReadsSelection {
            organism: ReadsOrganism::Human,
            samples,
            sample_sheet: None,
            reference: None,
        },
        assignments,
        pending,
        None,
    )
    .unwrap()
}

fn fixture(nextflow: Option<&Path>, transform: impl FnOnce(String) -> String) -> Fixture {
    fixture_for(nextflow, transform, false)
}

fn fixture_for(
    nextflow: Option<&Path>,
    transform: impl FnOnce(String) -> String,
    single_end: bool,
) -> Fixture {
    let folder = tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let project = project(&root, single_end, false);
    let analysis = guided::read(&project).unwrap();
    let samples = sheet_samples(&project, &analysis, &Default::default()).unwrap();
    let release = root.join("refs/human-50");
    copy(&release.join(".sandhill-reference"), "GENCODE");
    let sources = Sources {
        release,
        reference: ReadsReferencePlan {
            reference: reference_used(&root),
            ready: true,
            files: Vec::new(),
            download_bytes: 0,
            copy_bytes: 0,
            build_bytes: 0,
            build_seconds: 0,
            note: String::new(),
        },
        genome: file("genome.fa.gz"),
        annotation: file("genes.gtf.gz"),
        gencode: true,
    };
    let review = atac::review(Some(&sources), &samples, Some(50));
    let environment = root.join("nextflow-tools");
    let home = plan::nextflow_home(&environment);
    let own = root.join("tools");
    let prefix = nextflow.unwrap_or(&own);
    if nextflow.is_none() {
        let standin = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/pipeline/standin/nextflow");
        let bin = prefix.join("bin/nextflow");
        copy(
            &bin,
            &format!(
                "#!/bin/bash\nexec {} \"$@\"\n",
                crate::agents::shell_quote(&standin.to_string_lossy())
            ),
        );
        fs::set_permissions(bin, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let work_folder = root.join("work");
    let mut files = files::render(&files::Inputs {
        pipeline: &nf_core::ATACSEQ,
        project: &project,
        analysis_name: "Human ATAC",
        samples: &samples,
        fasta: &sources.genome_path(),
        gtf: &sources.annotation_path(),
        gencode: false,
        atac: Some(&review),
        star: &StarUse::Build,
        cores: 4,
        memory_bytes: 16 << 30,
        container: PipelineContainerKind::Apptainer,
        images: None,
        work_folder: &work_folder,
        tools: prefix,
        nextflow_home: &home,
    })
    .unwrap();
    let script = files
        .iter_mut()
        .find(|file| file.path == PIPELINE_SCRIPT)
        .unwrap();
    let clean = script
        .text
        .lines()
        .filter(|line| !line.contains("APPTAINER") && !line.starts_with("scratch="))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    script.text = transform(clean);
    // The worker's ordinary in-project folder is used by the tests.
    let folder_name = project.join("pipeline/work");
    script.text = script
        .text
        .replace(work_folder.to_str().unwrap(), folder_name.to_str().unwrap());
    let mut plan = test_plan(&root, files, prefix, &folder_name);
    plan.pipeline = plan::release(
        &nf_core::ATACSEQ,
        PipelineContainerKind::Apptainer,
        None,
        &home,
    );
    plan.atac = Some(review);
    run::approve_with(&project, plan, environment).unwrap();
    let work = work(&project).unwrap();
    Fixture {
        folder,
        project,
        sources,
        work,
    }
}

fn scenario(fixture: &Fixture, tail: &str, first: &str) {
    let root = fixture.folder.path().canonicalize().unwrap();
    let templates = root.join("templates");
    let steps = root.join("steps.tsv");
    copy(&steps, &format!("{first}{tail}"));
    copy(
        &fixture.project.join("pipeline/standin-scenario"),
        &format!("{}\n{}\n", steps.display(), templates.display()),
    );
    for suffix in ["amb", "ann", "bwt", "pac", "sa"] {
        copy(
            &templates.join(format!("BWA_INDEX/genome/index/bwa/GRCh38.{suffix}")),
            "mock index file\n",
        );
    }
    let raw = "80000000 + 0 in total (QC-passed reads + QC-failed reads)\n80000000 + 0 primary\n76000000 + 0 primary mapped (95.00% : N/A)\n";
    for (id, n) in [
        ("Control_arm_REP1_T1", 31_000_000),
        ("Control_arm_REP1_T2", 12_000),
        ("Control_arm_REP2_T1", 32_000_000),
        ("Test_arm_REP1_T1", 9500),
    ] {
        copy(
            &templates.join(format!(
                "TRIMGALORE@{id}/trimgalore/logs/SAMPLE_2.fastq.gz_trimming_report.txt"
            )),
            &format!(
                "40000000 sequences processed in total\nSequences removed because they became shorter than the length cutoff of 20 bp:\t{}\n",
                40_000_000 - n
            ),
        );
    }
    let library = "metrics/bwa/merged_library";
    copy(
        &templates.join(format!(
            "{library}/samtools_stats/SAMPLE.mLb.mkD.sorted.bam.flagstat"
        )),
        raw,
    );
    copy(
        &templates.join(format!(
            "{library}/samtools_stats/SAMPLE.mLb.clN.sorted.bam.flagstat"
        )),
        "30000000 + 0 read1\n30000000 + 0 primary mapped\n",
    );
    copy(
        &templates.join(format!("{library}/SAMPLE.mLb.clN.sorted.bam")),
        "alignment\n",
    );
    copy(
        &templates.join(format!("{library}/ataqv/narrow_peak/SAMPLE.ataqv.json")),
        r#"[{"metrics":{"total_reads":1000,"hqaa":700,"total_autosomal_reads":800,"total_mitochondrial_reads":150,"duplicate_autosomal_reads":48,"tss_enrichment":8.5,"fragment_length_counts":[]}}]"#,
    );
    copy(
        &templates.join(format!(
            "{library}/picard_metrics/SAMPLE.mLb.clN.insert_size_metrics"
        )),
        "## HISTOGRAM\tjava.lang.Integer\ninsert_size\tAll_Reads.fr_count\n50\t100\n180\t50\n",
    );
    copy(
        &templates.join(format!(
            "{library}/deeptools/plotprofile/SAMPLE.mLb.clN.reference_point.computeMatrix.vals.mat.tab"
        )),
        "#genes:2\n#downstream:3000\tupstream:3000\tbody:0\tbin size:1000\tunscaled 5 prime:0\tunscaled 3 prime:0\ngenes:2\tSAMPLE\tSAMPLE\tSAMPLE\tSAMPLE\tSAMPLE\tSAMPLE\n1\t2\t6\t5\t3\t1\n1\t2\t8\t7\t3\t1\n",
    );
    copy(
        &templates.join(format!(
            "{library}/macs3/narrow_peak/SAMPLE.mLb.clN_peaks.narrowPeak"
        )),
        "chr1\t10000\t10100\tfirst\t10\t.\t8.5\t10\t10\t55\nchr1\t10300\t10500\tsecond\t5\t.\t3.5\t6\t6\t45\n",
    );
    let consensus = templates.join("counts/bwa/merged_library/macs3/narrow_peak/consensus");
    copy(
        &consensus.join("consensus_peaks.mLb.clN.bed"),
        "chr1\t10300\t10500\tInterval_2\nchr1\t10000\t10100\tInterval_1\n",
    );
    let sample_columns = "Control_arm_REP2.mLb.clN.sorted.bam\tControl_arm_REP1.mLb.clN.sorted.bam";
    copy(
        &consensus.join("consensus_peaks.mLb.clN.featureCounts.tsv"),
        &format!(
            "# featureCounts v2.0.1\nGeneid\tChr\tStart\tEnd\tStrand\tLength\t{sample_columns}\nInterval_2\tchr1\t10300\t10500\t+\t201\t190\t450\nInterval_1\tchr1\t10000\t10100\t+\t101\t200\t350\n"
        ),
    );
    copy(
        &consensus.join("consensus_peaks.mLb.clN.featureCounts.tsv.summary"),
        &format!("Status\t{sample_columns}\nAssigned\t300\t600\nUnassigned_NoFeatures\t700\t400\n"),
    );
    copy(
        &templates.join("report/multiqc/narrow_peak/multiqc_report.html"),
        "<html>MultiQC</html>",
    );
    copy(
        &templates.join("report/bwa/merged_library/ataqv/narrow_peak/html/index.html"),
        "<html>ataqv</html>",
    );
    copy(
        &templates.join("tracks/bwa/merged_replicate/bigwig/SAMPLE.mRp.clN.bigWig"),
        "track\n",
    );
}

const FIRST: &str = "01/111111\tNFCORE_ATACSEQ:PREPARE_GENOME:BWA_INDEX\tgenome.fa\tCOMPLETED\t0\t1\t0\tBWA_INDEX\n\
    02/222221\tNFCORE_ATACSEQ:ATACSEQ:FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE\tControl_arm_REP1_T1\tCOMPLETED\t0\t1\t0\tTRIMGALORE\n\
    03/333332\tNFCORE_ATACSEQ:ATACSEQ:FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE\tControl_arm_REP1_T2\tCOMPLETED\t0\t1\t0\tTRIMGALORE\n\
    04/444443\tNFCORE_ATACSEQ:ATACSEQ:FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE\tControl_arm_REP2_T1\tCOMPLETED\t0\t1\t0\tTRIMGALORE\n\
    05/555554\tNFCORE_ATACSEQ:ATACSEQ:FASTQ_FASTQC_UMITOOLS_TRIMGALORE:TRIMGALORE\tTest_arm_REP1_T1\tCOMPLETED\t0\t1\t0\tTRIMGALORE\n";
const RESULTS: &str = "06/666661\tNFCORE_ATACSEQ:ATACSEQ:MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:MACS3_CALLPEAK\tControl_arm_REP1\tCOMPLETED\t0\t1\t0\tmetrics\n\
    07/777772\tNFCORE_ATACSEQ:ATACSEQ:MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:MACS3_CALLPEAK\tControl_arm_REP2\tCOMPLETED\t0\t1\t0\tmetrics\n\
    08/888883\tNFCORE_ATACSEQ:ATACSEQ:MERGED_LIBRARY_CONSENSUS_PEAKS:SUBREAD_FEATURECOUNTS\tconsensus\tCOMPLETED\t0\t1\t0\tcounts\n\
    09/999994\tNFCORE_ATACSEQ:ATACSEQ:MULTIQC\t-\tCOMPLETED\t0\t1\t0\treport\n";
const TRACK: &str = "0a/aaaaa5\tNFCORE_ATACSEQ:ATACSEQ:MERGED_REPLICATE_BAM_TO_BIGWIG:UCSC_BEDGRAPHTOBIGWIG\tControl_arm\tCOMPLETED\t0\t1\t0\ttracks\n";
const MEMORY: &str = "0b/bbbbb5\tNFCORE_ATACSEQ:ATACSEQ:MERGED_REPLICATE_BAM_TO_BIGWIG:BEDTOOLS_GENOMECOV\tControl_arm\tFAILED\t137\t2\t0\t-\n";

fn attempt(
    fixture: &mut Fixture,
    resume: bool,
    stop: &AtomicBool,
) -> std::result::Result<(), anyhow::Error> {
    attempt_with(fixture, resume, stop, &quiet())
}

fn attempt_with(
    fixture: &mut Fixture,
    resume: bool,
    stop: &AtomicBool,
    watch: &run::Watch,
) -> std::result::Result<(), anyhow::Error> {
    events::event(
        &fixture.project,
        "begin",
        if resume { "resume" } else { "" },
        "",
    )
    .unwrap();
    let result = run::run(
        &fixture.project,
        &mut fixture.work,
        resume,
        stop,
        Some(&fixture.sources),
        watch,
    );
    run::finish(&fixture.project, &fixture.work, result.as_ref().err(), stop);
    result
}

#[test]
fn a_reference_failure_before_nextflow_can_continue_once_the_worker_exits() {
    use sandhill_proto::TerminalInfo;

    let fixture = fixture(None, |script| script);
    let mut job: TerminalInfo = serde_json::from_value(serde_json::json!({
        "id": "find-peaks",
        "kind": "job",
        "title": nf_core::ATACSEQ.title,
        "cwd": fixture.project,
        "created_ms": 0,
        "running": true,
        "end": 0
    }))
    .unwrap();
    let project = &fixture.project;
    events::event(project, "begin", "", &job.id).unwrap();
    events::stage(project, PipelineStage::DownloadingGenome, "").unwrap();
    let error = anyhow::Error::new(run::Reported(failure::reference(
        &nf_core::ATACSEQ,
        &fixture.sources,
        &std::io::Error::from(std::io::ErrorKind::StorageFull).into(),
    )));
    run::finish(
        project,
        &fixture.work,
        Some(&error),
        &AtomicBool::new(false),
    );

    assert!(!fixture.work.work_folder.exists());
    let closing = run_state(project, Some(&job), false).unwrap();
    assert_eq!(closing.stage, PipelineStage::Failed);
    assert!(closing.terminal_running);
    assert!(!closing.can_continue);
    job.running = false;
    let stopped = run_state(project, Some(&job), false).unwrap();
    assert_eq!(stopped.failures[0].kind, PipelineFailureKind::Reference);
    assert!(!stopped.terminal_running);
    assert!(stopped.can_continue);
}

/// The R for figure tests: `SANDHILL_TEST_RSCRIPT`, else Homebrew's.
fn test_rscript() -> Option<PathBuf> {
    std::env::var_os("SANDHILL_TEST_RSCRIPT")
        .map_or_else(|| PathBuf::from("/opt/homebrew/bin/Rscript"), PathBuf::from)
        .canonicalize()
        .ok()
        .filter(|path| path.is_file())
}

#[test]
fn atac_read_quality_draws_four_figures_with_r_and_records_them_on_the_step() {
    let Some(rscript) = test_rscript() else {
        eprintln!(
            "skipping ATAC-seq Read quality's figures: R is needed (SANDHILL_TEST_RSCRIPT or /opt/homebrew/bin/Rscript)"
        );
        return;
    };
    let mut fixture = fixture(None, |script| script);
    scenario(&fixture, &format!("{RESULTS}{TRACK}"), FIRST);
    let watch = run::Watch {
        rscript: run::Rscript::Use(rscript),
        ..quiet()
    };
    attempt_with(&mut fixture, false, &AtomicBool::new(false), &watch).unwrap();
    let project = &fixture.project;

    // The made-up human measurements R read, beside Read quality's table.
    let tables = project.join("results/peaks/read_quality_figures");
    assert_eq!(
        fs::read_to_string(tables.join("samples.tsv")).unwrap(),
        "sample\tgroup\tpaired_end\tusable_fragments\tfrip\n\
         control1\tControl arm\ttrue\t30000000\t0.6\n\
         control2\tControl arm\ttrue\t30000000\t0.3\n\
         treated1\tTest arm\ttrue\t\t\n"
    );
    assert!(
        fs::read_to_string(tables.join("fragment_sizes.tsv"))
            .unwrap()
            .starts_with("sample\tlength\tcount\ncontrol1\t50\t100\ncontrol1\t180\t50\n")
    );
    assert!(
        fs::read_to_string(tables.join("gene_starts.tsv"))
            .unwrap()
            .starts_with("sample\toffset\tsignal\ncontrol1\t-2500\t1\n")
    );

    let quality = atac_quality::saved(project).unwrap();
    let expected = [
        (
            "results/figures/read-quality-fragment-sizes.png",
            "Fragment sizes",
        ),
        (
            "results/figures/read-quality-gene-starts.png",
            "Signal around gene starts",
        ),
        (
            "results/figures/read-quality-usable-fragments.png",
            "Usable fragments per sample",
        ),
        (
            "results/figures/read-quality-fragments-in-regions.png",
            "Fragments in consensus regions",
        ),
    ];
    let drawn: Vec<_> = quality
        .figures
        .iter()
        .map(|figure| (figure.file.as_str(), figure.label.as_str()))
        .collect();
    assert_eq!(drawn, expected, "{:?}", quality.figure_notes);
    assert!(
        quality.figure_notes.is_empty(),
        "{:?}",
        quality.figure_notes
    );
    for (file, _) in expected {
        let png = fs::read(project.join(file)).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "{file}");
        let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((size(16), size(20)), (1600, 1200), "{file}");
    }
    // Nothing of R's is left beside the figures.
    let left: Vec<_> = fs::read_dir(project.join("results/figures"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.starts_with("read-quality-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    // Read quality's step records them, the Guide accepts them when it
    // saves, and the report places them.
    let analysis = guided::read(project).unwrap();
    let step = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::ReadQuality)
        .unwrap();
    assert_eq!(step.figures, quality.figures);
    assert!(
        step.figures
            .iter()
            .all(|figure| step.outputs.contains(&figure.file)),
        "{:?}",
        step.outputs
    );
    guided::save(project, analysis.clone()).unwrap();
    let report = guided::report_text(&analysis, "2026-12-06");
    for (file, label) in expected {
        assert!(report.contains(&format!("![{label}]({file})")), "{report}");
    }

    // A completed analysis from before that step saved figures.
    let mut legacy = analysis;
    let step = legacy
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::ReadQuality)
        .unwrap();
    step.set_figures(Vec::new());
    {
        let _lock = guided::record_lock(project).unwrap();
        guided::save_record(project, &legacy).unwrap();
    }
    let mut quality = quality;
    quality.figures.clear();
    fs::write(
        project.join(".sandhill/pipeline/atac-quality.json"),
        serde_json::to_vec(&quality).unwrap(),
    )
    .unwrap();
    fs::rename(
        project.join("results/figures"),
        project.join("results/original-figures"),
    )
    .unwrap();
    let written = guided::write_report(project).unwrap();
    let report = fs::read_to_string(project.join(written.file)).unwrap();
    for (file, label) in expected {
        assert!(report.contains(&format!("![{label}]({file})")), "{report}");
        assert!(project.join(file).is_file(), "{file}");
    }
}

#[test]
fn atac_imports_lanes_and_confirms_the_display_and_pipeline_names() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("samples.csv");
    let fastq = Path::new(crate::quick::reads::reference::tests::FIXTURE).join("fastq");
    let mut text = String::from("sample,fastq_1,fastq_2,replicate\n");
    for (stem, replicate) in [
        ("control1_S1_L001", 1),
        ("control1_S1_L002", 1),
        ("control2_S2_L001", 2),
    ] {
        let r1 = fastq.join(format!("{stem}_R1_001.fastq.gz"));
        let r2 = fastq.join(format!("{stem}_R2_001.fastq.gz"));
        text.push_str(&format!(
            "Control arm,{},{},{replicate}\n",
            r1.display(),
            r2.display()
        ));
    }
    copy(&path, &text);
    let path = path.to_str().unwrap();
    let sheet = reads::find::read_atac_sheet(path).unwrap();
    let ReadsSheet::NfCore { samples } = sheet.sheet else {
        panic!("expected FASTQ lanes")
    };
    assert_eq!(samples.len(), 2);
    assert_eq!(samples[0].lanes.len(), 2);
    let suggestions = reads::atac_samples::suggest(&samples, Some(path)).unwrap();
    assert_eq!(suggestions, sheet.assignments);
    let rows = reads::atac_samples::assign(&samples, &suggestions, true).unwrap();
    assert_eq!(rows[0].assignment.group, "Control arm");
    assert_eq!(rows[1].pipeline_sample(), "Control_arm_REP2");
}

#[test]
fn suggested_atac_groups_survive_reopen_and_block_the_review_until_confirmed() {
    let folder = tempdir().unwrap();
    let project = project(folder.path(), false, true);
    let record = guided::read(&project).unwrap();
    let reads_step = |record: &sandhill_proto::GuidedAnalysis| {
        record
            .steps
            .iter()
            .find(|step| step.id == sandhill_proto::GuidedStepId::Reads)
            .unwrap()
            .status
    };
    assert_eq!(reads_step(&record), sandhill_proto::GuidedStatus::NotRun);
    assert!(
        sheet_samples(&project, &record, &Default::default())
            .unwrap_err()
            .to_string()
            .contains("Confirm the groups")
    );
    let reads = record.reads.unwrap();
    let confirmed = reads::save_atac_selection(
        &project,
        reads.selection,
        reads.atac.unwrap().assignments,
        None,
    )
    .unwrap();
    assert_eq!(reads_step(&confirmed), sandhill_proto::GuidedStatus::Done);
    assert_eq!(
        sheet_samples(&project, &confirmed, &Default::default())
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn atac_stand_in_hands_over_counts_and_read_quality_and_deletes_the_work_folder() {
    let mut fixture = fixture(None, |script| script);
    scenario(&fixture, &format!("{RESULTS}{TRACK}"), FIRST);
    let sheet = fs::read_to_string(fixture.project.join(PIPELINE_SHEET)).unwrap();
    assert!(sheet.starts_with("sample,fastq_1,fastq_2,replicate\n"));
    assert_eq!(
        sheet
            .lines()
            .filter(|line| line.starts_with("Control_arm,") && line.ends_with(",1"))
            .count(),
        2
    );
    let params = fs::read_to_string(fixture.project.join(PIPELINE_PARAMS)).unwrap();
    assert!(params.contains("narrow_peak: true"));
    assert!(params.contains("ENCFF356LFX.bed.gz"));
    assert!(params.contains("ENCFF766FGL.bed.gz"));

    attempt(&mut fixture, false, &AtomicBool::new(false)).unwrap();
    let project = &fixture.project;
    let state = run_state(project, None, false).unwrap();
    assert_eq!(state.stage, PipelineStage::Done, "{state:#?}");
    assert_eq!(state.completed_samples, 2);
    assert_eq!(
        state.samples[0].atac.as_ref().unwrap().usable_fragments,
        Some(30_000_000)
    );
    assert_eq!(state.failures[0].kind, PipelineFailureKind::TooFewReads);
    assert_eq!(state.missing_samples, ["treated1"]);
    assert!(state.counts_in_use);
    let atac = state.atac.unwrap();
    assert!(atac.outputs.as_ref().unwrap().ataqv_report.is_some());
    assert_eq!(atac.outputs.as_ref().unwrap().tracks.len(), 1);
    let kept = PathBuf::from(atac.bwa_index.unwrap());
    assert!(kept.join("bwa.json").is_file());
    assert_eq!(
        index::status_for(
            &nf_core::ATACSEQ,
            &fixture.sources.release,
            &fixture.sources.genome,
            &fixture.sources.annotation
        )
        .state,
        PipelineStarIndexState::Kept
    );
    assert_eq!(
        fs::read_to_string(project.join(ATAC_COUNTS)).unwrap(),
        "region_id\tcontrol2\tcontrol1\nchr1:10001-10100\t200\t350\nchr1:10301-10500\t190\t450\n"
    );
    assert!(
        fs::read_to_string(project.join(ATAC_REGIONS))
            .unwrap()
            .contains("chr1:10001-10100\t0\t.\t10055\t10056")
    );
    assert_eq!(
        fs::read_to_string(project.join(ATAC_LIBRARY_SIZES)).unwrap(),
        "sample\tusable_fragments\ncontrol1\t30000000\ncontrol2\t30000000\n"
    );
    let quality = atac_quality::saved(project).unwrap();
    // Without R the figures are left out, each with its reason; the
    // tables R would read are still written.
    assert!(quality.figures.is_empty());
    assert_eq!(quality.figure_notes.len(), 4, "{:?}", quality.figure_notes);
    assert_eq!(
        quality.figure_notes[3],
        "Fragments in consensus regions skipped. Drawing them needs R: the analysis's, Sandhill's counting R, or one on this server."
    );
    assert!(
        project
            .join("results/peaks/read_quality_figures/samples.tsv")
            .is_file()
    );
    // Reports saved before the figures still read.
    let mut before = serde_json::to_value(&quality).unwrap();
    before
        .as_object_mut()
        .unwrap()
        .retain(|key, _| !key.starts_with("figure"));
    let before: sandhill_proto::AtacQuality = serde_json::from_value(before).unwrap();
    assert!(before.figures.is_empty() && before.figure_notes.is_empty());
    assert_eq!(quality.samples[0].reads, Some(80_000_000));
    assert_eq!(quality.samples[0].trimmed, Some(31_012_000));
    assert_eq!(quality.samples[0].frip, Some(0.6));
    assert_eq!(quality.samples[0].mitochondrial, Some(0.15));
    assert_eq!(quality.samples[0].duplicate_autosomal, Some(0.06));
    assert_eq!(quality.samples[0].tss_enrichment, None);
    assert_eq!(
        quality.samples[0].tss_profile[2..4],
        [(-500, 7.), (500, 6.)]
    );
    assert!(
        quality.samples[0]
            .checks
            .iter()
            .any(|check| check.text.contains("Both fragment-size features"))
    );
    // Phase 2's seven steps follow Read quality (Juanjose, 2026-12-06),
    // after Experiment design, skipped (2026-12-07, question 845).
    assert_eq!(
        guided::read(project).unwrap().step_order(),
        [
            &[sandhill_proto::GuidedStepId::Design][..],
            sandhill_proto::GuidedKind::BulkAtacseq.steps()
        ]
        .concat()
    );
    let delete =
        outputs::delete_plan(project, &fixture.work, PipelineDeleteKind::WorkFolder, true).unwrap();
    outputs::delete_work_folder(project, &delete).unwrap();
    assert!(!fixture.work.work_folder.exists());
    assert!(project.join(ATAC_COUNTS).is_file() && kept.is_dir());

    let mut older = quality;
    let sample = &mut older.samples[0];
    sample.usable_fragments = Some(22_552_218);
    sample.duplicate_autosomal = Some(0.205);
    sample.tss_enrichment = Some(5.5);
    let old_warning = sandhill_proto::GuidedCheck {
        outcome: sandhill_proto::GuidedOutcome::Warning,
        text: "Old warning".into(),
    };
    sample.checks.push(old_warning.clone());
    older.checks.push(old_warning);
    let saved = serde_json::to_string(&older).unwrap();
    let path = project.join(".sandhill/pipeline/atac-quality.json");
    fs::write(&path, &saved).unwrap();
    let legacy = atac_quality::for_view(project).unwrap();
    assert_eq!(legacy.samples[0].tss_enrichment, None);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);

    older.encode_tss = true;
    let saved = serde_json::to_string(&older).unwrap();
    fs::write(&path, &saved).unwrap();
    let reopened = atac_quality::for_view(project).unwrap();
    for measurement in [
        "22.6 million usable fragments",
        "79.5% of autosomal reads are nonduplicates",
        "TSS enrichment is 5.5",
    ] {
        assert!(
            reopened
                .advisories
                .iter()
                .any(|note| note.contains(measurement))
        );
    }
    assert!(
        !reopened
            .warned_samples()
            .any(|name| name == older.samples[0].sample)
    );
    assert_eq!(fs::read_to_string(path).unwrap(), saved);

    let regions = fs::read(project.join(ATAC_REGIONS)).unwrap();
    let original_peaks = state.samples[0].atac.as_ref().unwrap().peaks;
    let initial = guided::read(project)
        .unwrap()
        .inputs
        .into_iter()
        .find(|i| i.file == ATAC_COUNTS)
        .unwrap();
    run::leave_out(project, "control1").unwrap();
    run::leave_out(project, "control1").unwrap();
    assert!(run::leave_out(project, "control2").is_err());
    assert_eq!(fs::read(project.join(ATAC_REGIONS)).unwrap(), regions);
    assert_eq!(
        fs::read_to_string(project.join(ATAC_COUNTS)).unwrap(),
        "region_id\tcontrol2\nchr1:10001-10100\t200\nchr1:10301-10500\t190\n"
    );
    let record = guided::read(project).unwrap();
    assert_ne!(
        record
            .inputs
            .iter()
            .find(|i| i.file == ATAC_COUNTS)
            .unwrap()
            .sha256,
        initial.sha256
    );
    let state = run_state(project, None, false).unwrap();
    assert_eq!(state.stage, PipelineStage::Done);
    assert_eq!(state.assignment_samples, ["control2"]);
    assert_eq!(state.missing_samples, ["treated1"]);
    assert_eq!(state.left_out[0].sample, "control1");
    assert_eq!(
        state.samples[0].atac.as_ref().unwrap().peaks,
        original_peaks
    );
}

#[test]
fn a_single_end_sample_finishes_with_its_peaks_and_the_available_ataqv_numbers() {
    let mut fixture = fixture_for(None, |script| script, true);
    let first = FIRST.lines().take(3).collect::<Vec<_>>().join("\n") + "\n";
    let rows = RESULTS
        .lines()
        .enumerate()
        .filter(|(i, _)| *i == 0 || *i == 3)
        .map(|(_, row)| row)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    scenario(&fixture, &rows, &first);
    let templates = fixture.folder.path().join("templates");
    for lane in [1, 2] {
        let logs = templates.join(format!(
            "TRIMGALORE@Control_arm_REP1_T{lane}/trimgalore/logs"
        ));
        fs::rename(
            logs.join("SAMPLE_2.fastq.gz_trimming_report.txt"),
            logs.join("SAMPLE.fastq.gz_trimming_report.txt"),
        )
        .unwrap();
    }
    attempt(&mut fixture, false, &AtomicBool::new(false)).unwrap();
    let state = run_state(&fixture.project, None, false).unwrap();
    assert_eq!(state.stage, PipelineStage::Done);
    assert_eq!(state.completed_samples, 1);
    assert!(state.counts.is_none());
    assert_eq!(state.atac.unwrap().outputs.unwrap().peaks.len(), 1);
    let analysis = guided::read(&fixture.project).unwrap();
    let find_peaks = analysis
        .steps
        .iter()
        .find(|step| step.id == sandhill_proto::GuidedStepId::FindPeaks)
        .unwrap();
    assert_eq!(find_peaks.status, sandhill_proto::GuidedStatus::Done);
    let report = atac_quality::saved(&fixture.project).unwrap();
    let sample = &report.samples[0];
    assert_eq!(sample.duplicate_autosomal, Some(0.06));
    assert_eq!(sample.tss_enrichment, None);
    assert_eq!(sample.mitochondrial, Some(0.15));
    assert_eq!(sample.usable_fragments, Some(30_000_000));
    assert_eq!(sample.frip, None);
    assert_eq!(sample.high_quality_autosomal_share, None);
    assert!(sample.fragment_sizes.is_empty());
    assert!(report.sentence.contains("30.0 million usable reads"));
    assert_eq!(
        report
            .checks
            .iter()
            .filter(|c| c.text.starts_with("Usable reads:"))
            .count(),
        1
    );
}

#[test]
fn atac_stops_and_continues_then_can_skip_a_group_track_after_memory_failure() {
    let mut fixture = fixture(None, |script| script);
    let slow = "19/999993\tNFCORE_ATACSEQ:ATACSEQ:FASTQ_ALIGN_BWA:BWA_MEM\tControl_arm_REP1_T1\tCOMPLETED\t0\t1\t2\t-\n";
    scenario(&fixture, &format!("{slow}{MEMORY}{RESULTS}"), FIRST);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let project = fixture.project.clone();
        let stop_ref = &stop;
        let when = scope.spawn(move || {
            let limit = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                let state = events::read_progress(&project).unwrap_or_default();
                if state.tasks.values().any(|t| t.process.ends_with("BWA_MEM")) {
                    stop_ref.store(true, Ordering::Relaxed);
                    break;
                }
                assert!(std::time::Instant::now() < limit);
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        assert!(attempt(&mut fixture, false, &stop).is_err());
        when.join().unwrap();
    });
    let state = run_state(&fixture.project, None, false).unwrap();
    assert_eq!(state.stage, PipelineStage::Stopped);
    assert!(state.can_continue);
    assert_eq!(state.samples[0].stage, PipelineSampleStage::Trimming);
    attempt(&mut fixture, true, &AtomicBool::new(false)).unwrap();
    let failed = run_state(&fixture.project, None, false).unwrap();
    assert_eq!(failed.stage, PipelineStage::Failed);
    assert!(
        failed
            .failures
            .iter()
            .any(|issue| issue.kind == PipelineFailureKind::GroupTrackMemory)
    );
    assert!(failed.reused_steps >= 5);
    run::skip_group_tracks(&fixture.project).unwrap();
    fixture.work = work(&fixture.project).unwrap();
    assert!(
        fs::read_to_string(fixture.project.join(PIPELINE_PARAMS))
            .unwrap()
            .contains("skip_merged_replicate_bigwig: true")
    );
    scenario(&fixture, RESULTS, FIRST);
    attempt(&mut fixture, true, &AtomicBool::new(false)).unwrap();
    let finished = run_state(&fixture.project, None, false).unwrap();
    assert_eq!(finished.stage, PipelineStage::Done);
    assert!(finished.atac.unwrap().group_tracks_skipped);
}

#[test]
fn atac_names_a_sample_without_peaks_and_keeps_old_outputs_when_leaving_it_out() {
    let mut fixture = fixture(None, |script| script);
    let failure = "10/000001\tNFCORE_ATACSEQ:ATACSEQ:MERGED_LIBRARY_CALL_ANNOTATE_PEAKS:MACS3_CALLPEAK\tControl_arm_REP1\tFAILED\t1\t1\t0\t-\n";
    scenario(&fixture, failure, FIRST);
    attempt(&mut fixture, false, &AtomicBool::new(false)).unwrap();
    let state = run_state(&fixture.project, None, false).unwrap();
    assert_eq!(state.stage, PipelineStage::Failed);
    assert_eq!(state.failures[0].kind, PipelineFailureKind::NoPeaks);
    assert_eq!(state.failures[0].sample.as_deref(), Some("control1"));
    run::leave_out(&fixture.project, "control1").unwrap();
    let work = work(&fixture.project).unwrap();
    assert_eq!(
        work.active_samples()[0]
            .atac
            .as_ref()
            .unwrap()
            .pipeline_sample(),
        "Control_arm_REP1"
    );
    assert_eq!(work.active_samples()[0].name, "control2");
    assert!(!fixture.project.join(PIPELINE_RESULTS).exists());
    assert!(
        fs::read_dir(fixture.project.join("results"))
            .unwrap()
            .any(|entry| {
                entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("pipeline-before-")
            })
    );
    assert!(
        fs::read_to_string(fixture.project.join(PIPELINE_SHEET))
            .unwrap()
            .contains("control2_S2_L001")
    );
}

#[test]
fn atac_real_nextflow_uses_the_reviewed_limits_and_reuses_its_steps() {
    let Some(prefix) = super::real_tests::prefix() else {
        eprintln!(
            "skipping the real ATAC Nextflow check: set SANDHILL_NEXTFLOW_TEST_PREFIX to a folder with Nextflow and Java"
        );
        return;
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/pipeline/tiny-atac")
        .canonicalize()
        .unwrap();
    let fixture = fixture(Some(&prefix), |text| {
        text.lines()
            .filter(|line| !line.starts_with("  -r ") && !line.starts_with("  -profile "))
            .map(|line| {
                line.replace(
                    " run nf-core/atacseq ",
                    &format!(
                        " run {} ",
                        crate::agents::shell_quote(&source.to_string_lossy())
                    ),
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n"
    });
    let dir = fixture
        .project
        .join(sandhill_proto::PIPELINE_RESULTS)
        .join("pipeline_info");
    fs::create_dir_all(&dir).unwrap();
    let start = |resume: bool| {
        let mut command = std::process::Command::new("/bin/bash");
        command
            .current_dir(&fixture.project)
            .env("PATH", "/usr/bin:/bin")
            .env("NXF_SYNTAX_PARSER", "v1")
            .arg(PIPELINE_SCRIPT);
        if resume {
            command.arg("-resume");
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&[output.stdout, output.stderr].concat())
        );
        events::TraceReader::new(dir.clone(), std::time::SystemTime::UNIX_EPOCH).poll()
    };
    let rows = start(false);
    let bwa = rows
        .iter()
        .find(|path| path.process == "NFCORE_ATACSEQ:BWA_INDEX")
        .unwrap();
    assert_eq!(bwa.cpus, Some(4));
    assert_eq!(bwa.memory, Some(16 << 30));
    assert_eq!(
        atac::classify(&bwa.process),
        Some(state::Step::Setup(
            sandhill_proto::PipelineSetupStep::BuildingBwaIndex
        ))
    );
    assert!(
        rows.iter()
            .any(|row| row.status == "COMPLETED" && row.process == "NFCORE_ATACSEQ:MACS3_CALLPEAK")
    );
    let reused = start(true);
    assert_eq!(
        reused.iter().filter(|row| row.status == "CACHED").count(),
        2
    );
}

/// The Guide after the peaks finds its files from the record: the
/// consensus regions and Nearby genes' folder in the analysis, the
/// release's GTF and gene table outside it (kept once with a receipt, and
/// made again when the annotation changes), nf-core's genome copy and
/// JASPAR's pinned download for Motifs; recorded requests keep the
/// analysis's own files relative. The methods paragraph says what found
/// the peaks.
#[test]
fn the_guide_after_the_peaks_finds_its_files_and_keeps_one_gene_table() {
    use sandhill_proto::{
        ATAC_GENE_TABLE_DIR, ATAC_MOTIFS_DIR, ATAC_NEARBY_DIR, ATAC_PROMOTER, AtacMotifSettings,
        AtacNearbySettings, JASPAR_BYTES, JASPAR_FILE, JASPAR_MD5, QuickRequest,
    };
    let mut fixture = fixture(None, |script| script);
    scenario(&fixture, &format!("{RESULTS}{TRACK}"), FIRST);
    attempt(&mut fixture, false, &AtomicBool::new(false)).unwrap();
    let project = fixture.project.clone();
    let paths = atac_guide::paths(&project).unwrap();
    assert_eq!(
        paths.gtf,
        fixture
            .sources
            .release
            .join("atacseq/genes.on_assembly.gtf.gz")
    );
    assert_eq!(paths.annotation, fixture.sources.annotation.name);
    assert_eq!(
        paths.gene_table,
        fixture.sources.release.join(ATAC_GENE_TABLE_DIR)
    );

    let nearby = QuickRequest::AtacNearby {
        table: "region_counts".into(),
        settings: Box::new(AtacNearbySettings {
            chip: false,
            wide: false,
            gene: "region_id".into(),
            promoter: 0,
            output: "regions_nearby".into(),
            regions: String::new(),
            gtf: String::new(),
            gene_table: String::new(),
            directory: String::new(),
        }),
    };
    let QuickRequest::AtacNearby { settings, .. } =
        crate::quick::run::resolve(&project, &nearby).unwrap()
    else {
        panic!("Nearby genes resolves to itself");
    };
    assert_eq!(settings.promoter, ATAC_PROMOTER);
    assert_eq!(Path::new(&settings.regions), project.join(ATAC_REGIONS));
    assert_eq!(
        Path::new(&settings.directory),
        project.join(ATAC_NEARBY_DIR)
    );
    assert_eq!(Path::new(&settings.gtf), paths.gtf);
    assert_eq!(Path::new(&settings.gene_table), paths.gene_table);
    let QuickRequest::AtacNearby { settings, .. } =
        crate::quick::run::recorded(&project, &nearby).unwrap()
    else {
        panic!("Nearby genes records itself");
    };
    assert_eq!(settings.regions, ATAC_REGIONS);
    assert_eq!(settings.directory, ATAC_NEARBY_DIR);
    assert_eq!(
        Path::new(&settings.gtf),
        paths.gtf,
        "the reference stays put"
    );

    // Kept once, with a receipt; one made from another annotation goes.
    assert!(!atac_guide::gene_table_kept(&paths));
    fs::create_dir_all(&paths.gene_table).unwrap();
    for name in atac_guide::GENE_TABLE_FILES {
        fs::write(paths.gene_table.join(name), "made").unwrap();
    }
    {
        let _lock = atac_guide::gene_table_lock(&paths.gene_table).unwrap();
        atac_guide::clear_stale(&paths).unwrap();
        assert!(
            !paths.gene_table.join("genes.sqlite").exists(),
            "files without a receipt are made again"
        );
        for name in atac_guide::GENE_TABLE_FILES {
            fs::write(paths.gene_table.join(name), "made").unwrap();
        }
        atac_guide::keep_gene_table(&paths, &project).unwrap();
    }
    assert!(atac_guide::gene_table_kept(&paths));
    assert_eq!(atac_guide::receipt(&paths.gene_table).unwrap().bytes, 8);
    atac_guide::clear_stale(&paths).unwrap();
    assert!(paths.gene_table.join("genes.sqlite").is_file());
    let mut other = paths.clone();
    other.annotation = "gencode.v51.annotation.gtf.gz".into();
    assert!(!atac_guide::gene_table_kept(&other));
    atac_guide::clear_stale(&other).unwrap();
    assert!(!paths.gene_table.join("genes.sqlite").exists());

    let motifs = QuickRequest::AtacMotifs {
        table: "changed_r1881".into(),
        settings: Box::new(AtacMotifSettings {
            chip: false,
            gene: "region_id".into(),
            fc: "log2FoldChange".into(),
            padj: "padj".into(),
            human: false,
            cutoffs: Default::default(),
            per_bin: 0,
            genome_regions: sandhill_proto::ATAC_MOTIFS_GENOME_REGIONS,
            seed: 1,
            width: 200,
            cores: 0,
            output: "motifs_r1881".into(),
            comparison: None,
            regions: String::new(),
            genome: String::new(),
            jaspar: String::new(),
            jaspar_url: String::new(),
            jaspar_bytes: 0,
            jaspar_md5: String::new(),
            directory: String::new(),
            pwms: None,
        }),
    };
    match &paths.genome {
        Some(genome) => {
            let QuickRequest::AtacMotifs { settings, .. } =
                crate::quick::run::resolve(&project, &motifs).unwrap()
            else {
                panic!("Motifs resolves to itself");
            };
            assert_eq!(Path::new(&settings.genome), project.join(genome));
            assert_eq!(Path::new(&settings.jaspar), project.join(JASPAR_FILE));
            assert_eq!(
                (settings.jaspar_bytes, settings.jaspar_md5.as_str()),
                (JASPAR_BYTES, JASPAR_MD5)
            );
            assert_eq!(settings.per_bin, sandhill_proto::ATAC_MOTIFS_PER_BIN);
            let QuickRequest::AtacMotifs { settings, .. } =
                crate::quick::run::recorded(&project, &motifs).unwrap()
            else {
                panic!("Motifs records itself");
            };
            assert_eq!(settings.jaspar, JASPAR_FILE);
            assert_eq!(
                settings.directory,
                format!("{ATAC_MOTIFS_DIR}/motifs_r1881")
            );
        }
        None => {
            let error = crate::quick::run::resolve(&project, &motifs).unwrap_err();
            assert!(error.to_string().contains("copy of the genome"), "{error}");
        }
    }

    let analysis = guided::read(&project).unwrap();
    let done: Vec<_> = analysis
        .steps
        .iter()
        .filter(|step| step.id == GuidedStepId::FindPeaks)
        .collect();
    let methods = atac_guide::methods(&analysis, &done).unwrap();
    for words in [
        "nf-core's default settings and narrow peaks",
        "problem regions (ENCFF356LFX)",
        "gene starts ENCFF766FGL",
        "2 consensus regions",
        "treated1 was left out",
    ] {
        assert!(methods.contains(words), "{words}: {methods}");
    }
    // This run's settings left deepTools' gene-body matrix out, so its
    // methods say so; a run from before 2026-12-12 made it, and its
    // methods keep their words.
    assert!(
        methods.contains("narrow peaks, leaving out deepTools' gene-body profile: reads were"),
        "{methods}"
    );
    let mut earlier = analysis.clone();
    let record = earlier.reads.as_mut().unwrap().pipeline.as_mut().unwrap();
    record.atac.as_mut().unwrap().gene_profile_skipped = false;
    let done: Vec<_> = earlier
        .steps
        .iter()
        .filter(|step| step.id == GuidedStepId::FindPeaks)
        .collect();
    let methods = atac_guide::methods(&earlier, &done).unwrap();
    assert!(methods.contains("narrow peaks: reads were"), "{methods}");
    assert!(!methods.contains("gene-body"), "{methods}");
}
