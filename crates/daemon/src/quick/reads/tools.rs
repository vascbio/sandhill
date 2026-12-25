//! Dedicated, exact environments. Micromamba's explicit file can only fetch
//! the reviewed archives and their necessary dependencies from the two
//! channels. `sandhill-rnaseq` counts reads the quick way; `sandhill-nextflow`
//! (Nextflow and Java) runs the full pipeline on servers.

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

pub(in crate::quick) const DIRECTORY: &str = "reads-tools";
const CHANNEL: &str = "https://conda.anaconda.org";
const MAMBA_DOWNLOAD_BYTES: u64 = 8_000_000;

/// One pinned environment: its name, folder in Sandhill's environment
/// folder, shipped pins, and the programs it must provide (relative to the
/// environment's prefix).
#[derive(Clone, Copy)]
pub(in crate::quick) struct Spec {
    pub name: &'static str,
    pub directory: &'static str,
    manifest: &'static LazyLock<Manifest>,
    addon: Option<&'static Addon>,
    requested: &'static [(&'static str, &'static str, &'static str)],
    /// What Sandhill installed it for, in the install record.
    reason: &'static str,
    /// The space row's purpose.
    pub purpose: &'static str,
    noun: &'static str,
    unsupported: &'static str,
    in_use: &'static str,
    taken: &'static str,
    no_space_check: &'static str,
    setting_up: &'static str,
    ready: &'static str,
    install_failed: &'static str,
    differs: &'static str,
    repair_step: &'static str,
    install_step: &'static str,
    probe: Option<fn(&Path) -> bool>,
}

type FinishAddon = fn(&Path, Option<&Path>) -> Result<()>;

struct Addon {
    base: &'static Spec,
    pins: &'static LazyLock<Manifest>,
    finish: Option<FinishAddon>,
}

#[derive(Deserialize)]
struct Manifest {
    platforms: HashMap<String, Pins>,
}

#[derive(Deserialize)]
struct Pins {
    download_bytes: u64,
    installed_bytes: u64,
    packages: Vec<String>,
    #[serde(default)]
    seconds: f64,
    #[serde(default)]
    estimated: bool,
}

static RNASEQ_PINS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../assets/quick/sandhill-rnaseq.json"))
        .expect("the shipped read-counting package pins")
});

static CELL_ADDITIONS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-rnaseq-cells.json"
    ))
    .expect("the shipped single-cell add-on pins")
});

static CELL_PINS: LazyLock<Manifest> = LazyLock::new(|| Manifest {
    platforms: CELL_ADDITIONS
        .platforms
        .iter()
        .map(|(platform, add)| {
            let base = &RNASEQ_PINS.platforms[platform];
            (
                platform.clone(),
                Pins {
                    download_bytes: base.download_bytes + add.download_bytes,
                    installed_bytes: base.installed_bytes + add.installed_bytes,
                    packages: base.packages.iter().chain(&add.packages).cloned().collect(),
                    seconds: 0.0,
                    estimated: false,
                },
            )
        })
        .collect(),
});

static NEXTFLOW_PINS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../assets/quick/sandhill-nextflow.json"))
        .expect("the shipped Nextflow package pins")
});

pub(in crate::quick) static RNASEQ: Spec = Spec {
    name: "sandhill-rnaseq",
    directory: DIRECTORY,
    manifest: &RNASEQ_PINS,
    addon: None,
    requested: &[
        ("fastp", "fastp", "bin/fastp"),
        ("Salmon", "salmon", "bin/salmon"),
        ("MultiQC", "multiqc", "bin/multiqc"),
        ("tximport", "bioconductor-tximport", "bin/Rscript"),
    ],
    reason: "Count bulk RNA-seq reads",
    purpose: "Read-counting tools",
    noun: "the counting tools",
    unsupported: "Read counting tools aren't offered on this device.",
    in_use: "A job is using or setting up the counting tools.",
    taken: "A different environment is using the sandhill-rnaseq folder.",
    no_space_check: "Sandhill couldn't check free space for the counting tools.",
    setting_up: "Setting up sandhill-rnaseq.",
    ready: "Ready for counting reads.",
    install_failed: "Micromamba couldn't install the read-counting tools. Open the job log for details.",
    differs: "The installed read-counting tools differ from the review.",
    repair_step: "Repair the dedicated read-counting tools",
    install_step: "Install the pinned tools and their dependencies",
    probe: None,
};

