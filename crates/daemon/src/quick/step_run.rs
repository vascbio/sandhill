//! A Guide step that the daemon carries (Juanjose, 2026-12-23, Q1801 A,
//! `docs/design/done/guide-background-plan.md`, section 3): the run file, what
//! comes next in a run, and its one writer. Nothing here talks to R or
//! Python; `server/step_runs.rs` does.
//!
//! The run file is written before anything is done, so a daemon that ends
//! at any moment leaves the next one what it needs: which request R is at,
//! the answers so far, how the run ended, and what is in the project.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    GuideChangeRow, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep,
    GuidedStepId, QuickProblem, QuickRequest, QuickResult, QuickTable, StepRun, StepRunEnd,
    StepRunHow, StepRunKind, StepRunStart, StepRunWork,
};
use serde::{Deserialize, Serialize};

use super::answer::{Adds, Said, Whose, in_words, read};
use super::figure_choices::same_request;
use super::guided::Change;
use super::number::{self, There};
use super::staged::Stage;
use super::{blots, card, folder, guided, record, run, step_choices, step_kept, step_result};
use crate::files::write_atomic;

mod parts;
mod told;

use parts::First;
pub(crate) use told::{Told, told_by_the_record};

const FILE: &str = "run.json";
/// 2: what a run makes is kept beside the results until its end (`staged`).
/// An older Sandhill would write the record and leave the files there, so
/// it must not go on with one. 3: a run can have two parts, and change only
/// figures (`parts`). 4: a run can draw the figures that a step's tables
/// lack.
const VERSION: u32 = 4;

/// R says so before it draws; the figures after it need them too.
const MISSING: &str = "Missing R packages:";

/// Whether the daemon carries `step` of an analysis of this kind; `None`
/// is the reading of single-cell's samples.
pub fn carries(kind: GuidedKind, step: Option<GuidedStepId>) -> bool {
    use GuidedStepId::*;
    let Some(id) = step else {
        return kind == GuidedKind::SingleCell;
    };
    match kind {
        GuidedKind::SingleCell => matches!(
            id,
            Samples | Quality | Normalise | Clusters | Markers | Names | Compare | Pathways
        ),
        _ => step_kept::keeps(kind, id) || step_kept::two_parts(kind, id),
    }
}

/// Whether `request` reads the original inputs, which may have moved.
pub fn reads_input(analysis: &GuidedAnalysis, request: &QuickRequest) -> bool {
    match request {
        QuickRequest::Load { file, .. } | QuickRequest::Sheets { file } => {
            analysis.inputs.iter().any(|input| input.file == *file)
        }
        QuickRequest::LoadGeoCounts { .. }
        | QuickRequest::ScRead { .. }
        | QuickRequest::ScQuality { .. }
        | QuickRequest::ScQualityPython { .. } => true,
        _ => false,
    }
}

/// The one Guide whose runs were carried before the run file said whose
/// they were.
fn single_cell() -> GuidedKind {
    GuidedKind::SingleCell
}

/// What this Sandhill reads of a run that a newer one began. These keep
/// their names and what they mean in every version, and so does the run's
/// id, as its folder's name and in that of what it makes (`Stage::name`).
#[derive(Deserialize)]
pub(crate) struct Newer {
    version: u32,
    #[serde(skip)]
    pub id: String,
    pub project: String,
    #[serde(default)]
    number: Option<String>,
}

impl Newer {
    /// `None` for a run that is no newer Sandhill's.
    pub fn read(dir: &Path) -> Option<Self> {
        let run: Self = serde_json::from_slice(&std::fs::read(dir.join(FILE)).ok()?).ok()?;
        let id = dir.file_name()?.to_str()?.to_owned();
        (run.version > VERSION).then_some(Self { id, ..run })
    }

    /// Whether it is of the analysis at `project`, which may have moved
    /// there since, and whose number is `now`.
    pub fn is_of(&self, project: &str, now: Option<&str>) -> bool {
        let there = number::there(Path::new(&self.project), self.number.as_deref());
        if self.project == project {
            there != There::Another
        } else {
            self.number.is_some() && self.number.as_deref() == now && there != There::Same
        }
    }
}

/// A run on the disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RunFile {
    version: u32,
    pub id: String,
    pub project: String,
    /// The analysis's own (`super::number`); a run from an older Sandhill
    /// has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(default = "single_cell")]
    kind: GuidedKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<GuidedLanguage>,
    pub started_ms: i64,
    pub start: StepRunStart,
    /// The steps up to this one, or to the last one whose figures it draws
    /// again, as they were when Run was pressed.
    before: Vec<GuidedStep>,
    /// The rest of the analysis then, for the figures that follow a step's
    /// tables.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    analysis: Option<Box<GuidedAnalysis>>,
    /// A bench Guide's tables that the run reads, by what they held then:
    /// the analyst's answers write them again without a run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    reads: BTreeMap<String, String>,
    /// The folder that has what it makes until all of it is there. None in
    /// a run that an older Sandhill began, which writes on the results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staged: Option<String>,
    /// Stop was asked for: nothing more is sent.
    #[serde(default)]
    pub stop: bool,
    /// Every window has closed the project since.
    #[serde(default)]
    pub closed: bool,
    /// Names the request that R or Python is at, or that was about to be
    /// sent: it is in the code that was sent, and in the answer file's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// It was sent once before, and didn't get there.
    #[serde(default)]
    again: bool,
    /// The finished requests' results, in order.
    #[serde(default)]
    answers: Vec<Answer>,
    /// The first of its two parts, if it has two and that one is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first: Option<First>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Answer {
    /// With a problem: a figure that couldn't be drawn. The ones after it
    /// still are, and the run fails at its end with every reason.
    result: QuickResult,
    /// What it adds to `steps.R`, until it is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    adds: Option<Adds>,
}

/// How a run ended, decided once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct End {
    pub how: StepRunHow,
    at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    problem: Option<QuickProblem>,
    /// Why a Western blot's own figure couldn't be made after its groups
    /// were compared: the comparison stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blot_figure: Option<String>,
    /// Why its result isn't in the project, though it finished: said on the
    /// step's page and in its History.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unsaved: Option<String>,
    /// What it left, for those who don't have the project open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    told: Option<Told>,
    /// Its result is in the project, or there is nothing to put there.
    #[serde(default)]
    pub kept: bool,
}

/// Why the result of a run that finished isn't in the project: History's
/// words, after "result not saved: ".
const RAN_SINCE: &str = "the step had run again before this run ended, and that result stays";

pub(crate) const MOVED: &str = "the analysis’s folder was renamed or moved while the step ran";
pub(crate) const REPLACED: &str =
    "the analysis was deleted while the step ran, and another one has its folder now";
pub(crate) const TWO_AT_ONCE: &str =
    "the project was open by two paths, and a run that began later went on in the other window";

impl End {
    fn new(how: StepRunHow, at_ms: i64) -> Self {
        Self {
            how,
            at_ms,
            error: None,
            problem: None,
            blot_figure: None,
            unsaved: None,
            told: None,
            kept: false,
        }
    }

    /// How the windows and an agent hear of it.
    fn shown(&self) -> StepRunHow {
        match self.unsaved {
            Some(_) => StepRunHow::Failed,
            None => self.how,
        }
    }

    /// The page's words for a result that isn't there.
    fn lost(&self) -> Option<String> {
        let why = self.unsaved.as_ref()?;
        Some(format!("The result of this run was not saved: {why}."))
    }
}

/// What a request's R or Python is at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kernel {
    Busy,
    /// Done with the request, or not asked yet.
    Free,
    Gone,
}

/// What there is to see of the request that [`RunFile::token`] names.
pub(crate) struct Seen {
    pub kernel: Kernel,
    /// The session was given it.
    pub sent: bool,
    /// R or Python began it.
    pub begun: bool,
    /// Its answer, and when it was there.
    pub said: Option<(Said, i64)>,
}

/// What a run needs next.
pub(crate) enum Next {
    /// The last answer's lines go into `steps.R`.
    Record,
    Send(QuickRequest),
    Wait,
    Take(Said, i64),
    End(StepRunHow),
    /// The end is decided: it goes into the project.
    Write,
    Nothing,
}

