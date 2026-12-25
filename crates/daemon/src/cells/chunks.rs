//! The chunks of a Quarto or R Markdown document as agents name them, and
//! what agents do to them (`docs/design/done/quarto-page-plan.md`, "Phase 3 as
//! built"). The window with the page open and the daemon, for a document no
//! window has open, both go by this.
//!
//! An unlabelled chunk's id is its place (`chunk-3`), so an id an agent read
//! a moment ago can be another chunk's now. An agent therefore names a chunk
//! by its id and its code as it read it ([`Named`]): [`find`] gives the
//! chunk only when both are still true of one chunk, and otherwise says what
//! is there now. Each change is one place of the text ([`Change`]), checked
//! to leave every other chunk as it was.
//!
//! Texts here have `\n` line ends (`line_ends::shown`); `line_ends::kept`
//! gives a file its own back.

use std::ops::Range;

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::line_ends::{differing, shown};
use crate::qmd::{self, Chunk};
use crate::ties::{code_of, same_code};

/// A chunk as an agent names it.
#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    pub id: &'a str,
    /// Its code as the agent read it.
    pub code: Option<&'a str>,
    /// The line its opening fence is on, from 1: which of several chunks
    /// with this code it is.
    pub line: Option<usize>,
    /// What the agent's tool calls that code.
    pub asks: &'static str,
}

/// One change of a document's text: `text` in place of its bytes `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub at: Range<usize>,
    pub text: String,
}

impl Change {
    pub fn apply(&self, text: &str) -> String {
        let (before, after) = (&text[..self.at.start], &text[self.at.end..]);
        [before, &self.text, after].concat()
    }

    fn between(start: usize, old: &str, new: &str) -> Change {
        let (from, old_to, new_to) = differing(old, new);
        Change {
            at: start + from..start + old_to,
            text: new[from..new_to].to_owned(),
        }
    }
}

/// Where a new chunk goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Under this chunk of the document.
    Under(usize),
    /// Under this line of its text, from 0.
    Below(usize),
    /// Under its last chunk, or at its end when it has none.
    Last,
}

/// "chunk-3 (line 12)"
fn told(chunk: &Chunk) -> String {
    format!("{} (line {})", chunk.cell_id, chunk.open_line)
}

fn list(chunks: &[Chunk], which: impl Iterator<Item = usize>) -> String {
    let told: Vec<String> = which.map(|i| told(&chunks[i])).collect();
    told.join(", ")
}

/// What `chunk` holds, for the agent to read it again.
fn holds(chunk: &Chunk) -> String {
    let (told, code) = (told(chunk), code_of(chunk));
    format!("{told} holds now:\n```{}\n{code}\n```", chunk.language)
}

/// Its id is its own label, not its place.
fn labelled(chunks: &[Chunk], i: usize) -> bool {
    let chunk = &chunks[i];
    let same = chunks.iter().filter(|c| c.legacy_id == chunk.legacy_id);
    chunk.label.as_deref() == Some(&chunk.cell_id) && same.count() == 1
}

/// An agent's code without the line breaks at its end, and without the
/// fences it may have copied with it.
pub fn read_as(code: &str) -> String {
    let code = shown(code);
    let code = code.trim_end_matches('\n');
    let inside = code.split_once('\n').and_then(|(open, rest)| {
        let fence = open.trim_start().starts_with("```{");
        fence.then(|| rest.strip_suffix("```"))?
    });
    inside.unwrap_or(code).trim_end_matches('\n').to_owned()
}

