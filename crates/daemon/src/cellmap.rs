//! Quiet kernel reads for the cell map. The kernel writes to a file on the
//! daemon's machine; only the completion marker travels through Jupyter.

pub mod figure;
pub mod pick;

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    CELLMAP_ABSENT, CELLMAP_MAX_CELLS, CellMapDescription, CellMapMatrix, CellMapPlace,
    CellMapSource,
};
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
        beside: Option<&'a CellMapPlace>,
    },
    Column {
        name: &'a str,
        place: Option<&'a CellMapPlace>,
    },
    Gene {
        name: &'a str,
        nth: Option<u32>,
        matrix: &'a CellMapMatrix,
        place: Option<&'a CellMapPlace>,
    },
    Genes(&'a CellMapMatrix),
    /// With a place: also what code about picked cells needs to know.
    Names {
        place: Option<&'a CellMapPlace>,
    },
}

/// What the kernel's code is called with.
struct Args<'a> {
    mode: &'static str,
    embedding: &'a str,
    components: [u32; 2],
    /// The column's or the gene's name.
    name: &'a str,
    /// Which gene of that name, from 1; 0 when it isn't said.
    nth: u32,
    matrix: Option<&'a CellMapMatrix>,
    /// The positions to hash beside others.
    beside: Option<&'a CellMapPlace>,
}

impl<'a> Read<'a> {
    pub(crate) fn values(source: &'a CellMapSource, place: Option<&'a CellMapPlace>) -> Self {
        match source {
            CellMapSource::Column { name } => Self::Column { name, place },
            CellMapSource::Gene { name, nth, matrix } => Self::Gene {
                name,
                nth: *nth,
                matrix,
                place,
            },
        }
    }

    fn args(&self) -> Args<'a> {
        let args = Args {
            mode: "names",
            embedding: "",
            components: [0, 0],
            name: "",
            nth: 0,
            matrix: None,
            beside: None,
        };
        let (embedding, components) = match self {
            Self::Points {
                embedding,
                components,
                ..
            } => (*embedding, *components),
            Self::Column {
                place: Some(place), ..
            }
            | Self::Gene {
                place: Some(place), ..
            }
            | Self::Names { place: Some(place) } => (place.embedding.as_str(), place.components),
            _ => ("", [0, 0]),
        };
        let args = Args {
            embedding,
            components,
            ..args
        };
        match self {
            Self::Describe => Args {
                mode: "describe",
                ..args
            },
            Self::Points { beside, .. } => Args {
                mode: "points",
                beside: *beside,
                ..args
            },
            Self::Column { name, .. } => Args {
                mode: "column",
                name,
                ..args
            },
            Self::Gene {
                name, nth, matrix, ..
            } => Args {
                mode: "gene",
                name,
                nth: nth.unwrap_or(0),
                matrix: Some(matrix),
                ..args
            },
            Self::Genes(matrix) => Args {
                mode: "genes",
                matrix: Some(matrix),
                ..args
            },
            Self::Names { .. } => args,
        }
    }
}

/// A matrix's fields as the kernel's code names them.
fn matrix_fields(matrix: Option<&CellMapMatrix>) -> Vec<(&'static str, &str)> {
    match matrix {
        None => Vec::new(),
        Some(CellMapMatrix::Raw) => vec![("kind", "raw")],
        Some(CellMapMatrix::X) => vec![("kind", "x")],
        Some(CellMapMatrix::Layer { name }) => vec![("kind", "layer"), ("name", name)],
        Some(CellMapMatrix::SeuratLayer { assay, layer }) => {
            vec![("kind", "seurat_layer"), ("assay", assay), ("layer", layer)]
        }
        Some(CellMapMatrix::Assay { name }) => vec![("kind", "assay"), ("name", name)],
    }
}

