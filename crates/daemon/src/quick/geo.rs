//! Start a guided analysis with GEO bulk counts or per-sample 10x matrices.

mod counts;
mod supplementary;
mod tenx;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use sandhill_proto::GuidedLanguage::{self, R};
use sandhill_proto::{
    CANCELLED_ERROR, GEO_DESCRIPTION, GEO_SOURCE_NAME, GEO_SYMBOL_COLUMN, GEO_TITLE_GROUP,
    GeoAuthorChoice, GeoAuthorColumn, GeoAuthorMatch, GeoAuthorPreview, GeoAuthorVerdict,
    GeoAvailability, GeoCountSource, GeoKind, GeoMatchMethod, GeoProgress, GeoSample, GeoStage,
    GeoStudy, GuidedAuthorCounts, GuidedAuthorFile, GuidedAuthorMatch, GuidedDownload, GuidedInput,
    GuidedInputRole, GuidedKind, Known, QuickCard, QuickFactor, geo_group_names,
    geo_group_values_vary, geo_groups, hex,
};
use scraper::{Html, Selector};
use sha2::{Digest, Sha256};
use ureq::http::Uri;

use super::{guided, record, sources};

const WEB: &str = "https://www.ncbi.nlm.nih.gov";
const FTP: &str = "https://ftp.ncbi.nlm.nih.gov";
const EUTILS: &str = "https://eutils.ncbi.nlm.nih.gov";
const BIOSAMPLE_BATCH: usize = 200;
const BIOSAMPLE_SPACING: Duration = Duration::from_millis(334);
static BIOSAMPLE_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);
const DOWNLOAD_BACKOFF: Duration = Duration::from_millis(500);
/// NCBI sometimes refuses a burst of requests for a few seconds (403 or 429);
/// a look-up waits and asks again before giving up (2026-11-23).
const LOOKUP_BACKOFF: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
const BUFFER: usize = 64 * 1024;
const METADATA_LIMIT: u64 = 16 * 1024 * 1024;
const UNREACHABLE: &str = "Sandhill couldn't reach GEO.";
const NO_COUNTS: &str = "GEO has no ready counts for this study, and Sandhill didn't find a count file from the authors.";
const PREVIEWS_TO_KEEP: usize = 8;

struct State {
    cancelled: bool,
    finished: bool,
    progress: GeoProgress,
}

type SharedState = Arc<Mutex<State>>;

#[derive(Default)]
struct Jobs {
    running: HashMap<String, SharedState>,
    previews: Vec<(String, Arc<Prepared>)>,
}

static JOBS: LazyLock<Mutex<Jobs>> = LazyLock::new(Default::default);

pub(crate) struct Task {
    id: String,
    state: SharedState,
}

impl Task {
    pub(crate) fn start(id: String) -> Result<Self> {
        let mut jobs = JOBS.lock().unwrap();
        ensure!(
            !jobs.running.contains_key(&id) && !jobs.previews.iter().any(|(key, _)| key == &id),
            "This GEO download is already running."
        );
        let state = Arc::new(Mutex::new(State {
            cancelled: false,
            finished: false,
            progress: GeoProgress {
                stage: GeoStage::LookingUp,
                done: 0,
                total: None,
                file: None,
            },
        }));
        jobs.running.insert(id.clone(), state.clone());
        Ok(Self { id, state })
    }

    fn check(&self) -> io::Result<()> {
        if self.state.lock().unwrap().cancelled {
            return Err(cancelled());
        }
        Ok(())
    }

    fn stage(&self, stage: GeoStage, total: Option<u64>) {
        self.transfer(stage, total, None);
    }

    fn transfer(&self, stage: GeoStage, total: Option<u64>, file: Option<[u32; 2]>) {
        self.state.lock().unwrap().progress = GeoProgress {
            stage,
            done: 0,
            total,
            file,
        };
    }

    fn seal(&self) -> io::Result<()> {
        let mut state = self.state.lock().unwrap();
        if state.cancelled {
            return Err(cancelled());
        }
        state.finished = true;
        Ok(())
    }

    fn publish(&self, prepared: Prepared) -> io::Result<()> {
        let mut jobs = JOBS.lock().unwrap();
        self.seal()?;
        if jobs.previews.len() == PREVIEWS_TO_KEEP {
            jobs.previews.remove(0);
        }
        jobs.previews.push((self.id.clone(), Arc::new(prepared)));
        Ok(())
    }
}

fn cancelled() -> io::Error {
    io::Error::other(format!("{CANCELLED_ERROR} GEO download stopped"))
}

impl Drop for Task {
    fn drop(&mut self) {
        JOBS.lock().unwrap().running.remove(&self.id);
    }
}

pub(crate) fn progress(id: &str) -> Option<GeoProgress> {
    let task = JOBS.lock().unwrap().running.get(id)?.clone();
    let state = task.lock().unwrap();
    (!state.finished).then_some(state.progress)
}

pub(crate) fn cancel(id: &str) -> bool {
    let mut jobs = JOBS.lock().unwrap();
    if let Some(index) = jobs.previews.iter().position(|(key, _)| key == id) {
        jobs.previews.remove(index);
        return true;
    }
    let Some(task) = jobs.running.get(id) else {
        return false;
    };
    let mut state = task.lock().unwrap();
    if state.finished {
        return false;
    }
    state.cancelled = true;
    true
}

fn number<'a>(id: &'a str, prefix: &str) -> Option<&'a str> {
    let digits = id.get(prefix.len()..)?;
    (id.get(..prefix.len())?.eq_ignore_ascii_case(prefix)
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit()))
    .then_some(digits)
}

fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|part| part.split_once('='))
        .find_map(|(k, v)| (k == key).then_some(v))
}

fn accession(query: &str) -> Result<String> {
    let query = query.trim();
    let bad = || {
        anyhow::anyhow!(
            "“{}” isn't a GEO study number.",
            query.chars().take(160).collect::<String>()
        )
    };
    let uri = query.parse::<Uri>();
    let id = if let Ok(uri) = &uri
        && matches!(uri.scheme_str(), Some("https" | "http"))
    {
        ensure!(
            uri.host()
                .is_some_and(|host| host.eq_ignore_ascii_case("www.ncbi.nlm.nih.gov")
                    || host.eq_ignore_ascii_case("ncbi.nlm.nih.gov")),
            "{}",
            bad()
        );
        let address = uri
            .query()
            .and_then(|query| query_value(query, "acc"))
            .ok_or_else(bad)?;
        number(address, "GSE").ok_or_else(bad)?
    } else {
        number(query, "GSE").unwrap_or(query)
    };
    if !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(bad());
    }
    let id = id
        .parse::<u32>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(bad)?;
    Ok(format!("GSE{id}"))
}

fn bucket(accession: &str) -> String {
    format!(
        "{}nnn",
        &accession[..accession.len().saturating_sub(3).max(3)]
    )
}

struct Geo {
    metadata: ureq::Agent,
    biosample: ureq::Agent,
    download: ureq::Agent,
    web: String,
    ftp: String,
    eutils: String,
}

