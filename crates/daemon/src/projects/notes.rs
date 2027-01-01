//! The project notes (`docs/design/rho-ideas-plan.md`, idea A; Juanjose,
//! 2026-12-17, Q1436–Q1440): what AI conversations found, decided and left
//! open, one section for each piece of work, in `.sandhill/notes.md`.
//!
//! Only the user's Add to Notes writes here: an agent's `notes_suggest`
//! writes nothing, and nothing but Add makes `.sandhill/`. Sandhill adds a
//! section, or puts one in place of the section with the same title, and
//! keeps every other byte of the file as the user wrote it. Beside it,
//! `notes.json` keeps who added each section and when, and the
//! fingerprints of the files inside the project that it names: when one
//! changes or goes, the section "may be out of date" (Q1440). A dismissed
//! card is the user's own state, kept in the daemon's state folder.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    NOTES_FILE, NotesAdded, NotesDecision, NotesSection, NotesStale, NotesSummary,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::files::write_atomic;

/// What a new notes file starts with.
const PREAMBLE: &str = "# Project notes\n\nWhat AI conversations in this project found, decided \
and left open, one section for each piece of work. Sandhill adds a section when you press Add \
to Notes under an agent's suggestion, in place of a section with the same title. You can edit \
this file: Sandhill keeps what you write.\n";

/// The parts of a section, in the order they are written.
const PARTS: [&str; 4] = ["Found", "Decided", "Files", "Still open"];

/// The most of the notes read at once.
const READ_MAX: u64 = 4 << 20;
/// The most of the notes `notes_read` gives an agent.
const AGENT_MAX: usize = 64 << 10;
/// Files larger than this are fingerprinted by their size and time alone.
const HASH_MAX: u64 = 1 << 30;
/// The decided cards kept, the latest.
const KEYS_KEPT: usize = 500;

/// Add to Notes from two windows at once writes one after the other.
static WRITING: Mutex<()> = Mutex::new(());

pub fn file(root: &Path) -> PathBuf {
    root.join(NOTES_FILE)
}

fn sidecar(root: &Path) -> PathBuf {
    root.join(".sandhill/notes.json")
}

/// `notes.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    sections: Vec<KeptSection>,
    /// The cards whose section was added.
    #[serde(default)]
    added: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct KeptSection {
    title: String,
    agent: String,
    at_ms: i64,
    #[serde(default)]
    files: Vec<Fingerprint>,
}

/// A file as it was when its section was added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Fingerprint {
    /// Relative to the project folder.
    path: String,
    len: u64,
    modified_ns: i64,
    /// None for a file larger than [`HASH_MAX`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
}

/// The dismissed cards of one project, in the daemon's state folder.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Dismissed {
    project: String,
    #[serde(default)]
    keys: Vec<String>,
}

/// The notes' text, at most [`READ_MAX`] of it; None when there are none.
fn read_text(root: &Path) -> Result<Option<String>> {
    let path = file(root);
    let opened = match std::fs::File::open(&path) {
        Ok(opened) => opened,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err).with_context(|| format!("cannot read {}", path.display())),
    };
    let mut bytes = Vec::new();
    opened
        .take(READ_MAX)
        .read_to_end(&mut bytes)
        .with_context(|| format!("cannot read {}", path.display()))?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

fn read_kept(root: &Path) -> Kept {
    std::fs::read(sidecar(root))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Whether the project has notes worth reading: a section, or words of the
/// user's own.
pub fn exist(root: &Path) -> bool {
    read_text(root).ok().flatten().is_some_and(|text| {
        let words = text.trim();
        !split(&text).1.is_empty() || (!words.is_empty() && words != PREAMBLE.trim())
    })
}

// ---- The file's sections ----------------------------------------------

/// The notes split into what comes before the first section and the
/// sections, each `(title, text)` from its `## ` heading to the next one
/// outside a code fence. Joined again they are `text` exactly.
pub(crate) fn split(text: &str) -> (&str, Vec<(String, &str)>) {
    let mut starts = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        let indent = content.len() - content.trim_start_matches(' ').len();
        let rest = &content[indent..];
        if indent <= 3 {
            match fence {
                Some((mark, count)) => {
                    let run = rest.len() - rest.trim_start_matches(mark).len();
                    if run >= count && rest[run..].trim().is_empty() {
                        fence = None;
                    }
                }
                None => {
                    fence = fence_of(rest);
                    if fence.is_none()
                        && let Some(title) = heading(rest)
                    {
                        starts.push((at, title));
                    }
                }
            }
        }
        at += line.len();
    }
    let head_end = starts.first().map_or(text.len(), |(start, _)| *start);
    let mut sections = Vec::new();
    for (i, (start, title)) in starts.iter().enumerate() {
        let end = starts.get(i + 1).map_or(text.len(), |(next, _)| *next);
        sections.push((title.clone(), &text[*start..end]));
    }
    (&text[..head_end], sections)
}

