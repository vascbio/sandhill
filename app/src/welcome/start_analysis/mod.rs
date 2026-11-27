//! Start → Start an Analysis (Juanjose, 2026-11-21;
//! `docs/design/guided-analysis-plan.md`, section 3.1), ported from
//! `app/src/welcome/start_screen/start_analysis.rs`: "What do you have?",
//! then, for data from the user's own experiment, the kind, the files, and a
//! name and place. Create makes the folder (with links to the files, not
//! copies: `docs/design/analysis-links-plan.md`) and opens it in a project
//! window, where the Guide takes over at its first step, the samples.
//!
//! A study in GEO is `geo` (its own stages, drawn in this page's place while
//! they show).

pub mod geo;

use std::path::Path;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, GuidedKind};

use super::widgets::{self, Kind, Size, wp};
use super::{Page, Welcome, base_name};
use crate::look;

/// Where the page is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// What do you have?
    #[default]
    Question,
    /// The kind of experiment.
    Kind,
    /// The experiment's inputs and an optional sample sheet.
    Files,
    /// The analysis's name and the folder it goes in.
    Place,
}

impl Stage {
    pub fn from_name(name: &str) -> Option<Stage> {
        Some(match name {
            "question" => Stage::Question,
            "kind" => Stage::Kind,
            "files" => Stage::Files,
            "place" => Stage::Place,
            _ => return None,
        })
    }
}

/// The page's state: it lasts while the app runs, so leaving the page and
/// coming back keeps what was chosen, as today's does.
#[derive(Clone, Copy)]
pub struct Setup {
    pub stage: Signal<Stage>,
    pub kind: Signal<GuidedKind>,
    pub counts: Signal<Option<String>>,
    pub samples: Signal<Vec<String>>,
    /// The sample whose Remove asks "Remove this sample?" in its row.
    pub removing_sample: Signal<Option<usize>>,
    pub sheet: Signal<Option<String>>,
    /// Where the analysis goes: near the first input at first.
    pub parent: Signal<Option<String>>,
    pub name: Signal<String>,
    pub creating: Signal<bool>,
    pub problem: Signal<Option<String>>,
}

thread_local! {
    static SETUP: std::cell::OnceCell<Setup> = const { std::cell::OnceCell::new() };
    /// The owner the page's work runs under: a button is drawn again (and
    /// its owner dropped) as soon as its label changes, which would end
    /// what it started.
    static OWNER: std::cell::OnceCell<Owner> = const { std::cell::OnceCell::new() };
}

/// Runs `future` for as long as the app runs.
fn task(future: impl std::future::Future<Output = ()> + 'static) {
    OWNER.with(|o| {
        o.get_or_init(Owner::detached).run(|| {
            spawn(future);
        })
    });
}

/// The page's state, made the first time it is asked for.
pub fn setup() -> Setup {
    SETUP.with(|s| {
        // Its own root: the page that first asks is drawn again (and its
        // owner dropped) whenever it changes, and the state outlives it.
        *s.get_or_init(|| {
            Owner::detached().run(|| Setup {
                stage: signal(Stage::default()),
                kind: signal(GuidedKind::BulkRnaseq),
                counts: signal(None),
                samples: signal(Vec::new()),
                removing_sample: signal(None),
                sheet: signal(None),
                parent: signal(None),
                name: signal(String::new()),
                creating: signal(false),
                problem: signal(None),
            })
        })
    })
}

impl Setup {
    /// The experiment's inputs: the count table, or each sample's folder.
    pub fn inputs(&self) -> Vec<String> {
        match self.kind.get_untracked() {
            GuidedKind::BulkRnaseq => self.counts.get_untracked().into_iter().collect(),
            GuidedKind::SingleCell => self.samples.get_untracked(),
        }
    }

    fn has_inputs(&self) -> bool {
        match self.kind.get() {
            GuidedKind::BulkRnaseq => self.counts.with(Option::is_some),
            GuidedKind::SingleCell => self.samples.with(|s| !s.is_empty()),
        }
    }

    /// A kind picked: a different kind (or no files yet) starts the name
    /// and place again.
    pub fn choose_kind(&self, kind: GuidedKind) {
        batch(|| {
            if self.kind.get_untracked() != kind || self.inputs().is_empty() {
                self.parent.set(None);
                self.name.set(String::new());
            }
            self.kind.set(kind);
            self.stage.set(Stage::Files);
        });
    }