impl Geo {
    fn new() -> Self {
        let download = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(Duration::from_secs(15)))
            .proxy(sources::proxy().and_then(|proxy| ureq::Proxy::new(&proxy).ok()))
            .build()
            .new_agent();
        Self {
            metadata: sources::http(Duration::from_secs(25)),
            biosample: sources::http(Duration::from_secs(8)),
            download,
            web: origin("SANDHILL_GEO_WEB", WEB),
            ftp: origin("SANDHILL_GEO_FTP", FTP),
            eutils: origin("SANDHILL_GEO_EUTILS", EUTILS),
        }
    }

    fn page(&self, url: &str) -> Result<String> {
        get_retrying(&self.metadata, url)?
            .body_mut()
            .with_config()
            .limit(METADATA_LIMIT)
            .read_to_string()
            .map_err(Into::into)
    }

    fn enrich(
        &self,
        samples: &mut [GeoSample],
        links: &BioSampleLinks,
        task: Option<&Task>,
    ) -> Result<()> {
        let mut ids: Vec<_> = samples
            .iter()
            .filter_map(|sample| links.get(&sample.gsm).map(String::as_str))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return Ok(());
        }
        let mut xml = Vec::with_capacity(ids.len().div_ceil(BIOSAMPLE_BATCH));
        for batch in ids.chunks(BIOSAMPLE_BATCH) {
            let ids = batch.join(",");
            let url = format!(
                "{}/entrez/eutils/efetch.fcgi?db=biosample&id={ids}&retmode=xml",
                self.eutils
            );
            // Share NCBI's unauthenticated three requests per second across lookups.
            let mut last = BIOSAMPLE_REQUEST.lock().unwrap();
            if let Some(started) = *last {
                std::thread::sleep(BIOSAMPLE_SPACING.saturating_sub(started.elapsed()));
            }
            if let Some(task) = task {
                task.check()?;
            }
            *last = Some(Instant::now());
            let mut response = self.biosample.get(&url).call()?;
            drop(last);
            xml.push(
                response
                    .body_mut()
                    .with_config()
                    .limit(METADATA_LIMIT)
                    .read_to_string()?,
            );
        }
        merge_biosamples(samples, links, &xml)
    }

    fn describe(&self, accession: &str) -> Result<Description> {
        let page = format!(
            "{}/geo/query/acc.cgi?acc={accession}&targ=self&form=text&view=quick",
            self.web
        );
        let soft = self.page(&page).map_err(not_reached)?;
        let (mut study, platforms) = soft_series(&soft, accession)?;
        let bucket = bucket(accession);
        let matrix_dir = format!("{}/geo/series/{bucket}/{accession}/matrix", self.ftp);
        let standard_matrix = format!("{accession}_series_matrix.txt.gz");
        if matches!(study.availability, GeoAvailability::SuperSeries { .. }) {
            return Ok(Description {
                study,
                matrices: vec![],
                ready: None,
                supplementary_listing: None,
            });
        }
        let page = self
            .page(&format!("{}/geo/download/?acc={accession}", self.web))
            .map_err(not_reached)?;
        let listing = Listing::parse(&page, accession).context(UNREACHABLE)?;
        let ready = listing.ready.map(|files| {
            study.availability = GeoAvailability::Ready {
                genome: files.genome.clone(),
            };
            study.organism = files.species.into();
            Ready {
                counts: format!("{}/geo/rnaseq_counts/{bucket}/{}", self.ftp, files.counts),
                annotation: files.annotation,
                genome: files.genome,
            }
        });
        let matrices = if !listing.matrices.is_empty() {
            listing.matrices
        } else if platforms.len() > 1 {
            platforms
                .into_iter()
                .map(|platform| format!("{accession}-{platform}_series_matrix.txt.gz"))
                .collect()
        } else {
            vec![standard_matrix]
        }
        .into_iter()
        .map(|name| (format!("{matrix_dir}/{name}"), name))
        .collect();
        Ok(Description {
            study,
            matrices,
            ready,
            supplementary_listing: Some((soft, page)),
        })
    }
}

fn soft_series<'a>(soft: &'a str, accession: &str) -> Result<(GeoStudy, Vec<&'a str>)> {
    if soft.contains("Could not find a public or private accession") {
        bail!("GEO couldn't find {accession}.");
    }
    ensure!(
        soft.lines()
            .any(|line| line.strip_prefix("^SERIES = ") == Some(accession)),
        "{UNREACHABLE}"
    );
    let mut title = "";
    let mut summary = "";
    let mut organism = "";
    let mut platforms = Vec::new();
    let mut parts = Vec::new();
    for line in soft.lines() {
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        match key {
            "!Series_title" => title = value,
            "!Series_summary" if summary.is_empty() => summary = value,
            "!Series_platform_id" if number(value, "GPL").is_some() => platforms.push(value),
            "!Series_sample_taxid" if value == "9606" => organism = "Homo sapiens",
            "!Series_sample_taxid" if value == "10090" => organism = "Mus musculus",
            "!Series_relation" => {
                if let Some(part) = value.strip_prefix("SuperSeries of: ")
                    && number(part, "GSE").is_some()
                    && !parts.iter().any(|s| s == part)
                {
                    parts.push(part.to_owned());
                }
            }
            _ => {}
        }
    }
    let availability = if parts.is_empty() {
        GeoAvailability::NoCounts
    } else {
        GeoAvailability::SuperSeries { parts }
    };
    Ok((
        GeoStudy {
            accession: accession.into(),
            url: format!("{WEB}/geo/query/acc.cgi?acc={accession}"),
            title: title.into(),
            organism: organism.into(),
            summary: summary.chars().take(600).collect(),
            samples: Vec::new(),
            labels: Vec::new(),
            suggested_group: None,
            biosample_unavailable: false,
            availability,
            author_files: Vec::new(),
            author_samples: Vec::new(),
            kind: GeoKind::Bulk,
            tenx: Vec::new(),
            tenx_skipped: Vec::new(),
            whole_study_files: Vec::new(),
        },
        platforms,
    ))
}

fn origin(key: &str, default: &str) -> String {
    std::env::var(key).ok().map_or_else(
        || default.to_owned(),
        |url| url.trim_end_matches('/').to_owned(),
    )
}

struct Ready {
    counts: String,
    annotation: Option<String>,
    genome: String,
}

struct Description {
    study: GeoStudy,
    matrices: Vec<(String, String)>,
    ready: Option<Ready>,
    supplementary_listing: Option<(String, String)>,
}

struct CountsFiles {
    counts: String,
    annotation: Option<String>,
    genome: String,
    species: &'static str,
}

struct Listing {
    matrices: Vec<String>,
    ready: Option<CountsFiles>,
}

impl Listing {
    fn parse(page: &str, accession: &str) -> Result<Self> {
        let html = Html::parse_document(page);
        let selector = Selector::parse("a[href]").expect("constant HTML selector");
        let mut matrices = Vec::new();
        let mut raw = Vec::new();
        let mut annotations = Vec::new();
        for link in html.select(&selector) {
            let href = link.value().attr("href").expect("selector requires href");
            if let Some(name) = href.rsplit('/').next()
                && let Some(platform) = name
                    .strip_prefix(accession)
                    .and_then(|name| name.strip_suffix("_series_matrix.txt.gz"))
                && (platform.is_empty()
                    || platform
                        .strip_prefix('-')
                        .is_some_and(|id| number(id, "GPL").is_some()))
            {
                matrices.push(name.to_owned());
            }
            let Some((path, query)) = href.split_once('?') else {
                continue;
            };
            if !path.ends_with("/geo/download/")
                || query_value(query, "type") != Some("rnaseq_counts")
            {
                continue;
            }
            let Some(file) = query_value(query, "file") else {
                continue;
            };
            if !file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
            {
                continue;
            }
            if query_value(query, "acc") == Some(accession)
                && let Some(genome) = file
                    .strip_prefix(accession)
                    .and_then(|name| name.strip_prefix("_raw_counts_"))
                    .and_then(|name| name.strip_suffix("_NCBI.tsv.gz"))
            {
                raw.push((file, genome));
            }
            if let Some(stem) = file.strip_suffix(".annot.tsv.gz")
                && let Some((species, genome)) = stem.split_once('.')
            {
                match species {
                    "Human" => annotations.push((file, genome, "Homo sapiens")),
                    "Mouse" => annotations.push((file, genome, "Mus musculus")),
                    _ => {}
                }
            }
        }
        // A bot-check or partial page is not evidence that counts don't exist.
        ensure!(
            page.contains("Submitter-supplied data"),
            "GEO didn't return its study download listing."
        );
        matrices.sort_unstable();
        matrices.dedup();
        let ready = raw
            .first()
            .map(|&(file, genome)| {
                let annotation = annotations
                    .into_iter()
                    .find(|(_, version, _)| *version == genome);
                let species = match annotation {
                    Some((_, _, species)) => species,
                    None if genome.starts_with("GRCh") => "Homo sapiens",
                    None if genome.starts_with("GRCm") => "Mus musculus",
                    None => bail!("GEO's raw counts use an unrecognized genome: {genome}."),
                };
                Ok(CountsFiles {
                    counts: file.to_owned(),
                    annotation: annotation.map(|(name, _, _)| name.to_owned()),
                    genome: genome.to_owned(),
                    species,
                })
            })
            .transpose()?;
        Ok(Self { matrices, ready })
    }
}

fn unquote(cell: &str) -> &str {
    cell.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(cell)
}

type BioSampleLinks = HashMap<String, String>;

#[derive(Default)]
struct MatrixMeta {
    links: BioSampleLinks,
    supplementary: Vec<(String, String)>,
}

impl MatrixMeta {
    fn extend(&mut self, other: Self) {
        self.links.extend(other.links);
        self.supplementary.extend(other.supplementary);
    }
}