pub(in crate::quick) static CELL: Spec = Spec {
    manifest: &CELL_PINS,
    addon: Some(&Addon {
        base: &RNASEQ,
        pins: &CELL_ADDITIONS,
        finish: None,
    }),
    requested: &[
        ("simpleaf", "simpleaf", "bin/simpleaf"),
        ("alevin-fry", "alevin-fry", "bin/alevin-fry"),
        ("piscem", "piscem", "bin/piscem"),
        ("Matrix", "r-matrix", "lib/R/library/Matrix/DESCRIPTION"),
    ],
    reason: "Count single-cell RNA-seq reads",
    purpose: "Single-cell read-counting tools",
    noun: "the single-cell add-on",
    setting_up: "Setting up the single-cell add-on.",
    ready: "Ready for counting single-cell reads.",
    install_step: "Add simpleaf to count single-cell reads",
    ..RNASEQ
};

pub(super) fn cell_versions() -> Vec<ReadsToolVersion> {
    CELL.requested
        .iter()
        .filter_map(|(display, name, _)| {
            Some(ReadsToolVersion {
                name: (*display).into(),
                version: CELL.version_of(name)?,
            })
        })
        .collect()
}

pub(super) fn index_version(index: sandhill_proto::ReadsIndex) -> String {
    if index == sandhill_proto::ReadsIndex::SingleCell {
        CELL.version_of("piscem").expect("pinned piscem")
    } else {
        salmon_version()
    }
}

pub(in crate::quick) static NEXTFLOW: Spec = Spec {
    name: "sandhill-nextflow",
    directory: "nextflow-tools",
    manifest: &NEXTFLOW_PINS,
    addon: None,
    requested: &[
        ("Nextflow", "nextflow", "bin/nextflow"),
        ("Java", "openjdk", "lib/jvm/bin/java"),
    ],
    reason: "Run the full RNA-seq pipeline",
    purpose: "Nextflow and Java",
    noun: "Nextflow and Java",
    unsupported: "Nextflow and Java are offered on Intel or AMD Linux servers only.",
    in_use: "A job is using or setting up Nextflow and Java.",
    taken: "A different environment is using the sandhill-nextflow folder.",
    no_space_check: "Sandhill couldn't check free space for Nextflow and Java.",
    setting_up: "Setting up sandhill-nextflow.",
    ready: "Ready for the full pipeline.",
    install_failed: "Micromamba couldn't install Nextflow and Java. Open the job log for details.",
    differs: "The installed Nextflow and Java differ from the review.",
    repair_step: "Repair Nextflow and Java",
    install_step: "Install the pinned Nextflow, Java and their dependencies",
    probe: None,
};

static IMAGING_PINS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../assets/quick/sandhill-imaging.json"))
        .expect("the shipped microscope reader pins")
});

static IMAGING_CELL_ADDITIONS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-imaging-cells.json"
    ))
    .expect("the shipped InstanSeg pins")
});

static IMAGING_CLASSICAL_ADDITIONS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-imaging-classical.json"
    ))
    .expect("the shipped classical image tools")
});

static IMAGING_POSE_ADDITIONS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-imaging-cellpose.json"
    ))
    .expect("the shipped Cellpose pins")
});

fn with_additions(base: &Manifest, additions: &Manifest) -> Manifest {
    Manifest {
        platforms: additions
            .platforms
            .iter()
            .map(|(platform, extra)| {
                let base = &base.platforms[platform];
                let replaced = builds(extra);
                let packages = base
                    .packages
                    .iter()
                    .filter(|path| !replaced.contains_key(package(path).1))
                    .chain(&extra.packages)
                    .cloned()
                    .collect();
                (
                    platform.clone(),
                    Pins {
                        download_bytes: base.download_bytes + extra.download_bytes,
                        installed_bytes: base.installed_bytes + extra.installed_bytes,
                        packages,
                        seconds: base.seconds + extra.seconds,
                        estimated: base.estimated || extra.estimated,
                    },
                )
            })
            .collect(),
    }
}

static IMAGING_CELL_PINS: LazyLock<Manifest> =
    LazyLock::new(|| with_additions(&IMAGING_PINS, &IMAGING_CELL_ADDITIONS));
static IMAGING_CLASSICAL_PINS: LazyLock<Manifest> =
    LazyLock::new(|| with_additions(&IMAGING_PINS, &IMAGING_CLASSICAL_ADDITIONS));
static IMAGING_POSE_PINS: LazyLock<Manifest> =
    LazyLock::new(|| with_additions(&IMAGING_CELL_PINS, &IMAGING_POSE_ADDITIONS));