    pub fn back(&self, to: Stage) {
        batch(|| {
            self.stage.set(to);
            self.problem.set(None);
            self.removing_sample.set(None);
        });
    }

    /// The count table or the sample sheet, as chosen: tables only.
    pub fn take_table(&self, path: String, sheet: bool) {
        batch(|| {
            if !is_table(&path) {
                self.problem.set(Some(
                    "Choose a table: CSV, TSV, text or Excel, gzipped or not.".into(),
                ));
            } else if sheet {
                self.sheet.set(Some(path));
                self.problem.set(None);
            } else {
                self.counts.set(Some(path));
                self.problem.set(None);
            }
        });
    }

    /// Samples chosen with Add Samples…: Cell Ranger folders or `.h5`
    /// files, each once.
    pub fn add_samples(&self, picked: Vec<String>) {
        let mut samples = self.samples.get_untracked();
        let (problem, _) = add_samples_to(&mut samples, picked, |p| Path::new(p).is_dir());
        batch(|| {
            self.samples.set(samples);
            self.problem.set(problem);
        });
    }

    /// Removes a sample; the first one named the analysis and its place, so
    /// they start again.
    pub fn remove_sample(&self, ix: usize) {
        batch(|| {
            self.samples.update(|s| {
                if ix < s.len() {
                    s.remove(ix);
                }
            });
            self.removing_sample.set(None);
            if ix == 0 {
                self.parent.set(None);
                self.name.set(String::new());
            }
        });
    }

    /// From the files to their name and place, based on the first input.
    pub fn to_place(&self) {
        let inputs = self.inputs();
        let Some(first) = inputs.first() else {
            return;
        };
        let (parent, stem) = place_for(self.kind.get_untracked(), first);
        batch(|| {
            if self.name.get_untracked().trim().is_empty() {
                self.name.set(format!("{stem} analysis"));
            }
            if self.parent.get_untracked().is_none() {
                self.parent.set(parent);
            }
            self.stage.set(Stage::Place);
            self.problem.set(None);
        });
    }

    /// After a creation: back to the question, with nothing chosen.
    fn clear(&self) {
        batch(|| {
            self.stage.set(Stage::Question);
            self.counts.set(None);
            self.samples.set(Vec::new());
            self.removing_sample.set(None);
            self.sheet.set(None);
            self.parent.set(None);
        });
    }
}

/// Whether a file is a table Sandhill reads (`app/src/quick.rs`
/// `is_table`).
pub fn is_table(name: &str) -> bool {
    sandhill_proto::quick_table_stem(name).is_some()
}

/// Adds `picked` to `samples`, and says what wasn't added: one already on
/// the list, or not a folder or `.h5` file. Returns the problem and how
/// many were added.
fn add_samples_to(
    samples: &mut Vec<String>,
    picked: Vec<String>,
    is_dir: impl Fn(&str) -> bool,
) -> (Option<String>, usize) {
    let mut already = 0;
    let mut added = 0;
    let mut wrong = Vec::new();
    for path in picked {
        if samples.contains(&path) {
            already += 1;
        } else if is_dir(&path)
            || Path::new(&path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("h5"))
        {
            samples.push(path);
            added += 1;
        } else {
            wrong.push(base_name(&path).to_string());
        }
    }
    let problem = match (wrong.as_slice(), already) {
        ([], 0) => None,
        ([], 1) => Some("That sample is already on the list.".into()),
        ([], n) => Some(format!("{n} of those samples are already on the list.")),
        ([one], _) => Some(format!(
            "{one} isn't a Cell Ranger folder or an .h5 file, so it wasn't added."
        )),
        (many, _) => Some(format!(
            "{} aren't Cell Ranger folders or .h5 files, so they weren't added.",
            many.join(", ")
        )),
    };
    (problem, added)
}

/// The folder an analysis goes in at first, and the start of its name:
/// beside the count table, named after it; or beside a sample's run folder.
fn place_for(kind: GuidedKind, first: &str) -> (Option<String>, String) {
    let path = Path::new(first);
    let (parent, stem) = match kind {
        GuidedKind::BulkRnaseq => {
            let name = base_name(first);
            (
                path.parent(),
                sandhill_proto::quick_table_stem(name)
                    .unwrap_or(name)
                    .to_string(),
            )
        }
        GuidedKind::SingleCell => {
            let folder = sample_folder(path);
            let stem = folder
                .file_name()
                .map_or_else(|| "sample".into(), |n| n.to_string_lossy().into_owned());
            (folder.parent(), stem)
        }
    };
    (
        parent
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_string_lossy().into_owned()),
        stem,
    )
}

