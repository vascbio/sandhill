//! What the Guide is working on now, so people see it is running and not
//! stuck (Juanjose, 2026-12-07, Q925–Q927,
//! `docs/design/done/running-indicator-plan.md`): the work's start (a step's
//! chain of runs keeps its first), Stop asked in the footer's row and then
//! sent, and a counted phase ("Choosing a resolution", 9 of 14) from the
//! scripts' `SANDHILL_QUICK_PROGRESS` lines.

use sandhill_proto::{GuidedStepId, StepRunKind};

use crate::quick::Quick;

/// What the Guide is working on: a step, or work that belongs to none (a
/// plot drawn again, gene symbols added, R starting).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub step: Option<GuidedStepId>,
    /// When it started, in milliseconds since the epoch: a step's first
    /// run, kept while the step's next runs follow it (its tables, then
    /// its figures).
    pub started_ms: i64,
    /// The step's first busy line ("Finding changed genes…"), which its
    /// Stop question names.
    pub words: String,
    /// The Guide's session its requests run in, while they can be stopped
    /// there; `None` for work Stop can't reach (the report, R starting).
    pub session: Option<String>,
    /// The step's own Run, whose time is its "last time", or what is
    /// changed after one: its cutoffs, its figures drawn again.
    pub kind: StepRunKind,
    /// The background program carries it to its end, whether the project
    /// stays open or not (`carried`).
    pub carried: bool,
    /// The first of its two parts is in the project: a step's tables, or
    /// new cutoffs with the figures that show them. Figures are left.
    pub first: bool,
}

impl Work {
    /// Whether the footer offers Stop: a step's run in the Guide's
    /// session, or figures drawn again there.
    pub fn stoppable(&self) -> bool {
        self.session.is_some() && (self.step.is_some() || !self.kind.is_step())
    }

    /// What it does, without its dots or count: "Finding changed genes".
    fn name(&self) -> &str {
        match self.kind {
            StepRunKind::Redraw => REDRAW,
            StepRunKind::Cutoffs if self.first => REDRAW,
            StepRunKind::Missing => MISSING,
            _ => plain(&self.words),
        }
    }

    /// The footer's Stop question, from what it does, with what Stop
    /// leaves: "Stop finding changed genes? It will need to run again."
    pub fn stop_question(&self) -> String {
        let what = match lower_first(self.name()) {
            what if what.is_empty() => "this step".into(),
            what => what,
        };
        let leaves = match (self.kind, self.first) {
            (StepRunKind::Step, false) => "It will need to run again.",
            (StepRunKind::Step, true) => "Its new tables stay, and its figures can be drawn later.",
            (StepRunKind::Missing, _) => "Those drawn by then stay.",
            (StepRunKind::Cutoffs, false) => "The cutoffs and the figures stay as they are.",
            (StepRunKind::Cutoffs, true) | (StepRunKind::Redraw, _) => {
                "Those not drawn yet stay as they are."
            }
            (StepRunKind::Figure, _) => "It won’t be kept.",
        };
        format!("Stop {what}? {leaves}")
    }
}

/// What drawing figures again is called, and those that a step lacks.
const REDRAW: &str = "Drawing the figures again";
pub const MISSING: &str = "Drawing the missing figures";

/// Stop, from the footer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stop {
    #[default]
    No,
    /// Asked in the footer's row: "Stop finding changed genes? It will
    /// need to run again.", Cancel, then the red Stop.
    Asked,
    /// Sent: "Stopping…" until R or Python answers.
    Stopping,
}

/// One counted phase of a step: a thin bar between its name and its count
/// ("Choosing a resolution", the bar, "9 of 14"). It goes when the phase
/// ends; never a whole step's share (Q927).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phase {
    pub name: String,
    pub done: u64,
    pub total: u64,
}

impl Phase {
    pub fn new(name: impl Into<String>, done: u64, total: u64) -> Self {
        Self {
            name: name.into(),
            done,
            total,
        }
    }

