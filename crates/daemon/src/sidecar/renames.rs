//! A file or folder renamed in Sandhill goes with the results kept for it:
//! the runs that the journal has under its name, and the results folder
//! beside a Quarto document.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use sandhill_proto::FileWritten;

use super::{WRITE_LOCK, applies_to, dir_for, load_index};
use crate::fileops::{move_path, same_file, written};
use crate::files::{resolve, write_atomic};
use crate::journal::Journal;

/// Renames or moves `from` to `to` ([`sandhill_proto::Call::MovePath`]).
/// Results that an earlier file left at `to` are kept under a name of
/// their own. When its results can't go along, the file stays too.
pub fn rename(journal: &Journal, from: &str, to: &str) -> Result<FileWritten> {
    // Written as the journal has them: no `/` at the end.
    let plain = |path: &str| anyhow::Ok(resolve(path)?.components().collect::<PathBuf>());
    let (from, to) = (plain(from)?, plain(to)?);
    if from == to {
        return written(&to);
    }
    // A run that finishes meanwhile writes its results after this.
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut going = Going {
        journal,
        // The same file when only the case of its name changes.
        same: same_file(&from, &to),
        done: Vec::new(),
    };
    going.rename(&from, &to)?;
    let earlier = match going.results(&from, &to) {
        Ok(earlier) => earlier,
        Err(err) => {
            going.back();
            return Err(err.context(format!(
                "{} keeps its name: its results could not go with it",
                from.display()
            )));
        }
    };
    Ok(FileWritten {
        earlier: earlier.map(|dir| text(&dir)),
        ..written(&to)?
    })
}

struct Going<'a> {
    journal: &'a Journal,
    same: bool,
    /// What was renamed so far.
    done: Vec<(PathBuf, PathBuf)>,
}

