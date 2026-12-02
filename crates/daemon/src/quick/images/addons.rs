//! Optional, separately reviewed imaging runtimes.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, ensure};
use sandhill_proto::*;
use serde_json::json;

use super::environment::Tools;
use crate::quick::download::{self, Body};
use crate::quick::reads::tools::{IMAGING_BIOFORMATS, IMAGING_CELLS, IMAGING_CUDA};

const JAR: &str = "bioformats_package.jar";
const JAR_BYTES: u64 = 53_843_906;
const JAR_SHA: &str = "c6e60665d53a334b66e4d635340151f403dfe57a64704c573dd4c03b873befb9";
const JAR_URL: &str =
    "https://downloads.openmicroscopy.org/bio-formats/8.5.0/artifacts/bioformats_package.jar";
const JAVA: &str = "lib/jvm/bin/java";
const BRIDGE: &str = include_str!("../../../assets/quick/images/BioFormatsWindow.java");

fn jar_ok(prefix: &Path) -> bool {
    let jar = prefix.join(JAR);
    jar.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == JAR_BYTES)
        && crate::quick::guided::file_sha256(&jar).is_ok_and(|sha| sha == JAR_SHA)
}

fn graphics_device() -> bool {
    cfg!(all(target_os = "linux", target_arch = "x86_64"))
        && Command::new("nvidia-smi")
            .args(["--query-gpu=compute_cap", "--format=csv,noheader,nounits"])
            .output()
            .is_ok_and(|output| {
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .any(|line| line.trim().parse::<f32>().is_ok_and(|v| v >= 8.0))
            })
}

pub(super) fn review(tool: Tools, record: &Path) -> Result<(ImagingCellToolsReview, Tools)> {
    let spec = tool.spec();
    let env = spec.environment()?;
    let prefix = spec.prefix(&env);
    let mut review = super::tool_review(record, spec)?;
    if review.tools.plan.state != ReadsToolsState::Unsupported {
        match tool {
            Tools::BioFormats => {
                review.licences.insert(
                    "Bio-Formats".into(),
                    "GPL-2.0-or-later; see the pinned bundle’s third-party notices".into(),
                );
                review.tools.pinned_packages.push(PlannedPackage {
                    name: "Bio-Formats".into(),
                    spec: format!("8.5.0 (SHA-256 {JAR_SHA})"),
                    source: JAR_URL.into(),
                    version: Some("8.5.0".into()),
                });
                if let Some(m) = review.measurement.as_mut() {
                    m.download_bytes += JAR_BYTES;
                    m.installed_bytes += JAR_BYTES;
                    m.seconds += 0.1;
                }
                if spec.owned_directory(&env)
                    && !jar_ok(&prefix)
                    && review.tools.plan.state == ReadsToolsState::Ready
                {
                    review.tools.plan.state = ReadsToolsState::NeedsRepair;
                }
                if review.tools.plan.state != ReadsToolsState::Ready {
                    review.tools.plan.download_bytes += JAR_BYTES;
                    review.tools.plan.installed_bytes += JAR_BYTES;
                    review.tools.plan.steps.push(SetupStep {
                        what: "Download and check Bio-Formats 8.5.0".into(),
                        command: JAR_URL.into(),
                    });
                }
            }
            Tools::Nvidia => {
                if !graphics_device() {
                    review.tools.problems.push("A Linux server with an NVIDIA card of compute capability 8.0 or newer is needed.".into());
                }
                if IMAGING_CELLS.plan(&IMAGING_CELLS.environment()?).state != ReadsToolsState::Ready
                    && Tools::InstanSeg
                        .model(&IMAGING_CELLS.prefix(&IMAGING_CELLS.environment()?))
                        .is_err()
                {
                    review
                        .tools
                        .problems
                        .push("Make or repair the InstanSeg tools first.".into());
                }
                for name in ["CUDA", "cuDNN"] {
                    review.licences.insert(name.into(), if name == "CUDA" {
                        "NVIDIA CUDA Toolkit EULA (https://docs.nvidia.com/cuda/eula/)"
                    } else {
                        "NVIDIA cuDNN Software License Agreement (https://docs.nvidia.com/deeplearning/cudnn/latest/reference/license.html)"
                    }.into());
                }
                for wheel in Tools::InstanSeg.wheel_urls("linux-64") {
                    review.tools.plan.steps.push(SetupStep {
                        what: "Add the previously reviewed InstanSeg wheel".into(),
                        command: wheel.into(),
                    });
                }
                if review.tools.plan.state == ReadsToolsState::Ready
                    && !Tools::InstanSeg.packages_ready(&prefix)
                {
                    review.tools.plan.state = ReadsToolsState::NeedsRepair;
                }
            }
            _ => unreachable!(),
        }
        if review.tools.in_use && review.tools.plan.state != ReadsToolsState::Ready {
            review
                .tools
                .problems
                .push("Another worker is using these tools.".into());
        }
    }
    Ok((
        ImagingCellToolsReview {
            imaging: review,
            models: Vec::new(),
            bundle_target: None,
        },
        tool,
    ))
}

