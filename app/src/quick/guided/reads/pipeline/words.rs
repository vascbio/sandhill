//! The full pipeline's words (FASTQ phase 4,
//! `docs/design/fastq-nfcore-plan.md`; drawn in
//! `docs/design/ui/fastq-nfcore/screens-page.html`), made from the
//! background program's numbers. Pure, so each line is tested against the
//! approved wording.

use sandhill_proto::{
    ChipTarget, PipelineAction, PipelineContainerKind, PipelineDeleteKind, PipelineFailure,
    PipelineFailureKind, PipelineFailureReason, PipelinePlan, PipelineRunState,
    PipelineSampleProgress, PipelineSampleStage, PipelineSetupLine, PipelineSetupStep,
    PipelineStage, PipelineStarIndexState, PipelineStepState, PipelineStudyStep, ReadsOrganism,
    ReadsReferenceFile, ReadsReferenceOrigin, ReadsReferenceRole, ReadsReferenceUsed, ReadsSpace,
    ReadsToolsState,
};

use super::super::words::{Check, Device, about, memory, parent_folder, percent, threshold};
use crate::quick::single_cell::python::download::decimal_size;
use crate::units::duration;

// ---- Choosing the way ---------------------------------------------------------

/// The quick count's line about the other way, on a server.
pub const WAY_QUICK: &str =
    "Counted the quick way, with Salmon. Need alignments for a genome browser?";
pub const USE_PIPELINE: &str = "Use the Full Pipeline…";
/// The full pipeline's line about the way back.
pub const WAY_PIPELINE: &str =
    "Counted with the full pipeline, which keeps the alignments. Only need the counts?";
pub const USE_QUICK: &str = "Use the Quick Count";

pub const GENE_COUNTS: &str = "One row per gene with its symbol, and a column of whole numbers per sample: the table Your samples opens.";
pub const ALIGNMENTS_MADE: &str = "A BAM file per sample with its index, and coverage files, to open in a genome browser such as IGV.";
pub const MULTIQC_MADE: &str =
    "nf-core’s report: every measurement the pipeline made, in one page.";

/// The step's explanation: "nf-core/rnaseq 3.28.0 with nf-core’s default
/// settings: Trim Galore trims each sample’s reads, STAR aligns them to the
/// human genome, …".
pub fn explanation(
    pipeline: &str,
    release: &str,
    organism: &str,
    chip: Option<ChipTarget>,
    input_dna: bool,
) -> String {
    if pipeline == "nf-core/chipseq" {
        let peaks = peaks_word(chip);
        return format!(
            "{pipeline} {release} with nf-core’s defaults and {peaks}: Trim Galore trims each sample’s and each control’s reads, BWA aligns them to the {organism} genome, and MACS3 finds each sample’s peaks against its control. Reads in problem regions, duplicates and reads placed in several places are left out first. Your FASTQ files are only read, never changed."
        );
    }
    // CUT&RUN and CUT&Tag (drawn as `review`, approved on 2026-12-09).
    // CUT&RUN and CUT&Tag against Input DNA: MACS2 (Q1229, Q1235).
    if pipeline == "nf-core/cutandrun" && input_dna {
        let peaks = if chip.is_some_and(|target| !target.narrow()) {
            "broad"
        } else {
            "narrow"
        };
        return format!(
            "{pipeline} {release} with nf-core’s defaults, without its heat maps: Trim Galore trims each sample’s and each control’s reads, Bowtie2 aligns them to the {organism} genome, and MACS2 finds each sample’s {peaks} peaks against its Input DNA, as for ChIP-seq. Reads in the CUT&RUN suspect list and reads placed in several places are left out first; duplicates are left out of the Input DNA only, as nf-core does. Your FASTQ files are only read, never changed."
        );
    }
    if pipeline == "nf-core/cutandrun" {
        return format!(
            "{pipeline} {release} with nf-core’s defaults, without its heat maps: Trim Galore trims each sample’s and each control’s reads, Bowtie2 aligns them to the {organism} genome, and SEACR finds each sample’s peaks against its IgG. Reads in the CUT&RUN suspect list and reads placed in several places are left out first; duplicates are left out of the IgG only, as nf-core does. Your FASTQ files are only read, never changed."
        );
    }
    if pipeline == "nf-core/atacseq" {
        return format!(
            "{pipeline} {release} with nf-core’s defaults and narrow peaks, without its gene-body profile figure: Trim Galore trims each sample’s reads, BWA aligns them to the {organism} genome, and MACS3 finds each sample’s peaks. Reads on mitochondrial DNA or in problem regions, duplicates and reads placed in several places are left out first. Your FASTQ files are only read, never changed."
        );
    }
    format!(
        "{pipeline} {release} with nf-core’s default settings: Trim Galore trims each sample’s reads, STAR aligns them to the {organism} genome, and Salmon counts them from the alignments. It keeps the alignments and measures each library along the genome. Your FASTQ files are only read, never changed."
    )
}

/// The peaks a run finds: ATAC-seq's narrow peaks, ChIP-seq's sharp or
/// wide peaks by what the antibody is against.
pub fn peaks_word(chip: Option<ChipTarget>) -> &'static str {
    match chip {
        // ATAC-seq leaves out deepTools' profile over gene bodies, which
        // Sandhill doesn't show; the one at gene starts stays (Juanjose,
        // 2026-12-12, `docs/design/performance-plan.md`, phase 2).
        None => "narrow peaks, without its gene-body profile figure",
        // ChIP-seq leaves out deepTools' profile figures, which Sandhill
        // doesn't show (Juanjose, 2026-12-09, Q1107).
        Some(target) if target.narrow() => "sharp peaks, without its profile figures",
        // A wide mark at ENCODE's looser cut-off (Q1110).
        Some(_) => {
            "wide peaks at ENCODE’s looser cut-off (p below 0.01), without its profile figures"
        }
    }
}

/// A ChIP-seq run's samples and controls, from its review.
pub fn chip_counts(plan: &PipelinePlan) -> Option<(usize, usize)> {
    let atac = plan.atac.as_ref()?;
    atac.chip.as_ref()?;
    let controls = atac
        .samples
        .iter()
        .filter(|sample| sample.assignment.is_control())
        .count();
    Some((atac.samples.len() - controls, controls))
}

/// "4 samples and 4 controls", or "the 3 samples".
fn samples_words(plan: &PipelinePlan, samples: usize) -> String {
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match chip_counts(plan) {
        Some((samples, controls)) => format!(
            "{} and {}",
            plural(samples, "sample", "samples"),
            plural(controls, "control", "controls")
        ),
        None => plural(samples, "sample", "samples"),
    }
}

/// The organism as a sentence names it: "human", "mouse", or Ensembl's
/// name for others.
pub fn organism_name(reference: &ReadsReferenceUsed) -> String {
    match &reference.origin {
        ReadsReferenceOrigin::Gencode => reference.organism.name().to_string(),
        ReadsReferenceOrigin::Ensembl { name, .. } | ReadsReferenceOrigin::Files { name, .. } => {
            name.clone()
        }
    }
}

/// The organism before a review says it.
pub fn organism_word(organism: ReadsOrganism) -> &'static str {
    match organism {
        ReadsOrganism::Other => "chosen",
        other => other.name(),
    }
}

/// How long, without "about": "an hour", "2 hours", "45 minutes".
pub fn span(seconds: u64) -> String {
    about(seconds).trim_start_matches("about ").to_string()
}

