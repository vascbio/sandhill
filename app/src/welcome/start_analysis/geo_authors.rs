//! The authors' own count files: choose, preview, and match their columns
//! to GEO's samples, with guesses to confirm and a signed-in AI helper's
//! suggestions to accept, one row at a time or all together
//! (`app/src/welcome/start_screen/start_analysis/geo_authors.rs`;
//! `docs/design/geo-author-counts-plan.md`).

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    AgentAccount, AgentInfo, Call, GeoAuthorChoice, GeoAuthorColumn, GeoAuthorFile, GeoAuthorMatch,
    GeoAuthorPreview, GeoAuthorVerdict, GeoCountSource, GeoMatchMethod, GeoSample,
};

use super::super::super::Welcome;
use super::super::super::widgets::{self, Kind, wp};
use super::view::{
    back_button, choice_item, detail, heading, menu_button, open_page_button, progress, row,
    small_button,
};
use super::{
    CANCELLED_ERROR, GeoData, GeoMenu, Job, JobKind, SampleSource, Stage, VISIBLE_SAMPLE_ROWS,
    count, geo_error, next_task, poll_job, set_stage,
};
use crate::daemon::Daemon;
use crate::look;

/// The device keeps the read file under the preview's task. It is
/// discarded when the preview is let go, unless an analysis used it.
pub(super) struct PreviewToken {
    id: String,
    daemon: Rc<Daemon>,
    consumed: Cell<bool>,
}

impl PreviewToken {
    pub(super) fn consumed(&self) {
        self.consumed.set(true);
    }
}

impl Drop for PreviewToken {
    fn drop(&mut self) {
        if !self.consumed.get() {
            self.daemon.fire(Call::CancelGeo {
                task: self.id.clone(),
            });
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Selection {
    #[default]
    Unmatched,
    Omitted,
    Confirmed {
        sample: usize,
        method: GeoMatchMethod,
    },
}

impl Selection {
    fn sample(self) -> Option<usize> {
        match self {
            Self::Confirmed { sample, .. } => Some(sample),
            _ => None,
        }
    }
}

#[derive(Default)]
struct MatchRow {
    selection: Selection,
    guess: Option<usize>,
    ai: Option<usize>,
}

/// Each count column's sample: matches that need no question are
/// confirmed; guesses and AI suggestions wait for a click.
struct Matching {
    rows: Vec<MatchRow>,
    owners: HashMap<usize, usize>,
    needs_review: bool,
}

impl Matching {
    fn new(columns: &[GeoAuthorColumn], samples: &[GeoSample]) -> Self {
        let indices = sample_indices(samples);
        let proposal = |column: &GeoAuthorColumn| {
            let index = *indices.get(column.gsm.as_deref()?)?;
            Some((index, column.method?))
        };
        let mut claims = HashMap::<usize, usize>::new();
        for (sample, method) in columns.iter().filter_map(proposal) {
            if method.automatic() {
                *claims.entry(sample).or_default() += 1;
            }
        }
        let mut owners = HashMap::new();
        let rows: Vec<_> = columns
            .iter()
            .enumerate()
            .map(|(column, info)| match proposal(info) {
                Some((sample, method)) if method.automatic() && claims[&sample] == 1 => {
                    owners.insert(sample, column);
                    MatchRow {
                        selection: Selection::Confirmed { sample, method },
                        ..MatchRow::default()
                    }
                }
                Some((sample, GeoMatchMethod::Guess)) => MatchRow {
                    guess: Some(sample),
                    ..MatchRow::default()
                },
                _ => MatchRow::default(),
            })
            .collect();
        Self {
            needs_review: owners.len() != rows.len(),
            rows,
            owners,
        }
    }

    fn available(&self, column: usize, sample: usize) -> bool {
        self.owners
            .get(&sample)
            .is_none_or(|&owner| owner == column)
    }

    fn select(&mut self, column: usize, selection: Selection) -> bool {
        if column >= self.rows.len()
            || selection
                .sample()
                .is_some_and(|sample| !self.available(column, sample))
        {
            return false;
        }
        let row = &mut self.rows[column];
        if let Some(previous) = row.selection.sample() {
            self.owners.remove(&previous);
        }
        if let Some(sample) = selection.sample() {
            self.owners.insert(sample, column);
        }
        row.selection = selection;
        row.ai = None;
        true
    }

    fn confirmed(&self) -> impl Iterator<Item = (usize, usize, GeoMatchMethod)> + '_ {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(column, row)| match row.selection {
                Selection::Confirmed { sample, method } => Some((column, sample, method)),
                _ => None,
            })
    }