impl RunFile {
    pub fn new(project: String, mut start: StepRunStart, now_ms: i64) -> Result<Self> {
        let mut analysis = guided::read(Path::new(&project))?;
        if let Some(q) = analysis.qpcr.as_deref() {
            for request in &mut start.requests {
                match request {
                    QuickRequest::QpcrCompare { .. } => {
                        if let Some(reason) = q.efficiency_block() {
                            anyhow::bail!("{reason}");
                        }
                        if q.efficiency_review.is_some()
                            && !analysis.steps.iter().any(|s| {
                                s.id == GuidedStepId::ReferenceGenes
                                    && matches!(
                                        s.status,
                                        sandhill_proto::GuidedStatus::Done
                                            | sandhill_proto::GuidedStatus::Warning
                                    )
                            })
                        {
                            anyhow::bail!("Continue Reference genes again before comparing.");
                        }
                    }
                    QuickRequest::Plot {
                        plot:
                            sandhill_proto::QuickPlot::QpcrByGroup
                            | sandhill_proto::QuickPlot::QpcrFoldChanges,
                        settings,
                        ..
                    } => settings.efficiency_note = q.efficiency_caption(),
                    _ => {}
                }
            }
        }
        let reads = if analysis.kind.bench() {
            read_now(Path::new(&project), &start.requests)
        } else {
            BTreeMap::new()
        };
        let mut file = RunFile {
            version: VERSION,
            id: uuid::Uuid::new_v4().simple().to_string(),
            number: number::of(Path::new(&project)),
            project,
            kind: analysis.kind,
            language: Some(analysis.language),
            started_ms: now_ms,
            start,
            reads,
            staged: None,
            before: analysis.steps.clone(),
            analysis: None,
            stop: false,
            closed: false,
            token: None,
            again: false,
            answers: Vec::new(),
            first: None,
            end: None,
        };
        let id = file.place();
        let redrawn = file.redrawn();
        let last = |step: &GuidedStep| step.id == id || redrawn.contains(&step.id);
        let last = analysis.steps.iter().rposition(last);
        let last =
            last.with_context(|| format!("{} is not a step of this analysis.", id.label()))?;
        file.carried(&analysis)?;
        file.before.truncate(last + 1);
        if file.work().is_step() && file.two_parts() {
            analysis.steps.clear();
            file.analysis = Some(Box::new(analysis));
        }
        Ok(file)
    }

    pub fn read(dir: &Path) -> Result<Self> {
        let file: Self = serde_json::from_slice(&std::fs::read(dir.join(FILE))?)?;
        if !(1..=VERSION).contains(&file.version) {
            bail!("it is from another version of Sandhill");
        }
        Ok(file)
    }

    /// Its result isn't in the project and won't be, for the reason `why`:
    /// History has it.
    pub fn gives_way(&self, why: &str) -> Result<()> {
        let end = self.end.as_ref();
        if !self.work().is_step() {
            return Ok(());
        }
        if end.map_or(self.stop, |end| end.how != StepRunHow::Finished) {
            return Ok(());
        }
        let at_ms = end.map_or_else(crate::journal::now_ms, |end| end.at_ms);
        let line = step_result::Line {
            at_ms,
            took_ms: at_ms - self.started_ms,
            author: self.start.author.clone(),
            changes: Vec::new(),
        };
        guided::write_run(Path::new(&self.project), |analysis| {
            step_result::unsaved_line(analysis, self.place(), line, why);
            step_result::mark_written(analysis, self.place(), None, crate::journal::now_ms());
            Ok(Change {
                saves: true,
                ..Change::none(())
            })
        })
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        write_atomic(&dir.join(FILE), &serde_json::to_vec(self)?)
    }

    /// Keeps what it makes beside the results until its end, in a folder
    /// that `name` gives for the run.
    pub fn stages(&mut self, name: impl FnOnce(&str) -> String) {
        self.staged = Some(name(&self.id));
    }

    pub fn stage(&self) -> Option<Stage> {
        let name = self.staged.as_ref()?;
        Some(Stage::new(Path::new(&self.project), name))
    }

    pub fn answer_file(&self, dir: &Path) -> Option<PathBuf> {
        let token = self.token.as_ref()?;
        Some(dir.join(format!("answer-{token}.json")))
    }

    /// The file beside the answer's that is there once R or Python has
    /// begun the request.
    pub fn begun_file(answer: &Path) -> PathBuf {
        let mut name = answer.as_os_str().to_owned();
        name.push(".begun");
        name.into()
    }

    /// The request that is next goes out under `token`.
    pub fn sends(&mut self, token: String) {
        self.again = self.token.is_some();
        self.token = Some(token);
    }

    /// The step whose place in the record the run has: of several, the
    /// first.
    fn place(&self) -> GuidedStepId {
        let first = match &self.start.work {
            StepRunWork::Step | StepRunWork::Cutoffs { .. } | StepRunWork::Missing => {
                self.start.step
            }
            StepRunWork::Redraw { steps } => {
                let mut all = self.before.iter().map(|step| step.id);
                all.find(|id| steps.contains(id))
            }
            StepRunWork::Figure => Some(GuidedStepId::Changed),
        };
        first.unwrap_or(GuidedStepId::Samples)
    }

    fn root(&self) -> &Path {
        Path::new(&self.project)
    }

    /// The one order in which a run goes on, for the daemon that started it
    /// and for one that finds it on the disk. Stop counts until the end is
    /// decided, also when the answer is there already.
    pub fn next(&self, seen: Seen) -> Next {
        if self.answers.last().is_some_and(|last| last.adds.is_some()) {
            return Next::Record;
        }
        if self.first_waits() {
            return Next::Write;
        }
        if let Some(end) = &self.end {
            return if end.kept { Next::Nothing } else { Next::Write };
        }
        if self.token.is_some() && seen.sent && seen.kernel == Kernel::Busy {
            return Next::Wait;
        }
        if self.stop {
            return Next::End(StepRunHow::Stopped);
        }
        if let (Some(_), Some((said, at_ms))) = (&self.token, seen.said) {
            return Next::Take(said, at_ms);
        }
        let Some(request) = self.request() else {
            return Next::End(StepRunHow::Finished);
        };
        if seen.kernel == Kernel::Gone {
            return Next::End(StepRunHow::KernelEnded);
        }
        // A daemon that ended as it sent the request may have noted it
        // without R or Python ever getting it. Once: where the mark that
        // it began can't be written, nothing goes round for ever.
        let lost = !seen.begun && !self.again;
        if self.token.is_none() || !seen.sent || lost {
            return Next::Send(request.clone());
        }
        Next::End(StepRunHow::Unfinished)
    }

    /// Whether `start` asks for what this run made once more: its result
    /// takes the place of this one's.
    pub fn asked_again(&self, start: &StepRunStart) -> bool {
        let again =
            |request: &QuickRequest| start.requests.iter().any(|r| same_request(request, r));
        match (self.work(), start.work.kind()) {
            (StepRunKind::Step, StepRunKind::Step)
            | (StepRunKind::Missing, StepRunKind::Missing) => self.start.step == start.step,
            (StepRunKind::Cutoffs, StepRunKind::Cutoffs) => true,
            (StepRunKind::Redraw, StepRunKind::Redraw)
            | (StepRunKind::Figure, StepRunKind::Figure) => self.start.requests.iter().all(again),
            _ => false,
        }
    }

    /// Why nothing else begins now that saving what waited was tried again:
    /// it still waits (`unwritten` says why), or it has just come into the
    /// project or been lost, and whoever asks hasn't seen that yet. `None`
    /// for a run that made nothing.
    pub fn first_this(&self, unwritten: Option<&str>) -> Option<String> {
        let (what, many) = match self.work() {
            StepRunKind::Step => (format!("The result of {}", self.name()), false),
            StepRunKind::Cutoffs => ("The new cutoffs and their figures".to_owned(), true),
            StepRunKind::Redraw => ("The figures drawn again".to_owned(), true),
            StepRunKind::Figure => ("The figure from the Signal".to_owned(), false),
            StepRunKind::Missing => ("The missing figures".to_owned(), true),
        };
        if let Some(why) = unwritten {
            let not = if many { "aren't" } else { "isn't" };
            return Some(format!("{what} {not} saved yet: {why}"));
        }
        let end = self.end.as_ref();
        if let Some(lost) = end.and_then(End::lost) {
            return Some(lost);
        }
        let came = end.is_some_and(|end| end.how == StepRunHow::Finished)
            || self.first_kept().is_some()
            || !self.drawn().is_empty();
        let (have, it) = if many {
            ("have", "them")
        } else {
            ("has", "it")
        };
        came.then(|| format!("{what} {have} only just been saved. Look at {it}, then try again."))
    }

