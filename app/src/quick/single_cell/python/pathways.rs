//! Pathways in Python (`docs/design/single-cell-python-plan.md`, phase 5;
//! drawn as `pathways` in `docs/design/ui/single-cell-python/
//! screens-page.html`): over-representation or GSEA on each saved Compare
//! conditions table, with gene set libraries named with their years; the
//! one-time download of the chosen library said before Run ("Download and
//! Find Pathways", then "Find Pathways" once it is in the analysis),
//! reviewed before anything is fetched; for mouse, the limitation said
//! above the choices.

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedCheck, GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId,
    QuickCard, QuickComparison, QuickRequest, ScEnrichMethod, ScGeneSetDownloadPlan,
    ScGeneSetState, ScPathwayLibraries, ScPathwayLibrary, ScPathwaySpecies,
    ScPythonPathwaysSettings,
};
use serde::Deserialize;

use super::download::{self, Download, Lens, Reviewed};
use super::view::table_button;
use crate::look;
use crate::quick::guided::view::{
    Shown, bold, column, result_table, result_tiles, row, sample_checks, step_figures, t,
};
use crate::quick::guided::{DirectionalCounts, comparison_label, finished, step, step_mut};
use crate::quick::single_cell::pathways::RERUN_COMPARE;
use crate::quick::single_cell::{ScGuide, analysis, sc_organism};
use crate::quick::view::{GUIDE_NUMBER_FIELD, field, gp, line, pill, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// Where the gene sets are kept in the analysis.
const GENESETS: &str = "results/genesets";
/// Where the terms tables go.
const DIRECTORY: &str = "results/pathways";

/// Pathways' choices as typed, per window (`Guide::sc`); text fields are
/// signals made under the window's owner.
#[derive(Clone)]
pub struct PyPathwaysForm {
    pub method: ScEnrichMethod,
    pub library: ScPathwayLibrary,
    pub term_padj: Signal<String>,
    pub min_size: Signal<String>,
    pub max_size: Signal<String>,
}

impl PyPathwaysForm {
    /// Filled with what last ran, else the background program's defaults.
    pub fn new(analysis: &GuidedAnalysis) -> Self {
        let s = recorded_settings(analysis).unwrap_or_default();
        PyPathwaysForm {
            method: s.method,
            library: s.library,
            term_padj: signal(s.term_padj.to_string()),
            min_size: signal(s.min_size.to_string()),
            max_size: signal(s.max_size.to_string()),
        }
    }

    /// The choices as typed (untracked), or `None` while one doesn't read.
    pub fn value(&self) -> Option<ScPythonPathwaysSettings> {
        parse_settings(
            self.method,
            self.library,
            &self.term_padj.get_untracked(),
            &self.min_size.get_untracked(),
            &self.max_size.get_untracked(),
        )
    }
}

/// The term cutoff above 0 and at most 1; sizes whole numbers from 1, the
/// smallest no larger than the largest.
pub fn parse_settings(
    method: ScEnrichMethod,
    library: ScPathwayLibrary,
    term_padj: &str,
    min_size: &str,
    max_size: &str,
) -> Option<ScPythonPathwaysSettings> {
    let term_padj = term_padj
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0 && *n <= 1.0)?;
    let min_size = min_size.trim().parse::<u32>().ok().filter(|n| *n > 0)?;
    let max_size = max_size
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n >= min_size)?;
    Some(ScPythonPathwaysSettings {
        library,
        method,
        term_padj,
        min_size,
        max_size,
    })
}

/// The choices Pathways last ran with.
pub fn recorded_settings(analysis: &GuidedAnalysis) -> Option<ScPythonPathwaysSettings> {
    match step(analysis, GuidedStepId::Pathways)?.requests.last()? {
        QuickRequest::ScPathwaysPython { settings, .. } => Some(*settings),
        _ => None,
    }
}

/// The organism Pathways uses: the one the gene names show, else the one
/// recorded for the analysis; human and mouse only (R's words otherwise).
pub fn organism(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
) -> Result<ScPathwaySpecies, &'static str> {
    match sc_organism(step(analysis, GuidedStepId::Samples), card) {
        Some("human") => Ok(ScPathwaySpecies::Human),
        Some("mouse") => Ok(ScPathwaySpecies::Mouse),
        _ => Err(
            "Pathways need human or mouse genes for now. The organism could not be told from the gene names in Your samples.",
        ),
    }
}

