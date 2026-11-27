//! The Python single-cell Guide's package pin and readiness checks.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    GuidedOmicverseCompatibility, GuidedPythonKernel, GuidedPythonMeasurements, GuidedPythonPin,
    GuidedPythonPinProblem, GuidedPythonPinState, GuidedPythonReadiness, GuidedScCodaState,
    NewRuntime, OmicversePrivacy, PlannedPackage, RuntimeInstallDetails, RuntimePlan,
};
use serde::{Deserialize, Serialize};

use super::{
    guided_openmp::SharedOpenmp, guided_sccoda, install, own, python, record, sources::Sources,
};
use crate::kernelspecs::{self, Found, Search};

pub(super) const NAME: &str = "sandhill-omicverse";
pub(super) const MADE_REASON: &str =
    "Made for the guided single-cell analysis in Python with conda-forge and PyPI";
pub(super) const TESTED: &str = "2.4.3";
pub(super) const PRIVACY_LINE: &str = "Sandhill sets up a block for OmicVerse’s known location lookup and usage report in every Python session it starts.";
const PACKAGES: &[&str] = &[
    "omicverse",
    "scanpy",
    "anndata",
    "numpy",
    "pandas",
    "scipy",
    "h5py",
    "pyscdblfinder",
    "pydeseq2",
];

#[derive(Deserialize)]
struct Lock {
    pip: Vec<String>,
    platforms: std::collections::BTreeMap<String, Platform>,
}

#[derive(Deserialize)]
struct Platform {
    conda: Vec<String>,
    openmp: SharedOpenmp,
    #[serde(flatten)]
    measurements: GuidedPythonMeasurements,
}

static LOCK: LazyLock<Lock> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../assets/quick/sandhill-omicverse.json"))
        .expect("the shipped OmicVerse package list")
});

fn platform_name() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("osx-arm64"),
        ("linux", "x86_64") => Some("linux-64"),
        _ => None,
    }
}

fn platform() -> Option<&'static Platform> {
    LOCK.platforms.get(platform_name()?)
}

fn pip_parts(spec: &str) -> (&str, &str) {
    let (name, version) = spec.split_once("==").expect("an exact PyPI pin");
    (name.split('[').next().unwrap_or(name), version)
}

fn packages(
    conda: &[String],
    pip: &[String],
    openmp: Option<&SharedOpenmp>,
) -> Vec<PlannedPackage> {
    conda
        .iter()
        .map(|spec| {
            let mut parts = spec.split('=');
            PlannedPackage {
                name: parts.next().expect("a conda package name").into(),
                version: parts.next().map(str::to_owned),
                source: "conda-forge".into(),
                spec: spec.clone(),
            }
        })
        .chain(pip.iter().map(|spec| {
            let (name, version) = pip_parts(spec);
            let linked = openmp.filter(|openmp| name == openmp.package);
            PlannedPackage {
                name: name.into(),
                version: Some(version.into()),
                source: if let Some(openmp) = linked {
                    format!(
                        "PyPI, linked to conda-forge’s {} in this environment",
                        openmp.provider
                    )
                } else {
                    "PyPI".into()
                },
                spec: spec.clone(),
            }
        }))
        .collect()
}

fn matches_pin(probe: &python::PythonPackages, platform: &Platform) -> bool {
    let meta = probe.prefix.join("conda-meta");
    probe.prefix.file_name().is_some_and(|name| name == NAME)
        && probe.privacy == OmicversePrivacy::Reviewed
        && PACKAGES
            .iter()
            .all(|name| probe.packages.contains_key(*name))
        && LOCK.pip.iter().all(|spec| {
            let (name, version) = pip_parts(spec);
            probe.packages.get(name).is_some_and(|v| v == version)
        })
        && platform.conda.iter().all(|spec| {
            let file = format!("{}.json", spec.replace('=', "-"));
            meta.join(file).is_file()
        })
        && platform.openmp.check(&probe.prefix).is_ok()
}

