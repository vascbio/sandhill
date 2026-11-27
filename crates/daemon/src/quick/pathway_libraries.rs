//! The Python Guide's released gene sets and the approved download job.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    GuidedKind, GuidedLanguage, ScGeneSetDownloadPlan, ScGeneSetInfo, ScGeneSetSource,
    ScGeneSetState, ScPathwayLibraries, ScPathwayLibrary, ScPathwaySpecies, hex,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::http::Uri;

use super::{guided, own, run::SC_GENESETS, space};

pub(super) const MANIFEST: &str = include_str!("../../assets/quick/pathway-libraries.json");
pub(super) const MOUSE_NOTE: &str = "Mouse genes: OmicVerse writes human gene names the mouse way (ISG15 becomes Isg15). This spelling change can leave some sets incomplete because genes differ between species. WikiPathways 2019 Mouse is made for mouse.";

#[derive(Deserialize)]
struct Reference {
    #[serde(flatten)]
    info: ScGeneSetInfo,
    file: String,
}

static REFERENCES: LazyLock<Vec<Reference>> =
    LazyLock::new(|| serde_json::from_str(MANIFEST).expect("the shipped Pathways library list"));

fn reference(library: ScPathwayLibrary) -> &'static Reference {
    REFERENCES
        .iter()
        .find(|r| r.info.library == library)
        .expect("a reference for each Pathways library")
}

pub(super) fn supports(library: ScPathwayLibrary, organism: ScPathwaySpecies) -> bool {
    match organism {
        ScPathwaySpecies::Human => {
            reference(library).info.native_species == ScPathwaySpecies::Human
        }
        ScPathwaySpecies::Mouse => matches!(
            library,
            ScPathwayLibrary::GoBp2021
                | ScPathwayLibrary::Reactome2022
                | ScPathwayLibrary::WikiPathwaysMouse2019
        ),
    }
}

fn require_python_guide(project: &Path) -> Result<()> {
    let analysis = guided::read(project)?;
    ensure!(
        analysis.kind == GuidedKind::SingleCell && analysis.language == GuidedLanguage::Python,
        "These gene sets are for a guided single-cell analysis in Python."
    );
    Ok(())
}

fn destination(project: &Path, reference: &Reference) -> Result<PathBuf> {
    for directory in ["results", SC_GENESETS] {
        match project.join(directory).symlink_metadata() {
            Ok(info) if info.is_dir() => (),
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            _ => bail!("{directory} must be a folder inside this analysis to keep gene sets."),
        }
    }
    Ok(project.join(SC_GENESETS).join(&reference.file))
}

impl Reference {
    fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.info.bytes && hex(&Sha256::digest(bytes)) == self.info.sha256
    }

    fn state(&self, target: &Path) -> Result<ScGeneSetState> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(target);
        let file = match file {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Ok(ScGeneSetState::Missing);
            }
            Err(error) => {
                return Err(error)
                    .context("The gene sets must be a readable file in this analysis.");
            }
        };
        let metadata = file.metadata()?;
        ensure!(
            metadata.is_file(),
            "The gene sets must be a regular file in this analysis."
        );
        if metadata.len() != self.info.bytes {
            return Ok(ScGeneSetState::Invalid);
        }
        let mut bytes = Vec::new();
        file.take(self.info.bytes + 1).read_to_end(&mut bytes)?;
        Ok(if self.matches(&bytes) {
            ScGeneSetState::Ready
        } else {
            ScGeneSetState::Invalid
        })
    }

    fn plan(&self, project: &Path, free_mb: Option<u64>) -> Result<ScGeneSetDownloadPlan> {
        let file = destination(project, self)?;
        let state = self.state(&file)?;
        let refused = free_mb
            .filter(|_| state != ScGeneSetState::Ready)
            .and_then(|free| space::check_free(free, self.info.bytes.div_ceil(1_000_000)).err())
            .map(|error| error.to_string());
        let reason = match state {
            ScGeneSetState::Missing => {
                "Pathways needs this gene set library once. The analysis can use it offline afterwards."
            }
            ScGeneSetState::Ready => {
                "These gene sets are saved in this analysis and ready to use offline."
            }
            ScGeneSetState::Invalid => {
                "The saved gene sets are incomplete or different from Sandhill’s checked copy. Download the checked copy to use Pathways offline."
            }
        };
        Ok(ScGeneSetDownloadPlan {
            info: self.info.clone(),
            file: file
                .to_str()
                .context("The gene set path can’t be read.")?
                .into(),
            state,
            reason: reason.into(),
            free_mb,
            refused,
        })
    }
}

pub(crate) fn libraries(project: &Path, organism: ScPathwaySpecies) -> Result<ScPathwayLibraries> {
    require_python_guide(project)?;
    let free_mb = own::free_mb(project).ok();
    Ok(ScPathwayLibraries {
        libraries: REFERENCES
            .iter()
            .filter(|r| supports(r.info.library, organism))
            .map(|r| r.plan(project, free_mb))
            .collect::<Result<_>>()?,
        mouse_note: (organism == ScPathwaySpecies::Mouse).then(|| MOUSE_NOTE.into()),
    })
}

