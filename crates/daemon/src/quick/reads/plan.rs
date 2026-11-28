//! Review the device, exact tools, reference and space before starting anything.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    DiskStats, GuidedAnalysis, ReadsIndex, ReadsOptions, ReadsPlan, ReadsSpace, ReadsToolsState,
};

use super::{reference, run, samples, tools};

const MIN_CORES: u32 = 4;
const MIN_MEMORY: u64 = 16_000_000_000;
const FULL_MEMORY: u64 = 32_000_000_000;
const RESERVE: u64 = 20_000_000_000;
const WORK_ROOM: u64 = 10_000_000_000;
/// Apple's 64 GB Mac took about 71 seconds to aggregate one full set of genes.
const SUMMING_SECONDS: u64 = 71;

fn choose_index(memory: Option<u64>) -> ReadsIndex {
    if memory.is_some_and(|bytes| bytes >= FULL_MEMORY) {
        ReadsIndex::Full
    } else {
        ReadsIndex::Small
    }
}

pub(crate) fn prepare(
    project: &Path,
    analysis: &GuidedAnalysis,
    record: &Path,
    options: ReadsOptions,
    smaller: bool,
) -> Result<ReadsPlan> {
    let reads = analysis
        .reads
        .as_ref()
        .context("This analysis doesn't start from FASTQ.")?;
    let samples = samples(project, analysis)?;
    let approved = run::approved_plan(project)?;
    if let Some(previous) = &approved {
        ensure!(
            options == ReadsOptions::default() || options == previous.options,
            "Keep the original settings when continuing the count."
        );
    }
    let options = approved
        .as_ref()
        .map_or(options, |previous| previous.options.clone());
    let cores = crate::system::cores();
    let memory = crate::system::memory().map(|memory| memory.total);
    let chosen_cores = options
        .cores
        .unwrap_or_else(|| cores.saturating_sub(2).clamp(4, 16));
    let scheduler = ["sbatch", "qsub", "bsub"]
        .into_iter()
        .find(|program| crate::agents::find(program).is_some())
        .map(str::to_owned);
    let environment = tools::environment()?;
    let tools = tools::plan(&environment);
    let counted = run::reference_fixed(project)?;
    let reference_root = if let Some(previous) = &approved
        && counted
    {
        reference::parts(&previous.reference.reference)?
            .0
            .parent()
            .context("The reference folder has moved.")?
            .to_path_buf()
    } else {
        reference::root(record)?
    };
    let index = if smaller {
        ensure!(
            !counted || approved.as_ref().is_some_and(|previous| previous.reference.reference.index == ReadsIndex::Small),
            "Keep the original index after a sample has finished."
        );
        ReadsIndex::Small
    } else {
        approved.as_ref().map_or_else(
            || choose_index(memory),
            |plan| plan.reference.reference.index,
        )
    };
    let reference = if counted {
        let pinned = approved
            .as_ref()
            .context("The original reference review is missing.")?;
        reference::refresh(
            pinned.reference.reference.clone(),
            pinned.reference.files.clone(),
        )
    } else {
        reference::plan_selection(
            &reference_root,
            &reads.selection,
            index,
            &super::tools::salmon_version(),
        )?
    };
    let index = reference.reference.index;
    let mut problems = Vec::new();
    if !super::tools::supported() {
        problems.push(
            "Read counting needs an Apple-silicon Mac or an Intel or AMD Linux device.".into(),
        );
    }
    if cores < MIN_CORES {
        problems.push(format!(
            "This device has {cores} cores. Counting reads needs at least {MIN_CORES}."
        ));
    }
    let needed_memory = if index == ReadsIndex::Full {
        FULL_MEMORY
    } else {
        MIN_MEMORY
    };
    if memory.is_none_or(|memory| memory < needed_memory) {
        let text = memory.map_or_else(
            || "Memory couldn't be checked.".into(),
            |bytes| format!("This device has {} of memory.", size(bytes)),
        );
        problems.push(format!(
            "{text} The {} index needs at least {} of memory.",
            index.name(),
            size(needed_memory)
        ));
    }
    if !(MIN_CORES..=cores).contains(&chosen_cores) {
        problems.push(format!("Choose between {MIN_CORES} and {cores} cores."));
    }
    if !reference::writable(&reference_root) {
        problems.push(format!(
            "Sandhill can't write to {}. Choose another reference folder.",
            reference_root.display()
        ));
    }
    if tools.state != ReadsToolsState::Ready && !super::tools::can_install(&environment) {
        problems.push("A different environment is using the sandhill-rnaseq folder.".into());
    }
    // A broken FASTQ goes through the per-sample checks. Other samples
    // can still count, and the job can name the missing file.
    let sizes = reads
        .selection
        .samples
        .iter()
        .filter(|sample| sample.included)
        .map(|sample| {
            sample
                .lanes
                .iter()
                .flat_map(|lane| lane.files())
                .map(|file| file.bytes)
                .sum::<u64>()
        })
        .collect::<Vec<_>>();
    let total_reads = sizes
        .iter()
        .fold(0_u64, |sum, bytes| sum.saturating_add(*bytes));
    let trims = if options.keep_trimmed {
        total_reads
    } else {
        sizes.into_iter().max().unwrap_or(0)
    };
    let tools_need = if tools.state == ReadsToolsState::Ready {
        0
    } else {
        tools
            .installed_bytes
            .saturating_mul(2)
            .saturating_add(tools.download_bytes)
    };
    let mut space = Disks::default();
    let results_reserve = space.add(
        project,
        "Analysis and trimmed reads",
        WORK_ROOM.saturating_add(trimmed_room(trims)),
    )?;
    space.add(&environment, "Read-counting tools", tools_need)?;
    space.add(
        &reference_root,
        reference::purpose(&reference.reference),
        reference
            .build_bytes
            .saturating_add(reference.download_bytes)
            .saturating_add(reference.copy_bytes),
    )?;
    let space = space.finish();
    problems.extend(space.iter().filter(|disk| !disk.enough).map(disk_problem));
    let script = run::script(
        &samples,
        analysis,
        &tools,
        &reference,
        chosen_cores,
        options.keep_trimmed,
        results_reserve,
    )?;
    let download_bytes = tools
        .download_bytes
        .saturating_add(reference.download_bytes);
    // The Mac measurement gives a starting point. Core counts and compressed
    // input size alone cannot predict throughput on another disk or CPU.
    let seconds_per_gb = if index == ReadsIndex::Full { 300 } else { 210 };
    let expression_seconds = total_reads
        .saturating_mul(seconds_per_gb)
        .div_ceil(1_000_000_000)
        .saturating_mul(16)
        .div_ceil(u64::from(chosen_cores.max(1)));
    let estimated_seconds = Some(
        reference
            .build_seconds
            .saturating_add(expression_seconds)
            .saturating_add(SUMMING_SECONDS),
    );
    Ok(ReadsPlan {
        review: None,
        options,
        device_cores: cores,
        memory_bytes: memory,
        minimum_cores: MIN_CORES,
        minimum_memory_bytes: MIN_MEMORY,
        full_index_memory_bytes: FULL_MEMORY,
        cores_to_use: chosen_cores,
        scheduler,
        tools,
        reference,
        space,
        download_bytes,
        estimated_seconds,
        problems,
        script,
    })
}