/// The fence a line opens: three or more backticks or tildes.
fn fence_of(line: &str) -> Option<(char, usize)> {
    ['`', '~'].into_iter().find_map(|mark| {
        let run = line.len() - line.trim_start_matches(mark).len();
        (run >= 3).then_some((mark, run))
    })
}

/// A `## ` heading's title: its text without a closing run of `#`.
fn heading(line: &str) -> Option<String> {
    let rest = line.strip_prefix("##")?;
    if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    Some(without_closing_marks(rest.trim()).to_string())
}

/// `text` without a heading's closing run of `#` (one after a space).
fn without_closing_marks(text: &str) -> &str {
    let mut text = text.trim_end();
    loop {
        let bare = text.trim_end_matches('#');
        if bare.len() < text.len() && (bare.is_empty() || bare.ends_with([' ', '\t'])) {
            text = bare.trim_end();
        } else {
            return text;
        }
    }
}

/// A section's parts as written: its title and the items under Found,
/// Decided, Files and Still open, wherever they are and however they are
/// marked as headings ("**Still open**", "**Still open:**", "### Still
/// open"), or as a line's start ("- **Found:** 1,163 genes", as drawn in
/// `docs/design/ui/rho-ideas/`).
pub(crate) fn parse(title: &str, text: &str) -> NotesSection {
    let mut section = NotesSection {
        title: title.to_string(),
        ..NotesSection::default()
    };
    let mut part: Option<usize> = None;
    let mut open_item = false;
    let mut fence: Option<(char, usize)> = None;
    for line in text.lines().skip(1) {
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start_matches(' ').len();
        // A code fence's lines are nobody's items.
        if let Some((mark, count)) = fence {
            let run = trimmed.len() - trimmed.trim_start_matches(mark).len();
            if indent <= 3 && run >= count && trimmed[run..].trim().is_empty() {
                fence = None;
            }
            continue;
        }
        if indent <= 3
            && let Some(opened) = fence_of(trimmed)
        {
            fence = Some(opened);
            open_item = false;
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if let Some((at, first)) = inline_label(trimmed) {
            part = Some(at);
            let items = if at == 2 {
                first
                    .split(", ")
                    .map(|file| unwrap_file(file.trim()))
                    .filter(|file| !file.is_empty())
                    .collect()
            } else {
                vec![unescape(first)]
            };
            part_mut(&mut section, at).extend(items);
            open_item = true;
            continue;
        }
        if let Some(item) = list_item(trimmed) {
            // "- **Found:**" over a list of its own.
            if let Some(at) = label(item) {
                part = Some(at);
                open_item = false;
                continue;
            }
            if let Some(at) = part {
                let item = if at == 2 {
                    unwrap_file(item)
                } else {
                    unescape(item)
                };
                part_mut(&mut section, at).push(item);
                open_item = true;
            }
            continue;
        }
        if let Some(at) = label(trimmed) {
            part = Some(at);
            open_item = false;
            continue;
        }
        // A line that goes on with the item above it.
        if open_item
            && line.starts_with([' ', '\t'])
            && let Some(at) = part
            && let Some(last) = part_mut(&mut section, at).last_mut()
        {
            last.push(' ');
            last.push_str(trimmed);
            continue;
        }
        open_item = false;
    }
    section
}

fn part_mut(section: &mut NotesSection, at: usize) -> &mut Vec<String> {
    match at {
        0 => &mut section.found,
        1 => &mut section.decided,
        2 => &mut section.files,
        _ => &mut section.still_open,
    }
}

/// The text of a list item's line (`- `, `* `, `+ `, `1. `, `1) `).
fn list_item(line: &str) -> Option<&str> {
    for mark in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(mark) {
            return Some(rest.trim());
        }
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if (1..=9).contains(&digits) {
        let rest = &line[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(rest.trim());
        }
    }
    None
}

/// Which part a heading line starts, if it is one of the four.
fn label(line: &str) -> Option<usize> {
    let mut word = line.trim_start_matches('#').trim();
    for marks in ["**", "__"] {
        if let Some(inner) = word.strip_prefix(marks).and_then(|w| w.strip_suffix(marks)) {
            word = inner.trim();
        } else if let Some(inner) = word
            .strip_prefix(marks)
            .and_then(|w| w.strip_suffix(':'))
            .and_then(|w| w.strip_suffix(marks))
        {
            word = inner.trim();
        }
    }
    let word = word.trim_end_matches(':').trim();
    PARTS
        .iter()
        .position(|part| part.eq_ignore_ascii_case(word))
}

/// A part's name in bold at a line's start, then the part's first item:
/// "**Found:** 1,163 genes", "- __Files__: analysis.qmd".
fn inline_label(line: &str) -> Option<(usize, &str)> {
    let line = list_item(line).unwrap_or(line);
    for marks in ["**", "__"] {
        let Some(rest) = line.strip_prefix(marks) else {
            continue;
        };
        let Some(end) = rest.find(marks) else {
            continue;
        };
        let (word, after) = (rest[..end].trim(), &rest[end + marks.len()..]);
        // The colon inside the bold, or just after it.
        let (word, after) = match (word.strip_suffix(':'), after.strip_prefix(':')) {
            (Some(word), _) => (word, after),
            (None, Some(after)) => (word, after),
            _ => continue,
        };
        let at = PARTS
            .iter()
            .position(|part| part.eq_ignore_ascii_case(word.trim()))?;
        let after = after.trim();
        // A name alone is a heading (`label`).
        return (!after.is_empty()).then_some((at, after));
    }
    None
}

/// What would make a list item's text Markdown of its own (a heading, a
/// quote, another list) or a part's name, when it starts it.
fn needs_escape(item: &str) -> bool {
    let first = item.chars().next();
    if matches!(first, Some('#' | '>' | '-' | '+' | '*' | '\\')) {
        return true;
    }
    let digits = item.len() - item.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    (digits > 0 && item[digits..].starts_with(['.', ')']))
        || label(item).is_some()
        || inline_label(item).is_some()
}

fn unescape(item: &str) -> String {
    match item.strip_prefix('\\') {
        Some(rest) if needs_escape(rest) || rest.starts_with(|c: char| c.is_ascii_digit()) => {
            rest.to_string()
        }
        _ => item.to_string(),
    }
}

/// A file's path as written: in a code span, or with its backticks
/// escaped when it has any.
fn file_text(path: &str) -> String {
    if !path.contains('`') {
        return format!("`{path}`");
    }
    let mut text = String::new();
    for c in path.chars() {
        if matches!(c, '\\' | '`') {
            text.push('\\');
        }
        text.push(c);
    }
    text
}

fn unwrap_file(item: &str) -> String {
    if let Some(inner) = item
        .strip_prefix('`')
        .and_then(|rest| rest.strip_suffix('`'))
        && !inner.contains('`')
    {
        return inner.to_string();
    }
    let mut path = String::new();
    let mut chars = item.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek()
            && matches!(next, '\\' | '`')
        {
            path.push(next);
            chars.next();
            continue;
        }
        path.push(c);
    }
    path
}

