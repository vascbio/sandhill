//! Runs of more than one result (`super::super::parts`): whatever stops
//! them, what the record shows is what the files hold, at any moment.

use std::collections::HashSet;
use std::fs;
use std::process::Command;
use std::sync::OnceLock;

use sandhill_proto::{
    GeneIds, GuidedFigure, Known, QuickCard, QuickColours, QuickComparison, QuickCutoffs,
    QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput, QuickDeSettings,
    QuickEnrichChoices, QuickEnrichSettings, QuickFigure, QuickSettings, QuickSignal, draws_figure,
};

use super::*;
use crate::quick::step_undrawn::{self, drawable, missing};

const COUNTS: &str = "data/counts.tsv";

/// What Run is pressed for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asks {
    Changed,
    Pathways,
    /// Pathways that finds nothing: no figures.
    Nothing,
    Cutoffs,
    /// With new colours, which draw another step's figures again too.
    CutoffsAndColours,
    Redraw,
    Figure,
    /// The figures that the first of these steps lacks which can have them.
    Missing,
}

impl Asks {
    fn is_step(self) -> bool {
        matches!(self, Asks::Changed | Asks::Pathways | Asks::Nothing)
    }

    fn step(self) -> GuidedStepId {
        match self {
            Asks::Pathways | Asks::Nothing => GuidedStepId::Pathways,
            _ => GuidedStepId::Changed,
        }
    }
}

fn comparison() -> QuickComparison {
    QuickComparison {
        higher: "a".into(),
        lower: "b".into(),
    }
}

/// The nth run's cutoffs and colours.
fn cutoffs(run: usize) -> QuickCutoffs {
    QuickCutoffs {
        padj: 0.001 * (run + 1) as f64,
        lfc: 1.,
    }
}

fn colours(run: usize) -> QuickColours {
    QuickColours {
        groups: vec![("a".into(), format!("#0000{run:02}"))],
        ..Default::default()
    }
}

fn load(file: &str, name: &str) -> QuickRequest {
    QuickRequest::Load {
        file: file.into(),
        sheet: None,
        name: name.into(),
    }
}

/// The step `id`'s figures in the record, as the nth run asks for them.
fn figures_of(
    record: &GuidedAnalysis,
    id: GuidedStepId,
    change: impl Fn(&mut QuickSettings),
) -> Vec<QuickRequest> {
    let step = step_result::step(record, id).unwrap();
    let there = |r: &&QuickRequest| step.figures.iter().any(|figure| draws_figure(r, figure));
    let mut requests: Vec<_> = step.requests.iter().filter(there).cloned().collect();
    for request in &mut requests {
        if let QuickRequest::Plot { settings, .. } = request {
            change(settings);
        }
    }
    requests
}

