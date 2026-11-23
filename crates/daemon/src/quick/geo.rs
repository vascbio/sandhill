//! Start a bulk analysis with NCBI-generated GEO counts. GEO's listing tells
//! us whether it has raw counts and which annotation goes with their genome.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use sandhill_proto::{
    CANCELLED_ERROR, GEO_SYMBOL_COLUMN, GEO_TITLE_GROUP, GeoAvailability, GeoProgress, GeoSample,
    GeoStage, GeoStudy, GuidedDownload, GuidedInput, GuidedInputRole, GuidedKind, Known, QuickCard,
    QuickFactor, geo_groups, hex,
};
use scraper::{Html, Selector};
use sha2::{Digest, Sha256};
use ureq::http::Uri;

use super::{guided, record, sources};

const WEB: &str = "https://www.ncbi.nlm.nih.gov";
const FTP: &str = "https://ftp.ncbi.nlm.nih.gov";
const BUFFER: usize = 64 * 1024;
const METADATA_LIMIT: u64 = 16 * 1024 * 1024;
const UNREACHABLE: &str = "Sandhill couldn't reach GEO.";
const NO_COUNTS: &str = "GEO has no ready counts for this study, so Sandhill can't set it up. Its own files are on its GEO page.";

struct State {
    cancelled: bool,
    finished: bool,
    progress: GeoProgress,
}

type SharedState = Arc<Mutex<State>>;
static TASKS: LazyLock<Mutex<HashMap<String, SharedState>>> = LazyLock::new(Default::default);

pub(crate) struct Task {
    id: String,
    state: SharedState,
}

impl Task {
    pub(crate) fn start(id: String) -> Result<Self> {
        let mut tasks = TASKS.lock().unwrap();
        ensure!(
            !tasks.contains_key(&id),
            "This GEO download is already running."
        );
        let state = Arc::new(Mutex::new(State {
            cancelled: false,
            finished: false,
            progress: GeoProgress {
                stage: GeoStage::LookingUp,
                done: 0,
                total: None,
            },
        }));
        tasks.insert(id.clone(), state.clone());
        Ok(Self { id, state })
    }

    fn check(&self) -> io::Result<()> {
        if self.state.lock().unwrap().cancelled {
            return Err(cancelled());
        }
        Ok(())
    }