/// A section in Sandhill's words, after [`NotesSection::tidy`]: its title,
/// the line saying who added it, and each part that has items.
pub(crate) fn render(section: &NotesSection, byline: &str) -> String {
    let mut text = format!("## {}\n", section.title);
    if !byline.is_empty() {
        text.push_str(&format!("\n{byline}\n"));
    }
    let parts = [
        &section.found,
        &section.decided,
        &section.files,
        &section.still_open,
    ];
    for (at, items) in parts.into_iter().enumerate() {
        if items.is_empty() {
            continue;
        }
        text.push_str(&format!("\n**{}**\n\n", PARTS[at]));
        for item in items {
            let item = if at == 2 {
                file_text(item)
            } else if needs_escape(item) {
                format!("\\{item}")
            } else {
                item.clone()
            };
            text.push_str(&format!("- {item}\n"));
        }
    }
    text
}

/// `text` with `section` (as [`render`] writes it) in place of the first
/// section titled `title`, or after the last; every other byte as it was.
pub(crate) fn upsert(text: &str, title: &str, section: &str) -> String {
    let (head, sections) = split(text);
    if let Some(at) = sections.iter().position(|(t, _)| t == title) {
        let mut out = head.to_string();
        for (i, (_, part)) in sections.iter().enumerate() {
            if i != at {
                out.push_str(part);
                continue;
            }
            out.push_str(section);
            // A blank line before the section after it, as there was.
            if i + 1 < sections.len() {
                out.push('\n');
            }
        }
        return out;
    }
    let mut out = if text.trim().is_empty() {
        PREAMBLE.to_string()
    } else {
        text.to_string()
    };
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(section);
    out
}