pub(in crate::quick) static IMAGING: Spec = Spec {
    name: "sandhill-imaging",
    directory: "imaging-tools",
    manifest: &IMAGING_PINS,
    addon: None,
    requested: &[
        ("Python", "python", "bin/python"),
        ("NumPy", "numpy", "bin/python"),
        ("SciPy", "scipy", "bin/python"),
        ("tifffile", "tifffile", "bin/python"),
        ("imagecodecs", "imagecodecs", "bin/python"),
        ("czifile", "czifile", "bin/python"),
        ("liffile", "liffile", "bin/python"),
        ("nd2", "nd2", "bin/python"),
        ("oirfile", "oirfile", "bin/python"),
        ("Zarr", "zarr", "bin/python"),
        ("Pillow", "pillow", "bin/python"),
    ],
    reason: "Read and check immunofluorescence images",
    purpose: "Microscope image readers",
    noun: "the microscope image readers",
    unsupported: "The readers are offered on Apple silicon and Intel or AMD Linux.",
    in_use: "A job is using or setting up the image readers.",
    taken: "A different environment is using the sandhill-imaging folder.",
    no_space_check: "Sandhill couldn't check free space for the image readers.",
    setting_up: "Setting up sandhill-imaging.",
    ready: "Ready to read microscope images.",
    install_failed: "Micromamba couldn't install the image readers. Open the job log for details.",
    differs: "The installed readers differ from the review or couldn't read a test image.",
    repair_step: "Repair the microscope image readers",
    install_step: "Install the pinned readers and their dependencies",
    probe: Some(crate::quick::images::probe),
};

pub(in crate::quick) static IMAGING_CELLS: Spec = Spec {
    manifest: &IMAGING_CELL_PINS,
    addon: Some(&Addon {
        base: &IMAGING,
        pins: &IMAGING_CELL_ADDITIONS,
        finish: Some(crate::quick::images::install_instanseg),
    }),
    requested: &[
        ("PyTorch", "pytorch", "bin/python"),
        ("scikit-image", "scikit-image", "bin/python"),
    ],
    reason: "Read microscope images and find cells with InstanSeg",
    purpose: "Find cells with InstanSeg",
    noun: "InstanSeg and PyTorch",
    ready: "Ready to find cells with InstanSeg.",
    differs: "The InstanSeg tools or model differ from the review.",
    repair_step: "Repair the pinned readers and InstanSeg tools",
    install_step: "Add the pinned PyTorch and InstanSeg tools",
    probe: Some(crate::quick::images::probe_instanseg),
    ..IMAGING
};

pub(in crate::quick) static IMAGING_CLASSICAL: Spec = Spec {
    manifest: &IMAGING_CLASSICAL_PINS,
    addon: Some(&Addon {
        base: &IMAGING,
        pins: &IMAGING_CLASSICAL_ADDITIONS,
        finish: None,
    }),
    requested: &[
        ("scikit-image", "scikit-image", "bin/python"),
        ("Shapely", "shapely", "bin/python"),
    ],
    reason: "Find and check cells with the classical image tools",
    purpose: "Classical cell finding",
    noun: "the classical image tools",
    ready: "Ready to find cells the classical way.",
    differs: "The classical image tools differ from the review.",
    repair_step: "Repair the pinned readers and classical image tools",
    install_step: "Add the pinned scikit-image and Shapely tools",
    probe: Some(crate::quick::images::probe_classical),
    ..IMAGING
};

pub(in crate::quick) static IMAGING_POSE: Spec = Spec {
    manifest: &IMAGING_POSE_PINS,
    addon: Some(&Addon {
        base: &IMAGING_CELLS,
        pins: &IMAGING_POSE_ADDITIONS,
        finish: Some(crate::quick::images::install_cellpose),
    }),
    requested: &[("torchvision", "torchvision", "bin/python")],
    reason: "Read microscope images and find cells with InstanSeg or Cellpose",
    purpose: "Find cells with Cellpose",
    noun: "Cellpose",
    ready: "Ready to find cells with Cellpose.",
    differs: "The Cellpose tools or model differ from the review.",
    repair_step: "Repair the pinned readers and cell-finding tools",
    install_step: "Add the pinned Cellpose tools",
    probe: Some(crate::quick::images::probe_cellpose),
    ..IMAGING
};

static IMAGING_BIOFORMATS_PINS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-imaging-bioformats.json"
    ))
    .expect("the shipped Bio-Formats Java pins")
});

static IMAGING_CUDA_PINS: LazyLock<Manifest> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-imaging-nvidia.json"
    ))
    .expect("the shipped NVIDIA imaging pins")
});

pub(in crate::quick) static IMAGING_BIOFORMATS: Spec = Spec {
    name: "sandhill-imaging-bioformats",
    directory: "imaging-bioformats-tools",
    manifest: &IMAGING_BIOFORMATS_PINS,
    requested: &[("Java", "openjdk", "lib/jvm/bin/java")],
    reason: "Read microscope images with Bio-Formats",
    purpose: "Bio-Formats fallback for microscope images",
    noun: "Bio-Formats tools",
    unsupported: "Bio-Formats is offered on Apple silicon and Intel or AMD Linux.",
    ready: "The pinned Bio-Formats Java runtime is ready.",
    differs: "The Java runtime differs from the reviewed packages.",
    repair_step: "Repair the pinned Bio-Formats runtime",
    install_step: "Add OpenJDK and its pinned dependencies",
    probe: None,
    ..IMAGING
};