/// The run folder rather than `outs`, an inner matrix folder, or the HDF5
/// file itself.
fn sample_folder(path: &Path) -> &Path {
    let folder = if path.is_file() || path.extension().is_some_and(|e| e == "h5") {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let run = folder
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "outs"));
    if let Some(run) = run {
        return run.parent().unwrap_or(run);
    }
    if folder
        .file_name()
        .is_some_and(|name| name == "filtered_feature_bc_matrix")
    {
        return folder.parent().unwrap_or(folder);
    }
    folder
}

impl Welcome {
    /// The count table or the sample sheet, from this Mac's file window.
    pub fn analysis_choose(&self, sheet: bool) {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::files().button_label("Choose"),
        );
        let s = setup();
        task(async move {
            match picked.await {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        s.take_table(path.to_string_lossy().into_owned(), sheet);
                    }
                }
                Ok(None) => {}
                Err(err) => s
                    .problem
                    .set(Some(format!("Could not show the file dialog: {err}"))),
            }
        });
    }

    /// Add Samples…: folders or `.h5` files, several at once.
    pub fn analysis_add_samples(&self) {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::files_and_folders()
                .multiple(true)
                .button_label("Add Samples"),
        );
        let s = setup();
        task(async move {
            match picked.await {
                Ok(Some(paths)) if !paths.is_empty() => s.add_samples(
                    paths
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect(),
                ),
                Ok(_) => {}
                Err(err) => s
                    .problem
                    .set(Some(format!("Could not show the file dialog: {err}"))),
            }
        });
    }

    /// Change…: the folder the analysis goes in.
    pub fn analysis_choose_parent(&self) {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Put It Here"),
        );
        let s = setup();
        task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                s.parent.set(Some(path.to_string_lossy().into_owned()));
            }
        });
    }

    /// Create: makes the folder on this Mac and opens it in a project
    /// window.
    pub fn analysis_create(&self) {
        let s = setup();
        let Some(daemon) = self.daemon(LOCAL) else {
            s.problem.set(Some(
                "Sandhill isn't connected to this Mac yet. Try again in a moment.".into(),
            ));
            return;
        };
        let inputs = s.inputs();
        let Some(parent) = s.parent.get_untracked().filter(|_| !inputs.is_empty()) else {
            return;
        };
        let name = s.name.get_untracked().trim().to_string();
        if name.is_empty() {
            s.problem.set(Some(
                "Give the analysis a name: it is the folder's too.".into(),
            ));
            return;
        }
        if s.creating.get_untracked() {
            return;
        }
        s.creating.set(true);
        s.problem.set(None);
        let created = daemon.call::<String>(Call::GuidedCreate {
            language: Default::default(),
            kind: s.kind.get_untracked(),
            parent,
            name,
            inputs,
            sheet: s.sheet.get_untracked(),
        });
        let w = self.clone();
        task(async move {
            let created = created.await;
            s.creating.set(false);
            match created {
                Ok(folder) => {
                    s.clear();
                    w.open_projects_at(LOCAL.to_string(), vec![folder]);
                }
                Err(err) => s.problem.set(Some(format!("{err:#}"))),
            }
        });
    }
}