// ---- Fingerprints ---------------------------------------------------------

/// `file` as a path inside the project, relative to it; None for one
/// outside it, or in `.sandhill/`.
fn relative(root: &Path, file: &str) -> Option<String> {
    let path = Path::new(file);
    let inside = if path.is_absolute() {
        path.strip_prefix(root)
            .ok()
            .map(Path::to_path_buf)
            .or_else(|| {
                let real = root.canonicalize().ok()?;
                path.strip_prefix(real).ok().map(Path::to_path_buf)
            })?
    } else {
        path.to_path_buf()
    };
    let mut parts = Vec::new();
    for component in inside.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?.to_string()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.is_empty() || parts[0] == ".sandhill" {
        return None;
    }
    Some(parts.join("/"))
}

/// The file at `rel`, when it is a file and really inside the project (no
/// link out of it).
fn inside(root: &Path, rel: &str) -> Option<(PathBuf, std::fs::Metadata)> {
    let real_root = root.canonicalize().ok()?;
    let real = root.join(rel).canonicalize().ok()?;
    if !real.starts_with(&real_root) {
        return None;
    }
    let meta = std::fs::metadata(&real).ok().filter(|m| m.is_file())?;
    Some((real, meta))
}

fn modified_ns(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos().min(i64::MAX as u128) as i64)
}

fn sha256(path: &Path) -> Option<String> {
    let mut opened = std::fs::File::open(path).ok()?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    loop {
        let n = opened.read(&mut buffer).ok()?;
        if n == 0 {
            return Some(sandhill_proto::hex(&hash.finalize()));
        }
        hash.update(&buffer[..n]);
    }
}

fn fingerprint(root: &Path, file: &str) -> Option<Fingerprint> {
    let rel = relative(root, file)?;
    let (real, meta) = inside(root, &rel)?;
    let sha256 = if meta.len() <= HASH_MAX {
        Some(sha256(&real)?)
    } else {
        None
    };
    Some(Fingerprint {
        path: rel,
        len: meta.len(),
        modified_ns: modified_ns(&meta),
        sha256,
    })
}

/// Whether the file changed, or went, since `kept`: a file of another size
/// has; one of the same size and time hasn't; otherwise its SHA-256 says.
fn changed(root: &Path, kept: &Fingerprint) -> bool {
    let Some((real, meta)) = inside(root, &kept.path) else {
        return true;
    };
    if meta.len() != kept.len {
        return true;
    }
    if modified_ns(&meta) == kept.modified_ns {
        return false;
    }
    match &kept.sha256 {
        Some(sum) => sha256(&real).as_deref() != Some(sum.as_str()),
        None => true,
    }
}

fn stale(root: &Path, kept: &Kept, titles: &[String]) -> Vec<NotesStale> {
    let mut stale = Vec::new();
    for section in &kept.sections {
        if !titles.contains(&section.title) {
            continue;
        }
        let files: Vec<String> = section
            .files
            .iter()
            .filter(|file| changed(root, file))
            .map(|file| file.path.clone())
            .collect();
        if !files.is_empty() {
            stale.push(NotesStale {
                title: section.title.clone(),
                files,
            });
        }
    }
    stale
}