/// What will happen, before the review: up to three lines with their icons.
pub fn will_happen(
    device: &Device,
    plan: &PipelinePlan,
    samples: usize,
) -> Vec<(&'static str, String)> {
    let mut lines = vec![(
        "device.linux",
        format!(
            "On {}, at low priority, with {} of its {} cores. You can close Sandhill or this Mac: the pipeline goes on.",
            device.label, plan.cores_to_use, plan.device_cores
        ),
    )];
    let mut first = Vec::new();
    if plan.tools.state != ReadsToolsState::Ready {
        first.push("Nextflow and Java (sandhill-nextflow)".to_string());
    }
    let images = plan.pipeline.image_download_bytes > 0;
    match (!plan.pipeline.fetched, images) {
        (true, true) => first.push("the pipeline and its tools’ images".into()),
        (true, false) => first.push("the pipeline".into()),
        (false, true) => first.push("its tools’ images".into()),
        (false, false) => {}
    }
    if plan.reference.download_bytes > 0 {
        first.push(format!(
            "the {} genome",
            organism_name(&plan.reference.reference)
        ));
    }
    if let Some(atac) = &plan.atac
        && atac.bwa_index.state == PipelineStarIndexState::BuiltByThisRun
    {
        first.push(format!(
            "the {} index for the {} genome",
            super::atac::index_tool(plan),
            organism_name(&plan.reference.reference)
        ));
    }
    // ChIP-seq after a Bulk ATAC-seq: the images and the BWA index it left
    // (drawn as `review`, approved on 2026-12-08).
    let after_atac = chip_counts(plan).is_some()
        && plan
            .atac
            .as_ref()
            .is_some_and(|atac| atac.bwa_index.folder.contains("atacseq"));
    if after_atac && images && plan.pipeline.images.iter().any(|i| i.ready) {
        for item in &mut first {
            if item == "the pipeline and its tools’ images" {
                *item =
                    "the pipeline and the images of its tools Bulk ATAC-seq didn’t already fetch"
                        .into();
            } else if item == "its tools’ images" {
                *item = "the images of its tools Bulk ATAC-seq didn’t already fetch".into();
            }
        }
    }
    if first.is_empty() && plan.atac.is_some() && all_ready(plan) {
        lines.push(("doc.download", format!("Everything it needs is already on {}: the pipeline, its tools’ images and the {} index.", device.label, super::atac::index_tool(plan))));
    }
    if !first.is_empty() {
        let what = if plan.atac.is_some() {
            listed(&first)
        } else {
            first.join(", ")
        };
        lines.push((
            "doc.download",
            format!(
                "First, once on {}: {}, asked before anything installs or downloads.",
                device.label, what
            ),
        ));
    }
    if let Some(seconds) = plan.estimated_seconds {
        let star = if let Some(atac) = &plan.atac {
            super::atac::index_time(&atac.bwa_index, device, super::atac::index_tool(plan))
        } else {
            match plan.reference.star_index.state {
                PipelineStarIndexState::BuiltByThisRun => format!(
                    ", {} of it building the STAR index, once on {}",
                    span(plan.reference.star_index.build_seconds),
                    device.label
                ),
                PipelineStarIndexState::BuildingElsewhere => {
                    match &plan.reference.star_index.builder {
                        Some(name) => format!(", once {name}’s run has built the STAR index"),
                        None => ", once another analysis has built the STAR index".to_string(),
                    }
                }
                PipelineStarIndexState::Kept => String::new(),
            }
        };
        let shared = match &plan.atac {
            Some(atac)
                if chip_counts(plan).is_some()
                    && atac.bwa_index.state == PipelineStarIndexState::Kept =>
            {
                if atac.bwa_index.folder.contains("atacseq") {
                    " The BWA index Bulk ATAC-seq built is used, so nothing is built."
                } else if super::atac::index_tool(plan) == "Bowtie2" {
                    " The kept Bowtie2 index is used, so nothing is built."
                } else {
                    " The kept BWA index is used, so nothing is built."
                }
            }
            _ => "",
        };
        lines.push((
            "history",
            format!(
                "Then {} for the {}{star}.{shared}",
                about(seconds),
                samples_words(plan, samples)
            ),
        ));
    }
    lines
}

/// Items in a sentence: "a", "a and b", "a, b and c".
pub fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Change…'s line under Cores to use.
pub fn cores_line(device: &Device, plan: &PipelinePlan) -> String {
    format!(
        "of {} on {}; the pipeline runs at low priority.",
        plan.device_cores, device.label
    )
}

/// Change…'s line under Where the work folder goes.
pub fn work_folder_note(device: &Device) -> String {
    format!(
        "Nextflow’s working files: about 20 to 40 GB a sample, kept until you delete them. A folder on another disk, such as a scratch disk, is remembered for {}.",
        device.label
    )
}

// ---- The review -----------------------------------------------------------------

/// The background program's names for what a disk holds.
pub const RESULTS: &str = "Results with alignments";
pub const WORK: &str = "Work folder";
pub const REFERENCE: &str = "Reference and STAR index";
pub const IMAGES: &str = "Tools' images";
pub const NEXTFLOW: &str = "Nextflow and Java";

fn holds(disk: &ReadsSpace, purpose: &str) -> bool {
    disk.purposes
        .iter()
        .any(|p| p == purpose || purpose == REFERENCE && p.starts_with("Reference and "))
}

/// The disk a purpose is on.
pub fn disk_of<'a>(plan: &'a PipelinePlan, purpose: &str) -> Option<&'a ReadsSpace> {
    plan.space.iter().find(|d| holds(d, purpose))
}

/// Everything is there: Count, not Set Up and Count.
pub fn all_ready(plan: &PipelinePlan) -> bool {
    plan.tools.state == ReadsToolsState::Ready
        && plan.pipeline.fetched
        && plan.pipeline.image_download_bytes == 0
        && plan.reference.download_bytes == 0
        && plan.reference.copy_bytes == 0
        && plan.atac.as_ref().map_or(
            plan.reference.star_index.state != PipelineStarIndexState::BuiltByThisRun,
            |atac| atac.bwa_index.state == PipelineStarIndexState::Kept,
        )
        && (plan.atac.is_none()
            || !plan
                .containers
                .chosen
                .as_ref()
                .is_some_and(|c| c.kind == PipelineContainerKind::Docker))
}

/// "Count 12 samples with the full pipeline on lab-server, after setting up
/// what it needs."
pub fn review_head(device: &Device, plan: &PipelinePlan, samples: usize) -> String {
    let name = &plan.pipeline.name;
    if let Some((samples, controls)) = chip_counts(plan) {
        if plan.containers.chosen.is_none() {
            return format!("{name} can’t run on {} yet.", device.label);
        }
        return format!(
            "Find peaks in {samples} {} against {controls} {} with {name} on {}{}",
            if samples == 1 { "sample" } else { "samples" },
            if controls == 1 { "control" } else { "controls" },
            device.label,
            if all_ready(plan) {
                "."
            } else {
                ", after setting up what it needs."
            }
        );
    }
    if plan.atac.is_some() {
        if plan.containers.chosen.is_none() {
            return format!("nf-core/atacseq can’t run on {} yet.", device.label);
        }
        return format!(
            "Find peaks in {samples} {} with nf-core/atacseq on {}{}",
            if samples == 1 { "sample" } else { "samples" },
            device.label,
            if all_ready(plan) {
                "."
            } else {
                ", after setting up what it needs."
            }
        );
    }
    format!(
        "Count {samples} {} with the full pipeline on {}{}",
        if samples == 1 { "sample" } else { "samples" },
        device.label,
        if all_ready(plan) {
            "."
        } else {
            ", after setting up what it needs."
        }
    )
}

/// STAR's memory for a human genome, from nf-core's pages (the plan's
/// section 2); other organisms say none.
const STAR_HUMAN_MEMORY: u64 = 38_000_000_000;
/// BWA with its sort on the human genome: 21.7 and 22.8 GB at most on
/// ENCODE's CTCF and H3K27me3 (measured, Juanjose, 2026-12-09, Q1111).
const BWA_HUMAN_MEMORY: u64 = 22_000_000_000;
/// Bowtie2 on the human genome: 3.6 GB to align and 6.3 GB to build its
/// index, at most, on the CUT&Tag tutorial's K562 libraries (measured on the
/// lab server, 2026-12-09, phase 3).
const BOWTIE2_HUMAN_MEMORY: u64 = 6_400_000_000;

fn check(ok: bool, text: impl Into<String>) -> Check {
    Check {
        ok,
        text: text.into(),
    }
}

/// The server against the plan's line: system and cores, memory, each disk
/// with what goes on it.
pub fn server_checks(plan: &PipelinePlan) -> Vec<Check> {
    let mut lines = Vec::new();
    if plan.atac.is_some() || plan.device_cores >= plan.minimum_cores {
        lines.push(check(
            true,
            format!(
                "Intel/AMD Linux, {} cores: uses {}, at low priority.",
                plan.device_cores, plan.cores_to_use
            ),
        ));
    } else {
        lines.push(check(
            false,
            format!("Intel/AMD Linux, {} cores.", plan.device_cores),
        ));
    }
    lines.push(match plan.memory_bytes {
        None => check(false, "Memory couldn’t be checked."),
        Some(bytes) if plan.atac.is_none() && bytes < plan.minimum_memory_bytes => {
            check(false, format!("{} of memory.", memory(bytes)))
        }
        Some(bytes) => {
            let human = plan.reference.reference.organism == ReadsOrganism::Human
                && plan.reference.reference.origin == ReadsReferenceOrigin::Gencode;
            let star = if plan.atac.is_some() && human {
                let tool = super::atac::index_tool(plan);
                let most = if tool == "Bowtie2" {
                    BOWTIE2_HUMAN_MEMORY
                } else {
                    BWA_HUMAN_MEMORY
                };
                format!(
                    "; {tool} uses up to about {} for the human genome",
                    threshold(most)
                )
            } else if human {
                format!(
                    "; STAR needs about {} for the human genome",
                    threshold(STAR_HUMAN_MEMORY)
                )
            } else {
                String::new()
            };
            let size = if plan.atac.is_some() {
                threshold
            } else {
                memory
            };
            check(
                true,
                format!(
                    "{} of memory: the pipeline may use {}{star}.",
                    size(bytes),
                    size(plan.memory_to_use_bytes)
                ),
            )
        }
    });
    let several = plan.space.len() > 1;
    for disk in &plan.space {
        if disk.needed_bytes == 0
            && !holds(disk, RESULTS)
            && !(plan.atac.is_some() && holds(disk, REFERENCE))
        {
            continue;
        }
        lines.push(check(disk.enough, disk_line(disk, several, plan)));
    }
    lines
}

