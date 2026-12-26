//! A page's results stay with their own chunks, in the daemon's own
//! journal, whatever is typed, run, saved and closed in between
//! (`docs/design/done/quarto-page-plan.md`, phase 2).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use proptest::prelude::*;
use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::{Journal, NewRun, SessionRecord};
use sandhill_daemon::{outputs, sidecar};
use sandhill_proto::{CellOutputs, CellRef, ChunkPart, DELETED_CHUNK, SessionStatus};
use serde_json::json;

use super::chunks::{self, Changed, Chunk, Grave};
use super::stored::{Closed, Shown, Stored, Written, aside, away};
use crate::workbench::RunView;

/// A chunk in the text: which one it is, and its code now.
#[derive(Clone, Debug, PartialEq)]
struct Typed {
    name: usize,
    labelled: bool,
    code: String,
}

/// The chunk that made `outputs`.
fn made_by(outputs: &[serde_json::Value]) -> usize {
    let name = outputs[0]["data"]["text/plain"].as_str();
    name.and_then(|name| name.parse().ok()).unwrap()
}

fn text(chunks: &[Typed]) -> String {
    let mut text = String::from("---\ntitle: QC\n---\n\n");
    for chunk in chunks {
        let label = chunk.labelled.then(|| format!(" qc-{}", chunk.name));
        let label = label.unwrap_or_default();
        text.push_str(&format!(
            "```{{r{label}}}\n{}\n```\n\nText.\n\n",
            chunk.code
        ));
    }
    text
}

#[derive(Clone, Debug)]
enum Step {
    Insert(prop::sample::Index, bool),
    Edit(prop::sample::Index),
    Delete(prop::sample::Index),
    Move(prop::sample::Index, prop::sample::Index),
    Undo,
    /// All of it, or only its first line.
    Run(prop::sample::Index, bool),
    Clear(prop::sample::Index),
    Save,
    /// Changed on disk and taken up, when all is saved: a chunk put in, the
    /// one that went last put back, one taken out, or another in its place.
    Outside(prop::sample::Index, Outside),
    /// Closed as saved, or its changes discarded; and opened again.
    Close {
        save: bool,
    },
    /// Sandhill ended without closing it.
    Ended,
}

#[derive(Clone, Copy, Debug)]
enum Outside {
    Insert,
    Back,
    Delete,
    Replace,
}

fn step() -> impl Strategy<Value = Step> {
    let outside = prop::sample::select(vec![
        Outside::Insert,
        Outside::Back,
        Outside::Delete,
        Outside::Replace,
    ]);
    let at = any::<prop::sample::Index>;
    prop_oneof![
        3 => (at(), any::<bool>()).prop_map(|(at, labelled)| Step::Insert(at, labelled)),
        1 => at().prop_map(Step::Edit),
        2 => at().prop_map(Step::Delete),
        1 => (at(), at()).prop_map(|(from, to)| Step::Move(from, to)),
        2 => Just(Step::Undo),
        4 => (at(), any::<bool>()).prop_map(|(at, whole)| Step::Run(at, whole)),
        1 => at().prop_map(Step::Clear),
        2 => Just(Step::Save),
        3 => (at(), outside).prop_map(|(at, what)| Step::Outside(at, what)),
        2 => any::<bool>().prop_map(|save| Step::Close { save }),
        1 => Just(Step::Ended),
    ]
}

struct Page<'a> {
    journal: &'a Journal,
    file: String,
    typed: Vec<Typed>,
    undo: Vec<Vec<Typed>>,
    saved: Vec<Typed>,
    chunks: Vec<Chunk>,
    graves: Vec<Grave>,
    results: HashMap<String, RunView>,
    stored: Stored,
    next: usize,
    runs: usize,
    /// The code of each chunk's latest run, by its name.
    ran: HashMap<usize, String>,
    /// The chunks that went with a change on disk, and are not back.
    away: Vec<Typed>,
    /// Those that came back with one: the result of a chunk that came back
    /// after an opening without it shows from the next opening on.
    back: HashSet<usize>,
}