fn series_matrix(mut reader: impl BufRead, study: &mut GeoStudy) -> Result<MatrixMeta> {
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut line = String::new();
    while reader.read_line(&mut line)? != 0 {
        let row = line.trim_end_matches(['\r', '\n']);
        if row == "!series_matrix_table_begin" {
            break;
        }
        if let Some((field, cells)) = row.split_once('\t')
            && (matches!(
                field,
                "!Sample_geo_accession"
                    | "!Sample_title"
                    | "!Sample_organism_ch1"
                    | "!Sample_source_name_ch1"
                    | "!Sample_description"
                    | "!Sample_relation"
            ) || field.starts_with("!Sample_characteristics_ch")
                || field.starts_with("!Sample_supplementary_file")
                || field.starts_with("!Sample_library_source"))
        {
            fields.push((field.to_owned(), cells.to_owned()));
        }
        line.clear();
    }
    let row = |key: &str| {
        fields
            .iter()
            .find(|(field, _)| field == key)
            .map(|(_, cells)| cells.as_str())
    };
    let ids =
        row("!Sample_geo_accession").context("The GEO series matrix has no sample accessions.")?;
    if study.organism.is_empty()
        && let Some(organisms) = row("!Sample_organism_ch1")
    {
        let organisms: BTreeSet<_> = organisms
            .split('\t')
            .map(unquote)
            .filter(|s| !s.is_empty())
            .collect();
        study.organism = organisms.into_iter().collect::<Vec<_>>().join(", ");
    }
    let mut titles = row("!Sample_title")
        .unwrap_or_default()
        .split('\t')
        .map(unquote);
    let start = study.samples.len();
    let mut source_names = row("!Sample_source_name_ch1")
        .unwrap_or_default()
        .split('\t')
        .map(unquote);
    for id in ids.split('\t').map(unquote) {
        ensure!(
            number(id, "GSM").is_some(),
            "The GEO series matrix contains an invalid sample number."
        );
        let title = titles
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .replace("\"\"", "\"");
        let mut characteristics = BTreeMap::new();
        if let Some(source) = source_names.next().map(str::trim).filter(|s| !s.is_empty()) {
            characteristics.insert(GEO_SOURCE_NAME.into(), source.replace("\"\"", "\""));
        }
        study.samples.push(GeoSample {
            gsm: id.into(),
            title,
            characteristics,
        });
    }
    let mut meta = MatrixMeta::default();
    if fields.iter().any(|(field, cells)| {
        field.starts_with("!Sample_library_source")
            && cells
                .split('\t')
                .take(study.samples.len() - start)
                .any(|cell| {
                    unquote(cell)
                        .to_ascii_lowercase()
                        .replace('-', " ")
                        .contains("single cell")
                })
    }) {
        study.kind = GeoKind::SingleCell;
    }
    for (field, cells) in &fields {
        let label = match field.as_str() {
            "!Sample_relation" => None, // A BioSample link rather than a label.
            "!Sample_description" => Some(GEO_DESCRIPTION),
            field if field.starts_with("!Sample_supplementary_file") => {
                meta.supplementary.extend(
                    study.samples[start..]
                        .iter()
                        .zip(cells.split('\t').map(unquote))
                        .filter(|(_, cell)| !cell.is_empty() && !cell.eq_ignore_ascii_case("none"))
                        .map(|(sample, cell)| (sample.gsm.clone(), cell.to_owned())),
                );
                continue;
            }
            field if field.starts_with("!Sample_characteristics_ch") => None,
            _ => continue,
        };
        for (sample, cell) in study.samples[start..]
            .iter_mut()
            .zip(cells.split('\t').map(unquote))
        {
            let cell = cell.trim();
            if cell.is_empty() {
                continue;
            }
            if field == "!Sample_relation" {
                if let Some(id) = biosample_accession(cell) {
                    meta.links
                        .insert(sample.gsm.clone(), id.to_ascii_uppercase());
                }
                continue;
            }
            let (label, value) = if let Some(label) = label {
                (label, cell)
            } else {
                cell.split_once(':')
                    .map_or(("characteristics", cell), |(l, v)| (l.trim(), v.trim()))
            };
            if label.is_empty() || value.is_empty() {
                continue;
            }
            let value = value.replace("\"\"", "\"");
            sample
                .characteristics
                .entry(label.to_owned())
                .and_modify(|old| {
                    if *old != value {
                        old.push_str("; ");
                        old.push_str(&value);
                    }
                })
                .or_insert(value);
        }
    }
    Ok(meta)
}

fn biosample_accession(relation: &str) -> Option<&str> {
    let id = relation
        .strip_prefix("BioSample:")?
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()?;
    ["SAMN", "SAMEA", "SAMD"]
        .iter()
        .any(|prefix| number(id, prefix).is_some())
        .then_some(id)
}

fn label_key(label: &str) -> String {
    label
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn merge_biosamples(
    samples: &mut [GeoSample],
    links: &BioSampleLinks,
    xml: &[String],
) -> Result<()> {
    let docs = xml
        .iter()
        .map(|text| roxmltree::Document::parse(text))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut records = HashMap::new();
    for doc in &docs {
        let root = doc.root_element();
        ensure!(
            root.has_tag_name("BioSampleSet"),
            "Expected BioSample records."
        );
        for record in root
            .children()
            .filter(|node| node.has_tag_name("BioSample"))
        {
            if let Some(id) = record.attribute("accession") {
                records.insert(id, record);
            }
        }
    }
    // If any batch failed or was incomplete, leave the GEO metadata untouched.
    ensure!(
        samples
            .iter()
            .filter_map(|sample| links.get(&sample.gsm))
            .all(|id| records.contains_key(id.as_str())),
        "BioSample didn't return all linked records."
    );
    let mut labels = HashMap::new();
    for label in samples
        .iter()
        .flat_map(|sample| sample.characteristics.keys())
    {
        labels
            .entry(label_key(label))
            .or_insert_with(|| label.clone());
    }
    for sample in samples {
        let Some(record) = links
            .get(&sample.gsm)
            .and_then(|id| records.get(id.as_str()))
        else {
            continue;
        };
        let Some(attributes) = record
            .children()
            .find(|node| node.has_tag_name("Attributes"))
        else {
            continue;
        };
        for attribute in attributes
            .children()
            .filter(|node| node.has_tag_name("Attribute"))
        {
            let Some(name) = attribute.attribute("attribute_name").map(str::trim) else {
                continue;
            };
            let harmonized_name = attribute.attribute("harmonized_name");
            let harmonized_value = attribute.attribute("harmonized_value");
            let display = attribute.attribute("display_name");
            let Some(value) = harmonized_value
                .or_else(|| attribute.text())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let mut key = label_key(harmonized_name.unwrap_or(name));
            if key.is_empty() {
                continue;
            }
            if !labels.contains_key(&key)
                && let Some(alias) = std::iter::once(name)
                    .chain(display)
                    .map(label_key)
                    .find(|alias| labels.contains_key(alias))
            {
                key = alias;
            }
            let label = labels.entry(key).or_insert_with(|| {
                display
                    .unwrap_or(harmonized_name.unwrap_or(name))
                    .replace('_', " ")
            });
            if let Some(old) = sample.characteristics.get_mut(label) {
                if (harmonized_name.is_some() || harmonized_value.is_some()) && old != value {
                    *old = value.to_owned();
                }
            } else {
                sample
                    .characteristics
                    .insert(label.clone(), value.to_owned());
            }
        }
    }
    Ok(())
}

fn labels(study: &GeoStudy) -> Vec<String> {
    study
        .samples
        .iter()
        .flat_map(|sample| sample.characteristics.keys())
        .filter(|label| label.as_str() != GEO_TITLE_GROUP)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect()
}

fn geo_factor(label: &str, chosen: &[Selected<'_>]) -> QuickFactor {
    let names = geo_group_names(chosen.iter().map(|item| item.sample), label);
    sandhill_proto::geo_factor(
        label,
        chosen.iter().map(|item| (item.sample, item.name.as_str())),
        &names,
    )
}

fn counts_header(reader: &mut impl BufRead) -> Result<Vec<String>> {
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut cells = line.trim_end_matches(['\r', '\n']).split('\t');
    ensure!(
        cells.next() == Some("GeneID"),
        "GEO didn't return an NCBI raw counts table."
    );
    let mut seen = HashSet::new();
    cells
        .map(|id| {
            ensure!(
                number(id, "GSM").is_some() && seen.insert(id),
                "The GEO counts have an invalid sample number."
            );
            Ok(id.to_owned())
        })
        .collect()
}

fn listed_study(
    geo: &Geo,
    id: &str,
    task: Option<&Task>,
) -> Result<(GeoStudy, Option<Ready>, MatrixMeta)> {
    let Description {
        mut study,
        matrices,
        ready,
        supplementary_listing,
    } = geo.describe(id)?;
    let mut meta = MatrixMeta::default();
    for (url, _) in matrices {
        if let Some(task) = task {
            task.check()?;
        }
        let response = match get_retrying(&geo.metadata, &url) {
            Err(err)
                if (ready.is_none() || task.is_some())
                    && matches!(
                        err.downcast_ref::<ureq::Error>(),
                        Some(ureq::Error::StatusCode(404))
                    ) =>
            {
                continue;
            }
            result => result.map_err(not_reached)?,
        };
        let reader = BufReader::new(MultiGzDecoder::new(response.into_body().into_reader()));
        meta.extend(series_matrix(reader, &mut study).context(UNREACHABLE)?);
    }
    if let Some((soft, page)) = supplementary_listing {
        let files = supplementary::discover(
            geo,
            id,
            &soft,
            &page,
            &meta.supplementary,
            &study.samples,
            task,
        );
        study.author_files = files.authors;
        tenx::describe(&mut study, files.tenx, files.whole_study);
    }
    Ok((study, ready, meta))
}

pub(crate) fn lookup(query: &str) -> Result<GeoStudy> {
    let id = accession(query)?;
    let geo = Geo::new();
    let (mut study, ready, meta) = listed_study(&geo, &id, None)?;
    if !study.author_files.is_empty()
        || (ready.is_some() && study.kind == GeoKind::SingleCell)
        || (ready.is_some() && !study.tenx.is_empty())
    {
        study.author_samples = study.samples.clone();
    }
    if let Some(ready) = ready {
        let response = get_retrying(&geo.metadata, &ready.counts).map_err(not_reached)?;
        let ids = counts_header(&mut BufReader::new(MultiGzDecoder::new(
            response.into_body().into_reader(),
        )))
        .context(UNREACHABLE)?;
        let mut samples: HashMap<_, _> = std::mem::take(&mut study.samples)
            .into_iter()
            .map(|sample| (sample.gsm.clone(), sample))
            .collect();
        ensure!(
            !ids.is_empty(),
            "GEO's ready counts don't list any samples."
        );
        study.samples = ids
            .into_iter()
            .map(|gsm| {
                samples
                    .remove(&gsm)
                    .with_context(|| format!("The GEO series matrix is missing sample {gsm}."))
            })
            .collect::<Result<_>>()?;
        if let Err(err) = geo.enrich(&mut study.samples, &meta.links, None) {
            tracing::debug!(%err, "BioSample lookup failed");
            study.biosample_unavailable = true;
        }
    }
    study.labels = labels(&study);
    study.suggested_group = geo_groups(&study.samples).suggested.map(str::to_owned);
    Ok(study)
}

#[derive(Debug, thiserror::Error)]
#[error(
    "Sandhill couldn't download {file} from GEO (the server answered {status}). Try again in a minute."
)]
struct DownloadStatus {
    file: String,
    status: u16,
}