fn probe_names() -> Vec<&'static str> {
    let mut names = PACKAGES.to_vec();
    names.extend(
        LOCK.pip
            .iter()
            .chain(&guided_sccoda::LOCK.pip)
            .map(|spec| pip_parts(spec).0),
    );
    names.sort_unstable();
    names.dedup();
    names
}

fn probe(found: &Found, search: &Search) -> Option<python::PythonPackages> {
    python::inspect_omicverse(&found.dir.kernelspec, search, &probe_names(), TESTED)
}

fn pin_folders(search: &Search) -> Vec<PathBuf> {
    let mut folders: Vec<_> = kernelspecs::conda_envs(search)
        .into_iter()
        .filter(|prefix| kernelspecs::conda_name(prefix) == NAME)
        .collect();
    folders.sort_unstable();
    folders
}

/// A name or a match with the pin does not give Sandhill permission to
/// rewrite a Python environment. Only the dedicated install records do.
pub(super) fn can_repair(record_path: &Path, prefix: &Path) -> bool {
    prefix.is_absolute()
        && prefix.file_name().is_some_and(|name| name == NAME)
        && prefix.symlink_metadata().is_ok_and(|m| m.is_dir())
        && prefix
            .join("conda-meta")
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir())
        && record::load(record_path).is_ok_and(|entries| {
            entries.iter().any(|entry| {
                entry.kind == record::PYTHON_ENV
                    && entry.name == NAME
                    && entry.tool == "conda"
                    && entry.reason == MADE_REASON
                    && Path::new(&entry.place) == prefix
            })
        })
}

fn repair_target(search: &Search, record_path: &Path) -> Option<PathBuf> {
    pin_folders(search)
        .into_iter()
        .find(|prefix| can_repair(record_path, prefix))
}

fn package_problems(
    prefix: &Path,
    conda_specs: &[String],
    pip_specs: &[String],
    openmp: Option<&SharedOpenmp>,
    probe: Option<&python::PythonPackages>,
) -> Vec<GuidedPythonPinProblem> {
    let conda = record::conda_builds(prefix).unwrap_or_default();
    let conda_problems = conda_specs.iter().filter_map(|spec| {
        let (name, rest) = spec.split_once('=').expect("a conda package name");
        let (expected, build) = rest.split_once('=').expect("an exact conda pin");
        let got = conda.get(name);
        (got.is_none_or(|(version, installed_build)| {
            version != expected || installed_build != build
        }))
        .then(|| GuidedPythonPinProblem {
            package: name.into(),
            expected: expected.into(),
            installed: got.map(|(version, _)| version.clone()),
            expected_build: Some(build.into()),
            installed_build: got.map(|(_, build)| build.clone()),
        })
    });
    let pip_problems = pip_specs.iter().filter_map(|spec| {
        let (name, expected) = pip_parts(spec);
        let installed = match probe {
            Some(probe) => probe.packages.get(name).cloned(),
            None => record::python_version(prefix, name),
        };
        let wrong_version = installed.as_deref() != Some(expected);
        let wrong_openmp =
            openmp.filter(|openmp| name == openmp.package && openmp.check(prefix).is_err());
        (wrong_version || wrong_openmp.is_some()).then(|| GuidedPythonPinProblem {
            package: name.into(),
            expected: expected.into(),
            installed,
            expected_build: wrong_openmp
                .map(|openmp| format!("uses conda-forge’s {}", openmp.provider)),
            installed_build: wrong_openmp.map(|_| "OpenMP needs Repair".into()),
        })
    });
    conda_problems.chain(pip_problems).collect()
}

fn sccoda_problems(
    prefix: &Path,
    probe: Option<&python::PythonPackages>,
) -> Vec<GuidedPythonPinProblem> {
    let lock = &*guided_sccoda::LOCK;
    package_problems(prefix, &lock.conda, &lock.pip, None, probe)
}

fn sccoda_state(
    exact: bool,
    requested: bool,
    problems: &[GuidedPythonPinProblem],
) -> GuidedScCodaState {
    if requested && !problems.is_empty() {
        GuidedScCodaState::NeedsAttention
    } else if !exact {
        GuidedScCodaState::Unavailable
    } else if problems.is_empty() {
        GuidedScCodaState::Ready
    } else {
        GuidedScCodaState::NotInstalled
    }
}