    /// Guesses or AI suggestions that can be confirmed together: the column
    /// is still unmatched, its sample still free, and no other column
    /// proposes the same sample (those stay for the user to settle).
    fn proposals(&self, method: GeoMatchMethod) -> Vec<(usize, usize)> {
        let open: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.selection == Selection::Unmatched)
            .filter_map(|(column, row)| match method {
                GeoMatchMethod::Guess => Some((column, row.guess?)),
                GeoMatchMethod::Ai => Some((column, row.ai?)),
                _ => None,
            })
            .filter(|&(column, sample)| self.available(column, sample))
            .collect();
        let mut claims = HashMap::<usize, usize>::new();
        for &(_, sample) in &open {
            *claims.entry(sample).or_default() += 1;
        }
        open.into_iter()
            .filter(|(_, sample)| claims[sample] == 1)
            .collect()
    }

    fn confirm_all(&mut self, method: GeoMatchMethod) -> bool {
        let proposals = self.proposals(method);
        for &(column, sample) in &proposals {
            self.select(column, Selection::Confirmed { sample, method });
        }
        !proposals.is_empty()
    }

    fn offer_ai(&mut self, suggestions: Vec<GeoAuthorMatch>, samples: &[GeoSample]) -> usize {
        let indices = sample_indices(samples);
        for row in &mut self.rows {
            row.ai = None;
        }
        let mut offered = 0;
        for item in suggestions {
            let Some(&sample) = indices.get(item.gsm.as_str()) else {
                continue;
            };
            if item.method != GeoMatchMethod::Ai || !self.available(item.column, sample) {
                continue;
            }
            if let Some(row) = self.rows.get_mut(item.column)
                && row.selection == Selection::Unmatched
                && row.ai.is_none()
            {
                row.ai = Some(sample);
                offered += 1;
            }
        }
        offered
    }
}

fn sample_indices(samples: &[GeoSample]) -> HashMap<&str, usize> {
    samples
        .iter()
        .enumerate()
        .map(|(ix, sample)| (sample.gsm.as_str(), ix))
        .collect()
}

#[derive(Default)]
enum AiStatus {
    #[default]
    Idle,
    Asking,
    NoSuggestions,
    Failed(String),
}

#[derive(Default)]
enum MatchAgent {
    #[default]
    Unavailable,
    CanRefresh {
        kinds: Vec<&'static str>,
        note: Option<String>,
    },
    Refreshing,
    Ready(&'static str),
}

impl MatchAgent {
    fn ready(&self) -> Option<&'static str> {
        match *self {
            Self::Ready(kind) if !crate::agents::turned_off(kind) => Some(kind),
            _ => None,
        }
    }
}

pub(super) struct AuthorPreview {
    pub(super) token: Rc<PreviewToken>,
    info: GeoAuthorPreview,
    matching: Matching,
    agent: MatchAgent,
    ai: AiStatus,
}

impl AuthorPreview {
    fn usable(&self) -> bool {
        !matches!(self.info.verdict, GeoAuthorVerdict::Refused { .. })
    }

    pub(super) fn count_source(&self, samples: &[GeoSample]) -> GeoCountSource {
        GeoCountSource::Authors {
            preview: self.token.id.clone(),
            matches: self
                .matching
                .confirmed()
                .map(|(column, sample, method)| GeoAuthorMatch {
                    column,
                    gsm: samples[sample].gsm.clone(),
                    method,
                })
                .collect(),
        }
    }
}

/// "GSM1: WT_Con1 · genotype: Wildtype · treatment: No treatment".
fn sample_label(sample: &GeoSample) -> String {
    use std::fmt::Write as _;

    let mut label = format!("{}: {}", sample.gsm, sample.title);
    for (name, value) in sample
        .characteristics
        .iter()
        .filter(|(_, value)| !value.is_empty())
    {
        let _ = write!(label, " · {name}: {value}");
    }
    label
}

fn file_text(file: &GeoAuthorFile) -> View {
    let size = file
        .bytes
        .map_or_else(|| "Size unknown".into(), crate::units::file_size);
    let detail = match file.gsm.as_deref() {
        Some(gsm) => format!("{gsm} · {size}"),
        None => size,
    };
    view()
        .flex_1()
        .min_w(px(0.0))
        .child(widgets::line(file.name.clone()))
        .child(widgets::line(detail).text_size(move || px(look::small())))
}

fn files_by_sample(files: &[GeoAuthorFile]) -> BTreeMap<&str, Vec<&GeoAuthorFile>> {
    let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for file in files {
        if let Some(gsm) = file.gsm.as_deref() {
            groups.entry(gsm).or_default().push(file);
        }
    }
    groups
}

fn chosen_file<'a>(files: &[&'a GeoAuthorFile], url: Option<&String>) -> Option<&'a GeoAuthorFile> {
    if let [file] = files {
        Some(file)
    } else {
        let url = url?;
        files.iter().copied().find(|file| file.url == *url)
    }
}

fn list_row() -> View {
    row().p(px(look::GAP_8))
}

// ---- Choose the files ----------------------------------------------------

