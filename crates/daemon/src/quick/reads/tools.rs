//! A dedicated, exact environment. Micromamba's explicit file can only fetch
//! the reviewed archives and their necessary dependencies from the two channels.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    OWN_FOLDER, PlannedPackage, ReadsToolDifference, ReadsToolVersion, ReadsToolsPlan,
    ReadsToolsReview, ReadsToolsState, SetupStep,
};
use serde::Deserialize;

use crate::own_env::executable;
use crate::quick::{install, own, record};

const NAME: &str = "sandhill-rnaseq";
pub(in crate::quick) const DIRECTORY: &str = "reads-tools";
const CHANNEL: &str = "https://conda.anaconda.org";
const MAMBA_DOWNLOAD_BYTES: u64 = 8_000_000;
const REQUESTED: &[(&str, &str, &str)] = &[
    ("fastp", "fastp", "fastp"),
    ("Salmon", "salmon", "salmon"),
    ("MultiQC", "multiqc", "multiqc"),
    ("tximport", "bioconductor-tximport", "Rscript"),
];

#[derive(Deserialize)]
struct Manifest {
    platforms: HashMap<String, Pins>,
}

#[derive(Deserialize)]
struct Pins {
    download_bytes: u64,
    installed_bytes: u64,
    packages: Vec<String>,
}

static MANIFEST: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../assets/quick/sandhill-rnaseq.json"))
        .expect("the shipped read-counting package pins")
});

fn platform() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "osx-arm64"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-64"
    } else {
        ""
    }
}

pub(super) fn supported() -> bool {
    MANIFEST.platforms.contains_key(platform())
}

pub(super) fn environment() -> Result<PathBuf> {
    let home = install::home().context("Sandhill couldn't find the home folder.")?;
    // macOS spells some home folders in more than one way.
    Ok(home.canonicalize()?.join(OWN_FOLDER).join(DIRECTORY))
}

fn prefix(environment: &Path) -> PathBuf {
    environment.join("conda/envs").join(NAME)
}

fn managed(environment: &Path) -> PathBuf {
    environment.join(".sandhill-rnaseq-managed")
}

fn explicit(environment: &Path) -> PathBuf {
    environment.join("sandhill-rnaseq-explicit.txt")
}

fn mamba(environment: &Path) -> PathBuf {
    let shared = environment.with_file_name("micromamba");
    if executable(&shared) && shared.canonicalize().is_ok_and(|path| path == shared) {
        shared
    } else {
        environment.join("micromamba")
    }
}

pub(in crate::quick) fn owned_directory(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|info| info.is_dir())
        && fs::read_to_string(managed(path)).is_ok_and(|text| text == NAME)
}

fn command(environment: &Path) -> Vec<String> {
    vec![
        mamba(environment).to_string_lossy().into_owned(),
        "create".into(),
        "--yes".into(),
        "--no-rc".into(),
        "--no-env".into(),
        "--root-prefix".into(),
        environment.join("conda").to_string_lossy().into_owned(),
        "--prefix".into(),
        prefix(environment).to_string_lossy().into_owned(),
        "--file".into(),
        explicit(environment).to_string_lossy().into_owned(),
    ]
}