fn as_kernel(
    found: &Found,
    probe: Option<&python::PythonPackages>,
    pinned: bool,
) -> GuidedPythonKernel {
    let python_version = probe.map(|p| p.python_version.clone());
    let environment = found.env.clone();
    let display_name = sandhill_proto::kernel_label(
        "python",
        python_version.as_deref(),
        environment.as_deref(),
        None,
    );
    GuidedPythonKernel {
        kernel: found.dir.kernel_name.clone(),
        environment,
        python_version,
        display_name,
        pinned,
        omicverse_version: probe.and_then(|p| p.packages.get("omicverse").cloned()),
        compatibility: probe.map_or(GuidedOmicverseCompatibility::Unchecked, |p| p.compatibility),
        missing_packages: probe.map_or_else(Vec::new, |p| {
            PACKAGES
                .iter()
                .filter(|&&name| !p.packages.contains_key(name))
                .map(|&name| name.to_owned())
                .collect()
        }),
        package_versions: probe.map_or_else(Default::default, |p| {
            PACKAGES
                .iter()
                .filter_map(|&name| p.packages.get(name).map(|v| (name.to_owned(), v.clone())))
                .collect()
        }),
        omicverse_privacy: probe.map_or(OmicversePrivacy::ProtectionNotConfirmed, |p| p.privacy),
    }
}

fn is_python(found: &Found) -> bool {
    crate::cells::normalize_language(&found.dir.kernelspec.language) == "python"
}

pub(crate) fn readiness(
    search: &Search,
    record_path: &Path,
    kernel: Option<&str>,
) -> GuidedPythonReadiness {
    use GuidedPythonPinState::*;
    let platform = platform();
    let repair = repair_target(search, record_path);
    let installed = repair
        .clone()
        .or_else(|| pin_folders(search).into_iter().next());
    let folder = installed
        .clone()
        .or_else(|| python::find_tool(search).map(|(_, root)| root.join("envs").join(NAME)));
    let found: Vec<_> = kernelspecs::discover(search)
        .into_iter()
        .filter(is_python)
        .collect();
    let pinned = installed.as_deref().and_then(|prefix| {
        found.iter().find(|k| {
            !k.duplicate
                && kernelspecs::program(&k.dir.kernelspec, search)
                    .and_then(|path| path.parent()?.parent().map(Path::to_path_buf))
                    .is_some_and(|at| kernelspecs::canonical(&at) == kernelspecs::canonical(prefix))
        })
    });
    let probe_pin = pinned.and_then(|found| probe(found, search));
    let exact = probe_pin
        .as_ref()
        .zip(platform)
        .is_some_and(|(probe, platform)| matches_pin(probe, platform));
    let mut problems =
        installed
            .as_deref()
            .zip(platform)
            .map_or_else(Vec::new, |(prefix, platform)| {
                package_problems(
                    prefix,
                    &platform.conda,
                    &LOCK.pip,
                    Some(&platform.openmp),
                    probe_pin.as_ref(),
                )
            });
    let sccoda = installed
        .as_deref()
        .map_or(GuidedScCodaState::Unavailable, |prefix| {
            let requested = guided_sccoda::requested(prefix);
            let addon = sccoda_problems(prefix, probe_pin.as_ref());
            let state = sccoda_state(exact, requested, &addon);
            if requested {
                problems.extend(addon);
            }
            state
        });
    let state = match (platform, &installed, exact && problems.is_empty()) {
        (None, _, _) => UnsupportedPlatform,
        (Some(_), None, _) => NotMade,
        (Some(_), Some(_), true) => Ready,
        (Some(_), Some(_), false) => NeedsAttention,
    };
    let selected = match kernel {
        None => pinned.map(|found| as_kernel(found, probe_pin.as_ref(), exact)),
        Some(id) => found.iter().find(|k| k.dir.kernel_name == id).map(|found| {
            if pinned.is_some_and(|p| p.dir.kernel_name == id) {
                return as_kernel(found, probe_pin.as_ref(), exact);
            }
            let inspected = probe(found, search);
            let pinned = inspected
                .as_ref()
                .zip(platform)
                .is_some_and(|(probe, platform)| matches_pin(probe, platform));
            as_kernel(found, inspected.as_ref(), pinned)
        }),
    };
    GuidedPythonReadiness {
        pinned: GuidedPythonPin {
            name: NAME.into(),
            folder: folder.map(|p| p.to_string_lossy().into_owned()),
            kernel: pinned.map(|k| k.dir.kernel_name.clone()),
            state,
            packages: platform
                .map_or_else(Vec::new, |p| packages(&p.conda, &LOCK.pip, Some(&p.openmp))),
            measurements: platform.map(|p| p.measurements),
            can_repair: repair.is_some() && platform.is_some(),
            sccoda,
            problems,
        },
        selected,
    }
}

