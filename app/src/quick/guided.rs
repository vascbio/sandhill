//! A guided analysis made by Start an Analysis (Juanjose, 2026-11-21;
//! `docs/design/guided-analysis-plan.md`, section 3): its record
//! (`.sandhill/analysis.json`), the checks of its samples, and its steps,
//! run as Explore templates in the project's R session. Each step first
//! loads its input again from the files in `data/` and `results/`, so what
//! the user does in the Console never changes what a step works on. The
//! Guide draws it (`view::quick::guided`).

use gpui_kit::*;
use sandhill_proto::{
    Call, GUIDED_RECORD, GeneIds, GuidedAnalysis, GuidedCheck, GuidedInputRole, GuidedOutcome,
    GuidedReportWritten, GuidedStatus, GuidedStep, GuidedStepId, Known, QuickCard, QuickCardTable,
    QuickEnrichSettings, QuickFactor, QuickPlot, QuickRequest, QuickResult, QuickTableKind,
    QuickValues,
};

use super::{add_differential_table, factors, merge, settings, usable, variable_name};
use crate::workbench::Workbench;

/// Whether the project on this Mac carries a guided analysis.
pub(crate) fn has_record(project: &str) -> bool {
    std::path::Path::new(project).join(GUIDED_RECORD).is_file()
}

