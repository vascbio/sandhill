//! What an agent changed in a cell or a chunk, until the user keeps it or
//! takes it back, and how it is taken back
//! (`docs/design/done/quarto-page-plan.md`, phase 3).
//!
//! On a Quarto page the user goes on typing: Undo takes back the agent's
//! lines and leaves theirs, by a merge line by line, and refuses when they
//! changed the same lines ([`Change::taken_back`]). ⌘Z and ⇧⌘Z take the
//! agent's changes back and make them again too; [`Change::follow`] tells
//! from the text how many of them stand.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffTag, TextDiff};

/// One change the agent made: the text before and after it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Step {
    before: String,
    after: String,
}

/// A chunk the agent added to a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Added {
    /// What it was added with.
    pub code: String,
    /// The line breaks that came with it, before and after it.
    pub lead: String,
    pub tail: String,
}

/// What the agent did to a cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Its own, also when the document opens again.
    pub uid: u64,
    /// The agent, as its tools name it ("Claude").
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<Added>,
    /// Its changes, the oldest first.
    steps: Vec<Step>,
    /// How many of them stand: Undo and ⌘Z take the last ones back.
    live: usize,
    /// The text that Undo took back, for ⌘Z, and how many stood in it.
    #[serde(skip)]
    undone: Option<(String, usize)>,
}

/// What Undo does to a text the agent changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Taken {
    /// It becomes this. As it is: nothing of the agent's is left in it.
    To(String),
    /// The agent added the chunk: it goes.
    Out,
    /// Nothing: the user changed the same lines, or the chunk added.
    Typed,
}

impl Change {
    /// The agent changed `before` into `after`.
    pub fn new(by: &str, before: String, after: String) -> Change {
        let mut change = Change::add(by, None);
        change.again(by, before, after);
        change
    }

    /// The agent added the chunk.
    pub fn added(by: &str, added: Added) -> Change {
        Change::add(by, Some(added))
    }

    fn add(by: &str, added: Option<Added>) -> Change {
        Change {
            uid: new_uid(),
            by: by.to_owned(),
            added,
            steps: Vec::new(),
            live: 0,
            undone: None,
        }
    }

    /// The agent changed the cell again. `before` can hold what the user
    /// typed since the last time.
    pub fn again(&mut self, by: &str, before: String, after: String) {
        self.steps.truncate(self.live);
        self.undone = None;
        if before != after {
            by.clone_into(&mut self.by);
            self.steps.push(Step { before, after });
            self.live = self.steps.len();
        }
    }

    /// The text before the agent's first change.
    pub fn before(&self) -> &str {
        let first = self.steps.first().map(|step| &step.before);
        first.map_or("", String::as_str)
    }

    /// The cell holds `now`: which of the changes stand is told from it
    /// when it is as one of them left it. What is typed since says nothing.
    /// Whether that changed.
    pub fn follow(&mut self, now: &str) -> bool {
        let was = self.live;
        if let Some((text, live)) = &self.undone
            && text == now
        {
            self.live = *live;
            self.undone = None;
            return self.live != was;
        }
        let ends = |live: &usize| match live.checked_sub(1) {
            Some(last) => Some(&self.steps[last].after),
            None => (self.steps.first().map(|step| &step.before))
                .or(self.added.as_ref().map(|added| &added.code)),
        };
        // As it is now, else the latest.
        let mut all = std::iter::once(self.live).chain((0..=self.steps.len()).rev());
        let at = |live: &usize| {
            let next = self.steps.get(*live).map(|step| &step.before);
            ends(live).into_iter().chain(next).any(|text| text == now)
        };
        if let Some(live) = all.find(at) {
            self.live = live;
        }
        self.live != was
    }

    /// `now` without the agent's changes.
    pub fn taken_back(&self, now: &str) -> Taken {
        let mut text = now.to_owned();
        for step in self.steps[..self.live].iter().rev() {
            match merged(&step.after, &text, &step.before) {
                Some(before) => text = before,
                None => return Taken::Typed,
            }
        }
        match &self.added {
            Some(added) if added.code == text => Taken::Out,
            Some(_) => Taken::Typed,
            None => Taken::To(text),
        }
    }

    /// Undo took the agent's changes back from `now`.
    pub fn undo(&mut self, now: &str) {
        self.undone = Some((now.to_owned(), self.live));
        self.live = 0;
    }

    /// The change as the project's state keeps it: what stands of it, in as
    /// few steps as say it. ⌘Z doesn't reach behind the document's opening.
    pub fn saved(&self) -> Change {
        let mut saved = Change {
            steps: Vec::new(),
            undone: None,
            ..self.clone()
        };
        for step in &self.steps[..self.live] {
            let last = match (saved.steps.last_mut(), &mut saved.added) {
                (Some(last), _) => Some(&mut last.after),
                (None, added) => added.as_mut().map(|added| &mut added.code),
            };
            match last.filter(|last| **last == step.before) {
                Some(last) => last.clone_from(&step.after),
                None => saved.steps.push(step.clone()),
            }
        }
        saved.live = saved.steps.len();
        saved
    }