/// The chunk an agent named, among those of `file` now. Never another: when
/// its code is not what the agent read, or several chunks hold that code
/// and it is not clear which, the answer says what is there.
pub fn find(chunks: &[Chunk], named: &Named, file: &str) -> Result<usize> {
    let Named { id, line, asks, .. } = *named;
    let at = chunks.iter().position(|chunk| chunk.cell_id == id);
    if chunks.is_empty() {
        bail!("{file} has no code chunks");
    }
    let missing = || {
        let all = list(chunks, 0..chunks.len());
        format!("{file} has no chunk {id}. Nothing was changed. Its chunks are {all}.")
    };
    let Some(code) = named.code.map(read_as) else {
        let Some(at) = at else { bail!(missing()) };
        bail!(
            "Nothing was changed: say in `{asks}` which code you read in {id}, because the user may have edited {file} since and its chunks are numbered by their place. {}\nIf that is the chunk you mean, call again with this code as `{asks}`.",
            holds(&chunks[at])
        );
    };
    let twins: Vec<usize> = (0..chunks.len())
        .filter(|i| same_code(&code_of(&chunks[*i]), &code))
        .collect();
    let which = || {
        format!(
            "Nothing was changed: more than one chunk of {file} holds that code, {}. Call again with the id of the one you mean and, as `line`, the line it is on.",
            list(chunks, twins.iter().copied())
        )
    };
    match (at, twins.as_slice()) {
        (Some(at), twins) if twins.contains(&at) => {
            let sure = twins.len() == 1 || labelled(chunks, at);
            ensure!(sure || line == Some(chunks[at].open_line), which());
            Ok(at)
        }
        (_, [other]) => bail!(
            "Nothing was changed: the chunk with that code is {} now, not {id}, because the user edited {file} since you read it. Call again with {} if that is the one you mean.",
            told(&chunks[*other]),
            chunks[*other].cell_id
        ),
        (Some(at), []) => bail!(
            "Nothing was changed: {id} does not hold the code you read any more, because the user edited {file} since. {}",
            holds(&chunks[at])
        ),
        (None, []) => bail!(missing()),
        (_, _) => bail!(which()),
    }
}

/// The chunk to put a new one under: a label is enough to name it.
pub fn find_place(chunks: &[Chunk], named: &Named, file: &str) -> Result<usize> {
    let at = chunks.iter().position(|chunk| chunk.cell_id == named.id);
    match at.filter(|at| labelled(chunks, *at)) {
        Some(at) => Ok(at),
        None => find(chunks, named, file),
    }
}

/// The bytes between a chunk's fences: its lines of code, each with its
/// line break. Of one never closed, from the end of its opening fence, which
/// can be the text's last line, to the text's end.
pub fn inside(text: &str, chunk: &Chunk) -> Range<usize> {
    if !chunk.closed {
        let opened = text[..chunk.code_from].ends_with('\n');
        return chunk.code_from - usize::from(opened)..text.len();
    }
    let fence = text[..chunk.to].rfind('\n').map_or(0, |at| at + 1);
    chunk.code_from..fence
}

/// The lines between the fences of `chunks[i]` as `new`, its line breaks as
/// they are to be; refused when the document would then have other chunks.
pub fn set_inside(text: &str, chunks: &[Chunk], i: usize, new: &str) -> Result<Change> {
    let at = inside(text, &chunks[i]);
    let change = Change::between(at.start, &text[at.clone()], new);
    let after = qmd::parse_chunks(&change.apply(text));
    let code = new.trim_end_matches('\n');
    let open = !chunks[i].closed;
    let code = code.strip_prefix('\n').filter(|_| open).unwrap_or(code);
    let kept = after.len() == chunks.len()
        && same_others(chunks, &after, |j| j != i, |j| j)
        && code_of(&after[i]) == code
        && after[i].closed == chunks[i].closed
        && after[i].language == chunks[i].language;
    ensure!(kept, FENCES);
    Ok(change)
}

const FENCES: &str = "Nothing was changed: with that code the document's chunks would not be the same any more. Leave out the ``` fences and the {r} or {python} line, and any line in the code that starts with ```.";

/// Whether the chunks `which` says are in `after` as they were, each where
/// `now` puts it.
fn same_others(
    before: &[Chunk],
    after: &[Chunk],
    which: impl Fn(usize) -> bool,
    now: impl Fn(usize) -> usize,
) -> bool {
    (0..before.len()).filter(|i| which(*i)).all(|i| {
        let (old, new) = (&before[i], after.get(now(i)));
        new.is_some_and(|new| {
            (&old.code, &old.language, old.closed) == (&new.code, &new.language, new.closed)
        })
    })
}

/// `code` as the code of `chunks[i]`; the empty lines after its code stay.
pub fn set_code(text: &str, chunks: &[Chunk], i: usize, code: &str) -> Result<Change> {
    let (chunk, code) = (&chunks[i], read_as(code));
    let end = inside(text, chunk).end;
    let rest = &text[(chunk.code_from + code_of(chunk).len()).min(end)..end];
    let new = match (code.is_empty(), chunk.closed) {
        (_, false) => format!("\n{code}{rest}"),
        (true, true) => String::new(),
        (false, true) if rest.is_empty() => format!("{code}\n"),
        (false, true) => format!("{code}{rest}"),
    };
    set_inside(text, chunks, i, &new)
}

