//! Orchestrate the single-cell count under the shared FASTQ job.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ReadsAction, ReadsBarcodeList, ReadsFailureKind, ReadsKit, ReadsQualitySample,
    ReadsReferencePlan, ReadsStage, ReadsToolsPlan,
};

use super::{
    Sample, Work, check_stop, complete, discard, event, failure, guided, now, plain_dir, plan,
    quick_check, read_progress, record_left_out, record_read_quality, report_failure, stage,
    sync_completed,
};
use crate::quick::reads::{cells, reference, reference::barcodes};
use cells::{finding, kit, matrix};

const TEMPLATE: &str = include_str!("../../../../assets/quick/count-cell-reads.sh");

pub(super) fn script(
    samples: &[Sample],
    tools: &ReadsToolsPlan,
    reference: &ReadsReferencePlan,
    threads: u32,
    lists: &[ReadsBarcodeList],
) -> Result<String> {
    let (release, index) = reference::parts(&reference.reference)?;
    let root = release
        .parent()
        .context("The reference folder has moved.")?;
    let bin = Path::new(&tools.folder).join("bin");
    let q = |p: &Path| crate::agents::shell_quote(&p.to_string_lossy());
    let settings = format!(
        "simpleaf={}\npiscem={}\nalevin_fry={}\nindex={}\nthreads={threads}",
        q(&bin.join("simpleaf")),
        q(&bin.join("piscem")),
        q(&bin.join("alevin-fry")),
        q(&index.join("index"))
    );
    let mut kits = String::new();
    for kit in ReadsKit::ALL {
        let Some(list) = lists.iter().find(|list| list.kit == kit.barcode_kit()) else {
            continue;
        };
        writeln!(
            kits,
            "  {}) barcode_list={} ;;",
            kit.chemistry(),
            q(&barcodes::path(root, list))
        )?;
    }
    kits.push_str("  *) echo 'Choose a reviewed kit.' >&2; exit 2 ;;");
    let mut calls = String::new();
    for sample in samples {
        let mut mates = [Vec::new(), Vec::new()];
        for lane in &sample.lanes {
            let [r1, r2] = lane.as_slice() else {
                anyhow::bail!("A single-cell library needs paired reads.")
            };
            ensure!(
                !r1.contains(',') && !r2.contains(','),
                "A read link contains a comma."
            );
            mates[0].push(r1.as_str());
            mates[1].push(r2.as_str());
        }
        writeln!(
            calls,
            "  {}) read1={}; read2={} ;;",
            crate::agents::shell_quote(&sample.name),
            crate::agents::shell_quote(&mates[0].join(",")),
            crate::agents::shell_quote(&mates[1].join(","))
        )?;
    }
    calls.push_str("  *) echo 'Choose a reviewed library.' >&2; exit 2 ;;");
    let (head, tail) = TEMPLATE
        .split_once("# SANDHILL_SETTINGS")
        .expect("script settings");
    let (middle, tail) = tail.split_once("# SANDHILL_KITS").expect("script kits");
    let (samples, end) = tail
        .split_once("# SANDHILL_SAMPLES")
        .expect("script samples");
    Ok(format!(
        "{head}{settings}{middle}{kits}{samples}{calls}{end}"
    ))
}

pub(super) fn path(project: &Path, sample: &str) -> PathBuf {
    project.join(super::OUT).join(sample)
}

pub(super) fn quality(project: &Path, name: &str) -> Result<ReadsQualitySample> {
    Ok(serde_json::from_reader(BufReader::new(File::open(
        path(project, name).join("metrics.json"),
    )?))?)
}

pub(super) fn is_complete(project: &Path, name: &str) -> bool {
    let Ok(project) = project.canonicalize() else {
        return false;
    };
    let at = path(&project, name);
    at.canonicalize().is_ok_and(|resolved| resolved == at)
        && ["complete", "metrics.json", "hashes.tsv"]
            .iter()
            .all(|file| at.join(file).symlink_metadata().is_ok_and(|m| m.is_file()))
        && [matrix::FILTERED, matrix::RAW].iter().all(|dir| {
            let matrix = at.join(dir);
            matrix.symlink_metadata().is_ok_and(|m| m.is_dir())
                && crate::quick::cell_ranger::matrix_files(&matrix).is_some()
        })
}

pub(super) fn run(project: &Path, work: &Work, simpleaf: &Path) -> Result<()> {
    let (release, index) = reference::parts(&work.plan.reference.reference)?;
    let root = release
        .parent()
        .context("The reference folder has moved.")?;
    let home = project.join(super::CONTROL).join("simpleaf");
    plain_dir(&home)?;
    let _lists = barcodes::prepare(root, &work.plan.barcode_lists, &check_stop, |transfer| {
        event(
            project,
            "download",
            &transfer.file,
            &format!("{} {}", transfer.bytes, transfer.total_bytes),
        )
    })?;
    let lists = work
        .plan
        .barcode_lists
        .iter()
        .map(|list| kit::List::load(list.kit, barcodes::path(root, list), &check_stop))
        .collect::<Result<Vec<_>>>()?;
    run_checked(project, work, simpleaf, &index.join("index"), &home, &lists)
}

