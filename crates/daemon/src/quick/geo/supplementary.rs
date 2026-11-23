//! Discover GEO supplementary files and read the selected author count tables.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use flate2::bufread::MultiGzDecoder;
use sandhill_proto::{GeoAuthorChoice, GeoAuthorFile, GeoSample, GeoStage};
use scraper::{ElementRef, Html, Selector};

use super::{
    BUFFER, Download, FTP, Geo, METADATA_LIMIT, Task, WEB, bucket, counts, number, query_value,
    tenx,
};

pub(super) struct ReadSet {
    pub name: String,
    pub table: counts::Table,
    pub downloads: Vec<Source>,
}

pub(super) struct Source {
    pub file: GeoAuthorFile,
    pub sha256: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Table,
    Tar,
}

fn data_kind(word: &str) -> bool {
    matches!(
        word,
        "fastq" | "fq" | "fasta" | "fa" | "fna" | "bam" | "sam" | "cram" | "bigwig" | "bw" | "sra"
    )
}

fn file_words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|ch: char| !ch.is_ascii_alphanumeric())
}

fn normalized_word(word: &str) -> bool {
    ["fpkm", "rpkm", "tpm", "cpm"]
        .iter()
        .any(|unit| word.eq_ignore_ascii_case(unit))
}

fn normalized_name(name: &str) -> bool {
    file_words(name).any(normalized_word)
}

fn candidate(name: &str) -> Option<Kind> {
    let lower = name.to_ascii_lowercase();
    let stem = lower.strip_suffix(".gz").unwrap_or(&lower);
    let (base, suffix) = stem.rsplit_once('.')?;
    let count_name = file_words(base).any(|word| {
        word.contains("count")
            || word.starts_with("htseq")
            || word.starts_with("quant")
            || word == "raw"
            || normalized_word(word)
    });
    match suffix {
        "tar" | "tgz"
            if count_name
                && !file_words(base).any(data_kind)
                && (suffix == "tar" || stem == lower) =>
        {
            Some(Kind::Tar)
        }
        "csv" | "tsv" | "txt" | "xlsx"
            if count_name || base.ends_with("abundance") || base.ends_with(".genes.results") =>
        {
            Some(Kind::Table)
        }
        "results" if base.ends_with(".genes") => Some(Kind::Table),
        "sf" if base.ends_with("quant") => Some(Kind::Table),
        _ => None,
    }
}

fn file_name(segment: &str) -> Option<Cow<'_, str>> {
    let name = if segment.contains('%') {
        let mut bytes = segment.bytes();
        let mut decoded = Vec::with_capacity(segment.len());
        while let Some(byte) = bytes.next() {
            decoded.push(if byte == b'%' {
                let high = char::from(bytes.next()?).to_digit(16)? as u8;
                let low = char::from(bytes.next()?).to_digit(16)? as u8;
                high * 16 + low
            } else {
                byte
            });
        }
        Cow::Owned(String::from_utf8(decoded).ok()?)
    } else {
        Cow::Borrowed(segment)
    };
    (!name.is_empty()
        && !matches!(name.as_ref(), "." | "..")
        && !name.contains(['/', '\\', ':', '?', '#', '%'])
        && !name.chars().any(char::is_control))
    .then_some(name)
}

fn encoded(name: &str) -> Cow<'_, str> {
    let unreserved =
        |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
    if name.bytes().all(unreserved) {
        return Cow::Borrowed(name);
    }
    let mut result = String::with_capacity(name.len());
    let hex = b"0123456789ABCDEF";
    for byte in name.bytes() {
        if unreserved(byte) {
            result.push(char::from(byte));
        } else {
            result.push('%');
            result.push(char::from(hex[usize::from(byte >> 4)]));
            result.push(char::from(hex[usize::from(byte & 15)]));
        }
    }
    Cow::Owned(result)
}

fn ftp_path<'a>(ftp: &str, url: &'a str) -> Option<&'a str> {
    [
        ftp,
        FTP,
        "ftp://ftp.ncbi.nlm.nih.gov",
        "http://ftp.ncbi.nlm.nih.gov",
    ]
    .into_iter()
    .find_map(|origin| {
        url.strip_prefix(origin)
            .filter(|path| path.starts_with("/geo/"))
    })
}