// ---- Dismissed cards, in the daemon's state ---------------------------------

fn dismissed_file(state: &Path, root: &Path) -> PathBuf {
    let key = sandhill_proto::hex(&Sha256::digest(root.to_string_lossy().as_bytes()));
    state.join("notes").join(format!("{}.json", &key[..16]))
}

fn read_dismissed(state: &Path, root: &Path) -> Dismissed {
    std::fs::read(dismissed_file(state, root))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Dismissed>(&bytes).ok())
        .filter(|kept| kept.project == root.to_string_lossy())
        .unwrap_or_default()
}

// ---- What the app and the agent are given ---------------------------------

/// The notes for the new conversation page (`state`, the daemon's state
/// folder). Writes nothing.
pub fn summary(root: &Path, state: &Path) -> Result<NotesSummary> {
    let text = read_text(root)?.unwrap_or_default();
    let kept = read_kept(root);
    let (_, sections) = split(&text);
    let titles: Vec<String> = sections.iter().map(|(title, _)| title.clone()).collect();
    let added_at = |title: &str| {
        kept.sections
            .iter()
            .filter(|s| s.title == title)
            .map(|s| s.at_ms)
            .max()
    };
    // The newest section's open items first: by when it was added, else
    // by its place in the file.
    let mut order: Vec<usize> = (0..sections.len()).collect();
    order.sort_by_key(|&i| Reverse((added_at(&sections[i].0).unwrap_or(0), i)));
    let open = order
        .iter()
        .flat_map(|&i| parse(&sections[i].0, sections[i].1).still_open)
        .collect();
    let latest = kept
        .sections
        .iter()
        .filter(|s| titles.contains(&s.title))
        .max_by_key(|s| s.at_ms)
        .map(|s| NotesAdded {
            title: s.title.clone(),
            agent: s.agent.clone(),
            at_ms: s.at_ms,
        });
    let mut decided: BTreeMap<String, NotesDecision> = read_dismissed(state, root)
        .keys
        .into_iter()
        .map(|key| (key, NotesDecision::Dismissed))
        .collect();
    for key in &kept.added {
        decided.insert(key.clone(), NotesDecision::Added);
    }
    Ok(NotesSummary {
        stale: stale(root, &kept, &titles),
        titles,
        latest,
        open,
        decided,
    })
}

/// What `notes_read` answers: the notes, and the sections that may be out
/// of date. Writes nothing. `suggest`: whether the agent may suggest sections.
pub fn for_agent(root: &Path, suggest: bool) -> Result<String> {
    let Some(text) = read_text(root)?.filter(|text| !text.trim().is_empty()) else {
        let mut answer = String::from("This project has no notes yet.");
        if suggest {
            answer.push_str(
                " Suggest a section with notes_suggest when a piece of work ends with a \
                 result, a decision or an open question.",
            );
        }
        return Ok(answer);
    };
    let mut answer = text.clone();
    if answer.len() > AGENT_MAX {
        let mut cut = AGENT_MAX;
        while !answer.is_char_boundary(cut) {
            cut -= 1;
        }
        answer.truncate(cut);
        answer.push_str(&format!(
            "\n\n[The notes go on past {} KB; the user can open {NOTES_FILE} to read the rest.]",
            AGENT_MAX >> 10
        ));
    }
    let titles: Vec<String> = split(&text).1.into_iter().map(|(t, _)| t).collect();
    let stale = stale(root, &read_kept(root), &titles);
    if !stale.is_empty() {
        answer.push_str(
            "\n\nMay be out of date: these sections name files that changed, or went, after \
             they were added. Check those files before you build on them.\n",
        );
        for section in stale {
            answer.push_str(&format!(
                "- “{}”: {}\n",
                section.title,
                section.files.join(", ")
            ));
        }
    }
    Ok(answer)
}