    /// "9 of 14".
    pub fn count(&self) -> String {
        format!("{} of {}", self.done, self.total)
    }

    /// A later progress line still belongs to this phase when it names it
    /// ("Choosing a resolution: 9 of 14 tried…"); any other line ends it.
    pub fn goes_on_in(&self, line: &str) -> bool {
        line.starts_with(&self.name)
    }
}

/// The line a script prints for each unit of a phase it finishes:
/// `SANDHILL_QUICK_PROGRESS <done> <total> <phase name>`, from R or Python.
pub const PROGRESS: &str = "SANDHILL_QUICK_PROGRESS";

/// The last progress line in a piece of a step's standard output, as a
/// phase: whole numbers with `done` at most `total` (above zero) and a
/// name; anything else is left out.
pub fn progress_phase(text: &str) -> Option<Phase> {
    text.lines().rev().find_map(|line| {
        let rest = line.trim().strip_prefix(PROGRESS)?;
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        let mut parts = rest.trim_start().splitn(3, char::is_whitespace);
        let done: u64 = parts.next()?.parse().ok()?;
        let total: u64 = parts.next()?.parse().ok()?;
        let name = parts.next()?.trim();
        (total > 0 && done <= total && !name.is_empty() && name.chars().count() <= 120)
            .then(|| Phase::new(name, done, total))
    })
}

/// A busy line without its dots: "Finding changed genes…".
pub(crate) fn plain(words: &str) -> &str {
    words
        .trim()
        .trim_end_matches('…')
        .trim_end_matches("...")
        .trim_end_matches('.')
        .trim()
}

pub(crate) fn lower_first(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

/// A request that no step's Run made (an explored table's analysis, a plot
/// drawn again) goes to `session`; `words` say so while it goes on.
pub(crate) fn begin(q: &mut Quick, session: &str, words: impl Into<String>) {
    let words = words.into();
    q.busy = Some(words.clone());
    q.work = Some(Work {
        step: None,
        started_ms: crate::workbench::now_ms(),
        words,
        session: Some(session.to_owned()),
        kind: StepRunKind::Step,
        carried: false,
        first: false,
    });
}

/// What runs in the Guide's or explored table's own R or Python (Juanjose,
/// 2026-12-23, `docs/design/done/guide-background-plan.md`): when its project
/// closes or Sandhill quits, a Guide's step goes on in the background
/// program. What stops is an explored table's own work, a plot that is
/// only shown, and a step that still waits for R or Python to start,
/// unless Run was on an agent's card, which the program has. Not
/// the report or the images' jobs, which always go on, nor the tables
/// being read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtWork {
    /// "Quality check", or an explored table's "Finding changed genes".
    pub name: String,
    step: bool,
    pub goes_on: bool,
}

impl AtWork {
    /// What the question that closing `project` asks says of it.
    pub fn closing(&self, project: &str) -> String {
        let what = if self.step {
            format!("{} is running", self.name)
        } else {
            format!("Sandhill is {}", lower_first(&self.name))
        };
        if self.goes_on {
            format!(
                "{what} and goes on after you close. Its result will be here when you open \
                 {project} again."
            )
        } else {
            format!("{what}. Closing stops it, and it will need to run again.")
        }
    }
}

