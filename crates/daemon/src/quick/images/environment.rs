//! Reviewed additions to the microscope environment. Inference only sees a
//! checksum-verified local file, never a model name that could fetch weights.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    CellFinder, ImageModelReview, ImageToolsBundleTarget, ImageToolsPlatform,
    ImagingCellToolsReview, PlannedPackage, ReadsToolsPlan, ReadsToolsState, SetupStep,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::quick::reads::tools::{
    self, IMAGING, IMAGING_BIOFORMATS, IMAGING_CELLS, IMAGING_CLASSICAL, IMAGING_CUDA,
    IMAGING_POSE, Spec,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Tools {
    Readers,
    Classical,
    InstanSeg,
    Cellpose,
    BioFormats,
    Nvidia,
}

#[derive(Deserialize)]
struct Wheel {
    name: String,
    version: String,
    licence: String,
    url: String,
}

#[derive(Deserialize)]
struct Model {
    name: String,
    version: String,
    licence: String,
    path: String,
    url: String,
    bytes: u64,
    sha256: String,
    weights_sha256: String,
}

#[derive(Deserialize)]
struct Platform {
    pip: Vec<Wheel>,
}

#[derive(Deserialize)]
struct Lock {
    model: Model,
    platforms: BTreeMap<String, Platform>,
}

static CELLS: LazyLock<Lock> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-imaging-cells.json"
    ))
    .expect("the shipped InstanSeg model and wheel pins")
});

static POSE: LazyLock<Lock> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../assets/quick/sandhill-imaging-cellpose.json"
    ))
    .expect("the shipped Cellpose model and wheel pins")
});

impl Tools {
    pub(crate) fn for_finder(finder: CellFinder) -> Self {
        match finder {
            CellFinder::InstanSeg => Self::InstanSeg,
            CellFinder::Cellpose => Self::Cellpose,
            CellFinder::Classical => Self::Classical,
        }
    }

    fn finder(self) -> Option<CellFinder> {
        match self {
            Self::Readers | Self::BioFormats | Self::Nvidia => None,
            Self::Classical => Some(CellFinder::Classical),
            Self::InstanSeg => Some(CellFinder::InstanSeg),
            Self::Cellpose => Some(CellFinder::Cellpose),
        }
    }

    pub(crate) fn bundle_target(self) -> Option<ImageToolsBundleTarget> {
        let platform = match tools::platform() {
            "osx-arm64" => ImageToolsPlatform::MacArm64,
            "linux-64" => ImageToolsPlatform::Linux64,
            _ => return None,
        };
        Some(ImageToolsBundleTarget {
            platform,
            finder: self.finder()?,
        })
    }