fn connection_reset(err: &anyhow::Error) -> bool {
    let io_err = match err.downcast_ref::<ureq::Error>() {
        Some(ureq::Error::Io(err)) => Some(err),
        _ => err.downcast_ref::<io::Error>(),
    };
    io_err.is_some_and(|err| err.kind() == io::ErrorKind::ConnectionReset)
}

/// A GET that asks again after NCBI's brief refusals (403, 429, 5xx) and
/// dropped connections, waiting a little longer each time.
fn get_retrying(agent: &ureq::Agent, url: &str) -> Result<ureq::http::Response<ureq::Body>> {
    let mut waits = LOOKUP_BACKOFF.iter();
    loop {
        let err: anyhow::Error = match agent.get(url).call() {
            Ok(response) => return Ok(response),
            Err(err) => err.into(),
        };
        let passing = connection_reset(&err)
            || matches!(
                err.downcast_ref::<ureq::Error>(),
                Some(ureq::Error::StatusCode(403 | 429 | 500..=599))
            );
        match waits.next() {
            Some(wait) if passing => std::thread::sleep(*wait),
            _ => return Err(err),
        }
    }
}

/// "Sandhill couldn't reach GEO", saying what the server answered rather
/// than chaining the HTTP library's own wording onto it.
fn not_reached(err: anyhow::Error) -> anyhow::Error {
    match err.downcast_ref::<ureq::Error>() {
        Some(ureq::Error::StatusCode(status)) => anyhow::anyhow!(
            "Sandhill couldn't reach GEO (the server answered {status}). Try again in a minute."
        ),
        _ => err.context(UNREACHABLE),
    }
}

struct Download<'a> {
    reader: ureq::BodyReader<'static>,
    task: &'a Task,
    bytes: u64,
    total: Option<u64>,
    hash: Sha256,
}

impl<'a> Download<'a> {
    /// Retry the whole transfer, not just the request: the reader, digests,
    /// progress, and any partial file must start over after a reset.
    fn retry<T>(
        geo: &Geo,
        url: &str,
        file: &str,
        stage: GeoStage,
        index: Option<[u32; 2]>,
        task: &'a Task,
        write: impl Fn(Self) -> Result<T>,
    ) -> Result<T> {
        let attempt = || Self::open(geo, url, stage, index, task).and_then(&write);
        let result = match attempt() {
            Err(err)
                if connection_reset(&err)
                    || matches!(
                        err.downcast_ref::<ureq::Error>(),
                        Some(ureq::Error::StatusCode(403 | 429 | 500..=599))
                    ) =>
            {
                task.check()?;
                std::thread::sleep(DOWNLOAD_BACKOFF);
                attempt()
            }
            result => result,
        };
        result.map_err(|err| match err.downcast_ref::<ureq::Error>() {
            Some(ureq::Error::StatusCode(status)) => DownloadStatus {
                file: file.to_owned(),
                status: *status,
            }
            .into(),
            _ if connection_reset(&err) => anyhow::anyhow!(
                "Sandhill couldn't download {file} from GEO (the connection was reset). Try again in a minute."
            ),
            Some(_) => err.context(format!("Sandhill couldn't download {file} from GEO")),
            None => err,
        })
    }

    fn open(
        geo: &Geo,
        url: &str,
        stage: GeoStage,
        index: Option<[u32; 2]>,
        task: &'a Task,
    ) -> Result<Self> {
        task.check()?;
        task.transfer(stage, None, index);
        let request = geo.download.get(url);
        let response = if url.starts_with(&geo.ftp) && url.contains("/suppl/") {
            request.config().max_redirects(0).build().call()?
        } else {
            request.call()?
        };
        if !response.status().is_success() {
            return Err(ureq::Error::StatusCode(response.status().as_u16()).into());
        }
        let total = response
            .headers()
            .get("content-length")
            .and_then(|n| n.to_str().ok()?.parse().ok());
        task.transfer(stage, total, index);
        Ok(Self {
            reader: response.into_body().into_reader(),
            task,
            bytes: 0,
            total,
            hash: Sha256::new(),
        })
    }

    fn finish(self) -> Result<String> {
        self.task.check()?;
        ensure!(
            self.total.is_none_or(|total| total == self.bytes),
            "The download from GEO ended before the whole file arrived."
        );
        Ok(hex(&self.hash.finalize()))
    }
}

impl Read for Download<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.task.check()?;
        let n = self.reader.read(buffer)?;
        self.hash.update(&buffer[..n]);
        self.bytes += n as u64;
        self.task.state.lock().unwrap().progress.done = self.bytes;
        Ok(n)
    }
}

struct DigestWriter<W> {
    writer: W,
    hash: Sha256,
}

impl<W: Write> DigestWriter<W> {
    fn new(writer: W) -> Self {
        Self {
            writer,
            hash: Sha256::new(),
        }
    }

    fn finish(mut self) -> io::Result<String> {
        self.flush()?;
        Ok(hex(&self.hash.finalize()))
    }
}

