//! Set up a bulk or single-cell RNA-seq analysis from GEO on the chosen device.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use sandhill_proto::client::ClientError;
use sandhill_proto::{
    CANCELLED_ERROR, DirEntry, DiskStats, EntryKind, GEO_TITLE_GROUP, GeoAuthorChoice,
    GeoAvailability, GeoCountSource, GeoGroups, GeoKind, GeoProgress, GeoSample, GeoStage,
    GeoStudy, GeoTenx, QuickFactor, SystemStats, geo_factor, geo_group_names,
    geo_group_values_vary, geo_groups,
};

use super::*;
use crate::panes::machine::format_bytes;

#[path = "geo_authors.rs"]
mod authors;

use authors::AuthorPreview;

const POLL: Duration = Duration::from_millis(250);
const VISIBLE_SAMPLE_ROWS: usize = 8;
const DOWNLOAD_COLUMN: &str = "Download";
const LOW_SPACE: &str =
    "This would leave less than 10% of the disk free. Free up space in Resources and Storage.";

pub(super) struct GeoSetup {
    host: String,
    query: Entity<InputState>,
    looking_up: bool,
    lookup: Option<(String, Result<GeoStudy, String>)>,
    kind_override: Option<GeoKind>,
    source: SampleSource,
    labels: Vec<String>,
    kept: Vec<bool>,
    group: Option<String>,
    group_automatic: bool,
    also_use: HashSet<String>,
    combine: Option<HashSet<String>>,
    name: Entity<InputState>,
    parent: Option<String>,
    disk: Option<DiskStats>,
    disk_check: Option<Task<()>>,
    widths: Vec<f32>,
    width_size: f32,
    sample_scroll: ScrollHandle,
    sample_scroll_x: ScrollHandle,
    author_scroll: ScrollHandle,
    author_sample_files: HashMap<String, String>,
    author_choice: Option<GeoAuthorChoice>,
    author_preview: Option<AuthorPreview>,
    job: Option<Job>,
    cancelled: bool,
    _subscriptions: [Subscription; 2],
}

#[derive(Default, PartialEq, Eq)]
enum SampleSource {
    #[default]
    Ready,
    Authors(Vec<usize>),
    Tenx(Vec<TenxRow>),
}

#[derive(PartialEq, Eq)]
struct TenxRow {
    sample: usize,
    // Index into `study.tenx` when usable, `study.tenx_skipped` otherwise.
    download: Result<usize, usize>,
}

impl TenxRow {
    fn download_text<'a>(&self, study: &'a GeoStudy) -> Cow<'a, str> {
        match self.download {
            Ok(ix) => size_text(study.tenx[ix].bytes),
            Err(ix) => Cow::Borrowed(&study.tenx_skipped[ix].reason),
        }
    }
}

impl SampleSource {
    fn tenx(study: &GeoStudy) -> Self {
        let downloads: HashMap<_, _> = study
            .tenx
            .iter()
            .enumerate()
            .map(|(ix, tenx)| (tenx.gsm.as_str(), Ok(ix)))
            .chain(
                study
                    .tenx_skipped
                    .iter()
                    .enumerate()
                    .map(|(ix, skipped)| (skipped.gsm.as_str(), Err(ix))),
            )
            .collect();
        Self::Tenx(
            series_samples(study)
                .iter()
                .enumerate()
                .filter_map(|(sample, metadata)| {
                    let &download = downloads.get(metadata.gsm.as_str())?;
                    Some(TenxRow { sample, download })
                })
                .collect(),
        )
    }

    fn is_tenx(&self) -> bool {
        matches!(self, Self::Tenx(_))
    }

    fn can_keep(&self, ix: usize) -> bool {
        match self {
            Self::Tenx(rows) => rows[ix].download.is_ok(),
            _ => true,
        }
    }

    fn samples<'a>(
        &'a self,
        study: &'a GeoStudy,
    ) -> impl ExactSizeIterator<Item = &'a GeoSample> + Clone {
        let (samples, len) = match self {
            Self::Ready => (&study.samples[..], study.samples.len()),
            Self::Authors(indices) => (&study.author_samples[..], indices.len()),
            Self::Tenx(rows) => (series_samples(study), rows.len()),
        };
        (0..len).map(move |ix| {
            &samples[match self {
                Self::Ready => ix,
                Self::Authors(indices) => indices[ix],
                Self::Tenx(rows) => rows[ix].sample,
            }]
        })
    }

    fn kept_samples<'a>(
        &'a self,
        study: &'a GeoStudy,
        kept: &'a [bool],
    ) -> impl Iterator<Item = &'a GeoSample> + Clone {
        self.samples(study)
            .zip(kept)
            .enumerate()
            .filter(|(ix, (_, kept))| **kept && self.can_keep(*ix))
            .map(|(_, (sample, _))| sample)
    }

    fn additional_factors(
        &self,
        labels: &[String],
        group: Option<&str>,
        also_use: &HashSet<String>,
    ) -> Vec<String> {
        if self.is_tenx() || group.is_none() {
            return Vec::new();
        }
        labels
            .iter()
            .filter(|label| also_use.contains(*label))
            .cloned()
            .collect()
    }
}

fn series_samples(study: &GeoStudy) -> &[GeoSample] {
    if study.author_samples.is_empty() {
        &study.samples
    } else {
        &study.author_samples
    }
}

#[derive(Default)]
struct DownloadSize {
    known: u64,
    incomplete: bool,
}

impl DownloadSize {
    fn from_samples<'a>(samples: impl IntoIterator<Item = &'a GeoTenx>) -> Self {
        let mut total = Self::default();
        for sample in samples {
            if let Some(bytes) = sample.bytes {
                total.known = total.known.saturating_add(bytes);
            } else {
                total.incomplete = true;
                for bytes in sample.files.iter().filter_map(|file| file.bytes) {
                    total.known = total.known.saturating_add(bytes);
                }
            }
        }
        total
    }

    fn text(&self) -> Cow<'static, str> {
        size_text((!self.incomplete).then_some(self.known))
    }
}

fn size_text(bytes: Option<u64>) -> Cow<'static, str> {
    bytes.map_or(Cow::Borrowed("size not listed"), |bytes| {
        Cow::Owned(format_bytes(bytes))
    })
}

fn study_tenx_summary(study: &GeoStudy) -> String {
    let count = study.tenx.len();
    let samples = if count == 1 { "sample" } else { "samples" };
    let size = DownloadSize::from_samples(&study.tenx);
    format!(
        "Single-cell RNA-seq: {count} {samples} with 10x files ({})",
        size.text()
    )
}