/// `None` when there is nothing to do that with.
fn start(asks: Asks, run: usize, root: &Path) -> Option<StepRunStart> {
    let record = guided::read(root).unwrap();
    let card = folder::card(root).unwrap();
    let done = |id| step_result::finished(step_result::step(&record, id).unwrap().status);
    let recolours = |settings: &mut QuickSettings| settings.colours = Some(colours(run));
    let start = StepRunStart {
        session: "r".into(),
        words: "Working…".into(),
        step: Some(asks.step()),
        ..Default::default()
    };
    Some(match asks {
        Asks::Changed => StepRunStart {
            requests: vec![
                load(COUNTS, "counts"),
                QuickRequest::Differential {
                    table: "counts".into(),
                    settings: Box::new(QuickDeSettings {
                        method: QuickDeMethod::Deseq2,
                        chip: false,
                        fragments: false,
                        design: QuickDeDesign {
                            formula: format!("~ run{run}"),
                            factors: Vec::new(),
                            numeric: None,
                            combined: None,
                        },
                        reduced: None,
                        batch: Default::default(),
                        shrink: false,
                        quality_weights: false,
                        low_expression: None,
                        gene: "gene".into(),
                        label: None,
                        samples: vec!["s1".into(), "s2".into()],
                        cutoffs: card.cutoffs,
                        outputs: vec![QuickDeOutput {
                            name: format!("de_{run}"),
                            comparison: comparison(),
                            contrast: QuickDeContrast::Levels {
                                factor: "group".into(),
                                higher: "a".into(),
                                lower: "b".into(),
                                at: Default::default(),
                            },
                        }],
                        normalized: format!("normalized_{run}"),
                        directory: "results".into(),
                        library_sizes: None,
                        normalise: None,
                        annotation_file: None,
                    }),
                },
            ],
            card: Some(Box::new(card)),
            ..start
        },
        Asks::Pathways | Asks::Nothing => {
            let changed = step_result::step(&record, GuidedStepId::Changed).unwrap();
            let table = step_kept::ran_with(&changed.requests)?.outputs[0]
                .name
                .clone();
            let object = format!("go_{run}{}", if asks == Asks::Nothing { "_0" } else { "" });
            StepRunStart {
                requests: vec![
                    load(&format!("results/{table}.csv"), &table),
                    QuickRequest::Enrich {
                        table,
                        settings: Box::new(QuickEnrichSettings {
                            gene: "gene".into(),
                            ids: GeneIds::Ensembl,
                            organism: "human".into(),
                            fc: "fc".into(),
                            padj: "padj".into(),
                            pvalue: None,
                            cutoffs: card.cutoffs,
                            choices: QuickEnrichChoices::default(),
                            comparison: Some(comparison()),
                            tables: vec![format!("{object}_up")],
                            object,
                            directory: "results".into(),
                            regions: None,
                        }),
                    },
                ],
                card: Some(Box::new(card)),
                ..start
            }
        }
        Asks::Cutoffs | Asks::CutoffsAndColours if done(GuidedStepId::Changed) => {
            let new = asks == Asks::CutoffsAndColours;
            let requests = figures_of(&record, GuidedStepId::Changed, |settings| {
                settings.cutoffs = cutoffs(run);
                if new {
                    recolours(settings);
                }
            });
            let then = |id| {
                let figures = figures_of(&record, id, recolours).into_iter();
                figures.map(move |request| (id, request))
            };
            let then = then(GuidedStepId::Quality).chain(then(GuidedStepId::Pathways));
            StepRunStart {
                work: StepRunWork::Cutoffs {
                    cutoffs: cutoffs(run),
                    colours: new.then(|| colours(run)),
                    then: then.filter(|_| new).collect(),
                },
                requests,
                ..start
            }
        }
        Asks::Redraw => {
            let titled = |settings: &mut QuickSettings| {
                settings.figure = Some(QuickFigure {
                    title: Some(format!("run {run}")),
                    ..Default::default()
                });
            };
            let all = [
                GuidedStepId::Quality,
                GuidedStepId::Changed,
                GuidedStepId::Pathways,
            ]
            .into_iter()
            .flat_map(|id| {
                let figures = figures_of(&record, id, titled).into_iter();
                figures.map(move |request| (id, request))
            });
            let (steps, requests) = all.unzip();
            StepRunStart {
                step: None,
                work: StepRunWork::Redraw { steps },
                requests,
                ..start
            }
        }
        Asks::Figure if done(GuidedStepId::Changed) => {
            let mut request = figures_of(&record, GuidedStepId::Changed, |_| ()).remove(0);
            if let QuickRequest::Plot { plot, settings, .. } = &mut request {
                *plot = QuickPlot::SignalView;
                settings.regions = true;
                settings.signal = Some(Box::new(QuickSignal {
                    name: format!("gene{}", run % 2),
                    genome: format!("run {run}"),
                    ..Default::default()
                }));
            }
            StepRunStart {
                step: None,
                work: StepRunWork::Figure,
                requests: vec![request],
                ..start
            }
        }
        Asks::Missing => {
            let id = [GuidedStepId::Changed, GuidedStepId::Pathways]
                .into_iter()
                .find(|id| drawable(root, &record, &card, *id))?;
            let lacks = missing(step_result::step(&record, id)?);
            StepRunStart {
                step: Some(id),
                work: StepRunWork::Missing,
                requests: lacks.into_iter().cloned().collect(),
                ..start
            }
        }
        _ => return None,
    })
}

fn step_asked(sim: &Sim) -> GuidedStepId {
    sim.file.step().unwrap()
}

/// Every file says the request that it was made for.
pub(super) fn makes(sim: &Sim, request: &QuickRequest) -> Option<(String, Vec<u8>)> {
    Some(match request {
        QuickRequest::Differential { settings, .. } => (
            format!("results/{}.csv", settings.outputs[0].name),
            format!("{}\n1\n", settings.design.formula).into_bytes(),
        ),
        QuickRequest::Enrich { settings, .. } => (
            format!("results/{}.csv", settings.tables[0]),
            format!("{}\n1\n", settings.object).into_bytes(),
        ),
        QuickRequest::Plot { .. } => {
            let file = run::figure_file_of(sim.root(), step_asked(sim), request);
            (file.unwrap()?, serde_json::to_vec(request).unwrap())
        }
        _ => return None,
    })
}

