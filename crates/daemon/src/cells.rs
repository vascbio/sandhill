//! Agents' edits to documents that no window has open: a code cell added
//! after another, or a cell's code replaced. Quarto and R Markdown chunks
//! ([`chunks`]), notebook cells, and code appended to an R or Python script.
//! The file is replaced atomically, as the app's own saves are, and only if
//! nobody else wrote it since it was read.

use std::path::Path;

use anyhow::{Context, Result, bail};
use sandhill_proto::{CellMove, ChunkNow, ChunksNow, SavedChunks};
use serde_json::{Value, json};

use crate::journal::Journal;
use crate::line_ends::{kept, shown};
use crate::qmd::{self, Chunk};
use crate::{files, notebook, outputs, sidecar, ties};

pub mod chunks;

use chunks::{Change, Named, Place};

/// Languages a cell can run in.
const RUNNABLE: [&str; 2] = ["r", "python"];

#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    /// The cell's id after the edit; empty for a script.
    pub cell_id: String,
    pub language: String,
    /// The kernel the document asks for: a notebook's kernelspec, or the
    /// `jupyter:` kernel of a Quarto document's front matter.
    pub kernel: Option<String>,
    /// A cell added: the one named, or the user's, that it went under.
    pub after: Option<String>,
    /// A notebook's cell deleted: what it held.
    pub held: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Quarto,
    Notebook,
    Script(&'static str),
}

pub fn kind(path: &Path) -> Option<Kind> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    Some(match ext.as_str() {
        "qmd" | "rmd" => Kind::Quarto,
        "ipynb" => Kind::Notebook,
        "r" => Kind::Script("r"),
        "py" => Kind::Script("python"),
        _ => return None,
    })
}

/// `r` or `python` for the names people and kernels use.
pub fn normalize_language(language: &str) -> String {
    match language.trim().to_ascii_lowercase().as_str() {
        "py" | "python3" | "python" => "python".into(),
        other => other.into(),
    }
}

/// What an edit of a file wrote.
#[derive(Debug)]
pub struct Written {
    pub edited: Edited,
    /// A Quarto document's text before and after, its chunks' results still
    /// under the ids they had.
    chunks: Option<Renumbered>,
}

#[derive(Debug)]
struct Renumbered {
    before: String,
    after: String,
    /// The new chunk, if one was added.
    added: Option<usize>,
}