/// "2.1 TB free on /data, where the analysis is: the work folder and the
/// results need about 480 GB."
pub fn disk_line(disk: &ReadsSpace, several: bool, plan: &PipelinePlan) -> String {
    let free = decimal_size(disk.free_bytes);
    let mut what: Vec<String> = Vec::new();
    let reference_new = plan.reference.download_bytes + plan.reference.copy_bytes > 0;
    if holds(disk, WORK) {
        what.push("the work folder".into());
    }
    if holds(disk, RESULTS) {
        what.push("the results".into());
    }
    if holds(disk, REFERENCE) {
        if reference_new {
            what.push("the reference".into());
        }
        if let Some(atac) = &plan.atac {
            if atac.bwa_index.state == PipelineStarIndexState::BuiltByThisRun {
                what.push(format!("the {} index", super::atac::index_tool(plan)));
            }
        } else if plan.reference.star_index.state == PipelineStarIndexState::BuiltByThisRun {
            what.push("the STAR index".into());
        }
    }
    if holds(disk, IMAGES) && plan.pipeline.image_download_bytes > 0 {
        what.push("the tools’ images".into());
    }
    if holds(disk, NEXTFLOW) {
        let tools = plan.tools.state != ReadsToolsState::Ready;
        match (tools, !plan.pipeline.fetched) {
            (true, true) => {
                what.push("Nextflow".into());
                what.push("Java".into());
                what.push("the pipeline".into());
            }
            (true, false) => {
                what.push("Nextflow".into());
                what.push("Java".into());
            }
            (false, true) => what.push("the pipeline".into()),
            (false, false) => {}
        }
    }
    // Nextflow and Java together, as the drawn line says them, when the
    // reference shares the disk.
    if what.len() > 3 && what.iter().any(|w| w == "Java") {
        what.retain(|w| w != "Java");
    }
    // Apptainer's scratch beside the images (Juanjose, 2026-12-08, Q1009):
    // said on its own, as room needed only while the images convert.
    let scratch = if holds(disk, IMAGES) && plan.pipeline.image_download_bytes > 0 {
        plan.pipeline.scratch_bytes
    } else {
        0
    };
    let needed = round_size(disk.needed_bytes.saturating_sub(scratch));
    let scratch = if scratch > 0 {
        let engine = plan
            .containers
            .chosen
            .as_ref()
            .map_or("Apptainer", |c| c.kind.name());
        format!(
            ", and {engine} about {} more while it converts them, the first time",
            round_size(scratch)
        )
    } else {
        String::new()
    };
    let verb = if what.len() == 1 && !what[0].ends_with('s') {
        "needs"
    } else {
        "need"
    };
    let what = if what.is_empty() && plan.atac.is_some() && disk.needed_bytes == 0 {
        "nothing new goes there".into()
    } else if what.is_empty() {
        format!("this needs about {needed}")
    } else {
        format!("{} {verb} about {needed}", listed(&what))
    };
    let place = if several && holds(disk, RESULTS) {
        format!("{}, where the analysis is", disk.path)
    } else if several && holds(disk, REFERENCE) && !holds(disk, NEXTFLOW) {
        format!("{}, the reference folder", disk.path)
    } else {
        disk.path.clone()
    };
    format!("{free} free on {place}: {what}{scratch}.")
}

/// The container system found: met, or the plan's line on what is missing.
pub fn container_check(plan: &PipelinePlan) -> Check {
    let version = |v: &Option<String>| v.as_deref().map(|v| format!(" {v}")).unwrap_or_default();
    match &plan.containers.chosen {
        Some(c) if c.kind == PipelineContainerKind::Docker => check(
            true,
            format!(
                "Docker{}, which this account may already use: the tools run under Docker’s service.",
                version(&c.version)
            ),
        ),
        Some(c) => check(
            true,
            format!(
                "{}{} runs each tool in its container, as you.",
                c.kind.name(),
                version(&c.version)
            ),
        ),
        None => {
            let mut text = if plan.atac.is_some() {
                "No Apptainer, Singularity or Docker this account may use."
            } else {
                "No Apptainer, Singularity or Docker for this account."
            }
            .to_string();
            for seen in &plan.containers.found {
                match seen.kind {
                    PipelineContainerKind::Podman => text.push_str(if plan.atac.is_some() {
                        " Podman is installed, but nf-core’s settings here don’t use it."
                    } else {
                        " Podman is here, but the full pipeline doesn’t use it."
                    }),
                    _ => {
                        if let Some(note) = &seen.note {
                            text.push(' ');
                            text.push_str(&curly(note));
                        }
                    }
                }
            }
            check(false, text)
        }
    }
}

/// Why the review can't start, in numbers, and the ways on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub text: String,
    pub way: Way,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Free Up Space and Change… where the work folder goes.
    Space,
    /// The reference folder's Change….
    Folder,
    /// Use the Quick Count and Cancel only.
    Quick,
}

/// The administrator line when no container system can be used.
pub const NO_CONTAINERS: &str = "The full pipeline needs Apptainer, Singularity or Docker on this server. Its administrator can install one.";

/// The refusals, worked out from the plan's numbers, then the background
/// program's other problems word for word.
pub fn refusals(device: &Device, plan: &PipelinePlan) -> Vec<Refusal> {
    use sandhill_proto::PipelineProblemKind as Kind;
    if plan.review.is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let quick = |text: String| Refusal {
        text,
        way: Way::Quick,
    };
    if plan.atac.is_none() && plan.device_cores < plan.minimum_cores {
        out.push(quick(format!(
            "{} has {} cores; the full pipeline needs {}.",
            device.label, plan.device_cores, plan.minimum_cores
        )));
    }
    if plan.atac.is_none()
        && let Some(bytes) = plan.memory_bytes
        && bytes < plan.minimum_memory_bytes
    {
        out.push(quick(format!(
            "{} has {} of memory; the full pipeline needs {}.",
            device.label,
            memory(bytes),
            threshold(plan.minimum_memory_bytes)
        )));
    }
    if plan.containers.chosen.is_none() {
        out.push(quick(if plan.atac.is_some() {
            format!(
                "Find the peaks needs a container system on {}.",
                device.label
            )
        } else {
            NO_CONTAINERS.into()
        }));
    }
    for disk in plan.space.iter().filter(|d| !d.enough) {
        let mut text = format!(
            "{} has {} free on {}; {}, and Sandhill keeps {} free.",
            device.label,
            decimal_size(disk.free_bytes),
            disk.path,
            disk_line(disk, false, plan)
                .split_once(": ")
                .map(|(_, what)| what.trim_end_matches('.').to_string())
                .unwrap_or_default(),
            round_size(disk.reserve_bytes)
        );
        let work_here = holds(disk, WORK);
        if work_here {
            // Another disk with room for the work folder, to suggest.
            if let Some(other) = plan
                .space
                .iter()
                .filter(|d| d.path != disk.path)
                .max_by_key(|d| d.free_bytes)
                .filter(|d| d.free_bytes > disk.needed_bytes + d.needed_bytes + d.reserve_bytes)
            {
                text.push_str(&format!(
                    " Change… can put the work folder on another disk, such as {} ({} free).",
                    other.path,
                    decimal_size(other.free_bytes)
                ));
            } else {
                text.push_str(" Change… can put the work folder on another disk.");
            }
        }
        out.push(Refusal {
            text,
            way: if work_here || holds(disk, RESULTS) {
                Way::Space
            } else if holds(disk, REFERENCE) {
                Way::Folder
            } else {
                Way::Quick
            },
        });
    }
    for problem in &plan.problems {
        match problem.kind {
            Kind::Cores | Kind::Memory | Kind::Disk | Kind::Containers => continue,
            Kind::Reference => out.push(Refusal {
                text: curly(&problem.text),
                way: Way::Folder,
            }),
            _ => out.push(quick(curly(&problem.text))),
        }
    }
    out
}

/// sandhill-nextflow's line: ready with its versions, or what is made where.
pub fn tools_line(plan: &PipelinePlan) -> String {
    let version = |name: &str| {
        plan.tools
            .packages
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .and_then(|p| p.version.clone())
    };
    match plan.tools.state {
        ReadsToolsState::Ready => {
            let mut parts = Vec::new();
            if let Some(v) = version("Nextflow") {
                parts.push(format!("Nextflow {v}"));
            }
            if let Some(v) = version("Java") {
                parts.push(format!("Java {}", v.split('.').next().unwrap_or(&v)));
            }
            if parts.is_empty() {
                "sandhill-nextflow: ready.".into()
            } else {
                format!("sandhill-nextflow: ready ({}).", parts.join(", "))
            }
        }
        ReadsToolsState::NeedsRepair => format!(
            "sandhill-nextflow differs from Sandhill’s tested list, so Sandhill makes it again in ~/.sandhill/environment; about {} once installed:",
            decimal_size(plan.tools.installed_bytes)
        ),
        _ => format!(
            "sandhill-nextflow, made by Sandhill’s micromamba in ~/.sandhill/environment; about {} once installed:",
            decimal_size(plan.tools.installed_bytes)
        ),
    }
}