fn run_checked(
    project: &Path,
    work: &Work,
    simpleaf: &Path,
    index: &Path,
    home: &Path,
    lists: &[kit::List],
) -> Result<()> {
    ensure!(
        cells::wait(script_command(project).arg("setup"), &check_stop)?.success(),
        "Couldn't set up simpleaf for counting reads."
    );

    let probe = kit::Probe {
        project,
        simpleaf,
        index,
        home,
        lists,
        threads: work.plan.cores_to_use,
    };
    if !quick_check(project, work, simpleaf, Some(&probe))? {
        return Ok(());
    }
    stage(project, "counting_samples", "")?;
    let mut tracked = HashMap::new();
    sync_completed(project, &work.samples, &mut tracked, false)?;
    let progress = read_progress(project)?;
    let analysis = guided::read(project)?;
    let sources = super::sources(&analysis);
    let input_bytes: HashMap<_, _> = analysis
        .inputs
        .iter()
        .map(|input| (input.file.as_str(), input.bytes.unwrap_or_default()))
        .collect();
    for sample in &work.samples {
        check_stop()?;
        if complete(project, &sample.name)
            || work.leave_out.contains_key(&sample.name)
            || progress
                .samples
                .get(&sample.name)
                .is_some_and(|(stage, _)| *stage == sandhill_proto::ReadsSampleStage::Failed)
        {
            continue;
        }
        let checked = progress
            .quick
            .samples
            .iter()
            .find(|found| found.sample == sample.name)
            .and_then(|found| found.kit.as_ref()?.kit)
            .context("The library has no kit check.")?;
        let list = lists
            .iter()
            .find(|list| list.kit == checked.barcode_kit())
            .context("The library needs a reviewed barcode list.")?;
        let bytes = sample
            .lanes
            .iter()
            .flatten()
            .map(|file| input_bytes[file.as_str()])
            .sum();
        let result = count(
            project,
            work,
            sample,
            (checked, list),
            &sources,
            index,
            bytes,
        );
        check_stop()?;
        match result {
            Ok(()) => {
                sync_completed(project, &work.samples, &mut tracked, false)?;
                event(project, "sample", &sample.name, "done")?;
            }
            Err(error) => {
                let mut issue = error.downcast_ref::<failure::Reported>().map_or_else(
                    || {
                        failure::classify(
                            ReadsStage::CountingSamples,
                            Some(&sample.name),
                            None,
                            &format!("{error:#}"),
                            false,
                        )
                    },
                    |reported| reported.0.clone(),
                );
                eprintln!("{}: {error:#}", sample.name);
                if matches!(
                    issue.kind,
                    ReadsFailureKind::Disk
                        | ReadsFailureKind::Memory
                        | ReadsFailureKind::MissingTool
                ) {
                    return Err(failure::Reported(issue).into());
                }
                issue.sample = Some(sample.name.clone());
                if !issue.actions.contains(&ReadsAction::LeaveOut) {
                    issue.actions.push(ReadsAction::LeaveOut);
                }
                report_failure(project, &issue)?;
                event(
                    project,
                    "sample",
                    &sample.name,
                    &format!("failed:{}", issue.message),
                )?;
            }
        }
    }
    check_stop()?;
    let completed = tracked.len();
    let total = work.samples.len() - work.leave_out.len();
    if completed == 0 {
        stage(project, "failed", "No library finished counting.")?;
        return Ok(());
    }
    stage(project, "making_report", "")?;
    sync_completed(project, &work.samples, &mut tracked, true)?;
    record_read_quality(project, Some(work))?;
    record_left_out(project, work, &read_progress(project)?)?;
    check_stop()?;
    if completed < total {
        return Err(failure::Partial { completed, total }.into());
    }
    stage(project, "done", "")
}

fn script_command(project: &Path) -> Command {
    let mut start = if cfg!(target_os = "linux") {
        let mut nice = Command::new("/usr/bin/nice");
        nice.args(["-n", "10", "/bin/bash"]);
        nice
    } else {
        Command::new("/bin/bash")
    };
    start
        .args(["--noprofile", "--norc", sandhill_proto::READS_SCRIPT])
        .env_remove("BASH_ENV")
        .current_dir(project);
    start
}

