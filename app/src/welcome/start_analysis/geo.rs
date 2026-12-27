//! Start an Analysis → A study in GEO: set up a bulk or single-cell RNA-seq
//! analysis from a GEO study on the chosen device, as today's app does
//! (`app/src/welcome/start_screen/start_analysis/geo.rs`;
//! `docs/design/geo-bulk-plan.md`, `geo-author-counts-plan.md`,
//! `geo-factors-plan.md`, `your-samples-plan.md`, `geo-single-cell-plan.md`;
//! `docs/decisions/window.md`, A study in GEO).
//!
//! The stages: find the study, then (for the authors' own files) choose
//! and preview them and match their columns, choose the samples and what to
//! compare, then the name and place, and Create. The daemon looks up GEO,
//! downloads (retrying once after NCBI's brief refusals) and makes the
//! analysis; this module draws the stages and keeps their state.
//!
//! The Start an Analysis page calls [`start`] from "A study in GEO", shows
//! [`section`] while [`active`], and leaves the "needs a few things" line
//! out when [`on_server`].

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;

use crate::quick::guided::count;
use sandhill_proto::client::ClientError;
use sandhill_proto::{
    CANCELLED_ERROR, Call, DirEntry, DiskStats, EntryKind, GeoAuthorChoice, GeoCountSource,
    GeoGroups, GeoKind, GeoProgress, GeoSample, GeoStudy, GeoTenx, GuidedLanguage, QuickFactor,
    SystemStats, geo_factor, geo_group_names, geo_group_values_vary, geo_groups,
};

use super::super::Welcome;
use crate::daemon::Daemon;

#[path = "geo_authors.rs"]
mod authors;
#[path = "geo_checks.rs"]
pub mod checks;
#[path = "geo_view.rs"]
mod view;

use authors::AuthorPreview;

const POLL: Duration = Duration::from_millis(250);
/// The sample table's rows show about this many before they scroll.
const VISIBLE_SAMPLE_ROWS: usize = 8;
const DOWNLOAD_COLUMN: &str = "Download";
const LOW_SPACE: &str =
    "This would leave less than 10% of the disk free. Free up space in Resources and Storage.";

/// The GEO stages of Start an Analysis; `Off` while the page shows its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Off,
    Lookup,
    Authors,
    AuthorPreview,
    Samples,
    Place,
}

/// A pop-up menu over the GEO stages, where it was pressed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GeoMenu {
    /// What to compare.
    Group(Point<Points>),
    /// The sample a count column is matched to.
    Sample(usize, Point<Points>),
    /// The file chosen for a sample with several.
    File(String, Point<Points>),
}

/// The GEO part's state, kept on Welcome while it is open. Its fields
/// change together through [`Geo::write`], which redraws the stages.
#[derive(Clone, Copy)]
pub struct Geo {
    tick: Signal<u64>,
    data: Stored<GeoData>,
    /// The GSE number or GEO page address typed.
    pub query: Signal<String>,
    /// The analysis's name, which is its folder's too.
    pub name: Signal<String>,
    menu: Signal<Option<GeoMenu>>,
    /// The owner its downloads and look-ups run under: a task ends with
    /// its owner, and the page that starts one is drawn again at once.
    owner: Owner,
}

impl Default for Geo {
    fn default() -> Self {
        Self::new()
    }
}

impl Geo {
    pub fn new() -> Self {
        Geo {
            tick: signal(0),
            data: stored(GeoData::default()),
            query: signal(String::new()),
            name: signal(String::new()),
            menu: signal(None),
            owner: nsh_core::element::create_root(|| ()).0,
        }
    }

    /// Runs `future` until it ends, whatever is drawn meanwhile.
    fn spawn(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.owner.run(|| {
            spawn(future);
        });
    }

    /// `f` of the state, subscribing the drawing that calls it.
    fn read<R>(&self, f: impl FnOnce(&GeoData) -> R) -> R {
        let _ = self.tick.get();
        self.data.with(|d| f(d))
    }

    /// `f` of the state without subscribing.
    fn peek<R>(&self, f: impl FnOnce(&GeoData) -> R) -> R {
        self.data.with(|d| f(d))
    }

    /// Changes the state and redraws the stages.
    fn write<R>(&self, f: impl FnOnce(&mut GeoData) -> R) -> R {
        let r = self.data.with(f);
        self.tick.update(|t| *t += 1);
        r
    }

    pub fn stage(&self) -> Stage {
        self.read(|d| d.stage)
    }
}