/// The pipeline's lines: the release with its settings (met when it is
/// ready), then the tools' images when they still come.
pub fn pipeline_lines(plan: &PipelinePlan) -> ((bool, String), Option<String>) {
    if plan.atac.is_some() {
        return super::atac::pipeline_lines(plan);
    }
    let p = &plan.pipeline;
    let name = format!("{} {}, with nf-core’s default settings", p.name, p.release);
    let docker = plan
        .containers
        .chosen
        .as_ref()
        .is_some_and(|c| c.kind == PipelineContainerKind::Docker);
    let images_ready = p.image_download_bytes == 0;
    if p.fetched && images_ready && !docker {
        return (
            (
                true,
                format!(
                    "{name}: ready, with its tools’ images ({}).",
                    decimal_size(p.image_bytes)
                ),
            ),
            None,
        );
    }
    let first = if p.fetched {
        (true, format!("{name}: ready."))
    } else {
        (
            false,
            format!(
                "{name}: from GitHub with its {} {}, kept in ~/.sandhill/nextflow.",
                number_word(p.plugins.len()),
                if p.plugins.len() == 1 {
                    "plugin"
                } else {
                    "plugins"
                }
            ),
        )
    };
    let images = if docker {
        Some(format!(
            "The tools’ images, fetched by Docker the first time each tool runs: about {} in Docker’s own store, which Sandhill leaves alone.",
            round_size(p.image_bytes)
        ))
    } else if !images_ready {
        let folder = p
            .images_folder
            .as_deref()
            .map(|f| format!(", kept in {f}"))
            .unwrap_or_default();
        Some(format!(
            "The tools’ images, one sealed bundle per tool, fetched by Nextflow the first time each tool runs: about {}{folder}.",
            round_size(p.image_download_bytes)
        ))
    } else {
        None
    };
    (first, images)
}

/// A size said roughly before anything is measured: "about 7 GB",
/// "about 30 GB"; under a gigabyte or from a terabyte, as measured.
pub fn round_size(bytes: u64) -> String {
    if (1_000_000_000..1_000_000_000_000).contains(&bytes) {
        format!("{} GB", (bytes as f64 / 1e9).round() as u64)
    } else {
        decimal_size(bytes)
    }
}

/// "two", "three": a small count as a word.
pub fn number_word(n: usize) -> String {
    match n {
        1 => "one".into(),
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        n => n.to_string(),
    }
}

/// A line of the reference's part of the review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefLine {
    /// Met: ready.
    Ready(String),
    /// Something this run does.
    Plain(String),
    /// Under way elsewhere, with the busy mark.
    Busy(String),
    /// The reference folder with its free space, and Change….
    Folder { folder: String, free: Option<u64> },
}

/// "Human, GENCODE 50 (GRCh38.p14)".
pub fn reference_title(reference: &ReadsReferenceUsed) -> String {
    let organism = capital(&organism_name(reference));
    let release = match &reference.origin {
        ReadsReferenceOrigin::Gencode => format!("GENCODE {}", reference.release),
        ReadsReferenceOrigin::Ensembl { .. } => format!("Ensembl {}", reference.release),
        ReadsReferenceOrigin::Files { .. } => return organism,
    };
    if reference.genome.is_empty() {
        format!("{organism}, {release}")
    } else {
        format!("{organism}, {release} ({})", reference.genome)
    }
}

/// "GENCODE 50", "Ensembl 115".
pub fn release_name(reference: &ReadsReferenceUsed) -> String {
    match &reference.origin {
        ReadsReferenceOrigin::Gencode => format!("GENCODE {}", reference.release),
        ReadsReferenceOrigin::Ensembl { .. } => format!("Ensembl {}", reference.release),
        ReadsReferenceOrigin::Files { name, .. } => name.clone(),
    }
}

pub fn capital(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn provider_words(reference: &ReadsReferenceUsed) -> &'static str {
    match &reference.origin {
        ReadsReferenceOrigin::Gencode => {
            "from GENCODE (ftp.ebi.ac.uk), checked against GENCODE’s checksums"
        }
        ReadsReferenceOrigin::Ensembl { .. } => {
            "from Ensembl (ftp.ensembl.org), checked against Ensembl’s checksums"
        }
        ReadsReferenceOrigin::Files { .. } => "from the files you chose",
    }
}

fn role(file: &ReadsReferenceFile) -> Option<ReadsReferenceRole> {
    file.role
}

/// The reference and its STAR index, as the review says them.
pub fn reference_lines(device: &Device, plan: &PipelinePlan) -> Vec<RefLine> {
    if let Some(atac) = &plan.atac {
        return super::atac::reference_lines(device, plan, atac);
    }
    let r = &plan.reference;
    let title = reference_title(&r.reference);
    let star = &r.star_index;
    let folder = parent(&r.folder);
    let star_line = format!(
        "STAR index: built by this run, then kept. About {}, {} and {} of memory, once on {}.",
        round_size(star.build_bytes),
        span(star.build_seconds),
        threshold(STAR_HUMAN_MEMORY),
        device.label
    );
    let star_line = if r.reference.organism == ReadsOrganism::Human {
        star_line
    } else {
        format!(
            "STAR index: built by this run, then kept. About {} and {}, once on {}.",
            round_size(star.build_bytes),
            span(star.build_seconds),
            device.label
        )
    };
    let missing: Vec<&ReadsReferenceFile> = r.files.iter().filter(|f| !f.ready).collect();
    let mut lines = Vec::new();
    if missing.is_empty() && star.state == PipelineStarIndexState::Kept {
        let size = star
            .bytes
            .map(decimal_size)
            .into_iter()
            .chain(star.built_on.iter().map(|d| format!("built {d}")))
            .collect::<Vec<_>>()
            .join(", ");
        let size = if size.is_empty() {
            String::new()
        } else {
            format!(" ({size})")
        };
        lines.push(RefLine::Ready(format!(
            "{title}, with its STAR index{size}: ready, in {folder}."
        )));
        return lines;
    }
    if missing.is_empty() {
        lines.push(RefLine::Ready(format!(
            "{title}: the genome and the annotation are ready, in {folder}."
        )));
    } else {
        let genome = missing
            .iter()
            .find(|f| role(f) == Some(ReadsReferenceRole::Genome));
        let annotation = missing
            .iter()
            .any(|f| role(f) == Some(ReadsReferenceRole::Annotation));
        let mut parts = Vec::new();
        if let Some(g) = genome {
            parts.push(format!("the genome ({})", decimal_size(g.bytes)));
        }
        if annotation {
            parts.push("the annotation".to_string());
        }
        if parts.is_empty() {
            parts.push(format!("{} files", missing.len()));
        }
        lines.push(RefLine::Plain(format!(
            "{title}: {}, {}.",
            listed(&parts),
            provider_words(&r.reference)
        )));
    }
    match star.state {
        PipelineStarIndexState::BuildingElsewhere => lines.push(RefLine::Busy(format!(
            "STAR index: {} run is building it now. This run waits for it, then uses it.",
            whose(star.builder.as_deref())
        ))),
        PipelineStarIndexState::BuiltByThisRun => lines.push(RefLine::Plain(star_line)),
        PipelineStarIndexState::Kept => lines.push(RefLine::Ready(format!(
            "STAR index: ready{}.",
            star.built_on
                .as_deref()
                .map(|d| format!(", built {d}"))
                .unwrap_or_default()
        ))),
    }
    if !missing.is_empty() {
        lines.push(RefLine::Folder {
            folder,
            free: disk_of(plan, REFERENCE).map(|d| d.free_bytes),
        });
    }
    lines
}

/// A folder's parent: the reference folder of a release's folder.
pub use crate::welcome::parent_of as parent;

/// The work folder's line in the review: where, and its disk's free space.
pub fn work_folder_free(plan: &PipelinePlan) -> Option<u64> {
    disk_of(plan, WORK).map(|d| d.free_bytes)
}

pub const WORK_FOLDER_REVIEW: &str = "Nextflow’s working files, about 20 to 40 GB a sample. They stay until you delete them, so Continue Counting can reuse finished steps.";

/// "About 7.3 GB to download · 2.1 TB free · about 14 hours, the STAR index
/// included".
pub fn in_all(plan: &PipelinePlan) -> String {
    let mut parts = vec![if plan.download_bytes == 0 {
        "Nothing to download".to_string()
    } else {
        format!("About {} to download", decimal_size(plan.download_bytes))
    }];
    if let Some(disk) = disk_of(plan, RESULTS) {
        parts.push(format!("{} free", decimal_size(disk.free_bytes)));
    }
    if let Some(seconds) = plan.estimated_seconds {
        parts.push(format!(
            "{}{}",
            about(seconds),
            if let Some(atac) = &plan.atac {
                let tool = super::atac::index_tool(plan);
                match atac.bwa_index.state {
                    PipelineStarIndexState::BuiltByThisRun => {
                        format!(", the {tool} index included")
                    }
                    PipelineStarIndexState::BuildingElsewhere => {
                        format!(", once the {tool} index is kept")
                    }
                    PipelineStarIndexState::Kept => String::new(),
                }
            } else {
                match plan.reference.star_index.state {
                    PipelineStarIndexState::BuiltByThisRun => ", the STAR index included",
                    PipelineStarIndexState::BuildingElsewhere => ", once the STAR index is kept",
                    PipelineStarIndexState::Kept => "",
                }
                .to_owned()
            }
        ));
    }
    parts.join(" · ")
}