impl<W: Write> Write for DigestWriter<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let n = self.writer.write(buffer)?;
        self.hash.update(&buffer[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

fn safe_name(title: &str) -> String {
    let mut name = String::with_capacity(title.len());
    for ch in title.chars() {
        name.push(if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_') {
            ch
        } else {
            '.'
        });
    }
    const RESERVED: &[&str] = &[
        "if",
        "else",
        "repeat",
        "while",
        "function",
        "for",
        "in",
        "next",
        "break",
        "TRUE",
        "FALSE",
        "NULL",
        "Inf",
        "NaN",
        "NA",
        "NA_integer_",
        "NA_real_",
        "NA_complex_",
        "NA_character_",
        "...",
        "GeneID",
        GEO_SYMBOL_COLUMN,
    ];
    if !name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        || RESERVED.contains(&name.as_str())
    {
        name.insert(0, 'X');
    }
    name
}

fn unique(base: String, used: &mut HashSet<String>) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    for suffix in 2.. {
        let name = format!("{base}.{suffix}");
        if used.insert(name.clone()) {
            return name;
        }
    }
    unreachable!()
}

struct Selected<'a> {
    sample: &'a GeoSample,
    name: String,
    col: usize,
}

fn selected<'a>(
    header: &[String],
    samples: &'a [GeoSample],
    keep: &HashSet<String>,
) -> Result<Vec<Selected<'a>>> {
    let samples: HashMap<_, _> = samples
        .iter()
        .map(|sample| (sample.gsm.as_str(), sample))
        .collect();
    let mut used = HashSet::new();
    let chosen = header
        .iter()
        .enumerate()
        .filter(|(_, gsm)| keep.contains(*gsm))
        .map(|(i, gsm)| {
            let sample = samples
                .get(gsm.as_str())
                .with_context(|| format!("The GEO series matrix is missing sample {gsm}."))?;
            Ok(Selected {
                sample,
                name: unique(safe_name(&sample.title), &mut used),
                col: i + 1,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        chosen.len() == keep.len(),
        "Some chosen samples are no longer in GEO's counts. Look up the study again."
    );
    Ok(chosen)
}

fn filter_counts<'a>(
    mut reader: impl BufRead,
    mut writer: impl Write,
    samples: &'a [GeoSample],
    keep: &HashSet<String>,
) -> Result<Vec<Selected<'a>>> {
    let header = counts_header(&mut reader)?;
    let chosen = selected(&header, samples, keep)?;
    write!(writer, "GeneID")?;
    for sample in &chosen {
        write!(writer, "\t{}", sample.name)?;
    }
    writeln!(writer)?;
    let mut line = String::new();
    let mut rows = 0usize;
    while reader.read_line(&mut line)? != 0 {
        let mut cells = line.trim_end_matches(['\r', '\n']).split('\t');
        let gene = cells.next().unwrap_or_default();
        ensure!(
            !gene.is_empty() && gene.bytes().all(|b| b.is_ascii_digit()),
            "GEO's counts contain an invalid gene ID."
        );
        write!(writer, "{gene}")?;
        let mut next = chosen.iter().peekable();
        let mut width = 0;
        for (col, value) in cells.enumerate() {
            width += 1;
            if next.peek().is_some_and(|sample| sample.col == col + 1) {
                ensure!(
                    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()),
                    "GEO's raw counts must be whole, nonnegative numbers."
                );
                write!(writer, "\t{value}")?;
                next.next();
            }
        }
        ensure!(
            width == header.len(),
            "GEO's counts have a row with the wrong number of samples."
        );
        writeln!(writer)?;
        rows += 1;
        line.clear();
    }
    ensure!(rows != 0, "GEO's counts table has no genes.");
    Ok(chosen)
}

fn tsv_field(writer: &mut impl Write, value: &str) -> io::Result<()> {
    let mut bytes = value.bytes();
    if bytes.any(|b| matches!(b, b'\t' | b'\n' | b'\r' | b'"')) {
        write!(writer, "\"{}\"", value.replace('"', "\"\""))
    } else {
        writer.write_all(value.as_bytes())
    }
}

fn sample_sheet(
    path: &Path,
    samples: &[Selected<'_>],
    labels: &[String],
    authors: Option<&[GeoAuthorColumn]>,
) -> Result<String> {
    let mut writer = DigestWriter::new(BufWriter::new(File::create(path)?));
    write!(writer, "sample\tGSM")?;
    let mut used = HashSet::from(["sample".to_owned(), "GSM".to_owned()]);
    if authors.is_some() {
        write!(writer, "\tGEO title\tAuthor column")?;
        used.extend(["GEO title".to_owned(), "Author column".to_owned()]);
    }
    for label in labels {
        write!(writer, "\t")?;
        tsv_field(&mut writer, &unique(label.clone(), &mut used))?;
    }
    writeln!(writer)?;
    for sample in samples {
        write!(writer, "{}\t{}", sample.name, sample.sample.gsm)?;
        if let Some(columns) = authors {
            write!(writer, "\t")?;
            tsv_field(&mut writer, &sample.sample.title)?;
            write!(writer, "\t")?;
            tsv_field(&mut writer, &columns[sample.col].name)?;
        }
        for label in labels {
            write!(writer, "\t")?;
            if let Some(value) = sample.sample.group_value(label) {
                tsv_field(&mut writer, value)?;
            }
        }
        writeln!(writer)?;
    }
    Ok(writer.finish()?)
}

struct Provenance<'a> {
    accession: &'a str,
    genome: &'a str,
    date: String,
}

impl Provenance<'_> {
    fn downloaded(
        &self,
        role: GuidedInputRole,
        name: &str,
        url: &str,
        source_sha256: String,
        sha256: String,
    ) -> GuidedInput {
        GuidedInput {
            role,
            file: format!("data/{name}"),
            sha256,
            source: url.to_owned(),
            sample: None,
            downloaded: Some(GuidedDownload {
                accession: self.accession.to_owned(),
                genome: self.genome.to_owned(),
                date: self.date.clone(),
                sha256: source_sha256,
                authors: None,
            }),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("GEO didn't return the requested gzip file: {0}")]
struct NotGzip(String);

fn keep_gzip(
    geo: &Geo,
    url: &str,
    dir: &Path,
    file: &str,
    stage: GeoStage,
    task: &Task,
) -> Result<String> {
    let path = dir.join(file);
    let part = path.with_extension("gz.part");
    let sha = Download::retry(geo, url, file, stage, None, task, |download| {
        let mut reader = BufReader::with_capacity(BUFFER, download);
        let mut magic = [0; 2];
        reader.read_exact(&mut magic)?;
        if magic != [0x1f, 0x8b] {
            return Err(NotGzip(url.to_owned()).into());
        }
        let mut writer = BufWriter::new(File::create(&part)?);
        writer.write_all(&magic)?;
        io::copy(&mut reader, &mut writer)?;
        writer.flush()?;
        reader.into_inner().finish()
    })?;
    fs::rename(part, path)?;
    Ok(sha)
}

fn keep_annotation(
    geo: &Geo,
    name: &str,
    data: &Path,
    task: &Task,
    provenance: &Provenance<'_>,
) -> Result<Option<GuidedInput>> {
    let mirror = format!("{}/geo/rnaseq_counts/annot/{name}", geo.ftp);
    let web = format!(
        "{}/geo/download/?format=file&type=rnaseq_counts&file={name}",
        geo.web
    );
    for url in [mirror, web] {
        match keep_gzip(geo, &url, data, name, GeoStage::Annotation, task) {
            Ok(sha) => {
                return Ok(Some(provenance.downloaded(
                    GuidedInputRole::GeneAnnotation,
                    name,
                    &url,
                    sha.clone(),
                    sha,
                )));
            }
            Err(err)
                if err.is::<NotGzip>()
                    || matches!(
                        err.downcast_ref::<DownloadStatus>(),
                        Some(DownloadStatus {
                            status: 403 | 404,
                            ..
                        })
                    ) =>
            {
                // GEO can serve a browser challenge instead of the shared
                // annotation. The raw counts are still usable.
            }
            Err(err) => return Err(err),
        }
    }
    match fs::remove_file(data.join(name).with_extension("gz.part")) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    Ok(None)
}

pub(crate) struct Create {
    pub language: GuidedLanguage,
    pub accession: String,
    pub parent: String,
    pub name: String,
    pub samples: Vec<String>,
    pub group: Option<String>,
    pub also_use: Vec<String>,
    pub combine: Vec<String>,
    pub source: GeoCountSource,
}

struct Factors<'a> {
    compare: Option<&'a str>,
    also_use: &'a [String],
    combine: &'a [String],
}