/// Tracked where it is read in a view.
pub fn at_work(q: &Quick) -> Option<AtWork> {
    let label = |id: GuidedStepId| match &q.analysis {
        Some(analysis) => id.label_in(analysis.kind),
        None => id.label(),
    };
    let Some(work) = q.work.as_ref().filter(|work| work.session.is_some()) else {
        // Run was pressed and R or Python is only starting: nobody else
        // knows of it yet, unless it was on an agent's card.
        let waits = q.rerun.as_ref().filter(|_| q.busy.is_some());
        if let Some((waits, step)) = waits.and_then(|waits| Some((waits, waits.step?))) {
            return Some(AtWork {
                name: label(step).into(),
                step: true,
                goes_on: waits.goes_on,
            });
        }
        // A typed table's comparison and a figure page say so themselves.
        let compares = q.measure.as_ref().filter(|(_, ui)| ui.running.get());
        let words = compares.and_then(|(name, _)| {
            let table = q.card.tables.iter().find(|table| table.name == *name)?;
            table
                .measure
                .as_ref()
                .map(crate::quick::measure::running_words)
        });
        let draws = q.page.as_ref().is_some_and(|(_, ui)| ui.running.get());
        let name = plain(words.or(draws.then_some("Drawing the page…"))?);
        return Some(AtWork {
            name: name.into(),
            step: false,
            goes_on: false,
        });
    };
    let step = work.step.filter(|_| work.kind.is_step());
    Some(AtWork {
        name: step.map_or(work.name(), label).to_string(),
        step: step.is_some(),
        goes_on: work.carried,
    })
}

/// The step list's line for the step that runs: "Running", then " · 1m
/// 12s" once its time shows (`look::motion::time_since`).
pub const RUNNING: &str = "Running";

/// Whether the Guide is at work: a run, or a step's save.
pub fn working(q: &Quick) -> bool {
    q.busy.is_some() || q.guide_draft.is_some()
}

/// After every change to the session (`update_quick`): work that belongs
/// to no step (R starting, gene symbols, the report) starts when the Guide
/// turns busy and ends when it isn't. A step's work is ended by its run
/// (`guided_run`), since its next run follows a moment later; and Stop
/// asked goes with the work it asked about.
pub fn follow_busy(q: &mut Quick, now_ms: i64) {
    let working = working(q);
    match &q.work {
        None if working => {
            q.work = Some(Work {
                step: None,
                started_ms: now_ms,
                words: q.busy.clone().unwrap_or_default(),
                session: None,
                kind: StepRunKind::Step,
                carried: false,
                first: false,
            });
        }
        Some(work) if !working && work.step.is_none() => q.work = None,
        _ => {}
    }
    if q.work.as_ref().is_none_or(|work| !work.stoppable()) && q.stop == Stop::Asked {
        q.stop = Stop::No;
    }
    if q.work.is_none() {
        q.phase = None;
    }
}

/// The step that runs now, from the Guide's own runs (not the reads' or
/// images' jobs), with when it started.
pub fn running_step(q: &Quick) -> Option<(GuidedStepId, i64)> {
    let work = q.work.as_ref()?;
    Some((work.step?, work.started_ms))
}

#[cfg(test)]
mod tests {
    use super::super::stopped::Rerun;
    use super::*;
    use nsh_core::prelude::{IntoElement, component, text, untracked};
    use proptest::prelude::*;

    #[test]
    fn a_progress_line_is_a_phase() {
        assert_eq!(
            progress_phase("SANDHILL_QUICK_PROGRESS 9 14 Choosing a resolution\n"),
            Some(Phase::new("Choosing a resolution", 9, 14))
        );
        // The last one in a piece of output.
        assert_eq!(
            progress_phase(
                "Choosing a resolution: 1 of 14 tried…\nSANDHILL_QUICK_PROGRESS 1 14 Choosing a resolution\n\
                 SANDHILL_QUICK_PROGRESS 2 14 Choosing a resolution\nChoosing a resolution: 2 of 14 tried…\n"
            ),
            Some(Phase::new("Choosing a resolution", 2, 14))
        );
        for bad in [
            "",
            "Choosing a resolution: 9 of 14 tried…",
            "SANDHILL_QUICK_PROGRESS 15 14 Too many",
            "SANDHILL_QUICK_PROGRESS 0 0 Nothing",
            "SANDHILL_QUICK_PROGRESS 3 4",
            "SANDHILL_QUICK_PROGRESS -1 4 Negative",
            "SANDHILL_QUICK_PROGRESSX 1 4 Joined",
            "SANDHILL_QUICK_abc:{\"facts\":{}}",
        ] {
            assert_eq!(progress_phase(bad), None, "{bad:?}");
        }
        let phase = Phase::new("Choosing a resolution", 9, 14);
        assert_eq!(phase.count(), "9 of 14");
        assert!(phase.goes_on_in("Choosing a resolution: 10 of 14 tried…"));
        assert!(!phase.goes_on_in("Checking shuffled data: 1 of 14 tried…"));
    }