pub(super) fn trimmed_room(bytes: u64) -> u64 {
    bytes.saturating_mul(3).div_ceil(2)
}

pub(super) fn size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        let rounded = format!("{:.1}", bytes as f64 / 1e9);
        format!("{} GB", rounded.strip_suffix(".0").unwrap_or(&rounded))
    } else {
        format!("{:.0} MB", bytes as f64 / 1e6)
    }
}

pub(super) fn disk_problem(disk: &ReadsSpace) -> String {
    format!(
        "The disk at {} has {} free. This needs {} and leaves {} free.",
        disk.path,
        size(disk.free_bytes),
        size(disk.needed_bytes),
        size(disk.reserve_bytes)
    )
}

fn at(path: &Path) -> Result<(DiskStats, u64)> {
    let parent = path
        .ancestors()
        .find(|dir| dir.is_dir())
        .with_context(|| format!("Can't reach {}.", path.display()))?;
    let disk = crate::system::disk(parent)
        .with_context(|| format!("Can't check the disk at {}.", parent.display()))?;
    Ok((disk, fs::metadata(parent)?.dev()))
}

fn reserve(disk: &DiskStats) -> u64 {
    disk.total.div_ceil(10).min(RESERVE)
}

pub(super) fn check_disk(path: &Path, purpose: &str, needed: u64) -> Result<()> {
    let disk = disk_space(path, purpose, needed)?;
    ensure!(disk.enough, "{}", disk_problem(&disk));
    Ok(())
}

pub(super) fn disk_space(path: &Path, purpose: &str, needed: u64) -> Result<ReadsSpace> {
    let mut disks = Disks::default();
    disks.add(path, purpose, needed)?;
    Ok(disks.finish().pop().expect("one disk"))
}

pub(super) fn tool_space(path: &Path, plan: &sandhill_proto::ReadsToolsPlan) -> Result<ReadsSpace> {
    let needed = if plan.state == ReadsToolsState::Ready {
        0
    } else {
        plan.installed_bytes
            .saturating_mul(2)
            .saturating_add(plan.download_bytes)
    };
    disk_space(path, "Read-counting tools", needed)
}

#[derive(Default)]
struct Disks(BTreeMap<u64, ReadsSpace>);

impl Disks {
    fn add(&mut self, path: &Path, purpose: &str, needed: u64) -> Result<u64> {
        let (disk, device) = at(path)?;
        let reserve = reserve(&disk);
        let row = self.0.entry(device).or_insert(ReadsSpace {
            path: disk.path,
            purposes: Vec::new(),
            free_bytes: disk.available,
            reserve_bytes: reserve,
            needed_bytes: 0,
            enough: false,
        });
        row.purposes.push(purpose.into());
        row.needed_bytes = row.needed_bytes.saturating_add(needed);
        row.free_bytes = row.free_bytes.min(disk.available);
        Ok(reserve)
    }

    fn finish(self) -> Vec<ReadsSpace> {
        self.0
            .into_values()
            .map(|mut row| {
                row.enough = row
                    .free_bytes
                    .checked_sub(row.needed_bytes)
                    .is_some_and(|left| left >= row.reserve_bytes)
                    || row.needed_bytes == 0;
                row
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_the_small_index_below_32_gb() {
        assert_eq!(choose_index(Some(8_000_000_000)), ReadsIndex::Small);
        assert_eq!(choose_index(Some(16_000_000_000)), ReadsIndex::Small);
        assert_eq!(choose_index(Some(32_000_000_000)), ReadsIndex::Full);
        assert_eq!(choose_index(Some(64_000_000_000)), ReadsIndex::Full);
    }
}