fn install_environment(environment: &Path) -> [(&'static str, String); 5] {
    [
        (
            "HOME",
            environment.join("home").to_string_lossy().into_owned(),
        ),
        (
            "TMPDIR",
            environment.join("tmp").to_string_lossy().into_owned(),
        ),
        (
            "MAMBA_ROOT_PREFIX",
            environment.join("conda").to_string_lossy().into_owned(),
        ),
        ("PATH", "/usr/bin:/bin".into()),
        ("TERM", "dumb".into()),
    ]
}

fn install_command(environment: &Path) -> String {
    let assignments = install_environment(environment)
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"));
    format!(
        "/usr/bin/env -i {} {}",
        install::quote(assignments),
        install::quote(command(environment))
    )
}

fn package(path: &str) -> (&str, &str, &str, &str) {
    let (archive, _) = path.rsplit_once('#').expect("package checksum");
    let (channel, _) = archive.split_once('/').expect("package channel");
    let file = archive.rsplit('/').next().expect("package file");
    let spec = file
        .strip_suffix(".conda")
        .or_else(|| file.strip_suffix(".tar.bz2"))
        .expect("package format");
    let (name_version, build) = spec.rsplit_once('-').expect("package build");
    let (name, version) = name_version.rsplit_once('-').expect("package version");
    (channel, name, version, build)
}

fn builds(pins: &Pins) -> BTreeMap<String, (String, String)> {
    pins.packages
        .iter()
        .map(|path| {
            let (_, name, version, build) = package(path);
            (name.to_owned(), (version.to_owned(), build.to_owned()))
        })
        .collect()
}

fn check(prefix: &Path, pins: &Pins) -> bool {
    prefix.canonicalize().is_ok_and(|path| path == prefix)
        && record::conda_builds(prefix).is_ok_and(|installed| installed == builds(pins))
        && REQUESTED
            .iter()
            .all(|(_, _, binary)| executable(&prefix.join("bin").join(binary)))
}

pub(super) fn salmon_version() -> String {
    MANIFEST
        .platforms
        .values()
        .next()
        .and_then(|pins| {
            pins.packages.iter().find_map(|path| {
                let (_, name, version, _) = package(path);
                (name == "salmon").then_some(version.to_owned())
            })
        })
        .expect("a Salmon pin")
}

pub(super) fn versions(plan: &ReadsToolsPlan) -> Vec<ReadsToolVersion> {
    plan.packages
        .iter()
        .filter_map(|package| {
            Some(ReadsToolVersion {
                name: package.name.clone(),
                version: package.version.clone()?,
            })
        })
        .collect()
}

pub(super) fn first_missing(environment: &Path) -> Option<&'static str> {
    REQUESTED
        .iter()
        .find(|(_, _, bin)| !executable(&prefix(environment).join("bin").join(bin)))
        .map(|(name, _, _)| *name)
}

pub(super) fn plan(environment: &Path) -> ReadsToolsPlan {
    let target = prefix(environment);
    let mut result = ReadsToolsPlan {
        name: NAME.into(),
        folder: target.to_string_lossy().into_owned(),
        tool: "Micromamba".into(),
        state: ReadsToolsState::Unsupported,
        packages: Vec::new(),
        steps: Vec::new(),
        download_bytes: 0,
        installed_bytes: 0,
    };
    let Some(pins) = MANIFEST.platforms.get(platform()) else {
        return result;
    };
    result.installed_bytes = pins.installed_bytes;
    for &(display, spec, _) in REQUESTED {
        let (channel, name, version, build) = pins
            .packages
            .iter()
            .map(|path| package(path))
            .find(|(_, name, _, _)| *name == spec)
            .expect("a requested package is pinned");
        result.packages.push(PlannedPackage {
            name: display.into(),
            spec: format!("{name}={version}={build}"),
            source: channel.into(),
            version: Some(version.into()),
        });
    }
    result.state = if check(&target, pins) {
        ReadsToolsState::Ready
    } else if target.exists() {
        ReadsToolsState::NeedsRepair
    } else {
        ReadsToolsState::NotInstalled
    };
    if result.state == ReadsToolsState::Ready {
        return result;
    }
    result.download_bytes = pins.download_bytes;
    let mamba = mamba(environment);
    if !executable(&mamba) {
        result.download_bytes += MAMBA_DOWNLOAD_BYTES;
        result.steps.push(SetupStep {
            what: "Get Sandhill's package installer".into(),
            command: own::download_mamba(&mamba.with_extension("rnaseq-download"), platform()),
        });
    }
    result.steps.push(SetupStep {
        what: if result.state == ReadsToolsState::NeedsRepair {
            "Repair the dedicated read-counting tools"
        } else {
            "Install the pinned tools and their dependencies"
        }
        .into(),
        command: install_command(environment),
    });
    result
}