    fn work(step: Option<GuidedStepId>, kind: StepRunKind, words: &str) -> Work {
        Work {
            step,
            started_ms: 0,
            words: words.into(),
            session: Some("s".into()),
            kind,
            carried: true,
            first: false,
        }
    }

    /// Stop asks with the work's own words, and says what it leaves.
    #[test]
    fn stop_asks_with_the_works_own_words() {
        let changed = Some(GuidedStepId::Changed);
        let asks = |kind, words, first| {
            let mut work = work(changed, kind, words);
            work.first = first;
            work.stop_question()
        };
        let step = |words| asks(StepRunKind::Step, words, false);
        assert_eq!(
            step("Finding changed genes…"),
            "Stop finding changed genes? It will need to run again."
        );
        assert_eq!(
            step("Drawing the plot..."),
            "Stop drawing the plot? It will need to run again."
        );
        assert_eq!(step(""), "Stop this step? It will need to run again.");
        assert_eq!(
            asks(StepRunKind::Step, "Drawing the plots…", true),
            "Stop drawing the plots? Its new tables stay, and its figures can be drawn later."
        );
        assert_eq!(
            asks(
                StepRunKind::Cutoffs,
                "Updating changed genes and figures…",
                false
            ),
            "Stop updating changed genes and figures? The cutoffs and the figures stay as they \
             are."
        );
        let again = "Stop drawing the figures again? Those not drawn yet stay as they are.";
        let counted = "Drawing the figures again: 2 of 3…";
        assert_eq!(asks(StepRunKind::Cutoffs, counted, true), again);
        assert_eq!(asks(StepRunKind::Redraw, counted, false), again);
        assert_eq!(
            asks(
                StepRunKind::Missing,
                "Drawing the missing figures: 2 of 3…",
                false
            ),
            "Stop drawing the missing figures? Those drawn by then stay."
        );
        assert_eq!(
            asks(StepRunKind::Figure, "Drawing Signal at KLK3…", false),
            "Stop drawing Signal at KLK3? It won’t be kept."
        );
    }

