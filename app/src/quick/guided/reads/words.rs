//! The FASTQ steps' words, made from the background program's numbers
//! (`docs/design/fastq-bulk-plan.md`; drawn in
//! `docs/design/ui/fastq-bulk/screens-page.html`). Pure, so each line is
//! tested against the approved wording.

use sandhill_proto::{
    ReadsExcluded, ReadsFound, ReadsIndex, ReadsLayout, ReadsOrganism, ReadsPlan,
    ReadsReferenceInput, ReadsReferenceOrigin, ReadsReferenceUsed, ReadsRunState, ReadsSample,
    ReadsSampleProgress, ReadsSampleStage, ReadsSelection, ReadsSpace, ReadsStage, ReadsToolsState,
};

use crate::quick::single_cell::python::download::decimal_size;
use crate::units::duration;

pub const COUNT_PURPOSE: &str = "how many reads fall on each gene";

pub const READS_EXPLANATION: &str = "Check that Sandhill found each sample’s files. Pairs, lanes and names come from the file names; a row’s menu fixes a wrong guess. This is for standard RNA-seq: poly-A or ribosomal-RNA-depleted, full-length.";
pub const COUNT_EXPLANATION_HUMAN: &str = "fastp trims each sample’s reads and measures them, Salmon counts them against the human transcripts, and tximport in R adds the transcripts up to genes. Your FASTQ files are only read, never changed.";
pub const COUNT_EXPLANATION_MOUSE: &str = "fastp trims each sample’s reads and measures them, Salmon counts them against the mouse transcripts, and tximport in R adds the transcripts up to genes. Your FASTQ files are only read, never changed.";
pub const LINKED: &str = "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.";
pub const ORGANISM_LINE: &str = "It picks the reference: GENCODE 50 for human, M39 for mouse.";
pub const NO_SHEET: &str = "None. You name the groups in Your samples.";
pub const SCRIPT_LINE: &str = "which also runs without Sandhill.";
pub const COUNTS_ROUNDED: &str = "The counts are Salmon’s estimates added up to genes and rounded to whole numbers; the report says so.";
pub const LOGIN_NODE: &str = "This looks like a cluster’s login node. Most clusters don’t allow heavy work here. Sandhill can’t hand work to the scheduler yet.";
pub const LOGIN_TICK: &str = "I’m allowed to run this here";
pub const SMALL_INDEX_MAC: &str = "This Mac has 16 GB, so Sandhill uses the smaller index. A few genes with close look-alikes can get slightly more reads.";

/// The release a reference uses, as people name it: "GENCODE 50",
/// "GENCODE M39", "Ensembl 116"; a person's own reference by its short
/// fingerprint ("SHA-256 1a2b3c4d5e6f").
pub fn release_name(reference: &ReadsReferenceUsed) -> String {
    if matches!(reference.origin, ReadsReferenceOrigin::Files { .. }) {
        return reference.release.clone();
    }
    format!("{} {}", reference.origin.provider(), reference.release)
}

pub fn choice_name(reference: &ReadsReferenceInput) -> String {
    match reference {
        ReadsReferenceInput::Ensembl { species } => capitalized(&species.replace('_', " ")),
        ReadsReferenceInput::Files { name, .. } => name.clone(),
    }
}

fn capitalized(value: &str) -> String {
    let mut chars = value.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_uppercase(), chars.as_str())
    })
}

fn reference_name(reference: &ReadsReferenceUsed) -> String {
    if reference.origin.is_gencode() {
        capitalized(reference.organism_name())
    } else {
        reference.organism_name().to_owned()
    }
}

/// The organism a reference is for, in a sentence: "human", "zebrafish",
/// or a person's own reference's name as they wrote it.
pub fn organism_of(reference: &ReadsReferenceUsed) -> String {
    match &reference.origin {
        ReadsReferenceOrigin::Gencode => reference.organism.name().into(),
        ReadsReferenceOrigin::Ensembl { name, .. } => lower_first(name),
        ReadsReferenceOrigin::Files { name, .. } => name.clone(),
    }
}

/// "Human reference GENCODE 50", "Zebrafish reference Ensembl 116",
/// "Your reference Tiny reference": the ready, downloaded and copied
/// lines, for single-cell and the quick count alike.
pub fn reference_label(reference: &ReadsReferenceUsed) -> String {
    match &reference.origin {
        ReadsReferenceOrigin::Files { name, .. } => format!("Your reference {name}"),
        _ => format!(
            "{} reference {}",
            reference_name(reference),
            release_name(reference)
        ),
    }
}

/// "the human reference (GENCODE 50)", "your reference (Tiny reference)".
pub fn reference_phrase(reference: &ReadsReferenceUsed) -> String {
    match &reference.origin {
        ReadsReferenceOrigin::Files { name, .. } => format!("your reference ({name})"),
        _ => format!(
            "the {} reference ({})",
            organism_of(reference),
            release_name(reference)
        ),
    }
}

/// Where the reference's files come from, as the download lines say it.
pub fn source_words(reference: &ReadsReferenceUsed) -> (&'static str, &'static str) {
    match &reference.origin {
        ReadsReferenceOrigin::Gencode => ("GENCODE (ftp.ebi.ac.uk)", "GENCODE’s checksums"),
        ReadsReferenceOrigin::Ensembl { .. } => {
            ("Ensembl (ftp.ensembl.org)", "Sandhill’s pinned checksums")
        }
        ReadsReferenceOrigin::Files { .. } => ("your files", "their own checks"),
    }
}

pub fn lower_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_lowercase(), chars.as_str()),
        None => String::new(),
    }
}

/// The release Sandhill pins for an organism, before a review says it.
pub fn pinned_release(organism: ReadsOrganism) -> &'static str {
    match organism {
        ReadsOrganism::Human => "GENCODE 50",
        ReadsOrganism::Mouse => "GENCODE M39",
        ReadsOrganism::Other => "Selected reference",
    }
}

/// "paired-end", "single-end", or both in a study with each.
pub fn layout_words(layout: ReadsLayout) -> &'static str {
    match layout {
        ReadsLayout::SingleEnd => "single-end",
        ReadsLayout::PairedEnd => "paired-end",
        ReadsLayout::Mixed => "single-end and paired-end",
        ReadsLayout::Empty => "no reads",
    }
}

/// The layout of the samples kept, as found.
pub fn layout_of<'a>(samples: impl IntoIterator<Item = &'a ReadsSample>) -> ReadsLayout {
    let (mut single, mut paired) = (false, false);
    for lane in samples.into_iter().flat_map(|s| &s.lanes) {
        single |= lane.read2.is_none();
        paired |= lane.read2.is_some();
    }
    match (single, paired) {
        (false, false) => ReadsLayout::Empty,
        (true, false) => ReadsLayout::SingleEnd,
        (false, true) => ReadsLayout::PairedEnd,
        (true, true) => ReadsLayout::Mixed,
    }
}

pub fn sample_bytes(sample: &ReadsSample) -> u64 {
    sample
        .lanes
        .iter()
        .flat_map(|lane| lane.files())
        .map(|file| file.bytes)
        .sum()
}