pub(crate) fn create(request: Create, task: &Task) -> Result<PathBuf> {
    let Create {
        language,
        accession: query,
        parent,
        name,
        samples,
        group,
        also_use,
        combine,
        source,
    } = request;
    let id = accession(&query)?;
    let n = samples.len();
    let keep: HashSet<_> = samples.into_iter().collect();
    ensure!(
        !keep.is_empty() && keep.len() == n,
        "Choose the samples to keep from GEO."
    );
    task.check()?;
    ensure!(combine.len() != 1, "Choose at least two labels to combine.");
    ensure!(
        combine
            .iter()
            .enumerate()
            .all(|(ix, label)| !combine[..ix].contains(label)),
        "Choose each label to combine only once."
    );
    let factors = Factors {
        compare: group.as_deref().filter(|_| combine.is_empty()),
        also_use: if source == GeoCountSource::Tenx {
            &[]
        } else {
            &also_use
        },
        combine: &combine,
    };
    ensure!(
        source == GeoCountSource::Tenx || language == R,
        "Bulk RNA-seq runs in R."
    );
    let made = match &source {
        GeoCountSource::Ready => create_ready(&id, &parent, &name, &keep, factors, task),
        GeoCountSource::Tenx => tenx::create(language, &id, &parent, &name, &keep, factors, task),
        GeoCountSource::Authors { preview, matches } => {
            let prepared = JOBS
                .lock()
                .unwrap()
                .previews
                .iter()
                .find(|(key, data)| key == preview && data.study.accession == id)
                .map(|(_, data)| Arc::clone(data))
                .context(
                    "This count preview is no longer available. Read the authors' file again.",
                )?;
            create_authors(&prepared, &parent, &name, &keep, factors, matches, task)
        }
    };
    if let Err(err) = task.seal() {
        if let Ok(path) = made {
            fs::remove_dir_all(path)?;
        }
        return Err(err.into());
    }
    if made.is_ok()
        && let GeoCountSource::Authors { preview, .. } = source
    {
        cancel(&preview);
    }
    made
}

struct Prepared {
    study: GeoStudy,
    table: counts::Table,
    downloads: Vec<supplementary::Source>,
    columns: Vec<GeoAuthorColumn>,
    rounded_from: Option<String>,
    matrix_files: tempfile::TempDir,
    matrices: Vec<GuidedInput>,
    date: String,
}

pub(crate) fn preview_authors(
    query: &str,
    choice: &GeoAuthorChoice,
    task: &Task,
) -> Result<GeoAuthorPreview> {
    let id = accession(query)?;
    let geo = Geo::new();
    task.check()?;
    let Description {
        mut study,
        matrices,
        supplementary_listing,
        ..
    } = geo.describe(&id)?;
    task.check()?;
    let (soft, page) = supplementary_listing.context("Choose one study from this SuperSeries.")?;
    let matrix_files = tempfile::tempdir()?;
    let provenance = Provenance {
        accession: &id,
        genome: "",
        date: record::today(),
    };
    let (matrices, meta) = keep_matrices(
        &geo,
        &matrices,
        matrix_files.path(),
        &mut study,
        &provenance,
        true,
        task,
    )?;
    ensure!(
        !study.samples.is_empty(),
        "GEO didn't publish sample information for {id}. Sandhill can't match the counts."
    );
    let files = supplementary::discover(
        &geo,
        &id,
        &soft,
        &page,
        &meta.supplementary,
        &[],
        Some(task),
    );
    task.check()?;
    let supplementary::ReadSet {
        name,
        table,
        downloads,
    } = supplementary::read(&geo, &files.authors, choice, task)?;
    task.stage(GeoStage::Reading, None);
    let preview = table.preview(name, &study.samples);
    let rounded_from = match &preview.verdict {
        GeoAuthorVerdict::Refused { .. } => {
            task.seal()?;
            return Ok(preview);
        }
        GeoAuthorVerdict::Estimated { tool } => Some(tool.clone()),
        GeoAuthorVerdict::Raw => None,
    };
    task.publish(Prepared {
        study,
        table,
        downloads,
        columns: preview.columns.clone(),
        rounded_from,
        matrix_files,
        matrices,
        date: provenance.date,
    })?;
    Ok(preview)
}

fn keep_matrices(
    geo: &Geo,
    files: &[(String, String)],
    data: &Path,
    study: &mut GeoStudy,
    provenance: &Provenance<'_>,
    allow_missing: bool,
    task: &Task,
) -> Result<(Vec<GuidedInput>, MatrixMeta)> {
    let mut inputs = Vec::with_capacity(files.len() + 3);
    let mut meta = MatrixMeta::default();
    for (url, name) in files {
        let sha = match keep_gzip(geo, url, data, name, GeoStage::Matrix, task) {
            Err(err)
                if allow_missing
                    && err
                        .downcast_ref::<DownloadStatus>()
                        .is_some_and(|err| err.status == 404) =>
            {
                continue;
            }
            result => result?,
        };
        meta.extend(series_matrix(
            BufReader::new(MultiGzDecoder::new(File::open(data.join(name))?)),
            study,
        )?);
        inputs.push(provenance.downloaded(
            GuidedInputRole::SeriesMatrix,
            name,
            url,
            sha.clone(),
            sha,
        ));
    }
    Ok((inputs, meta))
}

fn create_authors(
    prepared: &Prepared,
    parent: &str,
    name: &str,
    keep: &HashSet<String>,
    factors: Factors<'_>,
    matches: &[GeoAuthorMatch],
    task: &Task,
) -> Result<PathBuf> {
    let study = &prepared.study;
    let mut resolved = vec![None; prepared.columns.len()];
    let samples: HashMap<_, _> = study.samples.iter().map(|s| (s.gsm.as_str(), s)).collect();
    let mut matched = HashSet::with_capacity(matches.len());
    for entry in matches {
        let proposal = prepared
            .columns
            .get(entry.column)
            .context("A column is missing from the count preview. Read the authors' file again.")?;
        ensure!(
            samples.contains_key(entry.gsm.as_str())
                && matched.insert(entry.gsm.as_str())
                && resolved[entry.column].is_none(),
            "Match each column to a different GEO sample."
        );
        if entry.method.automatic() || entry.method == GeoMatchMethod::Guess {
            ensure!(
                proposal.method == Some(entry.method)
                    && proposal.gsm.as_deref() == Some(entry.gsm.as_str()),
                "The count preview's matching has changed. Confirm your matches again."
            );
        }
        resolved[entry.column] = Some(entry);
    }
    let mut used = ["GeneID", "EnsemblID", "Symbol", GEO_SYMBOL_COLUMN]
        .map(String::from)
        .into_iter()
        .collect();
    let chosen: Vec<_> = resolved
        .iter()
        .flatten()
        .filter(|entry| keep.contains(&entry.gsm))
        .map(|entry| {
            let sample = samples[entry.gsm.as_str()];
            Selected {
                sample,
                name: unique(safe_name(&sample.title), &mut used),
                col: entry.column,
            }
        })
        .collect();
    ensure!(
        chosen.len() == keep.len(),
        "Confirm a matching count column for every sample being kept."
    );
    validate_factors(&factors, &chosen)?;

    let provenance = Provenance {
        accession: &study.accession,
        genome: "",
        date: prepared.date.clone(),
    };
    guided::create_with_inputs(GuidedKind::BulkRnaseq, R, parent, name, |data| {
        task.stage(GeoStage::Creating, None);
        let mut inputs = prepared.matrices.clone();
        for input in &inputs {
            task.check()?;
            let file = input
                .file
                .strip_prefix("data/")
                .expect("saved GEO matrix path");
            fs::copy(prepared.matrix_files.path().join(file), data.join(file))?;
        }
        let name = format!("{}_counts.tsv", study.accession);
        let mut output = DigestWriter::new(BufWriter::with_capacity(
            BUFFER,
            File::create(data.join(&name))?,
        ));
        prepared
            .table
            .write(&mut output, chosen.iter().map(|s| (s.col, s.name.as_str())))?;
        let local_sha = output.finish()?;
        let files: Vec<_> = prepared
            .downloads
            .iter()
            .map(|item| GuidedAuthorFile {
                name: item.file.name.clone(),
                url: item.file.url.clone(),
                sha256: item.sha256.clone(),
            })
            .collect();
        let (url, source_sha) = if let [file] = files.as_slice() {
            (file.url.as_str(), file.sha256.clone())
        } else {
            (study.url.as_str(), String::new())
        };
        let mut counts = provenance.downloaded(
            GuidedInputRole::AuthorCounts,
            &name,
            url,
            source_sha,
            local_sha,
        );
        counts
            .downloaded
            .as_mut()
            .expect("downloaded input")
            .authors = Some(GuidedAuthorCounts {
            files,
            matches: chosen
                .iter()
                .map(|sample| {
                    let matching = resolved[sample.col].expect("chosen column was matched");
                    GuidedAuthorMatch {
                        column: prepared.columns[sample.col].name.clone(),
                        gsm: matching.gsm.clone(),
                        method: matching.method,
                    }
                })
                .collect(),
            rounded_from: prepared.rounded_from.clone(),
            gene_symbols: prepared.table.has_gene_symbols(),
        });
        inputs.push(counts);
        finish_inputs(
            data,
            study,
            &chosen,
            Some(&prepared.columns),
            factors,
            inputs,
            task,
        )
    })
}