    /// Nothing of the agent's stands in the cell, so there is nothing to
    /// keep or undo.
    pub fn gone(&self, now: &str) -> bool {
        self.added.is_none() && self.taken_back(now) == Taken::To(now.to_owned())
    }
}

/// A number no other change has.
pub fn new_uid() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = now.map_or(0, |time| time.as_nanos() as u64);
    let next = |last: u64| now.max(last + 1);
    let last = LAST.try_update(Ordering::Relaxed, Ordering::Relaxed, |last| {
        Some(next(last))
    });
    next(last.unwrap_or_default())
}

/// `base` with both what `ours` and what `theirs` changed in it, line by
/// line. `None` when they changed the same lines, or added lines at the
/// same place, each in its own way.
fn merged(base: &str, ours: &str, theirs: &str) -> Option<String> {
    fn lines(text: &str) -> Vec<&str> {
        text.split_inclusive('\n').collect()
    }
    let (base, ours, theirs) = (lines(base), lines(ours), lines(theirs));
    let (mut a, mut b) = (
        hunks(&base, &ours).into_iter().peekable(),
        hunks(&base, &theirs).into_iter().peekable(),
    );
    let (mut out, mut at) = (String::new(), 0);
    loop {
        let (ours, theirs) = match (a.peek(), b.peek()) {
            (None, None) => break,
            (Some(ours), Some(theirs)) if ours == theirs => (true, true),
            (Some(_), None) => (true, false),
            (None, Some(_)) => (false, true),
            (Some(ours), Some(theirs)) if ours.before(theirs) => (true, false),
            (Some(ours), Some(theirs)) if theirs.before(ours) => (false, true),
            _ => return None,
        };
        let same = b.next_if(|_| theirs);
        let hunk = a.next_if(|_| ours).or(same)?;
        out.extend(base[at..hunk.at.start].iter().copied());
        out.extend(hunk.lines);
        at = hunk.at.end;
    }
    out.extend(base[at..].iter().copied());
    Some(out)
}

/// Lines of a text and what they became.
#[derive(Debug, PartialEq)]
struct Hunk<'a> {
    at: Range<usize>,
    lines: Vec<&'a str>,
}

impl Hunk<'_> {
    /// Ends where `other` starts, or before. Lines each adds at one place
    /// have no order.
    fn before(&self, other: &Hunk) -> bool {
        let same_place = self.at.is_empty() && other.at.is_empty() && self.at == other.at;
        self.at.end <= other.at.start && !same_place
    }
}