/// What Pathways reads: the saved Python comparison with at least one cell
/// type compared, and its organism; else why it can't run (R's words).
pub fn source(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
) -> Result<(ScPathwaySpecies, bool), &'static str> {
    let compare = step(analysis, GuidedStepId::Compare)
        .filter(|s| finished(s.status))
        .ok_or("Compare conditions first.")?;
    if !matches!(
        compare.requests.last(),
        Some(QuickRequest::ScComparePython { .. })
    ) {
        return Err(RERUN_COMPARE);
    }
    let organism = organism(analysis, card)?;
    let comparisons: Vec<&serde_json::Value> = compare.facts["cell_types"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["compared"].as_bool() == Some(true))
        .flat_map(|row| row["comparisons"].as_array().into_iter().flatten())
        .collect();
    if comparisons.is_empty() {
        return Err("No cell types could be compared, so there are no pathways to look for.");
    }
    let changed = comparisons.iter().any(|c| {
        c["up"].as_u64().unwrap_or_default() > 0 || c["down"].as_u64().unwrap_or_default() > 0
    });
    Ok((organism, changed))
}

/// Why Find Pathways can't run, if it can't.
pub fn problem(s: &Shown) -> Option<&'static str> {
    let (_, changed) = match source(&s.analysis, &s.q.card) {
        Ok(found) => found,
        Err(reason) => return Some(reason),
    };
    let form = s.sc.py_pathways.as_ref()?;
    if !changed && form.method == ScEnrichMethod::Ora {
        return Some(
            "No comparison found changed genes for over-representation. GSEA can use all tested genes.",
        );
    }
    form.value().is_none().then_some(
        "Choose an adjusted p above 0 and at most 1, and whole gene set sizes from 1 with the smallest no larger than the largest.",
    )
}

/// The chosen library as the background program has it, from its list.
pub fn chosen(sc: &ScGuide) -> Option<&ScGeneSetDownloadPlan> {
    let library = sc.py_pathways.as_ref()?.library;
    match &sc.libraries {
        Some(Ok(list)) => list.libraries.iter().find(|l| l.info.library == library),
        _ => None,
    }
}

/// The chosen library must be downloaded before Pathways runs.
pub fn needs_download(sc: &ScGuide) -> bool {
    chosen(sc).is_some_and(|plan| !plan.ready())
}

/// A source's name as the line says it.
fn source_name(name: &str) -> &str {
    match name {
        "Stanford Digital Repository" => "Stanford's data repository",
        other => other,
    }
}

/// The line before the chosen library is in the analysis (drawn, with its
/// real size): what downloading it once means; a damaged copy says so in
/// the background program's words.
pub fn download_line(plan: &ScGeneSetDownloadPlan) -> Option<String> {
    match plan.state {
        ScGeneSetState::Ready => None,
        ScGeneSetState::Missing => {
            let mut size = format!("about {}", download::decimal_size(plan.info.bytes));
            // KEGG's label already says "from Enrichr".
            if let Some(first) = plan
                .info
                .sources
                .first()
                .filter(|s| !plan.info.label.ends_with(&format!("from {}", s.name)))
            {
                size.push_str(&format!(", from {}", source_name(&first.name)));
            }
            Some(format!(
                "{} isn't in this analysis yet. Running downloads it once ({size}) into {GENESETS}/, so the report can run again offline.",
                plan.info.label
            ))
        }
        ScGeneSetState::Invalid => Some(plan.reason.clone()),
    }
}

/// The review of a library's download (new wording, for Juanjose to
/// approve): what and where, why, size and free space, where it comes
/// from (the first source, then the others in order).
pub fn download_review(plan: &ScGeneSetDownloadPlan, project: Option<&str>) -> Vec<String> {
    let names: Vec<&str> = plan.info.sources.iter().map(|s| s.name.as_str()).collect();
    let from = match names.as_slice() {
        [] => None,
        [one] => Some(format!("From {one}.")),
        [first, rest @ ..] => Some(format!(
            "From {first}, or {} if it can't be reached.",
            crate::quick::guided::listed(&rest.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        )),
    };
    let mut lines = vec![
        format!(
            "Download {} into {}.",
            plan.info.label,
            download::folder(&plan.file, project, GENESETS)
        ),
        plan.reason.clone(),
        download::size_line(plan.info.bytes, plan.free_mb),
    ];
    lines.extend(from);
    lines
}

fn gene_sets(sc: &mut ScGuide) -> &mut Download<ScGeneSetDownloadPlan> {
    &mut sc.gene_sets
}

const GENE_SETS: Lens<ScGeneSetDownloadPlan> = gene_sets;

/// One comparison's terms (`facts.pathways[]`).
#[derive(Clone, Debug, Deserialize)]
pub struct PathwayResult {
    pub cell_type: String,
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub up: u64,
    pub down: u64,
    #[serde(default)]
    pub tables: Vec<TermTable>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TermTable {
    pub direction: String,
    pub table: String,
    pub file: String,
}

pub fn results(step: &GuidedStep) -> Vec<PathwayResult> {
    Vec::deserialize(&step.facts["pathways"]).unwrap_or_default()
}

/// A terms table's name on the page (the handoff's).
pub fn table_label(direction: &str) -> &'static str {
    match direction {
        "up" => "Higher terms",
        "down" => "Lower terms",
        _ => "Gene set enrichment",
    }
}

/// What the method does, under its pills (ORA as drawn, GSEA as in R).
pub fn method_line(method: ScEnrichMethod) -> &'static str {
    match method {
        ScEnrichMethod::Ora => {
            "Looks for gene sets among the changed genes, higher and lower apart, with the genes tested as the background."
        }
        ScEnrichMethod::Gsea => {
            "Ranks all tested genes to find sets nearer the higher or lower end."
        }
    }
}