#[derive(Serialize)]
pub(crate) struct RunContext {
    pub tested: &'static str,
    pub pinned_prefix: Option<PathBuf>,
    pub protection_confirmed: bool,
    pub needs_openmp_repair: bool,
    pub sccoda: GuidedScCodaState,
    pub shared_pin_name: bool,
    pub made_by_sandhill: bool,
}

pub(crate) fn run_context(search: &Search, record: &Path, kernel: &str) -> RunContext {
    let inspected = kernelspecs::discover(search)
        .into_iter()
        .find(|found| found.dir.kernel_name == kernel && is_python(found))
        .and_then(|found| probe(&found, search));
    let pinned = inspected
        .as_ref()
        .filter(|p| platform().is_some_and(|platform| matches_pin(p, platform)));
    let sccoda = pinned.map_or(GuidedScCodaState::Unavailable, |probe| {
        sccoda_state(
            true,
            guided_sccoda::requested(&probe.prefix),
            &sccoda_problems(&probe.prefix, Some(probe)),
        )
    });
    let shared_pin_name = inspected.as_ref().is_some_and(|probe| {
        probe.prefix.file_name().is_some_and(|name| name == NAME) && pin_folders(search).len() > 1
    });
    RunContext {
        tested: TESTED,
        protection_confirmed: inspected
            .as_ref()
            .is_some_and(|p| p.privacy != OmicversePrivacy::ProtectionNotConfirmed),
        needs_openmp_repair: inspected
            .as_ref()
            .zip(platform())
            .is_some_and(|(p, platform)| {
                p.prefix.file_name().is_some_and(|name| name == NAME)
                    && platform.openmp.check(&p.prefix).is_err()
            }),
        pinned_prefix: pinned.map(|probe| probe.prefix.clone()),
        sccoda,
        shared_pin_name,
        made_by_sandhill: shared_pin_name
            && inspected
                .as_ref()
                .is_some_and(|probe| can_repair(record, &probe.prefix)),
    }
}