/// The study's count files to preview, and each sample's file when GEO
/// attaches them to the samples.
pub(super) fn authors_page(w: &Welcome) -> View {
    let geo = w.geo;
    geo.read(|d| {
        let Some(study) = d.study() else {
            return view().child(back_button(w, Stage::Lookup, true));
        };
        let connected = w.daemon(&d.host).is_some();
        let sample_files = files_by_sample(&study.author_files);
        let samples_with_files = sample_files.len();
        let alternatives = sample_files.values().any(|files| files.len() > 1);
        let can_preview = sample_files
            .iter()
            .all(|(gsm, files)| chosen_file(files, d.author_sample_files.get(*gsm)).is_some());
        let mut files = view();
        for (ix, file) in study
            .author_files
            .iter()
            .enumerate()
            .filter(|(_, file)| file.gsm.is_none())
        {
            let choice = GeoAuthorChoice::File {
                url: file.url.clone(),
            };
            let w = w.clone();
            files = files.child(
                list_row().child(file_text(file)).child(
                    small_button(
                        "Preview",
                        Kind::Plain,
                        connected,
                        &format!("geo-preview-author-file-{ix}"),
                    )
                    .on_press(move || preview_authors(&w, choice.clone())),
                ),
            );
        }
        if samples_with_files != 0 {
            let preview = w.clone();
            files = files.child(
                list_row()
                    .child(view().flex_1().child(text(if alternatives {
                        format!("Choose one file for each of the {samples_with_files} samples.")
                    } else {
                        format!("Join the files by gene ({samples_with_files} samples)")
                    })))
                    .child(
                        small_button(
                            "Preview Per-Sample Files",
                            Kind::Plain,
                            connected && can_preview,
                            "geo-preview-per-sample",
                        )
                        .on_press(move || preview_sample_files(&preview)),
                    ),
            );
            for (ix, (gsm, list)) in sample_files.into_iter().enumerate() {
                if let [file] = list.as_slice() {
                    files = files.child(list_row().opacity(0.8).child(file_text(file)));
                    continue;
                }
                let chosen = chosen_file(&list, d.author_sample_files.get(gsm));
                let mut names = view().min_w(px(0.0)).flex_1().child(widgets::line(format!(
                    "{gsm}: {}",
                    chosen.map_or("No file chosen", |file| &file.name)
                )));
                for file in &list {
                    names = names.child(file_text(file));
                }
                let pick = gsm.to_owned();
                files = files.child(list_row().child(names).child(menu_button(
                    "Choose File",
                    true,
                    &format!("geo-choose-sample-file-{ix}"),
                    move |at| geo.menu.set(Some(GeoMenu::File(pick.clone(), at))),
                )));
            }
        }
        view()
            .w_full()
            .gap(px(look::GAP_8))
            .child(heading("Choose the authors' count files"))
            .child(detail(format!(
                "{}: Preview a file to check whether it contains counts.",
                study.accession
            )))
            .child(super::view::connection(w, d))
            .child(
                view()
                    .w_full()
                    .rounded(px(look::CONTROL_RADIUS))
                    .border_1()
                    .border_color(crate::welcome::widgets::box_line())
                    .overflow_hidden()
                    .child(
                        scroll()
                            .max_h(px(look::row() * VISIBLE_SAMPLE_ROWS as f32))
                            .child(files),
                    ),
            )
            .child(
                row()
                    .child(back_button(w, Stage::Lookup, true))
                    .child(open_page_button(study)),
            )
    })
}

/// A sample's files, to choose one.
pub(super) fn file_menu(w: &Welcome, gsm: &str, at: Point<Points>) -> AnyElement {
    let geo = w.geo;
    let items = geo.peek(|d| {
        let Some(study) = d.study() else {
            return Vec::new();
        };
        let selected = d.author_sample_files.get(gsm).cloned();
        study
            .author_files
            .iter()
            .filter(|file| file.gsm.as_deref() == Some(gsm))
            .map(|file| {
                let gsm = gsm.to_owned();
                let url = file.url.clone();
                let checked = selected.as_ref() == Some(&url);
                choice_item(&file.name, checked, move || {
                    geo.menu.set(None);
                    geo.write(|d| {
                        if d.stage == Stage::Authors {
                            d.author_sample_files.insert(gsm.clone(), url.clone());
                        }
                    });
                })
            })
            .collect()
    });
    super::view::popup(w, at, items)
}

fn preview_sample_files(w: &Welcome) {
    let choice = w.geo.peek(|d| {
        let study = d.study()?;
        let groups = files_by_sample(&study.author_files);
        Some(if groups.values().any(|files| files.len() > 1) {
            let urls = groups
                .into_iter()
                .map(|(gsm, files)| {
                    chosen_file(&files, d.author_sample_files.get(gsm)).map(|file| file.url.clone())
                })
                .collect::<Option<Vec<_>>>()?;
            GeoAuthorChoice::PerSampleFiles { urls }
        } else {
            GeoAuthorChoice::PerSample
        })
    });
    if let Some(choice) = choice {
        preview_authors(w, choice);
    }
}