/// Where downloads come from, when anything is downloaded.
pub fn downloads_line(plan: &PipelinePlan) -> Option<String> {
    let mut from: Vec<&str> = Vec::new();
    if !plan.pipeline.fetched {
        from.push("GitHub");
        from.push("Nextflow’s plugin index");
    }
    if plan.tools.state != ReadsToolsState::Ready {
        from.push("conda-forge");
        from.push("bioconda");
    }
    let docker = plan
        .containers
        .chosen
        .as_ref()
        .is_some_and(|c| c.kind == PipelineContainerKind::Docker);
    if plan.pipeline.image_download_bytes > 0 || (docker && !plan.pipeline.fetched) {
        from.push("the registries the pipeline names");
    }
    if from.is_empty() && plan.reference.download_bytes == 0 {
        return None;
    }
    let mut line = format!("Downloads come from {}", from.join(", "));
    if plan.reference.download_bytes > 0 {
        let provider = match &plan.reference.reference.origin {
            ReadsReferenceOrigin::Ensembl { .. } => "Ensembl",
            _ => "GENCODE",
        };
        if from.is_empty() {
            line = format!("Downloads come from {provider}");
        } else {
            line.push_str(&format!(" and {provider}"));
        }
    }
    line.push_str(". Nothing here needs an administrator’s password.");
    Some(line)
}

pub fn estimates_line(device: &Device) -> String {
    format!(
        "Sizes and times are estimates until a run on {} measures them.",
        device.label
    )
}

pub const FILES_LINE: &str = "The files: samplesheet.csv, params.yaml, sandhill.config and run-pipeline.sh, which runs the pipeline without Sandhill too.";

/// A file behind Show the Files: its name, its text (the sample sheet's
/// first two samples), and how many more samples it names.
pub fn file_shown(path: &str, text: &str) -> (String, String, Option<String>) {
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    if name == "samplesheet.csv" {
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() > 3 {
            let more = lines.len() - 3;
            return (
                name,
                lines[..3].join("\n"),
                Some(format!(
                    "and {more} more {}",
                    if more == 1 { "sample" } else { "samples" }
                )),
            );
        }
    }
    (name, text.trim_end().to_string(), None)
}

// ---- While it runs --------------------------------------------------------------

/// The job is at work.
pub fn running(stage: PipelineStage) -> bool {
    !matches!(
        stage,
        PipelineStage::NotStarted
            | PipelineStage::Done
            | PipelineStage::Stopped
            | PipelineStage::Failed
    )
}

/// The pipeline has started at least once.
pub fn started(state: &PipelineRunState) -> bool {
    state.stage != PipelineStage::NotStarted || state.started_at.is_some()
}

/// A sample row's state, as the table says it.
pub fn row_state(sample: &PipelineSampleProgress) -> &'static str {
    if sample.retrying && sample.stage != PipelineSampleStage::Done {
        return "Trying again with more memory";
    }
    match sample.stage {
        PipelineSampleStage::Waiting => "Waiting",
        PipelineSampleStage::Checking => "Checking the reads",
        PipelineSampleStage::Trimming => "Trimming",
        PipelineSampleStage::Aligning => "Aligning",
        PipelineSampleStage::Counting => "Counting",
        PipelineSampleStage::MeasuringQuality => "Measuring quality",
        PipelineSampleStage::Done => "Done",
        PipelineSampleStage::Failed => "Failed",
        PipelineSampleStage::Filtering => "Filtering",
        PipelineSampleStage::FindingPeaks => "Finding peaks",
    }
}

/// The stage in the top line: "aligning".
fn stage_word(stage: PipelineSampleStage) -> &'static str {
    match stage {
        PipelineSampleStage::Checking => "checking the reads",
        PipelineSampleStage::Trimming => "trimming",
        PipelineSampleStage::Aligning => "aligning",
        PipelineSampleStage::Counting => "counting",
        PipelineSampleStage::MeasuringQuality => "measuring quality",
        PipelineSampleStage::Waiting => "waiting",
        PipelineSampleStage::Done => "done",
        PipelineSampleStage::Failed => "failed",
        PipelineSampleStage::Filtering => "filtering",
        PipelineSampleStage::FindingPeaks => "finding peaks",
    }
}

/// The stage most samples are at, and how many: "3 aligning". A sample
/// tried again with more memory isn't counted in it.
pub fn busiest(state: &PipelineRunState) -> Option<(usize, PipelineSampleStage)> {
    let order = [
        PipelineSampleStage::MeasuringQuality,
        PipelineSampleStage::Counting,
        PipelineSampleStage::Aligning,
        PipelineSampleStage::Trimming,
        PipelineSampleStage::Checking,
    ];
    let mut best: Option<(usize, PipelineSampleStage)> = None;
    for stage in order {
        let n = state
            .samples
            .iter()
            .filter(|s| s.stage == stage && !s.retrying)
            .count();
        if n > 0 && best.is_none_or(|(m, _)| n > m) {
            best = Some((n, stage));
        }
    }
    best
}

fn so_far(state: &PipelineRunState) -> String {
    format!("{} so far", duration(state.elapsed_seconds as i64 * 1000))
}

/// The study step in a line: "adding up the counts".
fn study_word(step: PipelineStudyStep) -> &'static str {
    match step {
        PipelineStudyStep::AddingUpCounts => "adding up the counts",
        PipelineStudyStep::ComparingSamples => "comparing the samples",
        PipelineStudyStep::MakingReport => "making the report",
        PipelineStudyStep::GroupTracks => "one track per group",
        PipelineStudyStep::ConsensusRegions => "consensus regions and counts",
        PipelineStudyStep::CountingFragments => "counting the fragments in the peaks",
    }
}

/// The study's row in the table: "Adding up the counts".
pub fn study_row(step: PipelineStudyStep) -> String {
    capital(study_word(step))
}

/// CUT&RUN's and CUT&Tag's study rows: nf-core merges the peaks, and
/// Sandhill counts the fragments in them once nf-core has ended (drawn as
/// `running`, approved on 2026-12-09).
pub fn cut_study_row(step: PipelineStudyStep) -> String {
    match step {
        PipelineStudyStep::ConsensusRegions => "Merging the peaks".into(),
        PipelineStudyStep::CountingFragments => {
            "Counting the fragments in the peaks · Sandhill, after nf-core".into()
        }
        other => study_row(other),
    }
}

/// ChIP-seq's study rows: nf-core merges the antibody's peaks and counts
/// them (drawn as `running`, approved on 2026-12-08).
pub fn chip_study_row(step: PipelineStudyStep) -> String {
    match step {
        PipelineStudyStep::ConsensusRegions => "Merging the peaks and counting".into(),
        other => study_row(other),
    }
}

fn study_running(state: &PipelineRunState) -> Option<PipelineStudyStep> {
    state
        .study
        .iter()
        .find(|row| row.state == PipelineStepState::Running)
        .map(|row| row.step)
}

/// "4 of 12 samples done".
fn done_of(state: &PipelineRunState) -> String {
    format!(
        "{} of {} samples done",
        state.completed_samples,
        state.samples.len()
    )
}

/// The top line while it runs, in the settled time format.
pub fn top_line(state: &PipelineRunState) -> String {
    match state.stage {
        PipelineStage::NotStarted => "Setting up".into(),
        PipelineStage::InstallingNextflow => "Setting up: making sandhill-nextflow".into(),
        PipelineStage::WaitingForStarIndex => {
            format!("Waiting for the STAR index · {}", so_far(state))
        }
        PipelineStage::DownloadingGenome
        | PipelineStage::Starting
        | PipelineStage::Running
        | PipelineStage::HandingOver => {
            let mut parts = vec![done_of(state)];
            if state.stage == PipelineStage::HandingOver {
                parts.push("handing the counts over".into());
            } else if let Some(step) = study_running(state) {
                parts.push(study_word(step).into());
            } else if let Some((n, stage)) = busiest(state) {
                parts.push(format!("{n} {}", stage_word(stage)));
            }
            parts.push(so_far(state));
            if let Some(left) = state.estimated_remaining_seconds {
                parts.push(format!("about {} left", duration(left as i64 * 1000)));
            }
            parts.join(" · ")
        }
        PipelineStage::Done => format!(
            "Counted {} of {} samples.",
            state.completed_samples,
            state.samples.len()
        ),
        PipelineStage::Stopped | PipelineStage::Failed => stopped_line(state),
        PipelineStage::WaitingForBwaIndex | PipelineStage::WaitingForBowtie2Index => String::new(),
    }
}

/// The footer's line while it runs.
pub fn footer_running(state: &PipelineRunState) -> String {
    match state.stage {
        PipelineStage::NotStarted => "Setting up".into(),
        PipelineStage::InstallingNextflow => "Setting up: making sandhill-nextflow".into(),
        PipelineStage::WaitingForStarIndex => "Full pipeline: waiting for the STAR index".into(),
        PipelineStage::HandingOver => "Full pipeline: handing the counts over".into(),
        _ => match study_running(state) {
            Some(step) => format!("Full pipeline: {}", study_word(step)),
            // The samples done are said over the page's bar and in the
            // step list; the footer says what runs and for how long
            // (Juanjose, 2026-12-14, Q1335).
            None => format!("Full pipeline running · {}", so_far(state)),
        },
    }
}