/// Fills the existing ask-first runtime review. The worker runs these
/// commands after approval and rechecks that the prefix is still free.
pub(super) fn install_plan(
    search: &Search,
    record_path: &Path,
    sources: &Sources,
    plan: &mut RuntimePlan,
) -> Result<String> {
    let platform = platform()
        .context("Sandhill's OmicVerse package list is for Apple-silicon Macs and x86-64 Linux.")?;
    let repair = plan.runtime == NewRuntime::GuidedOmicverseRepair;
    let add_sccoda = plan.runtime == NewRuntime::GuidedOmicverseScCoda;
    let (tool, root) = python::find_tool(search)
        .context("mamba or conda isn't on this computer. Install Miniforge first.")?;
    let folder = if add_sccoda {
        let folder = repair_target(search, record_path)
            .context("Make sandhill-omicverse in Sandhill before adding scCODA.")?;
        let probe = checked_addon_base(&folder, platform)?;
        ensure!(
            !sccoda_problems(&folder, Some(&probe)).is_empty(),
            "sandhill-omicverse already has the scCODA add-on."
        );
        folder
    } else if repair {
        repair_target(search, record_path)
            .context("Sandhill can repair only the sandhill-omicverse environment it made.")?
    } else {
        ensure!(
            pin_folders(search).is_empty(),
            "{NAME} already exists on this computer."
        );
        root.join("envs").join(NAME)
    };
    let prefix = folder
        .to_str()
        .context("The environment's path cannot be read.")?;
    ensure!(
        !prefix.chars().any(char::is_whitespace),
        "mamba and conda can't use a folder whose path has spaces."
    );
    ensure!(
        repair || add_sccoda || folder.symlink_metadata().is_err(),
        "{prefix} already exists."
    );
    plan.tool = tool.to_string_lossy().into_owned();
    plan.folder = prefix.into();
    let channel = sources.channel("conda-forge");
    let mut conda_args = vec![
        "env",
        "CONDA_CREATE_DEFAULT_PACKAGES=",
        &plan.tool,
        if repair || add_sccoda {
            "install"
        } else {
            "create"
        },
        "-y",
        "-p",
        prefix,
        "-c",
        &channel,
        "--override-channels",
        "--no-pin",
    ];
    if repair {
        conda_args.push("--force-reinstall");
    } else if add_sccoda {
        conda_args.push("--freeze-installed");
    }
    let with_sccoda = add_sccoda || repair && guided_sccoda::requested(&folder);
    let base_conda = if add_sccoda { &[][..] } else { &platform.conda };
    let base_pip = if add_sccoda { &[][..] } else { &LOCK.pip };
    let extras = with_sccoda.then_some(&*guided_sccoda::LOCK);
    let conda = install::quote(
        conda_args.into_iter().chain(
            base_conda
                .iter()
                .chain(extras.into_iter().flat_map(|lock| &lock.conda))
                .map(String::as_str),
        ),
    );
    let python = format!("{prefix}/bin/python");
    let mut pip_args = vec![
        "env",
        "PIP_CONFIG_FILE=/dev/null",
        &python,
        "-I",
        "-m",
        "pip",
        "--isolated",
        "--disable-pip-version-check",
        "install",
        "--no-cache-dir",
        "--no-deps",
        "--only-binary=:all:",
    ];
    if repair {
        pip_args.push("--force-reinstall");
    }
    let pip = install::quote(
        pip_args.into_iter().chain(sources.pip_index()).chain(
            base_pip
                .iter()
                .chain(extras.into_iter().flat_map(|lock| &lock.pip))
                .map(String::as_str),
        ),
    );
    let addon_measurements = extras
        .and_then(|lock| lock.platforms.get(platform_name()?))
        .copied();
    let measurements = if add_sccoda {
        addon_measurements.context("There is no scCODA add-on for this platform.")?
    } else if let Some(addon) = addon_measurements {
        let base = platform.measurements;
        GuidedPythonMeasurements {
            download_bytes: base.download_bytes + addon.download_bytes,
            installed_bytes: base
                .installed_bytes
                .zip(addon.installed_bytes)
                .map(|(a, b)| a + b),
            install_seconds: base
                .install_seconds
                .zip(addon.install_seconds)
                .map(|(a, b)| a + b),
        }
    } else {
        platform.measurements
    };
    let mut reviewed_packages = packages(base_conda, base_pip, Some(&platform.openmp));
    if let Some(extras) = extras {
        reviewed_packages.extend(packages(&extras.conda, &extras.pip, None));
    }
    let reason = if add_sccoda {
        "Add scCODA with pertpy and CPU JAX to test changes in cell-type shares. The existing sandhill-omicverse versions stay as they are.".into()
    } else {
        format!(
            "{} Sandhill then links {} to the OpenMP library from conda-forge’s {} in this environment.{}",
            if repair {
                "Restore the exact package versions Sandhill tested for the guided single-cell analysis in Python."
            } else {
                "For the guided single-cell analysis in Python."
            },
            platform.openmp.package,
            platform.openmp.provider,
            if with_sccoda {
                " This repair also restores the scCODA add-on."
            } else {
                ""
            },
        )
    };
    plan.download_mb = Some(measurements.download_bytes.div_ceil(1_000_000));
    plan.details = Some(RuntimeInstallDetails {
        commands: vec![conda.clone(), pip.clone()],
        packages: reviewed_packages,
        measurements,
        free_mb: own::free_mb(&folder).ok(),
        reason,
        privacy: PRIVACY_LINE.into(),
    });
    Ok(format!("{conda} && {pip}"))
}