fn location(path: &str) -> Option<(&str, &str, Cow<'_, str>)> {
    let (directory, name) = path.rsplit_once('/')?;
    let base = directory.strip_prefix("/geo/")?.strip_suffix("/suppl")?;
    let (kind, rest) = base.split_once('/')?;
    let (group, owner) = rest.split_once('/')?;
    let prefix = match kind {
        "series" => "GSE",
        "samples" => "GSM",
        _ => return None,
    };
    if !owner.starts_with(prefix) || number(owner, prefix).is_none() || group != bucket(owner) {
        return None;
    }
    Some((directory, owner, file_name(name)?))
}

fn size(text: &str) -> Option<u64> {
    let text = text.trim();
    let end = text
        .find(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .unwrap_or(text.len());
    let (value, unit) = text.split_at(end);
    let factor = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "b" | "bytes" => return value.parse().ok(),
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let bytes = value.parse::<f64>().ok()? * factor;
    (bytes.is_finite() && bytes < u64::MAX as f64).then_some(bytes.round() as u64)
}

fn listing_size(link: ElementRef<'_>) -> Option<u64> {
    let span = link
        .next_siblings()
        .filter_map(ElementRef::wrap)
        .take_while(|el| el.value().name() != "a")
        .find(|el| {
            el.value()
                .attr("class")
                .is_some_and(|classes| classes.split_ascii_whitespace().any(|c| c == "fsize"))
        })?;
    size(&span.text().collect::<String>())
}

fn lists_reads_only(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let Some((_, formats)) = lower
        .split_once("(contains ")
        .or_else(|| lower.split_once("tar (of "))
    else {
        return false;
    };
    let mut words = formats
        .split(')')
        .next()
        .unwrap_or_default()
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| !matches!(*word, "" | "and" | "or" | "file" | "files" | "gz"));
    words.next().is_some_and(data_kind) && words.all(data_kind)
}

fn read_archive_listing(link: ElementRef<'_>) -> bool {
    // On the download page the archive's member formats appear in its
    // section heading; on accession pages they're in the download row.
    for el in link.ancestors().filter_map(ElementRef::wrap) {
        if el.value().name() == "tr" {
            return lists_reads_only(&el.text().collect::<String>());
        }
        if let Some(heading) = el
            .child_elements()
            .find(|child| child.value().name() == "h2")
        {
            return lists_reads_only(&heading.text().collect::<String>());
        }
    }
    false
}

fn index_size(link: ElementRef<'_>) -> Option<u64> {
    // The HTTPS FTP index is an Apache <pre> listing: the link is followed
    // by its modification date, time and size as a single text node.
    let text = link.next_sibling()?.value().as_text()?;
    size(text.split_ascii_whitespace().nth(2)?)
}

type Files = BTreeMap<String, Option<u64>>;

fn listed_file(owner: &str, name: &str) -> bool {
    candidate(name).is_some()
        || if owner.starts_with("GSM") {
            tenx_name(owner, name)
        } else {
            tenx::whole_study_name(name)
        }
}

fn tenx_name(gsm: &str, name: &str) -> bool {
    gsm_prefix(name).is_some_and(|prefix| prefix.eq_ignore_ascii_case(gsm))
        && tenx::file(name).is_some()
}

fn add(files: &mut Files, path: &str, owner: &str, bytes: Option<u64>) {
    if let Some((dir, id, name)) = location(path)
        && id == owner
        && listed_file(id, &name)
    {
        let existing = files
            .entry(format!("{dir}/{}", encoded(&name)))
            .or_default();
        if existing.is_none() {
            *existing = bytes;
        }
    }
}

fn page(geo: &Geo, path: &str, deadline: Instant) -> Option<String> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return None;
    }
    let mut response = geo
        .metadata
        .get(format!("{}{path}", geo.ftp))
        .config()
        .max_redirects(0)
        .timeout_global(Some(left.min(Duration::from_secs(2))))
        .build()
        .call()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response
        .body_mut()
        .with_config()
        .limit(METADATA_LIMIT)
        .read_to_string()
        .ok()
}

