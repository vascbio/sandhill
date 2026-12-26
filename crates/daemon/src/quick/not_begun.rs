//! A step of an approved card that couldn't begin with the project closed
//! (`server/alone.rs`). The agent is told; its page says it too, from when
//! the project is open until the step runs or its choices change (Juanjose,
//! 2026-12-25). It is on the disk until then, a file for each project at
//! most.

use std::path::{Path, PathBuf};

use anyhow::Result;
use sandhill_proto::GuideNotBegun;
use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;
/// Not a card's: no daemon, of any age, takes the one for the other.
const FILE: &str = "not-begun-";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct NotBegun {
    version: u32,
    pub project: String,
    /// The analysis's own (`super::number`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub told: GuideNotBegun,
}

impl NotBegun {
    pub fn new(project: String, number: Option<String>, told: GuideNotBegun) -> Self {
        Self {
            version: VERSION,
            project,
            number,
            told,
        }
    }

    pub fn read_all(dir: &Path) -> Vec<Self> {
        let read = |path: PathBuf| serde_json::from_slice::<Self>(&std::fs::read(path).ok()?).ok();
        super::approved::files(dir, FILE)
            .filter_map(read)
            .filter(|step| step.version == VERSION)
            .collect()
    }

    fn file(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{FILE}{}.json", self.told.id))
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        crate::files::write_atomic(&self.file(dir), &serde_json::to_vec(self)?)
    }

    pub fn forget(&self, dir: &Path) {
        if let Err(err) = std::fs::remove_file(self.file(dir))
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("a step that has begun since is still said not to have: {err}");
        }
    }
}