    fn stage(&self, stage: GeoStage, total: Option<u64>) {
        self.state.lock().unwrap().progress = GeoProgress {
            stage,
            done: 0,
            total,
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
}

fn cancelled() -> io::Error {
    io::Error::other(format!("{CANCELLED_ERROR} GEO download stopped"))
}

impl Drop for Task {
    fn drop(&mut self) {
        TASKS.lock().unwrap().remove(&self.id);
    }
}

pub(crate) fn progress(id: &str) -> Option<GeoProgress> {
    let task = TASKS.lock().unwrap().get(id)?.clone();
    let state = task.lock().unwrap();
    (!state.finished).then_some(state.progress)
}

pub(crate) fn cancel(id: &str) -> bool {
    let Some(task) = TASKS.lock().unwrap().get(id).cloned() else {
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
    download: ureq::Agent,
    web: String,
    ftp: String,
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
            download,
            web: origin("SANDHILL_GEO_WEB", WEB),
            ftp: origin("SANDHILL_GEO_FTP", FTP),
        }
    }

    fn page(&self, url: &str) -> Result<String> {
        self.metadata
            .get(url)
            .call()?
            .body_mut()
            .with_config()
            .limit(METADATA_LIMIT)
            .read_to_string()
            .map_err(Into::into)
    }

    fn describe(&self, accession: &str) -> Result<Description> {
        let page = format!(
            "{}/geo/query/acc.cgi?acc={accession}&targ=self&form=text&view=quick",
            self.web
        );
        let soft = self.page(&page).context(UNREACHABLE)?;
        let (mut study, platforms) = soft_series(&soft, accession)?;
        let bucket = bucket(accession);
        let matrix_dir = format!("{}/geo/series/{bucket}/{accession}/matrix", self.ftp);
        let standard_matrix = format!("{accession}_series_matrix.txt.gz");
        if matches!(study.availability, GeoAvailability::SuperSeries { .. }) {
            return Ok(Description {
                study,
                matrices: vec![],
                ready: None,
            });
        }
        let page = self
            .page(&format!("{}/geo/download/?acc={accession}", self.web))
            .context(UNREACHABLE)?;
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
                species: files.species,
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
            availability,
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
    species: &'static str,
}

struct Description {
    study: GeoStudy,
    matrices: Vec<(String, String)>,
    ready: Option<Ready>,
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

fn series_matrix(mut reader: impl BufRead, study: &mut GeoStudy) -> Result<()> {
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
                "!Sample_geo_accession" | "!Sample_title" | "!Sample_organism_ch1"
            ) || field.starts_with("!Sample_characteristics_ch"))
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
        study.samples.push(GeoSample {
            gsm: id.into(),
            title,
            characteristics: BTreeMap::new(),
        });
    }
    for (field, cells) in &fields {
        if !field.starts_with("!Sample_characteristics_ch") {
            continue;
        }
        for (sample, cell) in study.samples[start..]
            .iter_mut()
            .zip(cells.split('\t').map(unquote))
        {
            let cell = cell.trim();
            if cell.is_empty() {
                continue;
            }
            let (label, value) = cell
                .split_once(':')
                .map_or(("characteristics", cell), |(l, v)| (l.trim(), v.trim()));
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
    let mut factor = QuickFactor::from_pairs(
        label.to_owned(),
        chosen
            .iter()
            .filter_map(|item| {
                Some((
                    item.name.clone(),
                    item.sample.group_value(label)?.to_owned(),
                ))
            })
            .collect(),
    );
    if let Some(reference) = factor.levels.iter().position(|level| control_level(level)) {
        factor.levels[..=reference].rotate_right(1);
    }
    factor
}

fn control_level(level: &str) -> bool {
    let mut previous = "";
    for word in level
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if [
            "control",
            "ctrl",
            "normal",
            "healthy",
            "untreated",
            "vehicle",
            "mock",
            "wildtype",
            "wt",
            "baseline",
            "nontumor",
        ]
        .iter()
        .any(|control| word.eq_ignore_ascii_case(control))
            || previous.eq_ignore_ascii_case("wild") && word.eq_ignore_ascii_case("type")
            || previous.eq_ignore_ascii_case("non") && word.eq_ignore_ascii_case("tumor")
        {
            return true;
        }
        previous = word;
    }
    false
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

pub(crate) fn lookup(query: &str) -> Result<GeoStudy> {
    let id = accession(query)?;
    let geo = Geo::new();
    let Description {
        mut study,
        matrices,
        ready,
    } = geo.describe(&id)?;
    for (url, _) in matrices {
        let response = match geo.metadata.get(url).call() {
            Err(ureq::Error::StatusCode(404)) if ready.is_none() => continue,
            result => result.context(UNREACHABLE)?,
        };
        let reader = BufReader::new(MultiGzDecoder::new(response.into_body().into_reader()));
        series_matrix(reader, &mut study).context(UNREACHABLE)?;
    }
    if let Some(ready) = ready {
        let response = geo
            .metadata
            .get(&ready.counts)
            .call()
            .context(UNREACHABLE)?;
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
    }
    study.labels = labels(&study);
    study.suggested_group = geo_groups(&study.samples).suggested.map(str::to_owned);
    Ok(study)
}

struct Download<'a> {
    reader: ureq::BodyReader<'static>,
    task: &'a Task,
    bytes: u64,
    total: Option<u64>,
    hash: Sha256,
}

impl<'a> Download<'a> {
    fn open(geo: &Geo, url: &str, stage: GeoStage, task: &'a Task) -> Result<Self> {
        task.check()?;
        task.stage(stage, None);
        let response = geo
            .download
            .get(url)
            .call()
            .with_context(|| format!("Sandhill couldn't download {url} from GEO."))?;
        let total = response
            .headers()
            .get("content-length")
            .and_then(|n| n.to_str().ok()?.parse().ok());
        task.stage(stage, total);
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

fn sample_sheet(path: &Path, samples: &[Selected<'_>], labels: &[String]) -> Result<String> {
    let mut writer = DigestWriter::new(BufWriter::new(File::create(path)?));
    write!(writer, "sample\tGSM")?;
    let mut used = HashSet::from(["sample".to_owned(), "GSM".to_owned()]);
    for label in labels {
        write!(writer, "\t")?;
        tsv_field(&mut writer, &unique(label.clone(), &mut used))?;
    }
    writeln!(writer)?;
    for sample in samples {
        write!(writer, "{}\t{}", sample.name, sample.sample.gsm)?;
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
            }),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("GEO didn't return the requested gzip file: {0}")]
struct NotGzip(String);

fn keep_gzip(geo: &Geo, url: &str, path: &Path, stage: GeoStage, task: &Task) -> Result<String> {
    let mut reader = BufReader::with_capacity(BUFFER, Download::open(geo, url, stage, task)?);
    let mut magic = [0; 2];
    reader.read_exact(&mut magic)?;
    if magic != [0x1f, 0x8b] {
        return Err(NotGzip(url.to_owned()).into());
    }
    let part = path.with_extension("gz.part");
    let mut writer = BufWriter::new(File::create(&part)?);
    writer.write_all(&magic)?;
    io::copy(&mut reader, &mut writer)?;
    writer.flush()?;
    let sha = reader.into_inner().finish()?;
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
    let path = data.join(name);
    let mirror = format!("{}/geo/rnaseq_counts/annot/{name}", geo.ftp);
    let web = format!(
        "{}/geo/download/?format=file&type=rnaseq_counts&file={name}",
        geo.web
    );
    for url in [mirror, web] {
        match keep_gzip(geo, &url, &path, GeoStage::Annotation, task) {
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
                        err.downcast_ref::<ureq::Error>(),
                        Some(ureq::Error::StatusCode(403 | 404))
                    ) =>
            {
                // GEO can serve a browser challenge instead of the shared
                // annotation. The raw counts are still usable.
            }
            Err(err) => return Err(err),
        }
    }
    Ok(None)
}

pub(crate) fn create(
    query: &str,
    parent: &str,
    name: &str,
    samples: Vec<String>,
    group: Option<&str>,
    task: &Task,
) -> Result<PathBuf> {
    let id = accession(query)?;
    let n = samples.len();
    let keep: HashSet<_> = samples.into_iter().collect();
    ensure!(
        !keep.is_empty() && keep.len() == n,
        "Choose the samples to keep from GEO."
    );
    let geo = Geo::new();
    task.check()?;
    let description = geo.describe(&id);
    task.check()?;
    let Description {
        mut study,
        matrices,
        ready,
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
        accession: &id,
        genome: &ready.genome,
        date: record::today(),
    };
    let made = guided::create_with_inputs(GuidedKind::BulkRnaseq, parent, name, |data| {
        let mut inputs = Vec::with_capacity(3 + matrices.len());
        for (url, name) in &matrices {
            let path = data.join(name);
            let sha = keep_gzip(&geo, url, &path, GeoStage::Matrix, task)?;
            series_matrix(
                BufReader::new(MultiGzDecoder::new(File::open(path)?)),
                &mut study,
            )?;
            inputs.push(provenance.downloaded(
                GuidedInputRole::SeriesMatrix,
                name,
                url,
                sha.clone(),
                sha,
            ));
        }
        let name = format!("{id}_raw_counts.tsv.gz");
        let path = data.join(&name);
        let part = path.with_extension("gz.part");
        let mut download = Download::open(&geo, &ready.counts, GeoStage::Counts, task)?;
        let mut output = GzEncoder::new(
            DigestWriter::new(BufWriter::with_capacity(BUFFER, File::create(&part)?)),
            Compression::fast(),
        );
        let chosen = filter_counts(
            BufReader::with_capacity(BUFFER, MultiGzDecoder::new(&mut download)),
            &mut output,
            &study.samples,
            &keep,
        )
        .context("Sandhill couldn't read the raw counts from GEO.")?;
        if let Some(group) = group {
            ensure!(
                geo_groups(chosen.iter().map(|item| item.sample))
                    .choices
                    .contains(&group),
                "The chosen label doesn't group the samples being kept."
            );
        }
        let mut labels = labels(&study);
        if group == Some(GEO_TITLE_GROUP) {
            labels.push(GEO_TITLE_GROUP.to_owned());
        }
        let source_sha = download.finish()?;
        let local_sha = output.finish()?.finish()?;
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
        task.stage(GeoStage::Creating, None);
        let sheet = format!("{id}_samples.tsv");
        let sha256 = sample_sheet(&data.join(&sheet), &chosen, &labels)?;
        inputs.push(GuidedInput {
            role: GuidedInputRole::SampleSheet,
            file: format!("data/{sheet}"),
            sha256,
            source: study.url.clone(),
            downloaded: None,
            sample: None,
        });
        let factors = group
            .map(|label| geo_factor(label, &chosen))
            .into_iter()
            .collect();
        let card = QuickCard {
            factors: Some(Known::told(factors)),
            organism: Some(Known::told(
                if ready.species == "Homo sapiens" {
                    "human"
                } else {
                    "mouse"
                }
                .into(),
            )),
            sources: inputs.iter().map(|input| input.source.clone()).collect(),
            ..QuickCard::default()
        };
        task.check()?;
        Ok((inputs, card))
    });
    if let Err(err) = task.seal() {
        if let Ok(path) = made {
            fs::remove_dir_all(path)?;
        }
        return Err(err.into());
    }
    made
}

#[cfg(test)]
mod tests {
    use super::{
        Listing, accession, bucket, control_level, counts_header, filter_counts, geo_factor,
        labels, safe_name, series_matrix, soft_series,
    };
    use sandhill_proto::{GEO_TITLE_GROUP, GeoAvailability, GeoSample, geo_groups};
    use std::collections::HashSet;

    const READY: &str = include_str!("../../tests/fixtures/geo/GSE159851.html");
    const SOFT: &str = include_str!("../../tests/fixtures/geo/GSE159851.soft");
    const MATRIX: &str = include_str!("../../tests/fixtures/geo/GSE159851.matrix.txt");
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
        assert_eq!(groups.suggested, Some(GEO_TITLE_GROUP));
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
    fn recognizes_control_words_but_not_substrings() {
        for control in [
            "CONTROL",
            "ctrl",
            "Normal tissue",
            "Healthy donor",
            "untreated",
            "Vehicle (PBS)",
            "mock",
            "wild-type",
            "WT",
            "baseline",
            "Non-tumor",
            "nontumor",
            "BMDM treated with vehicle",
        ] {
            assert!(control_level(control), "{control}");
        }
        for other in [
            "uncontrolled",
            "abnormal",
            "wildlife",
            "highway",
            "mocking",
            "control2",
            "newt",
        ] {
            assert!(!control_level(other), "{other}");
        }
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