/// Where a chunk goes for a caret on `line` (from 0), never in the middle
/// of a paragraph or a block of code: under the chunk it is in, else under
/// its paragraph, or the text above it. A caret not put anywhere yet, on
/// the first line or in the YAML header, says nothing: under the last chunk.
pub fn place_at(text: &str, chunks: &[Chunk], line: usize) -> Result<Place> {
    let header = qmd::front_matter_end(text).unwrap_or(0);
    if line == 0 || line < header {
        return Ok(Place::Last);
    }
    let blocks = qmd::fenced_blocks(text);
    let block_at = |line: usize| {
        let mut all = blocks.iter();
        all.find(|block| (block.open_line..=block.close_line).contains(&(line + 1)))
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let blank = |line: usize| lines.get(line).is_none_or(|line| line.trim().is_empty());
    let mut at = line.min(lines.len() - 1);
    if blank(at) && block_at(at).is_none() {
        let Some(above) = (0..at).rev().find(|line| !blank(*line)) else {
            return Ok(Place::Last);
        };
        at = above;
    } else if block_at(at).is_none() {
        while !blank(at + 1) && block_at(at + 1).is_none() {
            at += 1;
        }
    }
    let Some(block) = block_at(at) else {
        return Ok(Place::Below(at));
    };
    ensure!(
        block.closed,
        "Nothing was changed: the block of code on line {} is never closed. Its closing ``` is missing.",
        block.open_line
    );
    let chunk = chunks.iter().position(|c| c.open_line == block.open_line);
    Ok(chunk.map_or(Place::Below(block.close_line - 1), Place::Under))
}

/// A new chunk with `code` in `language` at `place`, an empty line around
/// it: the change, and which chunk of the document it then is.
pub fn add(
    text: &str,
    chunks: &[Chunk],
    place: Place,
    language: &str,
    code: &str,
) -> Result<(Change, usize)> {
    let code = read_as(code);
    let last = chunks.len().checked_sub(1).map(Place::Under);
    let at = match (place, last) {
        (Place::Last, None) => None,
        (Place::Last, Some(Place::Under(i))) | (Place::Under(i), _) => {
            ensure!(
                chunks[i].closed,
                "Nothing was changed: {} is never closed. Its closing ``` is missing.",
                told(&chunks[i])
            );
            Some(chunks[i].to)
        }
        (Place::Last, Some(_)) => None,
        (Place::Below(line), _) => {
            let ends = text.match_indices('\n').map(|(at, _)| at);
            Some(ends.chain([text.len()]).nth(line).unwrap_or(text.len()))
        }
    };
    let chunk = format!("```{{{language}}}\n{code}\n```");
    let change = match at {
        Some(at) => {
            // The line after it, unless that is empty or the text's end.
            let next = text[at..].strip_prefix('\n');
            let next = next.and_then(|rest| rest.split('\n').next());
            let apart = next.is_some_and(|next| !next.trim().is_empty());
            Change {
                at: at..at,
                text: format!("\n\n{chunk}{}", if apart { "\n" } else { "" }),
            }
        }
        None => {
            let apart = match (text.trim().is_empty(), text.ends_with('\n')) {
                (true, _) => "",
                (false, true) => "\n",
                (false, false) => "\n\n",
            };
            Change {
                at: text.len()..text.len(),
                text: format!("{apart}{chunk}\n"),
            }
        }
    };
    let from = change.at.start + change.text.find("```").unwrap_or(0);
    let after = qmd::parse_chunks(&change.apply(text));
    let new = after.iter().position(|chunk| chunk.from == from);
    let kept = new.filter(|new| {
        after.len() == chunks.len() + 1
            && same_others(chunks, &after, |_| true, |j| j + usize::from(j >= *new))
            && after[*new].closed
            && code_of(&after[*new]) == code
    });
    match kept {
        Some(new) => Ok((change, new)),
        None => bail!(FENCES),
    }
}

/// `chunks[i]` out of the text, with one of the empty lines around it.
pub fn remove(text: &str, chunks: &[Chunk], i: usize) -> Result<Change> {
    let chunk = &chunks[i];
    let blank_before = chunk.from == 0 || text[..chunk.from].ends_with("\n\n");
    let mut at = chunk.from..chunk.to;
    match text[at.end..].strip_prefix('\n') {
        Some(rest) if blank_before && rest.starts_with('\n') => at.end += 2,
        // The text's last lines: the empty line before goes.
        Some("") if chunk.from > 1 && blank_before => {
            at.end += 1;
            at.start -= 1;
        }
        Some(_) => at.end += 1,
        None => {}
    }
    without(text, chunks, i, at)
}

/// Takes `chunks[i]` out again as [`add`] put it in, `lead` and `tail`
/// being what came with it, where they still are.
pub fn take_out(text: &str, chunks: &[Chunk], i: usize, lead: &str, tail: &str) -> Result<Change> {
    let chunk = &chunks[i];
    let (before, after) = (&text[..chunk.from], &text[chunk.to..]);
    if before.ends_with(lead) && after.starts_with(tail) {
        let at = chunk.from - lead.len()..chunk.to + tail.len();
        return without(text, chunks, i, at);
    }
    remove(text, chunks, i)
}

/// A chunk [`remove`] took out, to put back where it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Removed {
    /// What went: the chunk, and line breaks around it.
    text: String,
    /// The rest of what stood between the chunks around it, above and below.
    above: String,
    below: String,
}