fn leaves_too_little_space(download: u64, available: u64, total: u64) -> bool {
    available
        .checked_sub(download)
        .is_none_or(|left| left < total.div_ceil(10))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobKind {
    Preview,
    Create,
}

struct Job {
    kind: JobKind,
    id: String,
    daemon: Rc<Daemon>,
    progress: Option<GeoProgress>,
    cancelling: bool,
}

fn next_task() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "geo-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

impl Drop for GeoSetup {
    fn drop(&mut self) {
        self.abandon_authors();
    }
}

impl GeoSetup {
    pub(super) fn new(window: &mut Window, cx: &mut Context<AppWindow>) -> Self {
        let query =
            cx.new(|cx| InputState::new(window, cx).placeholder("GSE159851 or a GEO page address"));
        let name = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = [
            cx.subscribe_in(&query, window, |this, _, event, window, cx| {
                if this.start.page == Page::Analysis
                    && this.start.analysis.stage == Stage::GeoLookup
                {
                    match event {
                        InputEvent::PressEnter { .. } => this.geo_lookup(None, window, cx),
                        InputEvent::Change => cx.notify(),
                        InputEvent::Focus | InputEvent::Blur => {}
                    }
                }
            }),
            cx.subscribe(&name, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            host: LOCAL.into(),
            query,
            looking_up: false,
            lookup: None,
            kind_override: None,
            source: SampleSource::Ready,
            labels: Vec::new(),
            kept: Vec::new(),
            group: None,
            group_automatic: true,
            also_use: HashSet::new(),
            combine: None,
            name,
            parent: None,
            disk: None,
            disk_check: None,
            widths: Vec::new(),
            width_size: 0.,
            sample_scroll: ScrollHandle::new(),
            sample_scroll_x: ScrollHandle::new(),
            author_scroll: ScrollHandle::new(),
            author_sample_files: HashMap::new(),
            author_choice: None,
            author_preview: None,
            job: None,
            cancelled: false,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn is_local(&self) -> bool {
        self.host == LOCAL
    }

    fn set_host(&mut self, host: String) {
        if self.host != host && !self.looking_up && self.job.is_none() {
            self.host = host;
            self.lookup = None;
            self.kind_override = None;
            self.author_sample_files.clear();
            self.abandon_authors();
            self.clear_samples();
            self.parent = None;
        }
    }

    fn study(&self) -> Option<&GeoStudy> {
        self.lookup.as_ref()?.1.as_ref().ok()
    }

    fn abandon_authors(&mut self) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.kind == JobKind::Preview)
            && let Some(job) = self.job.take()
        {
            // `call` sends the request even when we don't need its reply.
            drop(job.daemon.call::<bool>(Call::CancelGeo { task: job.id }));
        }
        if self.author_choice.take().is_some() {
            self.cancelled = false;
        }
        self.author_preview = None;
    }

    fn clear_samples(&mut self) {
        self.source = SampleSource::Ready;
        self.labels.clear();
        self.kept.clear();
        self.group = None;
        self.group_automatic = true;
        self.also_use.clear();
        self.combine = None;
        self.disk = None;
        self.disk_check = None;
        self.widths.clear();
        self.sample_scroll.set_offset(Point::default());
        self.sample_scroll_x.set_offset(Point::default());
    }

    fn select_samples(&mut self, source: SampleSource) {
        if self.source == source && !self.kept.is_empty() {
            return;
        }
        let Some(study) = self.study() else { return };
        let kept: Vec<_> = (0..source.samples(study).len())
            .map(|ix| source.can_keep(ix))
            .collect();
        let (labels, group) = if source == SampleSource::Ready {
            (study.labels.clone(), study.suggested_group.clone())
        } else {
            let labels = source
                .samples(study)
                .flat_map(|sample| sample.characteristics.keys())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .cloned()
                .collect();
            let group = geo_groups(source.kept_samples(study, &kept))
                .suggested
                .map(str::to_owned);
            (labels, group)
        };
        self.clear_samples();
        self.source = source;
        self.kept = kept;
        self.labels = labels;
        self.group = group;
    }

    fn sample_rows(&self) -> impl Iterator<Item = &GeoSample> + Clone {
        self.study()
            .into_iter()
            .flat_map(move |study| self.source.samples(study))
    }

    fn current_lookup(&self, cx: &App) -> Option<&Result<GeoStudy, String>> {
        let (submitted, answer) = self.lookup.as_ref()?;
        let query = self.query.read(cx).value();
        (!self.looking_up && query.trim() == submitted.as_str()).then_some(answer)
    }

    fn n_kept(&self) -> usize {
        self.kept.iter().filter(|&&kept| kept).count()
    }

    fn kept_samples(&self) -> impl Iterator<Item = &GeoSample> + Clone {
        self.study()
            .into_iter()
            .flat_map(move |study| self.source.kept_samples(study, &self.kept))
    }

    fn kept_download(&self) -> DownloadSize {
        let (Some(study), SampleSource::Tenx(rows)) = (self.study(), &self.source) else {
            return DownloadSize::default();
        };
        DownloadSize::from_samples(rows.iter().zip(&self.kept).filter_map(|(row, &kept)| {
            let ix = row.download.ok()?;
            kept.then_some(&study.tenx[ix])
        }))
    }

    fn too_little_space(&self, download: &DownloadSize) -> bool {
        self.disk
            .as_ref()
            .is_some_and(|disk| leaves_too_little_space(download.known, disk.available, disk.total))
    }

    fn groups(&self) -> GeoGroups<'_> {
        geo_groups(self.kept_samples())
    }

    fn keep_sample(&mut self, index: usize, kept: bool) {
        if !self.source.can_keep(index) {
            return;
        }
        self.kept[index] = kept;
        if let Some(mut combine) = self.combine.take() {
            combine.retain(|label| geo_group_values_vary(self.kept_samples(), label));
            self.combine = Some(combine);
        } else {
            let groups = self.groups();
            if self.group_automatic {
                self.group = groups.suggested.map(str::to_owned);
            } else if self
                .group
                .as_deref()
                .is_some_and(|label| !groups.choices.contains(&label))
            {
                self.group = None;
            }
        }
        let mut also_use = std::mem::take(&mut self.also_use);
        also_use.retain(|label| {
            self.group.as_deref() != Some(label.as_str())
                && geo_group_values_vary(self.kept_samples(), label)
        });
        self.also_use = also_use;
    }

    fn combined_labels(&self) -> impl Iterator<Item = &String> {
        self.labels.iter().filter(|label| {
            self.combine
                .as_ref()
                .is_some_and(|selected| selected.contains(*label))
        })
    }

    fn compared_factor(&self, names: &HashMap<&str, &str>) -> Option<QuickFactor> {
        let samples = self
            .kept_samples()
            .map(|sample| (sample, sample.gsm.as_str()));
        if let Some(combine) = &self.combine {
            if combine.len() < 2 {
                return None;
            }
            let parts: Vec<_> = self
                .combined_labels()
                .map(|label| {
                    let names = geo_group_names(self.kept_samples(), label);
                    geo_factor(label, samples.clone(), &names)
                })
                .collect();
            QuickFactor::combine(&parts.iter().collect::<Vec<_>>())
        } else {
            self.group
                .as_deref()
                .map(|label| geo_factor(label, samples, names))
        }
    }

    fn compare_detail(factor: &QuickFactor) -> Option<String> {
        let (reference, others) = factor.levels.split_first()?;
        let mut counts = HashMap::new();
        for (_, level) in &factor.assignments {
            *counts.entry(level.as_str()).or_insert(0usize) += 1;
        }
        let sample_word = |count| if count == 1 { "sample" } else { "samples" };
        let count = counts[reference.as_str()];
        if others.is_empty() {
            return Some(format!(
                "The ticked labels make only one group: {reference} (reference, {count} {}).",
                sample_word(count)
            ));
        }
        let mut detail = String::from("Find changed genes compares ");
        for (ix, level) in others.iter().enumerate() {
            if ix > 0 {
                detail.push_str(if ix == others.len() - 1 {
                    " and "
                } else {
                    ", "
                });
            }
            let count = counts[level.as_str()];
            let _ = write!(detail, "{level} ({count} {})", sample_word(count));
        }
        let _ = write!(
            detail,
            " with {reference} (reference, {count} {}).",
            sample_word(count)
        );
        Some(detail)
    }

    pub(super) fn measure_table(&mut self, window: &Window) {
        let size = look::small();
        if self.width_size == size && !self.widths.is_empty() {
            return;
        }
        let regular = window.text_style();
        let mut bold = regular.clone();
        bold.font_weight = FontWeight::SEMIBOLD;
        let padded_width = |text: &str, header: bool| {
            let style = if header { &bold } else { &regular };
            text.lines()
                .map(|line| {
                    f32::from(
                        window
                            .text_system()
                            .layout_line(line, px(size), &[style.to_run(line.len())], None)
                            .width,
                    )
                })
                .fold(0., f32::max)
                .ceil()
                + 2. * look::GAP_8
        };
        let measure = &padded_width;
        self.widths = std::iter::once(padded_width("Keep", true))
            .chain([
                column_width(
                    "Title",
                    self.sample_rows().map(|s| s.title.as_str()),
                    measure,
                ),
                column_width("GSM", self.sample_rows().map(|s| s.gsm.as_str()), measure),
            ])
            .chain(self.labels.iter().map(|label| {
                column_width(
                    label,
                    self.sample_rows()
                        .filter_map(|s| s.characteristics.get(label).map(String::as_str)),
                    measure,
                )
            }))
            .chain(self.study().and_then(|study| {
                let SampleSource::Tenx(rows) = &self.source else {
                    return None;
                };
                Some(
                    rows.iter()
                        .fold(measure(DOWNLOAD_COLUMN, true), |width, row| {
                            width.max(measure(&row.download_text(study), false))
                        }),
                )
            }))
            .collect();
        self.width_size = size;
    }
}

fn column_width<'a>(
    label: &str,
    cells: impl Iterator<Item = &'a str>,
    measure: &impl Fn(&str, bool) -> f32,
) -> f32 {
    cells.fold(measure(label, true), |width, text| {
        width.max(measure(text, false))
    })
}