/// The step's line in the rail while it runs or after it stopped; None
/// before it starts and once the counts are there.
pub fn rail_line(state: &PipelineRunState) -> Option<String> {
    Some(match state.stage {
        PipelineStage::NotStarted => return None,
        PipelineStage::InstallingNextflow => "Setting up".into(),
        PipelineStage::WaitingForStarIndex => "Waiting for the STAR index".into(),
        PipelineStage::HandingOver => "Full pipeline · handing the counts over".into(),
        PipelineStage::DownloadingGenome | PipelineStage::Starting | PipelineStage::Running => {
            match study_running(state) {
                Some(step) => format!("Full pipeline · {}", study_word(step)),
                None => format!("Full pipeline · {}", done_of(state)),
            }
        }
        PipelineStage::Stopped | PipelineStage::Failed if state.counts.is_none() => format!(
            "Stopped: {} of {} done",
            state.completed_samples,
            state.samples.len()
        ),
        PipelineStage::Stopped
        | PipelineStage::Failed
        | PipelineStage::Done
        | PipelineStage::WaitingForBwaIndex
        | PipelineStage::WaitingForBowtie2Index => return None,
    })
}

/// The rail's line when a quick count is in use and the full pipeline runs
/// beside it: "Quick count in use · full pipeline: 4 of 12 samples done".
pub fn rail_beside(state: &PipelineRunState) -> Option<String> {
    let line = rail_line(state)?;
    let line = match line.strip_prefix("Full pipeline · ") {
        Some(rest) => format!("full pipeline: {rest}"),
        None => format!("full pipeline: {}", line.to_lowercase()),
    };
    Some(format!("Quick count in use · {line}"))
}

/// A setting-up line: done, running, or still to come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Done,
    Busy,
    Waiting,
}

/// The setting-up line's words, or None when it says nothing worth a line.
pub fn setup_line(
    line: &PipelineSetupLine,
    device: &Device,
    pipeline: &str,
    organism: &str,
) -> Option<(Mark, String)> {
    use PipelineSetupStep as S;
    use PipelineStepState as T;
    let mark = match line.state {
        T::Done => Mark::Done,
        T::Running => Mark::Busy,
        T::Waiting => Mark::Waiting,
        T::Failed => Mark::Waiting,
    };
    let bytes = |line: &PipelineSetupLine| match (line.bytes, line.total_bytes) {
        (Some(b), Some(t)) => Some((b, t)),
        _ => None,
    };
    let text = match (line.step, line.state) {
        (
            S::WaitingForBwaIndex
            | S::BuildingBwaIndex
            | S::KeepingBwaIndex
            | S::WaitingForBowtie2Index
            | S::BuildingBowtie2Index
            | S::KeepingBowtie2Index,
            _,
        ) => return None,
        (S::InstallingNextflow, T::Done) => "sandhill-nextflow: made.".to_string(),
        (S::InstallingNextflow, _) => "Making sandhill-nextflow".to_string(),
        (S::DownloadingGenome, T::Done) => {
            format!("{} genome: downloaded and checked.", capital(organism))
        }
        (S::DownloadingGenome, _) => match bytes(line) {
            Some((b, t)) => format!(
                "Downloading the {organism} genome: {} of {}",
                decimal_size(b),
                decimal_size(t)
            ),
            None => format!("Downloading the {organism} genome"),
        },
        (S::WaitingForStarIndex, T::Done) => return None,
        (S::WaitingForStarIndex, _) => {
            "Waiting for the STAR index another analysis is building".to_string()
        }
        (S::FetchingPipeline, T::Done) => format!("{pipeline}: fetched, with its two plugins."),
        (S::FetchingPipeline, _) => format!("Fetching {pipeline} and its two plugins"),
        (S::GettingImages, T::Done) => "The tools’ images: fetched.".to_string(),
        (S::GettingImages, _) => match bytes(line) {
            Some((b, t)) => format!(
                "Getting the tools’ images: {} of about {}",
                decimal_size(b),
                round_size(t)
            ),
            None => "Getting the tools’ images".to_string(),
        },
        (S::PreparingReference, T::Done) => return None,
        (S::PreparingReference, _) => "Preparing the reference for STAR".to_string(),
        (S::BuildingStarIndex, T::Done) => "STAR index: built.".to_string(),
        (S::BuildingStarIndex, _) => {
            format!("Building the STAR index, once on {}", device.label)
        }
        (S::KeepingStarIndex, T::Done) => "STAR index: kept for later runs.".to_string(),
        (S::KeepingStarIndex, _) => "Keeping the STAR index for later runs".to_string(),
    };
    Some((mark, text))
}

/// Setting-up lines matter while any of them isn't done.
pub fn setup_matters(state: &PipelineRunState) -> bool {
    state
        .setup
        .iter()
        .any(|line| line.state != PipelineStepState::Done)
}

/// "Time course’s run", or "another analysis’s run" when the background
/// program can't name it.
fn whose(builder: Option<&str>) -> String {
    match builder {
        Some(name) => format!("{name}’s"),
        None => "another analysis’s".into(),
    }
}

/// The local date of a Unix time, as the background program writes dates
/// ("2026-12-14").
pub fn date_of(seconds: u64) -> String {
    chrono::DateTime::from_timestamp(i64::try_from(seconds).unwrap_or(i64::MAX), 0)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}

/// The reference's line once setting up is over: "Human reference GENCODE
/// 50: STAR index built today in 1h 04m, and kept for later runs."
pub fn reference_ready(
    reference: &ReadsReferenceUsed,
    state: &PipelineRunState,
    today: &str,
) -> String {
    let built_here = state.star_built_on.is_some()
        || state.setup.iter().any(|line| {
            line.step == PipelineSetupStep::BuildingStarIndex
                && line.state == PipelineStepState::Done
        });
    let organism = capital(&organism_name(reference));
    if built_here {
        let when = match state.star_built_on.as_deref() {
            Some(day) if day != today => format!("on {day}"),
            _ => "today".into(),
        };
        let took = state
            .star_build_seconds
            .filter(|s| *s > 0)
            .map(|s| {
                format!(
                    " in {}",
                    duration(i64::try_from(s).unwrap_or(i64::MAX).saturating_mul(1000))
                )
            })
            .unwrap_or_default();
        format!(
            "{organism} reference {}: STAR index built {when}{took}, and kept for later runs.",
            release_name(reference)
        )
    } else {
        format!(
            "{organism} reference {}: ready, with its STAR index.",
            release_name(reference)
        )
    }
}

/// "Continued: 38 finished steps were reused."
pub fn continued_line(reused: usize) -> Option<String> {
    (reused > 0).then(|| {
        format!(
            "Continued: {reused} finished {} reused.",
            if reused == 1 {
                "step was"
            } else {
                "steps were"
            }
        )
    })
}

/// Stop's question in the footer's row.
pub const STOP_QUESTION: (&str, &str) = ("Stop the pipeline?", "Finished steps are kept.");

/// What waiting for the STAR index says under its top line: "Time
/// course’s run is building it, once on lab-server. …"
pub fn waiting_detail(device: &Device, builder: Option<&str>) -> String {
    let whose = whose(builder);
    let mut chars = whose.chars();
    let whose = match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => whose,
    };
    format!(
        "{whose} run is building it, once on {}. This run starts as soon as it is kept.",
        device.label
    )
}

/// What comes after setting up sandhill-nextflow.
pub fn then_line(device: &Device, star_built_here: bool) -> String {
    if star_built_here {
        format!(
            "Then the pipeline, its tools’ images and, once on {}, the STAR index.",
            device.label
        )
    } else {
        "Then the pipeline and its tools’ images.".to_string()
    }
}

// ---- Stopped and failed ---------------------------------------------------------

/// "Stopped. 4 of 12 samples are done." after the person's Stop, else "The
/// pipeline stopped. 7 of 12 samples are done."
pub fn stopped_line(state: &PipelineRunState) -> String {
    format!(
        "Stopped. {} of {} samples are done.",
        state.completed_samples,
        state.samples.len()
    )
}

pub const STOPPED_BY_YOU: &str =
    "You stopped the pipeline. Finished steps are kept; Continue Counting reuses them.";

/// A failure's top line: the samples done, or before the first step.
pub fn failed_line(state: &PipelineRunState) -> String {
    let any = state.completed_samples > 0
        || state
            .samples
            .iter()
            .any(|s| s.stage != PipelineSampleStage::Waiting)
        || state.reused_steps > 0;
    if any {
        // ChIP-seq counts its samples, not their controls (drawn as
        // `failures`, approved on 2026-12-08).
        let control = |s: &&PipelineSampleProgress| {
            s.atac
                .as_ref()
                .is_some_and(|atac| atac.sample.assignment.is_control())
        };
        let (done, all) = if state.samples.iter().any(|s| control(&s)) {
            let samples: Vec<_> = state.samples.iter().filter(|s| !control(s)).collect();
            (
                samples
                    .iter()
                    .filter(|s| s.stage == PipelineSampleStage::Done)
                    .count(),
                samples.len(),
            )
        } else {
            (state.completed_samples, state.samples.len())
        };
        format!("The pipeline stopped. {done} of {all} samples are done.")
    } else {
        "The pipeline stopped before its first step.".into()
    }
}

/// "The pipeline stopped: 4 of 12 samples are done."
pub fn stopped_footer(state: &PipelineRunState) -> String {
    format!(
        "The pipeline stopped: {} of {} samples are done.",
        state.completed_samples,
        state.samples.len()
    )
}

