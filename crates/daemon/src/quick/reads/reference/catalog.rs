//! Published file names, byte counts and SHA-256 digests for the fixed Ensembl release.

use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Context, Result};
use sandhill_proto::{
    ReadsIndex, ReadsOrganism, ReadsReferenceFile, ReadsReferenceOrigin, ReadsReferenceRole,
    ReadsReferenceSpecies,
};
use serde::Deserialize;

const ENSEMBL: &str = "https://ftp.ensembl.org/pub/release-116";
const RELEASE: &str = "116";

#[derive(Deserialize)]
pub(super) struct Species {
    id: String,
    name: String,
    scientific_name: String,
    genome: String,
    files: Vec<Pin>,
}

#[derive(Deserialize)]
struct Pin {
    path: String,
    bytes: u64,
    sha256: String,
    role: ReadsReferenceRole,
}

static CATALOG: LazyLock<Vec<Species>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../assets/quick/reads-ensembl.json"))
        .expect("the shipped Ensembl file pins")
});

impl Species {
    pub(super) fn summary(&self) -> ReadsReferenceSpecies {
        ReadsReferenceSpecies {
            organism: ReadsOrganism::Other,
            species: self.id.clone(),
            name: self.name.clone(),
            scientific_name: self.scientific_name.clone(),
            provider: "Ensembl".into(),
            release: RELEASE.into(),
            genome: self.genome.clone(),
        }
    }

    pub(super) fn origin(&self) -> ReadsReferenceOrigin {
        ReadsReferenceOrigin::Ensembl {
            species: self.id.clone(),
            name: self.name.clone(),
        }
    }

    pub(super) fn files(&self, index: ReadsIndex) -> Vec<ReadsReferenceFile> {
        self.files
            .iter()
            .filter(|file| match index {
                ReadsIndex::Small => file.role != ReadsReferenceRole::Genome,
                ReadsIndex::Full => true,
                ReadsIndex::SingleCell => file.role != ReadsReferenceRole::Transcripts,
            })
            .map(|file| ReadsReferenceFile {
                name: Path::new(&file.path)
                    .file_name()
                    .expect("a reference file name")
                    .to_string_lossy()
                    .into_owned(),
                url: format!("{ENSEMBL}/{}", file.path),
                md5: String::new(),
                bytes: file.bytes,
                ready: false,
                sha256: Some(file.sha256.clone()),
                role: Some(file.role),
                input: None,
            })
            .collect()
    }
}

pub(super) fn find(species: &str) -> Result<&'static Species> {
    CATALOG
        .iter()
        .find(|known| known.id == species)
        .context("Choose a species from Sandhill's list of Ensembl references.")
}

pub(super) fn list() -> impl Iterator<Item = ReadsReferenceSpecies> {
    CATALOG.iter().map(Species::summary)
}
