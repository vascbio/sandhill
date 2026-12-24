//! What the tools say of a Quarto or R Markdown document: its chunks as its
//! window shows them, unsaved text too, and each chunk's own result. An
//! unlabelled chunk's id is its place, and changes as the user edits, so a
//! result is found by the run it is of (`ChunkNow::run`), never by an id.

use sandhill_proto::{CellOutputs, ChunkNow, ChunksNow};

use super::*;
use crate::cells;
use crate::terminal::choices::Ref;
use crate::ties::same_code;

pub(super) fn is_quarto(file: &str) -> bool {
    cells::kind(Path::new(file)) == Some(cells::Kind::Quarto)
}

/// The document on disk that `code` runs from, as chunk `cell` of it: its
/// result is kept with that, and so found again whatever the file becomes.
pub(super) fn text_with(cell: &CellRef, code: &str) -> Option<String> {
    let path = Some(&cell.file).filter(|file| is_quarto(file))?;
    let text = crate::files::read_text(path).ok()?.text;
    let text = crate::line_ends::shown(&text).into_owned();
    let chunks = crate::qmd::parse_chunks(&text);
    let chunk = chunks.iter().find(|chunk| chunk.cell_id == cell.cell_id)?;
    same_code(&chunk.code, code).then_some(text)
}

/// The most code one `read_cells` brings, in bytes.
const MOST_CODE: usize = 60_000;

/// A chunk's id and place.
fn place(chunk: &ChunkNow) -> String {
    format!("{} (line {})", chunk.cell_id, chunk.line)
}

/// A chunk with its place and code.
fn holds(chunk: &ChunkNow) -> String {
    format!(
        "{}:\n```{}\n{}\n```",
        place(chunk),
        chunk.language,
        chunk.code
    )
}

/// `file` has no chunk `id`.
fn no_cell(file: &str, id: &str, now: &ChunksNow) -> String {
    let all: Vec<String> = now.chunks.iter().map(place).collect();
    format!(
        "{file} has no cell {id} now; its cells are {}",
        all.join(", ")
    )
}

impl Tools {
    pub(super) async fn chunks_now(&self, client: &Client, file: &str) -> Result<ChunksNow> {
        let call = Call::ReadChunks { file: file.into() };
        Ok(client.call(call).await?)
    }

    /// Where the user is in the Quarto document in front of them; none when
    /// no window has it open any more.
    pub(super) async fn describe_page(&self, client: &Client, file: &str) -> Option<String> {
        let shown = self.shown(file);
        let now = match self.chunks_now(client, file).await {
            Ok(now) if now.in_window => now,
            Ok(_) => return None,
            Err(err) => {
                return Some(format!(
                    "The user is in {shown}. Its window did not say where: {err:#}."
                ));
            }
        };
        let mut text = format!("The user is in {shown}");
        let chunk = |id: &String| now.chunks.iter().find(|chunk| chunk.cell_id == *id);
        let chunk = now.caret_chunk.as_ref().and_then(chunk);
        if let Some(chunk) = chunk {
            text.push_str(&format!(", cell {}", chunk.cell_id));
        }
        if let Some(line) = now.caret {
            text.push_str(&format!(", line {line}"));
            let above = |chunk: &&ChunkNow| chunk.line < line;
            if chunk.is_none() {
                text.push_str(match now.chunks.iter().rev().find(above) {
                    Some(_) => ", in the text between the chunks",
                    None => ", above the first chunk",
                });
            }
        }
        text.push('.');
        if now.unsaved {
            text.push_str(" It has changes that are not saved, so the file on disk is older.");
        }
        if let Some(chunk) = chunk {
            text.push_str(&format!("\nThat cell now, {}", holds(chunk)));
        }
        if let Some(selection) = now.selection.filter(|s| !s.trim().is_empty()) {
            text.push_str(&documents::selected_note(&selection));
        }
        Some(text)
    }

    /// `read_cells`: the chunks of a Quarto document as they are now, or only
    /// chunk `cell`.
    pub(super) async fn read_cells(
        &self,
        file: Option<&str>,
        cell: Option<&str>,
    ) -> Result<Vec<Value>> {
        let client = self.client().await?;
        let path = self.target(&client, file).await?;
        let shown = self.shown(&path);
        anyhow::ensure!(
            is_quarto(&path),
            "{shown} is not a Quarto or R Markdown document; read the file itself"
        );
        let now = self.chunks_now(&client, &path).await?;
        if let Some(id) = cell {
            let chunk = now.chunks.iter().find(|chunk| chunk.cell_id == id);
            let chunk = chunk.with_context(|| no_cell(&shown, id, &now))?;
            return Ok(vec![text_item(&format!("In {shown}, {}", holds(chunk)))]);
        }
        let mut text = match now.chunks.len() {
            0 => format!("{shown} has no cells"),
            1 => format!("{shown} has 1 cell"),
            n => format!("{shown} has {n} cells"),
        };
        text.push_str(match now.unsaved {
            true => {
                " as the user has it now, with changes that are not saved, so the file on disk is older.\n"
            }
            false => ".\n",
        });
        let mut left = Vec::new();
        for chunk in &now.chunks {
            let holds = holds(chunk);
            if left.is_empty() && text.len() + holds.len() < MOST_CODE {
                text.push_str(&format!("\n{holds}\n"));
            } else {
                left.push(place(chunk));
            }
        }
        if !left.is_empty() {
            text.push_str(&format!(
                "\nRead these one at a time, with `cell`: {}\n",
                left.join(", ")
            ));
        }
        Ok(vec![text_item(&text)])
    }