/// The daemon's words with Sandhill's apostrophes.
pub fn curly(text: &str) -> String {
    text.replace('\'', "’")
}

/// A failure's first sentence, for the footer.
pub fn first_sentence(text: &str) -> String {
    let text = curly(text);
    match text.find(". ") {
        Some(at) => text[..=at].to_string(),
        None => text,
    }
}

/// What the page says of a failure: the red line, the quiet way forward,
/// and its buttons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// When the failure replaces the top line (the disk watch, a restart).
    pub top: Option<(String, Option<String>)>,
    pub message: Option<String>,
    pub advice: Option<String>,
    pub buttons: Vec<Button>,
    /// The footer's line.
    pub footer: String,
    /// Continue Counting goes in the footer.
    pub resume: bool,
}

/// A failure's ways forward, as buttons in its row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Button {
    UseQuickCount,
    StepLog(String),
    FreeSpace,
    LeaveOut,
    TryAgain,
    Repair,
    ChangeOrganism,
    ReferenceFolder,
    /// Download on This Mac and Send, when the server couldn't download
    /// the reference.
    Send,
    /// A control's reads are damaged: choose another in Your reads.
    ChooseControl,
}

impl Button {
    pub fn label(&self) -> &'static str {
        match self {
            Button::UseQuickCount => USE_QUICK,
            Button::StepLog(_) => "Show the Step’s Log",
            Button::FreeSpace => "Free Up Space",
            Button::LeaveOut => "Leave Out a Sample…",
            Button::TryAgain => "Try Again",
            Button::Repair => "Check and Repair",
            Button::ChangeOrganism => "Change the Organism…",
            Button::ReferenceFolder => "Change…",
            Button::Send => super::super::reference_send::DOWNLOAD_AND_SEND,
            Button::ChooseControl => "Choose Another Control…",
        }
    }
}

pub const MEMORY_ADVICE: &str = "nf-core already tried again with all the memory there is. The quick count needs far less; or count on a server with more memory.";

/// A failure in the drawn words where its fields allow, else the
/// background program's words.
pub fn failure(
    f: &PipelineFailure,
    state: &PipelineRunState,
    device: &Device,
    container: Option<PipelineContainerKind>,
) -> Failed {
    use PipelineFailureKind as K;
    let step_log = f.step_log.clone().map(Button::StepLog);
    let wants = |a: PipelineAction| f.actions.contains(&a);
    let mut buttons = Vec::new();
    let footer = first_sentence(&f.message);
    let k = state.completed_samples;
    let n = state.samples.len();
    match f.kind {
        // Sandhill's count after nf-core/cutandrun: said on the peaks page.
        K::CountFailed => Failed {
            top: None,
            message: Some(curly(&f.message)),
            advice: (!f.advice.is_empty()).then(|| curly(&f.advice)),
            buttons: step_log.into_iter().collect(),
            footer,
            resume: true,
        },
        K::Memory => {
            if wants(PipelineAction::UseQuickCount) {
                buttons.push(Button::UseQuickCount);
            }
            buttons.extend(step_log);
            Failed {
                top: None,
                message: Some(curly(&f.message)),
                advice: Some(MEMORY_ADVICE.into()),
                buttons,
                footer,
                resume: false,
            }
        }
        K::Disk => Failed {
            top: Some((
                format!(
                    "{} Free some space, then Continue Counting.",
                    curly(&f.message)
                ),
                Some(format!(
                    "{k} of {n} samples are done. Sandhill stopped the run before the disk filled, so nothing is damaged."
                )),
            )),
            message: None,
            advice: None,
            buttons: vec![Button::FreeSpace],
            footer,
            resume: true,
        },
        K::DamagedFastq => {
            buttons.push(Button::LeaveOut);
            buttons.extend(step_log);
            let sample = f.sample.clone().unwrap_or_else(|| "the sample".into());
            Failed {
                top: None,
                message: Some(curly(&f.message)),
                // The background program's way forward names the file
                // when it found which one is damaged.
                advice: Some(if f.advice.is_empty() {
                    format!(
                        "Copy {sample}’s files again and check them against the facility’s checksums, then Continue Counting: finished steps are reused. Or leave {sample} out."
                    )
                } else {
                    curly(&f.advice)
                }),
                buttons,
                footer,
                resume: true,
            }
        }
        K::StepFailed => {
            let tool = f.tool.clone().unwrap_or_else(|| "A step".into());
            if f.sample.is_some() {
                buttons.push(Button::LeaveOut);
            }
            buttons.extend(step_log);
            let (message, advice) = match &f.sample {
                Some(sample) => (
                    format!(
                        "{tool} failed on {sample}. The pipeline let the steps that were running finish, then stopped."
                    ),
                    format!(
                        "Leave {sample} out, then Continue Counting: finished steps are reused. The step’s own log says what went wrong."
                    ),
                ),
                None => (
                    format!(
                        "{tool} failed. The pipeline let the steps that were running finish, then stopped."
                    ),
                    "The step’s own log says what went wrong. Continue Counting reuses the finished steps."
                        .to_string(),
                ),
            };
            let detail = f.message.split_once(". ").map(|(_, detail)| detail);
            Failed {
                top: None,
                footer: detail.map_or_else(|| first_sentence(&message), curly),
                message: Some(detail.map_or(message.clone(), |detail| {
                    format!("{message} {}", curly(detail))
                })),
                advice: Some(advice),
                buttons,
                resume: true,
            }
        }
        K::LowMapping => Failed {
            top: None,
            message: None,
            advice: None,
            buttons: vec![Button::ChangeOrganism],
            footer,
            resume: false,
        },
        K::Containers => {
            let kind = container.map_or("The container system", PipelineContainerKind::name);
            let message = format!("{kind} couldn’t start the pipeline’s tools for this account.");
            let detail = f.message.split_once(". ").map(|(_, detail)| curly(detail));
            let footer = detail
                .clone()
                .unwrap_or_else(|| format!("{kind} couldn’t start the pipeline’s tools."));
            let message = detail.map_or(message.clone(), |detail| format!("{message} {detail}"));
            buttons.push(Button::UseQuickCount);
            buttons.extend(step_log);
            Failed {
                top: None,
                footer,
                message: Some(message),
                advice: Some(format!(
                    "Ask {}’s administrator whether {kind} may run containers for your account; Show Log has {kind}’s own words to send them. The quick count needs no containers.",
                    device.label
                )),
                buttons,
                resume: false,
            }
        }
        K::Network if f.image.is_some() || f.tool.is_some() => {
            // A tool's image: the server named, and why when the registry
            // said ("lab-server couldn’t fetch the image for Qualimap: the
            // registry stopped answering.").
            let what = match &f.tool {
                Some(tool) => format!("the image for {tool}"),
                None => "a tool’s image".into(),
            };
            let because = match f.reason {
                Some(PipelineFailureReason::RegistryTimeout) => ": the registry stopped answering",
                Some(PipelineFailureReason::RegistryUnreachable) => {
                    ": the registry couldn’t be reached"
                }
                Some(PipelineFailureReason::RegistryRefused) => ": the registry refused it",
                _ => "",
            };
            Failed {
                top: None,
                message: Some(format!("{} couldn’t fetch {what}{because}.", device.label)),
                advice: None,
                buttons: vec![Button::TryAgain],
                footer: format!("{} couldn’t fetch {what}.", device.label),
                resume: false,
            }
        }
        K::Network
        | K::Other
        | K::TooFewReads
        | K::NoPeaks
        | K::GroupTrackMemory
        | K::FragmentLength
        | K::NoReadsAligned => Failed {
            top: None,
            message: Some(curly(&f.message)),
            advice: (f.kind == K::Other && !f.advice.is_empty()).then(|| curly(&f.advice)),
            buttons: vec![Button::TryAgain],
            footer,
            resume: false,
        },
        K::Tools => Failed {
            top: None,
            message: Some(curly(&f.message)),
            advice: None,
            buttons: vec![Button::Repair],
            footer,
            resume: true,
        },
        K::Restarted => Failed {
            top: Some((
                curly(&f.message).replacen("The full pipeline", "The pipeline", 1),
                Some(curly(&f.advice)),
            )),
            message: None,
            advice: None,
            buttons: Vec::new(),
            footer: first_sentence(&curly(&f.message).replacen(
                "The full pipeline",
                "The pipeline",
                1,
            )),
            resume: true,
        },
        K::Reference => Failed {
            top: None,
            message: Some(curly(&f.message)),
            advice: Some(f.advice.clone()),
            // A failure saved before Download on This Mac and Send names
            // the file it couldn't download, and gets the button too.
            buttons: if wants(PipelineAction::DownloadAndSend) || f.file.is_some() {
                vec![Button::Send, Button::ReferenceFolder]
            } else {
                vec![Button::ReferenceFolder]
            },
            footer,
            resume: true,
        },
    }
}

/// A failed sample's row: "Failed · out of memory".
pub fn failed_reason(sample: &str, failures: &[PipelineFailure]) -> Option<String> {
    let f = failures
        .iter()
        .find(|f| f.sample.as_deref() == Some(sample))?;
    match f.kind {
        PipelineFailureKind::Memory => Some("out of memory".into()),
        PipelineFailureKind::StepFailed => f.tool.as_ref().map(|t| format!("{t} stopped")),
        PipelineFailureKind::DamagedFastq => Some("its reads failed the file check".into()),
        _ => None,
    }
}