/// The code of a read. What goes wrong in it is printed, not raised: a
/// kernel that an older Sandhill started may drop what waits behind an error
/// (`startup`), which may be the user's own code.
pub(crate) fn code(language: &str, path: &[String], file: &str, read: &Read<'_>) -> Option<String> {
    let args = read.args();
    let (mode, [x, y], nth) = (args.mode, args.components, args.nth);
    let file = variables::literal(file);
    let embedding = variables::literal(args.embedding);
    let name = variables::literal(args.name);
    let matrix = |equals: &str, quote: &str| {
        matrix_fields(args.matrix)
            .into_iter()
            .map(|(field, value)| {
                format!("{quote}{field}{quote}{equals}{}", variables::literal(value))
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    match language.to_ascii_lowercase().as_str() {
        "r" => {
            let path = variables::r_strings(path);
            let matrix = matrix(" = ", "");
            let beside = args.beside.map_or("NULL".into(), |p| {
                let [x, y] = p.components;
                format!("list({}, c({x}, {y}))", variables::literal(&p.embedding))
            });
            Some(format!(
                "local({{\n  .read_cellmap <- function(.path, .file, .mode, .embedding, .components, .column, .nth, .matrix, .beside, .max_cells) {{\n{R_WALK}{R_OBJECT}{R}\n  }}\n  invisible(tryCatch(\n    .read_cellmap({path}, {file}, \"{mode}\", {embedding}, c({x}, {y}), {name}, {nth}, list({matrix}), {beside}, {CELLMAP_MAX_CELLS}),\n    error = function(e) cat(\"SANDHILL_CELLMAP\\tfailed\\t\", gsub(\"[[:space:]]+\", \" \", conditionMessage(e)), \"\\n\", sep = \"\")))\n}})"
            ))
        }
        "python" | "python3" => {
            let path = variables::python_strings(path);
            let matrix = matrix(": ", "\"");
            let beside = args.beside.map_or("None".into(), |p| {
                let [x, y] = p.components;
                format!("({}, ({x}, {y}))", variables::literal(&p.embedding))
            });
            let source = format!(
                "def read_cellmap(path, file, mode, embedding, components, column, nth, which, beside, max_cells):\n    ns = _sandhill_ns\n{PYTHON_WALK}{PYTHON_OBJECT}{PYTHON}\ntry:\n    read_cellmap({path}, {file}, \"{mode}\", {embedding}, ({x}, {y}), {name}, {nth}, {{{matrix}}}, {beside}, {CELLMAP_MAX_CELLS})\nexcept Exception as why:\n    print(\"SANDHILL_CELLMAP\\tfailed\\t\" + \" \".join(f\"{{type(why).__name__}}: {{why}}\".split()))"
            );
            Some(format!(
                "exec({}, {{'_sandhill_ns': get_ipython().user_ns}})",
                variables::literal(&source)
            ))
        }
        _ => None,
    }
}

/// What the kernel's code says when it has finished. A column, a gene or a
/// matrix the object doesn't have, or a name that several genes share, is
/// an error.
pub(crate) fn completion(stdout: &str) -> Result<&str> {
    let said = stdout
        .lines()
        .find_map(|line| line.strip_prefix("SANDHILL_CELLMAP\t"))
        .context("the session did not finish writing the cell map")?
        .trim_end();
    if let Some(why) = said.strip_prefix("failed\t") {
        bail!("could not read the cell map: {why}");
    }
    if said == "absent" {
        bail!(CELLMAP_ABSENT);
    }
    if let Some(genes) = said.strip_prefix("shared\t") {
        bail!("{genes} genes have this name; say which one is meant");
    }
    Ok(said)
}

/// The hash of a payload, for a map to tell whether it has it already.
pub(crate) fn hash(mut file: &std::fs::File) -> std::io::Result<String> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut hasher = Sha256::new();
    let mut piece = vec![0; 1 << 20];
    loop {
        match file.read(&mut piece)? {
            0 => break,
            n => hasher.update(&piece[..n]),
        }
    }
    file.seek(SeekFrom::Start(0))?;
    Ok(sandhill_proto::hex(&hasher.finalize()))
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
