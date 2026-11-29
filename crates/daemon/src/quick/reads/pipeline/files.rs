//! The four files Sandhill writes into the analysis. The person owns them
//! and can run the pipeline without Sandhill, as with the quick count's script.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use sandhill_proto::{
    PIPELINE_LIMITS, PIPELINE_PARAMS, PIPELINE_RESULTS, PIPELINE_SCRIPT, PIPELINE_SHEET,
    PipelineContainerKind, PipelineFile,
};

use super::{Assay, SheetSample, StarUse};
use crate::agents::shell_quote;

/// Every step's resources capped at what the run may use; nf-core's steps
/// ask for up to 12 cores and 72 GB (one kind 200 GB).
pub(crate) const MAX_HOURS: u32 = 240;

/// Everything the four files are made from.
pub(crate) struct Inputs<'a> {
    pub project: &'a Path,
    pub analysis_name: &'a str,
    pub samples: &'a [SheetSample],
    pub fasta: &'a Path,
    pub gtf: &'a Path,
    pub gencode: bool,
    pub atac: Option<&'a sandhill_proto::AtacReview>,
    pub star: &'a StarUse,
    pub cores: u32,
    pub memory_bytes: u64,
    pub container: PipelineContainerKind,
    pub images: Option<&'a Path>,
    pub work_folder: &'a Path,
    /// sandhill-nextflow's prefix.
    pub tools: &'a Path,
    pub nextflow_home: &'a Path,
}

pub(crate) fn render(inputs: &Inputs) -> Result<Vec<PipelineFile>> {
    Ok(vec![
        PipelineFile {
            path: PIPELINE_SHEET.into(),
            text: sheet(inputs.samples),
        },
        PipelineFile {
            path: PIPELINE_PARAMS.into(),
            text: params(inputs)?,
        },
        PipelineFile {
            path: PIPELINE_LIMITS.into(),
            text: limits(inputs),
        },
        PipelineFile {
            path: PIPELINE_SCRIPT.into(),
            text: script(inputs),
        },
    ])
}