/// "12 samples, paired-end, 57.6 GB, in /data/run42"; with several
/// experiments, "16 samples in 3 experiments, paired-end, 74 GB, in …".
pub fn summary(samples: &[ReadsSample], folder: &str) -> String {
    let kept: Vec<&ReadsSample> = samples.iter().filter(|s| s.included).collect();
    let n = kept.len();
    let bytes: u64 = kept.iter().map(|s| sample_bytes(s)).sum();
    let experiments = sandhill_proto::experiments_in(samples).len();
    format!(
        "{n} {}{}, {}, {}, in {folder}",
        if n == 1 { "sample" } else { "samples" },
        match experiments {
            0 => String::new(),
            1 => " in 1 experiment".into(),
            m => format!(" in {m} experiments"),
        },
        layout_words(layout_of(kept.iter().copied())),
        decimal_size(bytes)
    )
}

/// The line under the summary when the reads hold several experiments
/// (`docs/design/experiment-groups-plan.md`, section 3.1): "Experiments
/// from the sub-folders: LNCaP DHT (6 samples), MCF7 siTP53 (6), HUVEC
/// hypoxia (4). They are counted together here, and each is analysed on
/// its own afterwards."
pub fn experiments_line(
    samples: &[ReadsSample],
    from: Option<sandhill_proto::ExperimentsFrom>,
) -> Option<String> {
    use sandhill_proto::ExperimentsFrom;
    let experiments = sandhill_proto::experiments_in(samples);
    if experiments.is_empty() {
        return None;
    }
    let counted = |name: Option<&str>| {
        samples
            .iter()
            .filter(|s| s.included && s.experiment.as_deref() == name)
            .count()
    };
    let listed: Vec<String> = experiments
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let n = counted(Some(name));
            match (at, n) {
                (0, 1) => format!("{name} (1 sample)"),
                (0, n) => format!("{name} ({n} samples)"),
                (_, n) => format!("{name} ({n})"),
            }
        })
        .collect();
    let outside = counted(None);
    let from = match from {
        Some(ExperimentsFrom::Folders) => "Experiments from the sub-folders",
        Some(ExperimentsFrom::Sheet) => "Experiments from the sample sheet",
        Some(ExperimentsFrom::Names) => "Experiments from the names",
        None => "Experiments",
    };
    let mut line = format!("{from}: {}", listed.join(", "));
    match outside {
        0 => {}
        1 => line.push_str("; 1 sample in none"),
        n => line.push_str(&format!("; {n} samples in none")),
    }
    line.push_str(". They are counted together here, and each is analysed on its own afterwards.");
    Some(line)
}

pub fn cell_summary(samples: &[ReadsSample], folder: &str) -> String {
    let kept: Vec<_> = samples.iter().filter(|sample| sample.included).collect();
    let number = kept.len();
    let libraries = if number == 1 { "library" } else { "libraries" };
    let bytes = kept.into_iter().map(sample_bytes).sum();
    format!(
        "{number} {libraries}, paired reads, {}, in {folder}",
        decimal_size(bytes)
    )
}

/// The line under the summary in Start an Analysis: "24 FASTQ files; 2
/// set aside (Undetermined), shown in the first step."
pub fn found_detail(found: &ReadsFound) -> String {
    let files: usize = found
        .samples
        .iter()
        .flat_map(|s| &s.lanes)
        .map(|lane| lane.files().count())
        .sum();
    let mut line = format!(
        "{files} FASTQ {}",
        if files == 1 { "file" } else { "files" }
    );
    let aside = found.excluded.len();
    if aside > 0 {
        let undetermined = found.excluded.iter().all(|e| {
            file_name(&e.file.path)
                .to_ascii_lowercase()
                .starts_with("undetermined")
        });
        line.push_str(&format!(
            "; {aside} set aside{}, shown in the first step",
            if undetermined { " (Undetermined)" } else { "" }
        ));
    }
    line.push('.');
    line
}

pub fn looking(folder: &str) -> String {
    format!("Looking for FASTQ files in {folder} and the two folders below it…")
}

pub fn nothing_found(folder: &str) -> String {
    format!(
        "No FASTQ files in {folder} or the two folders below it. Sandhill looks for .fastq.gz, .fq.gz, .fastq and .fq."
    )
}

/// A nf-core sheet's samples, used as written: "6 samples, paired-end,
/// 1.2 GB, from samples.csv".
pub fn sheet_summary(samples: &[ReadsSample], sheet: &str) -> String {
    let n = samples.iter().filter(|s| s.included).count();
    let bytes: u64 = samples
        .iter()
        .filter(|s| s.included)
        .map(sample_bytes)
        .sum();
    format!(
        "{n} {}, {}, {}, from {}",
        if n == 1 { "sample" } else { "samples" },
        layout_words(layout_of(samples.iter().filter(|s| s.included))),
        decimal_size(bytes),
        file_name(sheet)
    )
}

pub use crate::welcome::base_name as file_name;

/// The folder the samples' files share: the reads folder, as found.
pub fn common_folder(selection: &ReadsSelection) -> Option<String> {
    let mut common: Option<Vec<&str>> = None;
    for file in selection
        .samples
        .iter()
        .flat_map(|s| &s.lanes)
        .flat_map(|lane| lane.files())
    {
        let parts: Vec<&str> = file.path.split('/').collect();
        let dir = &parts[..parts.len().saturating_sub(1)];
        common = Some(match common {
            None => dir.to_vec(),
            Some(mut c) => {
                let same = c.iter().zip(dir).take_while(|(a, b)| a == b).count();
                c.truncate(same);
                c
            }
        });
    }
    let parts = common?;
    let joined = parts.join("/");
    Some(if joined.is_empty() {
        "/".into()
    } else {
        joined
    })
}

/// A set-aside file's reason, after its name: "· the sequencer did not
/// assign it to a sample".
pub fn aside_reason(excluded: &ReadsExcluded) -> String {
    let reason = excluded.reason.trim().trim_end_matches('.');
    let mut chars = reason.chars();
    match chars.next() {
        Some(first) => format!(" · {}{}", first.to_lowercase(), chars.as_str()),
        None => String::new(),
    }
}

/// The checks above Your reads' table.
pub fn pairs_check(samples: &[ReadsSample]) -> &'static str {
    match layout_of(samples.iter().filter(|s| s.included)) {
        ReadsLayout::SingleEnd => "Every sample has one file: single-end reads.",
        ReadsLayout::PairedEnd => "Every sample has a read 1 and a read 2.",
        ReadsLayout::Mixed => {
            "Some samples have a read 1 and a read 2, and some one file: single-end reads."
        }
        ReadsLayout::Empty => "Tick at least one sample to count.",
    }
}

pub fn sheet_names_all(n: usize) -> String {
    format!("The sample sheet names all {n} samples.")
}

pub fn sheet_guesses(sheet: &str, guesses: usize) -> String {
    format!(
        "{sheet} names {} a little differently. Confirm the {guesses} {} below.",
        if guesses == 1 {
            "a sample"
        } else {
            "some samples"
        },
        if guesses == 1 { "guess" } else { "guesses" }
    )
}