pub(super) fn install(tool: Tools, record: &Path, reviewed: &ReadsToolsPlan) -> Result<()> {
    let spec = tool.spec();
    let env = spec.environment()?;
    let prefix = spec.prefix(&env);
    if tool == Tools::Nvidia {
        ensure!(
            graphics_device(),
            "The reviewed NVIDIA card is unavailable."
        );
    }
    if tool == Tools::BioFormats {
        let space = spec.space(&env, reviewed)?;
        ensure!(
            space.enough,
            "There is too little free space for Bio-Formats."
        );
    }
    spec.standalone_install_from(record, reviewed, None)?;
    let _lease = spec.lease(&env, false, true)?;
    match tool {
        Tools::Nvidia => {
            if !Tools::InstanSeg.packages_ready(&prefix) {
                Tools::InstanSeg.install_wheels(&prefix, None)?;
            }
            ensure!(
                Tools::InstanSeg.packages_ready(&prefix),
                "The NVIDIA InstanSeg tools couldn't be checked."
            );
        }
        Tools::BioFormats if !jar_ok(&prefix) => {
            let agent = download::agent();
            download::retry(
                || {
                    let mut staged = tempfile::NamedTempFile::new_in(&prefix)?;
                    let body = Body::open(agent.get(JAR_URL).call()?)?;
                    let copied = io::copy(&mut body.take(JAR_BYTES + 1), staged.as_file_mut())?;
                    ensure!(
                        copied == JAR_BYTES
                            && crate::quick::guided::file_sha256(staged.path())? == JAR_SHA,
                        "The Bio-Formats download does not match its pinned checksum."
                    );
                    staged.persist(prefix.join(JAR))?;
                    Ok(())
                },
                |error| download::http_busy(error) || download::connection_error(error).is_some(),
                || Ok(()),
            )?;
        }
        Tools::BioFormats => (),
        _ => unreachable!(),
    }
    Ok(())
}

pub(super) fn bioformats(command: &mut Command, scratch: &Path) -> Result<Option<File>> {
    let spec = &IMAGING_BIOFORMATS;
    let env = spec.environment()?;
    let prefix = spec.prefix(&env);
    if !spec.owned_directory(&env)
        || !crate::own_env::executable(&prefix.join(JAVA))
        || !prefix.join(JAR).is_file()
    {
        return Ok(None);
    }
    let lease = spec.lease(&env, true, false)?;
    // The archive is hashed before installation and at Check and Repair;
    // short tile requests only check identity and size.
    if !prefix
        .join(JAR)
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == JAR_BYTES)
    {
        return Ok(None);
    }
    let bridge = scratch.join("BioFormatsWindow.java");
    File::create(&bridge)?.write_all(BRIDGE.as_bytes())?;
    command
        .env("SANDHILL_BIOFORMATS_JAVA", prefix.join(JAVA))
        .env("SANDHILL_BIOFORMATS_JAR", prefix.join(JAR))
        .env("SANDHILL_BIOFORMATS_BRIDGE", bridge);
    Ok(Some(lease))
}

pub(super) fn cuda() -> Result<(PathBuf, File)> {
    let spec = &IMAGING_CUDA;
    let env = spec.environment()?;
    let prefix = spec.prefix(&env);
    ensure!(
        spec.supported()
            && spec.owned_directory(&env)
            && crate::own_env::executable(&prefix.join("bin/python")),
        "Review and add NVIDIA tools before using an NVIDIA card."
    );
    Ok((prefix.join("bin/python"), spec.lease(&env, true, false)?))
}

pub(in crate::quick) fn probe_cuda(prefix: &Path) -> bool {
    let command = Command::new(prefix.join("bin/python"));
    super::run_python(command, &json!({"task":"probe_cuda"})).is_ok_and(|ready: bool| ready)
}
