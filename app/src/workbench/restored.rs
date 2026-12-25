//! The results under a notebook's cells as an earlier version of it is
//! restored, and through ⌘Z and ⇧⌘Z after that. A restore clears the
//! results of the cells whose code it changes; ⌘Z gives them back. A result
//! made since stays through both, and says "edited since run" under other
//! code, as after a change on disk (Juanjose, 2026-12-25,
//! `docs/decisions/files.md`).

use std::collections::{HashMap, HashSet};

use super::RunView;
use crate::notebook::Notebook;

type Runs = HashMap<String, RunView>;

/// The results that go with a step of undo or redo. A change on disk leaves
/// them all where they are: the default.
#[derive(Clone, Default)]
pub(super) struct Results {
    /// The cells whose code the step changes.
    cells: HashSet<String>,
    /// The results they get back.
    aside: Runs,
    /// The runs whose results the last step gave them: not made since.
    given: HashMap<String, (String, Option<i64>)>,
}

fn run_of(view: &RunView) -> (String, Option<i64>) {
    (view.run.clone(), view.started_ms)
}

impl Results {
    /// Clears the results of `cells`, and keeps them for ⌘Z.
    pub(super) fn cleared(cells: HashSet<String>, runs: &mut Runs) -> Self {
        let cleared = Self {
            cells,
            ..Self::default()
        };
        cleared.swapped(runs, |_, _| false)
    }

    /// Takes the step: its cells get back the results they had, but for one
    /// made since that `fits` the cell. Gives what the step back needs.
    pub(super) fn swapped(
        mut self,
        runs: &mut Runs,
        fits: impl Fn(&str, &RunView) -> bool,
    ) -> Self {
        let mut back = Self::default();
        for cell in &self.cells {
            let now = runs.remove(cell);
            let stays = now
                .as_ref()
                .is_some_and(|now| self.given.get(cell) != Some(&run_of(now)) && fits(cell, now));
            if stays {
                runs.extend(now.map(|now| (cell.clone(), now)));
                continue;
            }
            if let Some(held) = self.aside.remove(cell) {
                back.given.insert(cell.clone(), run_of(&held));
                runs.insert(cell.clone(), held);
            }
            back.aside.extend(now.map(|now| (cell.clone(), now)));
        }
        back.cells = self.cells;
        back
    }
}

/// Whether a result made under the name `cell` is of that cell in `nb`.
pub(super) fn made_by(nb: &Notebook, cell: &str, run: &RunView) -> bool {
    let of = |code: &String| {
        let known = nb.cells.iter().find(|known| known.id == cell);
        known.is_some_and(|known| code.trim_end() == known.source.trim_end())
    };
    !nb.names_a_place(cell) || run.cell_code().is_some_and(of)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// What is done to a notebook of three cells.
    #[derive(Clone, Debug)]
    enum Done {
        /// The cell runs.
        Run(usize),
        /// A version with these codes is restored.
        Restore([u8; 3]),
        Undo,
        Redo,
    }

    fn done() -> impl Strategy<Value = Done> {
        prop_oneof![
            3 => (0..3usize).prop_map(Done::Run),
            2 => prop::array::uniform3(0..3u8).prop_map(Done::Restore),
            3 => Just(Done::Undo),
            2 => Just(Done::Redo),
        ]
    }

    struct Model {
        codes: [u8; 3],
        runs: Runs,
        undo: Vec<([u8; 3], Results)>,
        redo: Vec<([u8; 3], Results)>,
        ran: i64,
        /// Names are places: a result fits only the code it is of.
        places: bool,
    }

    impl Model {
        fn new(places: bool) -> Self {
            Self {
                codes: [0; 3],
                runs: Runs::new(),
                undo: Vec::new(),
                redo: Vec::new(),
                ran: 0,
                places,
            }
        }

        fn step(&mut self, back: bool) {
            let (from, to) = match back {
                true => (&mut self.undo, &mut self.redo),
                false => (&mut self.redo, &mut self.undo),
            };
            let Some((codes, results)) = from.pop() else {
                return;
            };
            let places = self.places;
            let results = results.swapped(&mut self.runs, |cell, run| {
                let code = codes[cell.parse::<usize>().unwrap()].to_string();
                !places || run.code == Some(code)
            });
            to.push((std::mem::replace(&mut self.codes, codes), results));
        }

        fn does(&mut self, done: &Done) {
            match done {
                Done::Run(cell) => {
                    self.ran += 1;
                    let run = RunView {
                        code: Some(self.codes[*cell].to_string()),
                        run: self.ran.to_string(),
                        started_ms: Some(self.ran),
                        ..RunView::default()
                    };
                    self.runs.insert(cell.to_string(), run);
                }
                Done::Restore(codes) => {
                    let changed = (0..3).filter(|cell| codes[*cell] != self.codes[*cell]);
                    let changed = changed.map(|cell| cell.to_string()).collect();
                    let results = Results::cleared(changed, &mut self.runs);
                    let before = std::mem::replace(&mut self.codes, *codes);
                    self.undo.push((before, results));
                    self.redo.clear();
                }
                Done::Undo => self.step(true),
                Done::Redo => self.step(false),
            }
        }
    }

    proptest! {
        /// With every restore taken back, each cell has its latest result,
        /// whatever was run, undone and done again in between.
        #[test]
        fn undo_keeps_the_latest_result(all in prop::collection::vec(done(), 0..30)) {
            let mut model = Model::new(false);
            let mut latest = HashMap::new();
            for done in &all {
                model.does(done);
                if let Done::Run(cell) = done {
                    latest.insert(cell.to_string(), Some(model.ran));
                }
            }
            while !model.undo.is_empty() {
                model.does(&Done::Undo);
            }
            let now: HashMap<_, _> =
                model.runs.iter().map(|(cell, run)| (cell.clone(), run.started_ms)).collect();
            prop_assert_eq!(now, latest);
        }

        /// A restore leaves no result under a cell whose code it changes, and
        /// all others where they are.
        #[test]
        fn a_restore_clears_what_it_changes(
            all in prop::collection::vec(done(), 0..30),
            codes in prop::array::uniform3(0..3u8),
        ) {
            let mut model = Model::new(false);
            all.iter().for_each(|done| model.does(done));
            let mut left = model.runs.clone();
            left.retain(|cell, _| {
                let cell = cell.parse::<usize>().unwrap();
                codes[cell] == model.codes[cell]
            });
            model.does(&Done::Restore(codes));
            prop_assert_eq!(&model.runs, &left);
        }

        /// Where a cell is named by its place, no result shows under code
        /// it is not of.
        #[test]
        fn a_place_never_shows_another_cells_result(
            all in prop::collection::vec(done(), 0..30),
        ) {
            let mut model = Model::new(true);
            for done in &all {
                model.does(done);
                for (cell, run) in &model.runs {
                    let code = model.codes[cell.parse::<usize>().unwrap()].to_string();
                    prop_assert_eq!(run.code.as_ref(), Some(&code), "after {:?}", done);
                }
            }
        }
    }
}