pub(crate) fn step(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<&GuidedStep> {
    analysis.steps.iter().find(|s| s.id == id)
}

fn step_mut(analysis: &mut GuidedAnalysis, id: GuidedStepId) -> Option<&mut GuidedStep> {
    analysis.steps.iter_mut().find(|s| s.id == id)
}

/// Done, with or without a warning.
pub(crate) fn finished(status: GuidedStatus) -> bool {
    matches!(status, GuidedStatus::Done | GuidedStatus::Warning)
}

/// The step the Guide opens: the one asked for, else the first not done.
pub(crate) fn open_step(
    analysis: &GuidedAnalysis,
    asked: Option<GuidedStepId>,
) -> Option<GuidedStepId> {
    asked
        .filter(|id| analysis.steps.iter().any(|s| s.id == *id))
        .or_else(|| {
            analysis
                .steps
                .iter()
                .find(|s| !finished(s.status))
                .map(|s| s.id)
        })
}

/// A step changed: the steps after it that ran are out of date.
pub(crate) fn outdate_after(analysis: &mut GuidedAnalysis, id: GuidedStepId) {
    let Some(at) = analysis.steps.iter().position(|s| s.id == id) else {
        return;
    };
    for later in &mut analysis.steps[at + 1..] {
        if finished(later.status) {
            later.status = GuidedStatus::OutOfDate;
        }
    }
}

/// The step that comes after `id`.
fn next_step(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<GuidedStepId> {
    let at = analysis.steps.iter().position(|s| s.id == id)?;
    analysis.steps.get(at + 1).map(|s| s.id)
}

fn check(outcome: GuidedOutcome, text: impl Into<String>) -> GuidedCheck {
    GuidedCheck {
        outcome,
        text: text.into(),
    }
}

/// The checks of the first step: raw counts, at least two samples in each
/// group of the first factor (the one compared), and no other factor the
/// same as the groups. `left_out` samples don't count.
pub(crate) fn sample_checks(
    counts: Option<&QuickCardTable>,
    factors: &[QuickFactor],
    left_out: &[String],
) -> Vec<GuidedCheck> {
    let Some(counts) = counts else {
        return Vec::new();
    };
    let mut checks = Vec::new();
    if counts.kind.usable() != Some(&QuickTableKind::Counts) {
        checks.push(check(
            GuidedOutcome::Fail,
            "This doesn't look like a count table: Sandhill expects a column of gene IDs, then a column of whole-number counts for each sample.",
        ));
        return checks;
    }
    if matches!(
        counts.values.as_ref().and_then(Known::usable),
        Some(QuickValues::Normalized | QuickValues::Logged)
    ) {
        checks.push(check(
            GuidedOutcome::Fail,
            "These look normalized. Finding changed genes needs the raw counts: ask your core facility for them.",
        ));
        return checks;
    }
    let samples: Vec<String> = usable(&counts.samples)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !left_out.contains(s))
        .collect();
    let Some(groups) = factors.first() else {
        checks.push(check(
            GuidedOutcome::Fail,
            "Tell Sandhill which group each sample is in: add a sample sheet, or make groups below.",
        ));
        return checks;
    };
    let level_of = |factor: &QuickFactor, sample: &str| {
        factor
            .assignments
            .iter()
            .find(|(s, _)| s == sample)
            .map(|(_, level)| level.clone())
    };
    let sizes: Vec<(String, usize)> = groups
        .levels
        .iter()
        .map(|level| {
            let n = samples
                .iter()
                .filter(|s| level_of(groups, s).as_deref() == Some(level))
                .count();
            (level.clone(), n)
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    if sizes.len() < 2 {
        checks.push(check(
            GuidedOutcome::Fail,
            format!(
                "Finding changed genes needs at least two groups in {} to compare.",
                groups.name
            ),
        ));
    }
    for (level, n) in sizes.iter().filter(|(_, n)| *n < 2) {
        checks.push(check(
            GuidedOutcome::Fail,
            format!("Each group needs at least 2 samples to find changed genes: {level} has {n}."),
        ));
    }
    let ungrouped: Vec<&str> = samples
        .iter()
        .filter(|s| level_of(groups, s).is_none())
        .map(String::as_str)
        .collect();
    if !ungrouped.is_empty() {
        checks.push(check(
            GuidedOutcome::Warning,
            format!("Not in a group, so left out: {}.", ungrouped.join(", ")),
        ));
    }
    for other in &factors[1..] {
        // The same split of the samples, under other names: each level of
        // one goes with exactly one level of the other.
        let pairs: Vec<(String, String)> = samples
            .iter()
            .filter_map(|s| Some((level_of(groups, s)?, level_of(other, s)?)))
            .collect();
        let one_to_one = !pairs.is_empty()
            && pairs
                .iter()
                .all(|(g, o)| pairs.iter().all(|(g2, o2)| (g == g2) == (o == o2)));
        if one_to_one && sizes.len() > 1 {
            checks.push(check(
                GuidedOutcome::Warning,
                format!(
                    "Each group is in a {} of its own, so {} and the groups can't be told apart.",
                    other.name, other.name
                ),
            ));
        }
    }
    if !checks.iter().any(|c| c.outcome != GuidedOutcome::Pass) {
        let listed: Vec<String> = sizes
            .iter()
            .map(|(level, n)| format!("{level} ({n})"))
            .collect();
        checks.push(check(
            GuidedOutcome::Pass,
            format!("{} groups: {}.", sizes.len(), listed.join(", ")),
        ));
    }
    checks
}

/// The groups as the report gives them: `control: c1, c2; treated: t1, t2`,
/// then any other factor. Changing them makes the later steps out of date.
pub(crate) fn groups_text(factors: &[QuickFactor], left_out: &[String]) -> String {
    factors
        .iter()
        .map(|f| {
            let levels: Vec<String> = f
                .levels
                .iter()
                .map(|level| {
                    let samples: Vec<&str> = f
                        .assignments
                        .iter()
                        .filter(|(s, l)| l == level && !left_out.contains(s))
                        .map(|(s, _)| s.as_str())
                        .collect();
                    format!("{level}: {}", samples.join(", "))
                })
                .collect();
            format!("{} ({})", f.name, levels.join("; "))
        })
        .collect::<Vec<_>>()
        .join(". ")
}

/// The Gene Ontology request for a results `table`, or what it still needs.
pub(crate) fn enrich_request(
    card: &QuickCard,
    table: &QuickCardTable,
    taken: &[String],
) -> Result<QuickRequest, &'static str> {
    let organism = usable(&card.organism)
        .filter(|o| o == "human" || o == "mouse")
        .ok_or("Pathways need human or mouse genes for now: the Gene Ontology comes from the organism's own package. Say which on the card.")?;
    let gene = usable(&table.gene).ok_or("Say which column has the gene IDs first.")?;
    let ids: GeneIds = usable(&table.gene_ids)
        .ok_or("Say whether the gene IDs are Ensembl, Entrez or gene symbols first.")?;
    let fc = usable(&table.fc).ok_or("Say which column has the fold change first.")?;
    let padj = usable(&table.padj).ok_or("Say which column has the adjusted p-value first.")?;
    let up = variable_name(&format!("{}_go_up", table.name), None, taken);
    let mut taken = taken.to_vec();
    taken.push(up.clone());
    let down = variable_name(&format!("{}_go_down", table.name), None, &taken);
    Ok(QuickRequest::Enrich {
        table: table.name.clone(),
        settings: Box::new(QuickEnrichSettings {
            gene,
            ids,
            organism,
            fc,
            padj,
            cutoffs: card.cutoffs,
            up,
            down,
            directory: "results".into(),
        }),
    })
}

impl Workbench {
    /// Reads the project's guided analysis, when it has one.
    pub(crate) fn guided_read(&mut self, cx: &mut Context<Self>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        if !has_record(&project) {
            return;
        }
        let read = daemon.call::<GuidedAnalysis>(Call::GuidedRead { project });
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                if let Some(quick) = this.quick_mut() {
                    match read {
                        Ok(analysis) => quick.analysis = Some(analysis),
                        Err(err) => {
                            quick.error = Some(format!("The analysis can't be read: {err:#}"))
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The count table on the card: the input copied into `data/`.
    pub(crate) fn guided_counts(&self) -> Option<&QuickCardTable> {
        let quick = self.quick.as_ref()?;
        let analysis = quick.analysis.as_ref()?;
        let file = &analysis
            .inputs
            .iter()
            .find(|i| i.role == GuidedInputRole::Counts)?
            .file;
        quick.card.tables.iter().find(|t| &t.file == file)
    }

    /// Samples the user left out, with their reasons in the record.
    pub(crate) fn guided_left_out(&self) -> Vec<String> {
        self.quick
            .as_ref()
            .and_then(|q| q.analysis.as_ref())
            .and_then(|a| step(a, GuidedStepId::Quality))
            .map(|s| s.left_out.iter().map(|l| l.sample.clone()).collect())
            .unwrap_or_default()
    }

    pub(crate) fn guided_sample_checks(&self) -> Vec<GuidedCheck> {
        let Some(quick) = &self.quick else {
            return Vec::new();
        };
        sample_checks(
            self.guided_counts(),
            factors(&quick.card),
            &self.guided_left_out(),
        )
    }

    /// Opens a step in the Guide.
    pub(crate) fn guided_open(&mut self, id: GuidedStepId, cx: &mut Context<Self>) {
        if let Some(quick) = self.quick_mut() {
            quick.step_open = Some(id);
            quick.error = None;
        }
        cx.notify();
    }

    fn guided_update(&mut self, f: impl FnOnce(&mut GuidedAnalysis), cx: &mut Context<Self>) {
        let Some(analysis) = self.quick_mut().and_then(|q| q.analysis.as_mut()) else {
            return;
        };
        f(analysis);
        self.guided_save(cx);
    }

    fn guided_save(&mut self, cx: &mut Context<Self>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let Some(analysis) = self.quick.as_ref().and_then(|q| q.analysis.clone()) else {
            return;
        };
        let saved = daemon.call::<serde_json::Value>(Call::GuidedSave { project, analysis });
        cx.spawn(async move |this, cx| {
            if let Err(err) = saved.await {
                this.update(cx, |this, cx| {
                    if let Some(quick) = this.quick_mut() {
                        quick.error = Some(format!("The analysis can't be saved: {err:#}"));
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Runs `requests` one after another in the project's R session, then
    /// `done` with what each returned. The first failure stops them and
    /// shows in the Guide.
    fn guided_run(
        &mut self,
        busy: &str,
        requests: Vec<QuickRequest>,
        done: impl FnOnce(
            &mut Workbench,
            Vec<QuickRequest>,
            Vec<QuickResult>,
            &mut Window,
            &mut Context<Workbench>,
        ) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let Some(quick) = self.quick_mut() else {
            return;
        };
        let (Some(session), None) = (quick.loaded_in.clone(), &quick.busy) else {
            if quick.loaded_in.is_none() {
                quick.error = Some("R isn't ready yet. Wait for the tables to load.".into());
                cx.notify();
            }
            return;
        };
        quick.busy = Some(busy.into());
        quick.error = None;
        quick.sentence = None;
        let handle = self.window_handle;
        let generation = self.generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut results = Vec::new();
            let mut failed = None;
            for request in &requests {
                let run = daemon.call::<QuickResult>(Call::QuickRun {
                    session: session.clone(),
                    project: project.clone(),
                    request: request.clone(),
                });
                match run.await {
                    Ok(result) => results.push(result),
                    Err(err) => {
                        failed = Some(format!("{err:#}"));
                        break;
                    }
                }
            }
            cx.update_window(handle, |_, window, cx| {
                this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return;
                    }
                    if let Some(quick) = this.quick_mut() {
                        quick.busy = None;
                        quick.made = true;
                    }
                    match failed {
                        Some(err) => {
                            if let Some(quick) = this.quick_mut() {
                                quick.error = Some(err);
                            }
                        }
                        None => done(this, requests, results, window, cx),
                    }
                    cx.notify();
                })
                .ok();
            })
            .ok();
        })
        .detach();
    }

    /// Loads the count table again from `data/`, so a step never works on
    /// what the Console changed.
    fn guided_load_counts(&self) -> Option<(QuickRequest, QuickCardTable)> {
        let table = self.guided_counts()?.clone();
        Some((
            QuickRequest::Load {
                file: table.file.clone(),
                sheet: table.sheet.clone(),
                name: table.name.clone(),
            },
            table,
        ))
    }

    fn guided_fail(&mut self, message: &str, cx: &mut Context<Self>) {
        if let Some(quick) = self.quick_mut() {
            quick.error = Some(message.into());
        }
        cx.notify();
    }

    /// Step 1's Continue: the groups as they are now, checked.
    pub(crate) fn guided_continue_samples(&mut self, cx: &mut Context<Self>) {
        let checks = self.guided_sample_checks();
        if checks.is_empty() || checks.iter().any(|c| c.outcome == GuidedOutcome::Fail) {
            return;
        }
        let Some(quick) = &self.quick else {
            return;
        };
        let groups = groups_text(factors(&quick.card), &self.guided_left_out());
        let warning = checks.iter().any(|c| c.outcome == GuidedOutcome::Warning);
        self.guided_update(
            |analysis| {
                let changed = step(analysis, GuidedStepId::Samples)
                    .is_some_and(|s| s.methods.as_deref() != Some(groups.as_str()));
                if let Some(samples) = step_mut(analysis, GuidedStepId::Samples) {
                    samples.status = if warning {
                        GuidedStatus::Warning
                    } else {
                        GuidedStatus::Done
                    };
                    samples.sentence = checks
                        .iter()
                        .find(|c| c.outcome == GuidedOutcome::Pass)
                        .map(|c| c.text.clone());
                    samples.checks = checks;
                    samples.methods = Some(groups);
                }
                if changed {
                    outdate_after(analysis, GuidedStepId::Samples);
                }
            },
            cx,
        );
        self.guided_open_next(GuidedStepId::Samples, cx);
    }

    pub(crate) fn guided_open_next(&mut self, id: GuidedStepId, cx: &mut Context<Self>) {
        let Some(quick) = self.quick_mut() else {
            return;
        };
        let next = quick.analysis.as_ref().and_then(|a| next_step(a, id));
        quick.step_open = next;
        cx.notify();
    }

    /// Step 2: library sizes, PCA and sample correlation, and their checks.
    pub(crate) fn guided_run_quality(&mut self, cx: &mut Context<Self>) {
        let Some((load, table)) = self.guided_load_counts() else {
            return self.guided_fail("The count table hasn't loaded yet.", cx);
        };
        let Some(quick) = &self.quick else {
            return;
        };
        let settings = settings(&quick.card, &table, "");
        let plot = |plot: QuickPlot| QuickRequest::Plot {
            plot,
            table: table.name.clone(),
            settings: Box::new(settings.clone()),
            output: None,
        };
        let requests = vec![
            load,
            plot(QuickPlot::LibrarySizes),
            plot(QuickPlot::Pca),
            plot(QuickPlot::Correlation),
            QuickRequest::Quality {
                table: table.name.clone(),
                settings: Box::new(settings.clone()),
            },
        ];
        self.guided_run(
            "Checking the samples…",
            requests,
            |this, requests, results, _, cx| {
                let quality = results.last().cloned().unwrap_or_default();
                let checks: Vec<GuidedCheck> =
                    serde_json::from_value(quality.facts["checks"].clone()).unwrap_or_default();
                let warning = checks.iter().any(|c| c.outcome != GuidedOutcome::Pass);
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                            step.status = if warning {
                                GuidedStatus::Warning
                            } else {
                                GuidedStatus::Done
                            };
                            step.requests = requests;
                            step.checks = checks;
                            step.sentence = quality.sentence.clone();
                            step.methods = quality.facts["methods"].as_str().map(str::to_string);
                        }
                        outdate_after(analysis, GuidedStepId::Quality);
                    },
                    cx,
                );
                if !warning {
                    this.guided_open_next(GuidedStepId::Quality, cx);
                }
            },
            cx,
        );
    }

    /// Leaves a sample out of the steps after the quality check, with the
    /// user's reason, which the report gives.
    pub(crate) fn guided_leave_out(
        &mut self,
        sample: String,
        reason: String,
        cx: &mut Context<Self>,
    ) {
        let reason = reason.trim().to_string();
        if reason.is_empty() {
            return self.guided_fail("Say why it is left out: the report gives the reason.", cx);
        }
        self.guided_update(
            |analysis| {
                if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                    step.left_out.retain(|l| l.sample != sample);
                    step.left_out
                        .push(sandhill_proto::GuidedLeftOut { sample, reason });
                }
                outdate_after(analysis, GuidedStepId::Quality);
            },
            cx,
        );
    }

    pub(crate) fn guided_put_back(&mut self, sample: String, cx: &mut Context<Self>) {
        self.guided_update(
            |analysis| {
                if let Some(step) = step_mut(analysis, GuidedStepId::Quality) {
                    step.left_out.retain(|l| l.sample != sample);
                }
                outdate_after(analysis, GuidedStepId::Quality);
            },
            cx,
        );
    }

    /// Step 3: Find Changed Genes with the card's design (DESeq2 at first),
    /// without the samples left out, then the volcano plot.
    pub(crate) fn guided_run_changed(&mut self, cx: &mut Context<Self>) {
        let Some((load, table)) = self.guided_load_counts() else {
            return self.guided_fail("The count table hasn't loaded yet.", cx);
        };
        let formula = self.quick_input(|i| &i.formula, cx);
        let reduced = self.quick_input(|i| &i.reduced, cx);
        let left_out = self.guided_left_out();
        let Some(quick) = &self.quick else {
            return;
        };
        let mut taken: Vec<String> = quick
            .card
            .tables
            .iter()
            .map(|t| t.name.clone())
            .chain(quick.outputs.iter().map(|(n, _)| n.clone()))
            .collect();
        let Some(mut request) =
            quick
                .de
                .request(&quick.card, &table, &formula, &reduced, &mut taken)
        else {
            return self.guided_fail("Choose which groups to compare under Change… first.", cx);
        };
        if let QuickRequest::Differential { settings, .. } = &mut request {
            settings.samples.retain(|s| !left_out.contains(s));
        }
        let gene_ids = usable(&table.gene_ids);
        self.guided_run(
            "Finding changed genes…",
            vec![load, request],
            move |this, requests, results, window, cx| {
                let result = results.last().cloned().unwrap_or_default();
                let outputs: Vec<String> = result
                    .differential
                    .iter()
                    .map(|d| d.table.file.clone())
                    .collect();
                let first = result.differential.first().map(|d| d.table.name.clone());
                let session = this.quick.as_ref().and_then(|q| q.loaded_in.clone());
                if let Some(quick) = this.quick_mut() {
                    for output in result.differential.clone() {
                        add_differential_table(quick, output, gene_ids);
                    }
                }
                this.quick_save_card(cx);
                if let (Some(name), Some(session)) = (&first, session) {
                    this.quick_show(session, name.clone(), window, cx);
                }
                let methods = result.facts["methods"].as_str().map(str::to_string);
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Changed) {
                            step.status = GuidedStatus::Done;
                            step.requests = requests;
                            step.outputs = outputs;
                            step.sentence = result.sentence.clone();
                            step.methods = methods;
                        }
                        outdate_after(analysis, GuidedStepId::Changed);
                    },
                    cx,
                );
                if let Some(name) = first {
                    this.guided_plot_into(GuidedStepId::Changed, &name, QuickPlot::Volcano, cx);
                }
            },
            cx,
        );
    }

    /// Draws `plot` from `table` and adds the request to the step's, so the
    /// report draws it too.
    fn guided_plot_into(
        &mut self,
        id: GuidedStepId,
        table: &str,
        plot: QuickPlot,
        cx: &mut Context<Self>,
    ) {
        let Some(quick) = &self.quick else {
            return;
        };
        let Some(card_table) = quick.card.tables.iter().find(|t| t.name == table) else {
            return;
        };
        let request = QuickRequest::Plot {
            plot,
            table: table.to_string(),
            settings: Box::new(settings(&quick.card, card_table, "")),
            output: None,
        };
        self.guided_run(
            "Drawing the plot…",
            vec![request],
            move |this, requests, results, _, cx| {
                let sentence = results.last().and_then(|r| r.sentence.clone());
                if let Some(quick) = this.quick_mut() {
                    quick.sentence = sentence;
                }
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, id) {
                            step.requests.extend(requests);
                        }
                    },
                    cx,
                );
            },
            cx,
        );
    }

    /// The results table step 3 wrote first, as loaded on the card.
    pub(crate) fn guided_results(&self) -> Option<QuickCardTable> {
        let quick = self.quick.as_ref()?;
        let changed = step(quick.analysis.as_ref()?, GuidedStepId::Changed)?;
        if !finished(changed.status) {
            return None;
        }
        let file = changed.outputs.first()?;
        quick
            .card
            .tables
            .iter()
            .find(|t| &t.file == file && t.differential.is_some())
            .cloned()
    }

    /// Step 4: Gene Ontology terms of the changed genes, then their dot plots.
    pub(crate) fn guided_run_pathways(&mut self, cx: &mut Context<Self>) {
        let Some(results) = self.guided_results() else {
            return self.guided_fail("Find changed genes first.", cx);
        };
        let Some(quick) = &self.quick else {
            return;
        };
        let taken: Vec<String> = quick.card.tables.iter().map(|t| t.name.clone()).collect();
        let enrich = match enrich_request(&quick.card, &results, &taken) {
            Ok(request) => request,
            Err(message) => return self.guided_fail(message, cx),
        };
        let load = QuickRequest::Load {
            file: results.file.clone(),
            sheet: None,
            name: results.name.clone(),
        };
        self.guided_run(
            "Finding enriched pathways…",
            vec![load, enrich],
            |this, requests, results, _, cx| {
                let result = results.last().cloned().unwrap_or_default();
                let made = this.guided_add_tables(&result, cx);
                this.guided_update(
                    |analysis| {
                        if let Some(step) = step_mut(analysis, GuidedStepId::Pathways) {
                            step.status = GuidedStatus::Done;
                            step.requests = requests;
                            step.outputs = result.tables.iter().map(|t| t.file.clone()).collect();
                            step.sentence = result.sentence.clone();
                            step.methods = result.facts["methods"].as_str().map(str::to_string);
                        }
                        outdate_after(analysis, GuidedStepId::Pathways);
                    },
                    cx,
                );
                for table in made {
                    this.guided_plot_into(GuidedStepId::Pathways, &table, QuickPlot::EnrichDot, cx);
                }
            },
            cx,
        );
    }

    /// Puts the tables a run made on the card; returns those with rows.
    fn guided_add_tables(&mut self, result: &QuickResult, cx: &mut Context<Self>) -> Vec<String> {
        let Some(quick) = self.quick_mut() else {
            return Vec::new();
        };
        let mut made = Vec::new();
        for table in &result.tables {
            merge(&mut quick.card, table);
            quick.tables.retain(|t| t.name != table.name);
            quick.tables.push(table.clone());
            if table.rows > 0 {
                made.push(table.name.clone());
            }
        }
        self.quick_save_card(cx);
        made
    }

    /// Explore's Find Enriched Pathways, from the results table shown.
    pub(crate) fn quick_enrich(&mut self, cx: &mut Context<Self>) {
        let Some(table) = self.quick_table().cloned() else {
            return;
        };
        let Some(quick) = &self.quick else {
            return;
        };
        let taken: Vec<String> = quick.card.tables.iter().map(|t| t.name.clone()).collect();
        let request = match enrich_request(&quick.card, &table, &taken) {
            Ok(request) => request,
            Err(message) => return self.guided_fail(message, cx),
        };
        self.guided_run(
            "Finding enriched pathways…",
            vec![request],
            |this, _, results, window, cx| {
                let result = results.last().cloned().unwrap_or_default();
                let made = this.guided_add_tables(&result, cx);
                if let Some(quick) = this.quick_mut() {
                    quick.sentence = result.sentence.clone();
                }
                let session = this.quick.as_ref().and_then(|q| q.loaded_in.clone());
                if let (Some(first), Some(session)) = (made.first(), session) {
                    this.quick_show(session, first.clone(), window, cx);
                    let _ = this.quick_run_plot(QuickPlot::EnrichDot, Some(first), "", None, cx);
                }
            },
            cx,
        );
    }

    /// Step 5: writes `report.qmd`, and with `render` its HTML.
    pub(crate) fn guided_report(&mut self, render: bool, cx: &mut Context<Self>) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let Some(quick) = self.quick_mut() else {
            return;
        };
        if quick.busy.is_some() {
            return;
        }
        quick.busy = Some(
            if render {
                "Making the report with Quarto…"
            } else {
                "Writing the report…"
            }
            .into(),
        );
        quick.error = None;
        let written = daemon.call::<GuidedReportWritten>(Call::GuidedReport {
            project: project.clone(),
            render,
        });
        let generation = self.generation;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let written = written.await;
            let read = match &written {
                Ok(_) => Some(
                    daemon
                        .call::<GuidedAnalysis>(Call::GuidedRead { project })
                        .await,
                ),
                Err(_) => None,
            };
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let Some(quick) = this.quick_mut() else {
                    return;
                };
                quick.busy = None;
                match written {
                    Ok(written) => quick.report = Some(written),
                    Err(err) => quick.error = Some(format!("{err:#}")),
                }
                if let Some(Ok(analysis)) = read {
                    quick.analysis = Some(analysis);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's own `test` macro would replace `#[test]`.
    use super::{open_step, outdate_after, sample_checks, step_mut};
    use sandhill_proto::{
        GuidedAnalysis, GuidedCheck, GuidedKind, GuidedOutcome, GuidedStatus, GuidedStep,
        GuidedStepId, Known, QuickCardTable, QuickFactor, QuickTableKind, QuickValues,
    };

    fn counts(values: QuickValues) -> QuickCardTable {
        let samples = ["c1", "c2", "c3", "t1", "t2", "t3"]
            .map(String::from)
            .to_vec();
        QuickCardTable {
            name: "counts".into(),
            file: "data/counts.csv".into(),
            sheet: None,
            kind: Known::found(QuickTableKind::Counts),
            gene: None,
            gene_ids: None,
            fc: None,
            padj: None,
            mean: None,
            mean_log: false,
            samples: Some(Known::found(samples)),
            values: Some(Known::found(values)),
            term: None,
            count: None,
            ratio: None,
            labels: None,
            differential: None,
            dates: 0,
            question: None,
        }
    }

    fn factor(name: &str, pairs: &[(&str, &str)]) -> QuickFactor {
        QuickFactor::from_pairs(
            name.into(),
            pairs
                .iter()
                .map(|(s, l)| (s.to_string(), l.to_string()))
                .collect(),
        )
    }

    fn groups() -> QuickFactor {
        factor(
            "condition",
            &[
                ("c1", "control"),
                ("c2", "control"),
                ("c3", "control"),
                ("t1", "treated"),
                ("t2", "treated"),
                ("t3", "treated"),
            ],
        )
    }

    fn outcomes(checks: &[GuidedCheck]) -> Vec<GuidedOutcome> {
        checks.iter().map(|c| c.outcome).collect()
    }

    #[test]
    fn two_groups_of_three_raw_counts_pass() {
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups()], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Pass]);
        assert_eq!(checks[0].text, "2 groups: control (3), treated (3).");
    }

    #[test]
    fn normalized_values_and_missing_groups_stop_the_analysis() {
        let checks = sample_checks(Some(&counts(QuickValues::Normalized)), &[groups()], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Fail]);
        assert!(checks[0].text.contains("raw counts"));
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Fail]);
    }

    #[test]
    fn a_group_left_with_one_sample_stops_and_says_which() {
        let left_out = ["t2".to_string(), "t3".to_string()];
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups()], &left_out);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Fail]);
        assert!(checks[0].text.ends_with("treated has 1."), "{checks:?}");
    }

    #[test]
    fn a_batch_the_same_as_the_groups_is_a_warning_but_a_mixed_one_is_not() {
        let same = factor(
            "batch",
            &[
                ("c1", "1"),
                ("c2", "1"),
                ("c3", "1"),
                ("t1", "2"),
                ("t2", "2"),
                ("t3", "2"),
            ],
        );
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups(), same], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Warning]);
        assert!(
            checks[0]
                .text
                .contains("batch and the groups can't be told apart")
        );
        let mixed = factor(
            "batch",
            &[
                ("c1", "1"),
                ("c2", "2"),
                ("c3", "1"),
                ("t1", "2"),
                ("t2", "1"),
                ("t3", "2"),
            ],
        );
        let checks = sample_checks(Some(&counts(QuickValues::Counts)), &[groups(), mixed], &[]);
        assert_eq!(outcomes(&checks), [GuidedOutcome::Pass]);
    }

    #[test]
    fn a_changed_step_puts_the_steps_after_it_out_of_date_and_opens_the_first_not_done() {
        let mut analysis = GuidedAnalysis {
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            name: "Treated vs control".into(),
            inputs: Vec::new(),
            steps: GuidedKind::BulkRnaseq
                .steps()
                .iter()
                .map(|id| GuidedStep {
                    status: GuidedStatus::Done,
                    ..GuidedStep::new(*id)
                })
                .collect(),
            report_file: None,
            report_sha256: None,
        };
        step_mut(&mut analysis, GuidedStepId::Pathways)
            .unwrap()
            .status = GuidedStatus::NotRun;
        outdate_after(&mut analysis, GuidedStepId::Quality);
        let statuses: Vec<GuidedStatus> = analysis.steps.iter().map(|s| s.status).collect();
        assert_eq!(
            statuses,
            [
                GuidedStatus::Done,
                GuidedStatus::Done,
                GuidedStatus::OutOfDate,
                GuidedStatus::NotRun,
                GuidedStatus::OutOfDate,
            ]
        );
        assert_eq!(open_step(&analysis, None), Some(GuidedStepId::Changed));
        assert_eq!(
            open_step(&analysis, Some(GuidedStepId::Samples)),
            Some(GuidedStepId::Samples)
        );
    }
}