    pub(super) fn wheel_urls(self, platform: &str) -> impl Iterator<Item = &'static str> {
        self.locks()
            .iter()
            .filter_map(move |lock| lock.platforms.get(platform))
            .flat_map(|platform| platform.pip.iter().map(|wheel| wheel.url.as_str()))
    }

    pub(super) fn model_archives(
        self,
    ) -> impl Iterator<Item = (&'static str, &'static str, &'static str, u64)> {
        self.locks().iter().map(|lock| {
            let model = &lock.model;
            (
                model.path.as_str(),
                model.url.as_str(),
                model.sha256.as_str(),
                model.bytes,
            )
        })
    }

    pub(crate) fn active() -> Result<Self> {
        let environment = IMAGING.environment()?;
        if !IMAGING.prefix(&environment).is_dir() {
            return Ok(Self::Readers);
        }
        Ok([Self::Cellpose, Self::InstanSeg, Self::Classical]
            .into_iter()
            .find(|tools| {
                std::fs::read_to_string(tools.choice(&environment))
                    .is_ok_and(|choice| choice.trim() == "requested")
            })
            .unwrap_or(Self::Readers))
    }

    fn choice(self, environment: &Path) -> PathBuf {
        environment.join(match self {
            Self::Readers => ".sandhill-imaging-managed",
            Self::Classical => ".classical-requested",
            Self::InstanSeg => ".instanseg-requested",
            Self::Cellpose => ".cellpose-requested",
            Self::BioFormats | Self::Nvidia => unreachable!("independent environments"),
        })
    }

    pub(super) fn spec(self) -> &'static Spec {
        match self {
            Self::Readers => &IMAGING,
            Self::Classical => &IMAGING_CLASSICAL,
            Self::InstanSeg => &IMAGING_CELLS,
            Self::Cellpose => &IMAGING_POSE,
            Self::BioFormats => &IMAGING_BIOFORMATS,
            Self::Nvidia => &IMAGING_CUDA,
        }
    }

    fn locks(self) -> &'static [&'static LazyLock<Lock>] {
        static CELL_LOCKS: [&LazyLock<Lock>; 1] = [&CELLS];
        static POSE_LOCKS: [&LazyLock<Lock>; 2] = [&CELLS, &POSE];
        match self {
            Self::Readers | Self::Classical | Self::BioFormats | Self::Nvidia => &[],
            Self::InstanSeg => &CELL_LOCKS,
            Self::Cellpose => &POSE_LOCKS,
        }
    }

    fn lock(self) -> Option<&'static Lock> {
        self.locks().last().map(|lock| &***lock)
    }

    pub(crate) fn review(self, record: &Path) -> Result<(ImagingCellToolsReview, Self)> {
        if matches!(self, Self::BioFormats | Self::Nvidia) {
            return super::addons::review(self, record);
        }
        let active = Self::active()?;
        let selected = if (self == Self::InstanSeg && active == Self::Cellpose)
            || (self == Self::Classical
                && matches!(active, Self::InstanSeg | Self::Cellpose)
                && self.spec().plan(&IMAGING.environment()?).state == ReadsToolsState::NeedsRepair)
            || (self == Self::Readers
                && active != Self::Readers
                && IMAGING.plan(&IMAGING.environment()?).state != ReadsToolsState::Ready)
        {
            active
        } else {
            self
        };
        let mut review = super::tool_review(record, selected.spec())?;
        let model_list = selected
            .locks()
            .iter()
            .map(|lock| {
                let model = &lock.model;
                ImageModelReview {
                    name: model.name.clone(),
                    version: model.version.clone(),
                    licence: model.licence.clone(),
                    url: model.url.clone(),
                    bytes: model.bytes,
                    sha256: model.sha256.clone(),
                    weights_sha256: model.weights_sha256.clone(),
                }
            })
            .collect::<Vec<_>>();
        let can_install = matches!(
            review.tools.plan.state,
            ReadsToolsState::NotInstalled | ReadsToolsState::NeedsRepair
        );
        // Each new add-on has its own review. Once approved, a full repair
        // shows the packages and models of every layer it will restore.
        if self != Self::Readers {
            let prerequisite = match self {
                Self::Cellpose if active != Self::Cellpose => Some(&IMAGING_CELLS),
                Self::InstanSeg | Self::Classical if active == Self::Readers => Some(&IMAGING),
                _ => None,
            };
            if let Some(base) = prerequisite
                && review.tools.plan.state != ReadsToolsState::Unsupported
                && base.plan(&base.environment()?).state != ReadsToolsState::Ready
            {
                review.tools.problems.push(if self == Self::Cellpose {
                    "Make or repair the InstanSeg tools before adding Cellpose.".into()
                } else {
                    "Make or repair the microscope readers before adding cell finding.".into()
                });
            }
        }
        if can_install && !model_list.is_empty() {
            review.tools.plan.steps.push(SetupStep {
                what: "Install the pinned Python wheels and verify the model download".into(),
                command: model_list
                    .iter()
                    .map(|model| format!("{} (SHA-256 {})", model.url, model.sha256))
                    .collect::<Vec<_>>()
                    .join("\n"),
            });
        }
        for lock in selected.locks() {
            if let Some(platform) = lock.platforms.get(tools::platform()) {
                for wheel in &platform.pip {
                    review
                        .licences
                        .insert(wheel.name.clone(), wheel.licence.clone());
                    review.tools.pinned_packages.push(PlannedPackage {
                        name: wheel.name.clone(),
                        spec: format!("{}=={}", wheel.name, wheel.version),
                        source: wheel.url.clone(),
                        version: Some(wheel.version.clone()),
                    });
                }
            }
        }
        if let Some((download_bytes, installed_bytes, seconds, estimated)) =
            self.finder().and_then(tools::imaging_measurements)
        {
            review.measurement = Some(sandhill_proto::ImagingMeasurement {
                download_bytes,
                installed_bytes,
                seconds,
                estimated,
            });
        }
        Ok((
            ImagingCellToolsReview {
                imaging: review,
                models: model_list,
                bundle_target: selected.bundle_target(),
            },
            selected,
        ))
    }

    fn progress_path(record: &Path) -> PathBuf {
        record.with_file_name("image-tools-job.json")
    }

    pub(crate) fn progress(record: &Path, running: bool) -> Result<Value> {
        let mut progress: Value = match std::fs::read(Self::progress_path(record)) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Value::Null),
            Err(error) => return Err(error.into()),
        };
        if progress["state"] == "running" && !running {
            progress["state"] = json!("stopped");
            progress["failure"] = json!({"kind":"interrupted",
                "message":"The imaging tools job ended before it could finish."});
        }
        Ok(progress)
    }

    pub(crate) fn install(
        self,
        record: &Path,
        reviewed: &ReadsToolsPlan,
        model_file: Option<&Path>,
        bundle_sha256: Option<&str>,
    ) -> Result<()> {
        let path = Self::progress_path(record);
        let layer = match self {
            Self::Readers => "readers",
            Self::Classical => "classical",
            Self::InstanSeg => "instanseg",
            Self::Cellpose => "cellpose",
            Self::BioFormats => "bio_formats",
            Self::Nvidia => "nvidia",
        };
        let mut progress = json!({"state":"running","layer":layer});
        crate::files::write_atomic(&path, &serde_json::to_vec(&progress)?)?;
        let result = if matches!(self, Self::BioFormats | Self::Nvidia) {
            if model_file.is_some() || bundle_sha256.is_some() {
                anyhow::bail!("This tool is installed directly from its review.");
            }
            super::addons::install(self, record, reviewed)
        } else {
            self.install_approved(record, reviewed, model_file, bundle_sha256)
        };
        if let Err(error) = &result {
            let kind = match super::cells::failure_kind(error, "cpu") {
                "field_error" => "environment",
                kind => kind,
            };
            progress["state"] = json!("failed");
            progress["failure"] = json!({"kind":kind,"message":format!("{error:#}")});
        } else {
            progress["state"] = json!("done");
        }
        crate::files::write_atomic(&path, &serde_json::to_vec(&progress)?)?;
        result
    }

    fn install_approved(
        self,
        record: &Path,
        reviewed: &ReadsToolsPlan,
        model_file: Option<&Path>,
        bundle_sha256: Option<&str>,
    ) -> Result<()> {
        // The request was reviewed for this exact layer. Preserve the
        // approved choice if an interrupted install needs a repair.
        let spec = self.spec();
        let environment = spec.environment()?;
        let fresh_readers = self == Self::Readers && !spec.prefix(&environment).exists();
        let bundle = if let Some(sha256) = bundle_sha256 {
            let target = self
                .bundle_target()
                .context("This review has no cell-finder bundle.")?;
            let file = model_file.context("Choose the downloaded cell-finder bundle.")?;
            Some(super::transfer::unpack(record, target, file, sha256)?)
        } else {
            None
        };
        ensure!(
            bundle.is_some() || !self.locks().is_empty() || model_file.is_none(),
            "Use a cell-finder review to import a model."
        );
        if self != Self::Readers {
            ensure!(
                IMAGING.owned_directory(&environment) && spec.can_install(&environment),
                "Make the microscope readers before adding cell-finding tools."
            );
            if bundle.is_none()
                && let Some(file) = model_file
            {
                self.stage_model(&environment, file)?;
            }
            crate::files::write_atomic(&self.choice(&environment), b"requested\n")?;
        }
        spec.standalone_install_from(
            record,
            reviewed,
            bundle.as_ref().map(|bundle| bundle.path()),
        )?;
        if fresh_readers {
            for tools in [Self::Cellpose, Self::InstanSeg, Self::Classical] {
                let marker = tools.choice(&environment);
                if marker.is_file() {
                    crate::files::write_atomic(&marker, b"off\n")?;
                }
            }
        }
        Ok(())
    }

    fn stage_model(self, environment: &Path, file: &Path) -> Result<()> {
        let size = file.metadata()?;
        let limit = self
            .locks()
            .iter()
            .map(|lock| lock.model.bytes)
            .max()
            .unwrap_or(0)
            .max(20_850_400);
        ensure!(
            size.is_file() && size.len() <= limit,
            "Choose the pinned model archive or weights."
        );
        let folder = environment.join("reviewed-models");
        super::temp_files(&folder)?;
        let mut copy = tempfile::NamedTempFile::new_in(&folder)?;
        let length = io::copy(&mut File::open(file)?.take(limit + 1), copy.as_file_mut())?;
        ensure!(
            length == size.len(),
            "The supplied model changed while it was being copied."
        );
        let digest = crate::quick::guided::file_sha256(copy.path())?;
        ensure!(
            self.locks()
                .iter()
                .any(|lock| [&lock.model.sha256, &lock.model.weights_sha256].contains(&&digest)),
            "The supplied model does not match a checksum in this review."
        );
        copy.persist(folder.join(digest))?;
        Ok(())
    }

    pub(super) fn model(
        self,
        prefix: &Path,
    ) -> Result<(PathBuf, &'static str, &'static str, &'static str)> {
        let model = &self.lock().context("This method has no model.")?.model;
        let path = prefix.join("share/sandhill-models").join(&model.path);
        ensure!(
            verified(&path, &model.weights_sha256),
            "The {} model is missing or has changed. Use Check and Repair.",
            model.name
        );
        Ok((path, &model.name, &model.version, &model.weights_sha256))
    }

    pub(super) fn verify(self, prefix: &Path) -> bool {
        if self.model(prefix).is_err() {
            return false;
        }
        if self == Self::Cellpose && Self::InstanSeg.model(prefix).is_err() {
            return false;
        }
        self.packages_ready(prefix)
    }

    pub(super) fn packages_ready(self, prefix: &Path) -> bool {
        let versions: BTreeMap<_, _> = self
            .locks()
            .iter()
            .filter_map(|lock| lock.platforms.get(tools::platform()))
            .flat_map(|p| &p.pip)
            .map(|wheel| (&wheel.name, &wheel.version))
            .collect();
        let mut command = Command::new(prefix.join("bin/python"));
        command.current_dir(prefix);
        super::run_python(command, &json!({"task":"probe_cells","versions":versions}))
            .is_ok_and(|ok: bool| ok)
    }

    pub(super) fn install_wheels(self, prefix: &Path, local: Option<&Path>) -> Result<()> {
        let scratch = tempfile::tempdir_in(prefix)?;
        let mut command = Command::new(prefix.join("bin/python"));
        command
            .args([
                "-IB",
                "-m",
                "pip",
                "--isolated",
                "--disable-pip-version-check",
                "install",
                "--no-deps",
                "--no-cache-dir",
            ])
            .env_clear()
            .env("HOME", scratch.path())
            .env("TMPDIR", scratch.path())
            .env("PATH", "/usr/bin:/bin");
        if let Some(root) = local {
            command.arg("--no-index");
            for url in self.wheel_urls(tools::platform()) {
                let name = url
                    .rsplit('/')
                    .next()
                    .and_then(|tail| tail.split('#').next())
                    .context("Missing wheel name.")?;
                command.arg(root.join("wheels").join(name));
            }
        } else {
            command.envs(crate::quick::sources::proxy_env());
            command.args(self.wheel_urls(tools::platform()));
        }
        ensure!(
            command.status()?.success(),
            "Couldn't install the reviewed Python wheels."
        );
        Ok(())
    }

    pub(super) fn finish(self, prefix: &Path, local: Option<&Path>) -> Result<()> {
        if !self.packages_ready(prefix) {
            self.install_wheels(prefix, local)?;
        }
        let share = prefix.join("share");
        super::temp_files(&share)?;
        let models = share.join("sandhill-models");
        super::temp_files(&models)?;
        let staged = prefix
            .ancestors()
            .nth(3)
            .context("Missing imaging environment folder.")?
            .join("reviewed-models");
        for lock in self.locks() {
            let model = &lock.model;
            if let Some(root) = local {
                if !verified(&models.join(&model.path), &model.weights_sha256) {
                    let mut copy = tempfile::NamedTempFile::new_in(&models)?;
                    io::copy(
                        &mut File::open(root.join("models").join(&model.path))?,
                        copy.as_file_mut(),
                    )?;
                    ensure!(
                        verified(copy.path(), &model.sha256),
                        "The bundled model checksum changed."
                    );
                    publish_model(copy, &models, model, true)?;
                }
                continue;
            }
            let file = [&model.weights_sha256, &model.sha256]
                .into_iter()
                .map(|digest| (staged.join(digest), digest))
                .find(|(path, digest)| verified(path, digest));
            if let Some((file, digest)) = file {
                let mut copy = tempfile::NamedTempFile::new_in(&models)?;
                io::copy(&mut File::open(&file)?, copy.as_file_mut())?;
                ensure!(verified(copy.path(), digest), "The supplied model changed.");
                publish_model(copy, &models, model, digest == &model.sha256)?;
                std::fs::remove_file(file)?;
            } else {
                download(&models, model)?;
            }
        }
        Ok(())
    }
}