// ---- When it ends ---------------------------------------------------------------

/// "Counted 12 of 12 samples with the full pipeline in 16h 42m: 28.1 to 34.2
/// million read pairs each, 84% to 93% of them aligned."
pub fn done_sentence(state: &PipelineRunState) -> String {
    let n = state.samples.len();
    let done: Vec<&PipelineSampleProgress> = state
        .samples
        .iter()
        .filter(|s| s.stage == PipelineSampleStage::Done)
        .collect();
    let took = duration(state.elapsed_seconds as i64 * 1000);
    let missing = missing(state);
    let k = n - missing.len().min(n);
    if !missing.is_empty() {
        return format!(
            "Counted {k} of {n} samples with the full pipeline in {took}. {} {} left out.",
            listed(&missing),
            if missing.len() == 1 { "is" } else { "are" }
        );
    }
    let mut line = format!("Counted {k} of {n} samples with the full pipeline in {took}");
    let reads: Vec<u64> = done.iter().filter_map(|s| s.reads).collect();
    if let (Some(lo), Some(hi)) = (reads.iter().min(), reads.iter().max()) {
        let unit = if done.iter().all(|s| s.paired) {
            "read pairs"
        } else {
            "reads"
        };
        let range = if *hi >= 1_000_000 {
            if lo == hi {
                format!("{:.1} million {unit}", *lo as f64 / 1e6)
            } else {
                format!(
                    "{:.1} to {:.1} million {unit}",
                    *lo as f64 / 1e6,
                    *hi as f64 / 1e6
                )
            }
        } else if lo == hi {
            format!("{} {unit}", crate::quick::guided::count(*lo))
        } else {
            format!(
                "{} to {} {unit}",
                crate::quick::guided::count(*lo),
                crate::quick::guided::count(*hi)
            )
        };
        line.push_str(&format!(": {range} each"));
        let shares: Vec<f64> = done.iter().filter_map(|s| s.percent_aligned).collect();
        let lo = shares.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = shares.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        if lo.is_finite() && hi.is_finite() {
            if (lo.round() - hi.round()).abs() < 0.5 {
                line.push_str(&format!(", {} of them aligned", percent(lo)));
            } else {
                line.push_str(&format!(
                    ", {} to {} of them aligned",
                    percent(lo),
                    percent(hi)
                ));
            }
        }
    }
    line.push('.');
    line
}

/// The samples not in the count table: nf-core's left-outs and Sandhill's.
pub fn missing(state: &PipelineRunState) -> Vec<String> {
    let mut names: Vec<String> = state.missing_samples.clone();
    for left in &state.left_out {
        if !names.contains(&left.sample) {
            names.push(left.sample.clone());
        }
    }
    names
}

/// A sample nf-core left out for aligning too little: "KO_2 isn’t in the
/// count table: only 3% of its reads aligned to the human genome, …".
pub fn low_mapping_line(sample: &str, aligned: Option<f64>, organism: &str) -> String {
    match aligned {
        Some(pct) => format!(
            "{sample} isn’t in the count table: only {} of its reads aligned to the {organism} genome, and nf-core leaves out samples under 5%. Is {sample} from another organism?",
            percent(pct)
        ),
        None => format!(
            "{sample} isn’t in the count table: too few of its reads aligned to the {organism} genome, and nf-core leaves out samples under 5%. Is {sample} from another organism?"
        ),
    }
}

/// "Or go on without it: Continue uses the other 11."
pub fn go_on_line(others: usize, many: bool) -> String {
    format!(
        "Or go on without {}: Continue uses the other {others}.",
        if many { "them" } else { "it" }
    )
}

/// The footer's line when samples are left out: "11 of 12 samples counted:
/// KO_2 left out."
pub fn left_out_footer(state: &PipelineRunState) -> String {
    let missing = missing(state);
    let n = state.samples.len();
    format!(
        "{} of {n} samples counted: {} left out.",
        n - missing.len().min(n),
        listed(&missing)
    )
}

/// The library types' line from Read quality's measurements, when every
/// sample has one: the same in every sample, or the ones that differ.
pub fn library_line(quality: &sandhill_proto::ReadsQuality) -> Option<(bool, String)> {
    let labels: Vec<String> = quality
        .samples
        .iter()
        .map(|s| {
            s.library_type_label.clone().or_else(|| {
                s.library_type
                    .as_deref()
                    .map(super::super::words::library_words)
            })
        })
        .collect::<Option<Vec<String>>>()?;
    let first = labels.first()?;
    if labels.iter().all(|l| l == first) {
        return Some((
            true,
            format!("Library type: {first}, the same in every sample."),
        ));
    }
    let mut seen: Vec<&String> = Vec::new();
    for l in &labels {
        if !seen.contains(&l) {
            seen.push(l);
        }
    }
    Some((
        false,
        format!(
            "Library types differ between samples: {}.",
            seen.iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        ),
    ))
}

pub const COUNTS_FROM_STAR: &str = "The counts are Salmon’s estimates from STAR’s alignments, added up to genes and rounded to whole numbers; the report says so.";
pub const NEXT_STEP_NOTE: &str = "Read quality, the next step: how well each sample’s reads were trimmed and aligned, and where they fell on the genome.";

/// "STAR index: kept in /scratch/sandhill-references, so the next run on
/// lab-server starts about an hour sooner."
pub fn star_kept_line(index_folder: &str, device: &Device, build_seconds: u64) -> String {
    format!(
        "STAR index: kept in {}, so the next run on {} starts {} sooner.",
        parent_folder(index_folder),
        device.label,
        about(build_seconds)
    )
}

pub const KEPT_HEADING: &str = "Files the run kept";

/// The alignments' row.
pub fn alignments_line(folder: &str) -> String {
    format!(
        "A BAM file per sample with its index, and coverage files, in {folder}. They open in a genome browser such as IGV."
    )
}

/// The work folder's row once the counts are handed over.
pub fn work_line(path: &str) -> String {
    format!(
        "Nextflow’s working files, in {path}. The counts don’t need them; only Continue Counting would."
    )
}

/// The work folder's line after a stop or a failure.
pub fn work_after_stop(bytes: u64, path: &str) -> String {
    format!(
        "The work folder keeps the finished steps: {} in {path}.",
        decimal_size(bytes)
    )
}

/// "Delete the Alignments (52.0 GB)…", "Delete the Work Folder (412 GB)…".
pub fn delete_button(kind: PipelineDeleteKind, bytes: u64) -> String {
    match kind {
        PipelineDeleteKind::Alignments => {
            format!("Delete the Alignments ({})…", decimal_size(bytes))
        }
        PipelineDeleteKind::WorkFolder => {
            format!("Delete the Work Folder ({})…", decimal_size(bytes))
        }
    }
}

/// The question asked in the row: its bold words and its one line.
pub fn delete_question(
    kind: PipelineDeleteKind,
    bytes: u64,
    place: &str,
    counted: bool,
) -> (&'static str, String) {
    match kind {
        PipelineDeleteKind::Alignments => (
            "Delete the alignments?",
            format!(
                "{} in {place} are deleted. Making them again means running the pipeline again.",
                decimal_size(bytes)
            ),
        ),
        PipelineDeleteKind::WorkFolder => (
            "Delete the work folder?",
            format!(
                "{} in {place} are deleted. {}",
                decimal_size(bytes),
                if counted {
                    "Continue Counting won’t be possible after."
                } else {
                    "The next start begins from the start."
                }
            ),
        ),
    }
}

/// "Deleting the work folder · 1m 40s so far".
pub fn deleting_line(seconds: Option<u64>) -> String {
    match seconds {
        Some(s) => format!(
            "Deleting the work folder · {} so far",
            duration(s as i64 * 1000)
        ),
        None => "Deleting the work folder".into(),
    }
}

pub fn deleting_detail(bytes: Option<u64>, path: &str) -> String {
    match bytes {
        Some(b) => format!(
            "{} in {path}. It runs as a job: you can go on meanwhile.",
            decimal_size(b)
        ),
        None => format!("{path}. It runs as a job: you can go on meanwhile."),
    }
}

/// "Work folder deleted" or "Alignments deleted", and what was freed.
pub fn deleted(kind: PipelineDeleteKind, bytes: u64, disk: Option<&str>) -> (&'static str, String) {
    let freed = match disk {
        Some(disk) => format!("{} freed on {disk}.", decimal_size(bytes)),
        None => format!("{} freed.", decimal_size(bytes)),
    };
    match kind {
        PipelineDeleteKind::WorkFolder => ("Work folder deleted", freed),
        PipelineDeleteKind::Alignments => ("Alignments deleted", freed),
    }
}

/// Leave Out a Sample…'s question in the failure's row.
pub fn leave_out_question(sample: &str, others: usize) -> (String, String) {
    (
        format!("Leave out {sample}?"),
        format!(
            "Continue Counting counts the other {others} {}; {sample}’s files stay where they are.",
            if others == 1 { "sample" } else { "samples" }
        ),
    )
}

#[cfg(test)]
pub(crate) mod tests;