pub fn confirm_guesses_footer(guesses: usize) -> String {
    format!(
        "Confirm the sample sheet’s {guesses} {} to continue.",
        if guesses == 1 { "guess" } else { "guesses" }
    )
}

/// "Matched all 12 samples by name. Its genotype column goes to Your
/// samples." or "Matched 6 of 12 by name; 6 are guesses."
pub fn sheet_card(matched: usize, guesses: usize, total: usize, columns: &[String]) -> String {
    if guesses > 0 {
        return format!(
            "Matched {matched} of {total} by name; {guesses} {}.",
            if guesses == 1 {
                "is a guess"
            } else {
                "are guesses"
            }
        );
    }
    let columns = match columns {
        [] => String::new(),
        [one] => format!(" Its {one} column goes to Your samples."),
        many => format!(
            " Its {} columns go to Your samples.",
            crate::quick::guided::listed(many)
        ),
    };
    if matched == total {
        format!("Matched all {total} samples by name.{columns}")
    } else {
        format!("Matched {matched} of {total} samples by name.{columns}")
    }
}

// ---- Count the reads: before ----------------------------------------------

/// How long, said before anything runs: "about a minute", "about 20
/// minutes", "about an hour", "about 3 hours".
pub fn about(seconds: u64) -> String {
    if seconds < 90 {
        "about a minute".into()
    } else if seconds < 55 * 60 {
        format!("about {} minutes", (seconds + 30) / 60)
    } else if seconds < 90 * 60 {
        "about an hour".into()
    } else {
        format!("about {} hours", (seconds + 1800) / 3600)
    }
}

/// The device's memory, in the GB macOS and Linux show for it.
pub fn memory(bytes: u64) -> String {
    format!("{} GB", (bytes as f64 / (1u64 << 30) as f64).round() as u64)
}

/// A threshold the background program keeps in thousands (16e9, 32e9).
pub fn threshold(bytes: u64) -> String {
    format!("{} GB", (bytes as f64 / 1e9).round() as u64)
}

/// The device's name in a sentence: "This Mac", "lab-server".
pub struct Device<'a> {
    pub label: &'a str,
    /// The device is this Mac (an Apple-silicon Mac); else a Linux server.
    pub mac: bool,
}

impl Device<'_> {
    /// "this Mac" inside a sentence, a server's own name.
    pub fn inside(&self) -> String {
        if self.mac {
            "this Mac".into()
        } else {
            self.label.into()
        }
    }
}

/// What will happen, before the review: up to three lines, with their icons.
pub fn will_happen(
    device: &Device,
    plan: &ReadsPlan,
    samples: usize,
) -> Vec<(&'static str, String)> {
    let mut lines = Vec::new();
    let cores = format!("{} of its {} cores", plan.cores_to_use, plan.device_cores);
    if device.mac {
        lines.push((
            "device.mac",
            format!(
                "On this Mac, with {cores}. Keep it plugged in: on battery, closing the lid pauses counting until the Mac wakes."
            ),
        ));
    } else {
        lines.push((
            "device.linux",
            format!(
                "On {}, at low priority, with {cores}. You can close Sandhill or this Mac: counting goes on.",
                device.label
            ),
        ));
    }
    let tools = plan.tools.state != ReadsToolsState::Ready;
    let reference = !plan.reference.ready;
    let phrase = reference_phrase(&plan.reference.reference);
    let first = match (tools, reference) {
        (true, true) => Some(format!("the tools (sandhill-rnaseq) and {phrase}")),
        (true, false) => Some("the tools (sandhill-rnaseq)".to_string()),
        (false, true) => Some(phrase),
        (false, false) => None,
    };
    if let Some(first) = first {
        lines.push((
            "doc.download",
            format!(
                "First, once on {}: {first}, asked before anything installs or downloads.",
                device.inside()
            ),
        ));
    }
    if let Some(seconds) = plan.estimated_seconds {
        lines.push((
            "history",
            format!(
                "Then each sample in turn: {} for the {samples}{}.",
                about(seconds),
                if reference {
                    ", the index included"
                } else {
                    ""
                }
            ),
        ));
    }
    lines
}

// ---- The review -----------------------------------------------------------

/// A review line: met, or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub ok: bool,
    pub text: String,
}

fn check(ok: bool, text: impl Into<String>) -> Check {
    Check {
        ok,
        text: text.into(),
    }
}

/// Everything is there already: Count, not Set Up and Count.
pub fn all_ready(plan: &ReadsPlan) -> bool {
    plan.tools.state == ReadsToolsState::Ready
        && plan.reference.ready
        && plan.barcode_lists.iter().all(|list| list.ready)
}

/// "Count 12 samples on lab-server, after setting up what counting needs."
pub fn review_head(device: &Device, plan: &ReadsPlan, samples: usize) -> String {
    format!(
        "Count {samples} {} on {}{}",
        if plan.reference.reference.index == ReadsIndex::SingleCell {
            if samples == 1 { "library" } else { "libraries" }
        } else if samples == 1 {
            "sample"
        } else {
            "samples"
        },
        device.inside(),
        if all_ready(plan) {
            "."
        } else {
            ", after setting up what counting needs."
        }
    )
}

/// The device's lines: system and cores, memory, disk.
pub fn device_checks(device: &Device, plan: &ReadsPlan) -> Vec<Check> {
    let mut lines = Vec::new();
    let enough_cores = plan.device_cores >= plan.minimum_cores;
    lines.push(check(
        enough_cores,
        if device.mac {
            format!(
                "Apple silicon, {} cores: uses {}.",
                plan.device_cores, plan.cores_to_use
            )
        } else {
            format!(
                "Intel/AMD Linux, {} cores: uses {}, at low priority.",
                plan.device_cores, plan.cores_to_use
            )
        },
    ));
    lines.push(match plan.memory_bytes {
        None => check(false, "Memory couldn’t be checked."),
        Some(bytes) if bytes < plan.minimum_memory_bytes => {
            check(false, format!("{} of memory.", memory(bytes)))
        }
        Some(bytes) if plan.reference.reference.index == ReadsIndex::Full => check(
            true,
            format!(
                "{} of memory: building the full index needs about {}.",
                memory(bytes),
                threshold(plan.full_index_memory_bytes)
            ),
        ),
        Some(bytes) if plan.reference.reference.index == ReadsIndex::SingleCell => check(
            true,
            format!(
                "{} of memory. {} needs at least {}.",
                memory(bytes),
                if plan.reference.ready {
                    "Counting single-cell reads"
                } else {
                    "Building the single-cell index"
                },
                threshold(plan.minimum_memory_bytes)
            ),
        ),
        Some(bytes) => check(
            true,
            format!("{} of memory: enough for the smaller index.", memory(bytes)),
        ),
    });
    let several = plan.space.iter().filter(|s| s.needed_bytes > 0).count() > 1;
    for disk in &plan.space {
        if disk.needed_bytes == 0 && !holds(disk, ANALYSIS) {
            continue;
        }
        lines.push(check(disk.enough, disk_line(disk, several, plan)));
    }
    lines
}