/// The check aid's commands for the page (`welcome analysis-…`), each
/// doing what its click or typed line does, with paths given instead of
/// chosen in a file window:
/// - `analysis-stage question|kind|files|place`;
/// - `analysis-own-data`, `analysis-kind bulk|single-cell`: the choices;
/// - `analysis-counts PATH`, `analysis-sheet PATH`, `analysis-no-sheet`;
/// - `analysis-samples PATH…` (separated by `|`), `analysis-remove-ask N`,
///   `analysis-remove N`;
/// - `analysis-continue`, `analysis-name NAME`, `analysis-parent PATH`;
/// - `analysis-create`: Create, which makes the folder through the daemon
///   (only ever with a test home and a test daemon).
pub fn check(w: &Welcome, cmd: &str, arg: &str) -> Result<(), String> {
    let s = setup();
    let index = || arg.parse::<usize>().map_err(|e| format!("{arg:?}: {e}"));
    match cmd {
        "analysis-stage" => s.back(Stage::from_name(arg).ok_or(format!("no stage {arg:?}"))?),
        "analysis-own-data" => s.stage.set(Stage::Kind),
        "analysis-kind" => s.choose_kind(match arg {
            "bulk" => GuidedKind::BulkRnaseq,
            "single-cell" => GuidedKind::SingleCell,
            _ => return Err(format!("no kind {arg:?}")),
        }),
        "analysis-counts" => s.take_table(arg.to_string(), false),
        "analysis-sheet" => s.take_table(arg.to_string(), true),
        "analysis-no-sheet" => s.sheet.set(None),
        "analysis-samples" => s.add_samples(arg.split('|').map(str::to_string).collect()),
        "analysis-remove-ask" => s.removing_sample.set(Some(index()?)),
        "analysis-remove" => s.remove_sample(index()?),
        "analysis-continue" => s.to_place(),
        "analysis-name" => s.name.set(arg.to_string()),
        "analysis-parent" => s.parent.set(Some(arg.to_string())),
        "analysis-create" => w.analysis_create(),
        "analysis-geo" => geo::start(w),
        _ => return Err(format!("unknown Start an Analysis command {cmd:?}")),
    }
    Ok(())
}

// ---- Drawing ---------------------------------------------------------------

/// A choice on its own row: a title, a line on what it is, and an arrow.
fn choice(id: &str, title: &str, detail: &str, act: impl Fn() + 'static) -> View {
    let p = wp();
    view()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(look::GAP_12))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .rounded(px(look::RADIUS))
        .border_1()
        .border_color(p.line)
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .role(AccessibilityRole::Button)
        .label(title.to_string())
        .test_id(id)
        .on_press(act)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(text(title.to_string()).font_weight(FontWeight::SEMIBOLD))
                .child(widgets::small(detail, p.muted)),
        )
        .child(crate::icons::icon(
            "chevron.right",
            look::icon_small,
            p.muted,
        ))
}

/// The file's name and the folder it is in, on one line.
fn file_line(label: &str, path: Option<String>) -> View {
    let p = wp();
    let shown = path.is_some();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .min_w(px(0.0))
        .child(text(label.to_string()).w(px(110.0)).flex_shrink_0())
        .child(
            widgets::line(path.unwrap_or_else(|| "None chosen".to_string()))
                .flex_1()
                .text_color(if shown { p.text } else { p.muted }),
        )
}

fn heading(s: &str) -> Text {
    text(s.to_string()).font_weight(FontWeight::SEMIBOLD)
}

fn muted(s: &str) -> Text {
    text(s.to_string()).text_color(wp().muted)
}

fn button(label: &str, id: &str, kind: Kind, on: bool, act: impl Fn() + 'static) -> View {
    widgets::enabled(
        widgets::button(label, None, kind, Size::Card)
            .test_id(id)
            .on_press(act),
        on,
    )
}

fn back(to: Stage) -> View {
    button("Back", "analysis-back", Kind::Plain, true, move || {
        setup().back(to)
    })
}

fn row() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8))
}

/// Start → Start an Analysis.
pub fn page(w: &Welcome) -> AnyElement {
    let p = wp();
    let s = setup();
    let geo_shows = geo::active();
    let mut page = view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head(
            "Start an Analysis",
            "Sandhill guides you through it step by step: each step says what it is for, what it found and what to look at, and you keep a report of it all.",
        ));
    // R and Python's check, for "This Mac needs a few things", hidden for
    // a study read on a server.
    untracked(|| super::ready::check(w));
    if (!geo_shows || !geo::on_server()) && super::ready::not_ready(w) {
        page = page.child(
            view()
                .flex_row()
                .items_center()
                .px(px(look::PANE_PAD_X))
                .gap(px(look::GAP_8))
                .child(
                    widgets::line("This Mac needs a few things before an analysis can run.")
                        .text_color(p.warn)
                        .flex_1(),
                )
                .child(button(
                    "Open R and Python",
                    "analysis-get-ready",
                    Kind::Plain,
                    true,
                    {
                        let w = w.clone();
                        move || w.show_page(Page::Ready)
                    },
                )),
        );
    }
    page = if geo_shows {
        page.child(geo::section(w))
    } else {
        match s.stage.get() {
            Stage::Question => question(w, page),
            Stage::Kind => page
                .child(heading("What did you sequence?"))
                .child(choice(
                    "analysis-bulk",
                    "Bulk RNA-seq",
                    "Gene expression across samples, starting from a count table (one column of counts per sample).",
                    move || s.choose_kind(GuidedKind::BulkRnaseq),
                ))
                .child(choice(
                    "analysis-single-cell",
                    "Single-cell RNA-seq",
                    "Cells and their genes, starting from Cell Ranger output (one folder per sample).",
                    move || s.choose_kind(GuidedKind::SingleCell),
                ))
                .child(row().child(back(Stage::Question))),
            Stage::Files => files(w, page),
            Stage::Place => place(w, page),
        }
    };
    page.child(
        s.problem
            .get()
            .map(|problem| text(problem).text_color(p.err)),
    )
    .into_element()
}

