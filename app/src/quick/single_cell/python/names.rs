//! Name the clusters in Python (`docs/design/single-cell-python-plan.md`,
//! phase 3; drawn as `names` in `docs/design/ui/single-cell-python/
//! screens-page.html`, both suggestions shown, Juanjose's Q179): each
//! cluster's name field, with SCSA's suggestion and the AI helper's side
//! by side, each marked with where it comes from and used only on a click;
//! SCSA's marker database fetched once after its review, then read
//! offline; Save Names.

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedCheck, GuidedOutcome, GuidedStep, GuidedStepId, QuickRequest, SC_CLUSTER_NAMES,
    SC_PYTHON_CLUSTERED, SC_PYTHON_NAMED, SCSA_DATABASE, ScClusterName, ScsaDatabaseState,
    ScsaDownloadPlan,
};
use serde::Deserialize;

use super::download::{self, Download, Lens, Reviewed};
use super::view::table_button;
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::view::{
    Shown, column, result_table, row, sample_checks, step_figures, t,
};
use crate::quick::single_cell::{NameField, ScGuide, analysis, cluster_names, clusters};
use crate::quick::view::{GUIDE_FORM_FIELD, field, gp, line, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// SCSA's suggestion for a cluster (`facts.suggestions[]` of
/// `ScSuggestScsa`), kept until Use.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ScsaSuggestion {
    pub cluster: String,
    pub name: String,
    /// SCSA's Z-score.
    pub score: f64,
    #[serde(default)]
    pub markers: Vec<String>,
}

/// The suggestions in an SCSA run's facts.
pub fn scsa_suggestions(facts: &serde_json::Value) -> Vec<ScsaSuggestion> {
    Vec::deserialize(&facts["suggestions"]).unwrap_or_default()
}

/// "SCSA suggests Monocyte (score 14.14), from LYZ, S100A9".
pub fn scsa_line(s: &ScsaSuggestion) -> String {
    let mut text = format!("SCSA suggests {} (score {:.2})", s.name, s.score);
    if !s.markers.is_empty() {
        text.push_str(&format!(", from {}", s.markers.join(", ")));
    }
    text
}

/// "AI suggests CD4 T naive, from CCR7, LEF1" (as R says it).
pub fn ai_line(s: &ScClusterName) -> String {
    format!("AI suggests {}, from {}", s.name, s.markers.join(", "))
}

/// The line before SCSA's database is in the analysis (drawn), with its
/// real size; a damaged copy says so in the background program's words.
pub fn database_line(plan: &ScsaDownloadPlan) -> Option<String> {
    match plan.state {
        ScsaDatabaseState::Ready => None,
        ScsaDatabaseState::Missing => Some(format!(
            "SCSA needs its marker database once: about {}, kept in {} so it works offline afterwards.",
            download::decimal_size(plan.bytes),
            parent(SCSA_DATABASE)
        )),
        ScsaDatabaseState::Invalid => Some(plan.reason.clone()),
    }
}

fn parent(file: &str) -> &str {
    file.rsplit_once('/').map_or(file, |(folder, _)| folder)
}

/// The review of SCSA's database (new wording, for Juanjose to approve):
/// what and where, why, the size and free space, the source.
pub fn database_review(plan: &ScsaDownloadPlan, project: Option<&str>) -> Vec<String> {
    vec![
        format!(
            "Download the {} into {}.",
            plan.what,
            download::folder(&plan.file, project, parent(SCSA_DATABASE))
        ),
        plan.reason.clone(),
        download::size_line(plan.bytes, plan.free_mb),
        format!("From {}", plan.source),
    ]
}

/// What follows reading the database's plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    Nothing,
    /// Suggest the names once the database is in the analysis.
    Suggest,
}

fn database(sc: &mut ScGuide) -> &mut Download<ScsaDownloadPlan> {
    &mut sc.database
}

const DATABASE: Lens<ScsaDownloadPlan> = database;

impl Workbench {
    /// Reads where SCSA's database stands (the plan downloads nothing).
    pub fn py_check_database(&self) {
        self.py_read_database(Then::Nothing);
    }