pub(crate) fn plan(project: &Path, library: ScPathwayLibrary) -> Result<ScGeneSetDownloadPlan> {
    require_python_guide(project)?;
    reference(library).plan(project, own::free_mb(project).ok())
}

fn get(url: &str) -> Result<ureq::http::Response<ureq::Body>> {
    Ok(ureq::get(url)
        .config()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(45)))
        .build()
        .call()?)
}

fn fetch(reference: &Reference, source: &ScGeneSetSource) -> Result<Vec<u8>> {
    let mut response = get(&source.url)?;
    // The figshare public downloader uses a signed address on its storage host.
    if response.status().is_redirection()
        && source
            .url
            .starts_with("https://ndownloader.figshare.com/files/")
    {
        let location = response
            .headers()
            .get("location")
            .context("figshare did not name its download address.")?
            .to_str()?;
        let uri: Uri = location.parse()?;
        ensure!(
            uri.scheme_str() == Some("https")
                && uri.host() == Some("44c1cec316ec56bca76dfd65d2882b20.r2.cloudflarestorage.com")
                && uri.port_u16().is_none_or(|port| port == 443),
            "figshare’s download address has changed."
        );
        response = get(location).context("Couldn’t read the figshare download.")?;
    }
    ensure!(
        response.status().as_u16() == 200,
        "The website did not return the gene sets."
    );
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(reference.info.bytes + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        reference.matches(&bytes),
        "The download did not match Sandhill’s checked copy of the gene sets."
    );
    Ok(bytes)
}

pub(super) fn download(project: &Path, library: ScPathwayLibrary) -> Result<()> {
    require_python_guide(project)?;
    download_reference(project, reference(library))
}

fn download_reference(project: &Path, reference: &Reference) -> Result<()> {
    let plan = reference.plan(project, own::free_mb(project).ok())?;
    if plan.state == ScGeneSetState::Ready {
        println!("{}", plan.reason);
        return Ok(());
    }
    if let Some(refused) = plan.refused {
        bail!("{refused}");
    }
    for source in &reference.info.sources {
        println!(
            "Downloading {} from {} ({} bytes)…",
            reference.info.label, source.name, reference.info.bytes
        );
        match fetch(reference, source) {
            Ok(bytes) => {
                let target = destination(project, reference)?;
                let parent = target.parent().context("The gene set folder is missing.")?;
                fs::create_dir_all(parent)?;
                if reference.state(&destination(project, reference)?)? != ScGeneSetState::Ready {
                    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
                    temp.write_all(&bytes)?;
                    temp.as_file().sync_all()?;
                    temp.persist(&target)?;
                }
                println!("{} is ready to use offline.", reference.info.label);
                return Ok(());
            }
            // A signed fallback URL is private to the transfer. Only use the website's name in the log.
            Err(_) => println!("Couldn’t verify the gene sets from {}.", source.name),
        }
    }
    bail!(
        "None of the listed websites returned Sandhill’s checked copy of {}.",
        reference.info.label
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn a_bad_download_leaves_the_local_file_until_the_checked_copy_arrives() {
        const BYTES: &[u8] = b"Term ID\t\tFirstGene\tSecondGene\n";
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let reference = Reference {
            info: ScGeneSetInfo {
                library: ScPathwayLibrary::GoBp2021,
                label: "Local test gene sets".into(),
                year: 2021,
                native_species: ScPathwaySpecies::Human,
                sources: vec![ScGeneSetSource {
                    name: "Local test server".into(),
                    url: format!("http://{}/gene-sets", listener.local_addr().unwrap()),
                }],
                bytes: BYTES.len() as u64,
                sha256: hex(&Sha256::digest(BYTES)),
            },
            file: "test.gmt".into(),
        };
        let corrupt = vec![b'x'; BYTES.len()];
        let server = async {
            for body in [corrupt.as_slice(), BYTES] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let byte = socket.read_u8().await.unwrap();
                    request.push(byte);
                    assert!(request.len() <= 4096);
                }
                assert!(request.starts_with(b"GET /gene-sets "));
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                socket.write_all(header.as_bytes()).await.unwrap();
                socket.write_all(body).await.unwrap();
            }
        };
        let download = tokio::task::spawn_blocking(move || {
            let project = super::super::test_common::tempdir().unwrap();
            let target = destination(project.path(), &reference).unwrap();
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, "previous, damaged file").unwrap();
            assert!(download_reference(project.path(), &reference).is_err());
            assert_eq!(
                fs::read_to_string(&target).unwrap(),
                "previous, damaged file"
            );
            download_reference(project.path(), &reference).unwrap();
            assert_eq!(fs::read(&target).unwrap(), BYTES);
            // Once checked and saved, the same request needs no transfer.
            download_reference(project.path(), &reference).unwrap();
        });
        tokio::time::timeout(Duration::from_secs(15), async {
            let ((), download) = tokio::join!(server, download);
            download.unwrap();
        })
        .await
        .expect("local library transfers did not finish");
    }
}
