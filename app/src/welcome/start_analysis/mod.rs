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
//!
//! A single-cell analysis asks "Work in R or Python?" in a step of its own
//! (Juanjose, 2026-11-27; drawn as `startLanguage` in
//! `docs/design/ui/single-cell-python/screens-page.html`): each language
//! with what it needs on this Mac, and how the two differ.

pub mod blots;
pub mod geo;
pub mod images;
pub mod plan;
pub mod qpcr;
pub mod reads;

use std::path::Path;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, ChipMethod, GuidedKind, GuidedLanguage};

use super::widgets::{self, Kind, Size, wp};
use super::{Page, Welcome, base_name};
use crate::icons::icon;
use crate::look;

/// Where the page is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// What do you have?
    #[default]
    Question,
    /// What will you sequence? (a plan, before sequencing).
    Plan,
    /// The kind of experiment.
    Kind,
    /// Which method made the libraries: ChIP-seq, CUT&RUN or CUT&Tag
    /// (Juanjose, 2026-12-08, Q973).
    Method,
    /// What the analysis starts from.
    From,
    /// Your reads: where the FASTQ files are, and a sample sheet.
    Reads,
    /// Your images: the folder of microscope files and the device that
    /// holds it.
    Images,
    /// Your plates: the folder of a PCR machine's exports and the device
    /// that holds it.
    Plates,
    /// Your blots: the folder of an imager's pictures and the device that
    /// holds it.
    Blots,
    /// R or Python, for a single-cell analysis.
    Language,
    /// The experiment's inputs and an optional sample sheet.
    Files,
    /// The analysis's name and the folder it goes in.
    Place,
}