/// Reads the chosen file (or each sample's) on the device: what it holds,
/// whether it is counts, and how its columns match GEO's samples.
fn preview_authors(w: &Welcome, choice: GeoAuthorChoice) {
    let geo = w.geo;
    let (ok, host, accession) = geo.peek(|d| {
        (
            matches!(d.stage, Stage::Authors | Stage::AuthorPreview) && d.job.is_none(),
            d.host.clone(),
            d.study().map(|s| s.accession.clone()),
        )
    });
    let (true, Some(daemon), Some(accession)) = (ok, w.daemon(&host), accession) else {
        return;
    };
    let id = next_task();
    let token = Rc::new(PreviewToken {
        id: id.clone(),
        daemon: daemon.clone(),
        consumed: Cell::new(false),
    });
    let loaded = daemon.call::<GeoAuthorPreview>(Call::GeoPreviewAuthors {
        accession,
        choice: choice.clone(),
        task: id.clone(),
    });
    geo.write(|d| {
        d.author_choice = Some(choice);
        d.author_preview = None;
        d.cancelled = false;
        d.job = Some(Job {
            kind: JobKind::Preview,
            id: id.clone(),
            daemon: daemon.clone(),
            progress: None,
            cancelling: false,
        });
    });
    set_stage(w, Stage::AuthorPreview);
    let w2 = w.clone();
    geo.spawn(async move {
        let loaded = loaded.await.map_err(geo_error);
        let mut check_agent = false;
        geo.write(|d| {
            let Some(job) = d.job.take_if(|job| job.id == token.id) else {
                return;
            };
            d.problem = None;
            if job.cancelling {
                d.cancelled = true;
                return;
            }
            match loaded {
                Ok(info) => {
                    let Some(study) = d.study() else { return };
                    let matching = Matching::new(&info.columns, &study.author_samples);
                    d.author_preview = Some(AuthorPreview {
                        token: token.clone(),
                        info,
                        matching,
                        agent: MatchAgent::Unavailable,
                        ai: AiStatus::Idle,
                    });
                    check_agent = true;
                }
                Err(err) if err.starts_with(CANCELLED_ERROR) => d.cancelled = true,
                Err(err) => d.problem = Some(err),
            }
        });
        // Left or closed while reading: `token` goes here instead of
        // being kept, and discards the device's copy.
        drop(token);
        if check_agent {
            check_match_agent(&w2, false);
        }
    });
    poll_job(geo, id, daemon);
}

// ---- Preview and matching ------------------------------------------------

pub(super) fn preview_page(w: &Welcome) -> View {
    let geo = w.geo;
    geo.read(|d| {
        let p = wp();
        let Some(study) = d.study() else {
            return view().child(back_button(w, Stage::Lookup, true));
        };
        let page = view()
            .w_full()
            .gap(px(look::GAP_8))
            .child(heading("Preview the authors' counts"));
        if let Some(job) = &d.job {
            let name = match &d.author_choice {
                Some(GeoAuthorChoice::File { url }) => study
                    .author_files
                    .iter()
                    .find(|file| file.url == *url)
                    .map(|file| file.name.clone()),
                Some(GeoAuthorChoice::PerSample | GeoAuthorChoice::PerSampleFiles { .. }) => {
                    Some("One file per sample".into())
                }
                None => None,
            };
            return page.child(name.map(text)).child(progress(w, job));
        }
        let actions = row().child(back_button(w, Stage::Authors, true));
        let Some(preview) = &d.author_preview else {
            let retry = d.author_choice.clone().map(|choice| {
                let w = w.clone();
                small_button(
                    "Try Again",
                    Kind::Primary,
                    w.daemon(&d.host).is_some(),
                    "geo-retry-preview",
                )
                .on_press(move || preview_authors(&w, choice.clone()))
            });
            return page
                .child(d.cancelled.then(|| detail("Preview cancelled.")))
                .child(super::view::connection(w, d))
                .child(actions.child(open_page_button(study)).child(retry));
        };
        let info = &preview.info;
        let verdict = match &info.verdict {
            GeoAuthorVerdict::Raw => "whole numbers, raw counts".into(),
            GeoAuthorVerdict::Estimated { tool } => {
                format!("{tool} estimated counts, rounded to whole numbers")
            }
            GeoAuthorVerdict::Refused { reason } => {
                return page
                    .child(text(info.name.clone()))
                    .child(text(reason.clone()).text_color(p.err))
                    .child((!reason.contains("DESeq2")).then(|| text("DESeq2 needs raw counts.")))
                    .child(actions.child(open_page_button(study)));
            }
        };
        let matching = &preview.matching;
        let units = match (matching.needs_review, info.columns.len()) {
            (true, 1) => "column",
            (true, _) => "columns",
            (false, 1) => "sample",
            (false, _) => "samples",
        };
        let n = matching.owners.len();
        let review = matching.needs_review && !study.author_samples.is_empty();
        let next = {
            let w = w.clone();
            small_button("Continue", Kind::Primary, n > 0, "geo-author-continue")
                .on_press(move || to_samples(&w))
        };
        page.child(
            text(format!(
                "{}: {} genes by {} {units}, {verdict}.",
                info.name,
                count(info.genes as u64),
                count(info.columns.len() as u64)
            ))
            .test_id("geo-author-summary"),
        )
        .child(study.author_samples.is_empty().then(|| {
            text("GEO didn't provide sample information, so the columns can't be matched.")
                .text_color(p.err)
        }))
        .child(review.then(|| heading("Match columns to GEO samples")))
        .child(review.then(|| {
            detail(
                "Confirm a guess, choose a sample, or leave the column out. Only confirmed matches are included.",
            )
        }))
        .child(review.then(|| match_all(w, preview)).flatten())
        .child(review.then(|| match_table(w, preview, &study.author_samples)))
        .child(review.then(|| {
            detail(format!(
                "{} of {} columns matched.",
                count(n as u64),
                count(info.columns.len() as u64)
            ))
            .test_id("geo-matched")
        }))
        .child(
            review
                .then(|| match_ai(w, d, preview, &study.author_samples))
                .flatten(),
        )
        .child(actions.child(next))
    })
}

