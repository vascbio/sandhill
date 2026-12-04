//! Quiet kernel reads for the cell map. The kernel writes to a file on the
//! daemon's machine; only the completion marker travels through Jupyter.

use anyhow::{Context, Result};
use sandhill_proto::{CELLMAP_MAX_CELLS, CellMapDescription};
use sha2::{Digest, Sha256};

use crate::variables::{self, PYTHON_WALK, R_WALK};

pub(crate) const PYTHON_OBJECT: &str = include_str!("cellmap/object.py");
pub(crate) const R_OBJECT: &str = include_str!("cellmap/object.R");
const PYTHON: &str = include_str!("cellmap/read.py");
const R: &str = include_str!("cellmap/read.R");

pub(crate) enum Read<'a> {
    Describe,
    Points {
        embedding: &'a str,
        components: [u32; 2],
    },
    Column(&'a str),
    Names,
}

impl Read<'_> {
    fn args(&self) -> (&'static str, &str, [u32; 2], &str) {
        match self {
            Self::Describe => ("describe", "", [0, 0], ""),
            Self::Points {
                embedding,
                components,
            } => ("points", embedding, *components, ""),
            Self::Column(name) => ("column", "", [0, 0], name),
            Self::Names => ("names", "", [0, 0], ""),
        }
    }
}

pub(crate) fn code(language: &str, path: &[String], file: &str, read: &Read<'_>) -> Option<String> {
    let (mode, embedding, [x, y], column) = read.args();
    let file = variables::literal(file);
    let embedding = variables::literal(embedding);
    let column = variables::literal(column);
    match language.to_ascii_lowercase().as_str() {
        "r" => {
            let path = variables::r_strings(path);
            Some(format!(
                "local({{\n  .read_cellmap <- function(.path, .file, .mode, .embedding, .components, .column, .max_cells) {{\n{R_WALK}{R_OBJECT}{R}\n  }}\n  invisible(.read_cellmap({path}, {file}, \"{mode}\", {embedding}, c({x}, {y}), {column}, {CELLMAP_MAX_CELLS}))\n}})"
            ))
        }
        "python" | "python3" => {
            let path = variables::python_strings(path);
            let source = format!(
                "def read_cellmap(path, file, mode, embedding, components, column, max_cells):\n    ns = _sandhill_ns\n{PYTHON_WALK}{PYTHON_OBJECT}{PYTHON}\nread_cellmap({path}, {file}, \"{mode}\", {embedding}, ({x}, {y}), {column}, {CELLMAP_MAX_CELLS})"
            );
            Some(format!(
                "exec({}, {{'_sandhill_ns': get_ipython().user_ns}})",
                variables::literal(&source)
            ))
        }
        _ => None,
    }
}

pub(crate) fn completion(stdout: &str) -> Result<&str> {
    stdout
        .lines()
        .find_map(|line| line.strip_prefix("SANDHILL_CELLMAP\t"))
        .context("the session did not finish writing the cell map")
}

pub(crate) fn description(file: std::fs::File) -> Result<CellMapDescription> {
    let mut description: CellMapDescription =
        serde_json::from_reader(std::io::BufReader::new(file))
            .context("could not read the cell map description")?;
    for embedding in &mut description.embeddings {
        let fingerprint = &mut embedding.fingerprint;
        fingerprint.sample_hash =
            sandhill_proto::hex(&Sha256::digest(fingerprint.sample_hash.as_bytes()));
    }
    Ok(description)
}
