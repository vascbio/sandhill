//! The last step of a run of several experiments, Experiments, and the
//! "Counted in" line of an experiment's analysis made from it
//! (`docs/design/experiment-groups-plan.md`, sections 3.4 and 5; drawn in
//! `docs/design/ui/experiment-groups/`). The pages are drawn from plain
//! values, with what each button does given by the caller, so every state
//! is drawn in the tests without a window; the workbench's side asks the
//! background program to make, move and rename.

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, CountedIn, GuidedOutcome, ReadsExperiments, ReadsRunState, ReadsSampleProgress,
};

mod phase_three;
pub use phase_three::{PlanPanel, SimilarityPanel};

use super::view::{
    Act, act, cell, cell_text, footer_bar, growing_table, long_cell, mark_line, muted,
    scrolling_table, table_box, table_row, title,
};
use crate::look::{self, columns::cut_text};
use crate::quick::guided::copying::typed;
use crate::quick::guided::view::{column, prose};
use crate::quick::view::{field, gp, small_button};
use crate::welcome::widgets::{self, Kind};
use crate::workbench::Workbench;

/// The step's explanation.
pub const EXPLANATION: &str = "Each experiment becomes its own Bulk RNA-seq analysis, with its own groups, changed genes, pathways and report. Its counts are added up from its own samples only, the same as counting it alone.";

/// What the Experiments step shows.
pub struct ExperimentsPage<'a> {
    /// The step's facts, once read.
    pub state: Option<&'a Result<ReadsExperiments, String>>,
    /// Counting has ended and its counts are the analysis's.
    pub counted: bool,
    /// Make, Move or Rename is on its way.
    pub sending: bool,
    pub error: Option<&'a str>,
    /// The experiment whose new name is typed in its row.
    pub renaming: Option<&'a str>,
    /// The sample whose new experiment's name is typed.
    pub naming_for: Option<&'a str>,
    pub text: Signal<String>,
    pub plan: Option<&'a PlanPanel>,
    pub similarity: Option<&'a SimilarityPanel>,
}