/// The background program's names for what a disk holds.
const ANALYSIS: &str = "Analysis and trimmed reads";
const TOOLS: &str = "Read-counting tools";
const REFERENCE: &str = "GENCODE reference";

fn holds(disk: &ReadsSpace, purpose: &str) -> bool {
    disk.purposes.iter().any(|p| {
        p == purpose
            || matches!(
                (purpose, p.as_str()),
                (ANALYSIS, "Analysis and mapping files")
                    | (TOOLS, "Single-cell read-counting tools")
                    | (
                        REFERENCE,
                        "Single-cell index and GENCODE reference"
                            | "Ensembl reference"
                            | "Single-cell index and Ensembl reference"
                            | "Reference files"
                            | "Single-cell index and reference files"
                    )
            )
    })
}

/// "2.1 TB free on /data, where the analysis is: counting needs about 7
/// GB." or "412 GB free on /: counting needs about 27 GB, the reference
/// included."
pub fn disk_line(disk: &ReadsSpace, several: bool, plan: &ReadsPlan) -> String {
    let free = decimal_size(disk.free_bytes);
    let needed = decimal_size(disk.needed_bytes);
    let reference = holds(disk, REFERENCE) && !plan.reference.ready;
    let what = if holds(disk, ANALYSIS) {
        format!(
            "counting needs about {needed}{}",
            if reference {
                ", the reference included"
            } else {
                ""
            }
        )
    } else if holds(disk, REFERENCE) {
        format!("the reference needs about {needed}")
    } else if holds(disk, TOOLS) {
        format!("the tools need about {needed}")
    } else {
        format!("this needs about {needed}")
    };
    let place = if several && holds(disk, ANALYSIS) {
        format!("{}, where the analysis is", disk.path)
    } else {
        disk.path.clone()
    };
    format!("{free} free on {place}: {what}.")
}

/// The tools' line: ready with their versions, or what is made where.
pub fn tools_line(plan: &ReadsPlan) -> String {
    if plan.tools.is_single_cell() {
        let versions = plan
            .tools
            .packages
            .iter()
            .filter_map(|pin| Some(format!("{} {}", pin.name, pin.version.as_deref()?)))
            .collect::<Vec<_>>()
            .join(", ");
        return if plan.tools.state == ReadsToolsState::Ready {
            format!("Single-cell add-on ready · {versions}")
        } else {
            format!(
                "Add simpleaf to sandhill-rnaseq for single-cell reads. About {} once installed.",
                decimal_size(plan.tools.installed_bytes)
            )
        };
    }
    // As drawn: Salmon, fastp, MultiQC.
    let versions: Vec<String> = ["Salmon", "fastp", "MultiQC"]
        .iter()
        .filter_map(|name| plan.tools.packages.iter().find(|p| p.name == *name))
        .filter_map(|p| Some(format!("{} {}", p.name, p.version.as_deref()?)))
        .collect();
    match plan.tools.state {
        ReadsToolsState::Ready => format!("sandhill-rnaseq: ready ({}).", list_and(&versions)),
        ReadsToolsState::NeedsRepair => format!(
            "sandhill-rnaseq differs from Sandhill’s tested list, so Sandhill makes it again in ~/.sandhill/environment; about {} once installed:",
            decimal_size(plan.tools.installed_bytes)
        ),
        _ => format!(
            "sandhill-rnaseq, made by Sandhill’s micromamba in ~/.sandhill/environment; about {} once installed:",
            decimal_size(plan.tools.installed_bytes)
        ),
    }
}

/// tximport, which comes with the tools: "tximport 1.38.2, in
/// sandhill-rnaseq’s R: ready."
pub fn tximport_line(plan: &ReadsPlan) -> Option<String> {
    let tx = plan.tools.packages.iter().find(|p| p.name == "tximport")?;
    let version = tx.version.as_deref()?;
    Some(if plan.tools.state == ReadsToolsState::Ready {
        format!("tximport {version}, in sandhill-rnaseq’s own R: ready.")
    } else {
        format!(
            "tximport {version}, in sandhill-rnaseq’s own R; your R and its packages stay as they are."
        )
    })
}

fn list_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{}, {last}", rest.join(", ")),
    }
}

/// "Human, GENCODE 50 (GRCh38.p14)", "Zebrafish, Ensembl 116 (GRCz11)",
/// "Tiny reference · Your files".
pub fn reference_title(reference: &ReadsReferenceUsed) -> String {
    if matches!(reference.origin, ReadsReferenceOrigin::Files { .. }) {
        return format!("{} · Your files", reference_name(reference));
    }
    format!(
        "{}, {} ({})",
        reference_name(reference),
        release_name(reference),
        reference.genome
    )
}

/// The reference's lines in the review.
pub fn reference_lines(plan: &ReadsPlan, built_on: Option<&str>) -> Vec<String> {
    let r = &plan.reference;
    let used = &r.reference;
    if r.ready {
        return vec![format!(
            "{}: ready{} ({}), in {}.",
            reference_label(used),
            built_on.map(|d| format!(", built {d}")).unwrap_or_default(),
            index_words(used.index),
            parent_folder(&used.folder)
        )];
    }
    if used.index == ReadsIndex::SingleCell {
        let source = if matches!(used.origin, ReadsReferenceOrigin::Files { .. }) {
            if r.copy_bytes == 0 {
                format!("{} · Genome and annotation copied.", reference_title(used))
            } else {
                format!(
                    "{} · {} to copy into the reference folder.",
                    reference_title(used),
                    decimal_size(r.copy_bytes)
                )
            }
        } else if !used.origin.is_gencode() && r.download_bytes == 0 {
            format!("{} · Genome and annotation checked.", reference_title(used))
        } else {
            format!(
                "{} · Genome and annotation from {}, {} to download.",
                reference_title(used),
                used.origin.provider(),
                decimal_size(r.download_bytes)
            )
        };
        return vec![
            source,
            format!(
                "The single-cell index includes exons and introns. It is built once on this device in {}.",
                about(r.build_seconds)
            ),
        ];
    }
    let mut lines = vec![match &used.origin {
        ReadsReferenceOrigin::Gencode => format!(
            "{}: the genome, the transcripts and the annotation, {} from GENCODE (ftp.ebi.ac.uk), checked against GENCODE’s checksums.",
            reference_title(used),
            decimal_size(r.download_bytes)
        ),
        ReadsReferenceOrigin::Ensembl { .. } => format!(
            "{}: {}, {} from Ensembl (ftp.ensembl.org), checked against Sandhill’s pinned checksums.",
            reference_title(used),
            parts_named(&r.files),
            decimal_size(r.download_bytes)
        ),
        ReadsReferenceOrigin::Files { .. } => format!(
            "{}: Sandhill copies {}, {}, into its reference folder and checks them.",
            reference_title(used),
            parts_named(&r.files),
            decimal_size(r.copy_bytes)
        ),
    }];
    if matches!(used.origin, ReadsReferenceOrigin::Files { .. }) && !r.note.is_empty() {
        lines.push(r.note.clone());
    }
    let build = about(r.build_seconds);
    lines.push(match used.index {
        ReadsIndex::Full => format!(
            "The full index (the whole genome as decoy): about {}, built once in {build}.",
            decimal_size(r.build_bytes)
        ),
        ReadsIndex::Small => format!(
            "The smaller index (transcripts only): about {}, built once in {build}.",
            decimal_size(r.build_bytes)
        ),
        ReadsIndex::SingleCell => unreachable!("single-cell reference is handled above"),
    });
    lines
}