    /// Its step as the Guide names it.
    pub fn name(&self) -> &'static str {
        self.place().label_in(self.kind)
    }

    /// The request that R or Python is at, or that is next.
    pub fn request(&self) -> Option<&QuickRequest> {
        self.requests()
            .nth(self.answers.len())
            .map(|(_, asks)| asks)
    }

    /// The step that this request is for.
    pub fn step(&self) -> Option<GuidedStepId> {
        self.requests().nth(self.answers.len())?.0
    }

    /// Reads what R or Python said to the request it was at, and gives its
    /// result: the next one's turn, or the run's end when it says why it
    /// can't go on.
    pub fn take(&mut self, said: Said, at_ms: i64) -> Result<Option<QuickResult>> {
        let analysis = guided::read(Path::new(&self.project))?;
        let whose = Whose::step_of(&analysis);
        let request = self.request().context("the run has no such request")?;
        let said = match self.stage() {
            Some(stage) => stage.said(said),
            None => said,
        };
        match read(request, whose, said) {
            Ok(result) => self.took(whose, result, at_ms),
            Err(err) => {
                self.refused(in_words(format!("{err:#}")), false, at_ms)?;
                Ok(None)
            }
        }
    }

    /// The same with a result that was known without asking.
    pub fn answered(&mut self, result: QuickResult, at_ms: i64) -> Result<()> {
        let analysis = guided::read(Path::new(&self.project))?;
        self.took(Whose::step_of(&analysis), result, at_ms)?;
        Ok(())
    }

    fn took(
        &mut self,
        whose: Whose,
        mut result: QuickResult,
        at_ms: i64,
    ) -> Result<Option<QuickResult>> {
        if let Some(problem) = result.problem {
            let missing = problem.message.starts_with(MISSING);
            self.refused(problem, missing, at_ms)?;
            return Ok(None);
        }
        if self.draws_alone() && result.figures.is_empty() {
            let why = result.sentence;
            let why = why.unwrap_or_else(|| "R drew no picture.".to_owned());
            self.refused(in_words(why), false, at_ms)?;
            return Ok(None);
        }
        if self.stop {
            // Its answer came just before the interrupt: it isn't in
            // `steps.R` either.
            return Ok(None);
        }
        let request = self.request().context("the run has no such request")?;
        if let Some(stage) = self.stage()
            && let Err(err) = stage.check(request, &result)
        {
            self.refused(in_words(format!("{err:#}")), false, at_ms)?;
            return Ok(None);
        }
        // Said once, above the first of the run's lines.
        let author = self.start.author.as_ref();
        let mut adds = Adds::of(
            self.root(),
            request,
            whose,
            &mut result,
            author.filter(|_| self.answers.is_empty()),
            at_ms,
        )?;
        if self.work() == StepRunKind::Missing
            && let Some(made) = self.itself().and_then(|step| step.undrawn.as_ref())
        {
            let own = adds.map(|adds| adds.of_tables(self.root(), made.script));
            adds = own.transpose()?;
        }
        self.goes_on(result.clone(), adds, at_ms)?;
        Ok(Some(result))
    }

    /// The request it was at has its answer.
    fn goes_on(&mut self, result: QuickResult, adds: Option<Adds>, at_ms: i64) -> Result<()> {
        self.token = None;
        self.again = false;
        self.answers.push(Answer { result, adds });
        if self.answers.len() < self.requests().count() {
            return Ok(());
        }
        if self.first.is_none() && self.two_parts() && self.undrawn().next().is_none() {
            return self.first_done(at_ms);
        }
        self.ended(StepRunHow::Finished, at_ms);
        Ok(())
    }

    /// The request it was at couldn't be done. A step's figure leaves the
    /// others to be drawn, unless they lack the same packages.
    pub fn refused(&mut self, mut problem: QuickProblem, missing: bool, at_ms: i64) -> Result<()> {
        if let Some(stage) = self.stage().filter(|_| !missing)
            && let Some(full) = stage.full(&problem.message)
        {
            problem.message = full;
        }
        let step = self.step();
        let request = self.request().cloned();
        let figure = step
            .zip(request)
            .filter(|(_, request)| matches!(request, QuickRequest::Plot { .. }));
        // Each of those drawn again, or that were missing, stands by itself.
        let alone = matches!(self.work(), StepRunKind::Redraw | StepRunKind::Missing);
        let missing = missing && !alone;
        let Some((step, request)) = figure.filter(|_| !missing) else {
            self.ends(StepRunHow::Failed, Some(problem), at_ms);
            return Ok(());
        };
        if !self.stop {
            if let Some(stage) = self.stage() {
                stage.drop_halves();
                if let Some(file) = run::figure_file_of(self.root(), step, &request)? {
                    stage.drop_file(&file);
                }
            }
            let result = QuickResult {
                problem: Some(problem),
                ..QuickResult::default()
            };
            self.goes_on(result, None, at_ms)?;
        }
        Ok(())
    }

    /// Puts the last answer's lines into `steps.R`.
    pub fn record(&mut self) -> Result<()> {
        if let Some(last) = self.answers.last_mut()
            && let Some(adds) = &last.adds
        {
            adds.write(Path::new(&self.project))?;
            last.adds = None;
        }
        Ok(())
    }

    pub fn ended(&mut self, how: StepRunHow, at_ms: i64) {
        self.ends(how, None, at_ms);
    }

    /// Its analysis isn't at its path any more, for the reason `why`: what
    /// it made is written nowhere.
    pub fn strayed(&mut self, why: &str, at_ms: i64) {
        let how = if self.stop {
            StepRunHow::Stopped
        } else {
            StepRunHow::Finished
        };
        self.ended(how, at_ms);
        if let Some(end) = self.end.as_mut().filter(|end| !end.kept) {
            if end.how == StepRunHow::Finished {
                end.unsaved = Some(why.to_owned());
            }
            end.kept = true;
            let told = self.told();
            self.end = self.end.take().map(|end| End { told, ..end });
        }
        self.first = self.first.take().filter(|first| first.kept);
        // Lines for a script that isn't there.
        for answer in &mut self.answers {
            answer.adds = None;
        }
    }

    /// Whether its analysis is where it was.
    pub fn there(&self) -> There {
        number::there(Path::new(&self.project), self.number.as_deref())
    }

    /// Whether its R or Python has something left to be asked.
    pub fn asks_more(&self) -> bool {
        let asked = self.answers.len() + usize::from(self.token.is_some());
        let more = self.two_parts() && self.first.is_none();
        self.end.is_none() && (more || asked < self.requests().count())
    }

    /// Whether the analyst or an agent asked for it: single-cell's samples
    /// are read again by themselves.
    pub fn asked_for(&self) -> bool {
        self.start
            .step
            .is_some_and(|step| step != GuidedStepId::Samples)
    }

    /// Decided once. A figure that couldn't be drawn makes a run fail that
    /// would have finished, but not one that was stopped or lost its R.
    fn ends(&mut self, how: StepRunHow, problem: Option<QuickProblem>, at_ms: i64) {
        if self.end.is_some() {
            return;
        }
        let asked = matches!(how, StepRunHow::Finished | StepRunHow::Failed);
        let undrawn = self.undrawn().filter(|_| asked).cloned();
        let problem = undrawn.chain(problem).reduce(|mut all, next| {
            all.message = format!("{} {}", all.message, next.message);
            all.missing_packages.extend(next.missing_packages);
            all.missing_packages.sort();
            all.missing_packages.dedup();
            all
        });
        let how = if problem.is_some() {
            StepRunHow::Failed
        } else {
            how
        };
        self.end = Some(End {
            error: problem.as_ref().map(|problem| problem.message.clone()),
            problem,
            ..End::new(how, at_ms.max(self.started_ms))
        });
    }

    /// The figures that couldn't be drawn.
    fn undrawn(&self) -> impl Iterator<Item = &QuickProblem> {
        let answers = self.answers.iter();
        answers.filter_map(|answer| answer.result.problem.as_ref())
    }

    /// What was written from a copy of this file. Stop, or the project
    /// closing, may have been noted here meanwhile.
    pub fn keep_from(&mut self, written: Self) {
        self.answers = written.answers;
        self.first = written.first;
        self.end = written.end;
    }

    /// The one writer of the run's result: the step, its line in History
    /// and the steps after it; then the tables on the card. Each part is
    /// there once, however often this is asked again.
    pub fn write(&mut self) -> Result<()> {
        if self.first_waits() {
            return self.write_first();
        }
        let end = self.end.as_ref().context("the run goes on")?;
        let root = Path::new(&self.project);
        let (mut blot_figure, mut unsaved) = (None, None);
        match end.how {
            StepRunHow::Finished if self.work() == StepRunKind::Figure => {
                unsaved = self.write_figure()?;
            }
            _ if self.work() == StepRunKind::Missing => unsaved = self.write_missing(end)?,
            _ if !self.work().is_step() => unsaved = self.write_drawn()?,
            StepRunHow::Finished => {
                let number = self.write_step(end)?;
                unsaved = number.is_none().then_some(RAN_SINCE);
                let tables = self.tables();
                if let Some(number) = number
                    && !tables.is_empty()
                {
                    folder::change_card(root, |mut card| {
                        for table in &tables {
                            card::merge(&mut card, table);
                        }
                        card.written = card.written.max(Some(number));
                        card
                    })?;
                }
                folder::mirror(root)?;
                if number.is_some() {
                    blot_figure = self.make_blot_figure();
                }
            }
            StepRunHow::Stopped if self.start.step.is_some() => {
                self.write_step(end)?;
            }
            _ if self.puts_away(end) => {
                self.write_step(end)?;
            }
            _ => {}
        }
        if let Some(end) = &mut self.end {
            end.blot_figure = blot_figure;
            end.unsaved = unsaved.map(str::to_owned);
        }
        let told = self.told();
        if let Some(end) = &mut self.end {
            end.told = told;
            end.kept = true;
        }
        // In their places, or not wanted.
        if let Some(stage) = self.stage() {
            stage.discard();
        }
        Ok(())
    }

    /// The number of the write; `None` when the step has run again since,
    /// under an older Sandhill: an older run never replaces a newer one.
    fn write_step(&self, end: &End) -> Result<Option<u64>> {
        let place = self.place();
        guided::write_run(Path::new(&self.project), |analysis| {
            // Looked at once more, with the record held.
            ensure!(self.there() == There::Same, "Its analysis isn't there.");
            let now = step_result::step(analysis, place).context("The step is gone.")?;
            if let Some(written) = now.written.as_ref()
                && written.run.as_ref() == Some(&self.id)
            {
                return Ok(Change::none(Some(written.number)));
            }
            if self.ran_since(now)? {
                return Ok(self.gone_by(analysis, end));
            }
            let mut files = None;
            // The numbers of such a step stand whatever R does.
            let figures_only = step_kept::figures_only(self.kind, place);
            let outdated = self.outdated(analysis);
            match end.how {
                // Drawn from what isn't there any more: the page offers to
                // draw it anew.
                StepRunHow::Finished if figures_only && outdated => {}
                StepRunHow::Finished => {
                    self.keep(analysis)?;
                    files = self.made()?;
                    // It has used them.
                    if let Some(step) = step_result::step_mut(analysis, place) {
                        step.untried = None;
                    }
                    if let Some(id) = self.start.step
                        && step_result::ended(analysis, id).is_ok()
                    {
                        step_result::ran(analysis, id, self.line(end));
                    }
                    if outdated
                        && place != GuidedStepId::Samples
                        && let Some(step) = step_result::step_mut(analysis, place)
                        && step_result::finished(step.status)
                    {
                        step.status = GuidedStatus::OutOfDate;
                    }
                }
                StepRunHow::Stopped => {
                    let (author, took) = (self.start.author.clone(), self.took_ms(end));
                    step_result::stopped_line(analysis, place, end.at_ms, took, author);
                    if self.leaves_whole() {
                        step_result::restore(analysis, place);
                    } else if !figures_only {
                        step_result::outdate_stopped(analysis, place);
                    }
                }
                StepRunHow::Failed | StepRunHow::KernelEnded | StepRunHow::Unfinished => {
                    // The tables that lack figures are whole, whether they
                    // are its own or of the run before it.
                    let own = step_result::step_mut(analysis, place);
                    let undrawn = own.and_then(|step| step.undrawn.take());
                    step_result::outdate_stopped(analysis, place);
                    if self.staged.is_some()
                        && let Some(step) = step_result::step_mut(analysis, place)
                    {
                        step.undrawn = undrawn;
                    }
                }
            }
            let now_ms = crate::journal::now_ms();
            let number = step_result::mark_written(analysis, place, Some(&self.id), now_ms);
            Ok(Change {
                made: Some(number),
                saves: true,
                files,
                takes: Vec::new(),
            })
        })
    }

    /// Whether Stop leaves what the step had before, and its state
    /// (Juanjose, 2026-12-23, Q1807), or gives that back where only its own
    /// changed choices had taken it (2026-12-24, Q1812): its files were
    /// kept beside the results and never came into their places. A bench
    /// Guide's Compare groups puts it away all the same.
    fn leaves_whole(&self) -> bool {
        self.staged.is_some() && !step_kept::compares(self.kind, self.place())
    }

    /// The step has run again since: a result that isn't kept is said in
    /// History.
    fn gone_by(&self, analysis: &mut GuidedAnalysis, end: &End) -> Change<Option<u64>> {
        let saves = end.how == StepRunHow::Finished && self.work().is_step();
        if saves {
            step_result::unsaved_line(analysis, self.place(), self.line(end), RAN_SINCE);
            let now_ms = crate::journal::now_ms();
            step_result::mark_written(analysis, self.place(), None, now_ms);
        }
        Change {
            saves,
            ..Change::none(None)
        }
    }

    /// The run in History.
    fn line(&self, end: &End) -> step_result::Line {
        let before = self.itself();
        step_result::Line {
            at_ms: end.at_ms,
            took_ms: self.took_ms(end),
            author: self.start.author.clone(),
            changes: before.map(|step| self.changes(step)).unwrap_or_default(),
        }
    }

    /// What it has made, looked at once more: it goes into its place with
    /// the record.
    fn made(&self) -> Result<Option<Stage>> {
        let Some(stage) = self.stage() else {
            return Ok(None);
        };
        for (request, result) in self.part() {
            stage.check(request, result)?;
        }
        Ok(Some(stage).filter(Stage::begun))
    }

    /// The step's result, as its Guide makes it.
    fn keep(&self, analysis: &mut GuidedAnalysis) -> Result<()> {
        if self.two_parts() {
            let (requests, results) = self.part().map(|(r, a)| (r.clone(), a.clone())).unzip();
            let drawn = step_kept::Drawn::of(self.place(), requests, results);
            step_kept::keep_drawn(analysis, self.place(), drawn);
            return Ok(());
        }
        let mut results = self.answers.iter().map(|answer| answer.result.clone());
        if self.kind != GuidedKind::SingleCell {
            let requests = self.start.requests.clone();
            if !step_kept::keep(analysis, self.place(), requests, results.collect()) {
                bail!("This run has no result.");
            }
            return Ok(());
        }
        let request = self.start.requests.first().cloned();
        let (request, result) = request
            .zip(results.next())
            .context("This run has no result.")?;
        match self.place() {
            GuidedStepId::Samples => step_result::keep_samples_read(analysis, request, result),
            id => step_result::keep_cells_step(analysis, id, request, result),
        }
        Ok(())
    }

    /// History's rows: what this run was asked that the one before wasn't,
    /// or what the agent's card said.
    fn changes(&self, before: &GuidedStep) -> Vec<GuideChangeRow> {
        let after = &self.start.requests;
        let changed = if self.kind == GuidedKind::SingleCell {
            let asked = before.requests.last().zip(after.last());
            asked.map(|(before, after)| step_choices::changed_choices(before, after))
        } else if let Some((before, after)) =
            step_kept::ran_with(&before.requests).zip(step_kept::ran_with(after))
        {
            let chosen = self.start.changes.clone();
            Some(step_choices::with_chosen(
                chosen,
                step_choices::changed_design(before, after),
            ))
        } else {
            let compared = step_kept::compared(&before.requests).zip(step_kept::compared(after));
            compared.map(|(before, after)| after.rows_since(before))
        };
        changed.unwrap_or_else(|| self.start.changes.clone())
    }

    /// Whether the analyst changed what it read since it began.
    fn reads_changed(&self) -> bool {
        let root = Path::new(&self.project);
        self.kind.bench() && read_now(root, &self.start.requests) != self.reads
    }

    /// Whether what the step had before goes, when the run left no result.
    /// Its files are as they were, and it is out of date. A bench Guide's groups
    /// were compared again whatever came in between; a bulk step says it
    /// when figures failed or packages are missing.
    fn puts_away(&self, end: &End) -> bool {
        let compared = step_kept::compares(self.kind, self.place());
        match end.how {
            StepRunHow::Finished | StepRunHow::Stopped => false,
            StepRunHow::KernelEnded | StepRunHow::Unfinished => compared,
            StepRunHow::Failed => {
                let problem = end.problem.as_ref();
                let undrawn = self.undrawn().next().is_some()
                    || problem.is_some_and(|p| !p.missing_packages.is_empty());
                compared || step_kept::bulk(self.kind) && undrawn
            }
        }
    }

    /// A Western blot's own figure and its uncropped blots, cut again once
    /// its groups were compared. Why it couldn't be, when it couldn't.
    fn make_blot_figure(&self) -> Option<String> {
        let compared = step_kept::compares(self.kind, self.place());
        if self.kind != GuidedKind::WesternBlot || !compared {
            return None;
        }
        let root = Path::new(&self.project);
        // The run's own folder, empty since its result is in place.
        let stage = self.stage().unwrap_or_else(|| Stage::new(root, &self.id));
        let made = guided::read(root).and_then(|analysis| {
            let Some(blots) = analysis.blots else {
                return Ok(());
            };
            let options = blots.figure.map(|figure| figure.options);
            blots::make_figure(root, blots.revision, options.unwrap_or_default(), &stage)?;
            Ok(())
        });
        made.err().map(|err| format!("{err:#}"))
    }

    /// Those that the card gets: the other Guides' tables stay with their
    /// steps.
    fn tables(&self) -> Vec<QuickTable> {
        if self.place() == GuidedStepId::Samples || self.kind != GuidedKind::SingleCell {
            return Vec::new();
        }
        let results = self.answers.iter().map(|answer| &answer.result);
        results
            .flat_map(|result| result.tables.iter().chain(&result.table))
            .cloned()
            .collect()
    }

    fn took_ms(&self, end: &End) -> i64 {
        end.at_ms - self.started_ms
    }

    /// The run as the windows see it; `unwritten` says why its result can't
    /// be put into the project now.
    pub fn state(&self, now_ms: i64, unwritten: Option<String>) -> StepRun {
        let since = |ms: i64| (now_ms - ms).max(0) as u64;
        let stuck = End::new(StepRunHow::Finished, now_ms.max(self.started_ms));
        let progress = self.progress();
        let end = match (&self.end, &unwritten) {
            (Some(end), None) => Some(end).filter(|end| end.kept),
            (end, Some(_)) => Some(end.as_ref().unwrap_or(&stuck)),
            (None, None) => None,
        };
        StepRun {
            id: self.id.clone(),
            session: self.start.session.clone(),
            step: self.start.step,
            kind: self.work(),
            words: progress.words,
            phase: progress.phase.filter(|_| end.is_none()),
            elapsed_ms: since(self.started_ms),
            stopping: self.stop && end.is_none(),
            // The page goes on showing what a run without a result was
            // asked for.
            requests: if end.is_some_and(|end| end.shown() != StepRunHow::Finished) {
                self.asked()
            } else {
                Vec::new()
            },
            first: self.first_kept(),
            end: end.map(|end| StepRunEnd {
                how: end.shown(),
                ago_ms: since(end.at_ms),
                took_ms: self.took_ms(end).max(0) as u64,
                error: end.lost().or_else(|| end.error.clone()),
                problem: end.problem.clone(),
                blot_figure: end.blot_figure.clone(),
                tables: if end.shown() == StepRunHow::Finished {
                    self.tables()
                } else {
                    Vec::new()
                },
                figures: if unwritten.is_none() {
                    self.drew()
                } else {
                    Vec::new()
                },
                unwritten,
                straight: self.staged.is_none(),
            }),
        }
    }
}

