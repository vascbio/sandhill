//! The Western blot Guide on the device that holds the pictures
//! (`docs/design/western-qpcr-plan.md`, sections 3 to 5; phase 3): the
//! pictures found and linked, read by `assets/quick/blots/blots.py` with
//! sandhill-imaging's Python (Q1020), the display copies told from the
//! imager's own pictures, the lanes and the bands. Every coordinate is in
//! the original picture's pixels; the pictures shown are for looking only.

mod figure;
mod linear;
#[cfg(test)]
mod named_tests;
mod names;
mod normalise;
mod plan;
mod proteins;
mod record;
pub(crate) mod report;
mod reread;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fs;
use std::io::Write as _;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    BlotAside, BlotCandidate, BlotFound, GUIDED_RECORD, GuidedBlots, GuidedInput, GuidedInputRole,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::guided;

pub(crate) use figure::{make_figure, preview_figure};
pub(in crate::quick) use normalise::one_control;
pub(crate) use normalise::save_normalise;
pub(crate) use record::{
    add_pictures, find_lanes, measure_bands, read_profile, read_project, save_blots, save_lanes,
    save_samples,
};

/// The measurer: one JSON request on stdin, one JSON reply on stdout.
pub(crate) const PYTHON: &str = concat!(
    include_str!("../../../assets/quick/letters.py"),
    "\n",
    include_str!("../../../assets/quick/blots/blots.py"),
);

/// How deep a folder of pictures is walked.
const DEPTH: usize = 6;

/// Runs one action of the measurer with sandhill-imaging's Python.
pub(crate) fn run<T: DeserializeOwned>(args: &Value) -> Result<T> {
    let (python, _lease) = super::images::interpreter()?.context(
        "Make sandhill-imaging, the picture readers, to read these blots: Getting Ready offers it.",
    )?;
    run_with(&python, args)
}

pub(crate) fn run_with<T: DeserializeOwned>(python: &Path, args: &Value) -> Result<T> {
    let scratch = tempfile::tempdir()?;
    let mut child = Command::new(python)
        .args(["-IB", "-c", PYTHON])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("OMP_NUM_THREADS", "1")
        .env("OPENBLAS_NUM_THREADS", "1")
        .env("TMPDIR", scratch.path())
        .env("HOME", scratch.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Couldn't start the blot reader.")?;
    let mut sink = child
        .stdin
        .take()
        .context("The blot reader's input couldn't be opened.")?;
    let sent = serde_json::to_writer(&mut sink, args)
        .map_err(anyhow::Error::from)
        .and_then(|()| sink.flush().map_err(anyhow::Error::from));
    drop(sink);
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "The blot reader stopped: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    sent?;
    let value: Value =
        serde_json::from_slice(&output.stdout).context("Couldn't read the blot reader's reply.")?;
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        bail!("{error}");
    }
    Ok(serde_json::from_value(value)?)
}

/// What a file is, by its name: a picture to read, or a file set aside
/// with how to export a picture Sandhill reads.
fn sort(path: &Path) -> Option<std::result::Result<(), String>> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_lowercase();
    let ext = path.extension()?.to_str()?.to_lowercase();
    if lower.starts_with("plots of ") {
        return Some(Err(
            "ImageJ's plots of a blot's lanes, not a blot.".to_string()
        ));
    }
    Some(match ext.as_str() {
        "tif" | "tiff" | "gel" | "png" | "jpg" | "jpeg" | "bmp" => Ok(()),
        "scn" | "1sc" | "sscn" | "mscn" => Err(
            "Image Lab's own file. In Image Lab choose File, Export, Export for Analysis, and add the .tif files it writes."
                .into(),
        ),
        "g2i" => Err(
            "iBright's own file. In iBright Analysis Software, export the picture as a 16-bit TIFF."
                .into(),
        ),
        "sgd" => Err("Syngene's own file. Export the picture as a TIFF from GeneTools.".into()),
        _ => return None,
    })
}

/// The pictures in a folder, and the files set aside with why: an
/// imager's own file Sandhill can't open, ImageJ's plots, and a second copy
/// of a picture already found (two files with one SHA-256 are one
/// picture).
pub(crate) fn find(folder: &Path) -> Result<BlotFound> {
    let folder = folder.canonicalize()?;
    ensure!(folder.is_dir(), "Choose a folder of blot pictures.");
    let mut found = BlotFound::default();
    let mut seen: HashMap<String, String> = HashMap::new();
    visit(&folder, &folder, 0, &mut found, &mut seen)?;
    found.pictures.sort_by(|a, b| a.relative.cmp(&b.relative));
    found.aside.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(found)
}

fn visit(
    root: &Path,
    folder: &Path,
    depth: usize,
    found: &mut BlotFound,
    seen: &mut HashMap<String, String>,
) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(folder)?.collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if depth < DEPTH && !path.join(GUIDED_RECORD).is_file() {
                visit(root, &path, depth + 1, found, seen)?;
            }
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(root)?
            .to_str()
            .context("A file name isn't valid UTF-8.")?
            .to_string();
        match sort(&path) {
            Some(Ok(())) => {
                let sha = guided::file_sha256(&path)?;
                if let Some(first) = seen.get(&sha) {
                    found.aside.push(BlotAside {
                        file: relative,
                        reason: format!("The same picture as {first}, byte for byte."),
                        display_copy: false,
                    });
                    continue;
                }
                seen.insert(sha, relative.clone());
                found.pictures.push(BlotCandidate {
                    source: path.to_string_lossy().into_owned(),
                    relative,
                    bytes: entry.metadata()?.len(),
                });
            }
            Some(Err(reason)) => found.aside.push(BlotAside {
                file: relative,
                reason,
                display_copy: false,
            }),
            None => {}
        }
    }
    Ok(())
}

/// Makes the analysis: the pictures linked into `data/` (never copied)
/// with their SHA-256. They are read by Read Blots, once sandhill-imaging
/// is there.
pub(crate) fn create(parent: &str, name: &str, root: &Path) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    let found = find(&root)?;
    ensure!(
        !found.pictures.is_empty(),
        "No blot pictures were found in this folder. Sandhill reads TIFFs (an imager's 16-bit export, LI-COR's, Typhoon's .gel), and pictures saved for a figure only when nothing else is there."
    );
    let blots = GuidedBlots {
        sources: found.pictures.clone(),
        aside: found.aside,
        ..GuidedBlots::default()
    };
    let sources = found.pictures;
    guided::create_blots(parent, name, blots, |data| {
        let mut inputs = Vec::new();
        for picture in &sources {
            let source = root.join(&picture.relative);
            let link = data.join(&picture.relative);
            if let Some(parent) = link.parent() {
                fs::create_dir_all(parent)?;
            }
            symlink(&source, &link)
                .with_context(|| format!("cannot link {} into the analysis", source.display()))?;
            inputs.push(GuidedInput {
                role: GuidedInputRole::BlotPicture,
                file: format!("data/{}", picture.relative),
                sha256: guided::file_sha256(&link)?,
                source: source.to_string_lossy().into_owned(),
                bytes: Some(fs::metadata(&link)?.len()),
                downloaded: None,
                sample: None,
            });
        }
        Ok(inputs)
    })
}