/// The parts a reference's files hold, in a sentence: "the genome, the
/// transcripts and the annotation", "the transcripts and the annotation".
fn parts_named(files: &[sandhill_proto::ReadsReferenceFile]) -> String {
    use sandhill_proto::ReadsReferenceRole as Role;
    let has = |role| files.iter().any(|f| f.role == Some(role));
    let mut parts = Vec::new();
    if has(Role::Genome) {
        parts.push("the genome".to_string());
    }
    if has(Role::Transcripts) {
        parts.push("the transcripts".to_string());
    }
    if has(Role::Annotation) {
        parts.push("the annotation".to_string());
    }
    match parts.as_slice() {
        [] => "the reference's files".into(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// "full index" or "smaller index", as the reference line says it.
pub fn index_words(index: ReadsIndex) -> &'static str {
    match index {
        ReadsIndex::Full => "full index",
        ReadsIndex::Small => "smaller index",
        ReadsIndex::SingleCell => "single-cell index",
    }
}

/// The plan's one line when a device has less than the full index needs.
pub fn small_index_line(device: &Device, plan: &ReadsPlan) -> Option<String> {
    let bytes = plan.memory_bytes?;
    // Only when memory chose it: your own transcripts-only reference, or
    // the smaller index asked for after a failure, have other reasons.
    (plan.reference.reference.index == ReadsIndex::Small
        && bytes >= plan.minimum_memory_bytes
        && bytes < plan.full_index_memory_bytes)
        .then(|| {
            format!(
                "{} has {}, so Sandhill uses the smaller index. A few genes with close look-alikes can get slightly more reads.",
                device.label,
                memory(bytes)
            )
        })
}

/// The reference folder, the release folder's parent.
pub fn parent_folder(folder: &str) -> String {
    match folder.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".into(),
        Some((parent, _)) => match parent.rsplit_once('/') {
            Some((root, _)) if !root.is_empty() => root.into(),
            _ => parent.into(),
        },
    }
}

/// The disk where the reference goes, for its folder's line.
pub fn reference_disk(plan: &ReadsPlan) -> Option<&ReadsSpace> {
    plan.space.iter().find(|d| holds(d, REFERENCE))
}

/// "About 1.6 GB to download · 412 GB free · about 3 hours, the index
/// included".
pub fn in_all(plan: &ReadsPlan) -> String {
    let mut parts = Vec::new();
    parts.push(if plan.download_bytes == 0 {
        "Nothing to download".to_string()
    } else {
        format!("About {} to download", decimal_size(plan.download_bytes))
    });
    if let Some(disk) = plan.space.iter().find(|d| holds(d, ANALYSIS)) {
        parts.push(format!("{} free", decimal_size(disk.free_bytes)));
    }
    if let Some(seconds) = plan.estimated_seconds {
        parts.push(format!(
            "{}{}",
            about(seconds),
            if plan.reference.ready {
                ""
            } else {
                ", the index included"
            }
        ));
    }
    parts.join(" · ")
}

/// The plan's line for a Mac: about how long, and keep it plugged in.
pub fn mac_line(plan: &ReadsPlan) -> Option<String> {
    plan.estimated_seconds.map(|seconds| {
        format!(
            "This will take {} on this Mac. Keep it plugged in.",
            about(seconds)
        )
    })
}

/// Why the review can't start, in numbers, and the ways on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub text: String,
    pub way: Way,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Use a Server… (and Cancel).
    Server,
    /// Free Up Space and Use a Server….
    Space,
    /// Change… the reference folder.
    Folder,
    /// Nothing but Cancel: the background program's own reason.
    None,
}

/// The refusals, worked out from the plan's numbers, then the background
/// program's other problems word for word.
pub fn refusals(device: &Device, plan: &ReadsPlan, default_folder: bool) -> Vec<Refusal> {
    if plan.review.is_some() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let organism = plan.reference.reference.organism.name();
    let mut handled_memory = false;
    if let Some(bytes) = plan.memory_bytes
        && bytes < plan.minimum_memory_bytes
    {
        handled_memory = true;
        let task = match plan.reference.reference.index {
            ReadsIndex::SingleCell if !plan.reference.ready => {
                "building the single-cell index".to_owned()
            }
            ReadsIndex::SingleCell => "counting single-cell reads".to_owned(),
            _ => format!("counting {organism} reads"),
        };
        out.push(Refusal {
            text: format!(
                "{} has {} of memory; {task} needs {}.",
                device.label,
                memory(bytes),
                threshold(plan.minimum_memory_bytes)
            ),
            way: Way::Server,
        });
    }
    let mut handled_disks = Vec::new();
    for disk in plan.space.iter().filter(|d| !d.enough) {
        handled_disks.push(disk.path.clone());
        if holds(disk, ANALYSIS) {
            out.push(Refusal {
                text: format!(
                    "{} has {} free; counting needs about {}, and Sandhill keeps {} free.",
                    device.label,
                    decimal_size(disk.free_bytes),
                    decimal_size(disk.needed_bytes),
                    decimal_size(disk.reserve_bytes)
                ),
                way: Way::Space,
            });
        } else if holds(disk, REFERENCE) {
            let place = if default_folder {
                format!("{}’s home folder", device.label)
            } else {
                format!(
                    "{} on {}",
                    parent_folder(&plan.reference.reference.folder),
                    device.label
                )
            };
            out.push(Refusal {
                text: format!(
                    "The reference doesn’t fit in {place}. Change… picks a disk with more room, and {} remembers it.",
                    device.label
                ),
                way: Way::Folder,
            });
        } else {
            out.push(Refusal {
                text: format!(
                    "{} has {} free; the tools need about {}, and Sandhill keeps {} free.",
                    device.label,
                    decimal_size(disk.free_bytes),
                    decimal_size(disk.needed_bytes),
                    decimal_size(disk.reserve_bytes)
                ),
                way: Way::Space,
            });
        }
    }
    for problem in &plan.problems {
        let memory_problem = problem.contains("of memory") || problem.starts_with("Memory couldn");
        let disk_problem = problem.starts_with("The disk at ");
        if (memory_problem && handled_memory) || (disk_problem && !handled_disks.is_empty()) {
            continue;
        }
        let way = if problem.contains("reference folder") {
            Way::Folder
        } else if memory_problem || problem.contains("cores") || problem.contains("Apple-silicon") {
            Way::Server
        } else {
            Way::None
        };
        out.push(Refusal {
            text: problem.clone(),
            way,
        });
    }
    out
}