/// What `notes_suggest` answers: the section as it would be written. It
/// writes nothing; the card is made from the call.
pub fn suggestion(root: &Path, section: &NotesSection) -> Result<String> {
    let section = checked(section)?;
    let replaces = read_text(root)
        .ok()
        .flatten()
        .is_some_and(|text| split(&text).1.iter().any(|(t, _)| *t == section.title));
    let mut answer = String::from(
        "Sandhill shows this section as a card after your reply, with Add to Notes and \
         Dismiss. Nothing is written unless the user presses Add to Notes, so don't edit \
         the notes file yourself and don't repeat the section in your reply.",
    );
    if replaces {
        answer.push_str(&format!(
            " Added, it takes the place of the section “{}” already in the notes.",
            section.title
        ));
    }
    Ok(answer)
}

fn checked(section: &NotesSection) -> Result<NotesSection> {
    let section = section.tidy();
    ensure!(!section.title.is_empty(), "A section needs a title.");
    ensure!(
        !section.is_empty(),
        "A section needs something found, decided or still open."
    );
    Ok(section)
}

/// `text` on one line, at most `max` characters, without `marks` at its
/// ends.
fn plain(text: &str, max: usize, marks: &[char]) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .trim_matches(marks)
        .trim()
        .chars()
        .take(max)
        .collect()
}

// ---- The user's choices ---------------------------------------------------

/// Add to Notes: writes `section` (in place of one with the same title),
/// keeps the fingerprints of its files and records the card `key` as added.
/// Makes `.sandhill/` and has git ignore the notes.
pub fn add(
    root: &Path,
    key: &str,
    section: &NotesSection,
    agent: Option<&str>,
    conversation: Option<&str>,
) -> Result<()> {
    let section = checked(section)?;
    ensure!(
        !key.trim().is_empty() && key.len() <= 400,
        "This suggestion has no card to add."
    );
    let _writing = WRITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    super::settings::ignore(root, "notes.md")?;
    super::settings::ignore(root, "notes.json")?;
    let agent = Some(plain(agent.unwrap_or_default(), 40, &['#', '“', '”', '"']))
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| "AI".into());
    let mut byline = format!("{agent} · {}", crate::quick::design::today());
    if let Some(name) = conversation
        .map(|name| plain(name, 80, &['#', '“', '”', '"']))
        .filter(|name| !name.is_empty())
    {
        byline.push_str(&format!(" · from “{name}”"));
    }
    let text = read_text(root)?.unwrap_or_default();
    let written = upsert(&text, &section.title, &render(&section, &byline));
    write_atomic(&file(root), written.as_bytes())?;
    let mut kept = read_kept(root);
    kept.sections.retain(|s| s.title != section.title);
    kept.sections.push(KeptSection {
        title: section.title.clone(),
        agent,
        at_ms: crate::journal::now_ms(),
        files: section
            .files
            .iter()
            .filter_map(|file| fingerprint(root, file))
            .collect(),
    });
    // Sections taken out of the file by hand go from the record too.
    let titles: Vec<String> = split(&written).1.into_iter().map(|(t, _)| t).collect();
    kept.sections.retain(|s| titles.contains(&s.title));
    kept.added.retain(|k| k != key);
    kept.added.push(key.to_string());
    let extra = kept.added.len().saturating_sub(KEYS_KEPT);
    kept.added.drain(..extra);
    write_atomic(&sidecar(root), &serde_json::to_vec_pretty(&kept)?)
}

/// Dismiss: the card `key` goes. Kept in the daemon's state folder
/// `state`; the project folder is left as it is.
pub fn dismiss(root: &Path, state: &Path, key: &str) -> Result<()> {
    ensure!(
        !key.trim().is_empty() && key.len() <= 400,
        "This suggestion has no card to dismiss."
    );
    let _writing = WRITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let path = dismissed_file(state, root);
    let mut kept = read_dismissed(state, root);
    kept.project = root.to_string_lossy().into_owned();
    kept.keys.retain(|k| k != key);
    kept.keys.push(key.to_string());
    let extra = kept.keys.len().saturating_sub(KEYS_KEPT);
    kept.keys.drain(..extra);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    write_atomic(&path, &serde_json::to_vec_pretty(&kept)?)
}

#[cfg(test)]
mod tests;