fn create_ready(
    id: &str,
    parent: &str,
    name: &str,
    keep: &HashSet<String>,
    factors: Factors<'_>,
    task: &Task,
) -> Result<PathBuf> {
    let geo = Geo::new();
    task.check()?;
    let description = geo.describe(id);
    task.check()?;
    let Description {
        mut study,
        matrices,
        ready,
        ..
    } = description?;
    let ready = match (ready, &study.availability) {
        (Some(ready), _) => ready,
        (_, GeoAvailability::SuperSeries { parts }) => bail!(
            "This is a group of studies (a SuperSeries). Choose one: {}.",
            parts.join(", ")
        ),
        _ => bail!("{NO_COUNTS} {}", study.url),
    };
    let provenance = Provenance {
        accession: id,
        genome: &ready.genome,
        date: record::today(),
    };
    guided::create_with_inputs(GuidedKind::BulkRnaseq, R, parent, name, |data| {
        let (mut inputs, meta) =
            keep_matrices(&geo, &matrices, data, &mut study, &provenance, false, task)?;
        study.samples.retain(|sample| keep.contains(&sample.gsm));
        if let Err(err) = geo.enrich(&mut study.samples, &meta.links, Some(task)) {
            tracing::debug!(%err, "BioSample lookup failed");
        }
        task.check()?;
        let name = format!("{id}_raw_counts.tsv.gz");
        let path = data.join(&name);
        let part = path.with_extension("gz.part");
        let counts_file = ready.counts.rsplit('/').next().unwrap_or(&name);
        let (chosen, source_sha, local_sha) = Download::retry(
            &geo,
            &ready.counts,
            counts_file,
            GeoStage::Counts,
            None,
            task,
            |mut download| {
                let mut output = GzEncoder::new(
                    DigestWriter::new(BufWriter::with_capacity(BUFFER, File::create(&part)?)),
                    Compression::fast(),
                );
                let chosen = filter_counts(
                    BufReader::with_capacity(BUFFER, MultiGzDecoder::new(&mut download)),
                    &mut output,
                    &study.samples,
                    keep,
                )
                .context("Sandhill couldn't read the raw counts from GEO")?;
                Ok((chosen, download.finish()?, output.finish()?.finish()?))
            },
        )?;
        validate_factors(&factors, &chosen)?;
        fs::rename(part, path)?;
        inputs.push(provenance.downloaded(
            GuidedInputRole::Counts,
            &name,
            &ready.counts,
            source_sha,
            local_sha,
        ));
        if let Some(name) = &ready.annotation
            && let Some(annotation) = keep_annotation(&geo, name, data, task, &provenance)?
        {
            inputs.push(annotation);
        }
        finish_inputs(data, &study, &chosen, None, factors, inputs, task)
    })
}

fn validate_factors(factors: &Factors<'_>, chosen: &[Selected<'_>]) -> Result<()> {
    if let Some(group) = factors.compare {
        ensure!(
            geo_groups(chosen.iter().map(|item| item.sample))
                .choices
                .contains(&group),
            "The chosen label doesn't group the samples being kept."
        );
    }
    for label in factors.combine {
        ensure!(
            label != GEO_TITLE_GROUP,
            "Choose GEO labels to combine, not the sample titles."
        );
        ensure!(
            geo_group_values_vary(chosen.iter().map(|item| item.sample), label),
            "The label {label} doesn't vary among the samples being kept."
        );
    }
    Ok(())
}

