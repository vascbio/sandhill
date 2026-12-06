//! Server files the app doesn't carry. A release's small Mac download
//! leaves out the x86-64 Linux builds of sandhilld, Ark, ty and ruff, and lists
//! them in `downloads.json` beside its own builds: each file's name, size
//! and SHA-256, and the release page that has them packed with gzip. The
//! first server that needs one has it downloaded into
//! `<downloads>/<release>/` (`~/.sandhill/cache/servers` in the app). A
//! file is kept only when its checksum matches the list, which is inside
//! the signed app (Juanjose, 2026-11-21; `docs/design/server-files-plan.md`).

use std::fs::{self, File};
use std::io::{self, Read, Write as _};
use std::os::unix::fs::DirBuilderExt as _;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::ssh::{self, Build};
use crate::{Error, Options};

/// The list's name in the app's builds folder.
const LIST: &str = "downloads.json";
const MB: u64 = 1024 * 1024;

#[derive(Debug, Deserialize)]
pub(crate) struct List {
    version: u32,
    /// The release tag, such as `v0.1.0-preview.2`; files go in a folder
    /// of that name.
    release: String,
    /// Where the packed files are: `<url>/<name>.gz`.
    url: String,
    /// The release's page, which also has the full download.
    page: String,
    files: Vec<Listed>,
}

#[derive(Debug, Deserialize)]
struct Listed {
    name: String,
    sha256: String,
    bytes: u64,
    packed_bytes: u64,
}

/// A listed file not downloaded yet.
#[derive(Debug, Clone)]
pub(crate) struct Download {
    url: String,
    bytes: u64,
    packed_bytes: u64,
}

impl List {
    /// The list in `builds`, if this app has one.
    pub(crate) fn read(builds: &Path) -> Option<List> {
        let path = builds.join(LIST);
        let text = match fs::read(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return None,
            Err(err) => {
                tracing::warn!("cannot read {}: {err}", path.display());
                return None;
            }
        };
        match serde_json::from_slice::<List>(&text) {
            Ok(list) if list.version == 1 && plain_name(&list.release) => Some(list),
            Ok(_) => {
                tracing::warn!("{} is not a list this app reads", path.display());
                None
            }
            Err(err) => {
                tracing::warn!("cannot read {}: {err}", path.display());
                None
            }
        }
    }

    /// The release whose files these are.
    pub(crate) fn release(&self) -> &str {
        &self.release
    }

    /// `program`'s listed build for `os` and `arch`: ready when it is in
    /// `downloads` already, else still to download.
    pub(crate) fn find(
        &self,
        downloads: &Path,
        os: &str,
        arch: &str,
        program: &str,
    ) -> Option<Build> {
        ssh::triples(os, arch).iter().find_map(|triple| {
            let name = format!("{program}-{triple}");
            let listed = self.files.iter().find(|file| file.name == name)?;
            let path = downloads.join(&self.release).join(&name);
            let ready = fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file())
                && ssh::sha256_file(&path).is_ok_and(|sha256| sha256 == listed.sha256);
            Some(Build {
                path,
                sha256: listed.sha256.clone(),
                download: (!ready).then(|| Download {
                    url: format!("{}/{name}.gz", self.url.trim_end_matches('/')),
                    bytes: listed.bytes,
                    packed_bytes: listed.packed_bytes,
                }),
            })
        })
    }
}

/// A release tag as a folder name: no separators, not `.` or `..`.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains('/')
}

/// How a server's platform is named to the user.
pub(crate) fn platform(os: &str, arch: &str) -> String {
    match (os, arch) {
        ("Linux", "x86_64") => "Linux (Intel)".into(),
        ("Darwin", "arm64" | "aarch64") => "macOS (Apple silicon)".into(),
        _ => format!("{os} {arch}"),
    }
}

/// Downloads `builds` that are still to download, in order, under one
/// progress line. Each that arrives is ready to install. Stops at the
/// first failure, whose plain explanation is the error; that build and
/// the ones after it keep their `download`.
/// A download that didn't arrive, or arrived damaged and was thrown away.
#[derive(Debug)]
pub(crate) struct Failed {
    /// Its checksum or size didn't match the list.
    pub(crate) damaged: bool,
    pub(crate) error: Error,
}