    /// Reads the database's plan, then does what the press that asked
    /// wanted: suggest once the file is there.
    fn py_read_database(&self, then: Then) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let asked = daemon.call::<ScsaDownloadPlan>(Call::PlanScsaDownload {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let plan = asked.await.map_err(|err| format!("{err:#}"));
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            let ready = plan.as_ref().is_ok_and(Reviewed::ready);
            wb.guide.sc.update(|sc| {
                // A download that ran is done with once the file is there.
                if ready {
                    sc.database.job = None;
                    sc.database.reviewing = false;
                }
                sc.database.plan = Some(plan);
            });
            if ready && then != Then::Nothing {
                wb.py_suggest_scsa();
            }
        });
    }

    pub fn py_cancel_database(&self) {
        self.guide.sc.update(|sc| sc.database.reviewing = false);
    }

    /// Download, in the review: the background program fetches the file and
    /// checks its size and SHA-256; then SCSA suggests the names, as the
    /// press that opened the review asked.
    pub fn py_download_database(&self) {
        let Some(project) = self.project_path() else {
            return;
        };
        let runnable = self.guide.sc.with_untracked(|sc| {
            sc.database.reviewing
                && matches!(&sc.database.plan, Some(Ok(plan)) if !plan.ready() && plan.refused.is_none())
        });
        if !runnable {
            return;
        }
        self.py_start_download(
            DATABASE,
            Call::RunScsaDownload { project },
            "Getting the SCSA database".into(),
            |wb| wb.py_read_database(Then::Suggest),
        );
    }

    /// Suggest Names with SCSA: SCSA matches each cluster's saved markers
    /// against the local database. Nothing is named and the step's record
    /// is left alone; each suggestion waits for Use. Before the database is
    /// in the analysis, the press opens its download's review, and the
    /// names are suggested once it is downloaded (Juanjose, 2026-11-27, as
    /// Download and Find Pathways).
    pub fn py_suggest_scsa(&self) {
        let (ready, running) = self
            .guide
            .sc
            .with_untracked(|sc| (sc.database.ready(), sc.database.running()));
        if running {
            return;
        }
        if !ready {
            self.guide.sc.update(|sc| {
                sc.database.reviewing = true;
                sc.database.error = None;
            });
            // Read afresh (the free space too); a copy already there
            // suggests at once.
            self.py_read_database(Then::Suggest);
            return;
        }
        if self.py_blocked(GuidedStepId::Names) {
            return;
        }
        self.guided_run(
            None,
            "Checking the local SCSA database…",
            vec![QuickRequest::ScSuggestScsa {
                input: SC_PYTHON_CLUSTERED.into(),
                species: None,
            }],
            async |wb, _, mut results| {
                let Some(result) = results.pop() else {
                    return;
                };
                let suggestions = scsa_suggestions(&result.facts);
                let checks: Vec<GuidedCheck> =
                    Vec::deserialize(&result.facts["checks"]).unwrap_or_default();
                wb.guide.sc.update(|sc| {
                    sc.scsa = suggestions
                        .into_iter()
                        .map(|s| (s.cluster.clone(), s))
                        .collect();
                    sc.scsa_checks = checks
                        .into_iter()
                        .filter(|c| c.outcome != GuidedOutcome::Pass)
                        .collect();
                });
            },
        );
    }

    /// Use, beside SCSA's suggestion: its name in the field, with the
    /// markers behind it.
    pub fn py_use_scsa(&self, cluster: &str) {
        self.guide.sc.update(|sc| {
            if let Some(suggestion) = sc.scsa.remove(cluster)
                && let Some(field) = sc.names.get_mut(cluster)
            {
                field.input.set(suggestion.name.clone());
                field.evidence = Some(ScClusterName {
                    cluster: suggestion.cluster,
                    name: suggestion.name,
                    markers: suggestion.markers,
                });
            }
        });
    }

    /// Save Names: every cluster's name as typed (blank saves "Unknown").
    pub fn py_run_names(&self) {
        if self.py_blocked(GuidedStepId::Names) {
            return;
        }
        let Some(clusters) = self
            .with_quick_untracked(|q| analysis(q).map(clusters))
            .flatten()
            .filter(|c| !c.is_empty())
        else {
            return;
        };
        let sc = self.guide.sc.get_untracked();
        let names = cluster_names(&clusters, |id| {
            sc.names.get(id).map(NameField::value).unwrap_or_default()
        });
        self.sc_run_step(
            GuidedStepId::Names,
            "Saving cluster names…",
            QuickRequest::ScNamesPython {
                input: SC_PYTHON_CLUSTERED.into(),
                names,
                output: SC_PYTHON_NAMED.into(),
            },
        );
    }
}

// ---- Drawing -------------------------------------------------------------------