fn question(w: &Welcome, page: View) -> View {
    let s = setup();
    let (folder, geo_w) = (w.clone(), w.clone());
    page.child(heading("What do you have?"))
        .child(choice(
            "analysis-own-data",
            "Data from my own experiment",
            "Files from sequencing you did: Sandhill takes you through the analysis.",
            move || s.stage.set(Stage::Kind),
        ))
        // Explore a Table is its own page (Welcome's Explore, phase 6).
        .child(choice(
            "analysis-a-table",
            "A table someone gave me",
            "Results, counts or enrichment terms: look at it and make the usual plots.",
            explore_a_table(w),
        ))
        .child(choice(
            "analysis-a-folder",
            "A project folder",
            "Open it as a project, with everything Sandhill has.",
            move || folder.pick_folder(LOCAL.to_string()),
        ))
        .child(choice(
            "analysis-geo",
            "A study in GEO",
            "Enter its GSE number and Sandhill downloads its counts and sets up the analysis.",
            move || geo::start(&geo_w),
        ))
}

/// "A table someone gave me": Welcome's Explore a Table page.
fn explore_a_table(w: &Welcome) -> impl Fn() + 'static {
    let w = w.clone();
    move || w.show_page(Page::Explore)
}

fn files(w: &Welcome, page: View) -> View {
    let p = wp();
    let s = setup();
    let single_cell = s.kind.get() == GuidedKind::SingleCell;
    let mut page = page.child(heading("Your files"));
    if single_cell {
        page = page.child(muted(
            "Choose each sample's outs folder, its filtered_feature_bc_matrix folder or the .h5 file. ⌘-click picks several at once. Sandhill links to the filtered matrix, not the rest of the Cell Ranger output.",
        ));
        let removing = s.removing_sample.get();
        for (ix, path) in s.samples.get().into_iter().enumerate() {
            let mut line = row().child(widgets::line(path).flex_1());
            line = if removing == Some(ix) {
                let escape = s;
                look::on_escape(move || escape.removing_sample.set(None));
                // The light neutral tint (the shared rules).
                line.bg(wp().ink(look::ROW_HOVER))
                    .rounded(px(look::CONTROL_RADIUS))
                    .child(text("Remove this sample?"))
                    .child(button(
                        "Cancel",
                        &format!("analysis-cancel-remove-{ix}"),
                        Kind::Plain,
                        true,
                        move || s.removing_sample.set(None),
                    ))
                    .child(button(
                        "Remove",
                        &format!("analysis-confirm-remove-{ix}"),
                        Kind::Danger,
                        true,
                        move || s.remove_sample(ix),
                    ))
            } else {
                line.child(button(
                    "Remove",
                    &format!("analysis-remove-sample-{ix}"),
                    Kind::Plain,
                    true,
                    move || s.removing_sample.set(Some(ix)),
                ))
            };
            page = page.child(line);
        }
        page = page.child(muted(
            "A sample sheet can say which condition each sample is in.",
        ));
    } else {
        page = page
            .child(muted(
                "The count table your core facility gave you, as CSV, TSV, text or Excel, gzipped or not. A sample sheet says which group each sample is in; without one, you make the groups in the next step.",
            ))
            .child(file_line("Count table", s.counts.get()));
    }
    let has_sheet = s.sheet.with(Option::is_some);
    let (input_w, sheet_w) = (w.clone(), w.clone());
    let _ = p;
    page.child(file_line("Sample sheet", s.sheet.get())).child(
        row()
            .child(back(Stage::Kind))
            .child(button(
                if single_cell {
                    "Add Samples…"
                } else {
                    "Choose the Count Table…"
                },
                "analysis-choose-input",
                Kind::Plain,
                true,
                move || {
                    if s.kind.get_untracked() == GuidedKind::SingleCell {
                        input_w.analysis_add_samples();
                    } else {
                        input_w.analysis_choose(false);
                    }
                },
            ))
            .child(button(
                if has_sheet {
                    "Remove the Sample Sheet"
                } else {
                    "Choose a Sample Sheet…"
                },
                "analysis-choose-sheet",
                Kind::Plain,
                true,
                move || {
                    if s.sheet.get_untracked().is_some() {
                        s.sheet.set(None);
                    } else {
                        sheet_w.analysis_choose(true);
                    }
                },
            ))
            .child(button(
                "Continue",
                "analysis-files-continue",
                Kind::Primary,
                s.has_inputs(),
                move || s.to_place(),
            )),
    )
}