fn geo_error(err: anyhow::Error) -> String {
    match err.downcast::<ClientError>() {
        Ok(ClientError::Remote(message)) => message,
        Ok(err) => err.to_string(),
        Err(err) => format!("{err:#}"),
    }
}

fn section(title: &'static str) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(title)
}

fn geo_open_page(study: &GeoStudy) -> Button {
    let url = study.url.clone();
    Button::new("geo-open-page")
        .small()
        .label("Open GEO Page")
        .on_click(move |_, _, cx| cx.open_url(&url))
}

fn excerpt(summary: &str) -> String {
    let mut words = summary.split_whitespace();
    let mut text = words.by_ref().take(72).collect::<Vec<_>>().join(" ");
    if words.next().is_some() {
        text.push('…');
    }
    text
}

fn study_name(study: &GeoStudy) -> String {
    let title = study
        .title
        .split_whitespace()
        .take(6)
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['/', ':', '\0'], " ");
    let title = title.trim();
    if title.is_empty() {
        study.accession.clone()
    } else {
        format!("{} {title}", study.accession)
    }
}

fn sample_cell(width: f32) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .px(px(look::GAP_8))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
}

impl AppWindow {
    pub(super) fn analysis_start_geo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let geo = &mut self.start.analysis.geo;
        geo.set_host(self.start.selected_host.clone());
        geo.query.update(cx, |input, cx| input.focus(window, cx));
        self.geo_stage(Stage::GeoLookup, cx);
    }

    pub(crate) fn geo_leave_analysis(&mut self, cx: &mut Context<Self>) {
        let setup = &mut self.start.analysis;
        if setup.geo.author_choice.is_some() || setup.stage == Stage::GeoAuthors {
            // Creation can finish in the background, as it does for ready counts.
            if setup
                .geo
                .job
                .as_ref()
                .is_some_and(|job| job.kind == JobKind::Create)
            {
                return;
            }
            setup.geo.abandon_authors();
            setup.geo.clear_samples();
            self.geo_stage(Stage::GeoLookup, cx);
        }
    }

    fn geo_stage(&mut self, stage: Stage, cx: &mut Context<Self>) {
        self.start.analysis.stage = stage;
        self.start.analysis.problem = None;
        self.start.content_scroll.set_offset(Point::default());
        cx.notify();
    }

    fn geo_back(&self, stage: Stage, cx: &mut Context<Self>) -> Button {
        Button::new("geo-back")
            .small()
            .label("Back")
            .on_click(cx.listener(move |this, _, _, cx| {
                if matches!(
                    stage,
                    Stage::GeoAuthors | Stage::GeoLookup | Stage::Question
                ) {
                    let geo = &mut this.start.analysis.geo;
                    if geo.author_choice.is_some() {
                        geo.abandon_authors();
                        geo.clear_samples();
                    }
                }
                this.geo_stage(stage, cx);
            }))
    }

    fn geo_device_picker(&self, cx: &mut Context<Self>) -> Div {
        let geo = &self.start.analysis.geo;
        let hosts = self.start.hosts();
        let only_current = matches!(hosts.as_slice(), [host] if host == &geo.host);
        h_flex()
            .flex_wrap()
            .gap(px(look::GAP_6))
            .child("Download on:")
            .when(only_current, |row| row.child(host_label(&geo.host)))
            .when(!only_current, |row| {
                row.children(hosts.into_iter().enumerate().map(|(ix, host)| {
                    let selected = host == geo.host;
                    Button::new(("geo-device", ix))
                        .small()
                        .label(host_label(&host))
                        .when(selected, |button| button.primary())
                        .disabled(geo.looking_up)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start.selected_host.clone_from(&host);
                            this.start.analysis.geo.set_host(host.clone());
                            this.start.analysis.problem = None;
                            cx.notify();
                        }))
                }))
            })
    }

    fn geo_connection(&self, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let geo = &self.start.analysis.geo;
        if geo.job.is_some() || self.machine_daemon(&geo.host).is_some() {
            return None;
        }
        let row = h_flex().flex_wrap().gap(px(look::GAP_8)).child(
            div()
                .text_color(p.muted)
                .child(format!("{} isn't connected.", host_label(&geo.host))),
        );
        Some(row.when(!geo.is_local(), |row| {
            row.child(self.welcome_connection_button(
                geo.host.clone(),
                "geo-connect",
                "Connect",
                cx,
            ))
        }))
    }

    pub(super) fn geo_lookup_page(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let geo = &self.start.analysis.geo;
        let answer = geo.current_lookup(cx);
        let study = answer.and_then(|answer| answer.as_ref().ok());
        let single_cell = study.is_some_and(|study| {
            !matches!(study.availability, GeoAvailability::SuperSeries { .. })
                && geo.kind_override.unwrap_or(study.kind) == GeoKind::SingleCell
        });
        let ready = study.is_some_and(|study| {
            if single_cell {
                !study.tenx.is_empty()
            } else {
                matches!(study.availability, GeoAvailability::Ready { .. })
            }
        });
        let authors = !single_cell
            && study.is_some_and(|study| {
                !study.author_files.is_empty()
                    && !matches!(study.availability, GeoAvailability::SuperSeries { .. })
            });
        let failed = answer.is_some_and(Result::is_err);
        let connected = self.machine_daemon(&geo.host).is_some();
        let blank = geo.query.read(cx).value().trim().is_empty();
        v_flex()
            .gap(px(look::GAP_8))
            .child(section("Find the study"))
            .child(self.geo_device_picker(cx))
            .children(self.geo_connection(p, cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_8))
                    .child(
                        Input::new(&geo.query)
                            .small()
                            .w(px(look::row() * 12.))
                            .max_w_full()
                            .disabled(geo.looking_up)
                            .aria_label("GSE number or GEO page address"),
                    )
                    .child(
                        Button::new("geo-look-up")
                            .small()
                            .primary()
                            .label(if geo.looking_up {
                                "Looking Up…"
                            } else if failed {
                                "Try Again"
                            } else {
                                "Look Up"
                            })
                            .disabled(geo.looking_up || blank || !connected)
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.geo_lookup(None, window, cx)
                                }),
                            ),
                    ),
            )
            .children(answer.map(|answer| match answer {
                Ok(study) => self.geo_study(study, single_cell, p, cx),
                Err(problem) => div().text_color(p.err).child(problem.clone()),
            }))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_8))
                    .child(self.geo_back(Stage::Question, cx).disabled(geo.looking_up))
                    .when(ready, |row| {
                        row.child(
                            Button::new("geo-choose-samples")
                                .small()
                                .primary()
                                .label("Continue")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let geo = &mut this.start.analysis.geo;
                                    let source = if single_cell {
                                        let Some(study) = geo.study() else { return };
                                        SampleSource::tenx(study)
                                    } else {
                                        SampleSource::Ready
                                    };
                                    geo.select_samples(source);
                                    this.geo_stage(Stage::GeoSamples, cx)
                                })),
                        )
                    })
                    .when(authors, |row| {
                        row.child(
                            Button::new("geo-choose-authors")
                                .small()
                                .when(!ready, |button| button.primary())
                                .label(if ready {
                                    "Use the Authors' File Instead"
                                } else {
                                    "Choose the Authors' Files"
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.geo_stage(Stage::GeoAuthors, cx)
                                })),
                        )
                    }),
            )
    }

    fn geo_study(
        &self,
        study: &GeoStudy,
        single_cell: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = v_flex()
            .gap(px(look::GAP_6))
            .p(px(look::PANE_PAD_X))
            .rounded(px(look::RADIUS))
            .border_1()
            .border_color(p.line)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{}: {}", study.accession, study.title)),
            )
            .when(!study.organism.is_empty(), |d| {
                d.child(div().text_color(p.muted).child(study.organism.clone()))
            })
            .when(!study.summary.is_empty(), |d| {
                d.child(div().text_color(p.muted).child(excerpt(&study.summary)))
            })
            .when(
                !matches!(study.availability, GeoAvailability::SuperSeries { .. }),
                |card| {
                    card.child(
                        h_flex().child(
                            Button::new("geo-switch-kind")
                                .small()
                                .label(if single_cell {
                                    "Analyse as bulk"
                                } else {
                                    "Analyse as single-cell"
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let setup = &mut this.start.analysis;
                                    setup.geo.kind_override = Some(if single_cell {
                                        GeoKind::Bulk
                                    } else {
                                        GeoKind::SingleCell
                                    });
                                    setup.geo.abandon_authors();
                                    setup.geo.clear_samples();
                                    setup.geo.cancelled = false;
                                    setup.problem = None;
                                    cx.notify();
                                })),
                        ),
                    )
                },
            );
        if single_cell {
            return card
                .child(study_tenx_summary(study))
                .when(study.tenx.is_empty(), |card| {
                    card.children(study.whole_study_files.iter().map(|file| {
                        look::settings_detail(
                            format!("{} ({})", file.name, size_text(file.bytes)),
                            p,
                        )
                    }))
                    .child(
                        "The guided single-cell analysis needs one 10x output per sample for now.",
                    )
                    .child(h_flex().child(geo_open_page(study)))
                });
        }
        match &study.availability {
            GeoAvailability::Ready { genome } => card.child(format!(
                "Ready counts from GEO: {} {} ({genome}).",
                study.samples.len(),
                if study.samples.len() == 1 {
                    "sample"
                } else {
                    "samples"
                },
            )),
            GeoAvailability::NoCounts => card
                .child(if study.author_files.is_empty() {
                    "GEO has no ready counts for this study, and no authors' files that look like counts."
                } else {
                    "GEO has no ready counts for this study. You can try the authors' own files."
                })
                .child(h_flex().child(geo_open_page(study))),
            GeoAvailability::SuperSeries { parts } => card
                .child("This is a group of studies (a SuperSeries). Choose one:")
                .children(parts.iter().enumerate().map(|(ix, part)| {
                    let query = part.clone();
                    h_flex().gap(px(look::GAP_8)).child(part.clone()).child(
                        Button::new(("geo-look-up-part", ix))
                            .small()
                            .label("Look Up")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.geo_lookup(Some(&query), window, cx)
                            })),
                    )
                })),
        }
    }

    fn geo_lookup(&mut self, part: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let geo = &self.start.analysis.geo;
        if geo.looking_up || self.start.analysis.stage != Stage::GeoLookup {
            return;
        }
        let Some(daemon) = self.machine_daemon(&geo.host) else {
            return;
        };
        let geo = &mut self.start.analysis.geo;
        if let Some(part) = part {
            geo.query
                .update(cx, |input, cx| input.set_value(part, window, cx));
        }
        let query = geo.query.read(cx).value().trim().to_string();
        if query.is_empty() {
            return;
        }
        geo.author_sample_files.clear();
        geo.abandon_authors();
        geo.clear_samples();
        geo.kind_override = None;
        geo.looking_up = true;
        cx.notify();
        let lookup = daemon.call::<GeoStudy>(Call::GeoLookup {
            query: query.clone(),
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = lookup.await.map_err(geo_error);
            this.update_in(cx, |this, window, cx| {
                let geo = &mut this.start.analysis.geo;
                geo.looking_up = false;
                if let Ok(study) = &answer {
                    geo.cancelled = false;
                    geo.author_scroll.set_offset(Point::default());
                    let name = study_name(study);
                    geo.name
                        .update(cx, |input, cx| input.set_value(name, window, cx));
                }
                geo.lookup = Some((query, answer));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn geo_samples_page(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let geo = &self.start.analysis.geo;
        let Some(study) = geo.study() else {
            return v_flex().child(h_flex().child(self.geo_back(Stage::GeoLookup, cx)));
        };
        let kept = geo.n_kept();
        let back = match geo.source {
            SampleSource::Ready | SampleSource::Tenx(_) => Stage::GeoLookup,
            SampleSource::Authors(_) => Stage::GeoAuthorPreview,
        };
        let names = geo
            .group
            .as_deref()
            .map(|label| geo_group_names(geo.kept_samples(), label))
            .unwrap_or_default();
        v_flex()
            .gap(px(look::GAP_8))
            .child(section("Choose samples"))
            .child(div().text_color(p.muted).child(format!(
                "{kept} of {} samples kept for {}.",
                geo.kept.len(),
                study.accession
            )))
            .child(self.geo_sample_table(study, &names, p, cx))
            .when(geo.source.is_tenx(), |page| {
                page.child(Self::geo_download_detail(geo, &geo.kept_download(), p))
            })
            .child(self.geo_comparison_section(&names, p, cx))
            .when(study.biosample_unavailable, |page| {
                page.child(look::settings_detail(
                    "Couldn't read SRA's sample details, so the groups use GEO's labels.",
                    p,
                ))
            })
            .child(
                h_flex()
                    .gap(px(look::GAP_8))
                    .child(self.geo_back(back, cx))
                    .child(
                        Button::new("geo-name-and-place")
                            .small()
                            .primary()
                            .label("Continue")
                            .disabled(
                                kept == 0
                                    || geo.combine.as_ref().is_some_and(|labels| labels.len() < 2),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.geo_to_place(cx))),
                    ),
            )
    }

    fn geo_comparison_section(
        &self,
        names: &HashMap<&str, &str>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let geo = &self.start.analysis.geo;
        let combining = geo.combine.is_some();
        let compared = geo.compared_factor(names);
        let detail = if let Some(factor) = compared.as_ref() {
            GeoSetup::compare_detail(factor)
                .unwrap_or_else(|| "No kept samples have values for all the ticked labels.".into())
        } else if combining {
            "Tick at least two labels to combine.".into()
        } else {
            "You can make the groups in Your samples.".into()
        };
        let current = compared
            .as_ref()
            .map_or(if combining { "Combined" } else { "None" }, |factor| {
                factor.name.as_str()
            });
        let group = geo.group.as_deref();
        let checked_labels = geo.combine.as_ref().unwrap_or(&geo.also_use);
        let options: Vec<_> = geo
            .labels
            .iter()
            .enumerate()
            .filter(|(_, label)| {
                (combining || (!geo.source.is_tenx() && group.is_some()))
                    && *label != GEO_TITLE_GROUP
                    && group != Some(label.as_str())
                    && geo_group_values_vary(geo.kept_samples(), label)
            })
            .map(|(ix, label)| {
                let checked = checked_labels.contains(label);
                let id = if combining {
                    "geo-combine-label"
                } else {
                    "geo-also-use"
                };
                let label = label.clone();
                Checkbox::new((id, ix))
                    .small()
                    .accessibility_label(label.clone())
                    .checked(checked)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(look::GAP_4))
                            .child(label.clone())
                            .when(!combining, |row| {
                                let mut seen = HashSet::new();
                                let values = geo
                                    .kept_samples()
                                    .filter_map(|sample| sample.group_value(&label))
                                    .filter(|&value| seen.insert(value))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                row.child(look::settings_detail(format!("({values})"), p))
                            }),
                    )
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        let geo = &mut this.start.analysis.geo;
                        let labels = if combining {
                            let Some(labels) = &mut geo.combine else {
                                return;
                            };
                            labels
                        } else {
                            &mut geo.also_use
                        };
                        if *checked {
                            labels.insert(label.clone());
                        } else {
                            labels.remove(&label);
                        }
                        cx.notify();
                    }))
            })
            .collect();
        let section = v_flex()
            .gap(px(look::GAP_8))
            .child(section("What to compare"));
        let compare = v_flex().gap(px(look::GAP_4)).child(
            h_flex()
                .flex_wrap()
                .gap(px(look::GAP_8))
                .child("Compare:")
                .child(Self::geo_group_button(current, cx)),
        );
        let detail = look::settings_detail(detail, p);
        if combining {
            return section.child(compare.children(options).child(detail));
        }
        section
            .child(compare.child(detail))
            .when(!options.is_empty(), |section| {
                section.child(
                    v_flex()
                        .gap(px(look::GAP_4))
                        .child("Also use:")
                        .children(options)
                        .child(look::settings_detail(
                            "A ticked label becomes a second factor: Find changed genes can then \
                             compare within each of its values, take it into account, or test \
                             whether the change differs between them. You can add factors later \
                             in Your samples too.",
                            p,
                        )),
                )
            })
    }

    fn geo_group_button(current: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity().downgrade();
        Button::new("geo-group")
            .small()
            .label(current.to_owned())
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, cx| {
                let Some(entity) = owner.upgrade() else {
                    return menu;
                };
                let geo = &entity.read(cx).start.analysis.geo;
                let groups = geo.groups();
                let combining = geo.combine.is_some();
                let menu = std::iter::once(None)
                    .chain(groups.choices.into_iter().map(Some))
                    .fold(menu, |menu, label| {
                        let selected = !combining && geo.group.as_deref() == label;
                        let title = label.unwrap_or("None").to_owned();
                        let value = label.map(str::to_owned);
                        let owner = owner.clone();
                        menu.item(PopupMenuItem::new(title).checked(selected).on_click(
                            move |_, _, cx| {
                                owner
                                    .update(cx, |this, cx| {
                                        let geo = &mut this.start.analysis.geo;
                                        geo.group.clone_from(&value);
                                        geo.group_automatic = false;
                                        geo.combine = None;
                                        if let Some(label) = &geo.group {
                                            geo.also_use.remove(label);
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                            },
                        ))
                    });
                let owner = owner.clone();
                menu.item(
                    PopupMenuItem::new("Combine Labels…")
                        .checked(combining)
                        .on_click(move |_, _, cx| {
                            owner
                                .update(cx, |this, cx| {
                                    let geo = &mut this.start.analysis.geo;
                                    geo.group = None;
                                    geo.group_automatic = false;
                                    geo.combine.get_or_insert_with(HashSet::new);
                                    cx.notify();
                                })
                                .ok();
                        }),
                )
            })
    }

    fn geo_sample_table(
        &self,
        study: &GeoStudy,
        names: &HashMap<&str, &str>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let geo = &self.start.analysis.geo;
        let group = geo.group.as_deref();
        let group_width = group.map(|label| {
            let index = geo.labels.iter().position(|value| value == label);
            // The preview can only shorten the raw label (or title).
            geo.widths[index.map_or(1, |index| index + 3)].max(look::row() * 2.)
        });
        let download = match &geo.source {
            SampleSource::Tenx(rows) => Some((geo.widths[3 + geo.labels.len()], rows)),
            _ => None,
        };
        let width = geo.widths.iter().sum::<f32>() + group_width.unwrap_or_default();
        let row = || {
            h_flex()
                .h(px(look::row()))
                .flex_none()
                .border_b_1()
                .border_color(p.line)
        };
        let header = row()
            .bg(p.ink(look::ROW_HOVER))
            .font_weight(FontWeight::SEMIBOLD)
            .children(
                ["Keep", "Title", "GSM"]
                    .into_iter()
                    .zip(&geo.widths[..3])
                    .map(|(label, &width)| sample_cell(width).child(label)),
            )
            .when_some(download, |row, (width, _)| {
                row.child(sample_cell(width).child(DOWNLOAD_COLUMN))
            })
            .when_some(group_width, |row, width| {
                row.child(sample_cell(width).child("Group"))
            })
            .children(
                geo.labels
                    .iter()
                    .zip(&geo.widths[3..3 + geo.labels.len()])
                    .map(|(label, &width)| sample_cell(width).child(label.to_owned())),
            );
        let body = look::inner_scroll(
            v_flex()
                .id("geo-sample-rows")
                .max_h(px(look::row() * VISIBLE_SAMPLE_ROWS as f32)),
            &geo.sample_scroll,
        )
        .children(geo.sample_rows().enumerate().map(|(ix, sample)| {
            let usable = geo.source.can_keep(ix);
            row()
                .when(ix % 2 == 1, |row| row.bg(p.ink(look::ROW_HOVER / 2.)))
                .when(!usable, |row| row.text_color(p.muted))
                .child(
                    sample_cell(geo.widths[0]).child(
                        Checkbox::new(("geo-keep-sample", ix))
                            .small()
                            .accessibility_label(format!("Keep {}", sample.gsm))
                            .checked(usable && geo.kept[ix])
                            .disabled(!usable)
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                this.start.analysis.geo.keep_sample(ix, *checked);
                                cx.notify();
                            })),
                    ),
                )
                .child(sample_cell(geo.widths[1]).child(sample.title.clone()))
                .child(
                    sample_cell(geo.widths[2])
                        .text_color(p.muted)
                        .child(sample.gsm.clone()),
                )
                .when_some(download, |row, (width, rows)| {
                    row.child(sample_cell(width).child(rows[ix].download_text(study).into_owned()))
                })
                .when_some(group_width, |row, width| {
                    let name = group
                        .filter(|_| geo.kept[ix])
                        .and_then(|label| sample.group_value(label))
                        .map(|value| names.get(value).copied().unwrap_or(value));
                    row.child(sample_cell(width).children(name.map(str::to_owned)))
                })
                .children(
                    geo.labels
                        .iter()
                        .zip(&geo.widths[3..3 + geo.labels.len()])
                        .map(|(label, &width)| {
                            sample_cell(width).children(sample.characteristics.get(label).cloned())
                        }),
                )
        }));
        div()
            .flex_none()
            .w_full()
            .max_w(px(width + 2.))
            .rounded(px(look::CONTROL_RADIUS))
            .border_1()
            .border_color(p.line)
            .text_size(px(look::small()))
            .child(
                look::inner_scroll_x(div().id("geo-samples-table").w_full(), &geo.sample_scroll_x)
                    .child(v_flex().w(px(width)).child(header).child(body)),
            )
    }

    fn geo_to_place(&mut self, cx: &mut Context<Self>) {
        self.geo_stage(Stage::GeoPlace, cx);
        let geo = &self.start.analysis.geo;
        if geo.parent.is_some() {
            self.geo_read_disk(cx);
            return;
        }
        let host = geo.host.clone();
        let home = self
            .start
            .machines
            .get(&host)
            .and_then(|m| m.home.clone())
            .or_else(|| {
                if geo.is_local() {
                    std::env::var("HOME").ok()
                } else {
                    None
                }
            });
        let Some(home) = home else { return };
        let documents = format!("{}/Documents", home.trim_end_matches('/'));
        if geo.is_local() {
            let parent = if std::path::Path::new(&documents).is_dir() {
                documents
            } else {
                home
            };
            self.geo_parent(&host, parent, cx);
        } else if let Some(daemon) = self.machine_daemon(&host) {
            let listed = daemon.call::<Vec<DirEntry>>(Call::ListDir {
                path: home.clone(),
                sizes: false,
                marks: false,
            });
            cx.spawn(async move |this, cx| {
                let parent = if listed.await.is_ok_and(|entries| {
                    entries
                        .iter()
                        .any(|entry| entry.name == "Documents" && entry.kind == EntryKind::Dir)
                }) {
                    documents
                } else {
                    home
                };
                this.update(cx, |this, cx| {
                    if this.start.analysis.geo.parent.is_none() {
                        this.geo_parent(&host, parent, cx);
                    }
                })
                .ok();
            })
            .detach();
        } else {
            self.geo_parent(&host, home, cx);
        }
    }

    fn geo_download_detail(geo: &GeoSetup, download: &DownloadSize, p: &Palette) -> Div {
        let kept = geo.n_kept();
        let samples = if kept == 1 { "sample" } else { "samples" };
        let mut text = format!("Download: {} for {kept} {samples}.", download.text());
        if geo.parent.is_some() {
            let host = host_label(&geo.host);
            if geo.disk_check.is_some() {
                let _ = write!(text, " Checking free space on {host}…");
            } else {
                let free = geo
                    .disk
                    .as_ref()
                    .map_or(Cow::Borrowed("unavailable"), |disk| {
                        Cow::Owned(format_bytes(disk.available))
                    });
                let _ = write!(text, " Free on {host}: {free}.");
            }
        }
        look::settings_detail(text, p)
    }

    pub(super) fn geo_place_page(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let geo = &self.start.analysis.geo;
        let creating = geo.job.is_some();
        let connected = self.machine_daemon(&geo.host).is_some();
        let blank = geo.name.read(cx).value().trim().is_empty();
        let authors = matches!(geo.source, SampleSource::Authors(_));
        let download = geo.source.is_tenx().then(|| geo.kept_download());
        let low_space = download
            .as_ref()
            .is_some_and(|download| geo.too_little_space(download));
        v_flex()
            .gap(px(look::GAP_8))
            .child(section("Name and place"))
            .child(look::settings_detail(
                if authors {
                    "Sandhill saves the matched counts and GEO sample information in data/."
                } else {
                    "Sandhill downloads the GEO files into data/ in the new analysis folder."
                },
                p,
            ))
            .child(format!("Device: {}", host_label(&geo.host)))
            .children(self.geo_connection(p, cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_8))
                    .child("Name")
                    .child(
                        Input::new(&geo.name)
                            .small()
                            .w(px(look::row() * 14.))
                            .max_w_full()
                            .disabled(creating)
                            .aria_label("Analysis name"),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_8))
                    .child("Goes in")
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(if geo.parent.is_some() {
                                p.text
                            } else {
                                p.muted
                            })
                            .child(
                                geo.parent
                                    .clone()
                                    .unwrap_or_else(|| "No folder chosen".into()),
                            ),
                    )
                    .child(
                        Button::new("geo-change-parent")
                            .small()
                            .label("Change…")
                            .disabled(creating || !connected)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.geo_choose_parent(window, cx)
                            })),
                    ),
            )
            .when_some(download.as_ref(), |page, download| {
                page.child(Self::geo_download_detail(geo, download, p))
            })
            .when(low_space, |page| {
                page.child(div().text_color(p.err).child(LOW_SPACE))
            })
            .when_some(geo.job.as_ref(), |page, job| {
                page.child(self.geo_progress(job, p, cx))
            })
            .when(!creating, |page| {
                page.when(geo.cancelled, |page| {
                    page.child(look::settings_detail(
                        if authors {
                            "Creation cancelled."
                        } else {
                            "Download cancelled."
                        },
                        p,
                    ))
                })
                .child(
                    h_flex()
                        .gap(px(look::GAP_8))
                        .child(self.geo_back(Stage::GeoSamples, cx))
                        .child(
                            Button::new("geo-create")
                                .small()
                                .primary()
                                .label("Create")
                                .disabled(
                                    !connected
                                        || blank
                                        || geo.parent.is_none()
                                        || geo.disk_check.is_some()
                                        || low_space,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.geo_create(cx))),
                        ),
                )
            })
    }

    fn geo_choose_parent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let geo = &self.start.analysis.geo;
        if geo.is_local() {
            let picked = choose_local_path("Put It Here", false, true, cx);
            cx.spawn(async move |this, cx| {
                if let Some(path) = picked.await {
                    this.update(cx, |this, cx| this.geo_parent(LOCAL, path, cx))
                        .ok();
                }
            })
            .detach();
            return;
        }
        let host = geo.host.clone();
        let Some(daemon) = self.machine_daemon(&host) else {
            return;
        };
        let parent = geo.parent.clone();
        let dialog = cx.new(|cx| {
            FolderDialog::new(
                daemon,
                format!("Put It Here on {}", host_label(&host)).into(),
                "Choose".into(),
                parent,
                Vec::new(),
                window,
                cx,
            )
        });
        self.start.folder_subscription = Some(cx.subscribe_in(
            &dialog,
            window,
            move |this, _, event: &FolderDialogDone, window, cx| {
                this.start.close_dialogs(window, cx);
                if let Some(path) = event.0.clone() {
                    this.geo_parent(&host, path, cx);
                }
                cx.notify();
            },
        ));
        self.start.folder_dialog = Some(dialog);
        cx.notify();
    }

    fn geo_parent(&mut self, host: &str, path: String, cx: &mut Context<Self>) {
        let setup = &mut self.start.analysis;
        if setup.stage == Stage::GeoPlace && setup.geo.host == host && setup.geo.job.is_none() {
            setup.geo.parent = Some(path);
            setup.problem = None;
            self.geo_read_disk(cx);
            cx.notify();
        }
    }

    fn geo_read_disk(&mut self, cx: &mut Context<Self>) {
        let geo = &mut self.start.analysis.geo;
        geo.disk = None;
        geo.disk_check = None;
        if !geo.source.is_tenx() {
            return;
        }
        let geo = &self.start.analysis.geo;
        let (Some(daemon), Some(parent)) = (self.machine_daemon(&geo.host), geo.parent.clone())
        else {
            return;
        };
        let stats = daemon.call::<SystemStats>(Call::SystemStats { path: Some(parent) });
        self.start.analysis.geo.disk_check = Some(cx.spawn(async move |this, cx| {
            let disk = stats.await.ok().and_then(|stats| stats.disk);
            this.update(cx, |this, cx| {
                let geo = &mut this.start.analysis.geo;
                geo.disk = disk;
                geo.disk_check = None;
                cx.notify();
            })
            .ok();
        }));
    }

    fn geo_create(&mut self, cx: &mut Context<Self>) {
        let geo = &self.start.analysis.geo;
        if self.start.analysis.stage != Stage::GeoPlace
            || geo.job.is_some()
            || geo.disk_check.is_some()
            || (geo.source.is_tenx() && geo.too_little_space(&geo.kept_download()))
        {
            return;
        }
        let (Some(daemon), Some(study), Some(parent)) =
            (self.machine_daemon(&geo.host), geo.study(), &geo.parent)
        else {
            return;
        };
        let name = geo.name.read(cx).value().trim().to_owned();
        let samples: Vec<_> = geo
            .kept_samples()
            .map(|sample| sample.gsm.clone())
            .collect();
        if name.is_empty() || samples.is_empty() {
            return;
        }
        let (source, preview_token) = match geo.source {
            SampleSource::Ready => (GeoCountSource::Ready, None),
            SampleSource::Tenx(_) => (GeoCountSource::Tenx, None),
            SampleSource::Authors(_) => {
                let Some(preview) = &geo.author_preview else {
                    return;
                };
                (
                    preview.count_source(&study.author_samples),
                    Some(preview.token.clone()),
                )
            }
        };
        let id = next_task();
        let host = geo.host.clone();
        let created = daemon.call::<String>(Call::GuidedCreateGeo {
            accession: study.accession.clone(),
            parent: parent.clone(),
            name,
            samples,
            group: geo.group.clone(),
            also_use: geo.source.additional_factors(
                &geo.labels,
                geo.group.as_deref(),
                &geo.also_use,
            ),
            combine: geo.combined_labels().cloned().collect(),
            task: id.clone(),
            source,
        });
        let setup = &mut self.start.analysis;
        setup.geo.job = Some(Job {
            kind: JobKind::Create,
            id: id.clone(),
            daemon: daemon.clone(),
            progress: None,
            cancelling: false,
        });
        setup.geo.cancelled = false;
        setup.problem = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let created = created.await.map_err(geo_error);
            if created.is_ok()
                && let Some(token) = preview_token
            {
                token.consumed();
            }
            this.update(cx, |this, cx| {
                let setup = &mut this.start.analysis;
                setup.geo.job = None;
                setup.problem = None;
                match created {
                    Ok(path) => {
                        setup.stage = Stage::Question;
                        setup.geo.abandon_authors();
                        setup.geo.clear_samples();
                        setup.geo.lookup = None;
                        setup.geo.parent = None;
                        cx.defer(move |cx| crate::shell::app_window::open_in_main(host, path, cx));
                    }
                    Err(err) if err.starts_with(CANCELLED_ERROR) => setup.geo.cancelled = true,
                    Err(err) => setup.problem = Some(err),
                }
                if this.start.page != Page::Analysis {
                    this.geo_leave_analysis(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        self.geo_poll_job(id, daemon, cx);
    }

    fn geo_poll_job(&self, id: String, daemon: Rc<Daemon>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let running = this
                    .update(cx, |this, _| {
                        this.start
                            .analysis
                            .geo
                            .job
                            .as_ref()
                            .is_some_and(|job| job.id == id)
                    })
                    .unwrap_or(false);
                if !running {
                    break;
                }
                let Ok(Some(progress)) = daemon
                    .call::<Option<GeoProgress>>(Call::GeoProgress { task: id.clone() })
                    .await
                else {
                    continue;
                };
                this.update(cx, |this, cx| {
                    if let Some(job) = &mut this.start.analysis.geo.job
                        && job.id == id
                        && job.progress != Some(progress)
                    {
                        job.progress = Some(progress);
                        cx.notify();
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn geo_progress(&self, job: &Job, p: &Palette, cx: &mut Context<Self>) -> Div {
        let stage = match job.progress.as_ref().map(|p| &p.stage) {
            None | Some(GeoStage::LookingUp) => "Checking GEO",
            Some(GeoStage::Counts) => "Downloading counts",
            Some(GeoStage::Matrix) => "Downloading sample information",
            Some(GeoStage::Annotation) => "Downloading gene annotation",
            Some(GeoStage::Reading) => "Reading the authors' counts",
            Some(GeoStage::Files) => "Downloading file",
            Some(GeoStage::Creating) => "Creating the analysis",
        };
        let stage = match job.progress {
            Some(GeoProgress {
                stage: GeoStage::Files,
                file: Some([file, count]),
                ..
            }) => format!("{stage} {file} of {count}…"),
            _ => format!("{stage}…"),
        };
        let row = h_flex().flex_wrap().gap(px(look::GAP_8));
        row.child(div().text_color(p.muted).child(stage))
            .when_some(job.progress.as_ref(), |row, progress| {
                if let Some(total) = progress.total.filter(|&total| total > 0) {
                    let share = (progress.done as f32 / total as f32).clamp(0., 1.);
                    let percent = share * 100.;
                    let detail = if progress.stage == GeoStage::Files {
                        format!(
                            "{} of {} ({percent:.0}%)",
                            format_bytes(progress.done),
                            format_bytes(total)
                        )
                    } else {
                        format!("{percent:.0}%")
                    };
                    row.child(
                        div()
                            .w(px(look::row() * 5.))
                            .h(px(look::GAP_4))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(p.ink(look::ROW_HOVER))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(share))
                                    .rounded_full()
                                    .bg(p.accent),
                            ),
                    )
                    .child(look::settings_detail(detail, p))
                } else if progress.done > 0 {
                    row.child(look::settings_detail(format_bytes(progress.done), p))
                } else {
                    row
                }
            })
            .child(
                Button::new("geo-cancel")
                    .small()
                    .label(if job.cancelling {
                        "Cancelling…"
                    } else {
                        "Cancel"
                    })
                    // A progress reply confirms the daemon has registered this task.
                    .disabled(job.cancelling || job.progress.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.geo_cancel(cx))),
            )
    }

    fn geo_cancel(&mut self, cx: &mut Context<Self>) {
        let setup = &mut self.start.analysis;
        let Some(job) = setup
            .geo
            .job
            .as_mut()
            .filter(|job| !job.cancelling && job.progress.is_some())
        else {
            return;
        };
        job.cancelling = true;
        setup.problem = None;
        let id = job.id.clone();
        let cancelled = job
            .daemon
            .call::<bool>(Call::CancelGeo { task: id.clone() });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = cancelled.await;
            if matches!(answer, Ok(true)) {
                return;
            }
            this.update(cx, |this, cx| {
                let setup = &mut this.start.analysis;
                if let Some(job) = &mut setup.geo.job
                    && job.id == id
                {
                    job.cancelling = false;
                    if let Err(err) = answer {
                        setup.problem = Some(format!("Could not cancel the GEO task: {err:#}"));
                    }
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
    use std::collections::HashSet;

    use sandhill_proto::{
        GeoAuthorFile, GeoAvailability, GeoKind, GeoSample, GeoSkipped, GeoStudy, GeoTenx,
    };

    use super::{DownloadSize, SampleSource, leaves_too_little_space, study_tenx_summary};

    fn sample(gsm: &str) -> GeoSample {
        GeoSample {
            gsm: gsm.into(),
            title: gsm.into(),
            characteristics: Default::default(),
        }
    }

    fn study() -> GeoStudy {
        GeoStudy {
            accession: "GSE1".into(),
            url: String::new(),
            title: String::new(),
            organism: String::new(),
            summary: String::new(),
            samples: vec![sample("GSM1")],
            labels: Vec::new(),
            suggested_group: None,
            biosample_unavailable: false,
            availability: GeoAvailability::Ready {
                genome: "human".into(),
            },
            author_files: Vec::new(),
            author_samples: vec![sample("GSM1"), sample("GSM2"), sample("GSM3")],
            kind: GeoKind::SingleCell,
            tenx: vec![
                GeoTenx {
                    gsm: "GSM1".into(),
                    files: Vec::new(),
                    bytes: Some(1_288_490_189),
                },
                GeoTenx {
                    gsm: "GSM3".into(),
                    files: Vec::new(),
                    bytes: Some(1_288_490_189),
                },
            ],
            tenx_skipped: vec![GeoSkipped {
                gsm: "GSM2".into(),
                reason: "Only a raw matrix.".into(),
            }],
            whole_study_files: Vec::new(),
        }
    }

    #[test]
    fn tenx_summary_sums_known_sizes_and_names_unknown_totals() {
        let mut study = study();
        assert_eq!(
            study_tenx_summary(&study),
            "Single-cell RNA-seq: 2 samples with 10x files (2.4 GB)"
        );
        study.tenx[1].bytes = None;
        study.tenx[1].files.push(GeoAuthorFile {
            name: "barcodes.tsv.gz".into(),
            url: String::new(),
            bytes: Some(1_024),
            gsm: None,
        });
        assert_eq!(
            study_tenx_summary(&study),
            "Single-cell RNA-seq: 2 samples with 10x files (size not listed)"
        );
        assert_eq!(DownloadSize::from_samples(&study.tenx).known, 1_288_491_213);
    }

    #[test]
    fn disk_reserve_accepts_exactly_ten_percent_but_not_less() {
        assert!(!leaves_too_little_space(20, 30, 100));
        assert!(leaves_too_little_space(21, 30, 100));
        assert!(leaves_too_little_space(31, 30, 100));
        assert!(!leaves_too_little_space(20, 31, 101));
        assert!(leaves_too_little_space(20, 30, 101));
    }

    #[test]
    fn tenx_request_keeps_only_selected_samples_with_usable_files() {
        let study = study();
        let source = SampleSource::tenx(&study);
        assert_eq!(
            source
                .samples(&study)
                .map(|sample| sample.gsm.as_str())
                .collect::<Vec<_>>(),
            ["GSM1", "GSM2", "GSM3"]
        );
        assert!(!source.can_keep(1));
        let SampleSource::Tenx(rows) = &source else {
            panic!("expected 10x rows");
        };
        assert_eq!(rows[1].download_text(&study), "Only a raw matrix.");
        assert_eq!(
            source
                .kept_samples(&study, &[false, true, true])
                .map(|sample| sample.gsm.as_str())
                .collect::<Vec<_>>(),
            ["GSM3"]
        );
    }

    #[test]
    fn tenx_request_sends_no_additional_factors() {
        let study = study();
        let source = SampleSource::tenx(&study);
        let labels = ["sex".to_owned()];
        let also_use = HashSet::from(labels.clone());
        assert!(
            source
                .additional_factors(&labels, Some("condition"), &also_use)
                .is_empty()
        );
        assert_eq!(
            SampleSource::Ready.additional_factors(&labels, Some("condition"), &also_use),
            labels
        );
    }
}