fn probe_prefix(prefix: &Path) -> Option<python::PythonPackages> {
    let spec = jupyter_protocol::JupyterKernelspec {
        argv: vec![
            prefix.join("bin/python").to_str()?.to_owned(),
            "-I".into(),
            "-m".into(),
            "ipykernel_launcher".into(),
        ],
        display_name: NAME.into(),
        language: "python".into(),
        metadata: None,
        interrupt_mode: None,
        env: None,
    };
    python::inspect_omicverse(&spec, &Search::from_env(), &probe_names(), TESTED)
}

pub(super) fn finish_install(prefix: &Path) -> Result<()> {
    let platform = platform().context("There is no sandhill-omicverse pin for this platform.")?;
    platform.openmp.link(prefix)?;
    // Read the package list without importing anything from the environment.
    ensure!(
        probe_prefix(prefix).is_some_and(|probe| matches_pin(&probe, platform)),
        "{NAME} was made, but some packages differ from Sandhill's list."
    );
    Ok(())
}

pub(super) fn repair(record_path: &Path, plan: &RuntimePlan) -> Result<()> {
    let prefix = Path::new(&plan.folder);
    ensure!(
        can_repair(record_path, prefix),
        "This is no longer the sandhill-omicverse environment Sandhill made."
    );
    let commands = &plan
        .details
        .as_ref()
        .context("The repair commands are missing.")?
        .commands;
    let [conda, pip] = commands.as_slice() else {
        anyhow::bail!("The repair commands are missing.");
    };
    install::run_command(conda)?;
    let canonical = prefix.canonicalize()?;
    ensure!(
        prefix
            .join("bin/python")
            .canonicalize()
            .is_ok_and(|path| path.starts_with(&canonical))
            && probe_prefix(prefix)
                .is_some_and(|probe| kernelspecs::canonical(&probe.prefix) == canonical),
        "The repaired Python does not run inside sandhill-omicverse. The pip command did not run."
    );
    install::run_command(pip)?;
    finish_install(prefix)?;
    if guided_sccoda::requested(prefix) {
        check_addon(prefix)?;
    }
    Ok(())
}

fn checked_addon_base(prefix: &Path, platform: &Platform) -> Result<python::PythonPackages> {
    let canonical = prefix.canonicalize()?;
    ensure!(
        prefix
            .join("bin/python")
            .canonicalize()
            .is_ok_and(|path| path.starts_with(&canonical)),
        "The Python program for sandhill-omicverse must be inside its environment."
    );
    probe_prefix(prefix)
        .filter(|probe| {
            kernelspecs::canonical(&probe.prefix) == canonical && matches_pin(probe, platform)
        })
        .context("Use Check and Repair on sandhill-omicverse before adding scCODA.")
}

fn check_addon(prefix: &Path) -> Result<()> {
    let problems = sccoda_problems(prefix, probe_prefix(prefix).as_ref());
    ensure!(
        problems.is_empty(),
        "Use Check and Repair for the scCODA add-on: {}.",
        problems
            .iter()
            .map(|problem| problem.package.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(())
}

pub(super) fn add_sccoda(record_path: &Path, plan: &RuntimePlan) -> Result<()> {
    let prefix = Path::new(&plan.folder);
    ensure!(
        can_repair(record_path, prefix),
        "This is no longer the sandhill-omicverse environment Sandhill made."
    );
    let platform = platform().context("There is no scCODA add-on for this platform.")?;
    checked_addon_base(prefix, platform)?;
    let commands = &plan
        .details
        .as_ref()
        .context("The scCODA install commands are missing.")?
        .commands;
    let [conda, pip] = commands.as_slice() else {
        anyhow::bail!("The scCODA install commands are missing.");
    };
    guided_sccoda::record_choice(prefix)?;
    install::run_command(conda)?;
    checked_addon_base(prefix, platform)?;
    install::run_command(pip)?;
    checked_addon_base(prefix, platform)?;
    check_addon(prefix)
}