impl Going<'_> {
    fn rename(&mut self, from: &Path, to: &Path) -> Result<()> {
        move_path(&text(from), &text(to))?;
        self.done.push((from.to_owned(), to.to_owned()));
        Ok(())
    }

    fn back(&mut self) {
        for (from, to) in self.done.drain(..).rev() {
            if let Err(err) = move_path(&text(&to), &text(&from)) {
                tracing::warn!("{} stays at {}: {err:#}", from.display(), to.display());
            }
        }
    }

    /// The results of the file or folder that was at `from` go to `to`,
    /// where it is now. Returns the results folder of an earlier file at
    /// `to`, when there was one: where it is kept.
    fn results(&mut self, from: &Path, to: &Path) -> Result<Option<PathBuf>> {
        // What is in a folder went with it: only the journal names it.
        let folder = to.is_dir();
        let of_file = |path: &Path| (!folder).then(|| results_folder(path)).flatten();
        let mut named = Vec::new();
        let left = of_file(to).filter(|_| !self.same);
        let mut earlier = (None, None);
        if left.is_some() || self.journal.has_runs_within(&text(to))? {
            let name = self.free_name(to, folder)?;
            if let Some(left) = left {
                let kept = beside(&name)?;
                self.rename(&left, &kept)?;
                named.push(name.clone());
                earlier.1 = Some(kept);
            }
            earlier.0 = Some(text(&name));
        }
        if let Some(results) = of_file(from) {
            self.rename(&results, &beside(to)?)?;
            named.push(to.to_owned());
        }
        self.journal
            .file_moved(&text(from), &text(to), earlier.0.as_deref())?;
        for document in named {
            if let Err(err) = say_name(&document) {
                tracing::warn!("{}: {err:#}", document.display());
            }
        }
        Ok(earlier.1)
    }

    /// "counts (earlier).qmd" for `counts.qmd`, or the first such name that
    /// has no file and no results.
    fn free_name(&self, path: &Path, folder: bool) -> Result<PathBuf> {
        let part = |part: Option<&std::ffi::OsStr>| part.map(|p| p.to_string_lossy().into_owned());
        let (stem, extension) = match folder {
            true => (part(path.file_name()), None),
            false => (part(path.file_stem()), part(path.extension())),
        };
        let stem = stem.context("no file name")?;
        let extension = extension.map(|e| format!(".{e}")).unwrap_or_default();
        for n in 1.. {
            let count = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            let name = path.with_file_name(format!("{stem} (earlier{count}){extension}"));
            let there = |path: &Path| path.symlink_metadata().is_ok();
            if !there(&name)
                && !there(&beside(&name)?)
                && !self.journal.has_runs_within(&text(&name))?
            {
                return Ok(name);
            }
        }
        unreachable!("some number is free")
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn beside(document: &Path) -> Result<PathBuf> {
    dir_for(document).context("document has no directory")
}

/// The results folder of `document`, if it has one. A document renamed to
/// another kind of file keeps its folder, for when it is renamed back.
fn results_folder(document: &Path) -> Option<PathBuf> {
    let dir = dir_for(document).filter(|dir| dir.is_dir())?;
    let ours = applies_to(document)
        || load_index(&dir.join("index.json")).is_ok_and(|index| index.is_some());
    ours.then_some(dir)
}

/// The results folder beside `document` says whose it is.
fn say_name(document: &Path) -> Result<()> {
    let path = beside(document)?.join("index.json");
    let Some(mut index) = load_index(&path)? else {
        return Ok(());
    };
    let name = document.file_name().unwrap_or_default();
    index.document = name.to_string_lossy().into_owned();
    let mut text = serde_json::to_string_pretty(&index)?;
    text.push('\n');
    write_atomic(&path, text.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use proptest::prelude::*;
    use sandhill_proto::EXISTS_ERROR;

    use super::super::tests::{Setup, finish_run, run, setup};
    use super::super::{read_index, record_run};
    use super::*;
    use crate::outputs::file_outputs;

    struct Project {
        s: Setup,
        runs: usize,
    }

    impl Project {
        fn new() -> Project {
            let s = setup();
            for folder in ["x_", "x2"] {
                fs::create_dir(s.dir.path().join(folder)).unwrap();
            }
            Project { s, runs: 0 }
        }

        fn at(&self, name: &str) -> PathBuf {
            self.s.dir.path().join(name)
        }

        /// Runs the one chunk of `name`; its result, which no other run has.
        fn run(&mut self, name: &str) -> String {
            self.runs += 1;
            self.s.doc = self.at(name);
            let png = format!("PNG{}", self.runs);
            run(
                &self.s,
                &format!("r{}", self.runs),
                "chunk-1",
                "plot(1)",
                &png,
            );
            png
        }

        fn rename(&self, from: &str, to: &str) -> Result<FileWritten> {
            rename(&self.s.journal, &text(&self.at(from)), &text(&self.at(to)))
        }

        /// What `name` shows when it is opened.
        fn shown(&self, name: &str) -> Vec<String> {
            let file = self.s.journal.file_now(&text(&self.at(name)));
            let outputs = file_outputs(&self.s.journal, &file).unwrap();
            let hash = |v: &serde_json::Value| {
                let blob = &v["data"]["image/png"][sandhill_proto::BLOB_KEY];
                blob.as_str().unwrap().to_owned()
            };
            let all = outputs.cells.iter().flat_map(|cell| &cell.outputs);
            all.map(|v| String::from_utf8(self.s.journal.blobs().get(&hash(v)).unwrap()).unwrap())
                .collect()
        }

        /// The results that the folder beside `name` holds.
        fn beside(&self, name: &str) -> usize {
            let dir = dir_for(&self.at(name)).unwrap();
            let index = read_index(&dir.join("index.json"));
            assert!(index.as_ref().is_none_or(|index| index.document == name));
            index.map_or(0, |index| index.cells.len())
        }
    }

    #[test]
    fn results_go_with_a_renamed_document_and_come_back() {
        let mut p = Project::new();
        fs::write(p.at("a.qmd"), "a").unwrap();
        let png = p.run("a.qmd");
        // To another ending, to a file that keeps no results, and back.
        for (from, to) in [("a.qmd", "a.Rmd"), ("a.Rmd", "a.txt"), ("a.txt", "a.qmd")] {
            assert_eq!(p.rename(from, to).unwrap().earlier, None);
            assert_eq!(p.shown(to), [&*png], "{to}");
            assert_eq!((p.beside(from), p.beside(to)), (0, 1), "{to}");
            // A new file with the old name has none of them.
            fs::write(p.at(from), "new").unwrap();
            assert!(p.shown(from).is_empty(), "{from}");
            fs::remove_file(p.at(from)).unwrap();
        }
        // Only the case of its name, which is the same file on a Mac.
        p.rename("a.qmd", "A.qmd").unwrap();
        assert_eq!((p.shown("A.qmd"), p.beside("A.qmd")), (vec![png], 1));
    }

    /// From Git, on another computer: no journal knows the runs.
    #[test]
    fn a_results_folder_goes_without_the_journal() {
        let mut p = Project::new();
        fs::write(p.at("a.qmd"), "a").unwrap();
        let png = p.run("a.qmd");
        let here = p.s.dir.path().join("another.sqlite");
        let store = crate::blobs::BlobStore::new(p.s.dir.path().join("store"));
        p.s.journal = Journal::open(&here, store).unwrap();
        p.rename("a.qmd", "b.qmd").unwrap();
        assert_eq!(p.shown("b.qmd"), [png]);
        assert_eq!((p.beside("a.qmd"), p.beside("b.qmd")), (0, 1));
    }

    #[test]
    fn a_run_going_on_ends_under_the_new_name() {
        let mut p = Project::new();
        fs::write(p.at("a.qmd"), "a").unwrap();
        p.s.doc = p.at("a.qmd");
        finish_run(&p.s, "going", "chunk-1", "plot(1)", "GOING");
        p.rename("a.qmd", "b.qmd").unwrap();
        record_run(&p.s.journal, "going").unwrap();
        assert_eq!((p.beside("a.qmd"), p.beside("b.qmd")), (0, 1));
        assert!(!dir_for(&p.at("a.qmd")).unwrap().exists());
        // One that a window sends before it hears of the rename.
        let late = p.run("a.qmd");
        assert_eq!(p.shown("b.qmd"), [late]);
        assert!(!dir_for(&p.at("a.qmd")).unwrap().exists());
    }

    #[test]
    fn an_earlier_files_results_are_kept_apart() {
        let mut p = Project::new();
        fs::write(p.at("a.qmd"), "a").unwrap();
        fs::write(p.at("b.qmd"), "b").unwrap();
        let mine = p.run("a.qmd");
        // Later than the other's, so that the latest run doesn't decide.
        let theirs = p.run("b.qmd");
        let refused = p.rename("a.qmd", "b.qmd").unwrap_err();
        assert!(refused.to_string().starts_with(EXISTS_ERROR), "{refused}");
        assert_eq!(
            (p.shown("a.qmd"), p.shown("b.qmd")),
            (vec![mine.clone()], vec![theirs.clone()])
        );

        fs::remove_file(p.at("b.qmd")).unwrap();
        let written = p.rename("a.qmd", "b.qmd").unwrap();
        let kept = text(&p.at(".b (earlier).qmd.out"));
        assert_eq!(written.earlier, Some(kept));
        assert_eq!(p.shown("b.qmd"), [mine]);
        assert_eq!(p.shown("b (earlier).qmd"), [theirs]);
        assert_eq!((p.beside("b.qmd"), p.beside("b (earlier).qmd")), (1, 1));

        // Also in the way of a file that was never run.
        fs::remove_file(p.at("b.qmd")).unwrap();
        fs::write(p.at("c.qmd"), "c").unwrap();
        let written = p.rename("c.qmd", "b.qmd").unwrap();
        assert_eq!(written.earlier, Some(text(&p.at(".b (earlier 2).qmd.out"))));
        assert!(p.shown("b.qmd").is_empty());
    }

    #[test]
    fn a_file_whose_results_cannot_go_keeps_its_name() {
        let mut p = Project::new();
        fs::write(p.at("a.qmd"), "a").unwrap();
        let png = p.run("a.qmd");
        // Something of the user's own is where its results would go.
        fs::write(p.at(".b.qmd.out"), "mine").unwrap();
        let err = p.rename("a.qmd", "b.qmd").unwrap_err();
        assert!(err.to_string().contains("keeps its name"), "{err:#}");
        assert_eq!(fs::read_to_string(p.at("a.qmd")).unwrap(), "a");
        assert!(!p.at("b.qmd").exists());
        assert_eq!((p.shown("a.qmd"), p.beside("a.qmd")), (vec![png], 1));
        assert_eq!(fs::read_to_string(p.at(".b.qmd.out")).unwrap(), "mine");
    }

    const NAMES: [&str; 9] = [
        "a.qmd",
        "a.Rmd",
        "b.qmd",
        "n.ipynb",
        "s.R",
        "x_/a.qmd",
        "x_/n.ipynb",
        "x2/a.qmd",
        "x2/s.R",
    ];

    #[derive(Debug, Clone)]
    enum Step {
        New(&'static str),
        Run(&'static str),
        /// Its results stay, as in the Trash.
        Delete(&'static str),
        Rename(&'static str, &'static str),
        /// A folder renamed and back, with a run inside meanwhile or not.
        Folder(&'static str, Option<&'static str>),
    }

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        let name = || proptest::sample::select(&NAMES[..]);
        let folder = proptest::sample::select(&["x_", "x2"][..]);
        let step = prop_oneof![
            2 => name().prop_map(Step::New),
            3 => name().prop_map(Step::Run),
            1 => name().prop_map(Step::Delete),
            4 => (name(), name()).prop_map(|(from, to)| Step::Rename(from, to)),
            1 => (folder, proptest::option::of(name())).prop_map(|(f, r)| Step::Folder(f, r)),
        ];
        proptest::collection::vec(step, 1..25)
    }

    proptest! {
        /// In any order of making, running, deleting and renaming, each
        /// name shows the results of its own file, once, and none is lost.
        #[test]
        fn each_file_shows_its_own_results(steps in steps()) {
            let mut p = Project::new();
            let mut shown: BTreeMap<String, String> = BTreeMap::new();
            let mut apart: Vec<String> = Vec::new();
            for step in steps {
                match step {
                    Step::New(name) if !p.at(name).exists() => {
                        fs::write(p.at(name), name).unwrap();
                    }
                    Step::Run(name) if p.at(name).exists() => {
                        let png = p.run(name);
                        shown.insert(name.into(), png);
                    }
                    Step::Delete(name) if p.at(name).exists() => {
                        fs::remove_file(p.at(name)).unwrap();
                    }
                    Step::Rename(from, to) if p.at(from).exists() => {
                        let free = !p.at(to).exists() || from == to;
                        prop_assert_eq!(p.rename(from, to).is_ok(), free);
                        if free && from != to {
                            apart.extend(shown.remove(to));
                            if let Some(png) = shown.remove(from) {
                                shown.insert(to.into(), png);
                            }
                        }
                    }
                    Step::Folder(folder, inside) => {
                        p.rename(folder, "x%").unwrap();
                        let inside = inside.filter(|name| name.starts_with(folder));
                        if let Some(name) = inside {
                            let now = name.replace(folder, "x%");
                            if p.at(&now).exists() {
                                let png = p.run(&now);
                                shown.insert(name.into(), png);
                            }
                        }
                        p.rename("x%", folder).unwrap();
                    }
                    _ => {}
                }
                for name in NAMES {
                    // A name whose file went to another shows that one's.
                    if p.at(name).exists() {
                        let expected: Vec<String> = shown.get(name).cloned().into_iter().collect();
                        prop_assert_eq!(p.shown(name), expected, "{}", name);
                    }
                }
            }
            // Those of earlier files are under names of their own.
            let mut all: Vec<String> = shown.into_values().chain(apart).collect();
            let mut kept: Vec<String> = Vec::new();
            for folder in ["", "x_/", "x2/"] {
                for name in ["a", "b", "n", "s"] {
                    for extension in ["qmd", "Rmd", "ipynb", "R"] {
                        kept.extend(p.kept(&format!("{folder}{name}.{extension}")));
                        // The first free name is taken, so none is left out.
                        let earlier = (1..).map(|n| {
                            let n = if n == 1 { String::new() } else { format!(" {n}") };
                            p.kept(&format!("{folder}{name} (earlier{n}).{extension}"))
                        });
                        kept.extend(earlier.take_while(|kept| !kept.is_empty()).flatten());
                    }
                }
            }
            all.sort();
            kept.sort();
            prop_assert_eq!(kept, all);
        }
    }

    impl Project {
        /// The latest results the journal has under this very name.
        fn kept(&self, name: &str) -> Vec<String> {
            let runs = self.s.journal.latest_cell_runs(&text(&self.at(name)));
            let png = |id: String| format!("PNG{}", id.trim_start_matches('r'));
            runs.unwrap()
                .into_iter()
                .map(|run| png(run.run_id))
                .collect()
        }
    }
}