/// Downloads each named build that is still to download, one after
/// another. One that fails keeps its `download`, and the others are still
/// tried; each failure comes back with its build's name.
pub(crate) async fn fetch(
    builds: Vec<(&'static str, &mut Build)>,
    platform: &str,
    list: &List,
    options: &Options,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Vec<(&'static str, Failed)> {
    let mut failed = Vec::new();
    if builds.iter().all(|(_, build)| build.download.is_none()) {
        return failed;
    }
    let total: u64 = builds
        .iter()
        .filter_map(|(_, build)| build.download.as_ref())
        .map(|download| download.packed_bytes)
        .sum();
    let total_mb = total.div_ceil(MB).max(1);
    progress(&format!(
        "Downloading Sandhill's files for {platform}, {total_mb} MB…"
    ));
    let agent = agent(options.proxy.as_deref());
    let mut done = 0;
    let mut shown = 0;
    for (name, build) in builds {
        let Some(download) = build.download.clone() else {
            continue;
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let job = tokio::task::spawn_blocking({
            let (agent, download) = (agent.clone(), download.clone());
            let (path, sha256) = (build.path.clone(), build.sha256.clone());
            move || {
                fetch_one(&agent, &download, &path, &sha256, |bytes| {
                    let _ = tx.send(bytes);
                })
            }
        });
        while let Some(bytes) = rx.recv().await {
            let now = (done + bytes) / MB;
            if now > shown {
                shown = now;
                progress(&format!(
                    "Downloading Sandhill's files for {platform}: {shown} of {total_mb} MB…"
                ));
            }
        }
        let result = job
            .await
            .unwrap_or_else(|err| Err(format!("the download stopped: {err}")));
        if let Err(reason) = result {
            let from = host(&list.url);
            failed.push((
                name,
                Failed {
                    damaged: reason == DAMAGED,
                    error: Error::Failed(format!(
                        "Sandhill couldn't download its files for {platform} from {from}: \
                         {reason}. Reconnect to try again, or use the full download of \
                         Sandhill, which has these files inside: {}",
                        list.page
                    )),
                },
            ));
            continue;
        }
        build.download = None;
        done += download.packed_bytes;
    }
    failed
}

/// The host in `url`, for messages: `github.com`.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest)
}

/// Waits up to 30 seconds to connect and a minute for each read, but not
/// for the whole file: a slow link may take many minutes.
fn agent(proxy: Option<&str>) -> ureq::Agent {
    // Set explicitly: ureq would otherwise read its own from the environment.
    let proxy = proxy.and_then(|proxy| ureq::Proxy::new(proxy).ok());
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .proxy(proxy)
        .build()
        .new_agent()
}

/// Downloads one file to `path` by way of a temporary name in its folder,
/// renamed only once its size and checksum match. `seen` hears how many
/// packed bytes have arrived.
fn fetch_one(
    agent: &ureq::Agent,
    download: &Download,
    path: &Path,
    sha256: &str,
    seen: impl FnMut(u64),
) -> Result<(), String> {
    let dir = path.parent().expect("a download has a folder");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|err| format!("cannot make {}: {err}", dir.display()))?;
    let mut temp = tempfile::Builder::new()
        .prefix(".sandhill.part-")
        .tempfile_in(dir)
        .map_err(|err| format!("cannot write in {}: {err}", dir.display()))?;
    write_checked(agent, download, temp.as_file_mut(), sha256, seen)?;
    temp.persist(path)
        .map_err(|err| format!("cannot keep {}: {err}", path.display()))?;
    Ok(())
}

fn write_checked(
    agent: &ureq::Agent,
    download: &Download,
    file: &mut File,
    sha256: &str,
    seen: impl FnMut(u64),
) -> Result<(), String> {
    let response = agent.get(&download.url).call().map_err(|err| match err {
        ureq::Error::StatusCode(404) => "the release page doesn't have it".to_string(),
        err => err.to_string(),
    })?;
    let body = response
        .into_body()
        .into_with_config()
        .limit(download.packed_bytes)
        .reader();
    let mut reader = flate2::read::GzDecoder::new(Counted {
        inner: body,
        bytes: 0,
        seen,
    });
    let mut hasher = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let count = reader.read(&mut buffer).map_err(|err| err.to_string())?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        if bytes > download.bytes {
            return Err(DAMAGED.into());
        }
        hasher.update(&buffer[..count]);
        file.write_all(&buffer[..count])
            .map_err(|err| format!("cannot write the download: {err}"))?;
    }
    if bytes != download.bytes || sandhill_proto::hex(&hasher.finalize()) != sha256 {
        return Err(DAMAGED.into());
    }
    file.sync_all()
        .map_err(|err| format!("cannot write the download: {err}"))?;
    Ok(())
}