fn place(w: &Welcome, page: View) -> View {
    let s = setup();
    let creating = s.creating.get();
    let has_parent = s.parent.with(Option::is_some);
    let (parent_w, create_w) = (w.clone(), w.clone());
    page.child(heading("Name and place"))
        .child(muted(
            "Sandhill makes a folder for the analysis, with links to your files in data/ (your files stay where they are and aren't copied), the results in results/ and the report.",
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(text("Name").w(px(110.0)).flex_shrink_0())
                .child(
                    widgets::field(s.name, "Treated vs control")
                        .flex_1()
                        .test_id("analysis-name"),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(file_line("Goes in", s.parent.get()).flex_1())
                .child(button(
                    "Change…",
                    "analysis-change-parent",
                    Kind::Plain,
                    true,
                    move || parent_w.analysis_choose_parent(),
                )),
        )
        .child(
            row().child(back(Stage::Files)).child(button(
                if creating { "Creating…" } else { "Create" },
                "analysis-create",
                Kind::Primary,
                !creating && has_parent,
                move || create_w.analysis_create(),
            )),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_is_its_run_folder_not_outs_or_the_matrix() {
        assert_eq!(
            sample_folder(Path::new("/data/run1/outs")),
            Path::new("/data/run1")
        );
        assert_eq!(
            sample_folder(Path::new("/data/run1/outs/filtered_feature_bc_matrix")),
            Path::new("/data/run1")
        );
        assert_eq!(
            sample_folder(Path::new("/data/run2/filtered_feature_bc_matrix")),
            Path::new("/data/run2")
        );
        assert_eq!(
            sample_folder(Path::new("/data/run3/outs/filtered_feature_bc_matrix.h5")),
            Path::new("/data/run3")
        );
        assert_eq!(
            sample_folder(Path::new("/data/run4")),
            Path::new("/data/run4")
        );
    }

    #[test]
    fn the_name_and_place_come_from_the_first_input() {
        assert_eq!(
            place_for(GuidedKind::BulkRnaseq, "/lab/counts.tsv.gz"),
            (Some("/lab".into()), "counts".into())
        );
        assert_eq!(
            place_for(GuidedKind::SingleCell, "/lab/pbmc/outs"),
            (Some("/lab".into()), "pbmc".into())
        );
    }

    #[test]
    fn samples_are_added_once_and_only_folders_or_h5() {
        let mut samples = vec!["/a".to_string()];
        let (problem, added) = add_samples_to(
            &mut samples,
            vec!["/a".into(), "/b".into(), "/c.h5".into()],
            |p| p == "/a" || p == "/b",
        );
        assert_eq!(added, 2);
        assert_eq!(samples, ["/a", "/b", "/c.h5"]);
        assert_eq!(
            problem.as_deref(),
            Some("That sample is already on the list.")
        );
        let (problem, added) = add_samples_to(&mut samples, vec!["/x/notes.txt".into()], |_| false);
        assert_eq!(added, 0);
        assert_eq!(
            problem.as_deref(),
            Some("notes.txt isn't a Cell Ranger folder or an .h5 file, so it wasn't added.")
        );
    }

    #[test]
    fn only_tables_are_taken_for_counts() {
        assert!(is_table("counts.csv"));
        assert!(is_table("counts.tsv.gz"));
        assert!(is_table("counts.xlsx"));
        assert!(!is_table("notes.pdf"));
    }
}