fn csv(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// nf-core's columns; a sample's lanes are rows with the same name.
pub(crate) fn sheet(samples: &[SheetSample]) -> String {
    let mut text = if samples.first().is_some_and(|sample| sample.atac.is_some()) {
        String::from("sample,fastq_1,fastq_2,replicate\n")
    } else {
        String::from("sample,fastq_1,fastq_2,strandedness\n")
    };
    for sample in samples {
        let (name, last) = sample.atac.as_ref().map_or_else(
            || (sample.name.as_str(), "auto".to_owned()),
            |row| {
                (
                    row.pipeline_group.as_str(),
                    row.pipeline_replicate.to_string(),
                )
            },
        );
        for [read1, read2] in &sample.lanes {
            let _ = writeln!(text, "{},{},{},{last}", csv(name), csv(read1), csv(read2));
        }
    }
    text
}

pub(super) fn yaml(value: &str) -> String {
    let mut quoted = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(quoted, "\\u{:04x}", c as u32);
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The sheet as params.yaml names it. nf-core refuses an input path with
/// any space (`^\S+\.csv$`), and analyses are often named with spaces, so
/// then it names a link without spaces in Sandhill's folder. Nextflow reads
/// the sheet itself, outside the containers, so the link is followed.
pub(crate) fn sheet_for_params(project: &Path, nextflow_home: &Path) -> PathBuf {
    let own = project.join(PIPELINE_SHEET);
    if !own.to_string_lossy().contains(char::is_whitespace) {
        return own;
    }
    use sha2::Digest;
    let digest = sha2::Sha256::digest(project.to_string_lossy().as_bytes());
    let id: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    nextflow_home
        .join("sandhill-inputs")
        .join(format!("{id}-samplesheet.csv"))
}

/// Makes the sheet's link when params.yaml names one.
pub(crate) fn link_sheet(project: &Path, nextflow_home: &Path) -> Result<()> {
    let link = sheet_for_params(project, nextflow_home);
    let own = project.join(PIPELINE_SHEET);
    if link == own {
        return Ok(());
    }
    let folder = link.parent().context("The sheet's link has no folder.")?;
    std::fs::create_dir_all(folder)?;
    if std::fs::read_link(&link).is_ok_and(|target| target == own) {
        return Ok(());
    }
    if link.symlink_metadata().is_ok() {
        std::fs::remove_file(&link)?;
    }
    std::os::unix::fs::symlink(&own, &link)?;
    Ok(())
}

fn absolute(project: &Path, relative: &str) -> String {
    project.join(relative).to_string_lossy().into_owned()
}

/// As nf-core asks: parameters in a file, never with `-c`. Nothing else.
fn params(inputs: &Inputs) -> Result<String> {
    let mut text = format!(
        "# {} parameters, written by Sandhill. nf-core's defaults apply to everything else.\n",
        inputs.assay().pin().label()
    );
    let path = |p: &Path| p.to_str().map(yaml).context("A reference path isn't text.");
    let sheet = sheet_for_params(inputs.project, inputs.nextflow_home);
    if sheet != inputs.project.join(PIPELINE_SHEET) {
        text.push_str(
            "# nf-core refuses a sheet path with spaces: this link names pipeline/samplesheet.csv.\n",
        );
    }
    let _ = writeln!(text, "input: {}", yaml(&sheet.to_string_lossy()));
    let _ = writeln!(
        text,
        "outdir: {}",
        yaml(&absolute(inputs.project, PIPELINE_RESULTS))
    );
    let _ = writeln!(text, "fasta: {}", path(inputs.fasta)?);
    if let Some(atac) = inputs.atac {
        text.push_str(&atac_params(atac));
    } else {
        let _ = writeln!(text, "gtf: {}", path(inputs.gtf)?);
        if inputs.gencode {
            text.push_str("gencode: true\n");
        }
    }
    match inputs.star {
        StarUse::Build => text.push_str("save_reference: true\n"),
        StarUse::Use { folder } => {
            if inputs.atac.is_some() {
                text.push_str("save_reference: true\n");
            }
            let _ = writeln!(
                text,
                "{}_index: {}",
                inputs.assay().index_dir(),
                yaml(&Path::new(folder).join("index").to_string_lossy())
            );
        }
    }
    // Upstream puts this value inside a command-line shell string.
    let title = if inputs.atac.is_some() {
        inputs
            .analysis_name
            .replace(['"', '\'', '`', '$', '\\', '\n', '\r'], " ")
    } else {
        inputs.analysis_name.to_owned()
    };
    let _ = writeln!(text, "multiqc_title: {}", yaml(&title));
    Ok(text)
}

pub(super) fn atac_params(atac: &sandhill_proto::AtacReview) -> String {
    use crate::quick::reads::reference::atac::{EXCLUSION, GTF, TSS};
    let mut text = String::new();
    for file in &atac.reference_files {
        let key = match file.label.as_str() {
            GTF => "gtf",
            EXCLUSION => "blacklist",
            TSS => "tss_bed",
            _ => continue,
        };
        let _ = writeln!(text, "{key}: {}", yaml(&file.path));
    }
    if let Some(mito) = &atac.mito_name {
        let _ = writeln!(text, "mito_name: {}", yaml(mito));
    }
    if let Some(size) = atac.macs_gsize {
        let _ = writeln!(text, "macs_gsize: {size}");
    } else {
        text.push_str("# Sandhill fills in the genome's non-N base count before starting.\n");
    }
    text.push_str("narrow_peak: true\n");
    text
}

impl Inputs<'_> {
    fn assay(&self) -> Assay {
        if self.atac.is_some() {
            Assay::Atac
        } else {
            Assay::Rna
        }
    }
}

fn groovy(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Nextflow's memory units are binary: 1 GB is 1024³ bytes. Round down so
/// a step never gets more than the server has.
pub(crate) fn nextflow_gb(bytes: u64) -> u64 {
    (bytes / (1 << 30)).max(1)
}

/// The trace columns Sandhill reads, as numbers.
pub(crate) const TRACE_FIELDS: &str = "task_id,hash,native_id,process,tag,name,status,exit,attempt,submit,start,complete,duration,realtime,cpus,memory,peak_rss,workdir";

/// The limits file: what the run may use on this server.
pub(crate) fn limits(inputs: &Inputs) -> String {
    let gb = nextflow_gb(inputs.memory_bytes);
    let cores = inputs.cores;
    let mut text = format!(
        "// What {} may use on this server, written by Sandhill.\n\
         // Nextflow fails a step that asks for more than the machine has;\n\
         // resourceLimits lowers each request to these instead.\n\
         process {{\n    resourceLimits = [cpus: {cores}, memory: '{gb}.GB', time: '{MAX_HOURS}.h']\n}}\n\
         executor {{\n    cpus = {cores}\n    memory = '{gb} GB'\n}}\n",
        inputs.assay().pin().label()
    );
    if let Some(images) = inputs.images {
        let scope = match inputs.container {
            PipelineContainerKind::Singularity => "singularity",
            _ => "apptainer",
        };
        let _ = write!(
            text,
            "{scope} {{\n    cacheDir = {}\n    pullTimeout = '3h'\n}}\n",
            groovy(&images.to_string_lossy())
        );
    }
    let _ = write!(
        text,
        "trace {{\n    fields = '{TRACE_FIELDS}'\n    raw = true\n}}\n"
    );
    text
}

pub(crate) fn java_home(tools: &Path) -> PathBuf {
    tools.join("lib/jvm")
}

pub(crate) fn nextflow(tools: &Path) -> PathBuf {
    tools.join("bin/nextflow")
}

/// The one `nextflow run` line with Sandhill's Nextflow and Java.
pub(crate) fn script(inputs: &Inputs) -> String {
    let quote = |path: &Path| shell_quote(&path.to_string_lossy());
    let assay = inputs.assay();
    let pin = assay.pin();
    let settings = match assay {
        Assay::Rna => "nf-core's default settings",
        Assay::Atac => "nf-core's defaults with narrow peaks",
    };
    let resume = match assay {
        Assay::Rna => "Continue Counting",
        Assay::Atac => "Continue Finding Peaks",
    };
    let mut text = format!(
        "#!/bin/bash\n\
         # Runs {} with {settings}, as Sandhill reviewed it.\n\
         # {resume} runs it again with -resume; finished steps are reused.\n\
         set -euo pipefail\n\
         cd \"$(dirname \"$0\")\"\n\
         export JAVA_HOME={}\n\
         export NXF_JAVA_HOME=\"$JAVA_HOME\"\n\
         export NXF_HOME={}\n\
         export NXF_OPTS='-Xms1g -Xmx4g'\n\
         # Plain log lines, also when Nextflow sees an AI agent's settings.\n\
         export NXF_ANSI_LOG=false\n\
         export NXF_AGENT_MODE=false\n\
         export NXF_DISABLE_CHECK_LATEST=true\n",
        pin.label(),
        quote(&java_home(inputs.tools)),
        quote(inputs.nextflow_home),
    );
    if assay == Assay::Atac {
        text.push_str("export NXF_SYNTAX_PARSER=v2\n");
    }
    match inputs.container {
        PipelineContainerKind::Apptainer | PipelineContainerKind::Singularity => {
            let tool = if inputs.container == PipelineContainerKind::Apptainer {
                "APPTAINER"
            } else {
                "SINGULARITY"
            };
            // The container system's own cache and temporary files on a
            // local disk; only finished images go beside the references.
            let _ = write!(
                text,
                "scratch=\"${{TMPDIR:-/tmp}}/sandhill-{}-$(id -u)\"\n\
                 export {tool}_CACHEDIR=\"$scratch/cache\" {tool}_TMPDIR=\"$scratch/tmp\"\n\
                 mkdir -p \"${tool}_CACHEDIR\" \"${tool}_TMPDIR\"\n",
                inputs.container.profile()
            );
        }
        _ => {}
    }
    let nice = if cfg!(target_os = "linux") {
        "nice -n 10 "
    } else {
        ""
    };
    let _ = write!(
        text,
        "exec {nice}{} run {} \\\n  -r {} \\\n  -profile {} \\\n  -params-file params.yaml \\\n  -c sandhill.config \\\n  -w {} \\\n  -ansi-log false \\\n  \"$@\"\n",
        quote(&nextflow(inputs.tools)),
        pin.repository(),
        pin.commit,
        inputs.container.profile(),
        quote(inputs.work_folder),
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::reads::pipeline::PIN;

    fn inputs<'a>(samples: &'a [SheetSample], star: &'a StarUse) -> Inputs<'a> {
        Inputs {
            project: Path::new("/data/Treated vs control"),
            analysis_name: "Treated \"vs\" control",
            samples,
            fasta: Path::new("/refs/human-50/sources/GRCh38.primary_assembly.genome.fa.gz"),
            gtf: Path::new(
                "/refs/human-50/sources/gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz",
            ),
            gencode: true,
            atac: None,
            star,
            cores: 14,
            memory_bytes: 64_000_000_000 - 8_000_000_000,
            container: PipelineContainerKind::Apptainer,
            images: Some(Path::new("/refs/images")),
            work_folder: Path::new("/scratch/me/work"),
            tools: Path::new(
                "/home/me/.sandhill/environment/nextflow-tools/conda/envs/sandhill-nextflow",
            ),
            nextflow_home: Path::new("/home/me/.sandhill/environment/nextflow-tools/nextflow-home"),
        }
    }

    fn samples() -> Vec<SheetSample> {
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
                atac: None,
            },
            SheetSample {
                name: "WT_1".into(),
                paired: false,
                lanes: vec![["/reads/a,b/WT_1.fq.gz".into(), String::new()]],
                bytes: 5,
                atac: None,
            },
        ]
    }

    #[test]
    fn the_sheet_names_each_lane_where_the_reads_are() {
        assert_eq!(
            sheet(&samples()),
            "sample,fastq_1,fastq_2,strandedness\n\
             KO_1,/reads/KO_1_L001_R1.fastq.gz,/reads/KO_1_L001_R2.fastq.gz,auto\n\
             KO_1,/reads/KO_1_L002_R1.fastq.gz,/reads/KO_1_L002_R2.fastq.gz,auto\n\
             WT_1,\"/reads/a,b/WT_1.fq.gz\",,auto\n"
        );
    }

    #[test]
    fn params_hold_only_the_files_and_the_index_choice() {
        let samples = samples();
        let build = render(&inputs(&samples, &StarUse::Build)).unwrap();
        let text = &build[1].text;
        // nf-core refuses a sheet path with spaces: a link without them.
        let link = sheet_for_params(
            Path::new("/data/Treated vs control"),
            Path::new("/home/me/.sandhill/environment/nextflow-tools/nextflow-home"),
        );
        assert!(link.starts_with(
            "/home/me/.sandhill/environment/nextflow-tools/nextflow-home/sandhill-inputs/"
        ));
        assert!(!link.to_string_lossy().contains(' '));
        assert!(text.contains(&format!("input: \"{}\"\n", link.display())));
        assert!(text.contains("# nf-core refuses a sheet path with spaces"));
        assert_eq!(
            sheet_for_params(Path::new("/data/study"), Path::new("/nowhere")),
            Path::new("/data/study/pipeline/samplesheet.csv")
        );
        assert!(text.contains("outdir: \"/data/Treated vs control/results/pipeline\"\n"));
        assert!(text.contains("gencode: true\nsave_reference: true\n"));
        assert!(text.contains("multiqc_title: \"Treated \\\"vs\\\" control\"\n"));
        assert!(!text.contains("star_index"));
        assert_eq!(text.lines().filter(|l| !l.starts_with('#')).count(), 7);
        let kept = StarUse::Use {
            folder: "/refs/human-50/star-2.7.11b-rnaseq-3.28.0".into(),
        };
        let used = params(&inputs(&samples, &kept)).unwrap();
        assert!(used.contains("star_index: \"/refs/human-50/star-2.7.11b-rnaseq-3.28.0/index\"\n"));
        assert!(!used.contains("save_reference"));
    }

    #[test]
    fn limits_follow_the_server_in_nextflows_units() {
        let samples = samples();
        let text = limits(&inputs(&samples, &StarUse::Build));
        // 56 GB is 52.2 GiB; Nextflow's GB is binary, so 52.
        assert!(text.contains("resourceLimits = [cpus: 14, memory: '52.GB', time: '240.h']"));
        assert!(text.contains("executor {\n    cpus = 14\n    memory = '52 GB'\n}"));
        assert!(text.contains("apptainer {\n    cacheDir = '/refs/images'"));
        assert!(text.contains(&format!("fields = '{TRACE_FIELDS}'")));
        let mut docker = inputs(&samples, &StarUse::Build);
        docker.container = PipelineContainerKind::Docker;
        docker.images = None;
        assert!(!limits(&docker).contains("cacheDir"));
    }

    #[test]
    fn the_script_pins_the_commit_and_forces_plain_lines() {
        let samples = samples();
        let text = script(&inputs(&samples, &StarUse::Build));
        assert!(text.contains(&format!("-r {} \\\n", PIN.commit)));
        assert!(text.contains("-profile apptainer \\\n"));
        assert!(text.contains("export NXF_AGENT_MODE=false\n"));
        assert!(text.contains("-ansi-log false \\\n  \"$@\"\n"));
        assert!(text.contains("exec "));
        assert!(text.contains("APPTAINER_CACHEDIR"));
        assert!(text.contains("-w '/scratch/me/work' \\\n"));
        assert!(text.contains("nf-core/rnaseq 3.28.0"));
    }
}