const DAMAGED: &str = "the file that arrived is damaged (its checksum doesn't match)";

/// Counts the bytes read through it.
struct Counted<R, F> {
    inner: R,
    bytes: u64,
    seen: F,
}

impl<R: Read, F: FnMut(u64)> Read for Counted<R, F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.bytes += count as u64;
        (self.seen)(self.bytes);
        Ok(count)
    }
}

/// Deletes the downloads of other versions of the app, and downloads a
/// quit or crash cut short: everything in `downloads` but this app's
/// release folder, and the temporary files in it.
pub(crate) fn tidy(downloads: &Path, keep: Option<&str>) {
    let Ok(entries) = fs::read_dir(downloads) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir && keep.is_some_and(|keep| entry.file_name() == keep) {
            remove_partial(&path);
            continue;
        }
        let removed = if is_dir {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        if let Err(err) = removed {
            tracing::warn!("cannot remove {}: {err}", path.display());
        }
    }
}

fn remove_partial(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().contains(".part-")
            && let Err(err) = fs::remove_file(entry.path())
        {
            tracing::warn!("cannot remove {}: {err}", entry.path().display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> List {
        serde_json::from_value(serde_json::json!({
            "version": 1,
            "release": "v1",
            "url": "https://github.com/vascbio/sandhill/releases/download/v1/",
            "page": "https://github.com/vascbio/sandhill/releases/tag/v1",
            "files": [{
                "name": "sandhilld-x86_64-unknown-linux-musl",
                "sha256": sandhill_proto::hex(&Sha256::digest(b"daemon")),
                "bytes": 6,
                "packed_bytes": 26,
            }],
        }))
        .unwrap()
    }

    #[test]
    fn a_listed_build_is_ready_only_when_its_download_matches() {
        let downloads = tempfile::tempdir().unwrap();
        let list = list();
        let build = list
            .find(downloads.path(), "Linux", "x86_64", "sandhilld")
            .unwrap();
        let download = build.download.expect("not downloaded yet");
        assert_eq!(
            download.url,
            "https://github.com/vascbio/sandhill/releases/download/v1/sandhilld-x86_64-unknown-linux-musl.gz"
        );
        assert!(
            list.find(downloads.path(), "Linux", "aarch64", "sandhilld")
                .is_none()
        );
        assert!(
            list.find(downloads.path(), "Linux", "x86_64", "ark")
                .is_none()
        );

        let kept = downloads
            .path()
            .join("v1/sandhilld-x86_64-unknown-linux-musl");
        fs::create_dir_all(kept.parent().unwrap()).unwrap();
        fs::write(&kept, b"damaged").unwrap();
        let build = list.find(downloads.path(), "Linux", "x86_64", "sandhilld");
        assert!(
            build.unwrap().download.is_some(),
            "a damaged file is downloaded again"
        );
        fs::write(&kept, b"daemon").unwrap();
        let build = list.find(downloads.path(), "Linux", "x86_64", "sandhilld");
        assert!(build.unwrap().download.is_none());
    }

    #[test]
    fn overlapping_downloads_keep_a_checked_file() {
        use std::io::{BufRead as _, BufReader};
        use std::net::TcpListener;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sandhilld");
        let occupied = dir
            .path()
            .join(format!(".sandhilld.part-{}", std::process::id()));
        fs::write(&occupied, b"other download").unwrap();

        let bytes = b"TP53\t1\n";
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gzip.write_all(bytes).unwrap();
        let packed = gzip.finish().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let download = Download {
            url: format!("http://{}/sandhilld.gz", listener.local_addr().unwrap()),
            bytes: bytes.len() as u64,
            packed_bytes: packed.len() as u64,
        };
        let sha256 = sandhill_proto::hex(&Sha256::digest(bytes));
        let run = || fetch_one(&agent(None), &download, &path, &sha256, |_| {});
        std::thread::scope(|threads| {
            let server = threads.spawn(|| {
                // Reply once both downloads are in flight.
                let clients = [listener.accept().unwrap().0, listener.accept().unwrap().0];
                for mut client in clients {
                    client
                        .set_read_timeout(Some(Duration::from_secs(5)))
                        .unwrap();
                    let mut request = BufReader::new(&mut client);
                    loop {
                        let mut line = String::new();
                        assert_ne!(request.read_line(&mut line).unwrap(), 0);
                        if line == "\r\n" {
                            break;
                        }
                    }
                    write!(
                        client,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        packed.len()
                    )
                    .unwrap();
                    client.write_all(&packed).unwrap();
                }
            });
            let first = threads.spawn(run);
            let second = threads.spawn(run);
            server.join().unwrap();
            assert!(first.join().unwrap().is_ok());
            assert!(second.join().unwrap().is_ok());
        });
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read(&occupied).unwrap(), b"other download");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn tidying_keeps_only_this_release_and_finished_files() {
        let downloads = tempfile::tempdir().unwrap();
        let at = |path: &str| downloads.path().join(path);
        for path in [
            "v1/sandhilld-x",
            "v1/.sandhilld-x.part-12",
            "v1/.sandhill.part-abcdef",
            "v0/sandhilld-x",
            "stray",
        ] {
            fs::create_dir_all(at(path).parent().unwrap()).unwrap();
            fs::write(at(path), b"x").unwrap();
        }
        tidy(downloads.path(), Some("v1"));
        assert!(at("v1/sandhilld-x").is_file());
        assert!(!at("v1/.sandhilld-x.part-12").exists());
        assert!(!at("v1/.sandhill.part-abcdef").exists());
        assert!(!at("v0").exists());
        assert!(!at("stray").exists());

        // A build without a list (a full download) keeps none.
        tidy(downloads.path(), None);
        assert!(!at("v1").exists());
    }

    #[test]
    fn a_release_folder_name_has_no_separators() {
        assert!(plain_name("v0.1.0-preview.2"));
        for name in ["", ".", "..", "../x", "a/b", ".hidden"] {
            assert!(!plain_name(name), "{name}");
        }
    }
}

/// The rule Kani proves for every short name, and the property test tries
/// for longer ones (`docs/design/property-tests-plan.md`, sections 3.5 and
/// 3.8). Kani runs only in GitHub's Deep checks; normal builds leave out
/// the `proofs` module.
#[cfg(any(test, kani))]
mod rules {
    use super::*;
    use std::path::Component;

    /// A release's name keeps its downloads inside its own folder: a name
    /// that passes is one plain folder name (never empty, `.`, `..` or a
    /// path), so `downloads/<release>/<build>` stays in `downloads`.
    pub(super) fn release_name_stays_in_its_folder(name: &str) {
        if plain_name(name) {
            let mut parts = Path::new(name).components();
            assert_eq!(parts.next(), Some(Component::Normal(name.as_ref())));
            assert_eq!(parts.next(), None);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn a_release_name_stays_in_its_folder(
                name in prop::collection::vec(
                    prop::sample::select(vec!['.', '/', 'v', '0', '1', '-', '\\', ' ', 'é']),
                    0..12,
                ).prop_map(|c| c.into_iter().collect::<String>()),
            ) {
                release_name_stays_in_its_folder(&name);
            }
        }
    }

    /// Kani's proof: every name of up to 3 bytes of UTF-8 (was 6, and 8
    /// before), one length at a time (`crate::kani_inputs`): "." and "..",
    /// a slash anywhere ("a/b", "./a", "a/", "/a"), a leading dot ("..a"),
    /// and characters of up to three bytes. 6 bytes ran out of memory
    /// (2026-12-06): reading a path's parts is a loop within a loop. The
    /// check reads only `/` and a leading `.`, both single bytes that are
    /// never part of a longer character, so longer names are left to the
    /// property test. The unwind limit covers reading the parts of a
    /// 3-byte path, a few steps each, with room to spare.
    #[cfg(kani)]
    mod proofs {
        use super::*;
        use crate::kani_inputs::every_text;

        #[kani::proof]
        #[kani::unwind(7)]
        fn a_release_name_stays_in_its_folder() {
            every_text::<3>(release_name_stays_in_its_folder);
        }
    }
}