pub(crate) fn review(record_path: &Path) -> Result<ReadsToolsReview> {
    let environment = environment()?;
    let plan = plan(&environment);
    let path = Path::new(&plan.folder);
    let in_use = environment.is_dir() && lease(&environment, false, false).is_err();
    let bytes = super::reference::bytes(path).unwrap_or(0);
    let space = super::plan::tool_space(&environment, &plan).ok();
    let mut problems = Vec::new();
    match plan.state {
        ReadsToolsState::Unsupported => {
            problems.push("Read counting tools aren't offered on this device.".into())
        }
        ReadsToolsState::Ready => {}
        _ => {
            if in_use {
                problems.push("A job is using or setting up the counting tools.".into());
            }
            if !can_install(&environment) {
                problems
                    .push("A different environment is using the sandhill-rnaseq folder.".into());
            }
            if let Some(disk) = &space {
                if !disk.enough {
                    problems.push(format!(
                        "The tools need {}. This disk has {} free and Sandhill keeps {} free.",
                        super::plan::size(disk.needed_bytes),
                        super::plan::size(disk.free_bytes),
                        super::plan::size(disk.reserve_bytes)
                    ));
                }
            } else {
                problems.push("Sandhill couldn't check free space for the counting tools.".into());
            }
        }
    }
    let installed = if !in_use && owned_directory(&environment) {
        record::load(record_path)?
            .into_iter()
            .find(|item| {
                item.kind == record::READS_ENV
                    && item.place == plan.folder
                    && record::directory_identity(path).as_ref() == Some(&item.version)
            })
            .as_ref()
            .map(record::key)
    } else {
        None
    };
    let differences = MANIFEST
        .platforms
        .get(platform())
        .filter(|_| plan.state == ReadsToolsState::NeedsRepair)
        .map(|pins| differences(path, pins))
        .unwrap_or_default();
    let pinned_packages = MANIFEST
        .platforms
        .get(platform())
        .into_iter()
        .flat_map(|pins| &pins.packages)
        .map(|archive| {
            let (channel, name, version, build) = package(archive);
            PlannedPackage {
                name: name.into(),
                spec: format!("{name}={version}={build}"),
                source: channel.into(),
                version: Some(version.into()),
            }
        })
        .collect();
    Ok(ReadsToolsReview {
        plan,
        review: None,
        space,
        bytes,
        in_use,
        installed,
        pinned_packages,
        differences,
        problems,
    })
}

fn differences(path: &Path, pins: &Pins) -> Vec<ReadsToolDifference> {
    let expected = builds(pins);
    let mut existing = record::conda_builds(path).unwrap_or_default();
    let spec = |(version, build): (String, String)| format!("{version}={build}");
    let mut notes: Vec<_> = expected
        .into_iter()
        .filter_map(|(name, pin)| {
            let installed = existing.remove(&name);
            if installed.as_ref() == Some(&pin) {
                return None;
            }
            Some(ReadsToolDifference {
                name,
                expected: Some(spec(pin)),
                installed: installed.map(spec),
            })
        })
        .collect();
    notes.extend(
        existing
            .into_iter()
            .map(|(name, found)| ReadsToolDifference {
                name,
                expected: None,
                installed: Some(spec(found)),
            }),
    );
    if let Some(name) = REQUESTED
        .iter()
        .find(|(_, _, bin)| !executable(&path.join("bin").join(bin)))
    {
        notes.push(ReadsToolDifference {
            name: name.2.into(),
            expected: Some("An executable program".into()),
            installed: None,
        });
    }
    notes
}

pub(in crate::quick) fn standalone_install(
    record_path: &Path,
    reviewed: &ReadsToolsPlan,
) -> Result<()> {
    let environment = environment()?;
    let current = plan(&environment);
    ensure!(
        current.state == ReadsToolsState::Ready
            || (current.folder == reviewed.folder
                && current.packages == reviewed.packages
                && current.download_bytes <= reviewed.download_bytes
                && (current.state != ReadsToolsState::NeedsRepair
                    || reviewed.state == ReadsToolsState::NeedsRepair)),
        "The tools have changed. Review the setup again."
    );
    let _lease = ensure_installed(&environment, record_path, true, || {
        let space = super::plan::tool_space(&environment, &current)?;
        ensure!(
            space.enough,
            "There is too little free space for the counting tools."
        );
        println!("Setting up sandhill-rnaseq.");
        Ok(())
    })?;
    println!("Ready for counting reads.");
    Ok(())
}

fn own_path(path: &Path) -> bool {
    path.ancestors()
        .find(|parent| parent.symlink_metadata().is_ok())
        .is_some_and(|parent| parent.canonicalize().is_ok_and(|real| real == parent))
}

pub(super) fn can_install(environment: &Path) -> bool {
    let target = prefix(environment);
    if !own_path(&target) {
        return false;
    }
    if target.symlink_metadata().is_err() {
        return true;
    }
    target.symlink_metadata().is_ok_and(|info| info.is_dir()) && owned_directory(environment)
}

pub(in crate::quick) fn lease(environment: &Path, shared: bool, wait: bool) -> Result<File> {
    ensure!(
        own_path(environment),
        "The tools folder points to another location."
    );
    fs::create_dir_all(environment)?;
    let path = environment.join(".sandhill-rnaseq-use.lock");
    use std::os::unix::fs::OpenOptionsExt;
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)?;
    if shared {
        file.lock_shared()?;
    } else if wait {
        file.lock()?;
    } else {
        file.try_lock()?;
    }
    Ok(file)
}

