//! The four files Sandhill writes into the analysis. The person owns them
//! and can run the pipeline without Sandhill, as with the quick count's script.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use sandhill_proto::{
    PIPELINE_LIMITS, PIPELINE_PARAMS, PIPELINE_RESULTS, PIPELINE_SCRIPT, PIPELINE_SHEET,
    PipelineContainerKind, PipelineFile,
};

use super::nf_core::Pipeline;
use super::{SheetSample, StarUse};
use crate::agents::shell_quote;

/// Every step's resources capped at what the run may use; nf-core's steps
/// ask for up to 12 cores and 72 GB (one kind 200 GB).
pub(crate) const MAX_HOURS: u32 = 240;

/// Everything the four files are made from.
pub(crate) struct Inputs<'a> {
    pub pipeline: &'static Pipeline,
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
            text: (inputs.pipeline.sheet)(inputs.samples),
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

pub(crate) fn csv(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// nf-core/rnaseq's columns; a sample's lanes are rows with the same name.
pub(crate) fn rnaseq_sheet(samples: &[SheetSample]) -> String {
    sheet("sample,fastq_1,fastq_2,strandedness\n", samples)
}

/// nf-core/atacseq's columns: the sample column is the group, and a
/// sample's lanes are rows with the same group and replicate.
pub(crate) fn atacseq_sheet(samples: &[SheetSample]) -> String {
    sheet("sample,fastq_1,fastq_2,replicate\n", samples)
}

/// nf-core/chipseq's seven columns: the sample column is the group, each
/// sample names its antibody and its control by the control's sample and
/// replicate, and a control is a row with neither (`docs/design/chip-cut-plan.md`,
/// section 7).
pub(crate) fn chipseq_sheet(samples: &[SheetSample]) -> String {
    let mut text =
        String::from("sample,fastq_1,fastq_2,replicate,antibody,control,control_replicate\n");
    let names: std::collections::HashMap<&str, &sandhill_proto::AtacSample> = samples
        .iter()
        .filter_map(|sample| Some((sample.name.as_str(), sample.atac.as_ref()?)))
        .collect();
    for sample in samples {
        let Some(row) = &sample.atac else { continue };
        let (antibody, control, number) = if row.assignment.is_control() {
            (String::new(), String::new(), String::new())
        } else {
            let control = row
                .assignment
                .control
                .as_deref()
                .and_then(|name| names.get(name));
            (
                row.assignment.antibody.clone().unwrap_or_default(),
                control
                    .map(|c| c.pipeline_group.clone())
                    .unwrap_or_default(),
                control
                    .map(|c| c.pipeline_replicate.to_string())
                    .unwrap_or_default(),
            )
        };
        for [read1, read2] in &sample.lanes {
            let _ = writeln!(
                text,
                "{},{},{},{},{},{},{number}",
                csv(&row.pipeline_group),
                csv(read1),
                csv(read2),
                row.pipeline_replicate,
                csv(&antibody),
                csv(&control),
            );
        }
    }
    text
}

fn sheet(header: &str, samples: &[SheetSample]) -> String {
    let mut text = String::from(header);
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

/// A path as YAML text.
pub(crate) fn yaml_path(path: &Path) -> Result<String> {
    path.to_str()
        .map(yaml)
        .context("A reference path isn't text.")
}

/// As nf-core asks: parameters in a file, never with `-c`. Nothing else.
fn params(inputs: &Inputs) -> Result<String> {
    let pipeline = inputs.pipeline;
    let mut text = format!(
        "# {} parameters, written by Sandhill. nf-core's defaults apply to everything else.\n",
        pipeline.pin().label()
    );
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
    let _ = writeln!(text, "fasta: {}", yaml_path(inputs.fasta)?);
    text.push_str(&(pipeline.settings)(inputs)?);
    match inputs.star {
        StarUse::Build => text.push_str("save_reference: true\n"),
        StarUse::Use { folder } => {
            if pipeline.index.save_reference_always {
                text.push_str("save_reference: true\n");
            }
            let _ = writeln!(
                text,
                "{}: {}",
                pipeline.index.param,
                yaml(&Path::new(folder).join("index").to_string_lossy())
            );
        }
    }
    // Upstream puts this value inside a command-line shell string.
    let title = if pipeline.title_in_shell {
        inputs
            .analysis_name
            .replace(['"', '\'', '`', '$', '\\', '\n', '\r'], " ")
    } else {
        inputs.analysis_name.to_owned()
    };
    let _ = writeln!(text, "multiqc_title: {}", yaml(&title));
    Ok(text)
}

pub(crate) fn atac_params(atac: &sandhill_proto::AtacReview) -> String {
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

/// nf-core/chipseq's settings: the filtered annotation, the problem regions
/// cut to the genome, the effective genome size, and sharp peaks unless the
/// antibody is against a wide mark (nf-core's default is wide).
pub(crate) fn chip_params(atac: &sandhill_proto::AtacReview) -> String {
    use crate::quick::reads::reference::atac::{EXCLUSION, GTF};
    let mut text = String::new();
    for file in &atac.reference_files {
        let key = match file.label.as_str() {
            GTF => "gtf",
            EXCLUSION => "blacklist",
            _ => continue,
        };
        let _ = writeln!(text, "{key}: {}", yaml(&file.path));
    }
    if let Some(size) = atac.macs_gsize {
        let _ = writeln!(text, "macs_gsize: {size}");
    } else {
        text.push_str("# Sandhill fills in the genome's non-N base count before starting.\n");
    }
    if atac.chip.as_ref().is_none_or(|chip| chip.target.narrow()) {
        text.push_str("narrow_peak: true\n");
    } else {
        // A wide mark at ENCODE's looser cut-off, a p-value of 0.01: at
        // MACS3's default, GM12878's H3K27me3 gave 18 and 912 wide peaks
        // against ENCODE's 16,450 (Juanjose, 2026-12-09, Q1110).
        text.push_str("macs_pvalue: 0.01\n");
        // At that cut-off weak libraries give peaks over a tenth of the
        // genome; the merged peaks keep those two replicates of a group
        // share (GM12878's 631,376 became 90,003, still 93.1% of ENCODE's;
        // Juanjose, 2026-12-09, Q1167).
        if atac.replicated_peaks() {
            text.push_str("min_reps_consensus: 2\n");
        }
    }
    // deepTools' profile and heatmap over every gene took about two of
    // CTCF's three hours and up to 48 GB; Sandhill shows neither, and
    // Read quality needs only the fingerprint (Juanjose, 2026-12-09, Q1107).
    text.push_str("skip_plot_profile: true\n");
    text
}

/// Whether a CUT&RUN or CUT&Tag review names a spike-in genome: its
/// settings then scale the tracks by it, and the map's Spike-in is a stop.
pub(crate) fn names_spike_in(atac: &sandhill_proto::AtacReview) -> bool {
    use crate::quick::reads::reference::atac::SPIKE_GENOME;
    atac.reference_files
        .iter()
        .any(|file| file.label == SPIKE_GENOME)
}

/// nf-core/cutandrun's settings (plan section 4): the filtered annotation and
/// the CUT&RUN suspect list cut to the genome, `chrM` named, SEACR, the
/// antibody's peaks merged across every sample, each sample's own size
/// unless *E. coli* DNA was named (then nf-core's spike-in default, with
/// both its genome and its index given, issue 313), no control when there
/// is no IgG, and the scale factors written for the hand-over.
pub(crate) fn cut_params(atac: &sandhill_proto::AtacReview) -> String {
    use crate::quick::reads::reference::atac::{EXCLUSION, GTF, SPIKE_GENOME, SPIKE_INDEX};
    let mut text = String::new();
    let mut spike = false;
    for file in &atac.reference_files {
        let key = match file.label.as_str() {
            GTF => "gtf",
            EXCLUSION => "blacklist",
            SPIKE_GENOME => {
                spike = true;
                "spikein_fasta"
            }
            SPIKE_INDEX => "spikein_bowtie2",
            _ => continue,
        };
        let _ = writeln!(text, "{key}: {}", yaml(&file.path));
    }
    if let Some(mito) = &atac.mito_name {
        let _ = writeln!(text, "mito_name: {}", yaml(mito));
    }
    // MACS2 against Input DNA, SEACR otherwise (Q1229); MACS2's peaks
    // as ChIP-seq's (Q1235): broad for a broad histone mark, narrow
    // otherwise, with the genome's effective size it needs.
    let caller = sandhill_proto::CutCaller::of(atac.samples.iter().map(|s| &s.assignment))
        .unwrap_or(sandhill_proto::CutCaller::Seacr);
    let _ = writeln!(text, "peakcaller: {}", yaml(caller.name()));
    if caller == sandhill_proto::CutCaller::Macs2 {
        if let Some(size) = atac.macs_gsize {
            let _ = writeln!(text, "macs_gsize: {size}");
        }
        if atac.chip.as_ref().is_some_and(|chip| !chip.target.narrow()) {
            text.push_str("macs2_narrow_peak: false\n");
        }
    }
    text.push_str("consensus_peak_mode: \"all\"\n");
    // Its deepTools heat maps, which Sandhill doesn't show, took about 25
    // minutes a sample and an hour for all on the lab server and held SEACR
    // back (Juanjose, 2026-12-10, Q1205).
    text.push_str("skip_heatmaps: true\n");
    if spike {
        text.push_str("normalisation_mode: \"Spikein\"\n");
    } else {
        text.push_str("normalisation_mode: \"CPM\"\n");
    }
    if !atac
        .samples
        .iter()
        .any(|sample| sample.assignment.is_control())
    {
        // nf-core stops when it is told to use controls and the sheet has none.
        text.push_str("use_control: false\n");
    }
    text.push_str("dump_scale_factors: true\n");
    text.push_str("igenomes_ignore: true\n");
    text
}

/// MACS3's settings for the samples told their fragment length (Continue
/// with 200 Bases, Q1008): nf-core's own, with `--nomodel --extsize 200`
/// for those samples only, so the others' steps are reused.
pub(crate) fn fixed_fragments(samples: &[String]) -> String {
    let ids = samples
        .iter()
        .map(|id| groovy(id))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "// MACS3 couldn't measure these samples' fragment length: it is told\n\
         // 200 bases, nf-core's length for its tracks. Every other setting is nf-core's.\n\
         process {{\n    withName: 'MACS3_CALLPEAK' {{\n        ext.args = {{ [\n\
         \x20           '--keep-dup all',\n\
         \x20           params.narrow_peak ? '' : \"--broad --broad-cutoff ${{params.broad_cutoff}}\",\n\
         \x20           params.save_macs_pileup ? '--bdg --SPMR' : '',\n\
         \x20           params.macs_fdr ? \"--qvalue ${{params.macs_fdr}}\" : '',\n\
         \x20           params.macs_pvalue ? \"--pvalue ${{params.macs_pvalue}}\" : '',\n\
         \x20           meta.id in [{ids}] ? '--nomodel --extsize {FIXED_FRAGMENT}' : ''\n\
         \x20       ].join(' ').trim() }}\n    }}\n}}\n"
    )
}

/// The fragment length MACS3 is told when it can't measure one.
pub(crate) const FIXED_FRAGMENT: u32 = 200;

pub(super) fn groovy(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// Nextflow's memory units are binary: 1 GB is 1024³ bytes. Round down so
/// a step never gets more than the server has.
pub(crate) fn nextflow_gb(bytes: u64) -> u64 {
    (bytes / (1 << 30)).max(1)
}

/// The trace columns Sandhill reads, as numbers. The last five are for
/// people and the meters, not for Sandhill's own reading (which finds its
/// columns by name): how much of its processors a step used, and what it
/// read and wrote, so a run's record says whether it waited for the
/// processors or for the disk (`docs/design/performance-plan.md`, phase 0;
/// Juanjose, 2026-12-12).
pub(crate) const TRACE_FIELDS: &str = "task_id,hash,native_id,process,tag,name,status,exit,attempt,submit,start,complete,duration,realtime,cpus,memory,peak_rss,workdir,%cpu,rchar,wchar,read_bytes,write_bytes";

/// Two alignments side by side (Juanjose, 2026-12-12, Q1262,
/// `docs/design/performance-plan.md`, phase 2). nf-core asks 72 GB for each
/// BWA alignment; Nextflow adds the asks up, so on a 132 GB server only one
/// ran at a time however many processors the run had. The most one has
/// used is 22.8 GB (ENCODE's H3K27me3 ChIP-seq; its ATAC-seq 7.9 GB), so the
/// first try asks for what nf-core gives its middle-sized steps. A step
/// that is stopped for memory is tried again by nf-core's own rule, and
/// that try asks for nf-core's amount. Only the ask changes: Apptainer
/// doesn't hold a step to it, and the command is nf-core's.
pub(crate) const ALIGNMENT_MEMORY: &str =
    "// nf-core asks 72 GB for each alignment, so two never fit side by side.
// The most one has used is 22.8 GB: the first try asks for 36 GB, and a
// second try for nf-core's own amount.
process {
    withName: '.*:BWA_MEM' {
        memory = { task.attempt == 1 ? 36.GB : 72.GB * task.attempt }
    }
}
";

/// ATAC-seq's and ChIP-seq's HOMER steps asking for what they use
/// (Juanjose, 2026-12-13 and 2026-12-14, Q1281,
/// `docs/design/performance-plan.md`, phase 4). HOMER's
/// annotatePeaks names the gene nearest each peak: one processor (99 to
/// 100% of one, 32 steps in four runs of ENCODE's GM12878 and K562) and
/// 17.7 to 17.8 GB whatever the number of peaks, which is the annotation
/// read into memory. nf-core asks 6 processors and 36 GB for each, so three
/// ran at a time and held 18 of the run's processors for 9 minutes each.
/// The command gets `-cpu 1` where it had `-cpu 6`; HOMER used one either
/// way. ENCODE's CTCF ChIP-seq measured 99.9% of one processor and up to
/// 17.5 GB across all five annotations, including the consensus peaks.
pub(crate) const HOMER_ASK: &str =
    "// HOMER's nearest-gene step uses one processor and 17.8 GB at most, where
// nf-core asks 6 and 36 GB, so only three ran at a time: the first try
// asks for 1 and 24 GB, and a second try for nf-core's own memory.
process {
    withName: '.*:HOMER_ANNOTATEPEAKS' {
        cpus = 1
        memory = { task.attempt == 1 ? 24.GB : 36.GB * task.attempt }
    }
}
";

/// ATAC-seq without deepTools' matrix over every gene body: 13 minutes a
/// sample and 16 GB on the lab server, one sample at a time at the run's
/// end, for a profile figure Sandhill never shows (Juanjose, 2026-12-12,
/// `docs/design/performance-plan.md`, phase 2). nf-core's own
/// `skip_plot_profile` would also drop the matrix at gene starts, which
/// Read quality's figure is read from, so only the one step is switched
/// off; the profile figure that needs it then has nothing to draw.
pub(crate) const NO_GENE_BODY_MATRIX: &str =
    "// deepTools' matrix over every gene body, for a profile figure Sandhill
// doesn't show, is left out. The matrix at gene starts stays.
process {
    withName: '.*:DEEPTOOLS_COMPUTEMATRIX_SCALE_REGIONS' {
        ext.when = false
    }
}
";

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
        inputs.pipeline.pin().label()
    );
    use sandhill_proto::PipelineName;
    if matches!(
        inputs.pipeline.name,
        PipelineName::Atacseq | PipelineName::Chipseq
    ) {
        text.push_str(ALIGNMENT_MEMORY);
        if inputs.pipeline.name == PipelineName::Atacseq {
            text.push_str(NO_GENE_BODY_MATRIX);
        }
        text.push_str(HOMER_ASK);
    }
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
    if inputs.pipeline.name == sandhill_proto::PipelineName::Cutandrun {
        // nf-core/cutandrun saves a spike-in's Bowtie2 index into the same
        // folder as the genome's (read in its code, 4dbdddb2): Sandhill keeps
        // the genome's, and the small spike-in index is made again each run.
        text.push_str(
            "process {\n    withName: '.*:BOWTIE2_BUILD_SPIKEIN' {\n        publishDir = [enabled: false]\n    }\n}\n",
        );
    }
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
    let pipeline = inputs.pipeline;
    let pin = pipeline.pin();
    let settings = pipeline.script_settings;
    let resume = pipeline.continue_label;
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
    if pipeline.strict_syntax {
        text.push_str("export NXF_SYNTAX_PARSER=v2\n");
    }
    match inputs.container {
        PipelineContainerKind::Apptainer | PipelineContainerKind::Singularity => {
            let tool = if inputs.container == PipelineContainerKind::Apptainer {
                "APPTAINER"
            } else {
                "SINGULARITY"
            };
            // The container system's own cache and temporary files on the
            // disk beside the finished images, never in /tmp, which some
            // servers keep in memory (Juanjose, 2026-12-08, Q1009).
            let scratch = inputs.images.map_or_else(
                || {
                    format!(
                        "\"${{TMPDIR:-/tmp}}/sandhill-{}-$(id -u)\"",
                        inputs.container.profile()
                    )
                },
                |images| quote(&super::scratch::folder(images, inputs.container)),
            );
            let _ = write!(
                text,
                "scratch={scratch}\n\
                 export {tool}_CACHEDIR=\"$scratch/cache\" {tool}_TMPDIR=\"$scratch/tmp\"\n\
                 mkdir -p \"${tool}_CACHEDIR\" \"${tool}_TMPDIR\"\n"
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

    fn chip_review(target: sandhill_proto::ChipTarget) -> sandhill_proto::AtacReview {
        sandhill_proto::AtacReview {
            samples: Vec::new(),
            bwa_index: sandhill_proto::PipelineBwaIndex {
                state: sandhill_proto::PipelineStarIndexState::Kept,
                folder: "/refs/human-50/bwa-0.7.19".into(),
                version: "0.7.19".into(),
                bytes: None,
                built_on: None,
                built_by: None,
                build_bytes: 0,
                build_seconds: 0,
                builder: None,
                builder_started_at: None,
            },
            reference_files: Vec::new(),
            read_length: Some(38),
            macs_gsize: Some(2_913_022_398),
            mito_name: None,
            warnings: Vec::new(),
            chip: Some(sandhill_proto::ChipChoice {
                method: sandhill_proto::ChipMethod::ChipSeq,
                antibody: "AR".into(),
                target,
                spike_in: Default::default(),
            }),
        }
    }

    /// CUT&RUN's and CUT&Tag's settings turn nf-core's heat maps off
    /// (Q1205) with or without a spike-in, and keep its other choices.
    #[test]
    fn cut_and_run_runs_without_nf_cores_heat_maps() {
        let mut review = chip_review(sandhill_proto::ChipTarget::Factor);
        review.macs_gsize = None;
        review.mito_name = Some("chrM".into());
        if let Some(chip) = review.chip.as_mut() {
            chip.method = sandhill_proto::ChipMethod::CutRun;
        }
        for sample in &mut review.samples {
            if sample.assignment.is_control() {
                sample.assignment.control_kind = Some(sandhill_proto::ChipControlKind::Igg);
            }
        }
        let text = cut_params(&review);
        for line in [
            "peakcaller: \"seacr\"\n",
            "consensus_peak_mode: \"all\"\n",
            "skip_heatmaps: true\n",
            "normalisation_mode: \"CPM\"\n",
        ] {
            assert!(text.contains(line), "{line} in {text}");
        }
        assert_eq!(text.matches("skip_heatmaps").count(), 1);
        assert!(!text.contains("macs"), "{text}");
    }

    /// Input DNA for controls (Q1229, Q1235): MACS2 with the genome's
    /// size, narrow peaks for a factor and broad for a histone mark.
    #[test]
    fn cut_and_run_against_input_dna_finds_peaks_with_macs2() {
        for (target, broad) in [
            (sandhill_proto::ChipTarget::Factor, false),
            (sandhill_proto::ChipTarget::SharpMark, false),
            (sandhill_proto::ChipTarget::BroadMark, true),
        ] {
            let mut review = chip_review(target);
            review.macs_gsize = Some(2_913_022_398);
            if let Some(chip) = review.chip.as_mut() {
                chip.method = sandhill_proto::ChipMethod::CutRun;
            }
            let row = |sample: &str,
                       control: Option<&str>,
                       kind: Option<sandhill_proto::ChipControlKind>| {
                sandhill_proto::AtacSample {
                    assignment: sandhill_proto::AtacAssignment {
                        sample: sample.into(),
                        group: if kind.is_some() {
                            String::new()
                        } else {
                            "R1881".into()
                        },
                        replicate: 1,
                        antibody: kind.is_none().then(|| "AR".into()),
                        control: control.map(str::to_owned),
                        control_kind: kind,
                    },
                    pipeline_group: sample.into(),
                    pipeline_replicate: 1,
                }
            };
            review.samples = vec![
                row("R1881_rep1", Some("R1881_Input_rep1"), None),
                row(
                    "R1881_Input_rep1",
                    None,
                    Some(sandhill_proto::ChipControlKind::InputDna),
                ),
            ];
            let text = cut_params(&review);
            assert!(text.contains("peakcaller: \"macs2\"\n"), "{text}");
            assert!(text.contains("macs_gsize: 2913022398\n"), "{text}");
            assert_eq!(text.contains("macs2_narrow_peak: false\n"), broad, "{text}");
            assert!(!text.contains("use_control: false"), "{text}");
        }
    }

    /// GM12878's two H3K27me3 replicates with their inputs (Q1167).
    fn replicated(target: sandhill_proto::ChipTarget, replicates: &[u32]) -> String {
        let mut review = chip_review(target);
        for (n, &replicate) in replicates.iter().enumerate() {
            for control in [false, true] {
                review.samples.push(sandhill_proto::AtacSample {
                    assignment: sandhill_proto::AtacAssignment {
                        sample: format!("GM12878_{}_{n}", if control { "input" } else { "K27" }),
                        group: if control {
                            String::new()
                        } else {
                            "GM12878".into()
                        },
                        replicate: if control { 0 } else { replicate },
                        antibody: (!control).then(|| "H3K27me3".into()),
                        control: (!control).then(|| format!("GM12878_input_{n}")),
                        control_kind: control.then_some(sandhill_proto::ChipControlKind::InputDna),
                    },
                    pipeline_group: "GM12878".into(),
                    pipeline_replicate: replicate,
                });
            }
        }
        chip_params(&review)
    }

    #[test]
    fn a_wide_mark_keeps_the_peaks_two_replicates_share() {
        use sandhill_proto::ChipTarget::{BroadMark, Factor};
        assert!(replicated(BroadMark, &[1, 2]).contains("min_reps_consensus: 2\n"));
        // One replicate: its peaks would never pass, so every peak is kept.
        assert!(!replicated(BroadMark, &[1]).contains("min_reps_consensus"));
        assert!(!replicated(Factor, &[1, 2]).contains("min_reps_consensus"));
    }

    #[test]
    fn chipseq_skips_deeptools_profiles_and_keeps_the_fingerprint() {
        let params = chip_params(&chip_review(sandhill_proto::ChipTarget::Factor));
        assert!(params.contains("skip_plot_profile: true\n"), "{params}");
        assert!(!params.contains("skip_plot_fingerprint"), "{params}");
        assert!(params.contains("narrow_peak: true\n"), "{params}");
        assert!(!params.contains("macs_pvalue"), "{params}");
    }

    #[test]
    fn a_wide_mark_uses_encodes_looser_cut_off() {
        let params = chip_params(&chip_review(sandhill_proto::ChipTarget::BroadMark));
        assert!(params.contains("macs_pvalue: 0.01\n"), "{params}");
        assert!(!params.contains("narrow_peak"), "{params}");
        // No replicates in this review: every peak is kept.
        assert!(!params.contains("min_reps_consensus"), "{params}");
        let sharp = chip_params(&chip_review(sandhill_proto::ChipTarget::SharpMark));
        assert!(!sharp.contains("macs_pvalue"), "{sharp}");
    }
    use crate::quick::reads::pipeline::PIN;
    use crate::quick::reads::pipeline::nf_core::RNASEQ;

    fn inputs<'a>(samples: &'a [SheetSample], star: &'a StarUse) -> Inputs<'a> {
        Inputs {
            pipeline: &RNASEQ,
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
            rnaseq_sheet(&samples()),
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
    fn two_bwa_alignments_fit_side_by_side_and_atac_leaves_out_the_gene_body_matrix() {
        use crate::quick::reads::pipeline::nf_core::{ATACSEQ, CHIPSEQ, CUTANDRUN};
        let samples = samples();
        let limits_of = |pipeline| {
            let mut inputs = inputs(&samples, &StarUse::Build);
            inputs.pipeline = pipeline;
            limits(&inputs)
        };
        let memory = "withName: '.*:BWA_MEM' {\n        memory = { task.attempt == 1 ? 36.GB : 72.GB * task.attempt }\n    }";
        let matrix = "withName: '.*:DEEPTOOLS_COMPUTEMATRIX_SCALE_REGIONS' {\n        ext.when = false\n    }";
        // The two pipelines that align with BWA ask less for it; only
        // ATAC-seq leaves a step out, and never the matrix at gene starts.
        let atac = limits_of(&ATACSEQ);
        assert!(atac.contains(memory) && atac.contains(matrix), "{atac}");
        assert!(!atac.contains("REFERENCE_POINT"), "{atac}");
        // Both pipelines' HOMER annotations use the measured ask. The
        // plot of their tables keeps nf-core's ask.
        let homer = "withName: '.*:HOMER_ANNOTATEPEAKS' {\n        cpus = 1\n        memory = { task.attempt == 1 ? 24.GB : 36.GB * task.attempt }\n    }";
        assert!(atac.contains(homer), "{atac}");
        let chip = limits_of(&CHIPSEQ);
        assert!(
            chip.contains(memory) && chip.contains(homer) && !chip.contains("ext.when"),
            "{chip}"
        );
        for other in [&RNASEQ, &CUTANDRUN] {
            let text = limits_of(other);
            assert!(
                !text.contains("BWA_MEM") && !text.contains("ext.when") && !text.contains("HOMER"),
                "{text}"
            );
        }
        // Every pipeline keeps the server's limits first.
        assert!(atac.contains("resourceLimits = [cpus: 14, memory: '52.GB', time: '240.h']"));
        // ATAC-seq's parameters keep nf-core's own profile switch off: it
        // would also drop the matrix Read quality's figure is read from.
        let params = atac_params(&chip_review(sandhill_proto::ChipTarget::Factor));
        assert!(!params.contains("skip_plot_profile"), "{params}");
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
