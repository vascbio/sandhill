//! Choose, preview and match the authors' supplementary count files.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

use sandhill_proto::{
    AgentAccount, AgentInfo, GeoAuthorColumn, GeoAuthorFile, GeoAuthorMatch, GeoAuthorPreview,
    GeoAuthorVerdict, GeoMatchMethod,
};

use super::*;
use crate::quick::guided::count;

/// The device retains the parsed file under the preview's task ID. Drop it
/// on abandonment, including when the window disappears during a download.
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
            drop(self.daemon.call::<bool>(Call::CancelGeo {
                task: self.id.clone(),
            }));
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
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
    scroll: ScrollHandle,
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

fn file_text(file: &GeoAuthorFile) -> Div {
    let size = file
        .bytes
        .map_or_else(|| "Size unknown".into(), format_bytes);
    let detail = match file.gsm.as_deref() {
        Some(gsm) => format!("{gsm} · {size}"),
        None => size,
    };
    v_flex()
        .flex_1()
        .min_w_0()
        .child(div().child(file.name.clone()))
        .child(div().text_size(px(look::small())).child(detail))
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

impl AppWindow {
    pub(in crate::welcome::start_screen::start_analysis) fn geo_authors_page(
        &self,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let geo = &self.start.analysis.geo;
        let Some(study) = geo.study() else {
            return v_flex().child(self.geo_back(Stage::GeoLookup, cx));
        };
        let connected = self.machine_daemon(&geo.host).is_some();
        let sample_files = files_by_sample(&study.author_files);
        let samples_with_files = sample_files.len();
        let alternatives = sample_files.values().any(|files| files.len() > 1);
        let can_preview = sample_files
            .iter()
            .all(|(gsm, files)| chosen_file(files, geo.author_sample_files.get(*gsm)).is_some());
        let row = || h_flex().flex_wrap().gap(px(look::GAP_8)).p(px(look::GAP_8));
        let files = look::inner_scroll(
            v_flex()
                .id("geo-author-files")
                .max_h(px(look::row() * VISIBLE_SAMPLE_ROWS as f32)),
            &geo.author_scroll,
        )
        .children(
            study
                .author_files
                .iter()
                .enumerate()
                .filter(|(_, file)| file.gsm.is_none())
                .map(|(ix, file)| {
                    let choice = GeoAuthorChoice::File {
                        url: file.url.clone(),
                    };
                    row().child(file_text(file)).child(
                        Button::new(("geo-preview-author-file", ix))
                            .small()
                            .label("Preview")
                            .disabled(!connected)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.geo_preview_authors(choice.clone(), cx)
                            })),
                    )
                }),
        )
        .when(samples_with_files != 0, |files| {
            files
                .child(
                    row()
                        .child(div().flex_1().child(if alternatives {
                            format!("Choose one file for each of the {samples_with_files} samples.")
                        } else {
                            format!("Join the files by gene ({samples_with_files} samples)")
                        }))
                        .child(
                            Button::new("geo-preview-per-sample")
                                .small()
                                .label("Preview Per-Sample Files")
                                .disabled(!connected || !can_preview)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.geo_preview_sample_files(cx);
                                })),
                        ),
                )
                .children(
                    sample_files
                        .into_iter()
                        .enumerate()
                        .map(|(ix, (gsm, files))| {
                            if let [file] = files.as_slice() {
                                return row().text_color(p.muted).child(file_text(file));
                            }
                            let chosen = chosen_file(&files, geo.author_sample_files.get(gsm));
                            row()
                                .child(
                                    v_flex()
                                        .min_w_0()
                                        .flex_1()
                                        .child(format!(
                                            "{gsm}: {}",
                                            chosen.map_or("No file chosen", |file| &file.name)
                                        ))
                                        .children(files.iter().map(|file| file_text(file))),
                                )
                                .child(self.geo_sample_file_picker(ix, gsm, chosen, cx))
                        }),
                )
        });
        v_flex()
            .gap(px(look::GAP_8))
            .child(section("Choose the authors' count files"))
            .child(look::settings_detail(
                format!(
                    "{}: Preview a file to check whether it contains counts.",
                    study.accession
                ),
                p,
            ))
            .children(self.geo_connection(p, cx))
            .child(
                div()
                    .rounded(px(look::CONTROL_RADIUS))
                    .border_1()
                    .border_color(p.line)
                    .child(files),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_8))
                    .child(self.geo_back(Stage::GeoLookup, cx))
                    .child(geo_open_page(study)),
            )
    }

    fn geo_sample_file_picker(
        &self,
        index: usize,
        gsm: &str,
        chosen: Option<&GeoAuthorFile>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let owner = cx.weak_entity();
        let gsm = gsm.to_owned();
        let selected = chosen.map(|file| file.url.clone());
        Button::new(("geo-choose-sample-file", index))
            .small()
            .label("Choose File")
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                let Some(entity) = owner.upgrade() else {
                    return menu;
                };
                let Some(study) = entity.read(cx).start.analysis.geo.study() else {
                    return menu;
                };
                study
                    .author_files
                    .iter()
                    .filter(|file| file.gsm.as_deref() == Some(gsm.as_str()))
                    .fold(menu, |menu, file| {
                        let owner = owner.clone();
                        let gsm = gsm.clone();
                        let url = file.url.clone();
                        let checked = selected.as_ref() == Some(&url);
                        menu.item(
                            PopupMenuItem::new(file.name.clone())
                                .checked(checked)
                                .on_click(move |_, _, cx| {
                                    owner
                                        .update(cx, |this, cx| {
                                            if this.start.analysis.stage == Stage::GeoAuthors {
                                                this.start
                                                    .analysis
                                                    .geo
                                                    .author_sample_files
                                                    .insert(gsm.clone(), url.clone());
                                                cx.notify();
                                            }
                                        })
                                        .ok();
                                }),
                        )
                    })
            })
    }

    fn geo_preview_sample_files(&mut self, cx: &mut Context<Self>) {
        let geo = &self.start.analysis.geo;
        let Some(study) = geo.study() else { return };
        let groups = files_by_sample(&study.author_files);
        let choice = if groups.values().any(|files| files.len() > 1) {
            let Some(urls) = groups
                .into_iter()
                .map(|(gsm, files)| {
                    chosen_file(&files, geo.author_sample_files.get(gsm))
                        .map(|file| file.url.clone())
                })
                .collect::<Option<Vec<_>>>()
            else {
                return;
            };
            GeoAuthorChoice::PerSampleFiles { urls }
        } else {
            GeoAuthorChoice::PerSample
        };
        self.geo_preview_authors(choice, cx);
    }

    fn geo_preview_authors(&mut self, choice: GeoAuthorChoice, cx: &mut Context<Self>) {
        let setup = &self.start.analysis;
        let geo = &setup.geo;
        if !matches!(setup.stage, Stage::GeoAuthors | Stage::GeoAuthorPreview) || geo.job.is_some()
        {
            return;
        }
        let (Some(daemon), Some(study)) = (self.machine_daemon(&geo.host), geo.study()) else {
            return;
        };
        let id = next_task();
        let token = Rc::new(PreviewToken {
            id: id.clone(),
            daemon: daemon.clone(),
            consumed: Cell::new(false),
        });
        let loaded = daemon.call::<GeoAuthorPreview>(Call::GeoPreviewAuthors {
            accession: study.accession.clone(),
            choice: choice.clone(),
            task: id.clone(),
        });
        let geo = &mut self.start.analysis.geo;
        geo.author_choice = Some(choice);
        geo.author_preview = None;
        geo.cancelled = false;
        geo.job = Some(Job {
            kind: JobKind::Preview,
            id: id.clone(),
            daemon: daemon.clone(),
            progress: None,
            cancelling: false,
        });
        self.geo_stage(Stage::GeoAuthorPreview, cx);
        cx.spawn(async move |this, cx| {
            let loaded = loaded.await.map_err(geo_error);
            this.update(cx, move |this, cx| {
                let setup = &mut this.start.analysis;
                let geo = &mut setup.geo;
                let Some(job) = geo.job.take_if(|job| job.id == token.id) else {
                    return;
                };
                setup.problem = None;
                if job.cancelling {
                    geo.cancelled = true;
                } else {
                    match loaded {
                        Ok(info) => {
                            let Some(study) = geo.study() else { return };
                            let matching = Matching::new(&info.columns, &study.author_samples);
                            geo.author_preview = Some(AuthorPreview {
                                token,
                                info,
                                matching,
                                scroll: ScrollHandle::new(),
                                agent: MatchAgent::Unavailable,
                                ai: AiStatus::Idle,
                            });
                            this.geo_check_match_agent(false, cx);
                        }
                        Err(err) if err.starts_with(CANCELLED_ERROR) => geo.cancelled = true,
                        Err(err) => setup.problem = Some(err),
                    }
                }
                cx.notify();
            })
            .ok();
            // If left or closed while reading, `token` falls out of the callback
            // instead of being kept in the setup, even if the file just finished.
        })
        .detach();
        self.geo_poll_job(id, daemon, cx);
    }

    pub(in crate::welcome::start_screen::start_analysis) fn geo_author_preview_page(
        &self,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let geo = &self.start.analysis.geo;
        let Some(study) = geo.study() else {
            return v_flex().child(self.geo_back(Stage::GeoLookup, cx));
        };
        let page = v_flex()
            .gap(px(look::GAP_8))
            .child(section("Preview the authors' counts"));
        if let Some(job) = &geo.job {
            let name = match &geo.author_choice {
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
            return page
                .children(name.map(|name| div().child(name)))
                .child(self.geo_progress(job, p, cx));
        }
        let actions = h_flex()
            .flex_wrap()
            .gap(px(look::GAP_8))
            .child(self.geo_back(Stage::GeoAuthors, cx));
        let Some(preview) = &geo.author_preview else {
            return page
                .when(geo.cancelled, |page| {
                    page.child(look::settings_detail("Preview cancelled.", p))
                })
                .children(self.geo_connection(p, cx))
                .child(actions.child(geo_open_page(study)).children(
                    geo.author_choice.clone().map(|choice| {
                        Button::new("geo-retry-preview")
                            .small()
                            .primary()
                            .label("Try Again")
                            .disabled(self.machine_daemon(&geo.host).is_none())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.geo_preview_authors(choice.clone(), cx)
                            }))
                    }),
                ));
        };
        let info = &preview.info;
        let verdict = match &info.verdict {
            GeoAuthorVerdict::Raw => "whole numbers, raw counts".into(),
            GeoAuthorVerdict::Estimated { tool } => {
                format!("{tool} estimated counts, rounded to whole numbers")
            }
            GeoAuthorVerdict::Refused { reason } => {
                return page
                    .child(div().child(info.name.clone()))
                    .child(div().text_color(p.err).child(reason.clone()))
                    .when(!reason.contains("DESeq2"), |page| {
                        page.child("DESeq2 needs raw counts.")
                    })
                    .child(actions.child(geo_open_page(study)));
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
        page.child(div().child(format!("{}: {} genes by {} {units}, {verdict}.",
            info.name, count(info.genes as u64), count(info.columns.len() as u64))))
            .when(study.author_samples.is_empty(), |page| {
                page.child(div().text_color(p.err).child(
                    "GEO didn't provide sample information, so the columns can't be matched.",
                ))
            })
            .when(matching.needs_review && !study.author_samples.is_empty(), |page| page
                .child(section("Match columns to GEO samples"))
                .child(look::settings_detail("Confirm a guess, choose a sample, or leave the column out. Only confirmed matches are included.", p))
                .children(self.geo_match_all(preview, cx))
                .child(self.geo_match_table(preview, &study.author_samples, p, cx))
                .child(look::settings_detail(format!("{} of {} columns matched.", count(n as u64), count(info.columns.len() as u64)), p))
                .children(self.geo_match_ai(preview, &study.author_samples, p, cx)))
            .child(actions.child(
                Button::new("geo-author-continue").small().primary().label("Continue").disabled(n == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.geo_author_to_samples(cx))),
            ))
    }

    fn geo_match_table(
        &self,
        preview: &AuthorPreview,
        samples: &[GeoSample],
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let matching = &preview.matching;
        let row = || {
            h_flex()
                .gap(px(look::GAP_8))
                .px(px(look::GAP_8))
                .py(px(look::GAP_4))
                .border_b_1()
                .border_color(p.line)
        };
        let column = || div().w(relative(0.32)).flex_none().min_w_0();
        let header = row()
            .bg(p.ink(look::ROW_HOVER))
            .font_weight(FontWeight::SEMIBOLD)
            .child(column().child("Count column"))
            .child(div().child("GEO sample"));
        let body = look::inner_scroll(
            v_flex()
                .id("geo-match-rows")
                .max_h(px(look::row() * VISIBLE_SAMPLE_ROWS as f32)),
            &preview.scroll,
        )
        .children(
            preview
                .info
                .columns
                .iter()
                .zip(&matching.rows)
                .enumerate()
                .map(|(ix, (info, link))| {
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
                    let manual = self.geo_sample_picker(preview, ix, samples, cx);
                    let selected = link
                        .selection
                        .sample()
                        .map(|sample| look::settings_detail(sample_label(&samples[sample]), p));
                    let suggestion = |sample, method, label, action, id, cx: &mut Context<Self>| {
                        let token = preview.token.id.clone();
                        h_flex()
                            .flex_wrap()
                            .gap(px(look::GAP_6))
                            .child(look::settings_detail(
                                format!("{label}: {}", sample_label(&samples[sample])),
                                p,
                            ))
                            .child(Button::new((id, ix)).small().label(action).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.geo_apply_author_match(
                                        &token,
                                        ix,
                                        Selection::Confirmed { sample, method },
                                        cx,
                                    );
                                }),
                            ))
                    };
                    let mut choice = v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(look::GAP_4))
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap(px(look::GAP_6))
                                .child(manual)
                                .child(look::settings_detail(status, p)),
                        )
                        .children(selected);
                    if link.selection == Selection::Unmatched {
                        if let Some(sample) =
                            link.guess.filter(|&sample| matching.available(ix, sample))
                        {
                            choice = choice.child(suggestion(
                                sample,
                                GeoMatchMethod::Guess,
                                "Guess",
                                "Confirm Guess",
                                "geo-confirm-guess",
                                cx,
                            ));
                        }
                        if let Some(sample) =
                            link.ai.filter(|&sample| matching.available(ix, sample))
                        {
                            choice = choice.child(suggestion(
                                sample,
                                GeoMatchMethod::Ai,
                                "AI suggests",
                                "Use Suggestion",
                                "geo-use-ai",
                                cx,
                            ));
                        }
                    }
                    row()
                        .when(ix % 2 == 1, |row| row.bg(p.ink(look::ROW_HOVER / 2.)))
                        .child(column().child(format!("{}. {}", ix + 1, info.name)))
                        .child(choice)
                }),
        );
        div()
            .w_full()
            .rounded(px(look::CONTROL_RADIUS))
            .border_1()
            .border_color(p.line)
            .text_size(px(look::small()))
            .child(header)
            .child(body)
    }

    fn geo_sample_picker(
        &self,
        preview: &AuthorPreview,
        column: usize,
        samples: &[GeoSample],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = preview.matching.rows[column].selection;
        let label = selected
            .sample()
            .map(|sample| samples[sample].gsm.clone())
            .unwrap_or_else(|| "Choose Sample".into());
        let owner = cx.entity().downgrade();
        let token = preview.token.id.clone();
        Button::new(("geo-match-sample", column))
            .small()
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                let Some(entity) = owner.upgrade() else {
                    return menu;
                };
                let geo = &entity.read(cx).start.analysis.geo;
                let (Some(study), Some(preview)) = (
                    geo.study(),
                    geo.author_preview
                        .as_ref()
                        .filter(|preview| preview.token.id == token),
                ) else {
                    return menu;
                };
                let item = |label: String, selection: Selection, checked| {
                    let owner = owner.clone();
                    let token = token.clone();
                    PopupMenuItem::new(label)
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            owner
                                .update(cx, |this, cx| {
                                    this.geo_apply_author_match(&token, column, selection, cx)
                                })
                                .ok();
                        })
                };
                study
                    .author_samples
                    .iter()
                    .enumerate()
                    .filter(|(sample, _)| preview.matching.available(column, *sample))
                    .fold(
                        menu.item(item(
                            "Leave Out".into(),
                            Selection::Omitted,
                            selected == Selection::Omitted,
                        ))
                        .separator(),
                        |menu, (sample, info)| {
                            menu.item(item(
                                sample_label(info),
                                Selection::Confirmed {
                                    sample,
                                    method: GeoMatchMethod::User,
                                },
                                selected.sample() == Some(sample),
                            ))
                        },
                    )
            })
    }

    fn geo_apply_author_match(
        &mut self,
        token: &str,
        column: usize,
        choice: Selection,
        cx: &mut Context<Self>,
    ) {
        let setup = &mut self.start.analysis;
        if setup.stage == Stage::GeoAuthorPreview
            && let Some(preview) = setup
                .geo
                .author_preview
                .as_mut()
                .filter(|preview| preview.token.id == token)
            && preview.matching.select(column, choice)
        {
            cx.notify();
        }
    }

    /// "Confirm 12 Guesses" and "Use 12 AI Suggestions", shown when more
    /// than one row could be confirmed by its own button.
    fn geo_match_all(&self, preview: &AuthorPreview, cx: &mut Context<Self>) -> Option<Div> {
        let button = |method, id, verb: &str, noun: &str| {
            let n = preview.matching.proposals(method).len();
            let token = preview.token.id.clone();
            (n > 1).then(|| {
                Button::new(id)
                    .small()
                    .label(format!("{verb} {} {noun}", count(n as u64)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.geo_confirm_all_matches(&token, method, cx)
                    }))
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
        (guesses.is_some() || ai.is_some()).then(|| {
            h_flex()
                .flex_wrap()
                .gap(px(look::GAP_8))
                .children(guesses)
                .children(ai)
        })
    }

    fn geo_confirm_all_matches(
        &mut self,
        token: &str,
        method: GeoMatchMethod,
        cx: &mut Context<Self>,
    ) {
        let setup = &mut self.start.analysis;
        if setup.stage == Stage::GeoAuthorPreview
            && let Some(preview) = setup
                .geo
                .author_preview
                .as_mut()
                .filter(|preview| preview.token.id == token)
            && preview.matching.confirm_all(method)
        {
            cx.notify();
        }
    }

    fn geo_author_to_samples(&mut self, cx: &mut Context<Self>) {
        let setup = &mut self.start.analysis;
        let geo = &mut setup.geo;
        let Some(preview) = geo
            .author_preview
            .as_ref()
            .filter(|preview| preview.usable())
        else {
            return;
        };
        let indices: Vec<_> = preview
            .matching
            .confirmed()
            .map(|(_, sample, _)| sample)
            .collect();
        if setup.stage == Stage::GeoAuthorPreview && !indices.is_empty() {
            geo.select_samples(SampleSource::Authors(indices));
            self.geo_stage(Stage::GeoSamples, cx);
        }
    }

    fn geo_check_match_agent(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let setup = &self.start.analysis;
        let geo = &setup.geo;
        let Some(preview) = geo
            .author_preview
            .as_ref()
            .filter(|preview| preview.usable() && preview.matching.needs_review)
        else {
            return;
        };
        let Some(daemon) = self.machine_daemon(&geo.host) else {
            return;
        };
        let mut kinds = if refresh {
            let MatchAgent::CanRefresh { kinds, .. } = &preview.agent else {
                return;
            };
            if setup.stage != Stage::GeoAuthorPreview {
                return;
            }
            kinds.clone()
        } else {
            vec!["codex", "claude"]
        };
        kinds.retain(|kind| !crate::agents::turned_off(kind));
        if kinds.is_empty() {
            return;
        }
        let id = preview.token.id.clone();
        let accounts = daemon.call::<Vec<AgentAccount>>(Call::ListAgentAccounts {
            refresh,
            ids: Some(kinds.iter().map(|kind| (*kind).to_owned()).collect()),
        });
        let installed = (!refresh).then(|| daemon.call::<Vec<AgentInfo>>(Call::ListAgents));
        if refresh && let Some(preview) = &mut self.start.analysis.geo.author_preview {
            preview.agent = MatchAgent::Refreshing;
            cx.notify();
        }
        cx.spawn(async move |this, cx| {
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
            this.update(cx, |this, cx| {
                if let Some(preview) = this
                    .start
                    .analysis
                    .geo
                    .author_preview
                    .as_mut()
                    .filter(|preview| preview.token.id == id)
                {
                    preview.agent = agent;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn geo_match_ai(
        &self,
        preview: &AuthorPreview,
        samples: &[GeoSample],
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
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
                    Some(
                        v_flex()
                            .gap(px(look::GAP_4))
                            .child(
                                h_flex().child(
                                    Button::new("geo-refresh-agent")
                                        .small()
                                        .label("Refresh AI Sign-In")
                                        .disabled(
                                            self.machine_daemon(&self.start.analysis.geo.host)
                                                .is_none(),
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.geo_check_match_agent(true, cx)
                                        })),
                                ),
                            )
                            .children(
                                note.as_ref()
                                    .map(|note| look::settings_detail(note.clone(), p)),
                            ),
                    )
                }
                MatchAgent::Refreshing => Some(look::settings_detail("Checking AI sign-in…", p)),
                _ => None,
            };
        };
        let provider = if agent == "codex" {
            "OpenAI"
        } else {
            "Anthropic"
        };
        Some(v_flex().gap(px(look::GAP_4))
            .child(h_flex().flex_wrap().gap(px(look::GAP_8))
                .child(Button::new("geo-suggest-matches").small().disabled(busy).label(if busy {
                    "Asking AI…"
                } else {
                    "Suggest Matches with AI"
                }).on_click(cx.listener(|this, _, _, cx| this.geo_ask_for_matches(cx))))
                .child(look::settings_detail(format!("Sends GEO sample labels and unmatched column names to {provider}, not the counts."), p)))
            .children(match &preview.ai {
                AiStatus::Failed(err) => Some(div().text_color(p.err).child(err.clone())),
                AiStatus::NoSuggestions => Some(look::settings_detail("AI didn't suggest any matches for the remaining columns.", p)),
                _ => None,
            }))
    }

    fn geo_ask_for_matches(&mut self, cx: &mut Context<Self>) {
        let setup = &self.start.analysis;
        let geo = &setup.geo;
        if setup.stage != Stage::GeoAuthorPreview {
            return;
        }
        let (Some(preview), Some(study), Some(daemon)) = (
            &geo.author_preview,
            geo.study(),
            self.machine_daemon(&geo.host),
        ) else {
            return;
        };
        let Some(agent) = preview.agent.ready() else {
            return;
        };
        if matches!(preview.ai, AiStatus::Asking) {
            return;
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
        if columns.is_empty() {
            return;
        }
        let samples: Vec<_> = study
            .author_samples
            .iter()
            .enumerate()
            .filter(|(ix, _)| !preview.matching.owners.contains_key(ix))
            .map(|(_, sample)| sample.clone())
            .collect();
        if samples.is_empty() {
            return;
        }
        let asked = daemon.call::<Vec<GeoAuthorMatch>>(Call::GeoSuggestAuthorMatches {
            agent: agent.into(),
            columns,
            samples,
        });
        let id = preview.token.id.clone();
        if let Some(preview) = &mut self.start.analysis.geo.author_preview {
            preview.ai = AiStatus::Asking;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = asked.await.map_err(geo_error);
            this.update(cx, |this, cx| {
                let geo = &mut this.start.analysis.geo;
                let Some(samples) = geo
                    .lookup
                    .as_ref()
                    .and_then(|(_, study)| study.as_ref().ok())
                    .map(|study| &study.author_samples)
                else {
                    return;
                };
                if let Some(preview) = geo
                    .author_preview
                    .as_mut()
                    .filter(|preview| preview.token.id == id)
                {
                    preview.ai = match answer {
                        Ok(suggestions) => {
                            if preview.matching.offer_ai(suggestions, samples) == 0 {
                                AiStatus::NoSuggestions
                            } else {
                                AiStatus::Idle
                            }
                        }
                        Err(err) => AiStatus::Failed(err),
                    };
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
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