impl Page<'_> {
    fn known(&mut self) -> (&mut Stored, Shown<'_>) {
        let shown = Shown {
            chunks: &self.chunks,
            graves: &self.graves,
            results: &self.results,
        };
        (&mut self.stored, shown)
    }

    /// As `Page::reread` and `Workbench::rename_cells`.
    fn typed(&mut self, now: Vec<Typed>, edit: Changed) {
        self.typed = now;
        let typed = &self.typed;
        self.away
            .retain(|gone| typed.iter().all(|chunk| chunk.name != gone.name));
        let found = chunks::read(&text(&self.typed));
        let next = &mut self.next;
        let fresh = || {
            *next += 1;
            *next as u64
        };
        let graves = std::mem::take(&mut self.graves);
        let none = HashMap::new();
        let aside = match edit {
            Changed::Here => aside,
            Changed::OnDisk => away,
        };
        let again = chunks::read_again(&self.chunks, graves, &found, &none, edit, fresh, aside);
        let renames: HashMap<&str, &str> = (again.renames.iter())
            .map(|(old, new)| (&**old, &**new))
            .collect();
        let has = |id: &str| self.results.contains_key(id);
        self.stored.rename(&renames, has);
        let results = std::mem::take(&mut self.results).into_iter();
        self.results = results
            .map(|(id, run)| match renames.get(&*id) {
                Some(new) => ((*new).to_owned(), run),
                None => (id, run),
            })
            .collect();
        self.chunks = again.chunks(&found);
        self.graves = again.graves;
    }

    fn change(&mut self, now: Vec<Typed>) {
        self.undo.push(self.typed.clone());
        self.typed(now, Changed::Here);
    }

    /// As `Page::take_up`: the file holds `now`.
    fn outside(&mut self, now: Vec<Typed>) {
        self.undo.push(self.typed.clone());
        let gone = |chunk: &&Typed| now.iter().all(|c| c.name != chunk.name);
        let gone: Vec<Typed> = self.typed.iter().filter(gone).cloned().collect();
        self.typed(now, Changed::OnDisk);
        self.away.extend(gone);
        self.save();
    }

    /// Closed: a result stays for a chunk of the text, and for one that went
    /// with a change on disk.
    fn forget(&mut self) {
        let chunks = self.typed.iter().chain(&self.away);
        let names: HashSet<usize> = chunks.map(|chunk| chunk.name).collect();
        self.ran.retain(|name, _| names.contains(name));
    }

    fn told(&self, closed: Closed) {
        sidecar::move_outputs(self.journal, &self.file, &closed.moves, None).unwrap();
        sidecar::let_go_outputs(self.journal, &self.file, &closed.let_go).unwrap();
    }

    fn settle(&mut self) {
        let (stored, shown) = self.known();
        let moves = stored.settle_page(&shown);
        sidecar::move_outputs(self.journal, &self.file, &moves, None).unwrap();
    }

    /// Closed as saved, and opened again.
    fn close_and_open(&mut self) {
        let (stored, shown) = self.known();
        let closed = stored.close(&shown, false);
        self.told(closed);
        self.open();
    }

    /// The chunks whose results the daemon keeps set aside.
    fn set_aside(&self) -> HashSet<usize> {
        let kept = outputs::file_outputs(self.journal, &self.file).unwrap();
        let aside = |cell: &&CellOutputs| cell.cell_id.starts_with(DELETED_CHUNK);
        let aside = kept.cells.iter().filter(aside);
        aside.map(|cell| made_by(&cell.outputs)).collect()
    }

    fn save(&mut self) {
        let written = Written::new(&text(&self.typed), &self.chunks);
        let (stored, shown) = self.known();
        let (moves, saved) = stored.saved(&shown, &written).unwrap();
        sidecar::move_outputs(self.journal, &self.file, &moves, Some(&saved)).unwrap();
        self.saved = self.typed.clone();
    }

    fn run(&mut self, at: usize, whole: bool) {
        self.settle();
        let id = self.chunks[at].id.clone();
        let Typed { name, code, .. } = self.typed[at].clone();
        self.stored.ran(&id);
        self.runs += 1;
        let run = format!("{}-{}", self.file, self.runs);
        let source = (self.journal.blobs())
            .put(text(&self.typed).as_bytes())
            .unwrap();
        let cell = CellRef {
            file: self.file.clone(),
            cell_id: id.clone(),
        };
        let part = (!whole).then(|| ChunkPart {
            lines: (0, 0),
            code: code.clone(),
        });
        let new = NewRun {
            cell: Some(&cell),
            quarto_source: Some(&source),
            part: part.as_ref(),
            ..NewRun::default()
        };
        let sent = match whole {
            true => &*code,
            false => code.lines().next().unwrap(),
        };
        let shows = json!({"data": {"text/plain": name.to_string()}, "metadata": {}});
        let journal = self.journal;
        journal.insert_run(&run, "s", &run, sent, new).unwrap();
        journal
            .append("s", Some(&run), "display_data", shows)
            .unwrap();
        journal.finish_run(&run, "ok", Some(1)).unwrap();
        sidecar::record_run(journal, &run).unwrap();
        let view = RunView {
            outputs: vec![json!({"data": {"text/plain": name.to_string()}})],
            ..RunView::default()
        };
        self.results.insert(id, view);
        self.ran.insert(name, code);
    }

    fn clear(&mut self, at: usize) {
        self.settle();
        let id = self.chunks[at].id.clone();
        let in_use: HashSet<String> = self.chunks.iter().map(|c| c.id.clone()).collect();
        let ids = self.stored.clear_ids(std::slice::from_ref(&id), &in_use);
        self.stored.cleared(std::slice::from_ref(&id));
        sidecar::clear_outputs(self.journal, &self.file, &ids).unwrap();
        self.results.remove(&id);
        self.ran.remove(&self.typed[at].name);
    }

    fn open(&mut self) {
        self.typed = self.saved.clone();
        self.undo.clear();
        let text = text(&self.typed);
        let found = chunks::read(&text);
        let saved = outputs::file_outputs(self.journal, &self.file).unwrap();
        let ties = chunks::tie_saved(&text, &found, &saved.cells, &saved.quarto_sources);
        self.stored = Stored::opened(&found, &saved.cells, &ties, true);
        let shown = ties.runs.iter().zip(&found);
        self.results = shown
            .filter_map(|(run, chunk)| {
                let view = RunView {
                    outputs: saved.cells[(*run)?].outputs.clone(),
                    ..RunView::default()
                };
                Some((chunk.cell_id.clone(), view))
            })
            .collect();
        let keys: Vec<u64> = (1..)
            .map(|key| (self.next + key) as u64)
            .take(found.len())
            .collect();
        self.next += found.len();
        self.graves = Vec::new();
        self.chunks = chunks::keyed(&found, &keys);
        self.stored.read_anew(&self.chunks, false);
    }

    /// The chunks that show a result, which is each one's own.
    fn shows(&self) -> Result<HashSet<usize>, TestCaseError> {
        let mut shows = HashSet::new();
        for (typed, chunk) in self.typed.iter().zip(&self.chunks) {
            if let Some(run) = self.results.get(&chunk.id) {
                prop_assert_eq!(made_by(&run.outputs), typed.name);
                shows.insert(typed.name);
            }
        }
        Ok(shows)
    }

    fn step(&mut self, step: &Step) -> Result<(), TestCaseError> {
        let mut now = self.typed.clone();
        let some = !now.is_empty();
        match step {
            Step::Insert(at, labelled) => {
                self.next += 1;
                let name = self.next;
                let code = format!("TP53_{name} <- {name}\nplot(TP53_{name})");
                let labelled = *labelled;
                let chunk = Typed {
                    name,
                    labelled,
                    code,
                };
                now.insert(at.index(now.len() + 1), chunk);
                self.change(now);
            }
            Step::Edit(at) if some => {
                self.next += 1;
                let chunk = &mut now[at.index(self.typed.len())];
                chunk.code = format!("GAPDH_{0} <- {0}\nhist(GAPDH_{0})", self.next);
                self.change(now);
            }
            Step::Delete(at) if some => {
                now.remove(at.index(now.len()));
                self.change(now);
            }
            Step::Move(from, to) if some => {
                let chunk = now.remove(from.index(now.len()));
                now.insert(to.index(now.len() + 1), chunk);
                self.change(now);
            }
            Step::Undo => {
                if let Some(before) = self.undo.pop() {
                    self.typed(before, Changed::Here);
                }
            }
            Step::Run(at, whole) if some => self.run(at.index(now.len()), *whole),
            Step::Clear(at) if some => self.clear(at.index(now.len())),
            Step::Save => self.save(),
            Step::Outside(at, what) if self.typed == self.saved => match what {
                Outside::Insert | Outside::Replace => {
                    if matches!(what, Outside::Replace) && some {
                        now.remove(at.index(now.len()));
                    }
                    self.next += 1;
                    let name = self.next;
                    let chunk = Typed {
                        name,
                        labelled: false,
                        code: format!("KLK3_{name} <- {name}\nplot(KLK3_{name})"),
                    };
                    now.insert(at.index(now.len() + 1), chunk);
                    self.outside(now);
                }
                Outside::Back => {
                    if let Some(chunk) = self.away.last().cloned() {
                        self.back.insert(chunk.name);
                        now.insert(at.index(now.len() + 1), chunk);
                        self.outside(now);
                    }
                }
                Outside::Delete if some => {
                    now.remove(at.index(now.len()));
                    self.outside(now);
                }
                Outside::Delete => {}
            },
            Step::Close { save: true } => {
                self.save();
                let before = self.shows()?;
                let deleted: HashSet<usize> = (self.graves.iter())
                    .filter(|grave| grave.id.starts_with(DELETED_CHUNK))
                    .filter_map(|grave| Some(made_by(&self.results.get(&grave.id)?.outputs)))
                    .filter(|name| !before.contains(name))
                    .collect();
                self.close_and_open();
                let shows = self.shows()?;
                prop_assert!(shows.is_superset(&before), "{shows:?}, not {before:?}");
                let more: HashSet<usize> = shows.difference(&before).copied().collect();
                prop_assert!(more.is_subset(&self.back), "{more:?} not shown before");
                let left = self.set_aside();
                prop_assert!(left.is_disjoint(&deleted), "{left:?} of {deleted:?} kept");
                // One that was only in another's way goes at the next close,
                // once an opening has looked for its chunk.
                self.close_and_open();
                prop_assert_eq!(self.shows()?, shows);
                prop_assert_eq!(self.set_aside(), HashSet::new());
                // One gone from the text is let go, also if typed again.
                self.forget();
            }
            Step::Close { save: false } | Step::Ended => {
                if matches!(step, Step::Close { .. }) {
                    let discarded = self.typed != self.saved;
                    let (stored, shown) = self.known();
                    let closed = stored.close(&shown, discarded);
                    self.told(closed);
                    if !discarded {
                        self.forget();
                    }
                }
                self.open();
                // Each chunk as it last ran shows what that made.
                let shows = self.shows()?;
                for chunk in &self.typed {
                    if self.ran.get(&chunk.name) == Some(&chunk.code) {
                        prop_assert!(shows.contains(&chunk.name), "{} lost", chunk.name);
                    }
                }
            }
            _ => {}
        }
        self.shows()?;
        Ok(())
    }
}