fn count(
    project: &Path,
    work: &Work,
    sample: &Sample,
    (kit, list): (ReadsKit, &kit::List),
    sources: &HashMap<&str, &str>,
    index: &Path,
    bytes: u64,
) -> Result<()> {
    let began = now();
    let name = &sample.name;
    ensure!(
        *name == crate::quick::reads::find::sample_name(name),
        "The library name is invalid."
    );
    let target = path(project, name);
    ensure!(
        matches!(target.symlink_metadata(), Err(error) if error.kind() == std::io::ErrorKind::NotFound),
        "The results folder for {name} already exists."
    );
    discard(project, name)?;
    plan::check_disk(
        project,
        "Single-cell counts and mapping files",
        plan::mapping_room(bytes),
    )?;
    let scratch = project.join(super::OUT).join("work").join(name);
    fs::create_dir(&scratch)?;
    let out = scratch.join("quant");
    let publish = scratch.join("publish");
    fs::create_dir(&publish)?;
    let mut identities = Vec::new();
    for file in sample.lanes.iter().flatten() {
        identities.push(identity(&project.join(file))?);
    }
    event(project, "sample", name, "counting")?;
    println!("Checking complete read pairs in {name}.");
    let (pairs, valid) = kit::check_library(project, sample, list, sources, &check_stop)?;
    println!("Counting {name} with {}.", kit.label());
    let log = project
        .join(super::OUT)
        .join("logs")
        .join(format!("{name}.simpleaf.log"));
    let redirect = File::create(&log)?;
    let status = cells::wait(
        script_command(project)
            .arg(name)
            .arg(kit.chemistry())
            .arg(&out)
            .stdout(redirect.try_clone()?)
            .stderr(redirect),
        &check_stop,
    )?;
    if !status.success() {
        let details = failure::log_tail(&log);
        let issue = failure::classify(
            ReadsStage::CountingSamples,
            Some(name),
            None,
            &details,
            status.code().is_none(),
        );
        return Err(failure::Reported(issue)).context("Simpleaf couldn't count the library.");
    }
    let expected = sample
        .expected_cells
        .or(work.plan.options.expected_cells)
        .unwrap_or(3_000);
    let options = finding::Options {
        expected_cells: expected as usize,
        ..Default::default()
    };
    let export = matrix::Export {
        name,
        kit,
        percent_valid_barcodes: valid,
        from: &out,
        to: &publish,
        symbols: &index.join("genes.tsv"),
        options: &options,
        stop: &check_stop,
    };
    let quality = export.write(|| event(project, "sample", name, "finding_cells"))?;
    ensure!(
        quality.reads == Some(pairs),
        "Simpleaf processed fewer read pairs than expected for {name}."
    );
    let metrics = quality
        .cells
        .as_ref()
        .context("Cell measurements are missing.")?;
    if metrics.called == 0 || metrics.called > 100_000 {
        let message = if metrics.called == 0 {
            format!("No cells were found in {name}.")
        } else {
            format!(
                "Sandhill found {} cells in {name}. The Guide opens libraries of up to 100,000 cells.",
                metrics.called
            )
        };
        return Err(failure::Reported(failure::issue(
            ReadsFailureKind::Other,
            Some(name),
            None,
            message,
            "Check the library with the sequencing facility, or leave it out.",
            &[ReadsAction::LeaveOut],
        ))
        .into());
    }
    fs::write(
        publish.join("metrics.json"),
        serde_json::to_vec_pretty(&quality)?,
    )?;
    let mut hashes = String::new();
    for (file, before) in sample.lanes.iter().flatten().zip(identities) {
        check_stop()?;
        let at = project.join(file);
        let digest = guided::file_sha256(&at)?;
        ensure!(
            identity(&at)? == before,
            "{file} changed while the library was counting."
        );
        writeln!(hashes, "{digest}\t{file}\t{}", before.0)?;
    }
    fs::write(publish.join("hashes.tsv"), hashes)?;
    save_tool_files(&out, &publish, &log, work.plan.options.keep_mapping)?;
    fs::write(
        publish.join("complete"),
        now().saturating_sub(began).to_string(),
    )?;
    check_stop()?;
    fs::rename(&publish, &target)?;
    fs::remove_dir_all(&scratch)?;
    Ok(())
}

fn save_tool_files(from: &Path, to: &Path, log: &Path, keep_mapping: bool) -> Result<()> {
    let summaries = to.join("simpleaf");
    fs::create_dir(&summaries)?;
    fs::copy(log, summaries.join("simpleaf.log"))?;
    for (folder, files) in [
        ("", &["simpleaf_quant_log.json"][..]),
        ("af_map", &["map_info.json"][..]),
        (
            "af_quant",
            &[
                "generate_permit_list.json",
                "collate.json",
                "quant.json",
                "featureDump.txt",
            ][..],
        ),
    ] {
        for file in files {
            let at = from.join(folder).join(file);
            if at.is_file() {
                if keep_mapping && folder == "af_map" {
                    fs::copy(at, summaries.join(file))?;
                } else {
                    fs::rename(at, summaries.join(file))?;
                }
            }
        }
    }
    // Keep simpleaf's three count types available for later analysis.
    fs::rename(from.join("af_quant/alevin"), summaries.join("alevin"))?;
    if keep_mapping {
        let mapping = to.join("mapping");
        fs::create_dir(&mapping)?;
        fs::rename(from.join("af_map"), mapping.join("af_map"))?;
        let collated = mapping.join("af_quant");
        fs::create_dir(&collated)?;
        for entry in fs::read_dir(from.join("af_quant"))? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_string_lossy().contains(".rad") {
                fs::rename(entry.path(), collated.join(name))?;
            }
        }
    }
    Ok(())
}

fn identity(at: &Path) -> Result<(u64, u64, u64, std::time::SystemTime)> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(at)?;
    Ok((m.len(), m.dev(), m.ino(), m.modified()?))
}

#[cfg(test)]
mod tests;