fn series_listing(
    geo: &Geo,
    accession: &str,
    dir: &str,
    html: &str,
    files: &mut Files,
) -> BTreeSet<String> {
    let html = Html::parse_document(html);
    let links = Selector::parse("a[href]").expect("constant HTML selector");
    let mut excluded = BTreeSet::new();
    for link in html.select(&links) {
        let href = link.value().attr("href").expect("selector requires href");
        let path = if let Some(path) =
            ftp_path(&geo.ftp, href).or_else(|| href.starts_with(dir).then_some(href))
        {
            Cow::Borrowed(path)
        } else if let Some((path, query)) = href.split_once('?')
            && ["", WEB, geo.web.as_str()]
                .into_iter()
                .any(|origin| path.strip_prefix(origin) == Some("/geo/download/"))
            && query_value(query, "acc") == Some(accession)
            && query_value(query, "format") == Some("file")
            && query_value(query, "type").is_none()
            && let Some(name) = query_value(query, "file").and_then(file_name)
        {
            Cow::Owned(format!("{dir}{}", encoded(&name)))
        } else {
            continue;
        };
        if let Some((directory, owner, name)) = location(&path)
            && owner == accession
            && listed_file(owner, &name)
        {
            let path = format!("{directory}/{}", encoded(&name));
            if candidate(&name) == Some(Kind::Tar) && read_archive_listing(link) {
                excluded.insert(path);
            } else {
                let bytes = files.entry(path).or_default();
                *bytes = listing_size(link).or(*bytes);
            }
        }
    }
    excluded
}

fn index_listing(
    ftp: &str,
    dir: &str,
    accession: &str,
    html: &str,
    files: &mut Files,
    discover: bool,
) -> bool {
    let html = Html::parse_document(html);
    let links = Selector::parse("a[href]").expect("constant HTML selector");
    let mut has_manifest = false;
    for link in html.select(&links) {
        let href = link.value().attr("href").expect("selector requires href");
        let segment = ftp_path(ftp, href)
            .unwrap_or(href)
            .strip_prefix(dir)
            .unwrap_or(href);
        let Some(name) = file_name(segment) else {
            continue;
        };
        if name == "filelist.txt" {
            has_manifest = true;
        } else if listed_file(accession, &name) {
            let path = format!("{dir}{}", encoded(&name));
            if discover || tenx_name(accession, &name) {
                add(files, &path, accession, index_size(link));
            } else if let Some(bytes) = files.get_mut(&path)
                && bytes.is_none()
            {
                *bytes = index_size(link);
            }
        }
    }
    has_manifest
}

