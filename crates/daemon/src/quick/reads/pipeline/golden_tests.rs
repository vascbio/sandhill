//! What the two pinned pipelines write and say, recorded in
//! `tests/fixtures/pipeline/golden.txt` before the runner became one
//! record per pipeline. Any change to these files, names or words shows
//! here. `SANDHILL_WRITE_GOLDEN=1` rewrites the record after a change that
//! is meant.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sandhill_proto::{
    AtacAssignment, AtacReferenceFile, AtacSample, PipelineContainerKind,
};

use super::*;

fn record_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pipeline/golden.txt")
}

fn samples(atac: bool) -> Vec<SheetSample> {
    let row = |name: &str, group: &str, replicate: u32| {
        atac.then(|| AtacSample {
            assignment: AtacAssignment {
                sample: name.into(),
                group: group.into(),
                replicate,
            },
            pipeline_group: group.replace(' ', "_"),
            pipeline_replicate: replicate,
        })
    };
    vec![
        SheetSample {
            name: "KO_1".into(),
            paired: true,
            lanes: vec![
                [
                    "/reads/KO_1_L001_R1.fastq.gz".into(),
                    "/reads/KO_1_L001_R2.fastq.gz".into(),
                ],
                [
                    "/reads/KO_1_L002_R1.fastq.gz".into(),
                    "/reads/KO_1_L002_R2.fastq.gz".into(),
                ],
            ],
            bytes: 10,
            atac: row("KO_1", "Knock out", 1),
        },
        SheetSample {
            name: "WT_1".into(),
            paired: false,
            lanes: vec![["/reads/a,b/WT_1.fq.gz".into(), String::new()]],
            bytes: 5,
            atac: row("WT_1", "Wild type", 1),
        },
    ]
}

fn review(samples: &[SheetSample]) -> sandhill_proto::AtacReview {
    let mut review = atac::review(None, samples, Some(36));
    let file = |label: &str, path: &str| AtacReferenceFile {
        label: label.into(),
        path: path.into(),
        source: "https://example.org/".into(),
        sha256: None,
        bytes: Some(1),
        ready: true,
    };
    use crate::quick::reads::reference::atac::{EXCLUSION, GTF, TSS};
    review.reference_files = vec![
        file(GTF, "/refs/human-50/atacseq/genes.filtered.gtf.gz"),
        file(EXCLUSION, "/refs/human-50/atacseq/ENCFF356LFX.bed.gz"),
        file(TSS, "/refs/human-50/atacseq/ENCFF766FGL.bed.gz"),
    ];
    review.mito_name = Some("chrM".into());
    review.macs_gsize = Some(2_913_022_398);
    review
}

fn render_all(out: &mut String, samples: &[SheetSample], atac: Option<&sandhill_proto::AtacReview>) {
    let kept = StarUse::Use {
        folder: "/refs/human-50/kept-index".into(),
    };
    for (star, container, images) in [
        (
            &StarUse::Build,
            PipelineContainerKind::Apptainer,
            Some(Path::new("/refs/images")),
        ),
        (&kept, PipelineContainerKind::Singularity, Some(Path::new("/refs/images"))),
        (&kept, PipelineContainerKind::Docker, None),
    ] {
        let inputs = files::Inputs {
            project: Path::new("/data/Treated vs control"),
            analysis_name: "Treated \"vs\" $control",
            samples,
            fasta: Path::new("/refs/human-50/sources/GRCh38.primary_assembly.genome.fa.gz"),
            gtf: Path::new("/refs/human-50/sources/gencode.v50.annotation.gtf.gz"),
            gencode: true,
            atac,
            star,
            cores: 14,
            memory_bytes: 56_000_000_000,
            container,
            images,
            work_folder: Path::new("/scratch/me/work"),
            tools: Path::new("/srv/me/.sandhill/environment/nextflow-tools/conda/envs/sandhill-nextflow"),
            nextflow_home: Path::new("/srv/me/.sandhill/environment/nextflow-tools/nextflow-home"),
        };
        for file in files::render(&inputs).unwrap() {
            let _ = writeln!(out, "--- {} ({star:?}, {container:?})\n{}", file.path, file.text);
        }
    }
}