fn journal(dir: &std::path::Path) -> Journal {
    let store = BlobStore::new(dir.join("store"));
    let journal = Journal::open(&dir.join("journal.sqlite"), store).unwrap();
    let session = SessionRecord {
        id: "s".into(),
        kernel: "ir".into(),
        language: "R".into(),
        cwd: "/".into(),
        connection_file: "/kernel.json".into(),
        client_session: "c".into(),
        pid: None,
        interrupt_mode: "signal".into(),
        status: SessionStatus::Running,
        created_ms: 0,
        ended_ms: None,
        project: None,
        language_version: None,
    };
    journal.insert_session(&session).unwrap();
    journal
}

/// A document with no chunks yet, open.
fn opened<'a>(journal: &'a Journal, file: &Path) -> Page<'a> {
    let mut page = Page {
        journal,
        file: file.to_string_lossy().into_owned(),
        typed: Vec::new(),
        undo: Vec::new(),
        saved: Vec::new(),
        chunks: Vec::new(),
        graves: Vec::new(),
        results: HashMap::new(),
        stored: Stored::default(),
        next: 0,
        runs: 0,
        ran: HashMap::new(),
        away: Vec::new(),
        back: HashSet::new(),
    };
    page.open();
    page
}

/// What the property below found: Sandhill ended with a chunk run above the
/// first and not saved. Its result is where the first one's belongs. That
/// one shows, takes its place back, and the other goes at the second close.
#[test]
fn a_result_in_anothers_way_goes_once_its_chunk_was_looked_for() {
    let dir = tempfile::tempdir().unwrap();
    let journal = journal(dir.path());
    let mut page = opened(&journal, &dir.path().join("counts.qmd"));
    let chunk = |name: usize| Typed {
        name,
        labelled: false,
        code: format!("TP53_{name}\nplot(TP53_{name})"),
    };
    page.change(vec![chunk(1)]);
    page.save();
    page.run(0, false);
    page.change(vec![chunk(2), chunk(1)]);
    page.run(0, false);
    // Ended, and opened again.
    page.open();
    let first = HashSet::from([1]);
    assert_eq!(page.shows().unwrap(), first);
    page.save();
    page.close_and_open();
    assert_eq!(page.shows().unwrap(), first);
    assert_eq!(page.set_aside(), HashSet::from([2]));
    page.close_and_open();
    assert_eq!(page.shows().unwrap(), first);
    assert_eq!(page.set_aside(), HashSet::new());
}