    #[test]
    fn closing_names_what_runs_in_the_guides_session() {
        let runs = |step, session: Option<&str>, words: &str, carried| {
            at_work(&Quick {
                work: Some(Work {
                    step,
                    started_ms: 0,
                    words: words.into(),
                    session: session.map(str::to_owned),
                    kind: StepRunKind::Step,
                    carried,
                    first: false,
                }),
                ..Quick::default()
            })
        };
        let work = |step, session, words| runs(step, session, words, false);
        let quality = Some(GuidedStepId::Quality);
        assert_eq!(
            runs(quality, Some("s"), "Checking…", true)
                .unwrap()
                .closing("PBMC"),
            "Quality check is running and goes on after you close. Its result will be here when \
             you open PBMC again."
        );
        let reads = "Reading the Cell Ranger matrices…";
        assert_eq!(
            runs(None, Some("s"), reads, true).unwrap().closing("PBMC"),
            "Sandhill is reading the Cell Ranger matrices and goes on after you close. Its \
             result will be here when you open PBMC again."
        );
        // An explored table's.
        let genes = work(None, Some("s"), "Finding changed genes…").unwrap();
        assert_eq!(genes.name, "Finding changed genes");
        assert_eq!(
            genes.closing("PBMC"),
            "Sandhill is finding changed genes. Closing stops it, and it will need to run again."
        );
        // What is changed after a step's run isn't the step.
        let drawing = Quick {
            work: Some(super::tests::work(
                None,
                StepRunKind::Redraw,
                "Drawing the figures again: 2 of 3…",
            )),
            ..Quick::default()
        };
        assert_eq!(
            at_work(&drawing).unwrap().closing("PBMC"),
            "Sandhill is drawing the figures again and goes on after you close. Its result will \
             be here when you open PBMC again."
        );
        // The report's writing goes on; R starting and tables being read
        // are no loss.
        assert_eq!(work(Some(GuidedStepId::Report), None, "Writing…"), None);
        assert_eq!(work(None, None, "Reading your tables…"), None);
        assert_eq!(at_work(&Quick::default()), None);
        // But a step that waits for R to start is lost with the window,
        // unless the background program has it from an agent's card.
        let waits = |busy: Option<&str>| Quick {
            busy: busy.map(Into::into),
            rerun: Some(Rerun::new(Some(GuidedStepId::CompareGroups), |_| ())),
            ..Quick::default()
        };
        let mut approved = waits(Some("Starting R…"));
        approved.rerun.as_mut().unwrap().goes_on = true;
        let said = at_work(&approved).unwrap().closing("PBMC");
        assert!(
            said.contains("Compare groups is running and goes on after"),
            "{said}"
        );
        assert_eq!(
            at_work(&waits(Some("Starting R…")))
                .unwrap()
                .closing("PBMC"),
            "Compare groups is running. Closing stops it, and it will need to run again."
        );
        assert_eq!(at_work(&waits(None)), None);
    }

    /// What closing says of a figure page before and while it is drawn.
    #[component]
    fn PageDrawn() -> impl IntoElement {
        let ui = crate::quick::measure::page::PageUi::new();
        let shown = Quick {
            page: Some(("Figure 1".into(), ui)),
            ..Quick::default()
        };
        let said =
            || untracked(|| at_work(&shown)).map_or("nothing".into(), |at| at.closing("PBMC"));
        let before = said();
        ui.running.set(true);
        text(format!("{before}; {}", said()))
    }

    #[test]
    fn closing_names_a_figure_page_being_drawn() {
        let config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<PageDrawn>());
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for_within(
            "text:nothing; Sandhill is drawing the page. Closing stops it, and it will need to \
             run again.",
            std::time::Duration::from_secs(5),
        )
        .unwrap();
    }

    #[test]
    fn only_a_steps_run_in_the_guides_session_can_stop() {
        let changed = Some(GuidedStepId::Changed);
        assert!(work(changed, StepRunKind::Step, "").stoppable());
        assert!(work(None, StepRunKind::Redraw, "").stoppable());
        assert!(!work(None, StepRunKind::Step, "").stoppable());
        let writes = Work {
            session: None,
            ..work(Some(GuidedStepId::Report), StepRunKind::Step, "")
        };
        assert!(!writes.stoppable());
    }

    proptest! {
        /// The reader takes exactly the lines a script prints, whatever
        /// the numbers and name, and nothing past the line's rules.
        #[test]
        fn progress_lines_read_back(
            done in 0..10_000_u64,
            total in 0..10_000_u64,
            name in "[A-Za-z][A-Za-z ,()-]{0,40}[a-z]",
            before in "[^\n]{0,30}",
        ) {
            let line = format!("{PROGRESS} {done} {total} {name}");
            let read = progress_phase(&format!("{before}\n{line}\n"));
            if total > 0 && done <= total {
                prop_assert_eq!(read, Some(Phase::new(name.trim(), done, total)));
            } else {
                prop_assert_eq!(read, None);
            }
        }

        /// Any text at all reads as a phase only with its counts in order.
        #[test]
        fn any_text_gives_a_sound_phase_or_none(text in "\\PC{0,200}") {
            if let Some(phase) = progress_phase(&text) {
                prop_assert!(phase.total > 0 && phase.done <= phase.total);
                prop_assert!(!phase.name.is_empty());
            }
        }
    }
}
