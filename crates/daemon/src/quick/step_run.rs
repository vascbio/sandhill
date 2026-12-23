//! A Guide step that the daemon carries (Juanjose, 2026-12-23, Q1801 A,
//! `docs/design/guide-background-plan.md`, section 3): the run file, what
//! comes next in a run, and its one writer. Nothing here talks to R or
//! Python; `server/step_runs.rs` does.
//!
//! The run file is written before anything is done, so a daemon that ends
//! at any moment leaves the next one what it needs: which request R is at,
//! the answers so far, how the run ended, and what is in the project.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sandhill_proto::{
    GuideChangeRow, GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStep, GuidedStepId,
    QuickProblem, QuickRequest, QuickResult, QuickTable, StepRun, StepRunEnd, StepRunHow,
    StepRunStart,
};
use serde::{Deserialize, Serialize};

use super::answer::{Adds, Said, Whose, problem, read};
use super::{card, folder, guided, step_choices, step_result};
use crate::files::write_atomic;

const FILE: &str = "run.json";
const VERSION: u32 = 1;

/// Whether the daemon carries `step` of an analysis of this kind; `None`
/// is the reading of single-cell's samples. The windows carry the others
/// (phases 3 and 4 of the plan).
pub fn carries(kind: GuidedKind, step: Option<GuidedStepId>) -> bool {
    kind == GuidedKind::SingleCell
        && step.is_none_or(|id| {
            use GuidedStepId::*;
            matches!(
                id,
                Samples | Quality | Normalise | Clusters | Markers | Names | Compare | Pathways
            )
        })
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

/// A run on the disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct RunFile {
    version: u32,
    pub id: String,
    pub project: String,
    pub started_ms: i64,
    pub start: StepRunStart,
    /// The steps up to this one as they were when Run was pressed.
    before: Vec<GuidedStep>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Answer {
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
    /// Its result is in the project, or there is nothing to put there.
    #[serde(default)]
    pub kept: bool,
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
    pub fn new(project: String, start: StepRunStart, now_ms: i64) -> Result<Self> {
        let analysis = guided::read(Path::new(&project))?;
        let id = start.step.unwrap_or(GuidedStepId::Samples);
        let at = analysis.steps.iter().position(|step| step.id == id);
        let at = at.with_context(|| format!("{} is not a step of this analysis.", id.label()))?;
        if start.requests.is_empty() || !carries(analysis.kind, start.step) {
            bail!("{} can't run in the background yet.", id.label());
        }
        Ok(RunFile {
            version: VERSION,
            id: uuid::Uuid::new_v4().simple().to_string(),
            project,
            started_ms: now_ms,
            start,
            before: analysis.steps[..=at].to_vec(),
            stop: false,
            closed: false,
            token: None,
            again: false,
            answers: Vec::new(),
            end: None,
        })
    }

    pub fn read(dir: &Path) -> Result<Self> {
        let file: Self = serde_json::from_slice(&std::fs::read(dir.join(FILE))?)?;
        if file.version != VERSION {
            bail!("it is from another version of Sandhill");
        }
        Ok(file)
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        write_atomic(&dir.join(FILE), &serde_json::to_vec(self)?)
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

    /// The step whose place in the record the run has.
    fn place(&self) -> GuidedStepId {
        self.start.step.unwrap_or(GuidedStepId::Samples)
    }

    /// The one order in which a run goes on, for the daemon that started it
    /// and for one that finds it on the disk. Stop counts until the end is
    /// decided, also when the answer is there already.
    pub fn next(&self, seen: Seen) -> Next {
        if self.answers.last().is_some_and(|last| last.adds.is_some()) {
            return Next::Record;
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
        let Some(request) = self.start.requests.get(self.answers.len()) else {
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

    /// Reads what R or Python said to the request it was at: the next one's
    /// turn, or the run's end when it says why it can't go on.
    pub fn take(&mut self, said: Said, at_ms: i64) -> Result<()> {
        let root = Path::new(&self.project);
        let analysis = guided::read(root)?;
        let whose = Whose::step_of(&analysis);
        let request = &self.start.requests[self.answers.len()];
        let result = read(request, whose, said).unwrap_or_else(|err| problem(format!("{err:#}")));
        self.took(whose, result, at_ms)
    }

    /// The same with a result that was known without asking.
    pub fn answered(&mut self, result: QuickResult, at_ms: i64) -> Result<()> {
        let analysis = guided::read(Path::new(&self.project))?;
        self.took(Whose::step_of(&analysis), result, at_ms)
    }

    fn took(&mut self, whose: Whose, mut result: QuickResult, at_ms: i64) -> Result<()> {
        if let Some(problem) = result.problem {
            self.failed(problem, at_ms);
            return Ok(());
        }
        if self.stop {
            // Its answer came just before the interrupt: it isn't in
            // `steps.R` either.
            return Ok(());
        }
        let request = &self.start.requests[self.answers.len()];
        let adds = Adds::of(
            Path::new(&self.project),
            request,
            whose,
            &mut result,
            self.start.author.as_ref(),
            at_ms,
        )?;
        self.token = None;
        self.again = false;
        self.answers.push(Answer { result, adds });
        if self.answers.len() == self.start.requests.len() {
            self.ended(StepRunHow::Finished, at_ms);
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
        self.end.get_or_insert(End {
            how,
            at_ms: at_ms.max(self.started_ms),
            error: None,
            problem: None,
            kept: false,
        });
    }

    /// It can't go on: `problem` says why.
    pub fn failed(&mut self, problem: QuickProblem, at_ms: i64) {
        if self.end.is_none() {
            self.ended(StepRunHow::Failed, at_ms);
            if let Some(end) = &mut self.end {
                end.error = Some(problem.message.clone());
                end.problem = Some(problem);
            }
        }
    }

    /// What was written from a copy of this file. Stop, or the project
    /// closing, may have been noted here meanwhile.
    pub fn keep_from(&mut self, written: Self) {
        self.answers = written.answers;
        self.end = written.end;
    }

    /// The result of the last request that has one.
    pub fn last_result(&self) -> Option<QuickResult> {
        self.answers.last().map(|answer| answer.result.clone())
    }

    /// The one writer of the run's result: the step, its line in History
    /// and the steps after it; then the tables on the card. Each part is
    /// there once, however often this is asked again.
    pub fn write(&mut self) -> Result<()> {
        let end = self.end.as_ref().context("the run goes on")?;
        let root = Path::new(&self.project);
        match end.how {
            StepRunHow::Finished => {
                let number = self.write_step(end)?;
                let tables = self.tables();
                if let Some(number) = number.filter(|_| !tables.is_empty()) {
                    folder::change_card(root, |mut card| {
                        for table in &tables {
                            card::merge(&mut card, table);
                        }
                        card.written = card.written.max(Some(number));
                        card
                    })?;
                }
                folder::mirror(root)?;
            }
            StepRunHow::Stopped if self.start.step.is_some() => {
                self.write_step(end)?;
            }
            _ => {}
        }
        if let Some(end) = &mut self.end {
            end.kept = true;
        }
        Ok(())
    }

    /// The number of the write; `None` when the step has run again since,
    /// under an older Sandhill: an older run never replaces a newer one.
    fn write_step(&self, end: &End) -> Result<Option<u64>> {
        let place = self.place();
        guided::write_run(Path::new(&self.project), |analysis| {
            let now = step_result::step(analysis, place).context("The step is gone.")?;
            if let Some(written) = now.written.as_ref()
                && written.run.as_ref() == Some(&self.id)
            {
                return Ok((Some(written.number), false));
            }
            let before = self.before.last().context("the run file has no step")?;
            if runs(now) > runs(before) || now.last_run_ms != before.last_run_ms {
                return Ok((None, false));
            }
            let outdated = self.before.iter().any(|before| {
                step_result::step(analysis, before.id)
                    .is_some_and(|now| step_result::changed(before, now))
            });
            if end.how == StepRunHow::Stopped {
                let author = self.start.author.clone();
                step_result::stopped_line(analysis, place, end.at_ms, self.took_ms(end), author);
                step_result::outdate_stopped(analysis, place);
            } else {
                self.keep(analysis)?;
                if let Some(id) = self.start.step
                    && step_result::ended(analysis, id).is_ok()
                {
                    let line = step_result::Line {
                        at_ms: end.at_ms,
                        took_ms: self.took_ms(end),
                        author: self.start.author.clone(),
                        changes: self.changes(before),
                    };
                    step_result::ran(analysis, id, line);
                }
                if outdated
                    && place != GuidedStepId::Samples
                    && let Some(step) = step_result::step_mut(analysis, place)
                    && step_result::finished(step.status)
                {
                    step.status = GuidedStatus::OutOfDate;
                }
            }
            let now_ms = crate::journal::now_ms();
            let number = step_result::mark_written(analysis, place, &self.id, now_ms);
            Ok((Some(number), true))
        })
    }

    /// The step's result, as its Guide makes it.
    fn keep(&self, analysis: &mut GuidedAnalysis) -> Result<()> {
        let mut results = self.answers.iter().map(|answer| answer.result.clone());
        let mut requests = self.start.requests.iter().cloned();
        match (analysis.kind, requests.next(), results.next()) {
            (GuidedKind::SingleCell, Some(request), Some(result)) => match self.place() {
                GuidedStepId::Samples => {
                    step_result::keep_samples_read(analysis, request, result);
                }
                id => step_result::keep_cells_step(analysis, id, request, result),
            },
            _ => bail!("This run has no result."),
        }
        Ok(())
    }

    /// History's rows: what this run was asked that the one before wasn't.
    fn changes(&self, before: &GuidedStep) -> Vec<GuideChangeRow> {
        match (before.requests.last(), self.start.requests.last()) {
            (Some(before), Some(after)) => step_choices::changed_choices(before, after),
            _ => self.start.changes.clone(),
        }
    }

    fn tables(&self) -> Vec<QuickTable> {
        if self.place() == GuidedStepId::Samples {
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
        let stuck = End {
            how: StepRunHow::Finished,
            at_ms: now_ms.max(self.started_ms),
            error: None,
            problem: None,
            kept: false,
        };
        let end = match (&self.end, &unwritten) {
            (Some(end), None) => Some(end).filter(|end| end.kept),
            (end, Some(_)) => Some(end.as_ref().unwrap_or(&stuck)),
            (None, None) => None,
        };
        StepRun {
            id: self.id.clone(),
            session: self.start.session.clone(),
            step: self.start.step,
            words: self.start.words.clone(),
            elapsed_ms: since(self.started_ms),
            stopping: self.stop && end.is_none(),
            requests: Vec::new(),
            end: end.map(|end| StepRunEnd {
                how: end.how,
                ago_ms: since(end.at_ms),
                took_ms: self.took_ms(end).max(0) as u64,
                error: end.error.clone(),
                problem: end.problem.clone(),
                tables: if end.how == StepRunHow::Finished {
                    self.tables()
                } else {
                    Vec::new()
                },
                unwritten,
            }),
        }
    }
}

/// How many runs of a step its record tells of.
fn runs(step: &GuidedStep) -> usize {
    let ran = |line: &&sandhill_proto::GuideHistory| {
        line.elapsed_ms.is_some() || line.stopped_ms.is_some()
    };
    step.history.iter().filter(ran).count()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::GuidedLanguage;
    use serde_json::json;

    use super::*;

    const STEP: GuidedStepId = GuidedStepId::Markers;
    const TABLE: &str = "results/sc_markers.csv";

    fn analysis(dir: &Path) -> String {
        let matrix = dir.join("ctrl/filtered_feature_bc_matrix");
        std::fs::create_dir_all(&matrix).unwrap();
        for file in ["barcodes.tsv", "features.tsv", "matrix.mtx"] {
            std::fs::write(matrix.join(file), "as read by R\n").unwrap();
        }
        let project = guided::create(
            GuidedKind::SingleCell,
            GuidedLanguage::R,
            &dir.to_string_lossy(),
            "PBMC",
            &[matrix.to_string_lossy().into_owned()],
            None,
        )
        .unwrap();
        std::fs::create_dir_all(project.join("results")).unwrap();
        std::fs::write(project.join(TABLE), "cluster,gene\n1,CD3E\n").unwrap();
        guided::write_run(&project, |analysis| {
            for step in &mut analysis.steps {
                if step.id != GuidedStepId::Report {
                    step.status = GuidedStatus::Done;
                }
            }
            Ok(((), true))
        })
        .unwrap();
        project.to_string_lossy().into_owned()
    }

    fn start(run: usize) -> StepRunStart {
        StepRunStart {
            session: "r".into(),
            step: Some(STEP),
            words: "Finding marker genes…".into(),
            requests: vec![QuickRequest::ScMarkers {
                input: format!("results/run_{run}.rds"),
                table: "sc_markers".into(),
            }],
            author: None,
            changes: Vec::new(),
        }
    }

    fn reply() -> Said {
        Said::Reply(json!({
            "facts": {"checks": [{"outcome": "pass", "text": "3 clusters."}]},
            "table": {"name": "sc_markers", "rows": 1, "columns": []},
            "sentence": "3 clusters have marker genes.",
        }))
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
        Dies,
        Stop,
        Reads(usize),
        Saves(usize),
    }

    struct Sim {
        dir: tempfile::TempDir,
        project: String,
        windows: [GuidedAnalysis; 2],
        file: RunFile,
        sent: Vec<(String, Sent)>,
        alive: bool,
        now: i64,
    }

    impl Sim {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let project = analysis(dir.path());
            let record = guided::read(Path::new(&project)).unwrap();
            let file = RunFile::new(project.clone(), start(0), 1).unwrap();
            let sim = Self {
                dir,
                project,
                windows: [record.clone(), record],
                file,
                sent: Vec::new(),
                alive: true,
                now: 1,
            };
            sim.save();
            sim
        }

        fn again(&mut self, run: usize) {
            self.now += 1;
            self.alive = true;
            self.sent.clear();
            self.file = RunFile::new(self.project.clone(), start(run), self.now).unwrap();
            self.save();
        }

        fn save(&self) {
            self.file.save(&self.dir.path().join("run")).unwrap();
        }

        fn root(&self) -> &Path {
            Path::new(&self.project)
        }

        fn at(&mut self) -> Option<&mut Sent> {
            let token = self.file.token.as_ref()?;
            let sent = self.sent.iter_mut().find(|(sent, _)| sent == token);
            sent.map(|(_, state)| state)
        }

        fn seen(&mut self) -> Seen {
            let (alive, now) = (self.alive, self.now);
            let at = self.at().copied();
            Seen {
                kernel: match at {
                    _ if !alive => Kernel::Gone,
                    Some(Sent::Works) => Kernel::Busy,
                    _ => Kernel::Free,
                },
                sent: at.is_some(),
                begun: at.is_some_and(|at| at != Sent::Lost),
                said: match at {
                    Some(Sent::Answered) => Some((reply(), now)),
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
                        self.file.sends(token.clone());
                        self.save();
                        match killed {
                            Killed::Between => {}
                            Killed::Lost => self.sent.push((token, Sent::Lost)),
                            _ => self.sent.push((token, Sent::Works)),
                        }
                    }
                    Next::Take(said, at_ms) => self.file.take(said, at_ms).unwrap(),
                    Next::End(how) => self.file.ended(how, now),
                    Next::Record => self.file.record().unwrap(),
                    Next::Write if killed == Killed::Between => {
                        let end = self.file.end.clone().unwrap();
                        if matches!(end.how, StepRunHow::Finished | StepRunHow::Stopped) {
                            self.file.write_step(&end).unwrap();
                        }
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
                Happens::Answers | Happens::Fails if !self.alive => {}
                Happens::Answers | Happens::Fails => {
                    if let Some(at) = self.at().filter(|at| **at == Sent::Works) {
                        *at = match event {
                            Happens::Answers => Sent::Answered,
                            _ => Sent::Failed,
                        };
                    }
                }
                Happens::Dies => self.alive = false,
                Happens::Stop => {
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
            3 => Just(Happens::Answers),
            1 => Just(Happens::Fails),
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
            runs in prop::collection::vec(prop::collection::vec(happens(), 0..12), 1..3),
        ) {
            let mut sim = Sim::new();
            let (mut lines, mut calls) = (Vec::new(), Vec::new());
            for (run, events) in runs.into_iter().enumerate() {
                if run > 0 {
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
                for _ in 0..20 {
                    if !sim.next(Killed::No) {
                        break;
                    }
                    sim.happens(Happens::Answers);
                }
                let end = sim.file.end.clone().unwrap();
                prop_assert!(end.kept);
                let said = sim.at().copied();
                prop_assert_eq!(end.how == StepRunHow::Failed, said == Some(Sent::Failed) && !sim.file.stop);
                match end.how {
                    StepRunHow::Finished => {
                        lines.push(false);
                        calls.push(run);
                    }
                    StepRunHow::Stopped => lines.push(true),
                    _ => {}
                }
                // R began the request once at most, and one is given up
                // only when it was sent again and got lost once more.
                let lost = sim.sent.iter().filter(|(_, sent)| *sent == Sent::Lost).count();
                prop_assert!(sim.sent.len() - lost <= 1);
                prop_assert!(end.how != StepRunHow::Unfinished || lost > 0);
            }
            let record = guided::read(sim.root()).unwrap();
            let step = step_result::step(&record, STEP).unwrap();
            let kept: Vec<bool> = step.history.iter().map(|l| l.stopped_ms.is_some()).collect();
            prop_assert_eq!(&kept, &lines);
            let script = std::fs::read_to_string(sim.root().join("steps.R")).unwrap_or_default();
            let written: Vec<usize> = script
                .lines()
                .filter_map(|line| line.split_once("run_")?.1.split_once(".rds")?.0.parse().ok())
                .collect();
            prop_assert_eq!(&written, &calls);
            if let Some(last) = calls.last() {
                let QuickRequest::ScMarkers { input, .. } = &step.requests[0] else {
                    panic!("{:?}", step.requests);
                };
                prop_assert_eq!(input, &format!("results/run_{last}.rds"));
                let card = folder::card(sim.root()).unwrap();
                prop_assert_eq!(card.tables.len(), 1);
            }
            let done = step.status == GuidedStatus::Done;
            prop_assert_eq!(done, lines.last() != Some(&true));
            let later = step_result::step(&record, GuidedStepId::Names).unwrap();
            prop_assert_eq!(later.status == GuidedStatus::Done, lines.is_empty());
        }
    }

    /// An older Sandhill ran the step while this daemon was away: its
    /// result stays.
    #[test]
    fn a_late_result_never_replaces_a_newer_one() {
        let mut sim = Sim::new();
        assert!(sim.next(Killed::No));
        sim.happens(Happens::Answers);
        guided::write_run(sim.root(), |analysis| {
            let line = step_result::Line {
                at_ms: 5,
                ..Default::default()
            };
            step_result::ran(analysis, STEP, line);
            Ok(((), true))
        })
        .unwrap();
        while sim.next(Killed::No) {}
        assert_eq!(sim.file.end.as_ref().unwrap().how, StepRunHow::Finished);
        let record = guided::read(sim.root()).unwrap();
        let step = step_result::step(&record, STEP).unwrap();
        assert_eq!(step.history.len(), 1);
        assert!(step.requests.is_empty() && step.written.is_none());
        assert!(folder::card(sim.root()).unwrap().tables.is_empty());
    }

    /// A choice that another way changed, or an earlier step: the result is
    /// kept and out of date at once.
    #[test]
    fn a_result_on_changed_steps_is_out_of_date_at_once() {
        for changed in [GuidedStepId::Clusters, STEP] {
            let mut sim = Sim::new();
            guided::write_run(sim.root(), |analysis| {
                step_result::outdate_run(analysis, changed);
                Ok(((), true))
            })
            .unwrap();
            while sim.next(Killed::No) {
                sim.happens(Happens::Answers);
            }
            let record = guided::read(sim.root()).unwrap();
            let step = step_result::step(&record, STEP).unwrap();
            assert_eq!(step.status, GuidedStatus::OutOfDate, "{changed:?}");
            assert_eq!((step.history.len(), step.requests.len()), (1, 1));
        }
    }

    /// The run of a failed check is no run in History, and nothing is
    /// written of one that R refused.
    #[test]
    fn only_a_finished_check_is_a_run() {
        let mut sim = Sim::new();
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
}