/// A chunk that goes as the file is changed on disk, with another in its
/// place: its result is not shown under that one, and is there again with
/// its own, however often the page was closed.
#[test]
fn a_result_waits_for_a_chunk_that_went_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let journal = journal(dir.path());
    let mut page = opened(&journal, &dir.path().join("counts.qmd"));
    let chunk = |name: usize| Typed {
        name,
        labelled: false,
        code: format!("TP53_{name}\nplot(TP53_{name})"),
    };
    page.change(vec![chunk(1), chunk(2), chunk(3)]);
    page.save();
    for at in 0..3 {
        page.run(at, true);
    }
    page.outside(vec![chunk(1), chunk(4), chunk(3)]);
    let rest = HashSet::from([1, 3]);
    for _ in 0..3 {
        assert_eq!(page.shows().unwrap(), rest);
        page.close_and_open();
    }
    page.outside(vec![chunk(1), chunk(2), chunk(3)]);
    page.close_and_open();
    assert_eq!(page.shows().unwrap(), HashSet::from([1, 2, 3]));
}

/// What the property below found in this rule: a chunk that came back after
/// the page was opened without it has its result at the next opening.
#[test]
fn a_chunk_back_on_disk_has_its_result_at_the_next_opening() {
    let dir = tempfile::tempdir().unwrap();
    let journal = journal(dir.path());
    let mut page = opened(&journal, &dir.path().join("counts.qmd"));
    let chunk = Typed {
        name: 1,
        labelled: false,
        code: "KLK3_1 <- 1\nplot(KLK3_1)".into(),
    };
    page.outside(vec![chunk.clone()]);
    page.run(0, false);
    page.outside(Vec::new());
    page.close_and_open();
    page.outside(vec![chunk]);
    assert_eq!(page.shows().unwrap(), HashSet::new());
    page.close_and_open();
    assert_eq!(page.shows().unwrap(), HashSet::from([1]));
}