impl Workbench {
    /// Reads the libraries Pathways can use for the analysis's organism and
    /// whether each is in the analysis (nothing is downloaded).
    pub fn py_list_libraries(&self) {
        if let Some(listed) = self.py_libraries() {
            self.task(listed);
        }
    }

    /// The libraries' reading when a Python analysis hasn't listed them
    /// yet, for a request that runs Pathways as Compare conditions ends.
    pub(crate) fn py_libraries_unlisted(&self) -> Option<impl Future<Output = ()> + use<>> {
        (self.guide_is_python() && self.guide.sc.with_untracked(|sc| sc.libraries.is_none()))
            .then(|| self.py_libraries())
            .flatten()
    }

    fn py_libraries(&self) -> Option<impl Future<Output = ()> + use<>> {
        let (daemon, project) = (self.daemon()?, self.project_path()?);
        let Some(Ok(organism)) = self
            .with_quick_untracked(|q| analysis(q).map(|a| organism(a, &q.card)))
            .flatten()
        else {
            return None;
        };
        let wb = self.clone();
        Some(async move {
            let asked = daemon.call::<ScPathwayLibraries>(Call::PathwayLibraries {
                project: project.clone(),
                organism,
            });
            let listed = asked.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            wb.guide.sc.update(|sc| {
                sc.libraries = Some(listed);
                // A download that worked is done with once the chosen
                // library reads ready.
                if chosen(sc).is_some_and(Reviewed::ready)
                    && sc
                        .gene_sets
                        .job
                        .as_ref()
                        .is_some_and(|j| j.finished == Some(true))
                {
                    sc.gene_sets.job = None;
                }
            });
        })
    }

    /// A Pathways choice changed: a finished Pathways whose choices now
    /// differ from the ones it ran with is out of date.
    pub fn py_pathways_changed(&self) {
        let typed = self
            .guide
            .sc
            .with_untracked(|sc| sc.py_pathways.as_ref().and_then(PyPathwaysForm::value));
        let outdated = self
            .with_quick_untracked(|q| {
                let a = analysis(q)?;
                Some(
                    step(a, GuidedStepId::Pathways).is_some_and(|s| finished(s.status))
                        && typed != recorded_settings(a),
                )
            })
            .flatten()
            .unwrap_or(false);
        if outdated {
            self.guided_update(|a| {
                if let Some(s) = step_mut(a, GuidedStepId::Pathways).filter(|s| finished(s.status))
                {
                    s.status = GuidedStatus::OutOfDate;
                }
            });
        }
    }

    pub fn py_change_pathways(&self, change: impl FnOnce(&mut PyPathwaysForm)) {
        self.guide.sc.update(|sc| {
            if let Some(form) = sc.py_pathways.as_mut() {
                change(form);
            }
            sc.gene_sets.reviewing = false;
        });
        self.py_pathways_changed();
    }

    /// The footer's Run: Find Pathways once the chosen library is in the
    /// analysis; before that, Download and Find Pathways opens the
    /// download's review, and Pathways runs once it is downloaded.
    pub fn py_pathways_go(&self) {
        let download = self.guide.sc.with_untracked(needs_download);
        if download {
            self.py_review_gene_sets();
        } else {
            self.py_run_pathways();
        }
    }