impl Stage {
    pub fn from_name(name: &str) -> Option<Stage> {
        Some(match name {
            "question" => Stage::Question,
            "plan" => Stage::Plan,
            "kind" => Stage::Kind,
            "method" => Stage::Method,
            "from" => Stage::From,
            "reads" => Stage::Reads,
            "images" => Stage::Images,
            "plates" => Stage::Plates,
            "blots" => Stage::Blots,
            "language" => Stage::Language,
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
    /// ChIP-seq, CUT&RUN or CUT&Tag, for that kind.
    pub method: Signal<ChipMethod>,
    /// A single-cell analysis's language (bulk is R's).
    pub language: Signal<GuidedLanguage>,
    /// "How the two differ" is open.
    pub compare: Signal<bool>,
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
    /// The analysis starts from FASTQ files.
    pub from_fastq: Signal<bool>,
    /// Your reads, when it does.
    pub reads: Signal<reads::ReadsStart>,
    /// Your images, for immunofluorescence images.
    pub images: Signal<images::ImagesStart>,
    /// Your plates, for RT-qPCR.
    pub plates: Signal<qpcr::PlatesStart>,
    /// Your blots, for a Western blot.
    pub blots: Signal<blots::BlotsStart>,
    /// "What kind of data?" shows the second pill, Images, blots and
    /// qPCR; it opens on the pill last used (Q1016).
    pub bench: Signal<bool>,
    /// An experiment being planned, before sequencing: no data yet.
    pub planning: Signal<bool>,
    /// Keep it on: the device the plan is kept on.
    pub plan_host: Signal<String>,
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
                method: signal(ChipMethod::ChipSeq),
                language: signal(GuidedLanguage::R),
                compare: signal(false),
                counts: signal(None),
                samples: signal(Vec::new()),
                removing_sample: signal(None),
                sheet: signal(None),
                parent: signal(None),
                name: signal(String::new()),
                creating: signal(false),
                problem: signal(None),
                from_fastq: signal(false),
                reads: signal(reads::ReadsStart::default()),
                images: signal(images::ImagesStart::default()),
                plates: signal(qpcr::PlatesStart::default()),
                blots: signal(blots::BlotsStart::default()),
                bench: signal(false),
                planning: signal(false),
                plan_host: signal(LOCAL.to_string()),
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
            GuidedKind::BulkAtacseq
            | GuidedKind::ChipCut
            | GuidedKind::Immunofluorescence
            | GuidedKind::WesternBlot
            | GuidedKind::SampleSize
            | GuidedKind::Rtqpcr => Vec::new(),
        }
    }

    fn has_inputs(&self) -> bool {
        match self.kind.get() {
            GuidedKind::BulkRnaseq => self.counts.with(Option::is_some),
            GuidedKind::SingleCell => self.samples.with(|s| !s.is_empty()),
            GuidedKind::BulkAtacseq
            | GuidedKind::ChipCut
            | GuidedKind::Immunofluorescence
            | GuidedKind::WesternBlot
            | GuidedKind::SampleSize
            | GuidedKind::Rtqpcr => false,
        }
    }

    /// A kind picked: a different kind (or no files yet) starts the name
    /// and place again. Single-cell asks R or Python next; bulk is R's.
    pub fn choose_kind(&self, kind: GuidedKind) {
        batch(|| {
            self.planning.set(false);
            if self.kind.get_untracked() != kind || self.inputs().is_empty() {
                self.parent.set(None);
                self.name.set(String::new());
            }
            if self.kind.get_untracked() != kind {
                self.from_fastq.set(false);
                self.reads.update(|previous| {
                    *previous = reads::ReadsStart {
                        generation: previous.generation + 1,
                        ..reads::ReadsStart::default()
                    };
                });
            }
            self.kind.set(kind);
            if kind != GuidedKind::SingleCell {
                self.language.set(GuidedLanguage::R);
            }
            if kind.peaks() {
                self.from_fastq.set(true);
            }
            self.stage.set(if kind == GuidedKind::ChipCut {
                Stage::Method
            } else if kind.peaks() {
                Stage::Reads
            } else if kind == GuidedKind::Immunofluorescence {
                Stage::Images
            } else if kind == GuidedKind::Rtqpcr {
                Stage::Plates
            } else if kind == GuidedKind::WesternBlot {
                Stage::Blots
            } else {
                Stage::From
            });
        });
    }

    /// R or Python picked, ready or not (Python's first step says what to
    /// make): on to the files.
    pub fn choose_language(&self, language: GuidedLanguage) {
        batch(|| {
            self.language.set(language);
            self.stage.set(if self.from_fastq.get_untracked() {
                Stage::Reads
            } else {
                Stage::Files
            });
            self.problem.set(None);
        });
    }

    pub(super) fn single_cell(&self) -> bool {
        self.kind.get() == GuidedKind::SingleCell
    }

    /// Peaks found on a server: Bulk ATAC-seq, or ChIP-seq, CUT&RUN or
    /// CUT&Tag.
    pub(super) fn atac(&self) -> bool {
        self.kind.get().peaks()
    }

    /// ChIP-seq, CUT&RUN or CUT&Tag.
    pub(super) fn chip(&self) -> bool {
        self.kind.get() == GuidedKind::ChipCut
    }

    /// A method picked on the method page.
    pub fn choose_method(&self, method: ChipMethod) {
        batch(|| {
            if self.method.get_untracked() != method {
                self.reads.update(|previous| {
                    *previous = reads::ReadsStart {
                        generation: previous.generation + 1,
                        ..reads::ReadsStart::default()
                    };
                });
            }
            self.method.set(method);
            self.problem.set(None);
        });
    }

    pub(super) fn imaging(&self) -> bool {
        self.kind.get() == GuidedKind::Immunofluorescence
    }

    pub(super) fn qpcr(&self) -> bool {
        self.kind.get() == GuidedKind::Rtqpcr
    }

    pub(super) fn blots(&self) -> bool {
        self.kind.get() == GuidedKind::WesternBlot
    }

    /// The language the analysis is made in: a single-cell analysis's
    /// choice, else R.
    pub fn language_made(&self) -> GuidedLanguage {
        match self.kind.get_untracked() {
            GuidedKind::SingleCell => self.language.get_untracked(),
            GuidedKind::BulkRnaseq
            | GuidedKind::BulkAtacseq
            | GuidedKind::ChipCut
            | GuidedKind::Immunofluorescence
            | GuidedKind::WesternBlot
            | GuidedKind::SampleSize
            | GuidedKind::Rtqpcr => GuidedLanguage::R,
        }
    }

    /// Where Back goes from the files.
    fn before_files(&self) -> Stage {
        match self.kind.get_untracked() {
            GuidedKind::SingleCell => Stage::Language,
            GuidedKind::BulkRnaseq
            | GuidedKind::BulkAtacseq
            | GuidedKind::ChipCut
            | GuidedKind::Immunofluorescence
            | GuidedKind::WesternBlot
            | GuidedKind::SampleSize
            | GuidedKind::Rtqpcr => Stage::From,
        }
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
            self.planning.set(false);
            self.plan_host.set(LOCAL.to_string());
            self.language.set(GuidedLanguage::R);
            self.compare.set(false);
            self.counts.set(None);
            self.samples.set(Vec::new());
            self.removing_sample.set(None);
            self.sheet.set(None);
            self.parent.set(None);
            self.from_fastq.set(false);
            self.reads.update(|r| {
                *r = reads::ReadsStart {
                    generation: r.generation + 1,
                    ..reads::ReadsStart::default()
                }
            });
            self.images.update(|r| {
                *r = images::ImagesStart {
                    generation: r.generation + 1,
                    ..images::ImagesStart::default()
                }
            });
            self.plates.update(|r| {
                *r = qpcr::PlatesStart {
                    generation: r.generation + 1,
                    ..qpcr::PlatesStart::default()
                }
            });
            self.blots.update(|r| {
                *r = blots::BlotsStart {
                    generation: r.generation + 1,
                    ..blots::BlotsStart::default()
                }
            });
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
        GuidedKind::BulkRnaseq
        | GuidedKind::BulkAtacseq
        | GuidedKind::ChipCut
        | GuidedKind::Immunofluorescence
        | GuidedKind::WesternBlot
        | GuidedKind::SampleSize
        | GuidedKind::Rtqpcr => {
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
    /// A kind picked; for single-cell, what this Mac has for Python is read
    /// again for the language step.
    pub fn analysis_choose_kind(&self, kind: GuidedKind) {
        setup().choose_kind(kind);
        if kind == GuidedKind::SingleCell {
            self.omicverse_check(LOCAL, true);
        }
    }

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
            language: s.language_made(),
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
/// - `analysis-stage question|kind|language|files|place`;
/// - `analysis-own-data`, `analysis-kind bulk|single-cell`: the choices;
/// - `analysis-plan`, `analysis-plan-kind bulk|atac|western|rtqpcr`, `analysis-keep-on HOST`:
///   an experiment being planned, what it sequences and where it is kept;
/// - `analysis-language r|python`: "Work in R or Python?"'s choices;
///   `analysis-compare`: its "How the two differ", opened or closed;
/// - `analysis-state`: logs the stage, the kind, the language, whether
///   the comparison is open and Python's line;
/// - `analysis-counts PATH`, `analysis-sheet PATH`, `analysis-no-sheet`;
/// - `analysis-samples PATH…` (separated by `|`), `analysis-remove-ask N`,
///   `analysis-remove N`;
/// - `analysis-continue`, `analysis-name NAME`, `analysis-parent PATH`;
/// - `analysis-from table|fastq`: "What do you start from?"'s choices;
///   `analysis-count-on HOST`, `analysis-reads-folder PATH`,
///   `analysis-reads-sheet PATH`, `analysis-reads-no-sheet` and
///   `analysis-reads-state`: Your reads, the folder and sheet as if chosen;
/// - `analysis-create`: Create, which makes the folder through the daemon
///   (only ever with a test home and a test daemon).
pub fn check(w: &Welcome, cmd: &str, arg: &str) -> Result<String, String> {
    let s = setup();
    let index = || arg.parse::<usize>().map_err(|e| format!("{arg:?}: {e}"));
    match cmd {
        "analysis-stage" => s.back(Stage::from_name(arg).ok_or(format!("no stage {arg:?}"))?),
        "analysis-own-data" => {
            s.planning.set(false);
            s.stage.set(Stage::Kind);
        }
        "analysis-size" => plan::sample_size(),
        "analysis-plan" => plan::start(),
        "analysis-plan-kind" => plan::choose(match arg {
            "bulk" => GuidedKind::BulkRnaseq,
            "atac" => GuidedKind::BulkAtacseq,
            "chip" => GuidedKind::ChipCut,
            "western" => GuidedKind::WesternBlot,
            "rtqpcr" => GuidedKind::Rtqpcr,
            _ => {
                return Err(format!(
                    "analysis-plan-kind bulk|atac|chip|western|rtqpcr, not {arg:?}"
                ));
            }
        }),
        "analysis-keep-on" => plan::choose_host(arg.to_string()),
        "analysis-kind" => w.analysis_choose_kind(match arg {
            "bulk" => GuidedKind::BulkRnaseq,
            "single-cell" => GuidedKind::SingleCell,
            "atac" => GuidedKind::BulkAtacseq,
            "chip" => GuidedKind::ChipCut,
            "imaging" => GuidedKind::Immunofluorescence,
            "rtqpcr" => GuidedKind::Rtqpcr,
            "western-blot" => GuidedKind::WesternBlot,
            _ => return Err(format!("no kind {arg:?}")),
        }),
        "analysis-method" => s.choose_method(match arg {
            "chip-seq" => ChipMethod::ChipSeq,
            "cut-run" => ChipMethod::CutRun,
            "cut-tag" => ChipMethod::CutTag,
            _ => return Err(format!("no method {arg:?}")),
        }),
        "analysis-language" => s.choose_language(match arg {
            "r" => GuidedLanguage::R,
            "python" => GuidedLanguage::Python,
            _ => return Err(format!("no language {arg:?}")),
        }),
        "analysis-compare" => s.compare.update(|open| *open = !*open),
        "analysis-state" => {
            let line = untracked(|| super::ready::python_answer(w, LOCAL))
                .map(|answer| super::ready::python_line(&answer));
            return Ok(format!(
                ": stage {:?}, kind {:?}, language {:?}, compare {}, python {line:?}",
                s.stage.get_untracked(),
                s.kind.get_untracked(),
                s.language.get_untracked(),
                s.compare.get_untracked(),
            ));
        }
        "analysis-counts" => s.take_table(arg.to_string(), false),
        "analysis-sheet" => s.take_table(arg.to_string(), true),
        "analysis-no-sheet" => s.sheet.set(None),
        "analysis-samples" => s.add_samples(arg.split('|').map(str::to_string).collect()),
        "analysis-remove-ask" => s.removing_sample.set(Some(index()?)),
        "analysis-remove" => s.remove_sample(index()?),
        "analysis-from" => reads::choose_from(match arg {
            "table" => false,
            "fastq" => true,
            _ => return Err(format!("analysis-from table|fastq, not {arg:?}")),
        }),
        "analysis-count-on" => reads::choose_host(w, arg.to_string()),
        "analysis-reads-folder" => reads::take_folder(w, arg.to_string()),
        "analysis-reads-sheet" => reads::take_sheet(w, arg.to_string()),
        "analysis-reads-no-sheet" => s.reads.update(|r| {
            r.sheet = None;
            r.sheet_read = None;
            r.atac_sheet_groups.clear();
        }),
        "analysis-reads-state" => {
            let r = s.reads.get_untracked();
            let found = r
                .found_lines(s.single_cell())
                .map(|(_, first, detail)| (first, detail));
            return Ok(format!(
                ": stage {:?}, fastq {}, host {}, folder {:?}, looking {}, found {:?}, sheet {:?}",
                s.stage.get_untracked(),
                s.from_fastq.get_untracked(),
                r.host,
                r.folder,
                r.looking,
                found,
                r.sheet,
            ));
        }
        "analysis-pill" => s.bench.set(match arg {
            "sequencing" => false,
            "bench" => true,
            _ => return Err(format!("analysis-pill sequencing|bench, not {arg:?}")),
        }),
        "analysis-plates-on" => qpcr::choose_host(arg.to_string()),
        "analysis-blots-on" => blots::choose_host(arg.to_string()),
        "analysis-blots-folder" => blots::take_folder(w, arg.to_string()),
        "analysis-blots-state" => {
            let r = s.blots.get_untracked();
            return Ok(format!(
                ": stage {:?}, host {}, folder {:?}, looking {}, found {:?}",
                s.stage.get_untracked(),
                r.host,
                r.folder,
                r.looking,
                r.found_lines(),
            ));
        }
        "analysis-plates-folder" => qpcr::take_folder(w, arg.to_string()),
        "analysis-plates-state" => {
            let r = s.plates.get_untracked();
            return Ok(format!(
                ": stage {:?}, host {}, folder {:?}, looking {}, found {:?}",
                s.stage.get_untracked(),
                r.host,
                r.folder,
                r.looking,
                r.found_lines(),
            ));
        }
        "analysis-images-on" => images::choose_host(arg.to_string()),
        "analysis-images-folder" => images::take_folder(w, arg.to_string()),
        "analysis-images-sheet" => images::take_sheet(arg.to_string()),
        "analysis-images-no-sheet" => s.images.update(|r| r.sheet = None),
        "analysis-images-state" => {
            let r = s.images.get_untracked();
            return Ok(format!(
                ": stage {:?}, host {}, folder {:?}, looking {}, found {:?}, sheet {:?}",
                s.stage.get_untracked(),
                r.host,
                r.folder,
                r.looking,
                r.found_lines().map(|(_, first, detail)| (first, detail)),
                r.sheet,
            ));
        }
        "analysis-continue" if s.stage.get_untracked() == Stage::Images => images::to_place(),
        "analysis-continue" if s.stage.get_untracked() == Stage::Plates => qpcr::to_place(),
        "analysis-continue" if s.stage.get_untracked() == Stage::Blots => blots::to_place(),
        "analysis-continue" if s.stage.get_untracked() == Stage::Reads => reads::to_place(),
        "analysis-continue" => s.to_place(),
        "analysis-name" => s.name.set(arg.to_string()),
        "analysis-parent" => s.parent.set(Some(arg.to_string())),
        "analysis-create" if s.planning.get_untracked() => plan::create(w),
        "analysis-create" if s.kind.get_untracked() == GuidedKind::Immunofluorescence => {
            images::create(w)
        }
        "analysis-create" if s.kind.get_untracked() == GuidedKind::Rtqpcr => qpcr::create(w),
        "analysis-create" if s.kind.get_untracked() == GuidedKind::WesternBlot => blots::create(w),
        "analysis-create" if s.from_fastq.get_untracked() => reads::create(w),
        "analysis-create" => w.analysis_create(),
        "analysis-geo" => geo::start(w),
        _ => return Err(format!("unknown Start an Analysis command {cmd:?}")),
    }
    Ok(String::new())
}

// ---- Drawing ---------------------------------------------------------------

/// A choice on its own row: a title, a line on what it is, and an arrow.
fn choice(id: &str, title: &str, detail: &str, act: impl Fn() + 'static) -> View {
    choice_with(id, title, detail, None, act)
}

/// [`choice`] with a line of its own under the first (what Python needs).
fn choice_with(
    id: &str,
    title: &str,
    detail: &str,
    extra: Option<Text>,
    act: impl Fn() + 'static,
) -> View {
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
        .border_color(widgets::box_line())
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
                .child(widgets::small(detail, p.muted))
                .child(extra),
        )
        .child(icon("chevron.right", look::icon_small, p.muted))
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
    let (title, line) = (
        "Start an Analysis",
        "Sandhill guides you through it step by step: each step says what it is for, what it found and what to look at, and you keep a report of it all.",
    );
    let mut page = view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head(title, line));
    // R and Python's check, for "This Mac needs a few things", hidden for
    // a study read on a server.
    untracked(|| super::ready::check(w));
    // A plan needs no R or Python until its reads are counted.
    if (geo_shows && !geo::on_server()
        || !geo_shows && !s.atac() && !s.imaging() && !s.planning.get())
        && super::ready::not_ready(w)
    {
        page = page.child(
            view()
                .flex_row()
                .items_center()
                .px(px(look::PANE_PAD_X))
                .gap(px(look::GAP_8))
                .child(
                    widgets::line("This Mac needs a few things before an analysis can run.")
                        .text_color(p.warn)
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(button(
                    "Open R and Python",
                    "analysis-get-ready",
                    Kind::Plain,
                    true,
                    {
                        // This Mac's: the line above is about it.
                        let w = w.clone();
                        move || w.show_page_on(Page::Ready, LOCAL)
                    },
                )),
        );
    }
    page = if geo_shows {
        page.child(geo::section(w))
    } else {
        match s.stage.get() {
            Stage::Question => question(w, page),
            Stage::Plan => plan::plan_page(page),
            Stage::Place if s.planning.get() => plan::place_page(w, page),
            Stage::Kind => {
                let (w, other) = (w.clone(), w.clone());
                // Other measurements opens Explore a Table (not when
                // planning an experiment, which is for sequencing).
                let other = (!s.planning.get_untracked())
                    .then(|| Rc::new(move || other.show_page(Page::Explore)) as Rc<dyn Fn()>);
                kinds(page, move |kind| w.analysis_choose_kind(kind), other)
            }
            Stage::Method => method_page(page),
            Stage::Language => language(w, page),
            Stage::From => reads::from_page(page),
            Stage::Reads => reads::reads_page(w, page),
            Stage::Images => images::images_page(w, page),
            Stage::Plates => qpcr::plates_page(w, page),
            Stage::Blots => blots::blots_page(w, page),
            Stage::Files => files(w, page),
            Stage::Place if s.imaging() => images::place_page(w, page),
            Stage::Place if s.qpcr() => qpcr::place_page(w, page),
            Stage::Place if s.blots() => blots::place_page(w, page),
            Stage::Place if s.from_fastq.get() => reads::place_page(w, page),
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

/// The two pills over the kinds (Q1016; drawing `start-groups`).
pub const SEQUENCING: &str = "Sequencing";
pub const BENCH: &str = "Images, blots and qPCR";

fn kinds(
    mut page: View,
    choose: impl Fn(GuidedKind) + Clone + 'static,
    other: Option<Rc<dyn Fn()>>,
) -> View {
    let s = setup();
    page = page.child(heading("What kind of data?"));
    page = page.child(dynamic(move || {
        let bench = s.bench.get();
        let pills =
            widgets::choice_tabs(&[SEQUENCING, BENCH], Some(usize::from(bench)), move |i| {
                setup().bench.set(i == 1)
            })
            .test_id("analysis-pills");
        let mut list = view().gap(px(look::GAP_8)).child(row().child(pills));
        let rows: &[(GuidedKind, &str, &str)] = if bench {
            &[
                (
                    GuidedKind::Immunofluorescence,
                    "analysis-immunofluorescence",
                    images::KIND_LINE,
                ),
                (
                    GuidedKind::WesternBlot,
                    "analysis-western-blot",
                    blots::KIND_LINE,
                ),
                (GuidedKind::Rtqpcr, "analysis-rtqpcr", qpcr::KIND_LINE),
            ]
        } else {
            &[
                (GuidedKind::BulkRnaseq, "analysis-bulk", reads::BULK_LINE),
                (
                    GuidedKind::SingleCell,
                    "analysis-single-cell",
                    "Cells and their genes, starting from Cell Ranger output or FASTQ files.",
                ),
                (GuidedKind::BulkAtacseq, "analysis-atac", reads::ATAC_LINE),
                (GuidedKind::ChipCut, "analysis-chip", reads::CHIP_LINE),
            ]
        };
        for &(kind, id, description) in rows {
            let choose = choose.clone();
            list = list.child(choice(id, kind.label(), description, move || choose(kind)));
        }
        // A measurement with no Guide of its own: Explore a Table's New
        // Table… (statistics plan, section 1).
        if bench && let Some(other) = other.clone() {
            list = list.child(choice(
                "analysis-other-measurements",
                "Other measurements",
                "Numbers from any assay, typed or pasted: compare groups and draw every value.",
                move || other(),
            ));
        }
        list
    }));
    page.child(row().child(back(Stage::Question)))
}

/// What each method changes, said under the pills (drawing `start-one`;
/// CUT&RUN and CUT&Tag open since phase 3, Q1189).
fn method_line(method: ChipMethod) -> &'static str {
    match method {
        ChipMethod::ChipSeq => {
            "ChIP-seq: the DNA is fixed, broken up and pulled down with the antibody. Its control is input DNA, and every sample needs one. nf-core/chipseq finds the peaks."
        }
        ChipMethod::CutRun => {
            "CUT&RUN: in whole cells or nuclei, the antibody guides an enzyme that cuts the DNA on both sides of the protein. Its control is IgG, and its reads are paired-end. nf-core/cutandrun finds the peaks."
        }
        ChipMethod::CutTag => {
            "CUT&Tag: the antibody guides an enzyme that cuts the DNA and pastes the sequencing adapters in one go. Its control is IgG, and its reads are paired-end. nf-core/cutandrun finds the peaks."
        }
    }
}

/// "Which method made the libraries?" (Q973): three pills and what the
/// picked one changes.
fn method_page(page: View) -> View {
    let s = setup();
    let picked = s.method.get();
    let labels: Vec<&str> = ChipMethod::ALL.iter().map(|m| m.label()).collect();
    let at = ChipMethod::ALL.iter().position(|m| *m == picked);
    let pills = widgets::choice_tabs(&labels, at, move |i| {
        setup().choose_method(ChipMethod::ALL[i]);
    })
    .self_start()
    .test_id("analysis-method-pills");
    page.child(heading("Which method made the libraries?"))
        .child(muted(
            "It decides which nf-core pipeline finds the peaks, what the control is, and what Read quality checks.",
        ))
        .child(pills)
        .child(muted(method_line(picked)).test_id("analysis-method-line"))
        .child(
            row()
                .child(back(Stage::Kind))
                .child(button(
                    "Continue",
                    "analysis-method-continue",
                    Kind::Primary,
                    picked.built(),
                    move || setup().back(Stage::Reads),
                )),
        )
}

fn question(w: &Welcome, page: View) -> View {
    let s = setup();
    let (folder, geo_w) = (w.clone(), w.clone());
    let page = page
        .child(heading("What do you have?"))
        .child(choice("analysis-size","Plan sample size","How many animals to prepare for a new study, with or without pilot data.",plan::sample_size))
        .child(choice(
            "analysis-plan",
            plan::PLAN_TITLE,
            plan::PLAN_LINE,
            plan::start,
        ))
        .child(choice(
            "analysis-own-data",
            "Data from my own experiment",
            "Files from sequencing, a microscope, a gel imager or a qPCR machine: Sandhill takes you through the analysis.",
            move || {
                s.planning.set(false);
                s.stage.set(Stage::Kind);
            },
        ))
        // Explore a Table is its own page (Welcome's Explore, phase 6).
        .child(choice(
            "analysis-a-table",
            "A table someone gave me",
            "A table of numbers: someone’s results, or my own measurements.",
            explore_a_table(w),
        ));
    page.child(choice(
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
            .child(back(s.before_files()))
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

/// R's line under its choice: what it runs, and "Ready." when this Mac's
/// R has the single-cell packages.
pub(crate) fn r_detail(ready: bool) -> String {
    let mut line = String::from("Seurat and scop: eight steps, saving .rds files.");
    if ready {
        line.push_str(" Ready.");
    }
    line
}

const PYTHON_DETAIL: &str =
    "OmicVerse, in its own order and defaults: nine steps, saving .h5ad files.";
const COMPARE_LINE: &str = "The same data keeps different cells and gives different clusters, on purpose. Tables can be opened by either; .rds and .h5ad files can't.";

/// How R's and Python's single-cell analyses differ
/// (`docs/design/single-cell-python-plan.md`, drawn as `compareTable`).
pub(crate) const COMPARISON: [(&str, &str, &str); 10] = [
    (
        "Cells removed",
        "Per sample: 2.5 deviations below or 5 above the median",
        "Fixed: 500 counts or fewer, 250 genes or fewer",
    ),
    ("Mitochondrial", "Over 20%", "Over 20%"),
    (
        "Doublets",
        "scDblFinder, before other filters",
        "OmicVerse's scDblFinder, after them",
    ),
    (
        "Normalising",
        "10,000 counts per cell, then log",
        "500,000 per cell, then log",
    ),
    ("Dimensions, neighbours", "30, 20", "50, 15"),
    (
        "Clusters",
        "Louvain, resolution 0.5",
        "Leiden, resolution chosen automatically",
    ),
    (
        "Compare conditions",
        "DESeq2 (scop)",
        "PyDESeq2, on the same added-up counts",
    ),
    (
        "Shares of cell types",
        "propeller",
        "Figure only, then scCODA",
    ),
    (
        "Pathways",
        "scop's gene sets",
        "Enrichr's 2021 and 2022 libraries",
    ),
    ("Figures", "scop's, D3 colours", "OmicVerse's own look"),
];

/// "Work in R or Python?" (drawn as `startLanguage`): R and Python, each
/// with what it needs on this Mac, "How the two differ", and Back.
fn language(w: &Welcome, page: View) -> View {
    let p = wp();
    let s = setup();
    let r_ready = super::ready::r_single_cell_ready(w, LOCAL);
    let python = super::ready::python_answer(w, LOCAL).map(|answer| {
        let (line, tone) = super::ready::python_line(&answer);
        widgets::small(
            line,
            match tone {
                super::ready::Tone::Muted => p.muted,
                super::ready::Tone::Warn => p.warn,
            },
        )
        .test_id("analysis-python-line")
    });
    let from_reads = s.from_fastq.get();
    let r = if from_reads {
        let ready = if r_ready { " Ready." } else { "" };
        format!(
            "Count the reads, then use Seurat and scop. Eleven steps, saving .rds files.{ready}"
        )
    } else {
        r_detail(r_ready)
    };
    let python_line = if from_reads {
        "Count the reads, then use OmicVerse. Twelve steps, saving .h5ad files."
    } else {
        PYTHON_DETAIL
    };
    page.child(heading("Work in R or Python?"))
        .child(choice("analysis-language-r", "R", &r, move || {
            s.choose_language(GuidedLanguage::R)
        }))
        .child(choice_with(
            "analysis-language-python",
            "Python",
            python_line,
            python,
            move || s.choose_language(GuidedLanguage::Python),
        ))
        .child(compare_box(s.compare.get()))
        .child(row().child(back(Stage::From)))
}

/// "How the two differ", opening the comparison in place.
fn compare_box(open: bool) -> View {
    let p = wp();
    let s = setup();
    let head = view()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(look::GAP_12))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
        .role(AccessibilityRole::Button)
        .label("How the two differ".to_string())
        .test_id("analysis-compare")
        .on_press(move || s.compare.update(|open| *open = !*open))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(text("How the two differ"))
                .child(widgets::small(COMPARE_LINE, p.muted)),
        )
        .child(icon(
            if open {
                "chevron.down"
            } else {
                "chevron.right"
            },
            look::icon_small,
            p.muted,
        ));
    let group = widgets::list_box().child(head);
    if open {
        group.child(compare_table())
    } else {
        group
    }
}

/// The comparison: what each language does at each point.
fn compare_table() -> View {
    let p = wp();
    let cell = |s: &str, color: AdaptiveColor, grow: f32| {
        view()
            .flex_1()
            .flex_grow(grow)
            .min_w(px(0.0))
            .child(widgets::small(s, color))
    };
    let line = |cells: [View; 3]| {
        let [a, b, c] = cells;
        view()
            .flex_row()
            .items_start()
            .w_full()
            .gap(px(look::GAP_12))
            .py(px(look::GAP_4))
            .border_t(px(1.0))
            .border_t_color(widgets::box_line())
            .child(a)
            .child(b)
            .child(c)
    };
    let mut table = view()
        .w_full()
        .px(px(look::PANE_PAD_X))
        .pb(px(look::PANE_PAD_Y))
        .test_id("analysis-compare-table")
        .child(line([
            cell("", p.muted, 2.0),
            cell("R", p.text, 3.0),
            cell("Python", p.text, 3.0),
        ]));
    for (what, r, python) in COMPARISON {
        table = table.child(line([
            cell(what, p.muted, 2.0),
            cell(r, p.text, 3.0),
            cell(python, p.text, 3.0),
        ]));
    }
    table
}

/// Name and place for a table's analysis, made on this Mac.
fn place(w: &Welcome, page: View) -> View {
    let (parent_w, create_w) = (w.clone(), w.clone());
    name_and_place(
        w,
        page,
        "Treated vs control",
        None,
        Stage::Files,
        move || parent_w.analysis_choose_parent(),
        move || create_w.analysis_create(),
    )
}

/// Name and place: the analysis's name and the folder it goes in, then
/// Back (to `back_to`) and Create. On `device` (a host, and whether the
/// page names it), Change… and Create wait for its connection; a table's
/// analysis has none, as it is made on this Mac.
fn name_and_place(
    w: &Welcome,
    page: View,
    placeholder: &str,
    device: Option<(String, bool)>,
    back_to: Stage,
    change: impl Fn() + 'static,
    create: impl Fn() + 'static,
) -> View {
    let s = setup();
    let creating = s.creating.get();
    let has_parent = s.parent.with(Option::is_some);
    let connected = device
        .as_ref()
        .is_none_or(|(host, _)| w.daemon(host).is_some());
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
                    widgets::field(s.name, placeholder)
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
                    connected,
                    change,
                )),
        )
        .children(
            device
                .filter(|(_, named)| *named)
                .map(|(host, _)| text(format!("Device: {}", super::host_label(&host)))),
        )
        .child(
            row().child(back(back_to)).child(button(
                if creating { "Creating…" } else { "Create" },
                "analysis-create",
                Kind::Primary,
                !creating && has_parent && connected,
                create,
            )),
        )
}

/// Change…: the folder the analysis goes in, on `host`: the Mac's own
/// window on this Mac, Sandhill's chooser on a server.
fn choose_parent_on(w: &Welcome, host: String) {
    if host == LOCAL {
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Put It Here"),
        );
        w.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                setup()
                    .parent
                    .set(Some(path.to_string_lossy().into_owned()));
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let dialog = super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Put It Here on {}", super::host_label(&host)),
        "Choose".into(),
        setup().parent.get_untracked(),
        Vec::new(),
        std::rc::Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked {
                setup().parent.set(Some(path));
            }
        }),
    );
    w.folder.set(Some(dialog));
}