// ---- Count the reads: while it runs ---------------------------------------

/// The sample counted now, and its place in the list: "5 of 12".
pub fn current(state: &ReadsRunState) -> Option<(usize, &ReadsSampleProgress)> {
    state
        .samples
        .iter()
        .enumerate()
        .find(|(_, s)| {
            matches!(
                s.stage,
                ReadsSampleStage::Trimming
                    | ReadsSampleStage::Counting
                    | ReadsSampleStage::FindingCells
            )
        })
        .map(|(ix, s)| (ix + 1, s))
}

fn stage_word(stage: ReadsSampleStage) -> &'static str {
    match stage {
        ReadsSampleStage::Waiting => "waiting",
        ReadsSampleStage::Trimming => "trimming",
        ReadsSampleStage::Counting => "counting",
        ReadsSampleStage::FindingCells => "finding cells",
        ReadsSampleStage::Done => "done",
        ReadsSampleStage::Failed => "failed",
    }
}

/// A sample row's state, capitalised: "Waiting", "Trimming", "Done".
pub fn row_state(stage: ReadsSampleStage) -> String {
    let word = stage_word(stage);
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// The stage counts as running: the job is at work.
pub fn running(stage: ReadsStage) -> bool {
    !matches!(
        stage,
        ReadsStage::NotStarted | ReadsStage::Done | ReadsStage::Stopped | ReadsStage::Failed
    )
}

/// The step's line in the rail while it runs or after it stopped; None
/// before it starts and once it is done.
pub fn rail_line(state: &ReadsRunState) -> Option<String> {
    let n = state.samples.len();
    Some(match state.stage {
        ReadsStage::NotStarted => return None,
        ReadsStage::InstallingTools | ReadsStage::WaitingForReference => "Setting up".into(),
        ReadsStage::DownloadingReference => "Downloading the reference".into(),
        ReadsStage::BuildingIndex => "Building the index".into(),
        ReadsStage::CountingSamples if super::check::checking(state) => "Checking the reads".into(),
        ReadsStage::Stopped | ReadsStage::Failed if super::check::paused(state) => {
            "Stopped after the quick check".into()
        }
        ReadsStage::CountingSamples => match current(state) {
            Some((at, sample)) => format!("Sample {at} of {n} · {}", stage_word(sample.stage)),
            None => format!("Sample {} of {n}", (state.completed_samples + 1).min(n)),
        },
        ReadsStage::AddingUpCounts => "Adding up the genes".into(),
        ReadsStage::MakingReport => "Making the MultiQC report".into(),
        ReadsStage::Stopped | ReadsStage::Failed if state.counts.is_none() => {
            format!("Stopped: {} of {n} done", state.completed_samples)
        }
        ReadsStage::Stopped | ReadsStage::Failed | ReadsStage::Done => return None,
    })
}

/// The quick count has started at least once.
pub fn started_state(state: &ReadsRunState) -> bool {
    state.stage != ReadsStage::NotStarted || state.started_at.is_some()
}

/// The rail's line when the full pipeline's counts are in use and the
/// quick count runs beside them: "Full pipeline in use · quick count:
/// sample 5 of 12 · counting".
pub fn rail_beside(state: &ReadsRunState) -> Option<String> {
    let line = rail_line(state)?;
    let mut chars = line.chars();
    let first = chars.next()?;
    Some(format!(
        "Full pipeline in use · quick count: {}{}",
        first.to_lowercase(),
        chars.as_str()
    ))
}

/// The top line: what runs now, in the settled time format.
pub fn top_line(state: &ReadsRunState, device: &Device, organism: ReadsOrganism) -> String {
    let n = state.samples.len();
    let so_far = format!("{} so far", duration(state.elapsed_seconds as i64 * 1000));
    match state.stage {
        ReadsStage::NotStarted | ReadsStage::WaitingForReference => "Setting up".into(),
        ReadsStage::InstallingTools => "Setting up: making sandhill-rnaseq".into(),
        ReadsStage::DownloadingReference => match &state.transfer {
            Some(t) => format!(
                "Downloading the {} reference: {} of {}",
                organism.name(),
                decimal_size(t.bytes),
                decimal_size(t.total_bytes)
            ),
            None => format!("Downloading the {} reference", organism.name()),
        },
        ReadsStage::BuildingIndex => format!(
            "Building the index (once on {}) · {so_far}",
            if device.mac {
                "this Mac"
            } else {
                "this server"
            }
        ),
        ReadsStage::CountingSamples if super::check::checking(state) => {
            super::check::checking_line(state)
        }
        ReadsStage::CountingSamples => {
            let mut line = match current(state) {
                Some((at, sample)) => {
                    format!("Sample {at} of {n} · {}", stage_word(sample.stage))
                }
                None => format!("Sample {} of {n}", (state.completed_samples + 1).min(n)),
            };
            line.push_str(&format!(" · {so_far}"));
            if let Some(left) = state.estimated_remaining_seconds {
                line.push_str(&format!(" · about {} left", duration(left as i64 * 1000)));
            }
            line
        }
        ReadsStage::AddingUpCounts => {
            format!("Adding the transcripts up to genes · {so_far}")
        }
        ReadsStage::MakingReport => format!("Making the MultiQC report · {so_far}"),
        ReadsStage::Done => format!("Counted {} of {n} samples.", state.completed_samples),
        ReadsStage::Stopped | ReadsStage::Failed => stopped_line(state),
    }
}

/// The footer's line while the count runs.
pub fn footer_running(state: &ReadsRunState, organism: ReadsOrganism) -> String {
    match state.stage {
        ReadsStage::NotStarted | ReadsStage::WaitingForReference => "Setting up".into(),
        ReadsStage::InstallingTools => "Setting up: making sandhill-rnaseq".into(),
        ReadsStage::DownloadingReference => match &state.transfer {
            Some(t) => format!(
                "Downloading the {} reference: {} of {}",
                organism.name(),
                decimal_size(t.bytes),
                decimal_size(t.total_bytes)
            ),
            None => format!("Downloading the {} reference", organism.name()),
        },
        ReadsStage::BuildingIndex => "Building the index".into(),
        ReadsStage::CountingSamples if super::check::checking(state) => {
            super::check::checking_line(state)
        }
        // Which sample is said over the page's bar and in the step list;
        // the footer says what runs and for how long (Q1335).
        ReadsStage::CountingSamples => format!(
            "Counting the reads · {} so far",
            duration(state.elapsed_seconds as i64 * 1000)
        ),
        ReadsStage::AddingUpCounts => {
            "Counting the reads: adding the transcripts up to genes".into()
        }
        ReadsStage::MakingReport => "Counting the reads: making the MultiQC report".into(),
        _ => String::new(),
    }
}

/// "Stopped. 4 of 12 samples are done."
pub fn stopped_line(state: &ReadsRunState) -> String {
    format!(
        "Stopped. {} of {} samples are done.",
        state.completed_samples,
        state.samples.len()
    )
}

/// "Counting stopped: 4 of 12 samples are done."
pub fn stopped_footer(state: &ReadsRunState) -> String {
    format!(
        "Counting stopped: {} of {} samples are done.",
        state.completed_samples,
        state.samples.len()
    )
}

/// The line under Stopped: the person's Stop, with the sample that was
/// counting when known; else the background program's reason.
pub fn stopped_detail(
    state: &ReadsRunState,
    by_you: bool,
    in_progress: Option<&str>,
) -> Option<String> {
    let k = state.completed_samples;
    let kept = format!(
        "The {k} finished {} kept",
        if k == 1 { "sample is" } else { "samples are" }
    );
    if by_you {
        return Some(match in_progress {
            Some(sample) => format!(
                "You stopped counting. {kept}; {sample} is counted again when you continue."
            ),
            None => {
                format!("You stopped counting. {kept}; the rest are counted when you continue.")
            }
        });
    }
    state.message.clone()
}

/// Stop's question in the footer's row: "Stop counting?" and its line.
pub fn stop_question(state: &ReadsRunState) -> (&'static str, String) {
    let k = state.completed_samples;
    let kept = format!(
        "The {k} finished {} kept",
        if k == 1 { "sample is" } else { "samples are" }
    );
    let line = match current(state) {
        Some((_, sample)) if state.stage == ReadsStage::CountingSamples => {
            format!("{kept}; {} is thrown away.", sample.name)
        }
        _ if state.stage == ReadsStage::CountingSamples && k > 0 => format!("{kept}."),
        _ => "Nothing is counted yet; what was set up is kept.".into(),
    };
    ("Stop counting?", line)
}

/// "Continued: the 4 samples counted before were skipped."
pub fn continued_line(before: usize) -> Option<String> {
    (before > 0).then(|| {
        format!(
            "Continued: the {before} {} counted before {} skipped.",
            if before == 1 { "sample" } else { "samples" },
            if before == 1 { "was" } else { "were" }
        )
    })
}

/// The reference's line while counting: "Human reference GENCODE 50:
/// ready, built today (full index)."
pub fn reference_ready(
    reference: &ReadsReferenceUsed,
    built_on: Option<&str>,
    today: &str,
) -> String {
    let built = match built_on {
        Some(day) if day == today => ", built today".to_string(),
        Some(day) => format!(", built {day}"),
        None => String::new(),
    };
    format!(
        "{}: ready{built} ({}).",
        reference_label(reference),
        index_words(reference.index)
    )
}

// ---- Rows and results -------------------------------------------------------

/// A read count in a row: "31.2 M" from a million up, else "1,987".
pub fn reads_cell(reads: u64) -> String {
    if reads >= 1_000_000 {
        format!("{:.1} M", reads as f64 / 1e6)
    } else {
        crate::quick::guided::count(reads)
    }
}

pub fn percent(value: f64) -> String {
    format!("{:.0}%", value)
}

/// Salmon's library type in plain words: "paired-end, stranded
/// (reverse)".
pub fn library_words(code: &str) -> String {
    let code = code.trim();
    let paired = code.starts_with('I') || code.starts_with('O') || code.starts_with('M');
    let layout = if paired { "paired-end" } else { "single-end" };
    let strand = if code.ends_with("SR") || code == "SR" {
        "stranded (reverse)"
    } else if code.ends_with("SF") || code == "SF" {
        "stranded (forward)"
    } else if code.ends_with('U') {
        "unstranded"
    } else {
        return format!("{layout}, library type {code}");
    };
    format!("{layout}, {strand}")
}

/// The library types' line when every counted sample agrees, else the
/// samples that differ.
pub fn library_line(samples: &[ReadsSampleProgress]) -> Option<(bool, String)> {
    let types: Vec<String> = samples
        .iter()
        .filter(|s| s.stage == ReadsSampleStage::Done)
        .filter_map(|s| s.library_type.as_deref().map(library_words))
        .collect();
    let first = types.first()?;
    if types.iter().all(|t| t == first) {
        Some((
            true,
            format!("Library type: {first}, the same in every sample."),
        ))
    } else {
        let mut seen: Vec<&String> = Vec::new();
        for t in &types {
            if !seen.contains(&t) {
                seen.push(t);
            }
        }
        let listed: Vec<String> = seen.iter().map(|s| s.to_string()).collect();
        Some((
            false,
            format!(
                "Library types differ between samples: {}.",
                listed.join("; ")
            ),
        ))
    }
}

/// "Counted 12 of 12 samples in 2h 41m: 28.1 to 34.2 million read pairs
/// each, 85% to 94% of them counted."
pub fn done_sentence(state: &ReadsRunState) -> String {
    let n = state.samples.len();
    let done: Vec<&ReadsSampleProgress> = state
        .samples
        .iter()
        .filter(|s| s.stage == ReadsSampleStage::Done)
        .collect();
    let k = done.len();
    let took = duration(state.elapsed_seconds as i64 * 1000);
    let failed: Vec<&str> = state
        .samples
        .iter()
        .filter(|s| s.stage == ReadsSampleStage::Failed)
        .map(|s| s.name.as_str())
        .collect();
    if k < n {
        let mut line = format!("Counted {k} of {n} samples in {took}.");
        if !failed.is_empty() {
            let names = crate::quick::guided::listed(
                &failed.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            );
            match super::failures::short_reason(state).filter(|_| failed.len() == 1) {
                Some(why) => line.push_str(&format!(" {names} failed: {why}.")),
                None => line.push_str(&format!(" {names} failed.")),
            }
        }
        return line;
    }
    let reads: Vec<u64> = done.iter().filter_map(|s| s.reads).collect();
    let shares: Vec<f64> = done.iter().filter_map(|s| s.percent_counted).collect();
    // An experiment's analysis made from a run counted nothing itself: it
    // says where its samples were counted, not a time of its own.
    let mut line = match &state.counted_in {
        Some(run) => format!("Counted in {run}"),
        None => format!("Counted {k} of {n} samples in {took}"),
    };
    if let (Some(lo), Some(hi)) = (reads.iter().min(), reads.iter().max()) {
        let unit = if done.iter().all(|s| {
            s.library_type
                .as_deref()
                .is_none_or(|c| library_words(c).starts_with("paired"))
        }) {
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
        let lo = shares.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = shares.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        // Made from the full pipeline's counts: its share is STAR's.
        let what = if super::experiments::from_pipeline(Some(state)) {
            "aligned to one place"
        } else {
            "counted"
        };
        if lo.is_finite() && hi.is_finite() {
            if (lo.round() - hi.round()).abs() < 0.5 {
                line.push_str(&format!(", {} of them {what}", percent(lo)));
            } else {
                line.push_str(&format!(
                    ", {} to {} of them {what}",
                    percent(lo),
                    percent(hi)
                ));
            }
        }
    }
    line.push('.');
    line
}

/// The footer's line when some samples failed: "11 of 12 samples counted:
/// KO_2 failed."
pub fn partial_footer(state: &ReadsRunState) -> String {
    let failed: Vec<String> = state
        .samples
        .iter()
        .filter(|s| s.stage == ReadsSampleStage::Failed)
        .map(|s| s.name.clone())
        .collect();
    let mut line = format!(
        "{} of {} samples counted",
        state.completed_samples,
        state.samples.len()
    );
    if !failed.is_empty() {
        line.push_str(&format!(
            ": {} failed",
            crate::quick::guided::listed(&failed)
        ));
    }
    line.push('.');
    line
}

#[cfg(test)]
pub(crate) mod tests;

pub(in crate::quick::guided) fn top_line_cells(
    state: &ReadsRunState,
    device: &Device,
    organism: ReadsOrganism,
) -> String {
    let elapsed = duration(state.elapsed_seconds as i64 * 1000);
    let total = state.samples.len();
    match state.stage {
        ReadsStage::InstallingTools => "Setting up the single-cell add-on".into(),
        ReadsStage::BuildingIndex => format!(
            "Building the single-cell index (once on {}) · {elapsed} so far",
            device.inside()
        ),
        ReadsStage::DownloadingReference => {
            if let Some(transfer) = &state.transfer
                && let Some(kit) = sandhill_proto::ReadsKit::ALL
                    .into_iter()
                    .find(|kit| transfer.file.strip_suffix(".txt") == Some(kit.barcode_name()))
            {
                format!(
                    "Getting the barcode list for {} · {} of {}",
                    kit.barcode_label(),
                    decimal_size(transfer.bytes),
                    decimal_size(transfer.total_bytes)
                )
            } else if organism == ReadsOrganism::Other {
                state.transfer.as_ref().map_or_else(
                    || "Preparing the genome and annotation".into(),
                    |transfer| {
                        format!(
                            "Preparing the genome and annotation · {} of {}",
                            decimal_size(transfer.bytes),
                            decimal_size(transfer.total_bytes)
                        )
                    },
                )
            } else {
                top_line(state, device, organism)
            }
        }
        ReadsStage::CountingSamples
            if state.quick_check.stage == sandhill_proto::ReadsCheckStage::Checking =>
        {
            "Checking the reads".into()
        }
        ReadsStage::CountingSamples => {
            let (at, stage) = current(state).map_or(
                ((state.completed_samples + 1).min(total), "counting"),
                |(i, row)| (i, stage_word(row.stage)),
            );
            let mut line = format!("Library {at} of {total} · {stage} · {elapsed} so far");
            if let Some(left) = state.estimated_remaining_seconds {
                line.push_str(&format!(" · about {} left", duration(left as i64 * 1000)));
            }
            line
        }
        ReadsStage::MakingReport => "Making Read quality".into(),
        _ => top_line(state, device, organism),
    }
}

// ---- Your samples while the reads are counted ------------------------------

/// The footer of Your samples while its checks wait for the counts.
pub const SAMPLES_WAITING: &str = "Waiting for the counts.";

/// Your samples' line while the reads are counted: "Its checks on the
/// counts wait for the counts: Count the reads is on sample 5 of 12. You
/// can name the groups now."
pub fn samples_wait(state: Option<&ReadsRunState>) -> String {
    let at = state
        .filter(|s| s.stage == ReadsStage::CountingSamples && !super::check::checking(s))
        .and_then(|s| current(s).map(|(at, _)| (at, s.samples.len())));
    match at {
        Some((at, n)) => format!(
            "Its checks on the counts wait for the counts: Count the reads is on sample {at} of {n}. You can name the groups now."
        ),
        None => "Its checks on the counts wait for the counts. You can name the groups now.".into(),
    }
}

/// The Gene symbols card before the counts: "They come with the counts,
/// from GENCODE’s annotation: nothing to add."
pub fn symbols_wait(selection: &ReadsSelection) -> String {
    let whose = match &selection.reference {
        None => "GENCODE’s annotation",
        Some(sandhill_proto::ReadsReferenceInput::Ensembl { .. }) => "Ensembl’s annotation",
        Some(sandhill_proto::ReadsReferenceInput::Files { .. }) => "your annotation",
    };
    format!("They come with the counts, from {whose}: nothing to add.")
}

// ---- References other than GENCODE (FASTQ phase 3) -------------------------

/// The download's line with the reference named: "Downloading the
/// zebrafish reference: 20 MB of 55 MB"; a person's own files are copied.
pub fn downloading_line(state: &ReadsRunState, reference: &ReadsReferenceUsed) -> String {
    let what = match &reference.origin {
        ReadsReferenceOrigin::Files { .. } => "Copying your reference".to_string(),
        _ => format!("Downloading the {} reference", organism_of(reference)),
    };
    match &state.transfer {
        Some(t) => format!(
            "{what}: {} of {}",
            decimal_size(t.bytes),
            decimal_size(t.total_bytes)
        ),
        None => what,
    }
}

/// The line under the download: where from, where to, and how it's checked.
pub fn download_detail(reference: &ReadsReferenceUsed, folder: &str, device: &Device) -> String {
    let (from, checks) = source_words(reference);
    match &reference.origin {
        ReadsReferenceOrigin::Files { .. } => format!(
            "From your files into {folder} on {}, then checked.",
            device.inside()
        ),
        _ => format!(
            "From {from} into {folder} on {}, then checked against {checks}.",
            device.inside()
        ),
    }
}

/// "Then the zebrafish reference: the download, then its index."
pub fn reference_next(reference: &ReadsReferenceUsed) -> String {
    match &reference.origin {
        ReadsReferenceOrigin::Files { .. } => {
            "Then your reference: the copy, then its index.".into()
        }
        _ => format!(
            "Then the {} reference: the download, then its index.",
            organism_of(reference)
        ),
    }
}

/// "Zebrafish reference Ensembl 116: downloaded and checked."
pub fn reference_fetched(reference: &ReadsReferenceUsed) -> String {
    match &reference.origin {
        ReadsReferenceOrigin::Files { .. } => {
            format!("{}: copied and checked.", reference_label(reference))
        }
        _ => format!("{}: downloaded and checked.", reference_label(reference)),
    }
}

/// Count the reads' explanation for a reference other than human or
/// mouse: "…, Salmon counts them against the zebrafish transcripts, …".
pub fn count_explanation(
    reference: Option<&ReadsReferenceUsed>,
    organism: ReadsOrganism,
) -> String {
    let against = match (reference.map(|r| &r.origin), organism) {
        (Some(ReadsReferenceOrigin::Files { .. }), _) => "your reference’s transcripts".to_string(),
        (Some(ReadsReferenceOrigin::Ensembl { .. }), _) => format!(
            "the {} transcripts",
            organism_of(reference.expect("an Ensembl reference"))
        ),
        (_, ReadsOrganism::Other) => "the chosen reference’s transcripts".to_string(),
        (_, organism) => format!("the {} transcripts", organism.name()),
    };
    format!(
        "fastp trims each sample’s reads and measures them, Salmon counts them against {against}, and tximport in R adds the transcripts up to genes. Your FASTQ files are only read, never changed."
    )
}