fn match_table(w: &Welcome, preview: &AuthorPreview, samples: &[GeoSample]) -> View {
    let p = wp();
    let matching = &preview.matching;
    let line = || {
        view()
            .flex_row()
            .items_start()
            .gap(px(look::GAP_8))
            .px(px(look::GAP_8))
            .py(px(look::GAP_4))
            .border_b_1()
            .border_b_color(crate::welcome::widgets::box_line())
    };
    let column = || view().w(relative(0.32)).flex_none().min_w(px(0.0));
    let header = line()
        .bg(p.ink(look::ROW_HOVER))
        .child(column().child(text("Count column").font_weight(FontWeight::SEMIBOLD)))
        .child(text("GEO sample").font_weight(FontWeight::SEMIBOLD));
    let mut body = view();
    for (ix, (info, link)) in preview.info.columns.iter().zip(&matching.rows).enumerate() {
        let status = match link.selection {
            Selection::Unmatched => "Not matched",
            Selection::Omitted => "Left out",
            Selection::Confirmed { method, .. } => match method {
                GeoMatchMethod::Exact => "Exact match",
                GeoMatchMethod::Normalized => "Matched ignoring case and punctuation",
                GeoMatchMethod::SampleFile => "Matched by sample file",
                GeoMatchMethod::Guess => "Confirmed guess",
                GeoMatchMethod::User => "Chosen match",
                GeoMatchMethod::Ai => "Accepted AI suggestion",
            },
        };
        let label = link
            .selection
            .sample()
            .map(|sample| samples[sample].gsm.clone())
            .unwrap_or_else(|| "Choose Sample".into());
        let geo = w.geo;
        let manual = menu_button(&label, true, &format!("geo-match-sample-{ix}"), move |at| {
            geo.menu.set(Some(GeoMenu::Sample(ix, at)))
        });
        let selected = link
            .selection
            .sample()
            .map(|sample| detail(sample_label(&samples[sample])).min_w(px(0.0)));
        let token = preview.token.id.clone();
        let suggestion = |sample: usize, method, label: &str, action: &str, id: &str| {
            let w = w.clone();
            let token = token.clone();
            row()
                .gap(px(look::GAP_6))
                .child(
                    detail(format!("{label}: {}", sample_label(&samples[sample])))
                        .flex_shrink(1.0)
                        .min_w(px(0.0)),
                )
                .child(
                    small_button(action, Kind::Plain, true, &format!("{id}-{ix}")).on_press(
                        move || {
                            apply_match(&w, &token, ix, Selection::Confirmed { sample, method })
                        },
                    ),
                )
        };
        let mut choice = view()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(look::GAP_4))
            .child(
                row()
                    .gap(px(look::GAP_6))
                    .child(manual)
                    .child(detail(status)),
            )
            .child(selected);
        if link.selection == Selection::Unmatched {
            if let Some(sample) = link.guess.filter(|&s| matching.available(ix, s)) {
                choice = choice.child(suggestion(
                    sample,
                    GeoMatchMethod::Guess,
                    "Guess",
                    "Confirm Guess",
                    "geo-confirm-guess",
                ));
            }
            if let Some(sample) = link.ai.filter(|&s| matching.available(ix, s)) {
                choice = choice.child(suggestion(
                    sample,
                    GeoMatchMethod::Ai,
                    "AI suggests",
                    "Use Suggestion",
                    "geo-use-ai",
                ));
            }
        }
        let mut r = line()
            .child(column().child(text(format!("{}. {}", ix + 1, info.name))))
            .child(choice);
        if ix % 2 == 1 {
            r = r.bg(p.ink(look::ROW_HOVER / 2.0));
        }
        body = body.child(r);
    }
    view()
        .w_full()
        .rounded(px(look::CONTROL_RADIUS))
        .border_1()
        .border_color(crate::welcome::widgets::box_line())
        .overflow_hidden()
        .text_size(move || px(look::small()))
        .test_id("geo-match-table")
        .child(header)
        .child(
            scroll()
                .max_h(px(look::row() * VISIBLE_SAMPLE_ROWS as f32 * 1.5))
                .child(body),
        )
}

/// A column's sample: Leave Out, then each sample still free.
pub(super) fn sample_menu(w: &Welcome, column: usize, at: Point<Points>) -> AnyElement {
    let geo = w.geo;
    let items = geo.peek(|d| {
        let (Some(study), Some(preview)) = (d.study(), d.author_preview.as_ref()) else {
            return Vec::new();
        };
        let Some(row) = preview.matching.rows.get(column) else {
            return Vec::new();
        };
        let selected = row.selection;
        let token = preview.token.id.clone();
        let item = |label: String, selection: Selection, checked: bool| {
            let w = w.clone();
            let token = token.clone();
            choice_item(&label, checked, move || {
                w.geo.menu.set(None);
                apply_match(&w, &token, column, selection);
            })
        };
        let mut items = vec![item(
            "Leave Out".into(),
            Selection::Omitted,
            selected == Selection::Omitted,
        )];
        items.push(widgets::menu_separator());
        for (sample, info) in study
            .author_samples
            .iter()
            .enumerate()
            .filter(|(sample, _)| preview.matching.available(column, *sample))
        {
            items.push(item(
                sample_label(info),
                Selection::Confirmed {
                    sample,
                    method: GeoMatchMethod::User,
                },
                selected.sample() == Some(sample),
            ));
        }
        items
    });
    super::view::popup(w, at, items)
}