pub(super) fn ensure_installed(
    environment: &Path,
    record_path: &Path,
    approved: bool,
    installing: impl FnOnce() -> Result<()>,
) -> Result<File> {
    let pins = MANIFEST
        .platforms
        .get(platform())
        .context("The read-counting tools aren't offered on this device.")?;
    let target = prefix(environment);
    let current = lease(environment, true, true)?;
    if check(&target, pins) {
        register(environment, record_path, &target)?;
        return Ok(current);
    }
    drop(current);
    ensure!(approved, "Review the tools again before installing them.");
    // Use a separate exclusive installation lock so ready reads jobs can
    // share the prefix, and so a second installer checks again after waiting.
    let _install = install::lock(&environment.join(".sandhill-rnaseq-install.lock"), true)?;
    let use_lock = lease(environment, false, true)?;
    if !check(&target, pins) {
        installing()?;
        ensure!(
            can_install(environment),
            "A different environment is already using the sandhill-rnaseq folder."
        );
        ensure!(
            environment.canonicalize()? == environment,
            "The tools folder points to another location."
        );
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        crate::files::write_atomic(&managed(environment), NAME.as_bytes())?;
        let binary = mamba(environment);
        if !executable(&binary) {
            let temporary = binary.with_extension("rnaseq-download");
            let recipe = own::download_mamba(&temporary, platform());
            let status = Command::new("/bin/bash")
                .args(["--noprofile", "--norc", "-o", "pipefail", "-c", &recipe])
                .env_remove("BASH_ENV")
                .envs(crate::quick::sources::proxy_env())
                .status()?;
            ensure!(
                status.success(),
                "Couldn't get Sandhill's micromamba installer."
            );
            // Another Sandhill environment setup may have finished in the meantime.
            if !executable(&binary) {
                fs::rename(temporary, &binary)?;
            }
        }
        ensure!(
            executable(&binary) && binary.canonicalize()? == binary,
            "Sandhill's micromamba points to another location."
        );
        let mut text = String::from("@EXPLICIT\n");
        for pin in &pins.packages {
            text.push_str(CHANNEL);
            text.push('/');
            text.push_str(pin);
            text.push('\n');
        }
        crate::files::write_atomic(&explicit(environment), text.as_bytes())?;
        fs::create_dir_all(environment.join("home"))?;
        fs::create_dir_all(environment.join("tmp"))?;
        let args = command(environment);
        let mut start = Command::new(&args[0]);
        // Micromamba's package extractor can invoke micromamba again. It
        // doesn't inherit the outer command's --no-rc or --no-env flags.
        start
            .args(&args[1..])
            .env_clear()
            .envs(install_environment(environment))
            .envs(crate::quick::sources::proxy_env());
        ensure!(
            start.status()?.success(),
            "Micromamba couldn't install the read-counting tools. Open the job log for details."
        );
        ensure!(
            check(&target, pins),
            "The installed read-counting tools differ from the review."
        );
    }
    // Do not take the install-record lock while holding the exclusive usage
    // lease: a confirmed removal takes the locks in the other order.
    drop(use_lock);
    let current = lease(environment, true, true)?;
    let _record = record::lock(record_path, true)?;
    register_install(record_path, &target)?;
    Ok(current)
}

fn register(environment: &Path, record_path: &Path, target: &Path) -> Result<()> {
    if !owned_directory(environment) {
        return Ok(());
    }
    let _record = record::lock(record_path, true)?;
    let path = target.to_string_lossy();
    if record::load(record_path)?
        .iter()
        .any(|item| item.kind == record::READS_ENV && item.place == path)
    {
        return Ok(());
    }
    register_install(record_path, target)
}

fn register_install(record_path: &Path, target: &Path) -> Result<()> {
    // The install-record guard never waits for active readers during removal.
    if let Some(identity) = record::directory_identity(target) {
        record::add(
            record_path,
            [record::entry(
                record::READS_ENV,
                NAME,
                identity,
                &target.to_string_lossy(),
                "Micromamba",
                "Count bulk RNA-seq reads",
            )],
        )?;
    }
    Ok(())
}

pub(in crate::quick) fn removal_lease(prefix: &Path) -> Result<File> {
    let environment = prefix
        .ancestors()
        .nth(3)
        .context("The tools folder has moved.")?;
    lease(environment, false, false).context("A reads job is using these tools.")
}