pub(super) fn reply(sim: &Sim, request: &QuickRequest) -> Said {
    let table = |name: &str| json!({"name": name, "rows": 1, "columns": []});
    Said::Reply(match request {
        QuickRequest::Load { name, .. } => json!({ "table": table(name) }),
        QuickRequest::Differential { settings, .. } => json!({
            "facts": {"formula": settings.design.formula, "test": "a test", "methods": "Methods."},
            "tables": [{
                "table": table(&settings.outputs[0].name), "gene": "gene", "changed": 1,
            }],
        }),
        QuickRequest::Enrich { settings, .. } => json!({
            "facts": {"up": usize::from(!settings.object.ends_with("_0")), "down": 0},
            "tables": [table(&settings.tables[0])],
        }),
        QuickRequest::Plot { settings, plot, .. } => {
            let file = run::figure_file_of(sim.root(), step_asked(sim), request).unwrap();
            let label = sandhill_proto::figure_label(*plot, settings);
            let label = label.unwrap_or_else(|| "A figure".into());
            json!({"figures": [{"file": file, "label": label}]})
        }
        _ => json!({}),
    })
}

/// A copy of [`made_once`], in a folder of its own.
fn world() -> Sim {
    static MADE: OnceLock<(tempfile::TempDir, String)> = OnceLock::new();
    let (from, project) = MADE.get_or_init(made_once);
    let dir = tempfile::tempdir().unwrap();
    let copied = Command::new("cp")
        .arg("-R")
        .args([from.path().join("."), dir.path().to_owned()])
        .status();
    assert!(copied.unwrap().success());
    let name = Path::new(project).file_name().unwrap();
    let project = dir.path().join(name).to_string_lossy().into_owned();
    let changed = start(Asks::Changed, 0, Path::new(&project)).unwrap();
    Sim::begins(Of::Parts, dir, project, changed)
}

/// An analysis with a Quality check, and what the others need.
fn made_once() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let project = analysis(Of::Parts, dir.path());
    let root = Path::new(&project);
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join(COUNTS), "gene\ts1\ts2\nTP53\t3\t4\n").unwrap();
    folder::change_card(root, |mut card: QuickCard| {
        card.cutoffs = cutoffs(0);
        let counts = json!({"name": "counts", "file": COUNTS, "kind": {"value": "counts",
            "source": "found"}});
        if let Ok(counts) = serde_json::from_value(counts) {
            card.tables = vec![counts];
        }
        card
    })
    .unwrap();
    guided::write_run(root, |analysis| {
        let request = QuickRequest::Plot {
            plot: QuickPlot::Pca,
            table: "counts".into(),
            settings: Default::default(),
            output: None,
        };
        let file = run::figure_file_of(root, GuidedStepId::Quality, &request)?.unwrap();
        fs::write(root.join(&file), figure(&request))?;
        let step = step_result::step_mut(analysis, GuidedStepId::Quality).unwrap();
        step.requests = vec![request];
        step.set_figures(vec![GuidedFigure {
            file,
            label: "PCA".into(),
            plot: Some(QuickPlot::Pca),
            table: Some("counts".into()),
        }]);
        Ok(saves())
    })
    .unwrap();
    let first = start(Asks::Changed, 0, root).unwrap();
    let mut sim = Sim::begins(Of::Parts, dir, project, first);
    ends(&mut sim);
    let pathways = start(Asks::Pathways, 1, sim.root()).unwrap();
    sim.starts(1, pathways);
    ends(&mut sim);
    guided::write_run(sim.root(), |analysis| {
        for step in &mut analysis.steps {
            step.status = GuidedStatus::Done;
        }
        Ok(saves())
    })
    .unwrap();
    (sim.dir, sim.project)
}

fn figure(request: &QuickRequest) -> Vec<u8> {
    let mut what = serde_json::to_vec(request).unwrap();
    what.extend(b"IEND\xaeB`\x82");
    what
}