impl Removed {
    /// `change` takes `chunks[i]` out of `text`.
    pub fn new(text: &str, chunks: &[Chunk], i: usize, change: &Change) -> Removed {
        let from = i.checked_sub(1).map_or(0, |i| chunks[i].to);
        let to = chunks.get(i + 1).map_or(text.len(), |chunk| chunk.from);
        Removed {
            text: text[change.at.clone()].to_owned(),
            above: text[from..change.at.start].to_owned(),
            below: text[change.at.end..to].to_owned(),
        }
    }

    /// The chunk's own lines, its fences too.
    pub fn chunk(&self) -> &str {
        self.text.trim_matches('\n')
    }

    /// Puts the chunk back above `chunks[at]`, or under the last one: where
    /// it stood if the text above or below that is still there, else right
    /// under the chunk above.
    pub fn put_back(&self, text: &str, chunks: &[Chunk], at: usize) -> Result<Change> {
        let from = at.checked_sub(1).map_or(0, |i| chunks[i].to);
        let to = chunks.get(at).map_or(text.len(), |chunk| chunk.from);
        let gap = &text[from..to];
        let under = gap.starts_with(&self.above).then_some(self.above.len());
        let over = (gap.ends_with(&self.below)).then(|| gap.len() - self.below.len());
        let first = match (under, over) {
            (Some(under), Some(over)) if under != over => None,
            _ => under.or(over),
        };
        let own = self.chunk();
        let there = |at: usize| (from + at, self.text.clone());
        let places = [first, under, over].into_iter().flatten().map(there);
        let apart = [
            (from, format!("\n\n{own}")),
            (from, format!("\n\n{own}\n")),
            (to, format!("{own}\n\n")),
            (to, format!("\n\n{own}\n")),
        ];
        let same = |text: &str, i: usize| {
            let after = qmd::parse_chunks(text);
            let alone = qmd::parse_chunks(own);
            let (Some(now), [alone]) = (after.get(i), alone.as_slice()) else {
                return false;
            };
            after.len() == chunks.len() + 1
                && (code_of(now), &now.language, now.closed)
                    == (code_of(alone), &alone.language, alone.closed)
                && same_others(chunks, &after, |_| true, |j| j + usize::from(j >= i))
        };
        for (place, put) in places.chain(apart) {
            let change = Change {
                at: place..place,
                text: put,
            };
            if same(&change.apply(text), at) {
                return Ok(change);
            }
        }
        bail!("The chunk could not be put back: a block of code around its place is not closed.")
    }
}

fn without(text: &str, chunks: &[Chunk], i: usize, at: Range<usize>) -> Result<Change> {
    let change = Change {
        at,
        text: String::new(),
    };
    let after = qmd::parse_chunks(&change.apply(text));
    let kept = after.len() + 1 == chunks.len()
        && same_others(chunks, &after, |j| j != i, |j| j - usize::from(j > i));
    ensure!(
        kept,
        "Nothing was changed: without {} the chunks around it would not be the same any more.",
        told(&chunks[i])
    );
    Ok(change)
}

#[cfg(test)]
#[path = "chunks_tests.rs"]
mod tests;