fn finish_inputs(
    data: &Path,
    study: &GeoStudy,
    chosen: &[Selected<'_>],
    columns: Option<&[GeoAuthorColumn]>,
    selection: Factors<'_>,
    mut inputs: Vec<GuidedInput>,
    task: &Task,
) -> Result<(Vec<GuidedInput>, QuickCard)> {
    task.stage(GeoStage::Creating, None);
    let mut labels = labels(study);
    if selection.compare == Some(GEO_TITLE_GROUP) {
        labels.push(GEO_TITLE_GROUP.to_owned());
    }
    let sheet = format!("{}_samples.tsv", study.accession);
    let sha256 = sample_sheet(&data.join(&sheet), chosen, &labels, columns)?;
    inputs.push(GuidedInput {
        role: GuidedInputRole::SampleSheet,
        file: format!("data/{sheet}"),
        sha256,
        source: study.url.clone(),
        downloaded: None,
        sample: None,
    });
    let factors = if selection.combine.is_empty() {
        let mut factors = Vec::new();
        factors.extend(selection.compare.map(|label| geo_factor(label, chosen)));
        for label in selection.also_use {
            if label != GEO_TITLE_GROUP
                && !factors.iter().any(|factor| factor.name == *label)
                && geo_group_values_vary(chosen.iter().map(|item| item.sample), label)
            {
                factors.push(geo_factor(label, chosen));
            }
        }
        factors
    } else {
        let parts: Vec<_> = selection
            .combine
            .iter()
            .map(|label| geo_factor(label, chosen))
            .collect();
        let parts: Vec<_> = parts.iter().collect();
        vec![QuickFactor::combine(&parts).expect("at least two combined labels")]
    };
    let organism = match study.organism.as_str() {
        "Homo sapiens" => Some("human"),
        "Mus musculus" => Some("mouse"),
        "" => None,
        organism => Some(organism),
    };
    let card = QuickCard {
        factors: Some(Known::told(factors)),
        organism: organism.map(|value| Known::told(value.to_owned())),
        sources: inputs.iter().map(|input| input.source.clone()).collect(),
        ..QuickCard::default()
    };
    task.check()?;
    Ok((inputs, card))
}

#[cfg(test)]
mod tests {
    use super::{
        Listing, accession, bucket, counts_header, filter_counts, geo_factor, labels,
        merge_biosamples, safe_name, series_matrix, soft_series,
    };
    use sandhill_proto::{
        GEO_SOURCE_NAME, GEO_TITLE_GROUP, GeoAvailability, GeoSample, geo_group_names, geo_groups,
    };
    use std::collections::HashSet;

    const READY: &str = include_str!("../../tests/fixtures/geo/GSE159851.html");
    const SOFT: &str = include_str!("../../tests/fixtures/geo/GSE159851.soft");
    const MATRIX: &str = include_str!("../../tests/fixtures/geo/GSE159851.matrix.txt");
    const BIOSAMPLE: &str = include_str!("../../tests/fixtures/geo/GSE159851.biosample.xml");
    const COUNTS: &str = include_str!("../../tests/fixtures/geo/GSE159851.counts.tsv");
    const NO_COUNTS: &str = include_str!("../../tests/fixtures/geo/GSE2553.html");
    const SUPER: &str = include_str!("../../tests/fixtures/geo/GSE10143.soft");

    #[test]
    fn recognizes_study_numbers_and_pasted_geo_addresses() {
        for valid in [
            "159851",
            " gse159851 ",
            "https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE159851",
        ] {
            assert_eq!(accession(valid).unwrap(), "GSE159851");
        }
        for invalid in [
            "",
            "gse",
            "+123",
            "gse0",
            "GSM4849463",
            "https://example.com/?acc=GSE159851",
        ] {
            assert!(accession(invalid).is_err(), "{invalid}");
        }
        assert_eq!(bucket("GSE159851"), "GSE159nnn");
        assert_eq!(bucket("GSE37"), "GSEnnn");
    }

    #[test]
    fn only_ncbi_raw_links_mark_ready() {
        let real = Listing::parse(READY, "GSE159851").unwrap();
        let ready = real.ready.unwrap();
        assert_eq!(ready.genome, "GRCh38.p13");
        assert_eq!(ready.counts, "GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz");
        assert_eq!(
            ready.annotation.as_deref(),
            Some("Human.GRCh38.p13.annot.tsv.gz")
        );
        let no_annotation =
            READY.replace("Human.GRCh38.p13.annot.tsv.gz", "Human.other.annot.tsv.gz");
        let ready = Listing::parse(&no_annotation, "GSE159851")
            .unwrap()
            .ready
            .unwrap();
        assert_eq!(ready.species, "Homo sapiens");
        assert!(ready.annotation.is_none());
        assert!(
            Listing::parse(NO_COUNTS, "GSE2553")
                .unwrap()
                .ready
                .is_none()
        );
        assert!(Listing::parse("<title>Checking your browser</title>", "GSE159851").is_err());
    }

    #[test]
    fn distinguishes_superseries_and_suggests_replicated_groups_from_ready_samples() {
        let (super_series, _) = soft_series(SUPER, "GSE10143").unwrap();
        assert_eq!(
            super_series.availability,
            GeoAvailability::SuperSeries {
                parts: ["GSE10140", "GSE10141", "GSE10142"]
                    .map(str::to_owned)
                    .to_vec()
            },
        );
        let (mut study, _) = soft_series(SOFT, "GSE159851").unwrap();
        series_matrix(MATRIX.as_bytes(), &mut study).unwrap();
        assert_eq!(study.samples.len(), 17);
        assert_eq!(study.organism, "Homo sapiens");
        assert_eq!(study.samples[0].title, "GBM_3");
        let ids = counts_header(&mut COUNTS.as_bytes()).unwrap();
        study.samples.retain(|sample| ids.contains(&sample.gsm));
        assert_eq!(study.samples.len(), 13);
        let groups = geo_groups(&study.samples);
        assert_eq!(groups.suggested, Some(GEO_SOURCE_NAME));
        assert!(groups.choices.contains(&"tissue source"));
        assert!(!groups.choices.contains(&"cell type"));
        assert!(labels(&study).iter().any(|label| label == "cell type"));

        let keep = ["GSM4848463", "GSM4848464", "GSM4848469", "GSM4848470"]
            .map(str::to_owned)
            .into_iter()
            .collect();
        let selected = super::selected(&ids, &study.samples, &keep).unwrap();
        let factor = geo_factor(GEO_TITLE_GROUP, &selected);
        assert_eq!(factor.levels, ["control", "GBM"]);
        assert_eq!(factor.assignments[0], ("GBM_3".into(), "GBM".into()));
        assert_eq!(
            factor.assignments[2],
            ("control_11".into(), "control".into())
        );
    }

    #[test]
    fn merges_biosample_labels_and_uses_the_harmonized_values() {
        let (mut study, _) = soft_series(SOFT, "GSE159851").unwrap();
        let links = series_matrix(MATRIX.as_bytes(), &mut study).unwrap().links;
        assert_eq!(links["GSM4848463"], "SAMN16516697");
        for sample in &mut study.samples[..2] {
            sample.characteristics.remove("cell type");
        }
        let sample = &mut study.samples[0];
        *sample.characteristics.get_mut("tissue source").unwrap() = "GEO's description".into();
        assert_eq!(sample.characteristics["Sex"], "M");

        // An incomplete response must not modify the corresponding GEO labels.
        let before = study.samples[..2].to_vec();
        let incomplete =
            ["<BioSampleSet><BioSample accession=\"SAMN16516697\"/></BioSampleSet>".into()];
        assert!(merge_biosamples(&mut study.samples[..2], &links, &incomplete).is_err());
        assert_eq!(study.samples[..2], before);

        merge_biosamples(&mut study.samples[..2], &links, &[BIOSAMPLE.to_owned()]).unwrap();
        let labels = &study.samples[0].characteristics;
        assert_eq!(labels["Sex"], "male");
        assert_eq!(labels["tissue source"], "GEO's description");
        assert_eq!(labels["cell type"], "endothelial cell enriched sample");
        assert_eq!(labels[GEO_SOURCE_NAME], "human glioblastoma multiforme");
        assert_eq!(labels.len(), 4, "{labels:?}");
    }

    #[test]
    fn descriptive_names_must_match_the_partition_and_trim_only_complete_words() {
        let mut samples: Vec<_> = ["A", "A", "A", "B", "B", "B"]
            .into_iter()
            .enumerate()
            .map(|(i, title)| GeoSample {
                gsm: format!("GSM{}", i + 1),
                title: format!("{title}_{}", i + 1),
                characteristics: [
                    (
                        GEO_SOURCE_NAME.into(),
                        if i % 2 == 0 {
                            "mismatched one"
                        } else {
                            "mismatched two"
                        }
                        .into(),
                    ),
                    (
                        "condition".into(),
                        if title == "A" {
                            "Mouse treated brain tissue"
                        } else {
                            "mouse untreated brain tissue"
                        }
                        .into(),
                    ),
                ]
                .into(),
            })
            .collect();
        assert_eq!(geo_groups(&samples).suggested, Some("condition"));
        let names = geo_group_names(&samples, "condition");
        assert_eq!(names["Mouse treated brain tissue"], "treated");
        assert_eq!(names["mouse untreated brain tissue"], "untreated");

        samples[0]
            .characteristics
            .insert("condition".into(), "mouse".into());
        assert_eq!(geo_groups(&samples).suggested, Some(GEO_TITLE_GROUP));
        assert!(geo_group_names(&samples, "condition").is_empty());
    }

    #[test]
    fn tests_group_choices_against_kept_samples_and_never_suggests_demographics() {
        let samples: Vec<_> = ["warm", "warm", "cold", "cold", "other"]
            .into_iter()
            .enumerate()
            .map(|(i, level)| GeoSample {
                gsm: format!("GSM{}", i + 1),
                title: format!("{}-{}", level, i + 1),
                characteristics: [
                    ("Sex".into(), if i % 2 == 0 { "F" } else { "M" }.into()),
                    (
                        "Age (years)".into(),
                        if i % 2 == 0 { "40" } else { "28" }.into(),
                    ),
                    ("Gender".into(), if i % 2 == 0 { "F" } else { "M" }.into()),
                    ("Donor_ID".into(), if i % 2 == 0 { "A" } else { "B" }.into()),
                    (
                        "PatientID".into(),
                        if i % 2 == 0 { "A" } else { "B" }.into(),
                    ),
                    (
                        "Individual code".into(),
                        if i % 2 == 0 { "A" } else { "B" }.into(),
                    ),
                    ("singleton".into(), i.to_string()),
                    ("uniform".into(), "same".into()),
                ]
                .into(),
            })
            .collect();
        let all = geo_groups(&samples);
        assert_eq!(all.suggested, None);
        assert!(all.choices.contains(&"Sex"));
        assert!(!all.choices.contains(&"singleton"));
        assert!(!all.choices.contains(&"uniform"));
        let retained = geo_groups(&samples[..4]);
        assert_eq!(retained.suggested, Some(GEO_TITLE_GROUP));
        assert!(!geo_groups(&samples[..2]).choices.contains(&GEO_TITLE_GROUP));
        let header: Vec<_> = samples.iter().map(|sample| sample.gsm.clone()).collect();
        let chosen = super::selected(&header, &samples, &header.iter().cloned().collect()).unwrap();
        assert_eq!(
            geo_factor(GEO_TITLE_GROUP, &chosen).levels,
            ["warm", "cold", "other"]
        );
    }

    #[test]
    fn filters_counts_in_order_and_keeps_unique_r_names() {
        let (mut study, _) = soft_series(SOFT, "GSE159851").unwrap();
        series_matrix(MATRIX.as_bytes(), &mut study).unwrap();
        study.samples[0].title = "1 sample!".into();
        study.samples[1].title = "1 sample?".into();
        let keep = HashSet::from(["GSM4848464".to_owned(), "GSM4848463".to_owned()]);
        let mut output = Vec::new();
        filter_counts(COUNTS.as_bytes(), &mut output, &study.samples, &keep).unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.starts_with("GeneID\tX1.sample.\tX1.sample..2\n100287102\t11\t5\n"));
        assert_eq!(safe_name("NA"), "XNA");
        assert_eq!(safe_name("gene_symbol"), "Xgene_symbol");
    }
}