pub(super) fn finder_version(finder: CellFinder) -> String {
    if finder == CellFinder::Classical {
        return IMAGING.version_of("scipy").unwrap_or_default();
    }
    let (lock, name) = match finder {
        CellFinder::InstanSeg => (&*CELLS, "instanseg-torch"),
        _ => (&*POSE, "cellpose"),
    };
    lock.platforms
        .get(tools::platform())
        .and_then(|p| p.pip.iter().find(|p| p.name == name))
        .map(|p| p.version.clone())
        .unwrap_or_default()
}

fn verified(path: &Path, sha: &str) -> bool {
    path.symlink_metadata().is_ok_and(|info| info.is_file())
        && crate::quick::guided::file_sha256(path).is_ok_and(|digest| digest == sha)
}

fn download(folder: &Path, model: &Model) -> Result<()> {
    use crate::quick::download::{self, Body};
    let path = folder.join(&model.path);
    if verified(&path, &model.weights_sha256) {
        return Ok(());
    }
    println!(
        "Downloading {} ({} MB)",
        model.name,
        model.bytes.div_ceil(1_000_000)
    );
    let agent = download::agent();
    let input = download::retry(
        || {
            let mut part = tempfile::NamedTempFile::new_in(folder)?;
            let body = Body::open(agent.get(&model.url).call()?)?;
            let length = io::copy(&mut body.take(model.bytes + 1), part.as_file_mut())?;
            ensure!(
                length == model.bytes && verified(part.path(), &model.sha256),
                "The {} download did not match its pinned checksum.",
                model.name
            );
            Ok(part)
        },
        |error| download::http_busy(error) || download::connection_error(error).is_some(),
        || Ok(()),
    )?;
    publish_model(input, folder, model, true)
}

fn publish_model(
    input: tempfile::NamedTempFile,
    folder: &Path,
    model: &Model,
    archive: bool,
) -> Result<()> {
    let path = folder.join(&model.path);
    if archive && model.path == "instanseg.pt" {
        let mut archive = zip::ZipArchive::new(File::open(input.path())?)?;
        let mut data = archive.by_name(&model.path)?;
        let mut weights = tempfile::NamedTempFile::new_in(folder)?;
        ensure!(
            data.size() == 20_850_400,
            "The InstanSeg weights are the wrong size."
        );
        io::copy(&mut data, weights.as_file_mut())?;
        ensure!(
            verified(weights.path(), &model.weights_sha256),
            "The InstanSeg weights failed their checksum."
        );
        weights.persist(path)?;
    } else {
        input.persist(path)?;
    }
    Ok(())
}