fn ends(sim: &mut Sim) {
    for _ in 0..90 {
        if !sim.next(Killed::No) {
            break;
        }
        sim.happens(Happens::Answers);
    }
    assert!(
        sim.file
            .end
            .as_ref()
            .is_some_and(|end| end.kept && end.error.is_none()),
        "{:?}",
        sim.file.end
    );
}

/// What the record says and what the files hold, once whoever opens the
/// project next has it.
fn holds(sim: &Sim) -> std::result::Result<(), TestCaseError> {
    let root = sim.root();
    drop(guided::record_lock(root).unwrap());
    let record = guided::read(root).unwrap();
    for step in &record.steps {
        let mut made = Vec::new();
        let mut cut = None;
        for request in &step.requests {
            match request {
                QuickRequest::Differential { settings, .. } => {
                    let name = &settings.outputs[0].name;
                    let file = fs::read_to_string(root.join(format!("results/{name}.csv")));
                    prop_assert_eq!(file.unwrap(), format!("{}\n1\n", settings.design.formula));
                    made.push(name.clone());
                    cut = Some(settings.cutoffs);
                }
                QuickRequest::Enrich { settings, .. } => {
                    let name = &settings.tables[0];
                    let file = fs::read_to_string(root.join(format!("results/{name}.csv")));
                    prop_assert_eq!(file.unwrap(), format!("{}\n1\n", settings.object));
                    made.push(settings.object.clone());
                }
                _ => {}
            }
        }
        for request in &step.requests {
            let QuickRequest::Plot {
                table, settings, ..
            } = request
            else {
                continue;
            };
            // It is drawn from the tables beside it, at their cutoffs.
            prop_assert!(made.is_empty() || made.contains(table), "{:?}", step.id);
            prop_assert!(cut.is_none_or(|cut| cut == settings.cutoffs));
            let file = run::figure_file_of(root, step.id, request)
                .unwrap()
                .unwrap();
            let shown = step.figures.iter().any(|figure| figure.file == file);
            let there = fs::read(root.join(&file)).ok();
            if shown {
                prop_assert_eq!(there, Some(figure(request)), "{}", file);
            } else {
                prop_assert!(there.is_none(), "{} is of other tables", file);
                prop_assert!(!step_result::finished(step.status), "{}", file);
            }
        }
        for figure in &step.figures {
            let of = step.requests.iter().filter(|r| draws_figure(r, figure));
            prop_assert_eq!(of.count(), 1, "{}", figure.file);
        }
    }
    Ok(())
}

fn asks() -> impl Strategy<Value = Asks> {
    prop_oneof![
        3 => Just(Asks::Changed),
        2 => Just(Asks::Pathways),
        1 => Just(Asks::Nothing),
        1 => Just(Asks::Cutoffs),
        2 => Just(Asks::CutoffsAndColours),
        2 => Just(Asks::Redraw),
        1 => Just(Asks::Figure),
        3 => Just(Asks::Missing),
    ]
}

