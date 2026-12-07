//! The Linux ATAC-seq and RNA-seq pipelines in Own mode. Bubblewrap's
//! user namespace prevents Apptainer from creating its own namespaces.
//! Run the pinned Nextflow on the host with a private environment and let
//! Apptainer isolate the tasks, with read-only mounts for their inputs.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};

use super::{StarUse, Work, files};
use crate::agents::shell_quote;
use crate::quick::own_lock;
use crate::quick::reads::reference::pipeline::Sources;

pub(super) const OPTIONS: &str = "--cleanenv --contain --no-mount home,cwd,hostfs,bind-paths";

pub(super) struct Run(tempfile::TempDir);

pub(super) fn prepare(
    project: &Path,
    work: &Work,
    record: &Path,
    sources: &Sources,
) -> Result<Run> {
    let protected = own_lock::locked_now(record);
    let work_folder = own_lock::real(&work.work_folder);
    ensure!(
        !protected
            .iter()
            .any(|folder| work_folder.starts_with(folder) || folder.starts_with(&work_folder)),
        "Choose a pipeline work folder outside your R, Python and conda folders."
    );
    let dir = tempfile::Builder::new()
        .prefix("apptainer-")
        .tempdir_in(&work.environment)
        .context("Could not make Apptainer's private run folder.")?;
    for name in ["bin", "home", "tmp", "cache"] {
        fs::create_dir(dir.path().join(name))?;
    }
    let apptainer = Path::new(&work.container.path);
    ensure!(
        apptainer.is_absolute(),
        "Review the pipeline again to locate Apptainer."
    );
    let quoted = |path: &Path| shell_quote(&path.to_string_lossy());
    let wrapper = dir.path().join("bin/apptainer");
    // Nextflow clears the environment again when it starts a task. Give
    // the runtime the same private home and temp paths for exec and pull.
    fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nexport HOME={} APPTAINER_CACHEDIR={} APPTAINER_TMPDIR={}\nexec {} \"$@\"\n",
            quoted(&dir.path().join("home")),
            quoted(&dir.path().join("cache")),
            quoted(&dir.path().join("tmp")),
            quoted(apptainer),
        ),
    )?;
    fs::set_permissions(wrapper, fs::Permissions::from_mode(0o700))?;

    // The samplesheet is staged as a symlink to the project's reviewed
    // copy (possibly via Nextflow's link for project names with spaces).
    let mut inputs = BTreeSet::from([
        project.join(sandhill_proto::PIPELINE_SHEET),
        sources.release.join("sources"),
        work.nextflow_home.clone(),
    ]);
    if let StarUse::Use { folder } = &work.star {
        inputs.insert(Path::new(folder).join("index"));
    }
    if let Some(atac) = &work.plan.atac {
        inputs.extend(
            atac.reference_files
                .iter()
                .map(|file| input_mount(&file.path, &protected)),
        );
    }
    for path in work
        .active_samples()
        .iter()
        .flat_map(|sample| sample.lanes.iter().flatten())
    {
        if !path.is_empty() {
            inputs.insert(input_mount(path, &protected));
        }
    }
    let options = container_options(&inputs, &work.work_folder, &dir.path().join("tmp"))?;
    fs::write(
        dir.path().join("sandhill-apptainer.config"),
        format!(
            "apptainer {{\n    autoMounts = false\n    runOptions = {}\n}}\n",
            files::groovy(&options),
        ),
    )?;
    Ok(Run(dir))
}

fn input_mount(file: &str, protected: &[PathBuf]) -> PathBuf {
    let path = Path::new(file);
    let Some(dir) = path.parent() else {
        return path.to_path_buf();
    };
    // A read beside a protected folder only needs its own file mounted.
    // A file at the top level must never bring the host over the image.
    let real = own_lock::real(dir);
    if real.components().count() <= 2
        || protected
            .iter()
            .any(|folder| real.starts_with(folder) || folder.starts_with(&real))
    {
        path.to_path_buf()
    } else {
        dir.to_path_buf()
    }
}

fn container_options(inputs: &BTreeSet<PathBuf>, work: &Path, tmp: &Path) -> Result<String> {
    let mut options = OPTIONS.to_owned();
    for (path, mode) in inputs
        .iter()
        .map(|path| (path.as_path(), "ro"))
        .chain([(work, "rw"), (tmp, "rw")])
    {
        // Where an input is itself in the work tree, the work mount also
        // contains it. Give the work directory exactly one mount.
        if mode == "ro" && path == work {
            continue;
        }
        let path = path
            .to_str()
            .context("An Apptainer mount path isn't text.")?;
        ensure!(
            !path.contains([':', ',', '\n', '\r']),
            "Apptainer mount paths cannot contain a colon, comma or line break: {path}"
        );
        options.push_str(" --bind ");
        options.push_str(&shell_quote(&format!("{path}:{path}:{mode}")));
    }
    Ok(options)
}

impl Run {
    pub(super) fn apply(&self, command: &mut Command) -> Result<()> {
        let dir = self.0.path();
        let home = dir.join("home");
        let tmp = dir.join("tmp");
        command
            .env_clear()
            .envs(
                [
                    "LANG",
                    "LC_ALL",
                    "http_proxy",
                    "https_proxy",
                    "no_proxy",
                    "HTTP_PROXY",
                    "HTTPS_PROXY",
                    "NO_PROXY",
                ]
                .into_iter()
                .filter_map(|key| std::env::var_os(key).map(|value| (key, value))),
            )
            .env(
                "PATH",
                std::env::join_paths([dir.join("bin"), "/usr/bin".into(), "/bin".into()])?,
            )
            .env("HOME", &home)
            .env("TMPDIR", &tmp)
            .env(
                "JAVA_TOOL_OPTIONS",
                format!(
                    "\"-Duser.home={}\" \"-Djava.io.tmpdir={}\"",
                    home.display(),
                    tmp.display()
                ),
            )
            .arg("-c")
            .arg(dir.join("sandhill-apptainer.config"));
        Ok(())
    }
}