fn hunks<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Hunk<'a>> {
    let compared = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .diff_slices(old, new);
    let mut hunks: Vec<Hunk> = Vec::new();
    for op in compared.ops() {
        let (tag, at, to) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            continue;
        }
        let lines = &new[to];
        match hunks.last_mut().filter(|last| last.at.end == at.start) {
            Some(last) => {
                last.at.end = at.end;
                last.lines.extend(lines);
            }
            None => hunks.push(Hunk {
                at,
                lines: lines.to_vec(),
            }),
        }
    }
    hunks
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const LOADED: &str = "counts <- read(f)\nplot(counts)\n";
    const FIXED: &str = "counts <- read(f)\nplot(log1p(counts))\nprint(1)\n";

    fn changed() -> Change {
        Change::new("Codex", LOADED.into(), FIXED.into())
    }

    fn to(text: &str) -> Taken {
        Taken::To(text.into())
    }

    #[test]
    fn undo_takes_back_the_agents_lines_and_leaves_what_was_typed() {
        let change = changed();
        assert_eq!(change.taken_back(FIXED), to(LOADED));
        let typed = format!("# TP53\n{FIXED}dim(counts)\n");
        let back = format!("# TP53\n{LOADED}dim(counts)\n");
        assert_eq!(change.taken_back(&typed), to(&back));
        // Typed on the agent's own line, or between its lines.
        let on = FIXED.replace("log1p", "log2");
        assert_eq!(change.taken_back(&on), Taken::Typed);
        let between = FIXED.replace("print", "x <- 1\nprint");
        assert_eq!(change.taken_back(&between), Taken::Typed);
    }

    #[test]
    fn typing_between_two_changes_stays_when_both_are_undone() {
        let mut change = changed();
        let typed = format!("# TP53\n{FIXED}");
        let again = typed.replace("read(f)", "read(f, 1)");
        change.again("Codex", typed.clone(), again.clone());
        assert_eq!(change.taken_back(&again), to(&format!("# TP53\n{LOADED}")));
        // ⌘Z takes back the second alone: Undo then takes the first.
        assert!(change.follow(&typed));
        assert_eq!(change.taken_back(&typed), to(&format!("# TP53\n{LOADED}")));
        // ⇧⌘Z makes it again.
        assert!(change.follow(&again));
        assert_eq!(change.taken_back(&again), to(&format!("# TP53\n{LOADED}")));
        assert!(!change.follow("typed since"));
    }

    #[test]
    fn nothing_is_left_to_undo_after_undo_until_command_z() {
        let mut change = changed();
        let typed = format!("# TP53\n{FIXED}");
        let Taken::To(back) = change.taken_back(&typed) else {
            panic!("refused");
        };
        change.undo(&typed);
        assert!(change.gone(&back));
        // Typing where the agent's lines were is only typing.
        let on = back.replace("plot(counts)", "hist(counts)");
        assert!(!change.follow(&on));
        assert!(change.gone(&on));
        // ⌘Z brings the agent's lines back, and Undo with them.
        assert!(change.follow(&typed));
        assert_eq!(change.taken_back(&typed), to(&back));
        // All of it taken back by ⌘Z.
        let mut change = changed();
        change.follow(LOADED);
        assert!(change.gone(LOADED));
    }

    #[test]
    fn an_added_chunk_goes_only_as_the_agent_left_it() {
        let added = Added {
            code: "x <- 1\n".into(),
            lead: "\n\n".into(),
            tail: String::new(),
        };
        let mut change = Change::added("Claude", added);
        assert_eq!(change.taken_back("x <- 1\n"), Taken::Out);
        assert_eq!(change.taken_back("x <- 1\ny\n"), Taken::Typed);
        assert!(!change.gone("x <- 1\n"));
        change.again("Claude", "x <- 1\n".into(), "x <- 2\n".into());
        assert_eq!(change.taken_back("x <- 2\n"), Taken::Out);
        change.follow("x <- 1\n");
        assert_eq!(change.taken_back("x <- 1\n"), Taken::Out);
        // Typed in before the agent changed it: it is not only its own.
        change.again("Claude", "x <- 1\ny\n".into(), "x <- 3\ny\n".into());
        assert_eq!(change.taken_back("x <- 3\ny\n"), Taken::Typed);
    }

    fn text(lines: std::ops::Range<usize>) -> impl Strategy<Value = String> {
        proptest::collection::vec("[a-c]?\n", lines).prop_map(|lines| lines.concat())
    }

    proptest! {
        #[test]
        fn a_merge_has_what_both_changed(
            base in text(0..8), ours in text(0..8), theirs in text(0..8),
        ) {
            let same = |text: &str| Some(text.to_owned());
            prop_assert_eq!(merged(&base, &ours, &base), same(&ours));
            prop_assert_eq!(merged(&base, &base, &theirs), same(&theirs));
            prop_assert_eq!(merged(&base, &ours, &ours), same(&ours));
            let both = merged(&base, &ours, &theirs);
            prop_assert_eq!(&both, &merged(&base, &theirs, &ours));
        }

        /// Lines typed where the agent changed nothing: Undo gives the
        /// text that typing alone would have.
        #[test]
        fn undo_after_typing_is_typing_without_the_agent(
            top in text(0..5), before in text(0..4), after in text(0..4), end in text(0..5),
            above in text(1..3), below in text(1..3),
        ) {
            // Lines of the user's own, so that where they stand is plain.
            let mark = |text: &str, with: &str| text.replace('\n', with);
            let (top, end) = (mark(&top, "t\n"), mark(&end, "e\n"));
            let (above, below) = (mark(&above, "u\n"), mark(&below, "v\n"));
            let page = |middle: &str| format!("{top}{middle}{end}");
            let typed = |middle: &str| format!("{above}{top}{middle}{end}{below}");
            let change = Change::new("Codex", page(&before), page(&after));
            let apart = !top.is_empty() && !end.is_empty();
            match change.taken_back(&typed(&after)) {
                Taken::To(text) => prop_assert_eq!(text, typed(&before)),
                other => prop_assert!(!apart, "{:?}", other),
            }
        }

        /// Whatever ⌘Z and ⇧⌘Z go back and forth over, the text and the
        /// changes that stand agree: Undo gives what was there first.
        #[test]
        fn undo_follows_command_z(
            states in proptest::collection::vec(text(0..6), 2..6),
            walk in proptest::collection::vec(any::<prop::sample::Index>(), 0..8),
        ) {
            let mut change = Change::new("Codex", states[0].clone(), states[1].clone());
            for pair in states[1..].windows(2) {
                change.again("Codex", pair[0].clone(), pair[1].clone());
            }
            for at in walk {
                let now = at.get(&states);
                change.follow(now);
                prop_assert_eq!(change.taken_back(now), Taken::To(states[0].clone()));
            }
        }
    }
}
