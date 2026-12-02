//! Make and verify a cell-finder bundle for the analysis device.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};
use base64::Engine;
use sandhill_proto::{ImageToolsBundleTarget, ImageToolsPlatform, ImageToolsUpload};
use sha2::{Digest, Sha256};
use tempfile::{NamedTempFile, TempDir};
use zip::write::SimpleFileOptions;

use super::{Tools, temp_files};
use crate::quick::{download, guided};

const CHUNK: usize = 1024 * 1024;
const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MANIFEST: &str = "sandhill-imaging-tools-v1.json";
const CONDA: &str = "https://conda.anaconda.org";

struct Artifact {
    url: String,
    checksum: String,
    length: Option<u64>,
}

impl Artifact {
    fn verify(&self, file: &Path, length: u64) -> Result<()> {
        ensure!(
            self.length.is_none_or(|pinned| pinned == length),
            "The bundled file size does not match the pin for {}.",
            self.url
        );
        let digest = if self.checksum.len() == 32 {
            let mut hash = md5::Md5::new();
            crate::quick::hash_file(&mut hash, file)?;
            sandhill_proto::hex(&hash.finalize())
        } else {
            guided::file_sha256(file)?
        };
        ensure!(digest == self.checksum, "Wrong checksum for {}.", self.url);
        Ok(())
    }
}

fn artifacts(target: ImageToolsBundleTarget) -> Result<BTreeMap<String, Artifact>> {
    let tools = Tools::for_finder(target.finder);
    // conda-forge's stable micromamba 2.10.0 build, used only in the
    // private bundle workspace. The target needn't download an installer.
    let (platform, sha, length) = match target.platform {
        ImageToolsPlatform::MacArm64 => (
            "osx-arm64",
            "acef4eaab19ec2174ad5a449e5aad981ca326270db819502ff096a92fc31caa6",
            7197729,
        ),
        ImageToolsPlatform::Linux64 => (
            "linux-64",
            "9a97976244929bbae28fb1fae504e74a3e7e6d1932870e3a03321f01b7fbd07b",
            7317886,
        ),
    };
    let mut files = BTreeMap::from([(
        "micromamba.tar.bz2".into(),
        Artifact {
            url: format!("{CONDA}/conda-forge/{platform}/micromamba-2.10.0-0.tar.bz2"),
            checksum: sha.into(),
            length: Some(length),
        },
    )]);
    let packages = tools
        .spec()
        .archives(platform)
        .context("No pins for this platform.")?;
    for pin in packages {
        let (archive, checksum) = pin.split_once('#').context("Missing package checksum.")?;
        let name = archive
            .rsplit('/')
            .next()
            .context("Missing package name.")?;
        files.insert(
            format!("conda/{name}"),
            Artifact {
                url: format!("{CONDA}/{archive}"),
                checksum: checksum.into(),
                length: None,
            },
        );
    }
    for pin in tools.wheel_urls(platform) {
        let (url, checksum) = pin
            .split_once("#sha256=")
            .context("Missing wheel checksum.")?;
        let name = url.rsplit('/').next().context("Missing wheel name.")?;
        files.insert(
            format!("wheels/{name}"),
            Artifact {
                url: url.into(),
                checksum: checksum.into(),
                length: None,
            },
        );
    }
    for (name, url, checksum, length) in tools.model_archives() {
        files.insert(
            format!("models/{name}"),
            Artifact {
                url: url.into(),
                checksum: checksum.into(),
                length: Some(length),
            },
        );
    }
    Ok(files)
}

fn folder(record: &Path) -> PathBuf {
    record.with_file_name("image-tools-transfers")
}

pub(crate) fn download_paths(record: &Path) -> (PathBuf, PathBuf) {
    let id = uuid::Uuid::new_v4().simple();
    let archive = folder(record).join(format!("download-{id}.zip"));
    let checksum = archive.with_extension("sha256");
    (archive, checksum)
}

pub(crate) fn fetch(target: ImageToolsBundleTarget, archive: &Path, checksum: &Path) -> Result<()> {
    let files = artifacts(target)?;
    let parent = archive.parent().context("Missing bundle folder.")?;
    temp_files(parent)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    let mut zip = zip::ZipWriter::new(temp.as_file_mut());
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file(MANIFEST, options)?;
    zip.write_all(&serde_json::to_vec(&target)?)?;
    let agent = download::agent();
    let mut remaining = MAX_BYTES;
    for (name, artifact) in files {
        println!("Downloading {name}");
        let limit = artifact.length.unwrap_or(remaining).min(remaining);
        let (file, length) = download::retry(
            || {
                let mut file = NamedTempFile::new_in(parent)?;
                let mut body = download::Body::open(agent.get(&artifact.url).call()?)?;
                let size = io::copy(&mut (&mut body).take(limit + 1), file.as_file_mut())?;
                ensure!(
                    size <= limit,
                    "The download exceeded the bundle's size limit."
                );
                body.complete("The download ended early.")?;
                artifact.verify(file.path(), size)?;
                Ok((file, size))
            },
            |error| download::http_busy(error) || download::connection_error(error).is_some(),
            || Ok(()),
        )
        .with_context(|| format!("Couldn't download {name}."))?;
        zip.start_file(name, options)?;
        io::copy(&mut File::open(file.path())?, &mut zip)?;
        remaining -= length;
    }
    zip.finish()?;
    ensure!(
        temp.as_file().metadata()?.len() <= MAX_BYTES,
        "The imaging bundle is too large."
    );
    let sha = guided::file_sha256(temp.path())?;
    temp.persist_noclobber(archive)?;
    crate::files::write_atomic(checksum, format!("{sha}\n").as_bytes())?;
    println!("The imaging bundle is ready to send.");
    Ok(())
}