#[derive(Default)]
pub(crate) struct GeoData {
    stage: Stage,
    host: String,
    /// A single-cell study's Work in row: R (at first) or Python.
    language: GuidedLanguage,
    looking_up: bool,
    /// The query submitted, and GEO's answer.
    lookup: Option<(String, Result<GeoStudy, String>)>,
    kind_override: Option<GeoKind>,
    source: SampleSource,
    labels: Vec<String>,
    kept: Vec<bool>,
    group: Option<String>,
    group_automatic: bool,
    also_use: HashSet<String>,
    combine: Option<HashSet<String>>,
    parent: Option<String>,
    disk: Option<DiskStats>,
    /// A free-space reading under way, by its number (a newer one wins).
    disk_check: Option<u64>,
    widths: Vec<f32>,
    width_size: f32,
    author_sample_files: HashMap<String, String>,
    author_choice: Option<GeoAuthorChoice>,
    author_preview: Option<AuthorPreview>,
    job: Option<Job>,
    cancelled: bool,
    problem: Option<String>,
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
        Cow::Owned(crate::units::file_size(bytes))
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

fn next_disk_check() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl GeoData {
    fn is_local(&self) -> bool {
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

    /// The study shows as single-cell, with 10x files to work from: its
    /// card asks Work in R or Python.
    fn asks_language(&self) -> bool {
        self.study()
            .is_some_and(|study| shows_single_cell(self, study) && !study.tenx.is_empty())
    }

    /// The language the analysis is made in: the Work in row's choice for
    /// a single-cell study's 10x files, else R.
    fn language_made(&self) -> GuidedLanguage {
        if self.source.is_tenx() {
            self.language
        } else {
            GuidedLanguage::R
        }
    }

    /// Lets go of the authors' preview, cancelling its reading on the device.
    fn abandon_authors(&mut self) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.kind == JobKind::Preview)
            && let Some(job) = self.job.take()
        {
            job.daemon.fire(Call::CancelGeo { task: job.id });
        }
        if self.author_choice.take().is_some() {
            self.cancelled = false;
        }
        // The preview's token discards the device's copy as it goes.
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
                .collect::<BTreeSet<_>>()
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

    /// GEO's answer, while the field still says what was looked up.
    fn current_lookup(&self, query: &str) -> Option<&Result<GeoStudy, String>> {
        let (submitted, answer) = self.lookup.as_ref()?;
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
        if !self.source.can_keep(index) || index >= self.kept.len() {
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

    /// Compare: a label, or None (the groups are made in Your samples).
    fn choose_group(&mut self, label: Option<String>) {
        self.group = label;
        self.group_automatic = false;
        self.combine = None;
        if let Some(label) = &self.group {
            self.also_use.remove(label);
        }
    }

    /// Compare → Combine Labels….
    fn start_combining(&mut self) {
        self.group = None;
        self.group_automatic = false;
        self.combine.get_or_insert_with(HashSet::new);
    }

    /// A tick of Also use, or of the labels to combine while combining.
    fn tick_label(&mut self, label: &str, on: bool) {
        let labels = match &mut self.combine {
            Some(labels) => labels,
            None => &mut self.also_use,
        };
        if on {
            labels.insert(label.to_owned());
        } else {
            labels.remove(label);
        }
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

    /// The group names Compare's label gives, from GEO's source names and
    /// SRA's BioSample when they split the samples the same way.
    fn names(&self) -> HashMap<&str, &str> {
        self.group
            .as_deref()
            .map(|label| geo_group_names(self.kept_samples(), label))
            .unwrap_or_default()
    }

    /// Continue from the samples: something kept, and two labels ticked
    /// when combining.
    fn samples_ready(&self) -> bool {
        self.n_kept() > 0 && !self.combine.as_ref().is_some_and(|labels| labels.len() < 2)
    }
}

/// The grey sentence under Compare: the groups, their sizes and the
/// reference.
fn compare_detail(factor: &QuickFactor) -> Option<String> {
    let (reference, others) = factor.levels.split_first()?;
    let mut counts = HashMap::new();
    for (_, level) in &factor.assignments {
        *counts.entry(level.as_str()).or_insert(0usize) += 1;
    }
    let sample_word = |count| if count == 1 { "sample" } else { "samples" };
    let count = counts.get(reference.as_str()).copied().unwrap_or(0);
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
        let count = counts.get(level.as_str()).copied().unwrap_or(0);
        let _ = write!(detail, "{level} ({count} {})", sample_word(count));
    }
    let _ = write!(
        detail,
        " with {reference} (reference, {count} {}).",
        sample_word(count)
    );
    Some(detail)
}

fn geo_error(err: anyhow::Error) -> String {
    match err.downcast::<ClientError>() {
        Ok(ClientError::Remote(message)) => message,
        Ok(err) => err.to_string(),
        Err(err) => format!("{err:#}"),
    }
}

/// The first 72 words of the study's summary.
fn excerpt(summary: &str) -> String {
    let mut words = summary.split_whitespace();
    let mut text = words.by_ref().take(72).collect::<Vec<_>>().join(" ");
    if words.next().is_some() {
        text.push('…');
    }
    text
}

/// The analysis's first name: the study number and its title's first words.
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

// ---- The page's entry points ---------------------------------------------

/// Start an Analysis → A study in GEO: the first stage, on the device
/// selected in Welcome.
pub fn start(w: &Welcome) {
    let geo = w.geo;
    let host = w.selected_host.get_untracked();
    geo.write(|d| {
        if d.host.is_empty() {
            d.host = LOCAL.into();
        }
        d.set_host(host);
    });
    set_stage(w, Stage::Lookup);
}

/// Whether a GEO stage shows (reactive).
pub fn active() -> bool {
    // The app's list of devices holds the study's state, which outlasts
    // Welcome's window.
    crate::devices::devices().geo.stage() != Stage::Off
}

/// Whether the GEO part works on a server, where this Mac's R and Python
/// don't matter.
pub fn on_server() -> bool {
    crate::devices::devices()
        .geo
        .read(|d| d.stage != Stage::Off && !d.is_local())
}

/// The GEO stages, drawn under Start an Analysis's title.
pub fn section(w: &Welcome) -> AnyElement {
    view::section(w)
}

/// Welcome left Start an Analysis: an authors' preview is let go (its copy
/// on the device discarded), unless a Create from it is still running.
pub fn leave(w: &Welcome) {
    let geo = w.geo;
    let authors = geo.peek(|d| d.author_choice.is_some() || d.stage == Stage::Authors);
    if !authors {
        return;
    }
    let creating = geo.peek(|d| d.job.as_ref().is_some_and(|j| j.kind == JobKind::Create));
    if creating {
        return;
    }
    geo.write(|d| {
        d.abandon_authors();
        d.clear_samples();
    });
    set_stage(w, Stage::Lookup);
}

fn set_stage(w: &Welcome, stage: Stage) {
    w.geo.menu.set(None);
    w.geo.write(|d| {
        d.stage = stage;
        d.problem = None;
    });
    w.scroll_to_top();
}

/// Back: to an earlier stage, or out of GEO (`Off`).
fn back(w: &Welcome, stage: Stage) {
    if matches!(stage, Stage::Authors | Stage::Lookup | Stage::Off) {
        w.geo.write(|d| {
            if d.author_choice.is_some() {
                d.abandon_authors();
                d.clear_samples();
            }
        });
    }
    set_stage(w, stage);
}

// ---- Actions -------------------------------------------------------------

/// The device GEO downloads on.
fn choose_host(w: &Welcome, host: String) {
    w.selected_host.set(host.clone());
    w.geo.write(|d| {
        d.set_host(host);
        d.problem = None;
    });
}

/// Look Up (or a SuperSeries part's Look Up, with its number).
fn lookup(w: &Welcome, part: Option<&str>) {
    let geo = w.geo;
    let (busy, stage, host) = geo.peek(|d| (d.looking_up, d.stage, d.host.clone()));
    if busy || stage != Stage::Lookup {
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    if let Some(part) = part {
        geo.query.set(part.to_owned());
    }
    let query = geo.query.get_untracked().trim().to_string();
    if query.is_empty() {
        return;
    }
    geo.write(|d| {
        d.author_sample_files.clear();
        d.abandon_authors();
        d.clear_samples();
        d.kind_override = None;
        d.looking_up = true;
    });
    let lookup = daemon.call::<GeoStudy>(Call::GeoLookup {
        query: query.clone(),
    });
    let w = w.clone();
    geo.spawn(async move {
        let answer = lookup.await.map_err(geo_error);
        if let Ok(study) = &answer {
            geo.name.set(study_name(study));
        }
        let asks = geo.write(|d| {
            d.looking_up = false;
            if answer.is_ok() {
                d.cancelled = false;
            }
            d.lookup = Some((query, answer));
            d.asks_language()
        });
        if asks {
            w.omicverse_check(&host, false);
        }
    });
}

/// The Work in row's R or Python; Python reads what the device has for
/// it, if it wasn't read yet.
fn choose_language(w: &Welcome, language: GuidedLanguage) {
    let host = w.geo.write(|d| {
        d.language = language;
        d.host.clone()
    });
    if language == GuidedLanguage::Python {
        w.omicverse_check(&host, false);
    }
}

/// The study card's switch: Analyse as single-cell, or as bulk.
fn switch_kind(w: &Welcome, single_cell: bool) {
    let (asks, host) = w.geo.write(|d| {
        d.kind_override = Some(if single_cell {
            GeoKind::Bulk
        } else {
            GeoKind::SingleCell
        });
        d.language = GuidedLanguage::R;
        d.abandon_authors();
        d.clear_samples();
        d.cancelled = false;
        d.problem = None;
        (d.asks_language(), d.host.clone())
    });
    if asks {
        w.omicverse_check(&host, false);
    }
}

/// Whether the study shows as single-cell: GEO's label, unless switched.
fn shows_single_cell(d: &GeoData, study: &GeoStudy) -> bool {
    !matches!(
        study.availability,
        sandhill_proto::GeoAvailability::SuperSeries { .. }
    ) && d.kind_override.unwrap_or(study.kind) == GeoKind::SingleCell
}

/// The lookup's Continue: GEO's ready counts, or each sample's 10x files.
fn continue_to_samples(w: &Welcome) {
    let started = w.geo.write(|d| {
        let Some(study) = d.study() else {
            return false;
        };
        let source = if shows_single_cell(d, study) {
            SampleSource::tenx(study)
        } else {
            SampleSource::Ready
        };
        d.select_samples(source);
        true
    });
    if started {
        set_stage(w, Stage::Samples);
    }
}

/// The samples' Continue: the name and place, in Documents at first.
fn to_place(w: &Welcome) {
    let geo = w.geo;
    if !geo.peek(GeoData::samples_ready) {
        return;
    }
    set_stage(w, Stage::Place);
    let (parent, host, local) = geo.peek(|d| (d.parent.clone(), d.host.clone(), d.is_local()));
    if parent.is_some() {
        read_disk(w);
        return;
    }
    let home = w
        .machine(&host)
        .and_then(|m| m.home)
        .or_else(|| local.then(|| std::env::var("HOME").ok()).flatten());
    let Some(home) = home else { return };
    let documents = format!("{}/Documents", home.trim_end_matches('/'));
    if local {
        let parent = if std::path::Path::new(&documents).is_dir() {
            documents
        } else {
            home
        };
        set_parent(w, &host, parent);
    } else if let Some(daemon) = w.daemon(&host) {
        let listed = daemon.call::<Vec<DirEntry>>(Call::ListDir {
            path: home.clone(),
            sizes: false,
            marks: false,
        });
        let (w, geo) = (w.clone(), w.geo);
        geo.spawn(async move {
            let parent = if listed.await.is_ok_and(|entries| {
                entries
                    .iter()
                    .any(|entry| entry.name == "Documents" && entry.kind == EntryKind::Dir)
            }) {
                documents
            } else {
                home
            };
            if w.geo.peek(|d| d.parent.is_none()) {
                set_parent(&w, &host, parent);
            }
        });
    } else {
        set_parent(w, &host, home);
    }
}

/// Change…: this Mac's folder window, or Sandhill's chooser on a server.
fn choose_parent(w: &Welcome) {
    let (host, parent, local) = w
        .geo
        .peek(|d| (d.host.clone(), d.parent.clone(), d.is_local()));
    if local {
        let (w, geo) = (w.clone(), w.geo);
        geo.spawn(async move {
            let mut dialog = crate::checks::OpenDialog::folders().button_label("Put It Here");
            if let Some(parent) = parent {
                dialog = dialog.directory(parent);
            }
            match crate::checks::pick_paths(dialog).await {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        set_parent(&w, LOCAL, path.to_string_lossy().into_owned());
                    }
                }
                Ok(None) => {}
                Err(err) => w.geo.write(|d| {
                    d.problem = Some(format!("Could not show the folder dialog: {err}"));
                }),
            }
        });
        return;
    }
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let chosen = w.clone();
    let dialog = super::super::folder_dialog::FolderDialog::new(
        daemon,
        format!("Put It Here on {}", super::super::host_label(&host)),
        "Choose".into(),
        parent,
        Vec::new(),
        Rc::new(move |picked: Option<String>| {
            chosen.folder.set(None);
            if let Some(path) = picked {
                set_parent(&chosen, &host, path);
            }
        }),
    );
    w.folder.set(Some(dialog));
}

fn set_parent(w: &Welcome, host: &str, path: String) {
    let ok = w
        .geo
        .peek(|d| d.stage == Stage::Place && d.host == host && d.job.is_none());
    if ok {
        w.geo.write(|d| {
            d.parent = Some(path);
            d.problem = None;
        });
        read_disk(w);
    }
}

/// The free space where single-cell files would go.
fn read_disk(w: &Welcome) {
    let geo = w.geo;
    let (tenx, host, parent) = geo.peek(|d| (d.source.is_tenx(), d.host.clone(), d.parent.clone()));
    geo.write(|d| {
        d.disk = None;
        d.disk_check = None;
    });
    if !tenx {
        return;
    }
    let (Some(daemon), Some(parent)) = (w.daemon(&host), parent) else {
        return;
    };
    let check = next_disk_check();
    geo.write(|d| d.disk_check = Some(check));
    let stats = daemon.call::<SystemStats>(Call::SystemStats { path: Some(parent) });
    geo.spawn(async move {
        let disk = stats.await.ok().and_then(|stats| stats.disk);
        geo.write(|d| {
            if d.disk_check == Some(check) {
                d.disk = disk;
                d.disk_check = None;
            }
        });
    });
}

/// Create: downloads into the new folder, then opens it as a project.
fn create(w: &Welcome) {
    let geo = w.geo;
    let name = geo.name.get_untracked().trim().to_owned();
    let request = geo.peek(|d| {
        if d.stage != Stage::Place
            || d.job.is_some()
            || d.disk_check.is_some()
            || (d.source.is_tenx() && d.too_little_space(&d.kept_download()))
        {
            return None;
        }
        let study = d.study()?;
        let parent = d.parent.clone()?;
        let samples: Vec<_> = d.kept_samples().map(|sample| sample.gsm.clone()).collect();
        if name.is_empty() || samples.is_empty() {
            return None;
        }
        let (source, token) = match d.source {
            SampleSource::Ready => (GeoCountSource::Ready, None),
            SampleSource::Tenx(_) => (GeoCountSource::Tenx, None),
            SampleSource::Authors(_) => {
                let preview = d.author_preview.as_ref()?;
                (
                    preview.count_source(&study.author_samples),
                    Some(preview.token.clone()),
                )
            }
        };
        Some((
            d.host.clone(),
            Call::GuidedCreateGeo {
                language: d.language_made(),
                accession: study.accession.clone(),
                parent,
                name: name.clone(),
                samples,
                group: d.group.clone(),
                also_use: d
                    .source
                    .additional_factors(&d.labels, d.group.as_deref(), &d.also_use),
                combine: d.combined_labels().cloned().collect(),
                task: String::new(),
                source,
            },
            token,
        ))
    });
    let Some((host, mut call, token)) = request else {
        return;
    };
    let Some(daemon) = w.daemon(&host) else {
        return;
    };
    let id = next_task();
    if let Call::GuidedCreateGeo { task, .. } = &mut call {
        task.clone_from(&id);
    }
    let created = daemon.call::<String>(call);
    geo.write(|d| {
        d.job = Some(Job {
            kind: JobKind::Create,
            id: id.clone(),
            daemon: daemon.clone(),
            progress: None,
            cancelling: false,
        });
        d.cancelled = false;
        d.problem = None;
    });
    let w2 = w.clone();
    geo.spawn(async move {
        let created = created.await.map_err(geo_error);
        if created.is_ok()
            && let Some(token) = &token
        {
            token.consumed();
        }
        drop(token);
        let mut opened = None;
        geo.write(|d| {
            d.job = None;
            d.problem = None;
            match created {
                Ok(path) => {
                    d.stage = Stage::Off;
                    d.abandon_authors();
                    d.clear_samples();
                    d.lookup = None;
                    d.parent = None;
                    opened = Some(path);
                }
                Err(err) if err.starts_with(CANCELLED_ERROR) => d.cancelled = true,
                Err(err) => d.problem = Some(err),
            }
        });
        if let Some(path) = opened {
            w2.open_projects_at(host, vec![path]);
        }
        if w2.page.get_untracked() != super::super::Page::Analysis {
            leave(&w2);
        }
    });
    poll_job(geo, id, daemon);
}

/// Reads a job's progress four times a second while it runs.
fn poll_job(geo: Geo, id: String, daemon: Rc<Daemon>) {
    geo.spawn(async move {
        loop {
            timer(POLL).await;
            let running = geo.peek(|d| d.job.as_ref().is_some_and(|job| job.id == id));
            if !running {
                break;
            }
            let Ok(Some(progress)) = daemon
                .call::<Option<GeoProgress>>(Call::GeoProgress { task: id.clone() })
                .await
            else {
                continue;
            };
            let changed = geo.peek(|d| {
                d.job
                    .as_ref()
                    .is_some_and(|job| job.id == id && job.progress != Some(progress))
            });
            if changed {
                geo.write(|d| {
                    if let Some(job) = &mut d.job {
                        job.progress = Some(progress);
                    }
                });
            }
        }
    });
}

/// Cancel, once the device has said it runs the job.
fn cancel(w: &Welcome) {
    let geo = w.geo;
    let asked = geo.write(|d| {
        let job = d
            .job
            .as_mut()
            .filter(|job| !job.cancelling && job.progress.is_some())?;
        job.cancelling = true;
        let asked = (job.id.clone(), job.daemon.clone());
        d.problem = None;
        Some(asked)
    });
    let Some((id, daemon)) = asked else {
        return;
    };
    let cancelled = daemon.call::<bool>(Call::CancelGeo { task: id.clone() });
    geo.spawn(async move {
        let answer = cancelled.await;
        if matches!(answer, Ok(true)) {
            return;
        }
        geo.write(|d| {
            if let Some(job) = &mut d.job
                && job.id == id
            {
                job.cancelling = false;
                if let Err(err) = answer {
                    d.problem = Some(format!("Could not cancel the GEO task: {err:#}"));
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Mutex;

    use nsh_core::prelude::*;

    use sandhill_proto::{
        GeoAuthorFile, GeoAvailability, GeoKind, GeoSample, GeoSkipped, GeoStudy, GeoTenx,
        QuickFactor,
    };

    use sandhill_proto::GuidedLanguage;

    use super::{
        DownloadSize, GeoData, SampleSource, Stage, compare_detail, count, excerpt,
        leaves_too_little_space, study_name, study_tenx_summary, view,
    };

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

    /// The Work in row (drawn as `geoCard`): asked for a single-cell study
    /// with 10x files, R at first, and the analysis is made in Python only
    /// from those files.
    #[test]
    fn work_in_asks_for_10x_files_and_python_goes_with_them() {
        let mut d = GeoData {
            lookup: Some(("GSE1".into(), Ok(study()))),
            ..GeoData::default()
        };
        assert!(d.asks_language());
        assert_eq!(d.language, GuidedLanguage::R);
        d.language = GuidedLanguage::Python;
        d.select_samples(SampleSource::tenx(&study()));
        assert_eq!(d.language_made(), GuidedLanguage::Python);
        // GEO's ready counts are bulk's, in R.
        d.select_samples(SampleSource::Ready);
        assert_eq!(d.language_made(), GuidedLanguage::R);
        // Analysed as bulk, or without 10x files, the row isn't asked.
        d.kind_override = Some(sandhill_proto::GeoKind::Bulk);
        assert!(!d.asks_language());
        let mut whole = study();
        whole.tenx.clear();
        let d = GeoData {
            lookup: Some(("GSE1".into(), Ok(whole))),
            ..GeoData::default()
        };
        assert!(!d.asks_language());
        // R's line says Ready only when the device's R is.
        assert_eq!(
            super::view::r_line(true),
            "R runs with Seurat and scop. Ready."
        );
        assert_eq!(super::view::r_line(false), "R runs with Seurat and scop.");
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

    fn labelled(gsm: &str, treatment: &str, genotype: &str) -> GeoSample {
        GeoSample {
            gsm: gsm.into(),
            title: gsm.into(),
            characteristics: [
                ("treatment".to_owned(), treatment.to_owned()),
                ("genotype".to_owned(), genotype.to_owned()),
                ("cell line".to_owned(), "iPSC".to_owned()),
            ]
            .into(),
        }
    }

    fn labelled_study() -> GeoData {
        let mut study = study();
        study.samples = vec![
            labelled("GSM1", "Mechanical strain", "Wildtype"),
            labelled("GSM2", "No treatment", "Wildtype"),
            labelled("GSM3", "Mechanical strain", "NOTCH1+/-"),
            labelled("GSM4", "No treatment", "NOTCH1+/-"),
        ];
        study.labels = vec!["cell line".into(), "genotype".into(), "treatment".into()];
        study.suggested_group = Some("treatment".into());
        study.kind = GeoKind::Bulk;
        let mut d = GeoData {
            lookup: Some(("GSE1".into(), Ok(study))),
            ..GeoData::default()
        };
        d.select_samples(SampleSource::Ready);
        d
    }

    /// Find the study as Welcome draws it, with This Mac's projects read
    /// again by `read-again`.
    #[component]
    fn ReadAgain() -> impl IntoElement {
        use crate::devices::{Link, Machine};
        let w = crate::welcome::Welcome::new(crate::devices::devices());
        let machines = w.machines;
        machines.update(|m| {
            m.insert(sandhill_link::LOCAL.into(), Machine::new(Link::Ready, 1));
        });
        w.geo.write(|d| d.stage = Stage::Lookup);
        let read_again = move || {
            machines.update(|m| {
                m.get_mut(sandhill_link::LOCAL).unwrap().recent = Some(Ok(Vec::new()));
            });
        };
        view()
            .child(text("read-again").on_press(read_again))
            .child(dynamic(move || view::section(&w)))
    }

    /// The buttons stay as a device's projects and jobs are read again,
    /// which Sandhill does just after it connects: Look Up and those beside
    /// it were made anew, and a press that had begun on one did nothing
    /// (2026-12-27).
    #[test]
    fn the_buttons_stay_while_a_device_is_read_again() {
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<ReadAgain>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.0), px(900.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let limit = std::time::Duration::from_secs(5);
        app.wait_for_within("id:geo-look-up", limit).unwrap();
        // Back is drawn with Look Up, which a small test has off: nothing
        // is connected.
        let back = |app: &nsh_testing::Headless| app.screen().press_target("id:geo-back").unwrap();
        let before = back(&app);
        assert!(before.is_some(), "{:?}", app.screen().texts());
        app.press("text:read-again").unwrap();
        app.wait(std::time::Duration::from_millis(200)).unwrap();
        assert_eq!(back(&app), before, "the buttons were made anew");
    }

    static PAGE_WIDTH: Mutex<f32> = Mutex::new(0.0);

    /// Choose samples, on a page as wide as the test asks.
    #[component]
    fn ChooseSamples() -> impl IntoElement {
        let width = *PAGE_WIDTH.lock().unwrap();
        let devices = Owner::detached().run(|| {
            crate::devices::Devices::with_settings(
                Vec::new(),
                Default::default(),
                Default::default(),
            )
        });
        let w = crate::welcome::Welcome::new(devices);
        w.geo.write(|d| {
            *d = labelled_study();
            d.stage = Stage::Samples;
        });
        view().w(px(width)).child(view::section(&w))
    }

    /// The samples' table fades where more of it lies beyond the page
    /// (Juanjose, 2026-12-23), and one that fits doesn't.
    #[test]
    fn a_wide_table_of_samples_fades_where_it_goes_on() {
        use crate::quick::guided::fading_tables;
        for (width, wide) in [(420.0, true), (1100.0, false)] {
            *PAGE_WIDTH.lock().unwrap() = width;
            let mut config =
                nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<ChooseSamples>());
            config.environment.os = nsh_core::platform::Os::MacOs;
            config.viewport = nsh_core::geometry::size(px(1200.0), px(900.0));
            let mut app = fading_tables::start(config);
            app.wait_for("id:geo-samples").unwrap();
            if wide {
                fading_tables::goes_on(&mut app, "id:geo-samples-columns");
            } else {
                let edges = fading_tables::edges(&app, "id:geo-samples-columns");
                assert_eq!(edges, (0.0, 0.0));
            }
        }
    }

    /// Choose samples of a study of 20, drawn again as its answers change.
    #[component]
    fn ChooseManySamples() -> impl IntoElement {
        let devices = Owner::detached().run(|| {
            crate::devices::Devices::with_settings(
                Vec::new(),
                Default::default(),
                Default::default(),
            )
        });
        let w = crate::welcome::Welcome::new(devices);
        w.geo.write(|d| {
            let mut study = study();
            study.samples = (1..=20)
                .map(|n| {
                    let treatment = if n % 2 == 0 { "DHT" } else { "Vehicle" };
                    labelled(&format!("GSM{n}"), treatment, "Wildtype")
                })
                .collect();
            study.labels = vec!["cell line".into(), "genotype".into(), "treatment".into()];
            study.kind = GeoKind::Bulk;
            *d = GeoData {
                lookup: Some(("GSE1".into(), Ok(study))),
                ..GeoData::default()
            };
            d.select_samples(SampleSource::Ready);
            d.stage = Stage::Samples;
        });
        view()
            .w(px(300.0))
            .child(dynamic(move || view::section(&w)))
    }

    /// A tick on a lower row, with the table scrolled down and sideways,
    /// leaves it where it is (Juanjose, 2026-12-23).
    #[test]
    fn the_samples_stay_where_they_are_as_one_is_ticked() {
        let mut config =
            nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<ChooseManySamples>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1200.0), px(900.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for("id:geo-samples").unwrap();
        let at = |app: &nsh_testing::Headless| {
            let tick = app.screen().layout("id:geo-keep-GSM14").unwrap().unwrap();
            (tick.bounds.origin.x.0, tick.bounds.origin.y.0)
        };
        let before = at(&app);
        app.wheel("id:geo-keep-GSM4", point(px(0.0), px(200.0)))
            .unwrap();
        app.wheel("id:geo-keep-GSM12", point(px(12.0), px(0.0)))
            .unwrap();
        let scrolled = at(&app);
        assert!(
            scrolled.0 < before.0 && scrolled.1 < before.1,
            "{before:?} to {scrolled:?}"
        );
        for _ in 0..2 {
            app.press("id:geo-keep-GSM14").unwrap();
            app.wait(std::time::Duration::from_millis(200)).unwrap();
            assert_eq!(at(&app), scrolled);
        }
    }

    #[test]
    fn compare_names_the_reference_and_the_group_sizes() {
        let d = labelled_study();
        assert_eq!(d.group.as_deref(), Some("treatment"));
        let factor = d.compared_factor(&d.names()).unwrap();
        assert_eq!(
            compare_detail(&factor).unwrap(),
            "Find changed genes compares Mechanical strain (2 samples) with No treatment (reference, 2 samples)."
        );
    }

    #[test]
    fn combining_labels_compares_their_combinations_and_hides_also_use() {
        let mut d = labelled_study();
        d.tick_label("genotype", true);
        assert_eq!(
            d.source
                .additional_factors(&d.labels, d.group.as_deref(), &d.also_use),
            ["genotype"]
        );
        d.start_combining();
        assert!(!d.samples_ready());
        d.tick_label("genotype", true);
        d.tick_label("treatment", true);
        assert!(d.samples_ready());
        let factor = d.compared_factor(&d.names()).unwrap();
        assert_eq!(factor.name, "genotype / treatment");
        assert_eq!(factor.levels[0], "Wildtype / No treatment");
        assert_eq!(factor.levels.len(), 4);
        // Without a Compare label, Also use sends nothing.
        assert!(
            d.source
                .additional_factors(&d.labels, d.group.as_deref(), &d.also_use)
                .is_empty()
        );
        d.choose_group(Some("genotype".into()));
        assert!(d.combine.is_none());
        assert!(!d.also_use.contains("genotype"));
    }

    #[test]
    fn unticking_samples_follows_the_suggestion_until_the_user_chooses() {
        let mut d = labelled_study();
        d.keep_sample(1, false);
        assert_eq!(d.n_kept(), 3);
        d.choose_group(None);
        d.keep_sample(1, true);
        assert_eq!(d.group, None);
        let one = QuickFactor::from_pairs("x".into(), vec![("a".into(), "only".into())]);
        assert_eq!(
            compare_detail(&one).unwrap(),
            "The ticked labels make only one group: only (reference, 1 sample)."
        );
    }

    #[test]
    fn names_summaries_and_counts_read_as_today() {
        let mut s = study();
        s.accession = "GSE337220".into();
        s.title = "NOTCH1: mechanical strain/stretch in smooth muscle cells".into();
        assert_eq!(
            study_name(&s),
            "GSE337220 NOTCH1  mechanical strain stretch in smooth muscle"
        );
        s.title = String::new();
        assert_eq!(study_name(&s), "GSE337220");
        let long = "word ".repeat(80);
        assert!(excerpt(&long).ends_with('…'));
        assert_eq!(excerpt("short summary"), "short summary");
        assert_eq!(count(17_301), "17,301");
        assert_eq!(count(18), "18");
        assert_eq!(count(1_000_000), "1,000,000");
    }
}