pub struct ExperimentsActions {
    pub make: Rc<dyn Fn(Vec<String>)>,
    /// Opens a made analysis's folder.
    pub open: Rc<dyn Fn(String)>,
    /// An experiment's arrow (none: the samples in no experiment).
    pub menu: Rc<dyn Fn(Option<String>)>,
    /// The typed name, with Return.
    pub named: Act,
    pub cancel: Act,
    pub into_plan: Rc<dyn Fn(String)>,
    pub choose_plan: Rc<dyn Fn(usize)>,
    pub confirm_plan: Act,
    pub close_plan: Act,
    pub toggle_similarity: Act,
    pub similarity_page: Rc<dyn Fn(usize, usize)>,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The experiments with counted samples whose analysis isn't there.
pub fn to_make(state: &ReadsExperiments) -> Vec<String> {
    state
        .experiments
        .iter()
        .filter(|e| !e.samples.is_empty() && (e.analysis.is_none() || e.analysis_missing))
        .map(|e| e.name.clone())
        .collect()
}

/// The folders of the experiments' analyses that are there.
pub fn made_folders(state: &ReadsExperiments) -> Vec<String> {
    state
        .experiments
        .iter()
        .filter(|e| !e.analysis_missing)
        .filter_map(|e| e.analysis.clone())
        .collect()
}

/// Two spellings of one folder, as the daemon and the tabs give them.
pub fn same_folder(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// The words for a sample most like another experiment's samples.
pub fn unlike_line(sample: &str, experiment: Option<&str>, like: &str) -> String {
    match experiment {
        Some(own) => format!(
            "{sample}’s counts are most like {like}’s samples, not {own}’s: it may be in the wrong experiment. {own}’s arrow moves it."
        ),
        None => format!("{sample}’s counts are most like {like}’s samples."),
    }
}

/// The two lines heading the step, from the run's counts, and a line for
/// an experiment with one group.
fn lines(state: &ReadsExperiments) -> Vec<View> {
    let mut out = Vec::new();
    if state.compared {
        if state.unlike.is_empty() {
            out.push(
                mark_line(
                    GuidedOutcome::Pass,
                    "Each sample’s counts are most like the other samples of its experiment.",
                    false,
                )
                .test_id("experiments-alike"),
            );
        }
        for unlike in &state.unlike {
            out.push(
                mark_line(
                    GuidedOutcome::Warning,
                    unlike_line(&unlike.sample, unlike.experiment.as_deref(), &unlike.like),
                    true,
                )
                .test_id("experiments-unlike"),
            );
        }
    }
    if state.outside.is_empty() {
        out.push(
            mark_line(
                GuidedOutcome::Pass,
                "Every counted sample is in an experiment.",
                false,
            )
            .test_id("experiments-all-in"),
        );
    } else {
        let n = state.outside.len();
        out.push(
            mark_line(
                GuidedOutcome::Warning,
                format!(
                    "{} in no experiment: {}. {} counted in this run and {} in no analysis.",
                    plural(n, "sample is", "samples are"),
                    state.outside.join(", "),
                    if n == 1 { "It is" } else { "They are" },
                    if n == 1 { "goes" } else { "go" },
                ),
                true,
            )
            .test_id("experiments-outside"),
        );
    }
    for experiment in state.experiments.iter().filter(|e| e.groups == Some(1)) {
        out.push(mark_line(
            GuidedOutcome::Warning,
            format!(
                "{} has one group: Find changed genes needs two.",
                experiment.name
            ),
            true,
        ));
    }
    out
}

fn heading(label: &str) -> Text {
    cell_text(label.to_string()).font_weight(FontWeight::SEMIBOLD)
}

fn header_cell(width: f32, label: &str) -> View {
    cell(width).child(heading(label))
}

/// The name cell: the arrow, or the field while a name is typed: the
/// experiment's new name (Rename…), or a new experiment for one of its
/// samples (New Experiment…).
fn name_cell(
    page: &ExperimentsPage,
    a: &ExperimentsActions,
    width: f32,
    name: Option<&str>,
    samples: &[String],
    id: &str,
) -> View {
    let typing = if name.is_some() && page.renaming == name {
        Some(format!("New name for {}", name.unwrap_or_default()))
    } else {
        page.naming_for
            .filter(|sample| samples.iter().any(|s| s == sample))
            .map(|sample| format!("New experiment for {sample}"))
    };
    if let Some(label) = typing {
        let (done, cancel) = (a.named.clone(), a.cancel.clone());
        return cell(width).child(
            view()
                .child(widgets::on_escape(
                    field(page.text, "")
                        .w(px(width - look::GAP_6))
                        .label(label)
                        .test_id("experiments-name-field")
                        .on_submit(move |_: &str| done()),
                    move || cancel(),
                ))
                .child(typed(page.text)),
        );
    }
    let open = a.menu.clone();
    let owned = name.map(str::to_owned);
    cell(width).child(crate::quick::samples::view::caret_button(
        name.unwrap_or("In no experiment"),
        page.counted && !page.sending,
        width - look::GAP_8,
        id,
        move || open(owned.clone()),
    ))
}

fn table(page: &ExperimentsPage, state: &ReadsExperiments, a: &ExperimentsActions) -> View {
    let p = gp();
    let h = look::row();
    // Once some are made, an experiment added later is made from its row.
    let some_made = state
        .experiments
        .iter()
        .any(|e| e.analysis.is_some() && !e.analysis_missing);
    use look::columns::{column as fits, words};
    let experiments = &state.experiments;
    let outside = (!state.outside.is_empty()).then_some("In no experiment");
    let name_w = fits("Experiment")
        .holds(crate::quick::samples::view::caret_button_width(
            (experiments.iter().map(|e| e.name.as_str())).chain(outside),
        ))
        .least(h * 5.5)
        .width()
        + look::GAP_2;
    let n_w = fits("Samples")
        .digits(experiments.iter().map(|e| e.samples.len().to_string()))
        .digits([state.outside.len().to_string()])
        .least(h * 2.6)
        .width();
    let names_w = h * 13.0;
    let names_whole = fits("Their names")
        .words(experiments.iter().map(|e| e.samples.join(", ")))
        .words([state.outside.join(", ")])
        .least(names_w)
        .width();
    // An analysis with Open, or how it stands with its buttons.
    let made = |e: &sandhill_proto::ReadsExperiment| {
        let button = widgets::row_button_width;
        let can_make = page.counted && !e.samples.is_empty();
        let into_plan = if can_make {
            look::GAP_4 + button("Into the Plan…")
        } else {
            0.0
        };
        match (&e.analysis, e.analysis_missing) {
            (Some(_), false) => words().width(&e.folder_name).ceil() + look::GAP_8 + button("Open"),
            (Some(_), true) => {
                words().width("Deleted").ceil() + look::GAP_8 + button("Make Again") + into_plan
            }
            (None, _) if can_make && some_made => button("Make Analysis") + into_plan,
            (None, _) if can_make => into_plan,
            (None, _) => words().width("After counting"),
        }
    };
    let made_w = (experiments.iter())
        .fold(fits("Analysis").words(["In no analysis"]), |column, e| {
            column.holds(made(e))
        })
        .least(h * 8.0)
        .width();
    let mut table = table_box().test_id("experiments-table").child(
        table_row(true, false)
            .child(header_cell(name_w, "Experiment"))
            .child(header_cell(n_w, "Samples"))
            .child(long_cell(names_w, view().child(heading("Their names"))))
            .child(header_cell(made_w, "Analysis")),
    );
    for (ix, experiment) in state.experiments.iter().enumerate() {
        let mut analysis = match (&experiment.analysis, experiment.analysis_missing) {
            (Some(folder), false) => {
                let (open, folder) = (a.open.clone(), folder.clone());
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(cell_text(experiment.folder_name.clone()).min_w(px(0.0)))
                    .child(
                        small_button("Open", Kind::Plain, true, move || open(folder.clone()))
                            .test_id(&format!("experiments-open-{ix}")),
                    )
            }
            (Some(_), true) => {
                let (make, name) = (a.make.clone(), experiment.name.clone());
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(cell_text("Deleted").text_color(p.muted))
                    .child(
                        small_button(
                            "Make Again",
                            Kind::Plain,
                            page.counted && !page.sending,
                            move || make(vec![name.clone()]),
                        )
                        .test_id(&format!("experiments-again-{ix}")),
                    )
            }
            (None, _) if page.counted && !experiment.samples.is_empty() && some_made => {
                let (make, name) = (a.make.clone(), experiment.name.clone());
                view().child(
                    small_button("Make Analysis", Kind::Plain, !page.sending, move || {
                        make(vec![name.clone()])
                    })
                    .test_id(&format!("experiments-make-{ix}")),
                )
            }
            (None, _) if page.counted && !experiment.samples.is_empty() => view(),
            (None, _) => view().child(cell_text("After counting").text_color(p.muted)),
        };
        if page.counted
            && !experiment.samples.is_empty()
            && (experiment.analysis.is_none() || experiment.analysis_missing)
        {
            let (choose, name) = (a.into_plan.clone(), experiment.name.clone());
            analysis = view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(analysis)
                .child(
                    small_button("Into the Plan…", Kind::Plain, !page.sending, move || {
                        choose(name.clone())
                    })
                    .test_id(&format!("experiment-into-plan-{ix}")),
                );
        }
        table = table.child(
            table_row(false, ix % 2 == 1)
                .test_id(&format!("experiments-row-{ix}"))
                .child(name_cell(
                    page,
                    a,
                    name_w,
                    Some(&experiment.name),
                    &experiment.samples,
                    &format!("experiments-name-{ix}"),
                ))
                .child(
                    cell(n_w).child(cell_text(experiment.samples.len().to_string()).tabular_nums()),
                )
                .child(long_cell(
                    names_w,
                    cut_text(experiment.samples.join(", "), |t| t),
                ))
                .child(cell(made_w).child(analysis)),
        );
    }
    if !state.outside.is_empty() {
        let ix = state.experiments.len();
        table = table.child(
            table_row(false, ix % 2 == 1)
                .test_id("experiments-row-outside")
                .child(name_cell(
                    page,
                    a,
                    name_w,
                    None,
                    &state.outside,
                    "experiments-name-outside",
                ))
                .child(cell(n_w).child(cell_text(state.outside.len().to_string()).tabular_nums()))
                .child(long_cell(
                    names_w,
                    cut_text(state.outside.join(", "), |t| t),
                ))
                .child(cell(made_w).child(cell_text("In no analysis").text_color(p.muted))),
        );
    }
    let whole = name_w + n_w + names_whole + made_w;
    growing_table(table, whole - names_whole + names_w, whole)
}

/// The step's page.
pub fn body(page: &ExperimentsPage, a: &ExperimentsActions) -> View {
    let mut page_view = column()
        .test_id("experiments-page")
        .child(title("Experiments"))
        .child(prose(EXPLANATION));
    let state = match page.state {
        None => return page_view.child(muted("Reading the experiments…")),
        Some(Err(error)) => {
            return page_view.child(mark_line(GuidedOutcome::Fail, error.clone(), true));
        }
        Some(Ok(state)) => state,
    };
    if page.counted {
        page_view = page_view.children(lines(state));
    } else {
        page_view = page_view.child(muted(
            "Each experiment’s analysis is made once counting ends; the lines on how alike the samples’ counts are come then too.",
        ));
    }
    if let Some(error) = page.error {
        page_view = page_view.child(
            mark_line(GuidedOutcome::Fail, error.to_string(), true).test_id("experiments-error"),
        );
    }
    page_view = page_view.child(table(page, state, a));
    if let Some(panel) = page.plan {
        page_view = page_view.child(phase_three::plan_panel(panel, a));
    }
    if page.counted {
        page_view = page_view.child(phase_three::similarity_panel(page.similarity, a));
    }
    page_view
        .child(muted("An experiment’s arrow renames it or moves one of its samples. Experiments that share their controls belong together."))
}

/// The step's footer: Make the 3 Analyses, then how many were made.
pub fn footer(page: &ExperimentsPage, a: &ExperimentsActions) -> View {
    let p = gp();
    let Some(Ok(state)) = page.state else {
        return footer_bar(None, "Reading the experiments…".into(), Vec::new());
    };
    if !page.counted {
        return footer_bar(
            None,
            "Each experiment’s analysis is made once counting ends.".into(),
            Vec::new(),
        );
    }
    let counted: usize = state
        .experiments
        .iter()
        .map(|e| e.samples.len())
        .sum::<usize>()
        + state.outside.len();
    let with_samples = state
        .experiments
        .iter()
        .filter(|e| !e.samples.is_empty())
        .count();
    let left = to_make(state);
    if page.sending {
        return footer_bar(
            Some((super::view::SPINNER, p.muted)),
            "Making the analyses…".into(),
            Vec::new(),
        );
    }
    if left.is_empty() {
        let made = with_samples;
        return footer_bar(
            Some(("step.done", p.ok)),
            format!("{} ready.", plural(made, "analysis", "analyses")),
            Vec::new(),
        );
    }
    let label = if left.len() == 1 {
        "Make the Analysis".to_string()
    } else {
        format!("Make the {} Analyses", left.len())
    };
    let make = a.make.clone();
    footer_bar(
        None,
        format!(
            "{} counted, in {}.",
            plural(counted, "sample", "samples"),
            plural(with_samples, "experiment", "experiments")
        ),
        vec![
            small_button(&label, Kind::Primary, true, move || make(left.clone()))
                .test_id("experiments-make"),
        ],
    )
}

// ---- An experiment's analysis made from a run ------------------------------

/// "Counted in Run 2026-12-15, with 10 samples of 2 other experiments;
/// these 6 samples’ counts were added up on their own."
pub fn counted_words(counted_in: &CountedIn, samples: usize) -> String {
    let these = if samples == 1 {
        "this sample’s counts were added up on its own".to_string()
    } else {
        format!("these {samples} samples’ counts were added up on their own")
    };
    format!(
        "Counted in {}, with {} of {} other {}; {these}.",
        counted_in.run_name,
        plural(counted_in.other_samples, "sample", "samples"),
        counted_in.other_experiments,
        if counted_in.other_experiments == 1 {
            "experiment"
        } else {
            "experiments"
        },
    )
}

/// The line with Open the Run, while the run is where it was.
pub fn counted_line(counted_in: &CountedIn, samples: usize, open_run: Option<Act>) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .test_id("counted-in")
        .child(
            view().flex_1().min_w(px(0.0)).child(
                crate::quick::view::line(counted_words(counted_in, samples), p.muted)
                    .max_w(|| px(look::reading_measure())),
            ),
        )
        .children(open_run.map(|open| {
            view().flex_shrink_0().child(
                small_button("Open the Run", Kind::Plain, true, act(&open))
                    .test_id("counted-in-open-run"),
            )
        }))
}

fn percent(n: Option<f64>) -> String {
    n.map_or_else(|| "–".into(), |n| format!("{n:.1}%"))
}

fn reads(n: Option<u64>) -> String {
    n.map_or_else(
        || "–".into(),
        |n| format!("{:.1} million", n as f64 / 1_000_000.0),
    )
}

/// Count the reads in an experiment's analysis: done in the run, with its
/// samples as counted there.
pub fn counted_body(
    counted_in: &CountedIn,
    state: Option<&ReadsRunState>,
    open_run: Option<Act>,
) -> View {
    let rows: &[ReadsSampleProgress] = state.map_or(&[], |s| s.samples.as_slice());
    // Made from the full pipeline's counts: the share STAR aligned to one
    // place, as the pipeline's own page shows it.
    let pipeline = from_pipeline(state);
    let h = look::row();
    use look::columns::column as fits;
    let library =
        |row: &ReadsSampleProgress| row.library_type.clone().unwrap_or_else(|| "–".into());
    let counted_heading = if pipeline { "Aligned" } else { "Counted" };
    let name_w = fits("Sample")
        .words(rows.iter().map(|r| &r.name))
        .least(h * 6.0)
        .width();
    let reads_w = fits("Reads")
        .digits(rows.iter().map(|r| reads(r.reads)))
        .least(h * 4.5)
        .width();
    let counted_w = fits(counted_heading)
        .digits(rows.iter().map(|r| percent(r.percent_counted)))
        .least(h * 3.5)
        .width();
    let type_w = fits("Library type")
        .words(rows.iter().map(library))
        .least(h * 4.0)
        .width();
    let mut table = table_box().test_id("counted-in-samples").child(
        table_row(true, false)
            .child(header_cell(name_w, "Sample"))
            .child(header_cell(reads_w, "Reads"))
            .child(header_cell(counted_w, counted_heading))
            .child(header_cell(type_w, "Library type")),
    );
    for (ix, row) in rows.iter().enumerate() {
        table = table.child(
            table_row(false, ix % 2 == 1)
                .child(cell(name_w).child(cell_text(row.name.clone())))
                .child(cell(reads_w).child(cell_text(reads(row.reads)).tabular_nums()))
                .child(
                    cell(counted_w).child(cell_text(percent(row.percent_counted)).tabular_nums()),
                )
                .child(cell(type_w).child(cell_text(library(row)))),
        );
    }
    column()
        .test_id("counted-in-page")
        .child(title("Count the reads"))
        .child(counted_line(counted_in, rows.len(), open_run))
        .child(scrolling_table(
            table,
            name_w + reads_w + counted_w + type_w,
        ))
        .child(muted(if pipeline {
            format!(
                "The FASTQ files stay where they were, and the run keeps its counting and the full pipeline’s alignments. This analysis has its own copies of these samples’ Salmon results and quality measurements, and {} adds them up again.",
                "add-up-counts.sh"
            )
        } else {
            format!(
                "The FASTQ files stay where they were, and the run keeps its counting. This analysis has its own copies of these samples’ Salmon results, and {} adds them up again.",
                "add-up-counts.sh"
            )
        }))
}

/// An experiment's analysis made from the full pipeline's counts.
pub fn from_pipeline(state: Option<&ReadsRunState>) -> bool {
    state.is_some_and(|s| {
        s.counted_in.is_some() && s.counts.as_deref() == Some(sandhill_proto::PIPELINE_COUNTS)
    })
}

/// Its footer: done, and on to Read quality.
pub fn counted_footer(counted_in: &CountedIn, next: Act) -> View {
    footer_bar(
        Some(("step.done", gp().ok)),
        format!("Counted in {}", counted_in.run_name),
        vec![small_button("Continue", Kind::Primary, true, act(&next)).test_id("guided-continue")],
    )
}

// ---- The workbench's side ---------------------------------------------------

impl Workbench {
    /// Reads the run's Experiments step from the background program.
    pub fn experiments_load(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let call = daemon.call::<ReadsExperiments>(Call::ReadsExperiments {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let result = call.await.map_err(|error| format!("{error:#}"));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.guide.reads.update(|r| r.experiments = Some(result));
        });
    }