fn golden() -> String {
    let mut out = String::new();
    for (label, assay) in [("rnaseq", Assay::Rna), ("atacseq", Assay::Atac)] {
        let atac = assay == Assay::Atac;
        let samples = samples(atac);
        let review = atac.then(|| review(&samples));
        let _ = writeln!(out, "=== {label}");
        render_all(&mut out, &samples, review.as_ref());
        let pin = assay.pin();
        let _ = writeln!(
            out,
            "pin: {} | {} | {} | {}",
            pin.label(),
            pin.repository(),
            pin.commit,
            pin.nextflow_minimum
        );
        let _ = writeln!(
            out,
            "index: {} {} {} {} {}",
            assay.index_tool(),
            assay.index_dir(),
            assay.index_version(),
            assay.index_name(),
            assay.index_receipt()
        );
        let release = Path::new("/refs/human-50");
        let _ = writeln!(
            out,
            "index folder: {}",
            index::folder(assay, release).display()
        );
        let _ = writeln!(
            out,
            "saved copy: {}",
            index::saved_copy(assay, Path::new("/data/study")).display()
        );
        let _ = writeln!(
            out,
            "continue: {} | counts: {} | multiqc: {}",
            assay.continue_label(),
            assay.counts(),
            assay.multiqc()
        );
        let title = match assay {
            Assay::Rna => TITLE,
            Assay::Atac => ATAC_TITLE,
        };
        let _ = writeln!(out, "title: {title}");
        for container in [
            PipelineContainerKind::Apptainer,
            PipelineContainerKind::Docker,
        ] {
            let release = plan::release(assay, container, None, Path::new("/nonexistent"));
            let _ = writeln!(
                out,
                "release {container:?}: {} {} {} {} {:?} {} {} {} images {} bytes {}",
                release.name,
                release.release,
                release.commit,
                release.nextflow_minimum,
                release.plugins,
                release.star_version,
                release.salmon_version,
                release.settings,
                release.images.len(),
                release.image_bytes
            );
        }
        let _ = writeln!(out, "sheet problems: {:?}", match assay {
            Assay::Rna => sheet_problems(&samples),
            Assay::Atac => atac::sheet_problems(&samples),
        });
        for issue in [
            failure::restarted(assay, 1, 2, true),
            failure::disk(assay, Path::new("/scratch/work"), 1_000_000_000),
            failure::tools(assay, "Nextflow couldn't start its Java."),
        ] {
            let _ = writeln!(out, "words: {} | {}", issue.message, issue.advice);
        }
        let prefix = match assay {
            Assay::Rna => "NFCORE_RNASEQ:RNASEQ:",
            Assay::Atac => "NFCORE_ATACSEQ:ATACSEQ:",
        };
        let mut steps: Vec<&str> = pin
            .images
            .iter()
            .flat_map(|image| image.steps.iter().map(String::as_str))
            .collect();
        steps.sort_unstable();
        steps.dedup();
        for step in steps {
            for under in ["", "PREPARE_GENOME:", "ALIGN_STAR:", "FASTQ_ALIGN_BWA:"] {
                let process = format!("{prefix}{under}{step}");
                let _ = writeln!(
                    out,
                    "step {process}: {:?} {:?}",
                    state::stage_for_process(&process),
                    match assay {
                        Assay::Rna => state::classify(&process),
                        Assay::Atac => atac::classify(&process),
                    }
                );
            }
        }
    }
    out
}

#[test]
fn the_two_pipelines_write_and_say_what_they_did_before_the_records() {
    let got = golden();
    let path = record_path();
    if std::env::var_os("SANDHILL_WRITE_GOLDEN").is_some() {
        std::fs::write(&path, &got).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap();
    for (n, (got, want)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "line {}", n + 1);
    }
    assert_eq!(got.lines().count(), want.lines().count());
}