pub(in crate::quick) static IMAGING_CUDA: Spec = Spec {
    name: "sandhill-imaging-nvidia",
    directory: "imaging-nvidia-tools",
    manifest: &IMAGING_CUDA_PINS,
    requested: &[
        ("PyTorch", "pytorch", "bin/python"),
        ("CUDA", "cuda-version", "bin/python"),
        ("cuDNN", "libcudnn", "bin/python"),
    ],
    reason: "Find cells with the reviewed NVIDIA runtime",
    purpose: "NVIDIA support for imaging",
    noun: "NVIDIA imaging tools",
    unsupported: "NVIDIA imaging is offered on Intel or AMD Linux.",
    ready: "The pinned NVIDIA imaging runtime is ready.",
    differs: "The NVIDIA runtime differs from the reviewed packages.",
    repair_step: "Repair the pinned NVIDIA runtime",
    install_step: "Add the reviewed CUDA and PyTorch packages",
    probe: Some(crate::quick::images::probe_cuda),
    ..IMAGING
};

pub(in crate::quick) fn imaging_measurements(
    finder: sandhill_proto::CellFinder,
) -> Option<(u64, u64, f64, bool)> {
    let pins = (match finder {
        sandhill_proto::CellFinder::Classical => &*IMAGING_CLASSICAL_ADDITIONS,
        sandhill_proto::CellFinder::InstanSeg => &*IMAGING_CELL_ADDITIONS,
        sandhill_proto::CellFinder::Cellpose => &*IMAGING_POSE_ADDITIONS,
    })
    .platforms
    .get(platform())?;
    Some((
        pins.download_bytes,
        pins.installed_bytes,
        pins.seconds,
        pins.estimated,
    ))
}

/// Every pinned environment, for Sandhill's Files and removal.
pub(in crate::quick) static ALL: [&Spec; 5] = [
    &RNASEQ,
    &NEXTFLOW,
    &IMAGING,
    &IMAGING_BIOFORMATS,
    &IMAGING_CUDA,
];

pub(in crate::quick) fn platform() -> &'static str {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "osx-arm64"
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        "linux-64"
    } else {
        ""
    }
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

fn own_path(path: &Path) -> bool {
    path.ancestors()
        .find(|parent| parent.symlink_metadata().is_ok())
        .is_some_and(|parent| parent.canonicalize().is_ok_and(|real| real == parent))
}

impl Spec {
    pub(in crate::quick) fn measurements(&self) -> Option<(u64, u64, f64, bool)> {
        self.pins().map(|pins| {
            (
                pins.download_bytes,
                pins.installed_bytes,
                pins.seconds,
                pins.estimated,
            )
        })
    }