pub(crate) fn receive(
    record: &Path,
    review: &str,
    size: u64,
    offset: u64,
    data: &str,
) -> Result<ImageToolsUpload> {
    ensure!(
        (1..=MAX_BYTES).contains(&size),
        "The imaging bundle has an invalid size."
    );
    ensure!(
        data.len() <= CHUNK.div_ceil(3) * 4,
        "Send at most 1 MiB at a time."
    );
    let bytes = base64::engine::general_purpose::STANDARD.decode(data)?;
    ensure!(bytes.len() <= CHUNK, "Send at most 1 MiB at a time.");
    // The caller matches this UUID against the pending review under its gate.
    let token = uuid::Uuid::parse_str(review)?;
    let parent = folder(record);
    temp_files(&parent)?;
    let path = parent.join(format!("upload-{}.zip", token.simple()));
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= size,
        "The incoming bundle has a different size."
    );
    let received = metadata.len();
    if !bytes.is_empty() {
        ensure!(offset == received, "Resume the bundle at byte {received}.");
        ensure!(
            received + bytes.len() as u64 <= size,
            "The incoming bundle is larger than expected."
        );
        if let Err(error) = file.write_all(&bytes) {
            file.set_len(received)?;
            return Err(error.into());
        }
    }
    Ok(ImageToolsUpload {
        path: path.to_string_lossy().into_owned(),
        received: received + bytes.len() as u64,
    })
}

pub(super) fn unpack(
    record: &Path,
    target: ImageToolsBundleTarget,
    path: &Path,
    sha: &str,
) -> Result<TempDir> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let size = file.metadata()?;
    ensure!(
        size.is_file() && size.len() <= MAX_BYTES,
        "Choose the downloaded cell-finder bundle."
    );
    let mut hash = Sha256::new();
    crate::quick::hash_reader(&mut hash, (&mut file).take(MAX_BYTES + 1))?;
    ensure!(
        sandhill_proto::hex(&hash.finalize()) == sha,
        "The copied imaging bundle failed its SHA-256 checksum."
    );
    let files = artifacts(target)?;
    let mut zip = zip::ZipArchive::new(file).context("The imaging bundle could not be read.")?;
    ensure!(
        zip.len() == files.len() + 1,
        "The imaging bundle does not match the reviewed packages."
    );
    let actual: ImageToolsBundleTarget =
        serde_json::from_reader(zip.by_name(MANIFEST)?.take(1024))?;
    ensure!(
        actual == target,
        "The imaging bundle is for a different platform or cell finder."
    );
    let parent = folder(record);
    temp_files(&parent)?;
    let staging = tempfile::tempdir_in(parent.canonicalize()?)?;
    let root = staging.path();
    let mut remaining = MAX_BYTES;
    for (name, artifact) in files {
        let path = root.join(&name);
        fs::create_dir_all(path.parent().context("Missing artifact folder.")?)?;
        let input = zip.by_name(&name)?;
        let limit = artifact.length.unwrap_or(remaining).min(remaining);
        ensure!(
            input.size() <= limit,
            "The bundled file {name} is too large."
        );
        let length = io::copy(&mut input.take(limit + 1), &mut File::create(&path)?)?;
        ensure!(length <= limit, "The bundled file {name} is too large.");
        artifact.verify(&path, length)?;
        remaining -= length;
    }
    let binary = root.join("micromamba");
    let status = Command::new("/usr/bin/tar")
        .args(["-xjOf", "-", "bin/micromamba"])
        .env_clear()
        .stdin(File::open(root.join("micromamba.tar.bz2"))?)
        .stdout(Stdio::from(File::create(&binary)?))
        .status()?;
    ensure!(
        status.success(),
        "Couldn't open the bundled micromamba installer."
    );
    fs::set_permissions(binary, fs::Permissions::from_mode(0o700))?;
    Ok(staging)
}

pub(in crate::quick) fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            url.push(char::from(*byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}