fn soft_urls(soft: &str) -> impl Iterator<Item = &str> {
    const FIELD: &str = "!Series_supplementary_file";
    soft.lines().filter_map(|line| {
        let (key, value) = line.split_once('=')?;
        let suffix = key.trim_end().strip_prefix(FIELD)?;
        (suffix.is_empty()
            || suffix
                .strip_prefix('_')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
        .then_some(value.trim().trim_matches('"'))
    })
}

/// GEO often packs per-sample files into a generated `_RAW.tar`. Its filelist
/// supplies exact sizes and tells us if the archive instead contains reads or
/// alignments; do not download those archives to find out.
fn manifest_sizes(path: &str, accession: &str, text: &str, files: &mut Files) {
    let raw = format!("{accession}_RAW.tar");
    let mut raw_archive = false;
    let mut archive = None;
    let mut tables = None;
    let mut reads = false;
    let finish = |archive: Option<String>, tables: Option<bool>, reads, files: &mut Files| {
        if let Some(archive) = archive
            && (tables == Some(false) || reads)
        {
            files.remove(&archive);
        }
    };
    for line in text.lines() {
        let mut cells = line.split('\t');
        let (Some(role), Some(name), Some(bytes), Some(kind)) =
            (cells.next(), cells.next(), cells.nth(1), cells.next())
        else {
            continue;
        };
        match role {
            "Archive" => {
                finish(archive.take(), tables, reads, files);
                tables = None;
                reads = false;
                raw_archive = name.eq_ignore_ascii_case(&raw);
                if let Some(name) = file_name(name) {
                    let key = format!("{path}{}", encoded(&name));
                    if let Some(existing) = files.get_mut(&key) {
                        *existing = size(bytes).or(*existing);
                        archive = Some(key);
                    }
                }
            }
            "File" => {
                if raw_archive
                    && let Some((name, Some(gsm))) = member(name)
                    && !name.contains('/')
                    && tenx_name(gsm, name)
                {
                    let gsm = gsm.to_ascii_uppercase();
                    let key = format!(
                        "/geo/samples/{}/{gsm}/suppl/{}",
                        bucket(&gsm),
                        encoded(name)
                    );
                    let existing = files.entry(key).or_default();
                    *existing = size(bytes).or(*existing);
                    if archive.is_some() {
                        tables.get_or_insert(false);
                    }
                    continue;
                }
                if archive.is_none() {
                    continue;
                }
                let has_table = tables.get_or_insert(false);
                reads |= data_kind(&kind.to_ascii_lowercase()) || {
                    let lower = name.to_ascii_lowercase();
                    lower
                        .strip_suffix(".gz")
                        .unwrap_or(&lower)
                        .rsplit_once('.')
                        .is_some_and(|(_, ext)| data_kind(ext))
                };
                if let Some((name, gsm)) = member(name)
                    && candidate(name.rsplit('/').next().unwrap_or_default()) == Some(Kind::Table)
                {
                    *has_table = true;
                    if let Some(gsm) = gsm
                        && !name.contains('/')
                    {
                        let gsm = gsm.to_ascii_uppercase();
                        if let Some(existing) = files.get_mut(&format!(
                            "/geo/samples/{}/{gsm}/suppl/{}",
                            bucket(&gsm),
                            encoded(name),
                        )) {
                            *existing = size(bytes).or(*existing);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    finish(archive, tables, reads, files);
}

#[derive(Default)]
pub(super) struct Discovery {
    pub authors: Vec<GeoAuthorFile>,
    pub tenx: Vec<GeoAuthorFile>,
    pub whole_study: Vec<GeoAuthorFile>,
}

pub(super) fn discover(
    geo: &Geo,
    accession: &str,
    soft: &str,
    html: &str,
    sample_urls: &[(String, String)],
    samples: &[GeoSample],
    task: Option<&Task>,
) -> Discovery {
    let dir = format!("/geo/series/{}/{accession}/suppl/", bucket(accession));
    let mut files = Files::new();
    let excluded = series_listing(geo, accession, &dir, html, &mut files);
    for url in soft_urls(soft) {
        if let Some(path) = ftp_path(&geo.ftp, url) {
            add(&mut files, path, accession, None);
        }
    }
    for (gsm, url) in sample_urls {
        if let Some(path) = ftp_path(&geo.ftp, url) {
            add(&mut files, path, gsm, None);
        }
    }

    // A missing index or size must not prevent lookup, nor make a study with
    // many samples wait for a full network timeout for each sample.
    let deadline = Instant::now() + Duration::from_secs(6);
    let has_manifest = page(geo, &dir, deadline)
        .is_some_and(|index| index_listing(&geo.ftp, &dir, accession, &index, &mut files, true))
        || (!samples.is_empty() && files.contains_key(&format!("{dir}{accession}_RAW.tar")));
    files.retain(|path, _| !excluded.contains(path));
    if has_manifest && let Some(manifest) = page(geo, &format!("{dir}filelist.txt"), deadline) {
        manifest_sizes(&dir, accession, &manifest, &mut files);
    }
    let mut directories: BTreeSet<_> = files
        .iter()
        .filter(|(path, bytes)| path.starts_with("/geo/samples/") && bytes.is_none())
        .filter_map(|(path, _)| {
            let (dir, gsm, _) = location(path)?;
            Some((format!("{dir}/"), gsm.to_owned()))
        })
        .collect();
    for sample in samples {
        let gsm = &sample.gsm;
        directories.insert((
            format!("/geo/samples/{}/{gsm}/suppl/", bucket(gsm)),
            gsm.clone(),
        ));
    }
    for (dir, gsm) in directories {
        if Instant::now() >= deadline || task.is_some_and(|task| task.check().is_err()) {
            break;
        }
        if let Some(index) = page(geo, &dir, deadline) {
            index_listing(&geo.ftp, &dir, &gsm, &index, &mut files, false);
        }
    }
    let mut result = Discovery::default();
    for (path, bytes) in files {
        let Some((_, id, name)) = location(&path) else {
            continue;
        };
        let gsm = id.starts_with("GSM").then_some(id);
        let file = || GeoAuthorFile {
            name: name.to_string(),
            url: format!("{}{path}", geo.ftp),
            bytes,
            gsm: gsm.map(str::to_owned),
        };
        if gsm.is_some_and(|gsm| tenx_name(gsm, &name)) {
            result.tenx.push(file());
        } else {
            if candidate(&name).is_some() {
                result.authors.push(file());
            }
            if gsm.is_none() && tenx::whole_study_file(&name, bytes) {
                result.whole_study.push(file());
            }
        }
    }
    result
}

fn selected<'a>(
    files: &'a [GeoAuthorFile],
    choice: &GeoAuthorChoice,
) -> Result<Vec<&'a GeoAuthorFile>> {
    match choice {
        GeoAuthorChoice::File { url } => files
            .iter()
            .find(|file| file.url == *url)
            .map(|file| vec![file])
            .context("GEO did not list that count file for this study. Look up the study again."),
        GeoAuthorChoice::PerSample => {
            let mut selected: Vec<_> = files.iter().filter(|file| file.gsm.is_some()).collect();
            ensure!(
                !selected.is_empty(),
                "GEO did not list any per-sample count files for this study."
            );
            selected.sort_unstable_by(|a, b| {
                a.gsm
                    .cmp(&b.gsm)
                    .then_with(|| normalized_name(&a.name).cmp(&normalized_name(&b.name)))
            });
            for group in selected.chunk_by(|a, b| a.gsm == b.gsm) {
                if let [first, second, ..] = group {
                    // Keep the sole candidate that isn't explicitly named as
                    // normalized. Never infer a choice between possible counts.
                    ensure!(
                        !normalized_name(&first.name) && normalized_name(&second.name),
                        "GEO lists more than one possible count file for {}. Choose one per sample.",
                        first.gsm.as_deref().expect("selected sample file"),
                    );
                }
            }
            selected.dedup_by(|a, b| a.gsm == b.gsm);
            Ok(selected)
        }
        GeoAuthorChoice::PerSampleFiles { urls } => {
            ensure!(!urls.is_empty(), "Choose at least one count file.");
            let candidates: BTreeMap<_, _> = files
                .iter()
                .filter(|file| file.gsm.is_some())
                .map(|file| (file.url.as_str(), file))
                .collect();
            let mut selected = BTreeMap::new();
            for url in urls {
                let file = candidates.get(url.as_str()).copied().context(
                    "GEO did not list a chosen per-sample count file. Look up the study again.",
                )?;
                let gsm = file.gsm.as_deref().expect("listed sample file");
                ensure!(
                    selected.insert(gsm, file).is_none(),
                    "Choose only one count file for {gsm}."
                );
            }
            Ok(selected.into_values().collect())
        }
    }
}

pub(super) fn read(
    geo: &Geo,
    files: &[GeoAuthorFile],
    choice: &GeoAuthorChoice,
    task: &Task,
) -> Result<ReadSet> {
    task.check()?;
    let selected = selected(files, choice)?;
    let name = match choice {
        GeoAuthorChoice::File { .. } => selected[0].name.clone(),
        GeoAuthorChoice::PerSample | GeoAuthorChoice::PerSampleFiles { .. } => {
            "Per-sample files".to_owned()
        }
    };
    let mut downloads = Vec::with_capacity(selected.len());
    let mut tables = Vec::with_capacity(selected.len());
    for file in selected {
        let (kind, path) = ftp_path(&geo.ftp, &file.url)
            .and_then(|path| {
                let (dir, id, name) = location(path)?;
                let gsm = id.starts_with("GSM").then_some(id);
                if gsm != file.gsm.as_deref() || name != file.name.as_str() {
                    return None;
                }
                Some((
                    candidate(&name)?,
                    format!("{}{dir}/{}", geo.ftp, encoded(&name)),
                ))
            })
            .context("GEO did not supply a valid supplementary count file address.")?;
        let (data, sha256) = download(geo, &path, &file.name, task)?;
        task.stage(GeoStage::Reading, None);
        let result = prepare(&file.name, file.gsm.as_deref(), kind, data, task);
        task.check()?;
        tables.push(result.with_context(|| format!("Sandhill couldn't read {}", file.name))?);
        downloads.push(Source {
            file: file.clone(),
            sha256,
        });
    }
    let table = counts::Table::join(tables);
    task.check()?;
    Ok(ReadSet {
        name,
        table: table?,
        downloads,
    })
}

fn download(geo: &Geo, url: &str, name: &str, task: &Task) -> Result<(File, String)> {
    // Separate transfer from parsing. A connection reset retries only the
    // transfer, and a parser error is never reported as a short download.
    Download::retry(geo, url, name, GeoStage::Counts, None, task, |download| {
        let mut reader = BufReader::with_capacity(BUFFER, download);
        let mut file = tempfile::tempfile()?;
        io::copy(&mut reader, &mut file)?;
        let sha256 = reader.into_inner().finish()?;
        file.rewind()?;
        Ok((file, sha256))
    })
}

struct Checked<'a, R> {
    reader: R,
    task: &'a Task,
}

impl<R: Read> Read for Checked<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.task.check()?;
        self.reader.read(buf)
    }
}

fn without_gzip(name: &str) -> Option<&str> {
    let (base, ext) = name.rsplit_once('.')?;
    ext.eq_ignore_ascii_case("gz").then_some(base)
}

fn prepare(
    name: &str,
    gsm: Option<&str>,
    kind: Kind,
    reader: impl Read,
    task: &Task,
) -> Result<counts::Table> {
    match kind {
        Kind::Table => read_table(name, gsm.map(str::to_owned), reader, task),
        Kind::Tar
            if without_gzip(name).is_some()
                || name
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("tgz")) =>
        {
            read_tar(
                gsm,
                MultiGzDecoder::new(BufReader::with_capacity(BUFFER, reader)),
                task,
            )
        }
        Kind::Tar => read_tar(gsm, reader, task),
    }
}

fn read_table(
    name: &str,
    gsm: Option<String>,
    reader: impl Read,
    task: &Task,
) -> Result<counts::Table> {
    if let Some(name) = without_gzip(name) {
        let reader = MultiGzDecoder::new(BufReader::with_capacity(BUFFER, reader));
        counts::Table::read(name, gsm, Checked { reader, task })
    } else {
        counts::Table::read(name, gsm, Checked { reader, task })
    }
}

fn gsm_prefix(name: &str) -> Option<&str> {
    if !name.get(..3)?.eq_ignore_ascii_case("GSM") {
        return None;
    }
    let rest = name.get(3..)?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0
        || rest
            .as_bytes()
            .get(digits)
            .is_some_and(u8::is_ascii_alphanumeric)
    {
        return None;
    }
    name.get(..3 + digits)
}

fn member(path: &str) -> Option<(&str, Option<&str>)> {
    if path.starts_with('/') || path.contains(['\\', ':']) || path.chars().any(char::is_control) {
        return None;
    }
    let path = path.trim_start_matches("./");
    let mut gsm: Option<&str> = None;
    for part in path.split('/') {
        if matches!(part, "" | "." | "..")
            || part.starts_with("._")
            || part.eq_ignore_ascii_case("__MACOSX")
        {
            return None;
        }
        if let Some(found) = gsm_prefix(part) {
            if gsm.is_some_and(|gsm| !gsm.eq_ignore_ascii_case(found)) {
                return None;
            }
            gsm = Some(found);
        }
    }
    Some((path, gsm))
}

fn read_tar(gsm: Option<&str>, reader: impl Read, task: &Task) -> Result<counts::Table> {
    let mut archive = tar::Archive::new(Checked { reader, task });
    let mut tables = Vec::new();
    for entry in archive.entries()? {
        task.check()?;
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let (name, member_gsm) = {
            let path = entry.path_bytes();
            let Some((name, prefix)) = std::str::from_utf8(&path).ok().and_then(member) else {
                continue;
            };
            if candidate(name.rsplit('/').next().unwrap_or_default()) != Some(Kind::Table) {
                continue;
            }
            ensure!(
                gsm.is_none_or(|gsm| prefix.is_none_or(|prefix| prefix.eq_ignore_ascii_case(gsm))),
                "The count file {name} belongs to a different GEO sample than the archive."
            );
            let gsm = gsm
                .map(str::to_owned)
                .or_else(|| prefix.map(str::to_ascii_uppercase));
            (name.to_owned(), gsm)
        };
        tables.push(
            read_table(&name, member_gsm, &mut entry, task)
                .with_context(|| format!("Sandhill couldn't read {name} in the archive"))?,
        );
    }
    // Tar stops at its end marker before the gzip trailer is necessarily read.
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    ensure!(
        !tables.is_empty(),
        "GEO's archive did not contain any recognised count tables."
    );
    counts::Table::join(tables)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_author_count_names_without_selecting_reads() {
        for name in [
            "raw.counts.csv.gz",
            "readCount.TSV",
            "counts.xlsx",
            "GSM2.genes.results.gz",
            "GSM5239329_C2S_1.genes.results.txt.gz",
            "GSM2_quant.sf",
            "abundance.tsv",
        ] {
            assert!(candidate(name) == Some(Kind::Table), "{name}");
        }
        assert!(candidate("GSE337220_RAW.tar") == Some(Kind::Tar));
        assert!(candidate("raw-counts.tgz") == Some(Kind::Tar));
        for name in [
            "raw.fastq.gz",
            "counts.bam",
            "counts.cram",
            "raw.bigWig",
            "GSE1_RAW_BAM.tar",
            "series_matrix.txt.gz",
            "report.xlsx",
        ] {
            assert!(candidate(name).is_none(), "{name}");
        }
    }

    #[test]
    fn accepts_only_canonical_supplementary_paths_for_the_listed_owner() {
        let ftp = "http://127.0.0.1:7890";
        let dir = "/geo/series/GSE337nnn/GSE337220/suppl/";
        let path = format!("{dir}raw%20counts.csv.gz");
        for origin in [ftp, FTP, "ftp://ftp.ncbi.nlm.nih.gov"] {
            let url = format!("{origin}{path}");
            let path = ftp_path(ftp, &url).unwrap();
            assert_eq!(location(path).unwrap().2, "raw counts.csv.gz");
        }
        for url in [
            format!("https://evil.test{path}"),
            format!("{FTP}.evil.test{path}"),
            format!("{FTP}@evil.test{path}"),
            format!("{FTP}/{path}"),
            format!("{FTP}{dir}raw%2Fcounts.tsv"),
            format!("{FTP}{dir}raw%252fcounts.tsv"),
            format!("{FTP}{dir}counts.tsv?redirect=elsewhere"),
            format!("{FTP}/geo/series/GSE1nnn/GSE337220/suppl/counts.tsv"),
            format!("{FTP}/geo/samples/GSMnnn/GSM2/suppl/../counts.tsv"),
        ] {
            assert!(ftp_path(ftp, &url).and_then(location).is_none(), "{url}");
        }
        let mut files = Files::new();
        add(&mut files, &path, "GSE1", None);
        assert!(files.is_empty());
        let soft = "!Series_supplementary_file = ftp://one\n!Series_supplementary_file_2=\"ftp://two\"\n!Series_supplementary_file_type = bad";
        assert_eq!(
            soft_urls(soft).collect::<Vec<_>>(),
            ["ftp://one", "ftp://two"]
        );
    }

    #[test]
    fn reads_an_apache_index_and_refines_known_archive_sizes() {
        let dir = "/geo/series/GSE337nnn/GSE337220/suppl/";
        let apache = r#"<pre><a href="../">Parent Directory</a>    -
<a href="GSE337220_RAW.tar">GSE337220_RAW.tar</a>      2026-07-01 09:39  543K
<a href="filelist.txt">filelist.txt</a>      2026-07-01 09:39  512
<a href="https://evil.test/counts.tsv">counts.tsv</a> 2026-07-01 09:39 1024
<a href="GSE337220_raw.bam.gz">raw reads</a>         2026-07-01 09:39  20G
</pre>"#;
        let mut files = Files::new();
        assert!(index_listing(
            FTP,
            dir,
            "GSE337220",
            apache,
            &mut files,
            true
        ));
        let archive = format!("{dir}GSE337220_RAW.tar");
        assert_eq!(files.len(), 1);
        assert_eq!(files[&archive], Some(543 * 1024));
        assert_eq!(size("2.5 Mb"), Some(2_621_440));
        let sample = "/geo/samples/GSMnnn/GSM1/suppl/GSM1_counts.tsv.gz";
        files.insert(sample.into(), None);
        let manifest = "Archive\tGSE337220_RAW.tar\t10/07/2021 16:05:54\t555008\tTAR\nFile\tGSM1_counts.tsv.gz\t09/10/2021 12:19:07\t321\tTSV\n";
        manifest_sizes(dir, "GSE337220", manifest, &mut files);
        assert_eq!(files[&archive], Some(555008));
        assert_eq!(files[sample], Some(321));
        let mixed = format!("{manifest}File\tGSM1_alignment\t09/10/2021 12:19:07\t8192\tBAM\n");
        manifest_sizes(dir, "GSE337220", &mixed, &mut files);
        assert!(!files.contains_key(&archive));
    }

    #[test]
    fn reads_study_listing_sizes_and_excludes_archives_declared_as_reads() {
        let geo = Geo::new();
        let dir = "/geo/series/GSE337nnn/GSE337220/suppl/";
        let html = r#"
          <div>
            <h2>Series supplementary data</h2>
            <ul><li>
              <a href="https://ftp.ncbi.nlm.nih.gov/geo/series/GSE337nnn/GSE337220/suppl/GSE337220_raw.counts.csv.gz">counts</a>
              <span class="fsize">542.7 Kb</span>
            </li></ul>
          </div>
          <div>
            <h2>Series supplementary data archive (contains FASTQ and BAM files)</h2>
            <li><a href="/geo/download/?acc=GSE337220&amp;format=file&amp;file=GSE337220_RAW.tar">archive</a></li>
          </div>"#;
        let mut files = Files::new();
        let excluded = series_listing(&geo, "GSE337220", dir, html, &mut files);
        assert_eq!(files.len(), 1);
        assert_eq!(
            files[&format!("{dir}GSE337220_raw.counts.csv.gz")],
            Some(555_725)
        );
        assert!(excluded.contains(&format!("{dir}GSE337220_RAW.tar")));
        assert!(!lists_reads_only("TAR (of BAM and TSV)"));
    }

    #[test]
    fn per_sample_selection_ignores_explicit_normalizations_but_not_ambiguous_counts() {
        let file = |name: &str| GeoAuthorFile {
            url: format!("{FTP}/geo/samples/GSMnnn/GSM1/suppl/{name}"),
            name: name.into(),
            gsm: Some("GSM1".into()),
            bytes: None,
        };
        let mut files = vec![
            file("GSM1_fpkm_tracking.txt.gz"),
            file("GSM1_rawcounts.txt.gz"),
        ];
        let per_sample = GeoAuthorChoice::PerSample;
        let picked = selected(&files, &per_sample).unwrap();
        assert_eq!(picked[0].name, "GSM1_rawcounts.txt.gz");
        files.push(file("GSM1_featurecounts.tsv.gz"));
        assert!(selected(&files, &per_sample).is_err());
        let not_listed = GeoAuthorChoice::File {
            url: file("GSM1_counts.tsv").url,
        };
        assert!(selected(&files, &not_listed).is_err());
    }

    #[test]
    fn reads_gzip_members_in_a_gzip_tar_without_extracting_them() {
        use flate2::{Compression, write::GzEncoder};
        use std::io::Write as _;

        let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, text) in [
            (
                "GSM1/one_counts.tsv.gz",
                "Geneid\tone\nENSG00000000001\t500000\nENSG00000000002\t400000\n",
            ),
            (
                "GSM2/two_counts.tsv.gz",
                "Geneid\ttwo\nENSG00000000002\t600000\nENSG00000000001\t470000\n",
            ),
        ] {
            let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
            gzip.write_all(text.as_bytes()).unwrap();
            let bytes = gzip.finish().unwrap();
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            archive
                .append_data(&mut header, name, bytes.as_slice())
                .unwrap();
        }
        let bytes = archive.into_inner().unwrap().finish().unwrap();
        let task = Task::start("geo-supplementary-gzip-tar-test".into()).unwrap();
        assert!(prepare("GSE1_RAW.tgz", None, Kind::Tar, bytes.as_slice(), &task).is_ok());
    }

    #[test]
    fn uses_only_safe_regular_tar_paths_and_unambiguous_gsm_prefixes() {
        assert_eq!(
            member("./gsm42-sample/quant.sf"),
            Some(("gsm42-sample/quant.sf", Some("gsm42")))
        );
        assert_eq!(member("GSM42/GSM42_count.tsv.gz").unwrap().1, Some("GSM42"));
        assert_eq!(member("GSM42a_counts.tsv").unwrap().1, None);
        for unsafe_path in [
            "../GSM42_counts.tsv",
            "/GSM42_counts.tsv",
            "a/../counts.tsv",
            "C:/counts.tsv",
            "a\\counts.tsv",
            "a//counts.tsv",
            "a/__MACOSX/counts.tsv",
            "a/._counts.tsv",
            "GSM42/GSM2_count.tsv",
        ] {
            assert!(member(unsafe_path).is_none(), "{unsafe_path}");
        }
    }
}