/// Where a new cell goes.
#[derive(Debug, Clone, Copy)]
pub enum After<'a> {
    /// Under the cell an agent named.
    Named(Named<'a>),
    /// Under the one the user was last seen in, if it is still there.
    Seen(&'a str),
    Last,
}

/// Adds `code` as a new cell.
pub fn add_cell(path: &str, code: &str, language: Option<&str>, after: After) -> Result<Written> {
    let resolved = files::resolve(path)?;
    if kind_of(&resolved)? == Kind::Quarto {
        return write_chunk(path, |text, all| {
            let after = match after {
                After::Named(named) => Some(chunks::find_place(all, &named, path)?),
                After::Seen(id) => all.iter().position(|chunk| chunk.cell_id == id),
                After::Last => None,
            };
            let language = chunk_language(text, all, after, language, path)?;
            let place = after.map_or(Place::Last, Place::Under);
            let (change, new) = chunks::add(text, all, place, &language, code)?;
            let above = after.map(|after| all[after].cell_id.clone());
            Ok((change, new, Some(above)))
        });
    }
    let add = |after| {
        let written = write_cell(path, |text| {
            add_cell_to_text(&resolved, text, code, language, after, path)
        });
        written.map(|mut written| {
            written.edited.after = after.map(str::to_owned);
            written
        })
    };
    match after {
        After::Named(named) => add(Some(named.id)),
        After::Seen(id) => add(Some(id)).or_else(|_| add(None)),
        After::Last => add(None),
    }
}

fn write_cell(path: &str, edit: impl FnOnce(&str) -> Result<(String, Edited)>) -> Result<Written> {
    let read = files::read_text(path)?;
    let (text, edited) = edit(&read.text)?;
    files::write_text(path, &text, Some(read.mtime_ms))?;
    Ok(Written {
        edited,
        chunks: None,
    })
}

/// Makes one change of a Quarto document's text, which `edit` gives with the
/// chunk it is about, and for a new one the chunk it was put under.
fn write_chunk(
    path: &str,
    edit: impl FnOnce(&str, &[Chunk]) -> Result<(Change, usize, Option<Option<String>>)>,
) -> Result<Written> {
    let read = files::read_text(path)?;
    let before = shown(&read.text).into_owned();
    let (change, at, new) = edit(&before, &qmd::parse_chunks(&before))?;
    let after = change.apply(&before);
    files::write_text(path, &kept(&read.text, &after, None), Some(read.mtime_ms))?;
    let chunk = qmd::parse_chunks(&after).swap_remove(at);
    let python = chunk.language == "python";
    Ok(Written {
        edited: Edited {
            cell_id: chunk.cell_id,
            language: chunk.language,
            kernel: python.then(|| qmd::front_matter_kernel(&after)).flatten(),
            after: new.clone().flatten(),
            held: None,
        },
        chunks: Some(Renumbered {
            before,
            after,
            added: new.is_some().then_some(at),
        }),
    })
}

impl Written {
    /// Each chunk's result to the id the chunk has now, as when a window
    /// saves the page: before the chunk just written runs, whose id can
    /// have been another's.
    pub fn move_results(&self, journal: &Journal, file: &str) -> Result<()> {
        let Some(Renumbered {
            before,
            after,
            added,
        }) = &self.chunks
        else {
            return Ok(());
        };
        let saved = outputs::file_outputs(journal, file)?;
        if saved.cells.is_empty() {
            return Ok(());
        }
        let ties = ties::tie_saved(
            before,
            &qmd::parse_chunks(before),
            &saved.cells,
            &saved.quarto_sources,
        );
        let now = qmd::parse_chunks(after);
        let found = ties.runs.iter().enumerate().filter_map(|(old, run)| {
            let new = old + usize::from(added.is_some_and(|added| old >= added));
            let (from, to) = (saved.cells[(*run)?].cell_id.clone(), now.get(new)?);
            let to = to.cell_id.clone();
            Some(CellMove { from, to })
        });
        let found: Vec<CellMove> = found.collect();
        let text = SavedChunks {
            text: after.clone(),
            cell_ids: found.iter().map(|moved| moved.to.clone()).collect(),
        };
        sidecar::move_outputs(journal, file, &found, Some(&text))?;
        Ok(())
    }
}

/// The chunks of the Quarto document `file` as it is on disk, and which of
/// its results is whose, though the file may have changed since they ran.
pub fn chunks_on_disk(journal: &Journal, file: &str) -> Result<ChunksNow> {
    let text = files::read_text(file)?.text;
    let text = shown(&text);
    let found = qmd::parse_chunks(&text);
    let saved = outputs::file_outputs(journal, file)?;
    let ties = ties::tie_saved(&text, &found, &saved.cells, &saved.quarto_sources);
    let chunks = found.iter().zip(ties.runs).map(|(chunk, run)| ChunkNow {
        cell_id: chunk.cell_id.clone(),
        language: chunk.language.clone(),
        line: chunk.open_line as u32,
        code: ties::code_of(chunk),
        run: run.map(|run| saved.cells[run].run.clone()),
        ran_ms: run.map(|run| saved.cells[run].started_ms),
    });
    Ok(ChunksNow {
        chunks: chunks.collect(),
        ..ChunksNow::default()
    })
}

/// [`add_cell`] on the text of a notebook or a script.
fn add_cell_to_text(
    resolved: &Path,
    text: &str,
    code: &str,
    language: Option<&str>,
    after: Option<&str>,
    path: &str,
) -> Result<(String, Edited)> {
    let language = language.map(normalize_language);
    Ok(match kind_of(resolved)? {
        Kind::Quarto => bail!("{path} is written chunk by chunk"),
        Kind::Notebook => add_notebook_cell(text, code, language, after, path)?,
        Kind::Script(own) => {
            if let Some(language) = language.filter(|l| l != own) {
                bail!(
                    "{path} is {} script; it can't hold {language} code",
                    sandhill_proto::with_article(own)
                );
            }
            let edited = Edited {
                cell_id: String::new(),
                language: own.into(),
                kernel: None,
                after: None,
                held: None,
            };
            let after = append(&shown(text), &shown(code));
            (kept(text, &after, None), edited)
        }
    })
}

/// Replaces the code of `cell`.
pub fn edit_cell(path: &str, cell: Named, code: &str) -> Result<Written> {
    let resolved = files::resolve(path)?;
    match kind_of(&resolved)? {
        Kind::Quarto => write_chunk(path, |text, all| {
            let at = chunks::find(all, &cell, path)?;
            Ok((chunks::set_code(text, all, at, code)?, at, None))
        }),
        Kind::Notebook => write_cell(path, |text| edit_notebook_cell(text, cell.id, code, path)),
        Kind::Script(_) => bail!("a script has no cells; edit {path} as a file instead"),
    }
}

/// Removes cell `cell_id` of a Jupyter notebook. Returns the cell as it
/// was (its id, and the notebook's language and kernel).
pub fn delete_cell(path: &str, cell_id: &str) -> Result<Edited> {
    let resolved = files::resolve(path)?;
    let written = write_cell(path, |text| {
        delete_cell_in_text(&resolved, text, cell_id, path)
    })?;
    Ok(written.edited)
}

/// [`delete_cell`] on a document's text. Only a notebook's cells can be
/// deleted: a Quarto document's chunks are part of its prose, and with no
/// window open nobody could bring one back.
fn delete_cell_in_text(
    resolved: &Path,
    text: &str,
    cell_id: &str,
    path: &str,
) -> Result<(String, Edited)> {
    if kind_of(resolved)? != Kind::Notebook {
        bail!("only a Jupyter notebook's cells can be deleted; edit {path} as a file instead");
    }
    let mut nb = parse_notebook(text, path)?;
    let index = find_cell(&nb, cell_id, path)?;
    let language = notebook_language(&nb).unwrap_or_else(|| "python".into());
    let kernel = kernel_name(&nb);
    let held = join_source(&nb["cells"][index]["source"]);
    if let Some(cells) = nb["cells"].as_array_mut() {
        cells.remove(index);
    }
    Ok((
        write_notebook(&nb)?,
        Edited {
            cell_id: cell_id.into(),
            language,
            kernel,
            after: None,
            held: Some(held),
        },
    ))
}

/// A cell's language and code as the file has it.
pub fn cell_code(path: &str, cell_id: &str) -> Result<Option<(String, String)>> {
    let resolved = files::resolve(path)?;
    let text = files::read_text(path)?.text;
    Ok(match kind_of(&resolved)? {
        Kind::Quarto => qmd::parse_chunks(&text)
            .into_iter()
            .find(|c| c.cell_id == cell_id)
            .map(|c| (c.language, c.code)),
        Kind::Notebook => {
            let nb = parse_notebook(&text, path)?;
            let language = notebook_language(&nb).unwrap_or_default();
            cells(&nb)
                .iter()
                .find(|c| c["id"] == cell_id)
                .map(|c| (language, join_source(&c["source"])))
        }
        Kind::Script(_) => None,
    })
}

fn kind_of(path: &Path) -> Result<Kind> {
    kind(path).with_context(|| {
        format!(
            "{} is not a notebook, a Quarto or R Markdown document, or an R or Python script",
            path.display()
        )
    })
}

/// The language of a new chunk under chunk `after` (else the last): the one
/// `asked` for, else that chunk's, another's, or the document's.
pub fn chunk_language(
    text: &str,
    chunks: &[Chunk],
    after: Option<usize>,
    asked: Option<&str>,
    path: &str,
) -> Result<String> {
    let anchor = after.map_or(chunks.last(), |at| chunks.get(at));
    let runs = |chunk: &&Chunk| RUNNABLE.contains(&chunk.language.as_str());
    let near = anchor
        .filter(runs)
        .or_else(|| chunks.iter().find(runs))
        .map(|chunk| chunk.language.clone());
    let language = asked
        .map(normalize_language)
        .or(near)
        .or_else(|| qmd::front_matter_kernel(text).map(|_| "python".into()))
        .or_else(|| path.to_lowercase().ends_with(".rmd").then(|| "r".into()))
        .context("say which `language` the cell is in (r or python)")?;
    if !RUNNABLE.contains(&language.as_str()) {
        bail!("cells can be r or python, not {language}");
    }
    Ok(language)
}

fn add_notebook_cell(
    text: &str,
    code: &str,
    language: Option<String>,
    after: Option<&str>,
    path: &str,
) -> Result<(String, Edited)> {
    let mut nb = parse_notebook(text, path)?;
    give_cells_ids(&mut nb);
    let own = notebook_language(&nb);
    let language = match (language, own) {
        (Some(asked), Some(own)) if asked != own => {
            bail!(
                "{path} is {} notebook; it can't hold {asked} code",
                sandhill_proto::with_article(&own)
            )
        }
        (Some(language), _) | (None, Some(language)) => language,
        (None, None) => "python".into(),
    };
    let index = match after {
        Some(id) => find_cell(&nb, id, path)? + 1,
        None => cells(&nb).len(),
    };
    let id = new_cell_id(&nb);
    let cell = json!({
        "cell_type": "code",
        "execution_count": null,
        "id": id,
        "metadata": {},
        "outputs": [],
        "source": notebook::split_lines(code.trim_end_matches('\n')),
    });
    if let Some(list) = nb["cells"].as_array_mut() {
        list.insert(index, cell);
    }
    let kernel = kernel_name(&nb);
    Ok((
        write_notebook(&nb)?,
        Edited {
            cell_id: id,
            language,
            kernel,
            after: None,
            held: None,
        },
    ))
}

fn edit_notebook_cell(
    text: &str,
    cell_id: &str,
    code: &str,
    path: &str,
) -> Result<(String, Edited)> {
    let mut nb = parse_notebook(text, path)?;
    let index = find_cell(&nb, cell_id, path)?;
    let language = notebook_language(&nb).unwrap_or_else(|| "python".into());
    let kernel = kernel_name(&nb);
    let cell = &mut nb["cells"][index];
    if cell["cell_type"] != "code" {
        bail!("cell {cell_id} of {path} is not a code cell");
    }
    let code = kept(
        &join_source(&cell["source"]),
        code.trim_end_matches('\n'),
        None,
    );
    cell["source"] = json!(notebook::split_lines(&code));
    // Its outputs were of the old code.
    cell["outputs"] = json!([]);
    cell["execution_count"] = Value::Null;
    Ok((
        write_notebook(&nb)?,
        Edited {
            cell_id: cell_id.into(),
            language,
            kernel,
            after: None,
            held: None,
        },
    ))
}

fn parse_notebook(text: &str, path: &str) -> Result<Value> {
    let nb: Value =
        serde_json::from_str(text).with_context(|| format!("{path} is not a Jupyter notebook"))?;
    if !nb["cells"].is_array() {
        bail!("{path} is not a Jupyter notebook");
    }
    if nb["nbformat"] != 4 {
        bail!("{path} is not an nbformat 4 notebook");
    }
    Ok(nb)
}

fn cells(nb: &Value) -> &[Value] {
    nb["cells"].as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn find_cell(nb: &Value, id: &str, path: &str) -> Result<usize> {
    cells(nb)
        .iter()
        .position(|c| c["id"] == id)
        .with_context(|| format!("{path} has no cell {id}"))
}

/// Notebooks older than nbformat 4.5 have no cell ids; they get them, as
/// Jupyter gives them when it saves such a notebook.
fn give_cells_ids(nb: &mut Value) {
    let missing = cells(nb).iter().any(|c| !c["id"].is_string());
    if !missing {
        return;
    }
    let count = cells(nb).len();
    for i in 0..count {
        if !nb["cells"][i]["id"].is_string() {
            let id = new_cell_id(nb);
            nb["cells"][i]["id"] = json!(id);
        }
    }
    if nb["nbformat_minor"].as_u64().unwrap_or(0) < 5 {
        nb["nbformat_minor"] = json!(5);
    }
}

fn new_cell_id(nb: &Value) -> String {
    loop {
        let id = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        if !cells(nb).iter().any(|c| c["id"] == id.as_str()) {
            return id;
        }
    }
}

fn notebook_language(nb: &Value) -> Option<String> {
    let metadata = &nb["metadata"];
    metadata["kernelspec"]["language"]
        .as_str()
        .or_else(|| metadata["language_info"]["name"].as_str())
        .map(normalize_language)
}

fn kernel_name(nb: &Value) -> Option<String> {
    nb["metadata"]["kernelspec"]["name"]
        .as_str()
        .map(str::to_string)
}

fn join_source(source: &Value) -> String {
    match source {
        Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect(),
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

/// The notebook as nbformat writes it: keys sorted, one-space indent.
pub(crate) fn write_notebook(nb: &Value) -> Result<String> {
    use serde::Serialize;
    let mut out = Vec::new();
    let mut json = serde_json::Serializer::with_formatter(
        &mut out,
        serde_json::ser::PrettyFormatter::with_indent(b" "),
    );
    nb.serialize(&mut json)?;
    out.push(b'\n');
    Ok(String::from_utf8(out)?)
}

/// A script's text with `code` added at its end, a blank line apart.
fn append(text: &str, code: &str) -> String {
    let code = code.trim_end_matches('\n');
    let separator = if text.trim().is_empty() {
        ""
    } else if text.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{}{separator}{code}\n", text.trim_end_matches(' '))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named<'a>(id: &'a str, code: Option<&'a str>) -> Named<'a> {
        Named {
            id,
            code,
            line: None,
            asks: "old_code",
        }
    }

    fn file(dir: &Path, name: &str, text: &str) -> String {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn a_chunk_goes_after_the_one_named_or_the_last() {
        let dir = tempfile::tempdir().unwrap();
        let doc = file(
            dir.path(),
            "a.qmd",
            "# QC\n\n```{r setup}\nlibrary(x)\n```\n\nText.\n\n```{r}\nplot(1)\n```\n",
        );
        let edited = add_cell(&doc, "dim(x)\n", None, After::Named(named("setup", None)))
            .unwrap()
            .edited;
        assert_eq!(edited.cell_id, "chunk-2");
        assert_eq!(edited.language, "r");
        let text = std::fs::read_to_string(&doc).unwrap();
        assert_eq!(
            text,
            "# QC\n\n```{r setup}\nlibrary(x)\n```\n\n```{r}\ndim(x)\n```\n\nText.\n\n```{r}\nplot(1)\n```\n"
        );
        // The chunk that was second is third now.
        let ids: Vec<String> = qmd::parse_chunks(&text)
            .into_iter()
            .map(|c| c.cell_id)
            .collect();
        assert_eq!(ids, ["setup", "chunk-2", "chunk-3"]);

        let edited = add_cell(&doc, "summary(x)", None, After::Last)
            .unwrap()
            .edited;
        assert_eq!(edited.cell_id, "chunk-4");
        let text = std::fs::read_to_string(&doc).unwrap();
        assert!(
            text.ends_with("plot(1)\n```\n\n```{r}\nsummary(x)\n```\n"),
            "{text}"
        );
    }

    #[test]
    fn a_chunk_gets_a_language_from_its_neighbours_or_the_front_matter() {
        let dir = tempfile::tempdir().unwrap();
        let doc = file(
            dir.path(),
            "b.qmd",
            "---\njupyter: conda-env-omicverse-py\n---\n\nNo code yet.",
        );
        let edited = add_cell(&doc, "import scanpy as sc", None, After::Last)
            .unwrap()
            .edited;
        assert_eq!(edited.language, "python");
        assert_eq!(edited.kernel.as_deref(), Some("conda-env-omicverse-py"));
        assert_eq!(edited.cell_id, "chunk-1");
        let text = std::fs::read_to_string(&doc).unwrap();
        assert!(
            text.ends_with("No code yet.\n\n```{python}\nimport scanpy as sc\n```\n"),
            "{text}"
        );

        let bare = file(dir.path(), "c.qmd", "Just prose.\n");
        let err = add_cell(&bare, "x", None, After::Last).unwrap_err();
        assert!(format!("{err}").contains("language"), "{err}");
        let err = add_cell(&doc, "x", None, After::Named(named("nope", Some("y")))).unwrap_err();
        assert!(
            format!("{err}").contains("Its chunks are chunk-1 (line 7)"),
            "{err}"
        );
    }

    #[test]
    fn a_chunk_s_code_is_replaced_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let doc = file(
            dir.path(),
            "d.Rmd",
            "```{r load}\r\nx <- read()\r\n```\r\n\r\n```{r}\r\n```\r\n",
        );
        let edited = edit_cell(
            &doc,
            named("load", Some("x <- read()")),
            "x <- read(\"a.csv\")\n",
        )
        .unwrap()
        .edited;
        assert_eq!(edited.cell_id, "load");
        let edited = edit_cell(&doc, named("chunk-2", Some("")), "head(x)")
            .unwrap()
            .edited;
        assert_eq!(edited.cell_id, "chunk-2");
        let text = std::fs::read_to_string(&doc).unwrap();
        assert_eq!(
            text,
            "```{r load}\r\nx <- read(\"a.csv\")\r\n```\r\n\r\n```{r}\r\nhead(x)\r\n```\r\n"
        );
        assert_eq!(
            cell_code(&doc, "chunk-2").unwrap(),
            Some(("r".into(), "head(x)".into()))
        );
        // Changed since it was read: nothing is written.
        let err = edit_cell(&doc, named("chunk-2", Some("tail(x)")), "dim(x)").unwrap_err();
        assert!(format!("{err}").contains("head(x)"), "{err}");
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), text);
    }

    #[test]
    fn notebook_cells_are_added_and_edited() {
        let dir = tempfile::tempdir().unwrap();
        let nb = json!({
            "cells": [
                {"cell_type": "markdown", "id": "m1", "metadata": {}, "source": ["# Title"]},
                {"cell_type": "code", "id": "c1", "metadata": {}, "execution_count": 3,
                 "outputs": [{"output_type": "stream", "name": "stdout", "text": ["1\n"]}],
                 "source": ["print(1)"]},
            ],
            "metadata": {"kernelspec": {"name": "conda-env-omicverse-py", "language": "python", "display_name": "omicverse"}},
            "nbformat": 4,
            "nbformat_minor": 5,
        });
        let doc = file(dir.path(), "e.ipynb", &serde_json::to_string(&nb).unwrap());
        let edited = add_cell(
            &doc,
            "x = 1\ny = 2\n",
            None,
            After::Named(named("m1", None)),
        )
        .unwrap()
        .edited;
        assert_eq!(edited.language, "python");
        assert_eq!(edited.kernel.as_deref(), Some("conda-env-omicverse-py"));
        let text = std::fs::read_to_string(&doc).unwrap();
        assert!(text.starts_with("{\n \"cells\": [\n  {\n"), "{text}");
        let written: Value = serde_json::from_str(&text).unwrap();
        let ids: Vec<&str> = written["cells"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["m1", edited.cell_id.as_str(), "c1"]);
        assert_eq!(written["cells"][1]["source"], json!(["x = 1\n", "y = 2"]));

        edit_cell(&doc, named("c1", None), "print(2)").unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&doc).unwrap()).unwrap();
        assert_eq!(written["cells"][2]["source"], json!(["print(2)"]));
        assert_eq!(written["cells"][2]["outputs"], json!([]));
        assert_eq!(written["cells"][2]["execution_count"], Value::Null);

        let err = add_cell(&doc, "x <- 1", Some("r"), After::Last).unwrap_err();
        assert!(format!("{err}").contains("python notebook"), "{err}");
    }

    #[test]
    fn old_notebooks_get_cell_ids() {
        let dir = tempfile::tempdir().unwrap();
        let nb = json!({
            "cells": [{"cell_type": "code", "metadata": {}, "execution_count": null, "outputs": [], "source": "1"}],
            "metadata": {},
            "nbformat": 4,
            "nbformat_minor": 2,
        });
        let doc = file(dir.path(), "f.ipynb", &nb.to_string());
        let edited = add_cell(&doc, "2", None, After::Last).unwrap().edited;
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&doc).unwrap()).unwrap();
        assert_eq!(written["nbformat_minor"], 5);
        assert!(written["cells"][0]["id"].is_string());
        assert_eq!(written["cells"][1]["id"], edited.cell_id.as_str());
    }

    #[test]
    fn windows_line_ends_stay() {
        let dir = tempfile::tempdir().unwrap();
        let read = |path: &str| std::fs::read_to_string(path).unwrap();
        for (text, wanted) in [
            ("x <- 1\r\n", "x <- 1\r\n\r\ny <- 2\r\nz <- 3\r\n"),
            // Without an end at the last line, and one line of the Mac.
            (
                "w <- 0\r\nv <- 0\nx <- 1\r\nu <- 0",
                "w <- 0\r\nv <- 0\nx <- 1\r\nu <- 0\r\n\r\ny <- 2\r\nz <- 3\r\n",
            ),
        ] {
            let script = file(dir.path(), "w.R", text);
            add_cell(&script, "y <- 2\nz <- 3", None, After::Last).unwrap();
            assert_eq!(read(&script), wanted);
        }
        let cell = json!({"cell_type": "code", "id": "genes", "metadata": {}, "outputs": [],
            "execution_count": null, "source": "x = 1\r\ny = 2"});
        let nb = json!({"cells": [cell], "metadata": {}, "nbformat": 4, "nbformat_minor": 5});
        let nb = file(dir.path(), "w.ipynb", &nb.to_string());
        edit_cell(&nb, named("genes", None), "x = 1\ny = 3\nz = 4").unwrap();
        let after: Value = serde_json::from_str(&read(&nb)).unwrap();
        assert_eq!(
            join_source(&after["cells"][0]["source"]),
            "x = 1\r\ny = 3\r\nz = 4"
        );
    }

    #[test]
    fn scripts_get_the_code_at_their_end() {
        let dir = tempfile::tempdir().unwrap();
        let script = file(dir.path(), "g.R", "x <- 1\n");
        let edited = add_cell(&script, "y <- x + 1", None, After::Last)
            .unwrap()
            .edited;
        assert_eq!(edited.cell_id, "");
        assert_eq!(edited.language, "r");
        assert_eq!(
            std::fs::read_to_string(&script).unwrap(),
            "x <- 1\n\ny <- x + 1\n"
        );
        assert!(add_cell(&script, "import os", Some("python"), After::Last).is_err());
        assert!(edit_cell(&script, named("x", None), "1").is_err());
    }
}