fn apply_match(w: &Welcome, token: &str, column: usize, choice: Selection) {
    w.geo.write(|d| {
        if d.stage == Stage::AuthorPreview
            && let Some(preview) = d
                .author_preview
                .as_mut()
                .filter(|preview| preview.token.id == token)
        {
            preview.matching.select(column, choice);
        }
    });
}

/// "Confirm 12 Guesses" and "Use 12 AI Suggestions", when more than one
/// row could be confirmed by its own button.
fn match_all(w: &Welcome, preview: &AuthorPreview) -> Option<View> {
    let button = |method, id: &str, verb: &str, noun: &str| {
        let n = preview.matching.proposals(method).len();
        let token = preview.token.id.clone();
        let w = w.clone();
        (n > 1).then(|| {
            small_button(
                &format!("{verb} {} {noun}", count(n as u64)),
                Kind::Plain,
                true,
                id,
            )
            .on_press(move || confirm_all(&w, &token, method))
        })
    };
    let guesses = button(
        GeoMatchMethod::Guess,
        "geo-confirm-guesses",
        "Confirm",
        "Guesses",
    );
    let ai = button(
        GeoMatchMethod::Ai,
        "geo-use-ai-all",
        "Use",
        "AI Suggestions",
    );
    (guesses.is_some() || ai.is_some()).then(|| row().child(guesses).child(ai))
}

fn confirm_all(w: &Welcome, token: &str, method: GeoMatchMethod) {
    w.geo.write(|d| {
        if d.stage == Stage::AuthorPreview
            && let Some(preview) = d
                .author_preview
                .as_mut()
                .filter(|preview| preview.token.id == token)
        {
            preview.matching.confirm_all(method);
        }
    });
}

/// Continue: the matched samples, then the same samples stage as GEO's
/// ready counts.
fn to_samples(w: &Welcome) {
    let moved = w.geo.write(|d| {
        let Some(preview) = d.author_preview.as_ref().filter(|p| p.usable()) else {
            return false;
        };
        let indices: Vec<_> = preview
            .matching
            .confirmed()
            .map(|(_, sample, _)| sample)
            .collect();
        if d.stage == Stage::AuthorPreview && !indices.is_empty() {
            d.select_samples(SampleSource::Authors(indices));
            true
        } else {
            false
        }
    });
    if moved {
        set_stage(w, Stage::Samples);
    }
}

// ---- The AI helper -------------------------------------------------------

/// Whether a signed-in Codex or Claude Code on the device can suggest
/// matches (asked again with Refresh AI Sign-In).
fn check_match_agent(w: &Welcome, refresh: bool) {
    let geo = w.geo;
    let found = geo.peek(|d| {
        let preview = d
            .author_preview
            .as_ref()
            .filter(|preview| preview.usable() && preview.matching.needs_review)?;
        let kinds = if refresh {
            let MatchAgent::CanRefresh { kinds, .. } = &preview.agent else {
                return None;
            };
            if d.stage != Stage::AuthorPreview {
                return None;
            }
            kinds.clone()
        } else {
            vec!["codex", "claude"]
        };
        Some((d.host.clone(), preview.token.id.clone(), kinds))
    });
    let Some((host, id, mut kinds)) = found else {
        return;
    };
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    kinds.retain(|kind| !crate::agents::turned_off(kind));
    if kinds.is_empty() {
        return;
    }
    let accounts = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
        refresh,
        ids: Some(kinds.iter().map(|kind| (*kind).to_owned()).collect()),
    });
    let installed = (!refresh).then(|| daemon.call::<Vec<AgentInfo>>(Call::ListAgents));
    if refresh {
        geo.write(|d| {
            if let Some(preview) = &mut d.author_preview {
                preview.agent = MatchAgent::Refreshing;
            }
        });
    }
    geo.spawn(async move {
        let accounts = accounts.await.map_err(geo_error);
        if let Some(installed) = installed {
            let Ok(installed) = installed.await else {
                return;
            };
            kinds.retain(|kind| {
                installed
                    .iter()
                    .any(|agent| agent.kind == *kind && agent.path.is_some())
            });
        }
        if kinds.is_empty() {
            return;
        }
        let signed_in = accounts.as_ref().ok().and_then(|accounts| {
            kinds.iter().copied().find(|kind| {
                accounts.iter().any(|account| {
                    account.kind == *kind && account.default && account.signed_in == Some(true)
                })
            })
        });
        let agent = signed_in.map_or_else(
            || MatchAgent::CanRefresh {
                kinds,
                note: refresh.then(|| match accounts {
                    Ok(_) => "Couldn't confirm an AI sign-in on this device.".into(),
                    Err(err) => err,
                }),
            },
            MatchAgent::Ready,
        );
        geo.write(|d| {
            if let Some(preview) = d
                .author_preview
                .as_mut()
                .filter(|preview| preview.token.id == id)
            {
                preview.agent = agent;
            }
        });
    });
}