/// What the property below found: a labelled chunk edited, run and deleted,
/// none of it saved, when Sandhill ended. The text has the chunk again with
/// its code from before, which didn't make that result: it isn't shown, and
/// goes as the page closes.
#[test]
fn a_deleted_chunks_result_goes_though_the_text_has_its_older_code() {
    let dir = tempfile::tempdir().unwrap();
    let journal = journal(dir.path());
    let mut page = opened(&journal, &dir.path().join("counts.qmd"));
    let chunk = |name: usize, code: &str| Typed {
        name,
        labelled: name == 1,
        code: format!("{code}_{name}\nplot({code}_{name})"),
    };
    page.change(vec![chunk(2, "TP53"), chunk(1, "TP53")]);
    page.save();
    page.change(vec![chunk(2, "TP53"), chunk(1, "GAPDH")]);
    page.run(1, false);
    page.change(vec![chunk(2, "TP53")]);
    // Before a run every result goes to its chunk's id, this one aside.
    page.run(0, false);
    assert_eq!(page.set_aside(), HashSet::from([1]));
    // Ended, and opened again.
    page.open();
    let other = HashSet::from([2]);
    assert_eq!(page.shows().unwrap(), other);
    assert_eq!(page.set_aside(), HashSet::from([1]));
    page.close_and_open();
    assert_eq!(page.shows().unwrap(), other);
    assert_eq!(page.set_aside(), HashSet::new());
}

#[test]
fn a_result_is_never_shown_under_another_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let journal = journal(dir.path());
    let pages = RefCell::new(0);
    proptest!(|(steps in prop::collection::vec(step(), 1..24))| {
        *pages.borrow_mut() += 1;
        let file = dir.path().join(format!("counts-{}.qmd", pages.borrow()));
        let mut page = opened(&journal, &file);
        for step in &steps {
            page.step(step)?;
        }
    });
}