    /// The download's review, read afresh (its free space too).
    pub fn py_review_gene_sets(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(library) = self
            .guide
            .sc
            .with_untracked(|sc| sc.py_pathways.as_ref().map(|f| f.library))
        else {
            return;
        };
        let asked = daemon.call::<ScGeneSetDownloadPlan>(Call::PlanPathwayDownload {
            project: project.clone(),
            library,
        });
        self.guide.sc.update(|sc| {
            sc.gene_sets.error = None;
            sc.gene_sets.job = None;
        });
        let wb = self.clone();
        self.task(async move {
            let plan = asked.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let ready = plan.as_ref().is_ok_and(Reviewed::ready);
            wb.guide.sc.update(|sc| {
                sc.gene_sets.reviewing = !ready;
                sc.gene_sets.plan = Some(plan);
            });
            // Already there (a copy put in place since): list it again.
            if ready {
                wb.py_list_libraries();
            }
        });
    }

    pub fn py_cancel_gene_sets(&self) {
        self.guide.sc.update(|sc| sc.gene_sets.reviewing = false);
    }

    /// Download and Find Pathways, in the review: the background program
    /// fetches the library and checks its size and SHA-256; Pathways runs
    /// once it is there.
    pub fn py_download_gene_sets(&self) {
        let Some(project) = self.project_path() else {
            return;
        };
        let library = self.guide.sc.with_untracked(|sc| {
            let plan = match &sc.gene_sets.plan {
                Some(Ok(plan))
                    if sc.gene_sets.reviewing && !plan.ready() && plan.refused.is_none() =>
                {
                    plan
                }
                _ => return None,
            };
            Some((plan.info.library, plan.info.label.clone()))
        });
        let Some((library, label)) = library else {
            return;
        };
        self.py_start_download(
            GENE_SETS,
            Call::RunPathwayDownload { project, library },
            format!("Getting {label}"),
            |wb| {
                wb.py_list_libraries();
                wb.py_run_pathways();
            },
        );
    }

    /// Find Pathways: OmicVerse's over-representation or GSEA on each saved
    /// comparison, reading the library offline.
    pub fn py_run_pathways(&self) {
        if self.py_blocked(GuidedStepId::Pathways) {
            return;
        }
        let Some(settings) = self
            .guide
            .sc
            .with_untracked(|sc| sc.py_pathways.as_ref().and_then(PyPathwaysForm::value))
        else {
            return;
        };
        let organism = self.with_quick_untracked(|q| {
            let a = analysis(q).ok_or("")?;
            source(a, &q.card).map(|(organism, _)| organism)
        });
        match organism {
            Some(Ok(organism)) => self.sc_run_step(
                GuidedStepId::Pathways,
                "Finding pathways…",
                QuickRequest::ScPathwaysPython {
                    organism,
                    settings,
                    directory: DIRECTORY.into(),
                },
            ),
            Some(Err("")) | None => {}
            Some(Err(reason)) => self.quick_fail(reason),
        }
    }
}

// ---- Drawing -------------------------------------------------------------------

/// The open Pathways step: why it can't run yet, else the mouse note, the
/// choices, the download line, its review and the download.
pub fn pathways_body(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let wb = &s.wb;
    let mut body = column();
    let organism = match source(&s.analysis, &s.q.card) {
        Ok((organism, _)) => organism,
        Err(reason) => {
            body = body.child(line(reason, p.muted).max_w(|| px(look::reading_measure())));
            if reason == RERUN_COMPARE {
                let open = wb.clone();
                body = body.child(row().child(small_button(
                    "Open Compare Conditions",
                    Kind::Plain,
                    !busy,
                    move || open.guided_open(GuidedStepId::Compare),
                )));
            }
            return body;
        }
    };
    let Some(form) = s.sc.py_pathways.clone() else {
        return body;
    };
    let ran = finished(step.status);
    let list = match &s.sc.libraries {
        Some(Ok(list)) => Some(list.clone()),
        Some(Err(error)) => {
            body = body.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
            None
        }
        None => None,
    };
    // Mouse: the limitation, above the choices.
    if organism == ScPathwaySpecies::Mouse
        && let Some(note) = list.as_ref().and_then(|l| l.mouse_note.clone())
    {
        body = body.child(
            view()
                .max_w(|| px(look::reading_measure()))
                .child(sample_checks(&[GuidedCheck {
                    outcome: GuidedOutcome::Warning,
                    text: note,
                }])),
        );
    }
    if !ran || s.q.guide_choices == Some(GuidedStepId::Pathways) {
        body = body.child(choices(wb, &form, list.as_ref(), busy));
    }
    body.child(download_rows(s))
}