/// Suggest Matches with AI, and what it sends; or Refresh AI Sign-In.
fn match_ai(
    w: &Welcome,
    d: &GeoData,
    preview: &AuthorPreview,
    samples: &[GeoSample],
) -> Option<View> {
    let p = wp();
    let busy = matches!(preview.ai, AiStatus::Asking);
    let unmatched = preview
        .matching
        .rows
        .iter()
        .any(|row| row.selection == Selection::Unmatched);
    if !busy && (!unmatched || preview.matching.owners.len() == samples.len()) {
        return None;
    }
    let Some(agent) = preview.agent.ready() else {
        return match &preview.agent {
            MatchAgent::CanRefresh { kinds, note }
                if kinds.iter().any(|kind| !crate::agents::turned_off(kind)) =>
            {
                let w2 = w.clone();
                Some(
                    view()
                        .gap(px(look::GAP_4))
                        .child(
                            row().child(
                                small_button(
                                    "Refresh AI Sign-In",
                                    Kind::Plain,
                                    w.daemon(&d.host).is_some(),
                                    "geo-refresh-agent",
                                )
                                .on_press(move || check_match_agent(&w2, true)),
                            ),
                        )
                        .child(note.clone().map(detail)),
                )
            }
            MatchAgent::Refreshing => Some(view().child(detail("Checking AI sign-in…"))),
            _ => None,
        };
    };
    let provider = if agent == "codex" {
        "OpenAI"
    } else {
        "Anthropic"
    };
    let w2 = w.clone();
    Some(
        view()
            .gap(px(look::GAP_4))
            .child(
                row()
                    .child(
                        small_button(
                            if busy {
                                "Asking AI…"
                            } else {
                                "Suggest Matches with AI"
                            },
                            Kind::Plain,
                            !busy,
                            "geo-suggest-matches",
                        )
                        .on_press(move || ask_for_matches(&w2)),
                    )
                    .child(detail(format!(
                        "Sends GEO sample labels and unmatched column names to {provider}, not the counts."
                    ))),
            )
            .child(match &preview.ai {
                AiStatus::Failed(err) => Some(text(err.clone()).text_color(p.err).into_element()),
                AiStatus::NoSuggestions => Some(
                    detail("AI didn't suggest any matches for the remaining columns.")
                        .into_element(),
                ),
                _ => None,
            }),
    )
}

fn ask_for_matches(w: &Welcome) {
    let geo = w.geo;
    let asked = geo.peek(|d| {
        if d.stage != Stage::AuthorPreview {
            return None;
        }
        let (preview, study) = (d.author_preview.as_ref()?, d.study()?);
        let agent = preview.agent.ready()?;
        if matches!(preview.ai, AiStatus::Asking) {
            return None;
        }
        let columns: Vec<_> = preview
            .info
            .columns
            .iter()
            .zip(&preview.matching.rows)
            .enumerate()
            .filter(|(_, (_, row))| row.selection == Selection::Unmatched)
            .map(|(ix, (column, _))| (ix, column.name.clone()))
            .collect();
        let samples: Vec<_> = study
            .author_samples
            .iter()
            .enumerate()
            .filter(|(ix, _)| !preview.matching.owners.contains_key(ix))
            .map(|(_, sample)| sample.clone())
            .collect();
        (!columns.is_empty() && !samples.is_empty()).then(|| {
            (
                d.host.clone(),
                preview.token.id.clone(),
                Call::GeoSuggestAuthorMatches {
                    agent: agent.into(),
                    columns,
                    samples,
                },
            )
        })
    });
    let Some((host, id, call)) = asked else {
        return;
    };
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let asked = daemon.call::<Vec<GeoAuthorMatch>>(call);
    geo.write(|d| {
        if let Some(preview) = &mut d.author_preview {
            preview.ai = AiStatus::Asking;
        }
    });
    geo.spawn(async move {
        let answer = asked.await.map_err(geo_error);
        geo.write(|d| {
            let Some(samples) = d.study().map(|study| study.author_samples.clone()) else {
                return;
            };
            if let Some(preview) = d
                .author_preview
                .as_mut()
                .filter(|preview| preview.token.id == id)
            {
                preview.ai = match answer {
                    Ok(suggestions) => {
                        if preview.matching.offer_ai(suggestions, &samples) == 0 {
                            AiStatus::NoSuggestions
                        } else {
                            AiStatus::Idle
                        }
                    }
                    Err(err) => AiStatus::Failed(err),
                };
            }
        });
    });
}

// ---- The check aid's hands ----------------------------------------------

/// Preview the study's whole-study file named `name` (the check aid).
pub(super) fn preview_named(w: &Welcome, name: &str) -> Result<(), String> {
    let url = w
        .geo
        .peek(|d| {
            d.study()?
                .author_files
                .iter()
                .find(|f| f.gsm.is_none() && f.name == name)
                .map(|f| f.url.clone())
        })
        .ok_or_else(|| format!("no authors' file {name:?}"))?;
    preview_authors(w, GeoAuthorChoice::File { url });
    Ok(())
}