/// Where a suggestion comes from: SCSA or AI, a small quiet mark before it.
fn source_mark(source: &'static str) -> View {
    let p = gp();
    view()
        .flex_none()
        .px(px(look::GAP_4))
        .rounded(px(look::CODE_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .child(
            text(source)
                .text_size(move || px(look::badge()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        )
}

fn suggestion_row(
    source: &'static str,
    words: String,
    id: String,
    act: impl Fn() + 'static,
    busy: bool,
) -> View {
    let p = gp();
    row()
        .gap(px(look::GAP_6))
        .child(source_mark(source))
        .child(line(words, p.muted).max_w(px(480.0)))
        .child(small_button("Use", Kind::Plain, !busy, act).test_id(&id))
}

/// The names to choose (before Save Names, or under Change…): SCSA's
/// database line, each cluster with its field and the waiting suggestions
/// (SCSA's first), the two Suggest buttons, and under them the database's
/// review and download when Suggest Names with SCSA asked for it.
pub fn names_form(s: &Shown, busy: bool) -> View {
    let wb = &s.wb;
    let mut body = column().child(database_line_row(s));
    let clusters = clusters(&s.analysis);
    for c in &clusters {
        let Some(name) = s.sc.names.get(&c.cluster) else {
            continue;
        };
        let markers = if c.genes.is_empty() {
            "No top markers".into()
        } else {
            c.genes.join(", ")
        };
        let input = field(name.input, "Unknown")
            .w(px(GUIDE_FORM_FIELD))
            .test_id(&format!("sc-name-{}", c.cluster));
        let mut r = view()
            .gap(px(look::GAP_4))
            .child(t(format!(
                "Cluster {} · {} cells · {markers}",
                c.cluster,
                count(c.cells)
            )))
            .child(if busy {
                view().opacity(0.5).disabled(true).child(input)
            } else {
                view().child(input)
            });
        if let Some(suggestion) = s.sc.scsa.get(&c.cluster) {
            let (wb, cluster) = (wb.clone(), c.cluster.clone());
            r = r.child(suggestion_row(
                "SCSA",
                scsa_line(suggestion),
                format!("py-use-scsa-{}", c.cluster),
                move || wb.py_use_scsa(&cluster),
                busy,
            ));
        }
        if let Some(suggestion) = s.sc.suggestions.get(&c.cluster) {
            let (wb, cluster) = (wb.clone(), c.cluster.clone());
            r = r.child(suggestion_row(
                "AI",
                ai_line(suggestion),
                format!("py-use-ai-{}", c.cluster),
                move || wb.sc_use_suggestion(&cluster),
                busy,
            ));
        }
        body = body.child(r);
    }
    // On before the database is there too: the press opens its review.
    let downloading = s.sc.database.running();
    let scsa = wb.clone();
    let mut buttons = row().child(
        small_button(
            "Suggest Names with SCSA",
            Kind::Plain,
            !busy && !downloading && !clusters.is_empty(),
            move || scsa.py_suggest_scsa(),
        )
        .test_id("py-suggest-scsa"),
    );
    if s.q.ai_ready {
        let ask = wb.clone();
        buttons = buttons.child(
            small_button(
                "Suggest Names with AI",
                Kind::Plain,
                !busy && !clusters.is_empty(),
                move || ask.sc_ask_for_names(),
            )
            .test_id("py-suggest-ai"),
        );
    }
    body = body.child(buttons).child(database_review_rows(s));
    if !s.sc.scsa_checks.is_empty() {
        body = body.child(sample_checks(&s.sc.scsa_checks));
    }
    body
}

/// SCSA's database while it isn't in the analysis: the line said before
/// it is fetched (drawn), with its real size.
fn database_line_row(s: &Shown) -> View {
    let p = gp();
    let d = &s.sc.database;
    let mut v = column();
    match &d.plan {
        Some(Ok(plan)) => {
            if let Some(words) = database_line(plan).filter(|_| !d.running()) {
                v = v.child(
                    row()
                        .gap(px(look::GAP_6))
                        .child(crate::icons::icon(
                            "doc.download",
                            look::icon_small,
                            p.muted,
                        ))
                        .child(t(words).max_w(|| px(look::reading_measure())))
                        .test_id("py-database-line"),
                );
            }
        }
        Some(Err(error)) => {
            v = v.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
        }
        None => {}
    }
    v
}

/// Where Suggest Names with SCSA was pressed before the database is in the
/// analysis: its download's review, then the download while it runs.
fn database_review_rows(s: &Shown) -> View {
    let d = &s.sc.database;
    let wb = &s.wb;
    let mut v = column();
    if d.reviewing
        && let Some(Ok(plan)) = &d.plan
        && !plan.ready()
    {
        let project = wb.project_path();
        let lines = database_review(plan, project.as_deref())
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
            "Download",
            "py-database-review",
            move || cancel.py_cancel_database(),
            move || run.py_download_database(),
        ));
    }
    v.children(download::job_rows(wb, d, DATABASE))
}

/// What Save Names saved: what it says, the map by name, the table.
pub fn names_results(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let mut v = view()
        .gap(px(look::GAP_8))
        .min_w(px(0.0))
        .children(
            step.sentence
                .clone()
                .map(|text| view().child(t(text).max_w(|| px(look::reading_measure())))),
        )
        .children(step_figures(s, step, true));
    if step.outputs.iter().any(|f| f == SC_CLUSTER_NAMES) {
        v = v.child(result_table(
            "Cluster names",
            table_button(&s.wb, "sc_cluster_names", SC_CLUSTER_NAMES, busy),
        ));
    }
    v
}

#[cfg(test)]
mod tests;