fn choices(
    wb: &Workbench,
    form: &PyPathwaysForm,
    list: Option<&ScPathwayLibraries>,
    busy: bool,
) -> View {
    let p = gp();
    let mut methods = row().gap(px(look::GAP_4));
    for (method, label, id) in [
        (ScEnrichMethod::Ora, "Over-representation", "py-method-ora"),
        (ScEnrichMethod::Gsea, "GSEA", "py-method-gsea"),
    ] {
        let pick = wb.clone();
        methods = methods.child(
            pill(label, form.method == method, move || {
                if !busy {
                    pick.py_change_pathways(|f| f.method = method)
                }
            })
            .test_id(id),
        );
    }
    let mut libraries = row().gap(px(look::GAP_4)).flex_wrap();
    for plan in list.map(|l| l.libraries.as_slice()).unwrap_or_default() {
        let (pick, library) = (wb.clone(), plan.info.library);
        let id = serde_json::to_value(library)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        libraries = libraries.child(
            pill(&plan.info.label, form.library == library, move || {
                if !busy {
                    pick.py_change_pathways(|f| f.library = library)
                }
            })
            .test_id(&format!("py-library-{id}")),
        );
    }
    let number = |label: &'static str, value: Signal<String>, id: &str| {
        let changed = wb.clone();
        let input = field(value, "")
            .w(px(GUIDE_NUMBER_FIELD))
            .flex_shrink_0()
            .test_id(id)
            .on_change(move |text: &str| {
                value.set(text.to_string());
                changed.py_pathways_changed();
            });
        row().child(t(label)).child(if busy {
            view().opacity(0.5).disabled(true).child(input)
        } else {
            view().child(input)
        })
    };
    column()
        .child(bold("Method"))
        .child(methods)
        .child(line(method_line(form.method), p.muted).max_w(|| px(look::reading_measure())))
        .child(bold("Gene sets"))
        .child(libraries)
        .child(
            row()
                .flex_wrap()
                .child(number(
                    "Term adjusted p below",
                    form.term_padj,
                    "py-term-padj",
                ))
                .child(number("Smallest gene set", form.min_size, "py-min-size"))
                .child(number("Largest gene set", form.max_size, "py-max-size")),
        )
}

/// The chosen library while it isn't in the analysis: the line said before
/// Run, the review once asked, the download while it runs.
fn download_rows(s: &Shown) -> View {
    let p = gp();
    let d = &s.sc.gene_sets;
    let wb = &s.wb;
    let mut v = column();
    if let Some(words) = chosen(&s.sc)
        .and_then(download_line)
        .filter(|_| !d.running())
    {
        v = v.child(
            row()
                .gap(px(look::GAP_6))
                .child(crate::icons::icon(
                    "doc.download",
                    look::icon_small,
                    p.muted,
                ))
                .child(t(words).max_w(|| px(look::reading_measure())))
                .test_id("py-genesets-line"),
        );
    }
    if d.reviewing
        && let Some(Ok(plan)) = &d.plan
        && !plan.ready()
    {
        let project = wb.project_path();
        let lines = download_review(plan, project.as_deref())
            .into_iter()
            .enumerate()
            .map(|(ix, l)| {
                if ix == 0 {
                    download::what_line(l)
                } else {
                    download::quiet(l)
                }
            })
            .collect();
        let (cancel, run) = (wb.clone(), wb.clone());
        v = v.child(download::review_box(
            lines,
            plan.refused(),
            "Download and Find Pathways",
            "py-genesets-review",
            move || cancel.py_cancel_gene_sets(),
            move || run.py_download_gene_sets(),
        ));
    } else if let Some(Err(error)) = &d.plan {
        v = v.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
    }
    v.children(download::job_rows(wb, d, GENE_SETS))
}

/// What Pathways found: what it says, the figures, and each comparison's
/// terms with their tables.
pub fn pathways_results(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let found = results(step);
    let had_plots = found.iter().any(|r| !r.tables.is_empty());
    let mut v = view()
        .gap(px(look::GAP_8))
        .min_w(px(0.0))
        .children(
            step.sentence
                .clone()
                .map(|text| view().child(t(text).max_w(|| px(look::reading_measure())))),
        )
        .children(step_figures(s, step, had_plots));
    for r in found {
        let mut group = view()
            .gap(px(look::GAP_4))
            .child(bold(r.cell_type.clone()))
            .child(line(comparison_label(&r.pair), p.muted))
            .child(result_tiles(
                DirectionalCounts::pair(r.up, r.down),
                "Term hits",
            ));
        for table in &r.tables {
            group = group.child(result_table(
                table_label(&table.direction),
                table_button(&s.wb, &table.table, &table.file, busy),
            ));
        }
        v = v.child(group);
    }
    v
}

#[cfg(test)]
mod tests;