/// Confirm N Guesses or Use N AI Suggestions (the check aid).
pub(super) fn confirm_all_now(w: &Welcome, ai: bool) -> Result<(), String> {
    let token = w
        .geo
        .peek(|d| d.author_preview.as_ref().map(|p| p.token.id.clone()))
        .ok_or("no preview")?;
    let method = if ai {
        GeoMatchMethod::Ai
    } else {
        GeoMatchMethod::Guess
    };
    confirm_all(w, &token, method);
    Ok(())
}

/// The preview's Continue (the check aid).
pub(super) fn continue_now(w: &Welcome) {
    to_samples(w);
}

/// "12 of 18 matched" and the proposals waiting (the check aid's state).
pub(super) fn state(d: &GeoData) -> String {
    d.author_preview.as_ref().map_or_else(String::new, |p| {
        format!(
            ", matched {} of {}, guesses {}",
            p.matching.owners.len(),
            p.info.columns.len(),
            p.matching.proposals(GeoMatchMethod::Guess).len()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{Matching, Selection};
    use sandhill_proto::{GeoAuthorColumn, GeoAuthorMatch, GeoMatchMethod, GeoSample};

    fn samples() -> Vec<GeoSample> {
        ["GSM1", "GSM2", "GSM3"]
            .into_iter()
            .map(|gsm| GeoSample {
                gsm: gsm.into(),
                title: gsm.into(),
                characteristics: Default::default(),
            })
            .collect()
    }

    fn column(gsm: &str, method: GeoMatchMethod) -> GeoAuthorColumn {
        GeoAuthorColumn {
            name: "column".into(),
            gsm: Some(gsm.into()),
            method: Some(method),
        }
    }

    #[test]
    fn exact_normalized_and_sample_file_matches_need_no_review_when_unique() {
        let matching = Matching::new(
            &[
                column("GSM1", GeoMatchMethod::Exact),
                column("GSM2", GeoMatchMethod::Normalized),
                column("GSM3", GeoMatchMethod::SampleFile),
            ],
            &samples(),
        );
        assert!(!matching.needs_review);
        assert_eq!(matching.confirmed().count(), 3);
    }

    #[test]
    fn guesses_conflicts_and_ai_are_not_implicitly_confirmed() {
        let samples = samples();
        let mut matching = Matching::new(
            &[
                column("GSM1", GeoMatchMethod::Exact),
                column("GSM1", GeoMatchMethod::Normalized),
                column("GSM2", GeoMatchMethod::Guess),
                column("GSM3", GeoMatchMethod::Exact),
            ],
            &samples,
        );
        assert!(matching.needs_review);
        assert_eq!(
            matching.confirmed().collect::<Vec<_>>(),
            [(3, 2, GeoMatchMethod::Exact)]
        );
        assert_eq!(matching.rows[2].guess, Some(1));
        assert_eq!(
            matching.offer_ai(
                vec![
                    GeoAuthorMatch {
                        column: 1,
                        gsm: "GSM1".into(),
                        method: GeoMatchMethod::Ai
                    },
                    GeoAuthorMatch {
                        column: 2,
                        gsm: "GSM3".into(),
                        method: GeoMatchMethod::Ai
                    },
                    GeoAuthorMatch {
                        column: 99,
                        gsm: "GSM2".into(),
                        method: GeoMatchMethod::Ai
                    },
                ],
                &samples
            ),
            1
        );
        assert_eq!(matching.rows[1].ai, Some(0));
        assert_eq!(matching.confirmed().count(), 1);
        assert!(matching.select(
            1,
            Selection::Confirmed {
                sample: 0,
                method: GeoMatchMethod::Ai
            }
        ));
        assert!(!matching.select(
            0,
            Selection::Confirmed {
                sample: 0,
                method: GeoMatchMethod::User
            }
        ));
        assert!(matching.select(2, Selection::Omitted));
        assert_eq!(
            matching.confirmed().collect::<Vec<_>>(),
            [(1, 0, GeoMatchMethod::Ai), (3, 2, GeoMatchMethod::Exact),]
        );
    }

    #[test]
    fn confirming_a_guess_preserves_its_method() {
        let mut matching = Matching::new(&[column("GSM2", GeoMatchMethod::Guess)], &samples());
        assert!(matching.confirmed().next().is_none());
        assert!(matching.select(
            0,
            Selection::Confirmed {
                sample: 1,
                method: GeoMatchMethod::Guess
            },
        ));
        assert_eq!(
            matching.confirmed().next(),
            Some((0, 1, GeoMatchMethod::Guess))
        );
    }

    #[test]
    fn confirming_all_guesses_leaves_contested_samples_for_the_user() {
        let mut matching = Matching::new(
            &[
                column("GSM1", GeoMatchMethod::Guess),
                column("GSM2", GeoMatchMethod::Guess),
                column("GSM2", GeoMatchMethod::Guess),
                column("GSM3", GeoMatchMethod::Guess),
            ],
            &samples(),
        );
        assert!(matching.confirm_all(GeoMatchMethod::Guess));
        assert_eq!(
            matching.confirmed().collect::<Vec<_>>(),
            [(0, 0, GeoMatchMethod::Guess), (3, 2, GeoMatchMethod::Guess)]
        );
        assert!(matching.rows[1].selection == Selection::Unmatched);
        assert!(matching.rows[2].selection == Selection::Unmatched);
        assert!(!matching.confirm_all(GeoMatchMethod::Guess));
    }
}