proptest! {
    // A case is some forty saves, each to the disk. `PROPTEST_CASES`, as the
    // weekly checks set it, goes over this.
    #![proptest_config(ProptestConfig {
        cases: ProptestConfig::default().cases.div_ceil(4),
        ..ProptestConfig::default()
    })]

    /// Wherever the daemon is killed, whatever becomes of R, and however old
    /// the record is that a window saves: tables, figures, cutoffs and the
    /// record go together at every moment.
    #[test]
    fn what_the_record_shows_is_what_the_files_hold(
        runs in prop::collection::vec(
            (asks(), any::<bool>(), prop::collection::vec(happens(), 0..24)),
            1..4,
        ),
    ) {
        let mut sim = world();
        holds(&sim)?;
        for (at, (asks, chooses, events)) in runs.into_iter().enumerate() {
            let run = at + 2;
            // A choice of the step waits for a run: a suggestion was applied.
            if chooses && asks.is_step() {
                sim.chooses(asks.step());
            }
            let Some(start) = start(asks, run, sim.root()) else {
                continue;
            };
            let asked = start.clone();
            let id = asked.step.unwrap_or(asks.step());
            let before = guided::read(sim.root()).unwrap();
            sim.starts(run, start);
            for event in events {
                sim.happens(event);
                holds(&sim)?;
            }
            for _ in 0..90 {
                if !sim.next(Killed::No) {
                    break;
                }
                holds(&sim)?;
                sim.happens(Happens::Answers);
            }
            let end = sim.file.end.clone().unwrap();
            prop_assert!(end.kept && end.unsaved.is_none(), "{:?}", end);
            prop_assert!(!sim.root().join(".sandhill/staged").exists());
            let record = guided::read(sim.root()).unwrap();
            let step = |record: &GuidedAnalysis| {
                step_result::step(record, id).unwrap().clone()
            };
            let (was, now) = (step(&before), step(&record));
            let first = sim.file.first.is_some();
            // Those without the project hear which part is there.
            let left = sim.file.news(end.at_ms, None).end.unwrap().left.unwrap();
            let whole = end.how == StepRunHow::Finished;
            prop_assert_eq!(left == StepRunLeft::Result, whole);
            let tables = first || asks == Asks::Missing;
            prop_assert_eq!(left == StepRunLeft::Tables, tables && !whole);
            // Only a step's own run is in History, once: with its tables,
            // or with the last of its figures.
            let line = asks.is_step()
                && matches!(end.how, StepRunHow::Finished | StepRunHow::Stopped)
                || asks == Asks::Missing && whole;
            prop_assert_eq!(now.history.len(), was.history.len() + usize::from(line));
            if !(asks.is_step() || asks == Asks::Missing) || !whole {
                prop_assert_eq!(was.last_run_ms, now.last_run_ms);
            }
            // What a step lacks can be drawn from its tables from then on,
            // however a later run of it ends that makes no others.
            let card = folder::card(sim.root()).unwrap();
            let lacks = !missing(&now).is_empty();
            let can = lacks && (first || was.undrawn.is_some());
            prop_assert_eq!(now.undrawn.is_some(), can);
            prop_assert_eq!(drawable(sim.root(), &record, &card, id), can);
            if asks.is_step() {
                let own = now.requests.starts_with(&asked.requests);
                prop_assert_eq!(own, first, "{:?} {:?} {:?}", end, now.requests, asked.requests);
                if first {
                    let done = end.how == StepRunHow::Finished;
                    prop_assert_eq!(now.status == GuidedStatus::Done, done);
                    prop_assert_eq!(now.figures.is_empty(), !done || asks == Asks::Nothing);
                } else {
                    prop_assert_eq!(&now.figures, &was.figures);
                    prop_assert_eq!(&now.requests, &was.requests);
                }
                // Stop before its tables gives back what only its own
                // choices had taken, and the tables of a run take it for good.
                if first {
                    prop_assert!(now.untried.is_none());
                } else if end.how == StepRunHow::Stopped {
                    let mut stopped = before.clone();
                    step_result::restore(&mut stopped, asks.step());
                    let was = step(&stopped);
                    prop_assert_eq!((now.status, &now.untried), (was.status, &was.untried));
                }
            } else if asks == Asks::Missing {
                prop_assert_eq!(&now.requests, &was.requests);
                // The figures it drew, all of them or some, and no table.
                let files = |step: &GuidedStep| {
                    let files = step.figures.iter().map(|figure| figure.file.clone());
                    files.collect::<HashSet<_>>()
                };
                let mut outputs: HashSet<_> = was.outputs.iter().cloned().collect();
                prop_assert!(!whole || files(&now).len() > files(&was).len());
                outputs.extend(files(&now));
                prop_assert_eq!(now.outputs.iter().cloned().collect::<HashSet<_>>(), outputs);
                prop_assert_eq!(now.status == GuidedStatus::Done, whole);
                prop_assert!(now.figures.len() >= was.figures.len());
            } else {
                // Nothing of them makes a step out of date, or finishes one.
                prop_assert_eq!(now.status, was.status);
            }
            let ran = step_kept::ran_with(&step_result::step(&record, GuidedStepId::Changed)
                .unwrap().requests).unwrap().clone();
            if let StepRunWork::Cutoffs { cutoffs, colours, .. } = &asked.work {
                prop_assert_eq!(ran.cutoffs == *cutoffs, first);
                if first && colours.is_some() {
                    prop_assert_eq!(&record.figure_colours, colours);
                } else {
                    prop_assert_eq!(&record.figure_colours, &before.figure_colours);
                }
            }
            prop_assert_eq!(card.cutoffs, ran.cutoffs);
            let known = card.tables.iter().find(|t| t.name == ran.outputs[0].name);
            let known = known.and_then(|table| table.differential.clone());
            prop_assert_eq!(known.and_then(|d| d.comparison), Some(Known::found(comparison())));
        }
    }
}