impl RunFile {
    /// What the step's page shows that it runs with. Once its tables are in
    /// the record, that says it; and new cutoffs or figures are no choices.
    pub fn asked(&self) -> Vec<QuickRequest> {
        if self.work().is_step() && self.first_kept().is_none() {
            self.start.requests.clone()
        } else {
            Vec::new()
        }
    }
}

/// The tables that `requests` load, by what they hold now.
fn read_now(root: &Path, requests: &[QuickRequest]) -> BTreeMap<String, String> {
    let loads = requests.iter().filter_map(|request| match request {
        QuickRequest::Load { file, .. } => Some(file),
        _ => None,
    });
    loads
        .filter_map(|file| {
            let held = std::fs::read(root.join(file)).ok()?;
            Some((file.clone(), record::digest(&held)))
        })
        .collect()
}

/// The projects of the runs whose files are in `dir`.
pub(crate) fn projects(dir: &Path) -> Vec<String> {
    let folders = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let project = |dir: PathBuf| match RunFile::read(&dir) {
        Ok(file) => Some(file.project),
        Err(_) => Newer::read(&dir).map(|run| run.project),
    };
    folders.filter_map(|run| project(run.path())).collect()
}

/// How many runs of a step its record tells of.
fn runs(step: &GuidedStep) -> usize {
    let ran = |line: &&sandhill_proto::GuideHistory| {
        line.elapsed_ms.is_some() || line.stopped_ms.is_some() && line.unsaved.is_none()
    };
    step.history.iter().filter(ran).count()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::{BLOTS_COMPARE, QPCR_FOLD_CHANGES, QuickPlot, StepRunLeft};
    use serde_json::json;

    use super::super::staged;
    use super::*;

    mod parts;

    fn saves() -> Change<()> {
        Change {
            saves: true,
            ..Change::none(())
        }
    }

    const TABLE: &str = "results/sc_markers.csv";
    /// What a bench Guide's groups are compared from.
    const SAMPLES: &str = "results/qpcr/samples.tsv";

    /// A step of each family: one request, one with figures before its
    /// checks, and two (RT-qPCR's and a Western blot's) that put their old
    /// results away whatever ends them.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Of {
        Cells,
        Bulk,
        Bench,
        Blots,
        /// Runs of more than one result: what each is asked for is said as
        /// it starts (`parts`).
        Parts,
    }

    impl Of {
        fn kind(self) -> GuidedKind {
            match self {
                Of::Cells => GuidedKind::SingleCell,
                Of::Bulk => GuidedKind::BulkRnaseq,
                Of::Parts => GuidedKind::BulkAtacseq,
                Of::Bench => GuidedKind::Rtqpcr,
                Of::Blots => GuidedKind::WesternBlot,
            }
        }

        fn step(self) -> GuidedStepId {
            match self {
                Of::Cells => GuidedStepId::Markers,
                Of::Bulk => GuidedStepId::Quality,
                Of::Bench | Of::Blots => GuidedStepId::CompareGroups,
                Of::Parts => GuidedStepId::Changed,
            }
        }

        fn later(self) -> GuidedStepId {
            match self {
                Of::Cells => GuidedStepId::Names,
                Of::Bulk => GuidedStepId::Changed,
                Of::Bench | Of::Blots | Of::Parts => GuidedStepId::Report,
            }
        }

        fn requests(self, run: usize) -> Vec<QuickRequest> {
            let table = format!("run_{run}.rds");
            let load = |file: &str| QuickRequest::Load {
                file: file.into(),
                sheet: None,
                name: table.clone(),
            };
            let plot = |plot| QuickRequest::Plot {
                plot,
                table: table.clone(),
                settings: Default::default(),
                output: None,
            };
            // Each Guide's own file, whatever it is asked to write.
            let blots = self == Of::Blots;
            let compared = if blots {
                BLOTS_COMPARE
            } else {
                QPCR_FOLD_CHANGES
            };
            match self {
                Of::Cells => vec![QuickRequest::ScMarkers {
                    input: format!("results/{table}"),
                    table: "sc_markers".into(),
                }],
                Of::Bulk => vec![
                    load("data/counts.tsv"),
                    plot(QuickPlot::LibrarySizes),
                    plot(QuickPlot::Pca),
                    QuickRequest::Quality {
                        table: table.clone(),
                        settings: Default::default(),
                    },
                ],
                Of::Bench | Of::Blots => vec![
                    load(SAMPLES),
                    QuickRequest::QpcrCompare {
                        table: table.clone(),
                        settings: Box::new(sandhill_proto::QpcrCompareSettings {
                            output: "fold_changes".into(),
                            file: compared.into(),
                            comparison: Default::default(),
                            group_levels: Vec::new(),
                            blots,
                        }),
                    },
                    plot(QuickPlot::Pca),
                ],
                Of::Parts => Vec::new(),
            }
        }
    }

    fn analysis(of: Of, dir: &Path) -> String {
        let project = match of {
            Of::Cells => {
                let matrix = dir.join("ctrl/filtered_feature_bc_matrix");
                std::fs::create_dir_all(&matrix).unwrap();
                for file in ["barcodes.tsv", "features.tsv", "matrix.mtx"] {
                    std::fs::write(matrix.join(file), "as read by R\n").unwrap();
                }
                Some(matrix)
            }
            Of::Bulk => {
                let counts = dir.join("counts.tsv");
                std::fs::write(&counts, "gene\ta\tb\nTP53\t3\t4\n").unwrap();
                Some(counts)
            }
            Of::Bench | Of::Blots | Of::Parts => None,
        };
        let parent = dir.to_string_lossy();
        let project = match project {
            Some(input) => guided::create(
                of.kind(),
                GuidedLanguage::R,
                &parent,
                "PBMC",
                &[input.to_string_lossy().into_owned()],
                None,
            ),
            None => guided::create_plan(of.kind(), &parent, "PBMC"),
        }
        .unwrap();
        std::fs::create_dir_all(project.join("results/qpcr")).unwrap();
        std::fs::create_dir_all(project.join("results/blots")).unwrap();
        std::fs::create_dir_all(project.join("results/figures")).unwrap();
        for request in of.requests(0) {
            if let Some(file) = made(&request) {
                std::fs::write(project.join(file), "old").unwrap();
            }
        }
        std::fs::write(project.join(SAMPLES), "sample\tvalue\n1\t2\n").unwrap();
        guided::write_run(&project, |analysis| {
            for id in [of.step(), of.later()] {
                assert!(step_result::step(analysis, id).is_some(), "{id:?}");
            }
            for step in &mut analysis.steps {
                if of.kind().bench() || step.id != GuidedStepId::Report {
                    step.status = GuidedStatus::Done;
                }
            }
            Ok(saves())
        })
        .unwrap();
        project.to_string_lossy().into_owned()
    }

    fn start(of: Of, run: usize) -> StepRunStart {
        StepRunStart {
            session: "r".into(),
            step: Some(of.step()),
            words: "Finding marker genes…".into(),
            requests: of.requests(run),
            author: Some(sandhill_proto::GuideAuthor {
                agent: format!("agent{run}"),
                model: None,
                conversation: Default::default(),
            }),
            ..Default::default()
        }
    }

    /// The file that R makes for `request`.
    fn made(request: &QuickRequest) -> Option<String> {
        match request {
            QuickRequest::ScMarkers { .. } => Some(TABLE.into()),
            QuickRequest::QpcrCompare { settings, .. } => Some(settings.file.clone()),
            QuickRequest::Plot { plot, .. } => {
                Some(format!("results/figures/{plot:?}.png").to_lowercase())
            }
            _ => None,
        }
    }

    /// One of those that the nth run made: a table or a figure to its end.
    fn whole(run: usize) -> Vec<u8> {
        format!("run{run}\na row\n").into_bytes()
    }

    fn reply(request: &QuickRequest) -> Said {
        let table = json!({"name": "sc_markers", "rows": 1, "columns": []});
        Said::Reply(match request {
            QuickRequest::Load { .. } => json!({ "table": table }),
            QuickRequest::Plot { .. } => {
                let file = made(request);
                json!({"figures": [{"file": file, "label": "A figure"}]})
            }
            _ => json!({
                "facts": {"checks": [{"outcome": "pass", "text": "3 clusters."}]},
                "table": table,
                "sentence": "3 clusters have marker genes.",
            }),
        })
    }

    /// What R was sent, and what became of it.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Sent {
        /// The session was given it, and R never got it.
        Lost,
        Works,
        Answered,
        Stopped,
        Failed,
        /// It lacks a package.
        Lacks,
    }

    /// Where the daemon ends in the middle of what it does next.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Killed {
        No,
        /// Before it did it, though the run file may name it already.
        Before,
        /// When it was half done.
        Between,
        /// As R was to get the request.
        Lost,
        /// Before the run file said that it was done.
        After,
    }

    #[derive(Clone, Copy, Debug)]
    enum Happens {
        Next(Killed),
        Answers,
        Fails,
        Lacks,
        Dies,
        Stop,
        Reads(usize),
        Saves(usize),
    }

    struct Sim {
        of: Of,
        dir: tempfile::TempDir,
        project: String,
        windows: [GuidedAnalysis; 2],
        run: usize,
        file: RunFile,
        /// The request each was for, and what became of it.
        sent: Vec<(String, usize, Sent)>,
        alive: bool,
        now: i64,
    }

    impl Sim {
        fn new(of: Of) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let project = analysis(of, dir.path());
            Self::begins(of, dir, project, start(of, 0))
        }

        fn begins(of: Of, dir: tempfile::TempDir, project: String, start: StepRunStart) -> Self {
            let record = guided::read(Path::new(&project)).unwrap();
            let mut file = RunFile::new(project.clone(), start, 1).unwrap();
            file.stages(|id| Stage::name(dir.path(), id));
            let sim = Self {
                of,
                dir,
                project,
                windows: [record.clone(), record],
                run: 0,
                file,
                sent: Vec::new(),
                alive: true,
                now: 1,
            };
            sim.save();
            sim
        }

        /// A choice of `id` changes on its page, and both windows know.
        fn chooses(&mut self, id: GuidedStepId) {
            guided::write_run(self.root(), |analysis| {
                step_result::outdate_choices(analysis, id);
                Ok(saves())
            })
            .unwrap();
            let record = guided::read(self.root()).unwrap();
            self.windows = [record.clone(), record];
        }

        fn again(&mut self, run: usize) {
            self.starts(run, start(self.of, run));
        }

        fn starts(&mut self, run: usize, start: StepRunStart) {
            self.now += 1;
            self.alive = true;
            self.sent.clear();
            self.run = run;
            self.file = RunFile::new(self.project.clone(), start, self.now).unwrap();
            self.file.stages(|id| Stage::name(self.dir.path(), id));
            self.save();
        }

        /// R writes what it was asked for, to the end or not.
        fn writes(&mut self, to_the_end: bool) {
            let makes = self.file.request().and_then(|request| self.makes(request));
            let Some(stage) = self.file.stage() else {
                return;
            };
            if self.at().is_none_or(|at| *at != Sent::Works) || self.file.end.is_some() {
                return;
            }
            stage.begin().unwrap();
            if let Some((file, mut what)) = makes {
                let at = stage.results().with_file_name(&file);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                if file.ends_with(".png") {
                    what.extend(b"IEND\xaeB`\x82");
                }
                what.truncate(what.len() - usize::from(!to_the_end));
                std::fs::write(at, what).unwrap();
            }
        }

        /// The file that R makes, and what is in it.
        fn makes(&self, request: &QuickRequest) -> Option<(String, Vec<u8>)> {
            match self.of {
                Of::Parts => parts::makes(self, request),
                _ => Some((made(request)?, whole(self.run))),
            }
        }

        fn save(&self) {
            self.file.save(&self.dir.path().join("run")).unwrap();
        }

        fn root(&self) -> &Path {
            Path::new(&self.project)
        }

        fn at(&mut self) -> Option<&mut Sent> {
            let token = self.file.token.as_ref()?;
            let sent = self.sent.iter_mut().find(|(sent, ..)| sent == token);
            sent.map(|(.., state)| state)
        }

        fn seen(&mut self) -> Seen {
            let (alive, now) = (self.alive, self.now);
            let at = self.at().copied();
            let reply = self.file.request().map(|request| match self.of {
                Of::Parts => parts::reply(self, request),
                _ => reply(request),
            });
            Seen {
                kernel: match at {
                    _ if !alive => Kernel::Gone,
                    Some(Sent::Works) => Kernel::Busy,
                    _ => Kernel::Free,
                },
                sent: at.is_some(),
                begun: at.is_some_and(|at| at != Sent::Lost),
                said: match at {
                    Some(Sent::Answered) => reply.map(|reply| (reply, now)),
                    Some(Sent::Lacks) => {
                        let message = format!("{MISSING} ggrepel");
                        let problem = json!({"message": message, "missing_packages": ["ggrepel"]});
                        Some((Said::Reply(json!({ "problem": problem })), now))
                    }
                    Some(Sent::Failed) => Some((Said::Error("Error: no genes".into()), now)),
                    _ => None,
                },
            }
        }

        /// What the daemon does next; `false` once there is nothing left.
        fn next(&mut self, killed: Killed) -> bool {
            self.now += 1;
            let seen = self.seen();
            let now = self.now;
            let next = self.file.next(seen);
            if killed != Killed::Before {
                match next {
                    Next::Nothing => return false,
                    Next::Wait => {
                        let stop = self.file.stop;
                        if let Some(at) = self.at().filter(|_| stop) {
                            *at = Sent::Stopped;
                        }
                    }
                    Next::Send(_) => {
                        let token = format!("token-{now}");
                        let which = self.file.answers.len();
                        self.file.sends(token.clone());
                        self.save();
                        match killed {
                            Killed::Between => {}
                            Killed::Lost => self.sent.push((token, which, Sent::Lost)),
                            _ => self.sent.push((token, which, Sent::Works)),
                        }
                    }
                    Next::Take(said, at_ms) => {
                        self.file.take(said, at_ms).unwrap();
                    }
                    Next::End(how) => self.file.ended(how, now),
                    Next::Record => self.file.record().unwrap(),
                    Next::Write if killed == Killed::Between => {
                        // Before, among or after the files and the record.
                        staged::tests::ends_after(Some(now as usize % 15));
                        let _ = self.file.write();
                        staged::tests::ends_after(None);
                    }
                    Next::Write => self.file.write().unwrap(),
                }
            }
            if killed == Killed::No {
                self.save();
            } else {
                self.file = RunFile::read(&self.dir.path().join("run")).unwrap();
            }
            true
        }

        fn happens(&mut self, event: Happens) {
            match event {
                Happens::Next(killed) => {
                    self.next(killed);
                }
                // One that has died says nothing more.
                Happens::Answers | Happens::Fails | Happens::Lacks if !self.alive => {}
                Happens::Answers | Happens::Fails | Happens::Lacks => {
                    self.writes(matches!(event, Happens::Answers));
                    if let Some(at) = self.at().filter(|at| **at == Sent::Works) {
                        *at = match event {
                            Happens::Answers => Sent::Answered,
                            Happens::Lacks => Sent::Lacks,
                            _ => Sent::Failed,
                        };
                    }
                }
                Happens::Dies => {
                    self.writes(false);
                    self.alive = false;
                }
                Happens::Stop => {
                    self.writes(false);
                    if self.file.end.is_none() {
                        self.file.stop = true;
                        self.save();
                    }
                }
                Happens::Reads(window) => {
                    self.windows[window] = guided::read(self.root()).unwrap();
                }
                Happens::Saves(window) => {
                    guided::save(self.root(), self.windows[window].clone()).unwrap();
                }
            }
        }
    }

    fn killed() -> impl Strategy<Value = Killed> {
        prop_oneof![
            4 => Just(Killed::No),
            1 => Just(Killed::Before),
            1 => Just(Killed::Between),
            1 => Just(Killed::Lost),
            1 => Just(Killed::After),
        ]
    }

    fn happens() -> impl Strategy<Value = Happens> {
        prop_oneof![
            8 => killed().prop_map(Happens::Next),
            5 => Just(Happens::Answers),
            1 => Just(Happens::Fails),
            1 => Just(Happens::Lacks),
            1 => Just(Happens::Dies),
            1 => Just(Happens::Stop),
            1 => (0..2usize).prop_map(Happens::Reads),
            2 => (0..2usize).prop_map(Happens::Saves),
        ]
    }

    proptest! {
        /// Wherever the daemon is killed, whatever becomes of R, and
        /// however old the record is that a window saves: each run ends in
        /// one way, and the project has that once.
        #[test]
        fn a_run_leaves_one_outcome_once(
            of in prop_oneof![
                Just(Of::Cells), Just(Of::Bulk), Just(Of::Bench), Just(Of::Blots),
            ],
            runs in prop::collection::vec(
                (any::<bool>(), prop::collection::vec(happens(), 0..16)),
                1..3,
            ),
        ) {
            let mut sim = Sim::new(of);
            // History's lines, the runs whose result is there, the script's
            // lines, and whether the step stands at the end.
            let (mut lines, mut kept_runs, mut script) = (Vec::new(), Vec::new(), Vec::new());
            let (mut stands, mut later_stands) = (true, true);
            // Whether a choice of a single-cell step waits for its run.
            let mut waits = false;
            for (run, (chooses, events)) in runs.into_iter().enumerate() {
                if chooses && of == Of::Cells {
                    waits = true;
                    sim.chooses(of.step());
                }
                if run > 0 || waits {
                    sim.again(run);
                }
                let mut decided = None;
                for event in events {
                    sim.happens(event);
                    // What is once decided stays, also over a restart.
                    let on_disk = RunFile::read(&sim.dir.path().join("run")).unwrap();
                    let end = on_disk.end.map(|end| end.how);
                    prop_assert!(decided.is_none() || decided == end);
                    decided = end;
                }
                for _ in 0..60 {
                    if !sim.next(Killed::No) {
                        break;
                    }
                    sim.happens(Happens::Answers);
                }
                let end = sim.file.end.clone().unwrap();
                prop_assert!(end.kept);
                // Those without the project hear what its record says.
                let news = sim.file.news(end.at_ms, None);
                let told = news.end.unwrap();
                // Stop gives back what only its changed choice had taken.
                let before = sim.file.itself().unwrap();
                let chosen = before.untried.is_some();
                prop_assert_eq!(chosen, waits);
                let stopped = end.how == StepRunHow::Stopped;
                let stood = before.status == GuidedStatus::Done || chosen && stopped;
                waits &= !matches!(end.how, StepRunHow::Finished | StepRunHow::Stopped);
                let record = guided::read(sim.root()).unwrap();
                let now = step_result::step(&record, of.step()).unwrap().status;
                prop_assert_eq!(told.how, end.how);
                match told.left.unwrap() {
                    StepRunLeft::Result => {
                        prop_assert_eq!((end.how, now), (StepRunHow::Finished, GuidedStatus::Done));
                    }
                    StepRunLeft::Earlier => {
                        prop_assert!(stood && end.how != StepRunHow::Finished);
                        prop_assert_eq!(now, GuidedStatus::Done);
                    }
                    StepRunLeft::OutOfDate => {
                        prop_assert!(stood && end.how != StepRunHow::Finished);
                        prop_assert_eq!(now, GuidedStatus::OutOfDate);
                    }
                    StepRunLeft::Nothing => {
                        prop_assert!(!stood && end.how != StepRunHow::Finished);
                        prop_assert_ne!(now, GuidedStatus::Done);
                    }
                    other => prop_assert!(false, "{:?}", other),
                }

                let requests = of.requests(run);
                let figure = |which: usize| matches!(requests[which], QuickRequest::Plot { .. });
                let became = |wanted: Sent| {
                    let sent = sim.sent.iter().filter(move |(.., state)| *state == wanted);
                    sent.map(|(_, which, _)| *which).collect::<Vec<_>>()
                };
                // R began each request once at most, and one is given up
                // only when it was sent again and got lost once more.
                let lost = became(Sent::Lost);
                let mut begun: Vec<usize> = sim
                    .sent
                    .iter()
                    .filter(|(.., state)| *state != Sent::Lost)
                    .map(|(_, which, _)| *which)
                    .collect();
                let every = begun.len();
                begun.dedup();
                prop_assert_eq!(begun.len(), every);
                prop_assert!(begun.is_sorted());
                prop_assert!(end.how != StepRunHow::Unfinished || !lost.is_empty());

                let undrawn: Vec<usize> =
                    became(Sent::Failed).into_iter().filter(|which| figure(*which)).collect();
                let answered = became(Sent::Answered);
                match end.how {
                    StepRunHow::Finished => {
                        prop_assert_eq!(&answered, &(0..requests.len()).collect::<Vec<_>>());
                        lines.push(false);
                        kept_runs.push(run);
                        (stands, later_stands) = (true, false);
                    }
                    StepRunHow::Stopped => {
                        lines.push(true);
                        // What was there before goes on showing (Q1807).
                        if of.kind().bench() {
                            (stands, later_stands) = (false, false);
                        }
                    }
                    StepRunHow::Failed => {
                        let lacks = !became(Sent::Lacks).is_empty();
                        let refused = became(Sent::Failed).iter().any(|which| !figure(*which));
                        prop_assert!(lacks || refused || !undrawn.is_empty());
                        // Every reason is said, once.
                        let error = end.error.clone().unwrap();
                        let said = error.matches("no genes").count();
                        prop_assert_eq!(said, became(Sent::Failed).len());
                        prop_assert_eq!(error.contains(MISSING), lacks);
                        // Nothing else was left to draw.
                        prop_assert!(
                            lacks || refused || begun.len() == requests.len()
                        );
                        let away = match of {
                            Of::Cells | Of::Parts => false,
                            Of::Bulk => lacks || !undrawn.is_empty(),
                            Of::Bench | Of::Blots => true,
                        };
                        if away {
                            (stands, later_stands) = (false, false);
                        }
                    }
                    StepRunHow::KernelEnded | StepRunHow::Unfinished => {
                        if of.kind().bench() {
                            (stands, later_stands) = (false, false);
                        }
                    }
                }
                // An answer that came as Stop was pressed isn't taken.
                let taken = sim.file.answers.iter().filter(|a| a.result.problem.is_none()).count();
                prop_assert!(taken == answered.len() || end.how == StepRunHow::Stopped
                    || end.how == StepRunHow::KernelEnded);
                script.extend(
                    answered
                        .into_iter()
                        .take(taken)
                        .filter(|which| !matches!(requests[*which], QuickRequest::Quality { .. }))
                        .map(|_| run),
                );
            }
            let record = guided::read(sim.root()).unwrap();
            let step = step_result::step(&record, of.step()).unwrap();
            let kept: Vec<bool> = step.history.iter().map(|l| l.stopped_ms.is_some()).collect();
            prop_assert_eq!(&kept, &lines);
            let steps = std::fs::read_to_string(sim.root().join("steps.R")).unwrap_or_default();
            let written: Vec<usize> = steps
                .lines()
                .filter_map(|line| line.split_once("run_")?.1.split_once(".rds")?.0.parse().ok())
                .collect();
            prop_assert_eq!(&written, &script);
            // Who asked is said once, above a run's first line.
            for run in 0..2 {
                let said = steps.matches(&format!("by agent{run}, approved")).count();
                prop_assert_eq!(said, usize::from(script.contains(&run)));
            }
            if let Some(last) = kept_runs.last() {
                prop_assert_eq!(&step.requests, &of.requests(*last));
                let card = folder::card(sim.root()).unwrap();
                prop_assert_eq!(card.tables.len(), usize::from(of == Of::Cells));
            }
            prop_assert_eq!(step.status == GuidedStatus::Done, stands && !waits);
            let later = step_result::step(&record, of.later()).unwrap();
            prop_assert_eq!(later.status == GuidedStatus::Done, later_stands && !waits);
            // The files are all of the run that the record tells of, or as
            // they were, and nothing of the others is left.
            for file in of.requests(0).iter().filter_map(made) {
                let there = std::fs::read(sim.root().join(&file)).unwrap();
                let wanted = kept_runs.last().map_or(b"old".to_vec(), |last| whole(*last));
                prop_assert!(there.starts_with(&wanted), "{} {:?}", file, kept_runs);
            }
            prop_assert!(!sim.root().join(".sandhill/staged").exists());
        }
    }

    /// An older Sandhill ran the step while this daemon was away: its
    /// result stays.
    #[test]
    fn a_late_result_never_replaces_a_newer_one() {
        let mut sim = Sim::new(Of::Cells);
        assert!(sim.next(Killed::No));
        sim.happens(Happens::Answers);
        guided::write_run(sim.root(), |analysis| {
            let line = step_result::Line {
                at_ms: 5,
                ..Default::default()
            };
            step_result::ran(analysis, Of::Cells.step(), line);
            Ok(saves())
        })
        .unwrap();
        while sim.next(Killed::No) {}
        assert_eq!(sim.file.end.as_ref().unwrap().how, StepRunHow::Finished);
        let record = guided::read(sim.root()).unwrap();
        let step = step_result::step(&record, Of::Cells.step()).unwrap();
        // Its page and History say that its own isn't there.
        assert_eq!(step.history.len(), 2);
        assert_eq!(step.history[1].unsaved.as_deref(), Some(RAN_SINCE));
        assert!(step.requests.is_empty());
        assert!(step.written.as_ref().is_none_or(|w| w.run.is_none()));
        assert_eq!(sim.file.state(9, None).end.unwrap().how, StepRunHow::Failed);
        assert!(folder::card(sim.root()).unwrap().tables.is_empty());
    }

    /// R fails in the middle of a figure's file: the figures after it are
    /// drawn all the same, and only that one is said.
    #[test]
    fn half_a_figure_is_no_reason_against_the_next() {
        let mut sim = Sim::new(Of::Bulk);
        assert!(sim.next(Killed::No));
        sim.happens(Happens::Answers);
        for _ in 0..3 {
            assert!(sim.next(Killed::No));
        }
        sim.happens(Happens::Fails);
        while sim.next(Killed::No) {
            sim.happens(Happens::Answers);
        }
        let problems = |file: &RunFile| {
            let answers = file.answers.iter();
            answers.filter(|a| a.result.problem.is_some()).count()
        };
        assert_eq!((sim.file.answers.len(), problems(&sim.file)), (4, 1));
        let end = sim.file.end.as_ref().unwrap();
        assert_eq!(end.how, StepRunHow::Failed);
        assert!(end.error.as_ref().unwrap().contains("no genes"));
    }

    /// A choice that another way changed, or an earlier step: the result is
    /// kept and out of date at once.
    #[test]
    fn a_result_on_changed_steps_is_out_of_date_at_once() {
        for changed in [GuidedStepId::Clusters, Of::Cells.step()] {
            let mut sim = Sim::new(Of::Cells);
            guided::write_run(sim.root(), |analysis| {
                step_result::outdate_run(analysis, changed);
                Ok(saves())
            })
            .unwrap();
            while sim.next(Killed::No) {
                sim.happens(Happens::Answers);
            }
            let record = guided::read(sim.root()).unwrap();
            let step = step_result::step(&record, Of::Cells.step()).unwrap();
            assert_eq!(step.status, GuidedStatus::OutOfDate, "{changed:?}");
            assert_eq!((step.history.len(), step.requests.len()), (1, 1));
        }
    }

    /// The run of a failed check is no run in History, and nothing is
    /// written of one that R refused.
    #[test]
    fn only_a_finished_check_is_a_run() {
        let mut sim = Sim::new(Of::Cells);
        sim.next(Killed::No);
        sim.happens(Happens::Fails);
        while sim.next(Killed::No) {}
        let state = sim.file.state(sim.now + 60_000, None);
        let end = state.end.unwrap();
        assert_eq!(end.how, StepRunHow::Failed);
        assert_eq!(end.error.as_deref(), Some("no genes"));
        assert!(end.ago_ms >= 60_000 && end.unwritten.is_none());
        let before = &sim.windows[0].steps;
        assert_eq!(&guided::read(sim.root()).unwrap().steps, before);
    }

    /// What a run that finished is told as, where nobody sees its page: the
    /// check that failed, a result that is out of date at once, or one that
    /// isn't kept.
    #[test]
    fn a_finish_without_a_standing_result_says_why() {
        let told = |sim: &Sim| {
            let end = sim.file.news(sim.now, None).end.unwrap();
            (end.how, end.left.unwrap(), end.why)
        };
        let mut sim = Sim::new(Of::Cells);
        sim.next(Killed::No);
        let nothing = QuickResult {
            facts: json!({"checks": [{"outcome": "fail", "text": "No cell passes."}]}),
            ..QuickResult::default()
        };
        sim.file.answered(nothing, sim.now).unwrap();
        while sim.next(Killed::No) {}
        let (how, left, why) = told(&sim);
        assert_eq!((how, left), (StepRunHow::Finished, StepRunLeft::Check));
        assert_eq!(why.as_deref(), Some("No cell passes."));

        let mut sim = Sim::new(Of::Cells);
        guided::write_run(sim.root(), |analysis| {
            step_result::outdate_run(analysis, GuidedStepId::Clusters);
            Ok(saves())
        })
        .unwrap();
        while sim.next(Killed::No) {
            sim.happens(Happens::Answers);
        }
        assert_eq!(told(&sim).1, StepRunLeft::Stale);

        let mut sim = Sim::new(Of::Cells);
        sim.next(Killed::No);
        sim.file.strayed(MOVED, sim.now);
        let (how, left, why) = told(&sim);
        assert_eq!((how, left), (StepRunHow::Failed, StepRunLeft::Lost));
        assert!(why.unwrap().contains(MOVED));
    }

    /// The analyst's answers were saved while R compared the groups: what
    /// it compared isn't what the project holds.
    #[test]
    fn a_result_from_changed_answers_is_out_of_date_at_once() {
        for (of, table, stands) in [
            (Of::Bench, "sample\tvalue\n1\t2\n", true),
            (Of::Bench, "sample\tvalue\n1\t9\n", false),
            (Of::Blots, "sample\tvalue\n1\t2\n", true),
            (Of::Blots, "sample\tvalue\n1\t9\n", false),
        ] {
            let mut sim = Sim::new(of);
            sim.next(Killed::No);
            std::fs::write(sim.root().join(SAMPLES), table).unwrap();
            while sim.next(Killed::No) {
                sim.happens(Happens::Answers);
            }
            let record = guided::read(sim.root()).unwrap();
            let step = step_result::step(&record, of.step()).unwrap();
            assert_eq!(step.status == GuidedStatus::Done, stands, "{of:?} {table}");
            assert_eq!((step.history.len(), step.figures.len()), (1, 1));
        }
    }

    /// What a newer Sandhill began holds back its own analysis, also at a new
    /// place, and no other: not one made anew under its name, nor a copy.
    #[test]
    fn a_newer_sandhills_run_is_of_one_analysis() {
        let dir = tempfile::tempdir().unwrap();
        let made = |name: &str, number: Option<&str>| {
            let at = dir.path().join(name);
            std::fs::create_dir_all(at.join(".sandhill")).unwrap();
            if let Some(number) = number {
                std::fs::write(at.join(".sandhill/analysis-number"), number).unwrap();
            }
            at.to_string_lossy().into_owned()
        };
        let (project, copy) = (made("Blood", Some("1")), made("Blood copy", Some("1")));
        let run = dir.path().join("0123");
        std::fs::create_dir(&run).unwrap();
        let begun = |version: u32, number: Option<&str>| {
            let file = json!({"version": version, "project": project, "number": number,
                "start": "said in another way"});
            std::fs::write(run.join(FILE), file.to_string()).unwrap();
            Newer::read(&run)
        };
        assert!(begun(VERSION, Some("1")).is_none());
        let newer = begun(VERSION + 1, Some("1")).unwrap();
        assert_eq!(newer.id, "0123");
        assert_eq!(projects(dir.path()), [&*project]);
        assert!(newer.is_of(&project, Some("1")));
        assert!(!newer.is_of(&copy, Some("1")), "the original is there");
        assert!(!newer.is_of(&made("Lung", Some("2")), Some("2")));
        assert!(!newer.is_of(&made("Old", None), None));
        // Moved away, and then an analysis made anew under its name.
        let moved = dir.path().join("Blood, donor 1");
        std::fs::rename(&project, &moved).unwrap();
        assert!(newer.is_of(&moved.to_string_lossy(), Some("1")));
        assert!(newer.is_of(&project, None), "its disk may come back");
        made("Blood", Some("3"));
        assert!(!newer.is_of(&project, Some("3")));
        assert!(newer.is_of(&moved.to_string_lossy(), Some("1")));
        // Without a number it is known by its path.
        let newer = begun(VERSION + 1, None).unwrap();
        assert!(newer.is_of(&project, Some("3")));
        assert!(!newer.is_of(&moved.to_string_lossy(), Some("1")));
    }

    /// Only the figures of Reference genes are R's: nothing is put away by
    /// what becomes of them, and figures of other answers aren't kept.
    #[test]
    fn a_step_with_only_figures_stands_whatever_r_does() {
        let id = GuidedStepId::ReferenceGenes;
        let asked = || StepRunStart {
            step: Some(id),
            requests: {
                let mut requests = Of::Bench.requests(0);
                requests.remove(1);
                requests
            },
            author: None,
            ..start(Of::Bench, 0)
        };
        for (event, changes, figures) in [
            (Happens::Answers, false, 1),
            (Happens::Answers, true, 0),
            (Happens::Fails, false, 0),
            (Happens::Dies, false, 0),
            (Happens::Stop, false, 0),
        ] {
            let mut sim = Sim::new(Of::Bench);
            sim.file = RunFile::new(sim.project.clone(), asked(), 1).unwrap();
            if changes {
                std::fs::write(sim.root().join(SAMPLES), "sample\tvalue\n1\t9\n").unwrap();
            }
            while sim.next(Killed::No) {
                sim.happens(event);
            }
            let record = guided::read(sim.root()).unwrap();
            let step = step_result::step(&record, id).unwrap();
            assert_eq!(step.figures.len(), figures, "{event:?}");
            let done = |step: &GuidedStep| step.status == GuidedStatus::Done;
            assert!(record.steps.iter().all(done), "{event:?}");
        }
    }
}