    /// Make the Analyses, Make Again, Move to… and Rename… all answer with
    /// the step's facts; the record is read again for the step's mark.
    fn experiments_send(&self, call: Call) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.reads.update(|r| {
            r.experiments_sending = true;
            r.experiments_error = None;
        });
        let sent = daemon.call::<ReadsExperiments>(call);
        let wb = self.clone();
        self.task(async move {
            let sent = sent.await;
            // The record is read once the change is saved: a call is sent
            // as soon as it is made.
            let read = daemon
                .call::<sandhill_proto::GuidedAnalysis>(Call::GuidedRead {
                    project: project.clone(),
                })
                .await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if let Ok(state) = &sent {
                wb.experiments_reread_made(state);
            }
            wb.guide.reads.update(|r| {
                r.experiments_sending = false;
                match sent {
                    Ok(state) => {
                        r.experiments = Some(Ok(state));
                        r.experiment_plan = None;
                        r.similarity = Default::default();
                    }
                    Err(error) => r.experiments_error = Some(format!("{error:#}")),
                }
            });
            wb.sc_load_record(read);
        });
    }

    /// Move to…, Rename… and Make Again change the experiments' analyses
    /// too: one open in another tab reads its record again, so its steps
    /// show what went out of date. Not one running a step: it reads its
    /// record when the step ends.
    fn experiments_reread_made(&self, state: &ReadsExperiments) {
        let folders = made_folders(state);
        for (other, host, path) in crate::devices::devices().projects_open() {
            if host != self.host
                || !folders.iter().any(|f| same_folder(f, &path))
                || other.with_quick_untracked(|q| q.busy.is_some()) != Some(false)
            {
                continue;
            }
            let Some(daemon) = other.daemon() else {
                continue;
            };
            let read = daemon.call::<sandhill_proto::GuidedAnalysis>(Call::GuidedRead {
                project: path.clone(),
            });
            let wb = other.clone();
            other.task(async move {
                let read = read.await;
                if wb.project_path().as_deref() == Some(&path) {
                    wb.sc_load_record(read);
                }
            });
        }
    }

