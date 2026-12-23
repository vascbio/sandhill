//! What the Guide is working on now, so people see it is running and not
//! stuck (Juanjose, 2026-12-07, Q925–Q927,
//! `docs/design/done/running-indicator-plan.md`): the work's start (a step's
//! chain of runs keeps its first), Stop asked in the footer's row and then
//! sent, and a counted phase ("Choosing a resolution", 9 of 14) from the
//! scripts' `SANDHILL_QUICK_PROGRESS` lines.

use sandhill_proto::GuidedStepId;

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
    /// Started by the step's own Run, so its time is the step's "last
    /// time"; not for its figures drawn again after Change…
    pub run: bool,
    /// The background program carries it to its end, whether the project
    /// stays open or not (`carried`).
    pub carried: bool,
}

impl Work {
    /// Whether the footer offers Stop: a step's run in the Guide's session.
    pub fn stoppable(&self) -> bool {
        self.step.is_some() && self.session.is_some()
    }
}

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

/// The bulk Guides' Pathways, counted by the app (Q927): one load and one
/// enrichment per comparison.
pub const PATHWAYS_PHASE: &str = "Finding enriched pathways";

/// What a step's requests count by themselves, `done` of them finished:
/// Pathways by the comparisons enriched, when there are two or more (one
/// would be a bar of one).
pub fn counted_phase(
    step: Option<GuidedStepId>,
    requests: &[sandhill_proto::QuickRequest],
    done: usize,
) -> Option<Phase> {
    if step != Some(GuidedStepId::Pathways) {
        return None;
    }
    let enrich = |r: &&sandhill_proto::QuickRequest| {
        matches!(r, sandhill_proto::QuickRequest::Enrich { .. })
    };
    let total = requests.iter().filter(enrich).count() as u64;
    let finished = requests.iter().take(done).filter(enrich).count() as u64;
    (total > 1).then(|| Phase::new(PATHWAYS_PHASE, finished, total))
}

/// The footer's Stop question, from the step's busy line: "Finding changed
/// genes…" asks "Stop finding changed genes? It will need to run again."
pub fn stop_question(words: &str) -> String {
    let what = match lower_first(plain(words)) {
        what if what.is_empty() => "this step".into(),
        what => what,
    };
    format!("Stop {what}? It will need to run again.")
}

/// A busy line without its dots: "Finding changed genes…".
fn plain(words: &str) -> &str {
    words
        .trim()
        .trim_end_matches('…')
        .trim_end_matches("...")
        .trim_end_matches('.')
        .trim()
}

fn lower_first(words: &str) -> String {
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
        run: false,
        carried: false,
    });
}

/// What runs in the Guide's or explored table's own R or Python (Juanjose,
/// 2026-12-23, `docs/design/guide-background-plan.md`): when its project
/// closes or Sandhill quits, it goes on where the background program
/// carries it, and stops otherwise. Not the report or the images' jobs,
/// which always go on, nor the tables being read.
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
        // knows of it yet.
        let waits = q.rerun.as_ref().filter(|_| q.busy.is_some());
        if let Some(step) = waits.and_then(|waits| waits.step) {
            return Some(AtWork {
                name: label(step).into(),
                step: true,
                goes_on: false,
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
    Some(AtWork {
        name: work
            .step
            .map_or(plain(&work.words), |id| label(id))
            .to_string(),
        step: work.step.is_some(),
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
                run: false,
                carried: false,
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

    /// Pathways counts its comparisons: a load and an enrichment each.
    #[test]
    fn pathways_count_the_comparisons_enriched() {
        use sandhill_proto::QuickRequest;
        let load = |name: &str| QuickRequest::Load {
            file: format!("results/{name}.tsv"),
            sheet: None,
            name: name.into(),
        };
        let enrich = |name: &str| QuickRequest::Enrich {
            table: name.into(),
            settings: Box::new(sandhill_proto::QuickEnrichSettings {
                gene: "gene".into(),
                ids: sandhill_proto::GeneIds::Ensembl,
                organism: "human".into(),
                fc: "log2FoldChange".into(),
                padj: "padj".into(),
                pvalue: Some("pvalue".into()),
                cutoffs: sandhill_proto::QuickCutoffs::default(),
                choices: sandhill_proto::QuickEnrichChoices::default(),
                comparison: None,
                object: format!("{name}_go"),
                tables: vec![format!("{name}_go_terms")],
                directory: "results".into(),
                regions: None,
            }),
        };
        let two = vec![
            load("de_tgfb"),
            enrich("de_tgfb"),
            load("de_tgfb_late"),
            enrich("de_tgfb_late"),
        ];
        let at = |done| counted_phase(Some(GuidedStepId::Pathways), &two, done);
        assert_eq!(at(0), Some(Phase::new(PATHWAYS_PHASE, 0, 2)));
        assert_eq!(at(1), Some(Phase::new(PATHWAYS_PHASE, 0, 2)));
        assert_eq!(at(2), Some(Phase::new(PATHWAYS_PHASE, 1, 2)));
        assert_eq!(at(3), Some(Phase::new(PATHWAYS_PHASE, 1, 2)));
        // Another step, or one comparison: nothing to count.
        assert_eq!(counted_phase(Some(GuidedStepId::Changed), &two, 2), None);
        assert_eq!(counted_phase(None, &two, 2), None);
        assert_eq!(
            counted_phase(Some(GuidedStepId::Pathways), &two[..2], 1),
            None
        );
    }

    #[test]
    fn stop_asks_with_the_steps_own_words() {
        assert_eq!(
            stop_question("Finding changed genes…"),
            "Stop finding changed genes? It will need to run again."
        );
        assert_eq!(
            stop_question("Drawing the plot..."),
            "Stop drawing the plot? It will need to run again."
        );
        assert_eq!(
            stop_question("Checking the samples…"),
            "Stop checking the samples? It will need to run again."
        );
        assert_eq!(
            stop_question(""),
            "Stop this step? It will need to run again."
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
                    run: step.is_some(),
                    carried,
                }),
                ..Quick::default()
            })
        };
        let work = |step, session, words| runs(step, session, words, false);
        let quality = Some(GuidedStepId::Quality);
        assert_eq!(
            work(quality, Some("s"), "Checking…")
                .unwrap()
                .closing("PBMC"),
            "Quality check is running. Closing stops it, and it will need to run again."
        );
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
        let genes = work(None, Some("s"), "Finding changed genes…").unwrap();
        assert_eq!(genes.name, "Finding changed genes");
        assert_eq!(
            genes.closing("PBMC"),
            "Sandhill is finding changed genes. Closing stops it, and it will need to run again."
        );
        // The report's writing goes on; R starting and tables being read
        // are no loss.
        assert_eq!(work(Some(GuidedStepId::Report), None, "Writing…"), None);
        assert_eq!(work(None, None, "Reading your tables…"), None);
        assert_eq!(at_work(&Quick::default()), None);
        // But a step that waits for R to start is lost with the window.
        let waits = |busy: Option<&str>| Quick {
            busy: busy.map(Into::into),
            rerun: Some(Rerun::new(Some(GuidedStepId::CompareGroups), |_| ())),
            ..Quick::default()
        };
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
        let work = |step, session: Option<&str>| Work {
            step,
            started_ms: 0,
            words: String::new(),
            session: session.map(str::to_owned),
            run: true,
            carried: false,
        };
        assert!(work(Some(GuidedStepId::Changed), Some("s")).stoppable());
        assert!(!work(None, Some("s")).stoppable());
        assert!(!work(Some(GuidedStepId::Report), None).stoppable());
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