/// A step's result, times and names of runs aside, with the script and
/// every file of the results.
type Left = (serde_json::Value, Vec<String>, Vec<(String, Vec<u8>)>);

fn result(sim: &Sim, id: GuidedStepId) -> Left {
    let root = sim.root();
    let record = guided::read(root).unwrap();
    let mut step = step_result::step(&record, id).unwrap().clone();
    assert_eq!(step.last_run_ms.is_some(), !step.history.is_empty());
    step.last_run_ms = None;
    step.written = None;
    step.history.retain(|line| line.stopped_ms.is_none());
    for line in &mut step.history {
        (line.at_ms, line.elapsed_ms) = (0, line.elapsed_ms.map(|_| 0));
    }
    let mut files = Vec::new();
    for folder in ["results", "results/figures"] {
        for file in fs::read_dir(root.join(folder)).unwrap().flatten() {
            if file.path().is_file() {
                let name = format!("{folder}/{}", file.file_name().to_string_lossy());
                files.push((name, fs::read(file.path()).unwrap()));
            }
        }
    }
    files.sort();
    let script = fs::read_to_string(root.join("steps.R")).unwrap();
    let script = script.lines().map(str::to_owned).collect();
    (serde_json::to_value(step).unwrap(), script, files)
}

/// What a run of `asks` leaves that nothing disturbs.
fn whole(asks: Asks) -> &'static Left {
    static EACH: [OnceLock<Left>; 2] = [const { OnceLock::new() }; 2];
    EACH[usize::from(asks == Asks::Pathways)].get_or_init(|| {
        let mut sim = world();
        let start = start(asks, 2, sim.root()).unwrap();
        sim.starts(2, start);
        ends(&mut sim);
        result(&sim, asks.step())
    })
}

/// What the tables of a step were made from, or they themselves, changed.
#[derive(Clone, Copy, Debug)]
enum Changes {
    /// The nth of its tables, and whether that is as it was again.
    Table(usize, bool),
    Groups(bool),
    Cutoffs(bool),
    /// A choice of the nth step before it, which no run has used, and back.
    Choice(usize, bool),
    /// The nth step before it ran again, or its data changed.
    Before(usize),
    /// Its own data changed.
    Itself,
}

fn changes() -> impl Strategy<Value = Changes> {
    prop_oneof![
        3 => (0..3usize, any::<bool>()).prop_map(|(nth, back)| Changes::Table(nth, back)),
        2 => any::<bool>().prop_map(Changes::Groups),
        2 => any::<bool>().prop_map(Changes::Cutoffs),
        3 => (0..3usize, any::<bool>()).prop_map(|(nth, back)| Changes::Choice(nth, back)),
        1 => (0..3usize).prop_map(Changes::Before),
        1 => Just(Changes::Itself),
    ]
}