/// Another device or folder: the name and folder chosen for the analysis,
/// and the page's problem, cleared.
fn clear_place() {
    let s = setup();
    batch(|| {
        s.parent.set(None);
        s.name.set(String::new());
        s.problem.set(None);
    });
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

    /// The page's choices, made where signals live (the engine's thread),
    /// with what each left: the stage, the language made in and where Back
    /// goes from the files.
    #[component]
    fn Flow() -> impl IntoElement {
        let s = setup();
        let mut seen = Vec::new();
        let mut note = |s: &Setup| {
            seen.push(format!(
                "{:?}/{:?}/{:?}",
                s.stage.get_untracked(),
                s.language_made(),
                s.before_files()
            ))
        };
        s.choose_kind(GuidedKind::SingleCell);
        note(&s);
        reads::choose_from(true);
        note(&s);
        s.choose_language(GuidedLanguage::Python);
        note(&s);
        reads::choose_from(false);
        s.choose_language(GuidedLanguage::R);
        note(&s);
        // Bulk is R's, whatever was picked for single-cell.
        s.choose_kind(GuidedKind::BulkRnaseq);
        note(&s);
        text(format!("flow {}", seen.join(" ")))
    }

    #[test]
    fn single_cell_asks_the_language_and_bulk_is_r() {
        assert_eq!(Stage::from_name("language"), Some(Stage::Language));
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Flow>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.0), px(200.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for_within(
            "text:flow From/R/Language Language/R/Language Reads/Python/Language Files/R/Language From/R/From",
            std::time::Duration::from_secs(5),
        )
        .unwrap();
    }

    #[component]
    fn AtacKind() -> impl IntoElement {
        let s = setup();
        view()
            .child(kinds(view(), move |kind| s.choose_kind(kind), None))
            .child(dynamic(move || {
                text(format!(
                    "{:?} · {:?} · FASTQ {}",
                    s.stage.get(),
                    s.language_made(),
                    s.from_fastq.get()
                ))
            }))
    }

    #[test]
    fn atac_is_the_third_kind_and_goes_straight_to_your_reads_in_r() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtacKind>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.), px(500.));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let limit = std::time::Duration::from_secs(5);
        app.wait_for_within("id:analysis-atac", limit).unwrap();
        let text = app.screen().texts();
        let row = |name| text.iter().position(|s| *s == name).unwrap();
        assert!(row("Bulk RNA-seq") < row("Single-cell RNA-seq"));
        assert!(row("Single-cell RNA-seq") < row("Bulk ATAC-seq"));
        assert!(text.contains(&reads::ATAC_LINE));
        app.press("id:analysis-atac").unwrap();
        app.wait_for_within("text:Reads · R · FASTQ true", limit)
            .unwrap();
    }

    #[test]
    fn immunofluorescence_is_the_first_bench_kind_and_asks_for_the_images() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtacKind>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.), px(500.));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let limit = std::time::Duration::from_secs(5);
        app.wait_for_within("id:analysis-atac", limit).unwrap();
        // The page opens on Sequencing: the bench kinds are one pill away.
        let text = app.screen().texts();
        assert!(!text.contains(&"Immunofluorescence images"));
        assert!(!text.contains(&"RT-qPCR"));
        app.press(&format!("text:{BENCH}")).unwrap();
        app.wait_for_within("id:analysis-immunofluorescence", limit)
            .unwrap();
        let text = app.screen().texts();
        let row = |name| text.iter().position(|s| *s == name).unwrap();
        assert!(row("What kind of data?") < row(SEQUENCING));
        assert!(row(BENCH) < row("Immunofluorescence images"));
        assert!(row("Immunofluorescence images") < row("Western blot"));
        assert!(row("Western blot") < row("RT-qPCR"));
        assert!(!text.contains(&"Bulk RNA-seq"));
        assert!(text.contains(&images::KIND_LINE));
        assert!(text.contains(&blots::KIND_LINE));
        assert!(text.contains(&qpcr::KIND_LINE));
        app.press("id:analysis-immunofluorescence").unwrap();
        app.wait_for_within("text:Images · R · FASTQ false", limit)
            .unwrap();
    }

    #[test]
    fn rt_qpcr_asks_for_the_plates_in_r() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtacKind>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.), px(500.));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let limit = std::time::Duration::from_secs(5);
        app.wait_for_within("id:analysis-atac", limit).unwrap();
        app.press(&format!("text:{BENCH}")).unwrap();
        app.wait_for_within("id:analysis-rtqpcr", limit).unwrap();
        app.press("id:analysis-rtqpcr").unwrap();
        app.wait_for_within("text:Plates · R · FASTQ false", limit)
            .unwrap();
    }

    #[test]
    fn a_western_blot_asks_for_the_blots_in_r() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtacKind>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.), px(500.));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let limit = std::time::Duration::from_secs(5);
        app.wait_for_within("id:analysis-atac", limit).unwrap();
        app.press(&format!("text:{BENCH}")).unwrap();
        app.wait_for_within("id:analysis-western-blot", limit)
            .unwrap();
        app.press("id:analysis-western-blot").unwrap();
        app.wait_for_within("text:Blots · R · FASTQ false", limit)
            .unwrap();
    }

    #[test]
    fn the_language_step_reads_as_drawn() {
        assert_eq!(
            r_detail(true),
            "Seurat and scop: eight steps, saving .rds files. Ready."
        );
        assert_eq!(
            r_detail(false),
            "Seurat and scop: eight steps, saving .rds files."
        );
        assert_eq!(
            PYTHON_DETAIL,
            "OmicVerse, in its own order and defaults: nine steps, saving .h5ad files."
        );
        assert_eq!(
            COMPARE_LINE,
            "The same data keeps different cells and gives different clusters, on purpose. Tables can be opened by either; .rds and .h5ad files can't."
        );
    }

    /// "How the two differ": the plan's comparison, row by row (drawn as
    /// `compareTable`).
    #[test]
    fn the_comparison_has_the_drawn_rows() {
        let rows: Vec<&str> = COMPARISON.iter().map(|(what, ..)| *what).collect();
        assert_eq!(
            rows,
            [
                "Cells removed",
                "Mitochondrial",
                "Doublets",
                "Normalising",
                "Dimensions, neighbours",
                "Clusters",
                "Compare conditions",
                "Shares of cell types",
                "Pathways",
                "Figures",
            ]
        );
        assert_eq!(
            COMPARISON[0],
            (
                "Cells removed",
                "Per sample: 2.5 deviations below or 5 above the median",
                "Fixed: 500 counts or fewer, 250 genes or fewer"
            )
        );
        assert_eq!(
            COMPARISON[5],
            (
                "Clusters",
                "Louvain, resolution 0.5",
                "Leiden, resolution chosen automatically"
            )
        );
        assert_eq!(
            COMPARISON[9],
            ("Figures", "scop's, D3 colours", "OmicVerse's own look")
        );
    }

    #[test]
    fn bulk_names_both_starts_as_drawn() {
        assert_eq!(
            reads::BULK_LINE,
            "Gene expression across samples, from a count table or from the sequencer’s FASTQ files."
        );
        assert_eq!(
            reads::TABLE_LINE,
            "One column of counts per sample, from your core facility or a pipeline: CSV, TSV, text or Excel."
        );
        assert_eq!(
            reads::FASTQ_LINE,
            "A folder of .fastq.gz files on this Mac or a connected server. Sandhill counts them first, with Salmon: a few hours, asked before anything installs or downloads."
        );
        assert_eq!(Stage::from_name("from"), Some(Stage::From));
        assert_eq!(Stage::from_name("reads"), Some(Stage::Reads));
    }

    #[test]
    fn only_tables_are_taken_for_counts() {
        assert!(is_table("counts.csv"));
        assert!(is_table("counts.tsv.gz"));
        assert!(is_table("counts.xlsx"));
        assert!(!is_table("notes.pdf"));
    }
}