    fn pins(&self) -> Option<&'static Pins> {
        let manifest: &'static Manifest = self.manifest;
        manifest.platforms.get(platform())
    }

    pub(in crate::quick) fn archives(&self, platform: &str) -> Option<&[String]> {
        self.manifest
            .platforms
            .get(platform)
            .map(|pins| pins.packages.as_slice())
    }

    pub(in crate::quick) fn supported(&self) -> bool {
        self.pins().is_some()
    }

    pub(in crate::quick) fn environment(&self) -> Result<PathBuf> {
        let home = install::home().context("Sandhill couldn't find the home folder.")?;
        // macOS spells some home folders in more than one way.
        Ok(home.canonicalize()?.join(OWN_FOLDER).join(self.directory))
    }

    pub(in crate::quick) fn prefix(&self, environment: &Path) -> PathBuf {
        environment.join("conda/envs").join(self.name)
    }

    fn managed(&self, environment: &Path) -> PathBuf {
        environment.join(format!(".{}-managed", self.name))
    }

    fn explicit(&self, environment: &Path) -> PathBuf {
        environment.join(format!("{}-explicit.txt", self.name))
    }

    fn download_extension(&self) -> String {
        format!(
            "{}-download",
            self.name.strip_prefix("sandhill-").unwrap_or(self.name)
        )
    }

    fn mamba(environment: &Path) -> PathBuf {
        let shared = environment.with_file_name("micromamba");
        if executable(&shared) && shared.canonicalize().is_ok_and(|path| path == shared) {
            shared
        } else {
            environment.join("micromamba")
        }
    }

    pub(in crate::quick) fn owned_directory(&self, path: &Path) -> bool {
        path.symlink_metadata().is_ok_and(|info| info.is_dir())
            && fs::read_to_string(self.managed(path)).is_ok_and(|text| text == self.name)
    }

    fn command(&self, environment: &Path, add: bool) -> Vec<String> {
        vec![
            Self::mamba(environment).to_string_lossy().into_owned(),
            if add { "install" } else { "create" }.into(),
            "--yes".into(),
            "--no-rc".into(),
            "--no-env".into(),
            "--root-prefix".into(),
            environment.join("conda").to_string_lossy().into_owned(),
            "--prefix".into(),
            self.prefix(environment).to_string_lossy().into_owned(),
            "--file".into(),
            self.explicit(environment).to_string_lossy().into_owned(),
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

    fn install_command(&self, environment: &Path, add: bool) -> String {
        let assignments = Self::install_environment(environment)
            .into_iter()
            .map(|(key, value)| format!("{key}={value}"));
        format!(
            "/usr/bin/env -i {} {}",
            install::quote(assignments),
            install::quote(self.command(environment, add))
        )
    }

    fn binaries(&self, prefix: &Path) -> bool {
        self.requested.iter().all(|&(_, name, program)| {
            if name == "r-matrix" {
                prefix.join(program).is_file()
            } else {
                executable(&prefix.join(program))
            }
        })
    }

    fn can_add(&self, prefix: &Path) -> bool {
        let Some(addon) = self.addon else {
            return false;
        };
        let (Some(base_pins), Some(combined_pins)) = (addon.base.pins(), self.pins()) else {
            return false;
        };
        if !addon.base.binaries(prefix) {
            return false;
        }
        let base = builds(base_pins);
        let combined = builds(combined_pins);
        record::conda_builds(prefix).is_ok_and(|installed| {
            base.keys().all(|name| installed.contains_key(name))
                && installed.iter().all(|(name, version)| {
                    base.get(name) == Some(version) || combined.get(name) == Some(version)
                })
        })
    }

    fn installation_pins(&self, add: bool) -> Option<&'static Pins> {
        if add {
            self.addon?.pins.platforms.get(platform())
        } else {
            self.pins()
        }
    }

    fn check(&self, prefix: &Path, pins: &Pins) -> bool {
        prefix.canonicalize().is_ok_and(|path| path == prefix)
            && self.binaries(prefix)
            && if self.directory == DIRECTORY && self.addon.is_none() {
                CELL.can_add(prefix)
            } else {
                self.addon.is_none_or(|addon| addon.base.binaries(prefix))
                    && record::conda_builds(prefix).is_ok_and(|installed| {
                        if self.directory == IMAGING.directory
                            && (self.addon.is_none() || std::ptr::eq(self, &IMAGING_CLASSICAL))
                        {
                            // Reader and classical checks also work with the
                            // already installed packages from a larger add-on.
                            let base = builds(pins);
                            let upgraded = IMAGING_POSE.pins().map(builds).unwrap_or_default();
                            base.keys().all(|name| installed.contains_key(name))
                                && installed.iter().all(|(name, build)| {
                                    base.get(name) == Some(build)
                                        || upgraded.get(name) == Some(build)
                                })
                        } else {
                            installed == builds(pins)
                        }
                    })
            }
            && self.probe.is_none_or(|probe| probe(prefix))
    }

    /// A pinned package's version, e.g. Salmon's or Nextflow's.
    pub(in crate::quick) fn version_of(&self, package_name: &str) -> Option<String> {
        let manifest: &'static Manifest = self.manifest;
        manifest.platforms.values().next().and_then(|pins| {
            pins.packages.iter().find_map(|path| {
                let (_, name, version, _) = package(path);
                (name == package_name).then(|| version.to_owned())
            })
        })
    }

    pub(in crate::quick) fn first_missing(&self, environment: &Path) -> Option<&'static str> {
        self.requested
            .iter()
            .find(|(_, name, program)| {
                *name != "r-matrix" && !executable(&self.prefix(environment).join(program))
            })
            .map(|(name, _, _)| *name)
    }

    pub(in crate::quick) fn plan(&self, environment: &Path) -> ReadsToolsPlan {
        let target = self.prefix(environment);
        let mut result = ReadsToolsPlan {
            name: self.name.into(),
            folder: target.to_string_lossy().into_owned(),
            tool: "Micromamba".into(),
            state: ReadsToolsState::Unsupported,
            packages: Vec::new(),
            steps: Vec::new(),
            download_bytes: 0,
            installed_bytes: 0,
        };
        let Some(pins) = self.pins() else {
            return result;
        };
        result.installed_bytes = pins.installed_bytes;
        for &(display, spec, _) in self.requested {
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
        let add = self.can_add(&target) && self.owned_directory(environment);
        let installed_addon = self.directory == IMAGING.directory
            && self.addon.is_some()
            && record::conda_builds(&target).is_ok_and(|installed| installed == builds(pins));
        result.state = if self.check(&target, pins) {
            ReadsToolsState::Ready
        } else if installed_addon || target.exists() && !add {
            ReadsToolsState::NeedsRepair
        } else {
            ReadsToolsState::NotInstalled
        };
        if result.state == ReadsToolsState::Ready {
            return result;
        }
        let installation = self.installation_pins(add).expect("supported tool pins");
        result.download_bytes = installation.download_bytes;
        result.installed_bytes = installation.installed_bytes;
        let mamba = Self::mamba(environment);
        if !executable(&mamba) {
            result.download_bytes += MAMBA_DOWNLOAD_BYTES;
            result.steps.push(SetupStep {
                what: "Get Sandhill's package installer".into(),
                command: own::download_mamba(
                    &mamba.with_extension(self.download_extension()),
                    platform(),
                ),
            });
        }
        result.steps.push(SetupStep {
            what: if result.state == ReadsToolsState::NeedsRepair {
                self.repair_step
            } else {
                self.install_step
            }
            .into(),
            command: self.install_command(environment, add),
        });
        result
    }

    pub(in crate::quick) fn review(&self, record_path: &Path) -> Result<ReadsToolsReview> {
        let environment = self.environment()?;
        let plan = self.plan(&environment);
        let path = Path::new(&plan.folder);
        let in_use = environment.is_dir() && self.lease(&environment, false, false).is_err();
        let bytes = super::reference::bytes(path).unwrap_or(0);
        let space = self.space(&environment, &plan).ok();
        let mut problems = Vec::new();
        match plan.state {
            ReadsToolsState::Unsupported => problems.push(self.unsupported.into()),
            ReadsToolsState::Ready => {}
            _ => {
                if in_use {
                    problems.push(self.in_use.into());
                }
                if !self.can_install(&environment) {
                    problems.push(self.taken.into());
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
                    problems.push(self.no_space_check.into());
                }
            }
        }
        let installed = if !in_use && self.owned_directory(&environment) {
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
        let differences = self
            .pins()
            .filter(|_| plan.state == ReadsToolsState::NeedsRepair)
            .map(|pins| self.differences(path, pins))
            .unwrap_or_default();
        let mut differences = differences;
        if differences.is_empty()
            && plan.state == ReadsToolsState::NeedsRepair
            && self.probe.is_some()
        {
            differences.push(ReadsToolDifference {
                name: if self.addon.is_some() {
                    "Cell tools check"
                } else {
                    "Reader check"
                }
                .into(),
                expected: Some(
                    if std::ptr::eq(self, &IMAGING_CLASSICAL) {
                        "scikit-image and Shapely can import."
                    } else if self.addon.is_some() {
                        "The pinned cell tools import and the local model matches its checksum."
                    } else {
                        "The readers can import and read a TIFF."
                    }
                    .into(),
                ),
                installed: None,
            });
        }
        let pinned_packages = self
            .pins()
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

    /// The disk row for making or repairing the environment.
    pub(in crate::quick) fn space(
        &self,
        environment: &Path,
        plan: &ReadsToolsPlan,
    ) -> Result<sandhill_proto::ReadsSpace> {
        super::plan::disk_space(environment, self.purpose, Self::needed(plan))
    }

    /// The package cache and the environment, plus the downloads.
    pub(in crate::quick) fn needed(plan: &ReadsToolsPlan) -> u64 {
        if plan.state == ReadsToolsState::Ready {
            0
        } else {
            plan.installed_bytes
                .saturating_mul(2)
                .saturating_add(plan.download_bytes)
        }
    }

    fn differences(&self, path: &Path, pins: &Pins) -> Vec<ReadsToolDifference> {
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
        if let Some((_, _, program)) = self.requested.iter().find(|(_, name, program)| {
            if *name == "r-matrix" {
                !path.join(program).is_file()
            } else {
                !executable(&path.join(program))
            }
        }) {
            notes.push(ReadsToolDifference {
                name: Path::new(program)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                expected: Some("An executable program".into()),
                installed: None,
            });
        }
        notes
    }

    pub(in crate::quick) fn standalone_install(
        &self,
        record_path: &Path,
        reviewed: &ReadsToolsPlan,
    ) -> Result<()> {
        self.standalone_install_from(record_path, reviewed, None)
    }

    pub(in crate::quick) fn standalone_install_from(
        &self,
        record_path: &Path,
        reviewed: &ReadsToolsPlan,
        local: Option<&Path>,
    ) -> Result<()> {
        let environment = self.environment()?;
        let current = self.plan(&environment);
        ensure!(
            current.state == ReadsToolsState::Ready
                || (current.folder == reviewed.folder
                    && current.packages == reviewed.packages
                    && current.download_bytes <= reviewed.download_bytes
                    && (current.state != ReadsToolsState::NeedsRepair
                        || reviewed.state == ReadsToolsState::NeedsRepair)),
            "The tools have changed. Review the setup again."
        );
        let _lease = self.ensure_from(&environment, record_path, true, local, || {
            let space = self.space(&environment, &current)?;
            ensure!(
                space.enough,
                "There is too little free space for {}.",
                self.noun
            );
            println!("{}", self.setting_up);
            Ok(())
        })?;
        println!("{}", self.ready);
        Ok(())
    }

    pub(in crate::quick) fn can_install(&self, environment: &Path) -> bool {
        let target = self.prefix(environment);
        if !own_path(&target) {
            return false;
        }
        if target.symlink_metadata().is_err() {
            return true;
        }
        target.symlink_metadata().is_ok_and(|info| info.is_dir())
            && self.owned_directory(environment)
    }

    pub(in crate::quick) fn lease(
        &self,
        environment: &Path,
        shared: bool,
        wait: bool,
    ) -> Result<File> {
        ensure!(
            own_path(environment),
            "The tools folder points to another location."
        );
        fs::create_dir_all(environment)?;
        let path = environment.join(format!(".{}-use.lock", self.name));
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

    pub(in crate::quick) fn ensure_installed(
        &self,
        environment: &Path,
        record_path: &Path,
        approved: bool,
        installing: impl FnOnce() -> Result<()>,
    ) -> Result<File> {
        self.ensure_from(environment, record_path, approved, None, installing)
    }

    fn ensure_from(
        &self,
        environment: &Path,
        record_path: &Path,
        approved: bool,
        local: Option<&Path>,
        installing: impl FnOnce() -> Result<()>,
    ) -> Result<File> {
        let pins = self.pins().context(self.unsupported)?;
        let target = self.prefix(environment);
        let current = self.lease(environment, true, true)?;
        if self.check(&target, pins) {
            self.register(environment, record_path, &target)?;
            return Ok(current);
        }
        drop(current);
        ensure!(approved, "Review the tools again before installing them.");
        // Use a separate exclusive installation lock so ready jobs can share
        // the prefix, and so a second installer checks again after waiting.
        let _install = install::lock(
            &environment.join(format!(".{}-install.lock", self.name)),
            true,
        )?;
        let use_lock = self.lease(environment, false, true)?;
        if !self.check(&target, pins) {
            installing()?;
            ensure!(
                self.can_install(environment),
                "A different environment is already using the {} folder.",
                self.name
            );
            ensure!(
                environment.canonicalize()? == environment,
                "The tools folder points to another location."
            );
            let add = self.can_add(&target) && self.owned_directory(environment);
            // Repair a partial or altered add-on by reinstalling its pinned
            // archives. Leave the approved bulk environment in place.
            if target.exists() && !add {
                fs::remove_dir_all(&target)?;
            }
            crate::files::write_atomic(&self.managed(environment), self.name.as_bytes())?;
            let finish = self.addon.and_then(|addon| addon.finish);
            let finish_only = finish.is_some()
                && add
                && record::conda_builds(&target).is_ok_and(|installed| installed == builds(pins))
                && self
                    .addon
                    .and_then(|addon| addon.base.probe)
                    .is_none_or(|probe| probe(&target));
            if !finish_only {
                let binary =
                    local.map_or_else(|| Self::mamba(environment), |root| root.join("micromamba"));
                if !executable(&binary) {
                    ensure!(
                        local.is_none(),
                        "The verified bundle is missing its installer."
                    );
                    let temporary = binary.with_extension(self.download_extension());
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
                let installation = self.installation_pins(add).context(self.unsupported)?;
                for pin in &installation.packages {
                    if let Some(root) = local {
                        let archive = pin.rsplit('/').next().context("Missing package name.")?;
                        let (name, md5) = archive
                            .split_once('#')
                            .context("Missing package checksum.")?;
                        let path = root.join("conda").join(name);
                        text.push_str(&crate::quick::images::transfer::file_url(&path));
                        text.push('#');
                        text.push_str(md5);
                    } else {
                        text.push_str(CHANNEL);
                        text.push('/');
                        text.push_str(pin);
                    }
                    text.push('\n');
                }
                crate::files::write_atomic(&self.explicit(environment), text.as_bytes())?;
                fs::create_dir_all(environment.join("home"))?;
                fs::create_dir_all(environment.join("tmp"))?;
                let args = self.command(environment, add);
                let mut start = Command::new(binary);
                // Micromamba's package extractor can invoke micromamba again. It
                // doesn't inherit the outer command's --no-rc or --no-env flags.
                start
                    .args(&args[1..])
                    .env_clear()
                    .envs(Self::install_environment(environment));
                if local.is_some() {
                    start.arg("--offline");
                } else {
                    start.envs(crate::quick::sources::proxy_env());
                }
                ensure!(start.status()?.success(), "{}", self.install_failed);
            }
            if let Some(finish) = finish {
                finish(&target, local)?;
            }
            ensure!(self.check(&target, pins), "{}", self.differs);
        }
        // Do not take the install-record lock while holding the exclusive usage
        // lease: a confirmed removal takes the locks in the other order.
        drop(use_lock);
        let current = self.lease(environment, true, true)?;
        let _record = record::lock(record_path, true)?;
        self.register_install(record_path, &target)?;
        Ok(current)
    }

    fn register(&self, environment: &Path, record_path: &Path, target: &Path) -> Result<()> {
        if !self.owned_directory(environment) {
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
        self.register_install(record_path, target)
    }

    fn register_install(&self, record_path: &Path, target: &Path) -> Result<()> {
        // The install-record guard never waits for active readers during removal.
        if let Some(identity) = record::directory_identity(target) {
            record::add(
                record_path,
                [record::entry(
                    record::READS_ENV,
                    self.name,
                    identity,
                    &target.to_string_lossy(),
                    "Micromamba",
                    self.reason,
                )],
            )?;
        }
        Ok(())
    }
}

pub(super) fn for_reads(single_cell: bool) -> &'static Spec {
    if single_cell { &CELL } else { &RNASEQ }
}

pub(super) fn environment() -> Result<PathBuf> {
    RNASEQ.environment()
}

pub(super) fn salmon_version() -> String {
    RNASEQ.version_of("salmon").expect("a Salmon pin")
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

pub(crate) fn review(record_path: &Path, single_cell: bool) -> Result<ReadsToolsReview> {
    for_reads(single_cell).review(record_path)
}

pub(in crate::quick) fn standalone_install(
    record_path: &Path,
    reviewed: &ReadsToolsPlan,
) -> Result<()> {
    let spec = if reviewed.is_single_cell() {
        &CELL
    } else {
        ALL.into_iter()
            .find(|spec| spec.name == reviewed.name)
            .context("Unknown read-counting tool set.")?
    };
    spec.standalone_install(record_path, reviewed)
}

/// The usage lease for removing a recorded environment, found by its prefix.
pub(in crate::quick) fn removal_lease(prefix: &Path) -> Result<File> {
    let environment = prefix
        .ancestors()
        .nth(3)
        .context("The tools folder has moved.")?;
    let name = prefix.file_name().and_then(|name| name.to_str());
    let spec = ALL
        .into_iter()
        .find(|spec| Some(spec.name) == name)
        .unwrap_or(&RNASEQ);
    spec.lease(environment, false, false)
        .context("A reads job is using these tools.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn quick_count_pins_salmon_one_on_mac_and_linux() {
        for platform in ["osx-arm64", "linux-64"] {
            assert_eq!(
                builds(&RNASEQ_PINS.platforms[platform])["salmon"].0,
                "1.12.1"
            );
        }
    }

    #[test]
    fn quick_count_offers_repair_for_salmon_two() {
        let folder = crate::quick::test_common::tempdir().unwrap();
        let environment = folder.path().canonicalize().unwrap();
        let prefix = RNASEQ.prefix(&environment);
        let metadata = prefix.join("conda-meta");
        fs::create_dir_all(&metadata).unwrap();
        fs::write(RNASEQ.managed(&environment), RNASEQ.name).unwrap();
        for (_, _, program) in RNASEQ.requested {
            let path = prefix.join(program);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let Some(pins) = RNASEQ.pins() else {
            sandhill_proto::skips::test(format!("no {} for this platform", RNASEQ.name));
            return;
        };
        let expected = builds(pins);
        for (name, (version, build)) in &expected {
            fs::write(
                metadata.join(format!("{name}-{version}-{build}.json")),
                "{}",
            )
            .unwrap();
        }
        assert_eq!(RNASEQ.plan(&environment).state, ReadsToolsState::Ready);
        let (version, build) = &expected["salmon"];
        fs::rename(
            metadata.join(format!("salmon-{version}-{build}.json")),
            metadata.join("salmon-2.12.0-fixture_0.json"),
        )
        .unwrap();
        assert_eq!(
            RNASEQ.plan(&environment).state,
            ReadsToolsState::NeedsRepair
        );
        assert_eq!(
            RNASEQ.differences(&prefix, pins),
            vec![ReadsToolDifference {
                name: "salmon".into(),
                expected: Some(format!("{version}={build}")),
                installed: Some("2.12.0=fixture_0".into()),
            }]
        );
    }
}