    /// `get_outputs` of a Quarto document: each chunk's own result, with the
    /// code it is of.
    pub(super) async fn quarto_outputs(
        &self,
        file: &str,
        cell: Option<&str>,
    ) -> Result<Vec<Value>> {
        let client = self.client().await?;
        let path = self.path(file);
        let now = self.chunks_now(&client, &path).await?;
        let outputs = client.file_outputs(&path).await?;
        if let Some(id) = cell
            && !now.chunks.iter().any(|chunk| chunk.cell_id == id)
        {
            bail!(no_cell(file, id, &now));
        }
        let asked = |chunk: &&ChunkNow| cell.is_none_or(|id| chunk.cell_id == id);
        let found: Vec<_> = (now.chunks.iter().filter(asked))
            .filter_map(|chunk| Some((chunk, result_of(chunk, &outputs)?)))
            .collect();
        if found.is_empty() {
            return Ok(vec![text_item(&match cell {
                Some(id) => format!("{file}: cell {id} has no saved outputs (it hasn't run)."),
                None => format!("{file}: no cell has run yet, so there are no outputs."),
            })]);
        }
        let mut rendered = Rendered {
            text: outputs_of(file, found.len()),
            ..Default::default()
        };
        for (chunk, result) in found {
            let name = format!("{}, line {}", chunk.cell_id, chunk.line);
            let code = result.code.as_deref().unwrap_or_default();
            let whole = result.part.as_ref().map_or(code, |part| part.code.as_str());
            let mut note = match cell {
                Some(_) => format!("Code it ran:\n```\n{}\n```\n", code.trim_end()),
                None => format!("Ran `{}`\n", first_line(code)),
            };
            if !same_code(&chunk.code, whole) {
                note.push_str("(The cell's code has changed since it ran.)\n");
            }
            render_outputs(&mut rendered, &name, result, &note);
        }
        let mut items = vec![text_item(&rendered.finished_text())];
        items.extend(images(&client, &rendered).await);
        Ok(items)
    }

    /// A chunk named with #, as it is now, and what it last showed. One that
    /// moved since gets its new id; `None` for one that is not there any
    /// more, or not as it was.
    pub(super) async fn chunk_named(&self, r: &mut Ref) -> Option<String> {
        let (path, id) = (r.path.clone()?, r.cell.clone()?);
        let client = self.client().await.ok()?;
        let file = self.path(&path);
        let now = self.chunks_now(&client, &file).await.ok()?;
        let same = |chunk: &&ChunkNow| {
            let code = r.text.as_deref();
            code.is_none_or(|code| same_code(&chunk.code, code))
        };
        let mut all = now.chunks.iter().filter(same);
        let chunk = match all.clone().find(|chunk| chunk.cell_id == id) {
            Some(chunk) => chunk,
            None => all.next().filter(|_| all.next().is_none())?,
        };
        r.cell = Some(chunk.cell_id.clone());
        let mut note = format!("In {path}, {}", holds(chunk));
        let outputs = client.file_outputs(&file).await.ok();
        if let Some(result) = outputs.as_ref().and_then(|all| result_of(chunk, all)) {
            let result = CellOutputs {
                cell_id: chunk.cell_id.clone(),
                ..result.clone()
            };
            note.push('\n');
            note.push_str(&documents::cell_output_note(&path, &result));
        }
        Some(note)
    }
}

/// The result of `chunk` among a document's.
fn result_of<'a>(chunk: &ChunkNow, outputs: &'a FileOutputs) -> Option<&'a CellOutputs> {
    let run = chunk.run.as_deref()?;
    let own = outputs.cells.iter().find(|cell| cell.run == run);
    // One read from the results folder is named by its chunk's id, which
    // may have changed since the window read it.
    let restored = |cell: &&CellOutputs| cell.session.is_empty();
    let mut same = (outputs.cells.iter().filter(restored))
        .filter(|cell| Some(cell.started_ms) == chunk.ran_ms && run.starts_with("sidecar:"));
    own.or_else(|| same.next().filter(|_| same.next().is_none()))
}

/// Its first line that is not a comment or an option.
fn first_line(code: &str) -> &str {
    let mut lines = code.lines().map(str::trim);
    let code = lines.find(|line| !line.is_empty() && !line.starts_with('#'));
    code.unwrap_or_default()
}