/// A run of `asks` that ends at the `figure`th of its figures.
fn cut(asks: Asks, figure: usize, by: Happens) -> Sim {
    let mut sim = world();
    let start = start(asks, 2, sim.root()).unwrap();
    sim.starts(2, start);
    while sim.file.first_kept().is_none() {
        assert!(sim.next(Killed::No));
        sim.happens(Happens::Answers);
    }
    let figures = sim.file.requests().count() - sim.file.start.requests.len();
    let upto = sim.file.start.requests.len() + figure % figures;
    while sim.file.answers.len() < upto || sim.file.token.is_none() {
        sim.happens(Happens::Answers);
        assert!(sim.next(Killed::No));
    }
    sim.happens(by);
    while sim.next(Killed::No) {
        sim.happens(Happens::Answers);
    }
    sim
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: ProptestConfig::default().cases.div_ceil(4),
        ..ProptestConfig::default()
    })]

    /// A run ended between its tables and its last figure, whatever ended
    /// it, and those that it lacks drawn from the tables in as many runs as
    /// that takes: in the end the project is as one run would have left it.
    #[test]
    fn missing_figures_make_what_one_run_would_have(
        asks in prop_oneof![Just(Asks::Changed), Just(Asks::Pathways)],
        figure in 0..3usize,
        by in prop_oneof![
            Just(Happens::Stop), Just(Happens::Dies), Just(Happens::Fails), Just(Happens::Lacks),
        ],
        runs in prop::collection::vec(prop::collection::vec(happens(), 0..16), 0..3),
    ) {
        let mut sim = cut(asks, figure, by);
        let mut in_order = !matches!(by, Happens::Fails | Happens::Lacks);
        for events in runs.into_iter().chain([Vec::new()]) {
            holds(&sim)?;
            let Some(start) = start(Asks::Missing, 3, sim.root()) else {
                break;
            };
            sim.starts(3, start);
            in_order &= !events.iter().any(|e| matches!(e, Happens::Fails | Happens::Lacks));
            for event in events {
                sim.happens(event);
                holds(&sim)?;
            }
            while sim.next(Killed::No) {
                sim.happens(Happens::Answers);
            }
        }
        let mut now = result(&sim, asks.step());
        let mut whole = whole(asks).clone();
        if !in_order {
            // One that failed the first time has its line after the others'.
            now.1.sort();
            whole.1.sort();
        }
        prop_assert_eq!(now, whole);
    }

    /// The missing figures can be drawn exactly as long as the tables, and
    /// everything that they were made from, are as they were.
    #[test]
    fn missing_figures_are_drawn_only_from_tables_in_date(
        asks in prop_oneof![Just(Asks::Changed), Just(Asks::Pathways)],
        all in prop::collection::vec(changes(), 1..12),
    ) {
        let sim = cut(asks, 0, Happens::Stop);
        let (root, id) = (sim.root(), asks.step());
        let record = guided::read(root).unwrap();
        let step = step_result::step(&record, id).unwrap();
        let tables = step.undrawn.as_ref().unwrap().tables.keys();
        let tables: Vec<_> = tables.map(|file| (root.join(file), fs::read(root.join(file)).unwrap())).collect();
        prop_assert!(!tables.is_empty());
        let earlier: Vec<_> = record.steps.iter().take_while(|s| s.id != id).map(|s| s.id).collect();
        let mut changed = vec![false; tables.len()];
        let (mut groups, mut cutoffs_changed, mut gone) = (false, false, false);
        let mut waits = std::collections::BTreeSet::new();
        for change in all {
            match change {
                Changes::Table(nth, back) => {
                    let nth = nth % tables.len();
                    let (file, was) = &tables[nth];
                    let other = [was, &b"more\n"[..]].concat();
                    fs::write(file, if back { was } else { &other }).unwrap();
                    changed[nth] = !back;
                }
                Changes::Groups(back) => {
                    groups = !back;
                    folder::change_card(root, |mut card| {
                        let pairs = vec![("s1".to_owned(), "a".to_owned())];
                        let other = sandhill_proto::QuickFactor::from_pairs("group".into(), pairs);
                        card.factors = groups.then(|| Known::found(vec![other]));
                        card
                    }).unwrap();
                }
                Changes::Cutoffs(back) => {
                    cutoffs_changed = !back;
                    folder::change_card(root, |mut card| {
                        card.cutoffs = cutoffs(if back { 0 } else { 5 });
                        card
                    }).unwrap();
                }
                Changes::Choice(..) | Changes::Before(_) | Changes::Itself => {
                    guided::write_run(root, |analysis| {
                        match change {
                            Changes::Choice(nth, back) => {
                                let before = earlier[nth % earlier.len()];
                                if back {
                                    step_result::restore(analysis, before);
                                    waits.remove(&nth.rem_euclid(earlier.len()));
                                } else {
                                    let stands = step_result::step(analysis, before)
                                        .is_some_and(step_result::stands);
                                    step_result::outdate_choices(analysis, before);
                                    if stands {
                                        waits.insert(nth % earlier.len());
                                    }
                                }
                            }
                            Changes::Before(nth) => {
                                step_result::outdate_after(analysis, earlier[nth % earlier.len()]);
                                gone = true;
                            }
                            _ => {
                                step_result::outdate_stopped(analysis, id);
                                gone = true;
                            }
                        }
                        Ok(saves())
                    }).unwrap();
                }
            }
            let record = guided::read(root).unwrap();
            let card = folder::card(root).unwrap();
            let cutoffs_count = asks == Asks::Changed && cutoffs_changed;
            let same = !(gone || groups || cutoffs_count || !waits.is_empty())
                && !changed.contains(&true);
            prop_assert_eq!(drawable(root, &record, &card, id), same, "after {:?}", change);
            // The windows know all but the files.
            prop_assert!(step_undrawn::in_date(&record, &card, id) || !same);
            let mut asked = sim.file.start.clone();
            asked.work = StepRunWork::Missing;
            asked.author = None;
            asked.requests = missing(step_result::step(&record, id).unwrap())
                .into_iter().cloned().collect();
            let begins = RunFile::new(sim.project.clone(), asked, 9);
            prop_assert_eq!(begins.is_ok(), same);
        }
    }
}