    pub fn experiments_make(&self, experiments: Vec<String>) {
        let Some(project) = self.project_path() else {
            return;
        };
        self.experiments_send(Call::MakeExperimentAnalyses {
            project,
            experiments,
        });
    }

    pub fn experiments_move(&self, sample: String, to: Option<String>) {
        let Some(project) = self.project_path() else {
            return;
        };
        self.experiments_send(Call::MoveExperimentSample {
            project,
            sample,
            to,
        });
    }

    /// Opens another analysis of this device in the main window.
    pub fn experiments_open(&self, folder: String) {
        crate::shell::open_project(&self.host, &folder);
    }

    /// An experiment's arrow: Rename…, then each sample's Move to.
    pub fn experiments_menu(&self, experiment: Option<String>) {
        let Some(Ok(state)) = self.guide.reads.with_untracked(|r| r.experiments.clone()) else {
            return;
        };
        let names: Vec<String> = state.experiments.iter().map(|e| e.name.clone()).collect();
        let samples: Vec<String> = match &experiment {
            Some(name) => state
                .experiments
                .iter()
                .find(|e| e.name == *name)
                .map(|e| e.samples.clone())
                .unwrap_or_default(),
            None => state.outside.clone(),
        };
        let mut menu = Vec::new();
        if let Some(name) = &experiment {
            let (wb, name) = (self.clone(), name.clone());
            menu.push(MenuItem::new("Rename…").on_select(move || {
                wb.guide.reads_text.set(name.clone());
                wb.guide.reads.update(|r| {
                    r.renaming_experiment = Some(name.clone());
                    r.experiment_for = None;
                });
            }));
            menu.push(MenuItem::separator());
        }
        for sample in samples {
            let mut moves = Vec::new();
            for other in names.iter().filter(|n| Some(*n) != experiment.as_ref()) {
                let (wb, sample, other) = (self.clone(), sample.clone(), other.clone());
                moves.push(
                    MenuItem::new(other.as_str()).on_select(move || {
                        wb.experiments_move(sample.clone(), Some(other.clone()))
                    }),
                );
            }
            if !moves.is_empty() {
                moves.push(MenuItem::separator());
            }
            let (wb, named) = (self.clone(), sample.clone());
            moves.push(MenuItem::new("New Experiment…").on_select(move || {
                wb.guide.reads_text.set(String::new());
                wb.guide.reads.update(|r| {
                    r.experiment_for = Some(named.clone());
                    r.renaming_experiment = None;
                });
            }));
            if experiment.is_some() {
                let (wb, sample) = (self.clone(), sample.clone());
                moves.push(
                    MenuItem::new("Not in an Experiment")
                        .on_select(move || wb.experiments_move(sample.clone(), None)),
                );
            }
            menu.push(MenuItem::submenu(format!("Move {sample} to"), moves));
        }
        drop(popup_menu(menu));
    }

    /// The typed name, for Rename… or a sample's New Experiment….
    pub fn experiments_named(&self) {
        let name = self.guide.reads_text.get_untracked().trim().to_string();
        let (renaming, for_sample) = self
            .guide
            .reads
            .with_untracked(|r| (r.renaming_experiment.clone(), r.experiment_for.clone()));
        self.experiments_cancel();
        if name.is_empty() {
            return;
        }
        let Some(project) = self.project_path() else {
            return;
        };
        if let Some(from) = renaming {
            self.experiments_send(Call::RenameExperiment {
                project,
                from,
                to: name,
            });
        } else if let Some(sample) = for_sample {
            self.experiments_move(sample, Some(name));
        }
    }

    pub fn experiments_cancel(&self) {
        self.guide.reads.update(|r| {
            r.renaming_experiment = None;
            r.experiment_for = None;
        });
    }
}