/// The first part of a run can't come into the project any more: nobody is
/// told that it is there, and those without the project hear that it is
/// lost. One that was there before stays told.
#[test]
fn a_first_part_is_told_only_where_it_is() {
    for asks in [Asks::Changed, Asks::Cutoffs] {
        for (came, moved) in [(false, true), (false, false), (true, true)] {
            let mut sim = world();
            let start = start(asks, 2, sim.root()).unwrap();
            sim.starts(2, start);
            // Its lines are in the script before the project has it.
            while !sim.file.first_waits() {
                assert!(sim.next(Killed::No));
                sim.happens(Happens::Answers);
            }
            while came && sim.file.first_kept().is_none() {
                assert!(sim.next(Killed::No));
            }
            if moved {
                sim.file.strayed(MOVED, sim.now);
            } else {
                // As an older Sandhill, which knows nothing of the run.
                guided::write_run(sim.root(), |analysis| {
                    let step = step_result::step_mut(analysis, asks.step()).unwrap();
                    step.last_run_ms = Some(step.last_run_ms.unwrap_or_default() + 1);
                    Ok(saves())
                })
                .unwrap();
            }
            while sim.next(Killed::No) {}
            let what = format!("{asks:?}, there: {came}, moved: {moved}");
            let state = sim.file.state(sim.now, None);
            let end = state.end.unwrap();
            assert_eq!(state.first.is_some(), came, "{what}");
            assert_eq!(end.how, StepRunHow::Failed, "{what}");
            let told = sim.file.news(sim.now, None).end.unwrap();
            if !came {
                assert!(end.error.unwrap().contains("was not saved"), "{what}");
                assert_eq!(told.left, Some(StepRunLeft::Lost), "{what}");
            }
        }
    }
}

/// What waited to be saved, and was tried again as something else was asked
/// for, is said to be saved only where it is.
#[test]
fn what_waited_is_said_to_be_there_only_where_it_is() {
    const SAVED: &str = "only just been saved";
    const LOST: &str = "was not saved";
    for asks in [Asks::Changed, Asks::Cutoffs, Asks::Redraw] {
        for (event, elsewhere, said) in [
            (Happens::Answers, false, Some(SAVED)),
            (Happens::Answers, true, Some(LOST)),
            (Happens::Fails, false, None),
            (Happens::Stop, false, None),
            (Happens::Dies, false, None),
        ] {
            let mut sim = world();
            let start = start(asks, 2, sim.root()).unwrap();
            sim.starts(2, start);
            assert!(sim.next(Killed::No));
            if elsewhere {
                // As an older Sandhill, which knows nothing of the run.
                guided::write_run(sim.root(), |analysis| {
                    for step in &mut analysis.steps {
                        step.last_run_ms = Some(step.last_run_ms.unwrap_or_default() + 1);
                        step.requests.truncate(1);
                    }
                    Ok(saves())
                })
                .unwrap();
            }
            sim.happens(event);
            while sim.next(Killed::No) {
                sim.happens(event);
            }
            let what = format!("{asks:?}, {event:?}, elsewhere: {elsewhere}");
            let told = sim.file.first_this(None);
            let as_said = match (&told, said) {
                (Some(told), Some(said)) => told.contains(said),
                (told, said) => told.is_none() && said.is_none(),
            };
            assert!(as_said, "{what}: {told:?}");
            let waits = sim.file.first_this(Some("it is locked.")).unwrap();
            assert!(waits.ends_with("saved yet: it is locked."), "{waits}");
        }
    }
    // One figure that couldn't be drawn doesn't hide the others.
    let mut sim = world();
    let start = start(Asks::Redraw, 2, sim.root()).unwrap();
    sim.starts(2, start);
    assert!(sim.next(Killed::No));
    sim.happens(Happens::Fails);
    while sim.next(Killed::No) {
        sim.happens(Happens::Answers);
    }
    assert_eq!(sim.file.end.as_ref().unwrap().how, StepRunHow::Failed);
    assert!(sim.file.first_this(None).unwrap().contains(SAVED));
}
