//! The authors' own count files from a GEO study: reading a table (delimited
//! text or Excel), recognising its layout, checking that the numbers are
//! counts, matching its columns to GEO's samples and writing the counts the
//! analysis starts from.
//!
//! Nothing here guesses silently: a column is matched automatically only on an
//! exact (or case and punctuation insensitive) title, GSM number, description
//! or source name, or when GEO attached its file to the sample. Everything else
//! is a guess, marked as one, for the user to confirm.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{self, BufRead, BufReader, BufWriter, Cursor, Read, Write};

use anyhow::{Result, anyhow, bail, ensure};
use sandhill_proto::{
    GEO_DESCRIPTION, GEO_SOURCE_NAME, GEO_SYMBOL_COLUMN, GeoAuthorColumn, GeoAuthorPreview,
    GeoAuthorVerdict, GeoMatchMethod, GeoSample,
};

/// Rows looked at before the layout is decided.
const PEEK: usize = 200;
/// Workbooks are unpacked in memory.
const WORKBOOK_LIMIT: u64 = 1 << 30;
const SHEET_LIMIT: u64 = 256 << 20;
/// A value within this of a whole number is whole.
const WHOLE: f64 = 1e-6;
/// Every column of a sample's raw counts adds up to at least this: hundreds
/// of thousands of reads or more.
const MIN_TOTAL: f64 = 100_000.0;
/// Columns adding up to this are TPM or CPM.
const MILLION: f64 = 1e6;
const MILLION_SLACK: f64 = 5_000.0;
/// Word score a guess needs: a prefix match or better.
const MIN_WORDS: i32 = 4;

const GENE_HEADERS: &[&str] = &[
    "",
    "x",
    "id",
    "gene",
    "genes",
    "name",
    "gene_id",
    "geneid",
    "gene_name",
    "gene_symbol",
    "symbol",
    "ensembl",
    "ensembl_id",
    "ensembl_gene_id",
    "entrez",
    "entrez_id",
    "entrezid",
    "target_id",
    "rownames",
];
const SYMBOL_HEADERS: &[&str] = &[
    "gene_name",
    "genename",
    "gene_symbol",
    "genesymbol",
    "symbol",
    "symbols",
    "gene_short_name",
    "external_gene_name",
    "hgnc_symbol",
    "mgi_symbol",
    "gene",
    "genes",
];
/// Columns that hold numbers but aren't counts.
const ASIDE: &[&str] = &[
    "length",
    "gene_length",
    "transcript_length",
    "efflength",
    "eff_length",
    "effective_length",
    "effectivelength",
    "width",
    "start",
    "end",
    "chr",
    "chrom",
    "chromosome",
    "strand",
    "gc",
    "gc_content",
    "gc_pct",
    "entrez",
    "entrezid",
    "entrez_id",
    "entrez_gene_id",
    "ncbi_gene_id",
    "geneid",
    "gene_id",
    "id",
];
/// A lone count column with one of these headers is named by its file.
const COUNT_HEADERS: &[&str] = &[
    "count",
    "counts",
    "reads",
    "read_count",
    "readcount",
    "raw_count",
    "raw_counts",
    "value",
    "values",
    "quant",
];
const STEM_SUFFIXES: &[&str] = &[
    ".gz",
    ".txt",
    ".tsv",
    ".csv",
    ".tab",
    ".xlsx",
    ".sf",
    ".results",
    ".counts",
    ".count",
    ".htseq",
    ".featurecounts",
    ".genes",
    ".out",
    ".readspergene",
    "_counts",
    "_count",
    "_htseq",
    "_featurecounts",
    "_readspergene",
    "_readcount",
    "_readcounts",
    "_quant",
    "_abundance",
    "_salmon",
    "_kallisto",
];
/// File names that say nothing about the sample; its folder does.
const GENERIC_STEMS: &[&str] = &[
    "quant",
    "abundance",
    "counts",
    "count",
    "genes",
    "results",
    "readspergene",
    "htseq",
    "featurecounts",
];
const ALIGNMENT_SUFFIXES: &[&str] = &[
    ".Aligned.sortedByCoord.out",
    ".Aligned.out",
    "Aligned.sortedByCoord.out",
    ".sorted",
    "_sorted",
    ".markdup",
    ".dedup",
];
/// Words that name the same condition in a column and in GEO's labels.
const SYNONYMS: &[&[&str]] = &[
    &["wt", "wildtype", "wild"],
    &[
        "con",
        "ctrl",
        "ctl",
        "control",
        "baseline",
        "untreated",
        "vehicle",
        "veh",
        "mock",
        "static",
        "notreatment",
        "nt",
    ],
    &[
        "exp",
        "experimental",
        "stretch",
        "stretched",
        "strain",
        "mechanical",
        "treated",
        "treatment",
        "treat",
        "trt",
        "tx",
        "stim",
        "stimulated",
    ],
    &["ko", "knockout", "null", "kd", "knockdown"],
    &["het", "heterozygous", "hets"],
    &["hom", "homozygous"],
];

#[derive(Debug, Clone)]
pub(super) struct Column {
    pub(super) name: String,
    /// Known when GEO attaches the file to one sample.
    pub(super) gsm: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdKind {
    Ensembl,
    Entrez,
    Symbol,
    Transcript,
}

#[derive(Debug, Clone)]
enum Symbols {
    None,
    /// The gene IDs are the symbols.
    Ids,
    Column(Vec<String>),
}

#[derive(Debug, Clone, Default)]
struct Stats {
    sum: f64,
    max: f64,
    negative: usize,
    decimals: usize,
}

/// Genes by columns of whole numbers, as read from one or more files.
#[derive(Debug, Clone)]
pub(super) struct Table {
    pub(super) columns: Vec<Column>,
    ids: Vec<String>,
    kind: IdKind,
    symbols: Symbols,
    /// One list of rounded counts per column, in gene order.
    values: Vec<Vec<u32>>,
    stats: Vec<Stats>,
    /// RSEM, Salmon or kallisto: the counts are estimates, rounded here.
    estimated: Option<&'static str>,
}

impl Table {
    /// Reads one file, already gunzipped. `name` is the file's logical path
    /// (it may still end in `.gz`, and its folders name a sample for
    /// `sample/quant.sf`); `gsm` is the sample GEO attaches the file to, used
    /// when the file holds one column of counts. Errors from `input` (such as
    /// a cancelled download) are returned unchanged.
    pub(super) fn read(name: &str, gsm: Option<String>, input: impl Read) -> Result<Self> {
        let lower = name.to_ascii_lowercase();
        let base = lower.strip_suffix(".gz").unwrap_or(&lower);
        let source = Source::new(name, gsm);
        if base.ends_with(".xlsx") || base.ends_with(".xlsm") {
            return xlsx(&source, input);
        }
        ensure!(
            !base.ends_with(".xls"),
            "Sandhill reads Excel .xlsx files, not the older .xls. Save it as .xlsx or CSV."
        );
        let mut builder = Builder::new(&source);
        delimited(input, base, |fields| builder.row(fields))?;
        builder.finish()
    }

    /// Puts one-file-per-sample tables side by side. Every file must list
    /// exactly the same genes; nothing is dropped or filled in.
    pub(super) fn join(tables: Vec<Self>) -> Result<Self> {
        let mut tables = tables.into_iter();
        let Some(mut joined) = tables.next() else {
            bail!("There are no files to join.");
        };
        for table in tables {
            let name = table.columns.first().map_or("a file", |c| c.name.as_str());
            ensure!(
                table.kind == joined.kind,
                "{name} holds a different kind of gene IDs from the other files, so they can't be joined."
            );
            let order = if table.ids == joined.ids {
                None
            } else {
                let at: HashMap<&str, usize> = table
                    .ids
                    .iter()
                    .enumerate()
                    .map(|(i, gene)| (gene.as_str(), i))
                    .collect();
                let order = joined
                    .ids
                    .iter()
                    .map(|gene| at.get(gene.as_str()).copied())
                    .collect::<Option<Vec<_>>>();
                ensure!(
                    table.ids.len() == joined.ids.len() && order.is_some(),
                    "{name} doesn't list the same genes as the other files, so they can't be joined."
                );
                order
            };
            if matches!(joined.symbols, Symbols::None)
                && let Symbols::Column(symbols) = table.symbols
            {
                joined.symbols = Symbols::Column(reorder(symbols, order.as_deref()));
            }
            for values in table.values {
                joined.values.push(reorder(values, order.as_deref()));
            }
            joined.columns.extend(table.columns);
            joined.stats.extend(table.stats);
            joined.estimated = joined.estimated.or(table.estimated);
        }
        Ok(joined)
    }

    /// What the file holds, and how its columns match GEO's samples.
    pub(super) fn preview(&self, name: String, samples: &[GeoSample]) -> GeoAuthorPreview {
        let matched = match_columns(&self.columns, samples);
        GeoAuthorPreview {
            name,
            genes: self.ids.len(),
            columns: self
                .columns
                .iter()
                .zip(matched)
                .map(|(column, found)| GeoAuthorColumn {
                    name: column.name.clone(),
                    gsm: found.as_ref().map(|(gsm, _)| gsm.clone()),
                    method: found.map(|(_, method)| method),
                })
                .collect(),
            verdict: self.verdict(),
        }
    }

    /// True when `write` adds the [`GEO_SYMBOL_COLUMN`] column.
    pub(super) fn has_gene_symbols(&self) -> bool {
        matches!(self.symbols, Symbols::Ids | Symbols::Column(_))
    }

    /// The header of the first column `write` produces.
    pub(super) fn gene_header(&self) -> &'static str {
        match self.kind {
            IdKind::Entrez => "GeneID",
            IdKind::Ensembl => "EnsemblID",
            IdKind::Symbol | IdKind::Transcript => "Symbol",
        }
    }

    /// Writes a tab-separated table: the gene ID column, the symbols when
    /// there are any, then the chosen columns, each as (column position in
    /// `columns`, name in the output). Fields are quoted only when they hold a
    /// tab, line break or quote. Tables that aren't raw counts are refused.
    pub(super) fn write<'a>(
        &self,
        output: impl Write,
        selected: impl IntoIterator<Item = (usize, &'a str)>,
    ) -> Result<()> {
        if let GeoAuthorVerdict::Refused { reason } = self.verdict() {
            bail!("{reason}");
        }
        let chosen: Vec<(usize, &str)> = selected.into_iter().collect();
        ensure!(!chosen.is_empty(), "No sample was chosen.");
        let header = self.gene_header();
        let mut names = HashSet::from([header, GEO_SYMBOL_COLUMN]);
        let mut columns = HashSet::new();
        for &(column, name) in &chosen {
            ensure!(
                column < self.columns.len(),
                "The file has no column {column}."
            );
            ensure!(columns.insert(column), "Column {column} was chosen twice.");
            ensure!(
                !name.is_empty() && names.insert(name),
                "The sample name \"{name}\" is empty or used twice."
            );
        }
        let symbols = self.has_gene_symbols();
        let mut out = BufWriter::new(output);
        field(&mut out, header)?;
        if symbols {
            out.write_all(b"\t")?;
            field(&mut out, GEO_SYMBOL_COLUMN)?;
        }
        for &(_, name) in &chosen {
            out.write_all(b"\t")?;
            field(&mut out, name)?;
        }
        out.write_all(b"\n")?;
        for (row, id) in self.ids.iter().enumerate() {
            field(&mut out, id)?;
            if symbols {
                out.write_all(b"\t")?;
                field(
                    &mut out,
                    match &self.symbols {
                        Symbols::Column(symbols) => &symbols[row],
                        _ => id,
                    },
                )?;
            }
            for &(column, _) in &chosen {
                write!(out, "\t{}", self.values[column][row])?;
            }
            out.write_all(b"\n")?;
        }
        out.flush()?;
        Ok(())
    }

    fn verdict(&self) -> GeoAuthorVerdict {
        let refuse = |why: &str| GeoAuthorVerdict::Refused {
            reason: format!("{why} DESeq2 needs raw counts, which are whole numbers."),
        };
        if self.kind == IdKind::Transcript {
            return GeoAuthorVerdict::Refused {
                reason: "Its rows are transcripts, not genes. DESeq2 needs gene counts: sum the transcripts to genes first (for example with tximport).".into(),
            };
        }
        if self.stats.iter().any(|s| s.negative > 0) {
            return refuse(
                "It has negative values, so it looks like log-scaled or centred values (z-scores).",
            );
        }
        if self.estimated.is_none() {
            if self
                .stats
                .iter()
                .all(|s| (s.sum - MILLION).abs() <= MILLION_SLACK)
            {
                return refuse(
                    "Every column adds up to about one million, so it looks like TPM or CPM.",
                );
            }
            if self.stats.iter().any(|s| s.decimals > 0) {
                let max = self.stats.iter().fold(0.0_f64, |m, s| m.max(s.max));
                return refuse(if max < 30.0 {
                    "It has decimals and small values, so it looks like log-scaled values."
                } else {
                    "It has decimals, so it looks like FPKM, RPKM or other normalised values."
                });
            }
        }
        let smallest = self
            .stats
            .iter()
            .zip(&self.columns)
            .min_by(|a, b| a.0.sum.total_cmp(&b.0.sum));
        if let Some((stats, column)) = smallest
            && stats.sum < MIN_TOTAL
        {
            return refuse(&format!(
                "Its smallest column ({}) adds up to only {} counts, while a sample's raw counts add up to hundreds of thousands or more, so it doesn't look like raw counts.",
                column.name,
                thousands(stats.sum)
            ));
        }
        match self.estimated {
            Some(tool) => GeoAuthorVerdict::Estimated {
                tool: tool.to_owned(),
            },
            None => GeoAuthorVerdict::Raw,
        }
    }
}

fn reorder<T: Clone>(values: Vec<T>, order: Option<&[usize]>) -> Vec<T> {
    match order {
        None => values,
        Some(order) => order.iter().map(|&i| values[i].clone()).collect(),
    }
}

fn thousands(n: f64) -> String {
    let digits = format!("{n:.0}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn field(out: &mut impl Write, value: &str) -> io::Result<()> {
    if value
        .bytes()
        .any(|b| matches!(b, b'\t' | b'\n' | b'\r' | b'"'))
    {
        write!(out, "\"{}\"", value.replace('"', "\"\""))
    } else {
        out.write_all(value.as_bytes())
    }
}

// ---------------------------------------------------------------- names

/// What the file's own name says about its sample.
struct Source {
    label: String,
    gsm: Option<String>,
}

impl Source {
    fn new(name: &str, gsm: Option<String>) -> Self {
        let (label, from_name) = sample_label(name);
        Self {
            label,
            gsm: gsm.or(from_name),
        }
    }
}

fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = text.len().checked_sub(suffix.len())?;
    text.get(cut..)?
        .eq_ignore_ascii_case(suffix)
        .then(|| &text[..cut])
}

/// Removes the known endings, never leaving nothing.
fn strip_all<'a>(text: &'a str, suffixes: &[&str]) -> &'a str {
    let mut current = text;
    'again: loop {
        for suffix in suffixes {
            if let Some(rest) = strip_suffix_ci(current, suffix)
                && !rest.is_empty()
            {
                current = rest;
                continue 'again;
            }
        }
        return current;
    }
}

/// `GSM123_sample.counts.txt` is sample "sample" of GSM123; `a/quant.sf` is
/// sample "a".
fn sample_label(name: &str) -> (String, Option<String>) {
    let parts: Vec<&str> = name.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let file = parts.last().copied().unwrap_or(name);
    let mut label = strip_all(file, STEM_SUFFIXES);
    if parts.len() > 1 && GENERIC_STEMS.iter().any(|g| label.eq_ignore_ascii_case(g)) {
        label = strip_all(parts[parts.len() - 2], STEM_SUFFIXES);
    }
    if let Some(digits) = label
        .get(..3)
        .filter(|p| p.eq_ignore_ascii_case("GSM"))
        .map(|_| {
            label[3..]
                .bytes()
                .take_while(|b| b.is_ascii_digit())
                .count()
        })
        .filter(|&n| n > 0)
    {
        let end = 3 + digits;
        let rest = &label[end..];
        if rest.is_empty() || rest.starts_with(|c: char| !c.is_alphanumeric()) {
            let gsm = format!("GSM{}", &label[3..end]);
            let rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
            let label = if rest.is_empty() {
                gsm.clone()
            } else {
                rest.to_owned()
            };
            return (label, Some(gsm));
        }
    }
    (label.to_owned(), None)
}

/// A header naming an alignment file (`/data/WT1.bam`) names its sample.
fn clean_name(header: &str) -> String {
    let header = header.trim();
    let Some(path) = [".bam", ".sam", ".cram"]
        .iter()
        .find_map(|ext| strip_suffix_ci(header, ext))
    else {
        return header.to_owned();
    };
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    strip_all(base, ALIGNMENT_SUFFIXES).to_owned()
}

/// Lowercase words joined by underscores.
fn norm(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Lowercase letters and digits only.
fn fold(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

// ---------------------------------------------------------------- reading

fn number(cell: &str) -> Option<f64> {
    let value = cell.trim().parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

/// Counter lines tools append below the genes.
fn summary(id: &str) -> bool {
    id.starts_with("__")
        || matches!(
            id,
            "N_unmapped" | "N_multimapping" | "N_noFeature" | "N_ambiguous"
        )
}

/// 0 Ensembl gene, 1 transcript, 2 whole number (Entrez), 3 anything else.
fn id_class(id: &str) -> usize {
    if let Some(rest) = id.strip_prefix("ENS") {
        let letters = rest.bytes().take_while(|b| b.is_ascii_uppercase()).count();
        let tail = &rest[letters..];
        let digits = tail.bytes().take_while(|b| b.is_ascii_digit()).count();
        let after = &tail[digits..];
        let version = after.is_empty()
            || (after.len() > 1
                && after.starts_with('.')
                && after[1..].bytes().all(|b| b.is_ascii_digit()));
        if letters > 0 && digits > 0 && version {
            return match rest.as_bytes()[letters - 1] {
                b'G' => 0,
                b'T' => 1,
                _ => 3,
            };
        }
    }
    if ["NM_", "NR_", "XM_", "XR_"].iter().any(|prefix| {
        id.strip_prefix(prefix)
            .is_some_and(|r| r.bytes().next().is_some_and(|b| b.is_ascii_digit()))
    }) {
        return 1;
    }
    if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
        return 2;
    }
    3
}

fn symbol_text(cell: &str) -> String {
    let cell = cell.trim();
    if ["", "na", "n/a", "nan", "none", "null", "-", "--", "."]
        .iter()
        .any(|missing| cell.eq_ignore_ascii_case(missing))
    {
        String::new()
    } else {
        cell.to_owned()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sep {
    Tab,
    Comma,
    Semicolon,
    Space,
}

fn sniff(line: &str, base: &str) -> Sep {
    let count = |c: char| line.matches(c).count();
    if base.ends_with(".csv") && count(',') > 0 {
        Sep::Comma
    } else if count('\t') > 0 {
        Sep::Tab
    } else if count(',') > 0 {
        Sep::Comma
    } else if count(';') > 0 {
        Sep::Semicolon
    } else {
        Sep::Space
    }
}

/// Splits one line, honouring double quotes within the line.
fn split(line: &str, sep: Sep, out: &mut Vec<String>) {
    out.clear();
    let delimiter = |c: char| match sep {
        Sep::Tab => c == '\t',
        Sep::Comma => c == ',',
        Sep::Semicolon => c == ';',
        Sep::Space => c == ' ' || c == '\t',
    };
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                current.push(c);
            }
        } else if c == '"' && !started {
            quoted = true;
            started = true;
        } else if delimiter(c) {
            if sep == Sep::Space && !started {
                continue;
            }
            out.push(current.trim().to_owned());
            current.clear();
            started = false;
        } else if c == ' ' && !started {
        } else {
            started = true;
            current.push(c);
        }
    }
    if started || sep != Sep::Space {
        out.push(current.trim().to_owned());
    }
}

fn delimited(
    input: impl Read,
    base: &str,
    mut row: impl FnMut(&[String]) -> Result<()>,
) -> Result<()> {
    let mut reader = BufReader::new(input);
    let mut buffer = Vec::new();
    let mut sep = None;
    let mut fields = Vec::new();
    let mut first = true;
    loop {
        buffer.clear();
        if reader.read_until(b'\n', &mut buffer)? == 0 {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&buffer);
        let mut line = text.trim_end_matches(['\r', '\n']);
        if first {
            line = line.trim_start_matches('\u{feff}');
            ensure!(!line.contains('\0'), "This doesn't look like a text table.");
            first = false;
        }
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let sep = *sep.get_or_insert_with(|| sniff(line, base));
        split(line, sep, &mut fields);
        row(&fields)?;
    }
}

// ---------------------------------------------------------------- Excel

fn xlsx(source: &Source, input: impl Read) -> Result<Table> {
    workbook(input, |text, strings| {
        let mut builder = Builder::new(source);
        sheet_rows(text, strings, |fields| builder.row(fields))?;
        builder.finish()
    })
}

fn workbook<T>(
    mut input: impl Read,
    mut sheet: impl FnMut(&str, &[String]) -> Result<T>,
) -> Result<T> {
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take(WORKBOOK_LIMIT + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= WORKBOOK_LIMIT,
        "The workbook is too large to read. Save the counts as CSV or TSV."
    );
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| anyhow!("This isn't an .xlsx workbook."))?;
    let strings = shared_strings(&mut zip)?;
    let mut first_error = None;
    for path in sheet_paths(&mut zip)? {
        match read_entry(&mut zip, &path).and_then(|text| sheet(&text, &strings)) {
            Ok(table) => return Ok(table),
            Err(err) => {
                first_error.get_or_insert(err);
            }
        }
    }
    Err(first_error.unwrap_or_else(|| anyhow!("The workbook has no sheets.")))
}

type Zip = zip::ZipArchive<Cursor<Vec<u8>>>;

fn read_entry(zip: &mut Zip, path: &str) -> Result<String> {
    let entry = zip.by_name(path)?;
    let mut text = String::new();
    entry.take(SHEET_LIMIT + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= SHEET_LIMIT,
        "A sheet is too large to read. Save the counts as CSV or TSV."
    );
    Ok(text)
}

fn text_of(node: roxmltree::Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.has_tag_name("t") && !n.ancestors().any(|a| a.has_tag_name("rPh")))
        .filter_map(|n| n.text())
        .collect()
}

fn shared_strings(zip: &mut Zip) -> Result<Vec<String>> {
    if zip.by_name("xl/sharedStrings.xml").is_err() {
        return Ok(Vec::new());
    }
    let text = read_entry(zip, "xl/sharedStrings.xml")?;
    let doc = roxmltree::Document::parse(&text)?;
    Ok(doc
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("si"))
        .map(text_of)
        .collect())
}

/// The worksheets in the workbook's order.
fn sheet_paths(zip: &mut Zip) -> Result<Vec<String>> {
    let book = read_entry(zip, "xl/workbook.xml")?;
    let rels = read_entry(zip, "xl/_rels/workbook.xml.rels")?;
    let book = roxmltree::Document::parse(&book)?;
    let rels = roxmltree::Document::parse(&rels)?;
    let targets: HashMap<&str, &str> = rels
        .descendants()
        .filter(|n| n.has_tag_name("Relationship"))
        .filter_map(|n| Some((n.attribute("Id")?, n.attribute("Target")?)))
        .collect();
    let mut paths = Vec::new();
    for sheet in book.descendants().filter(|n| n.has_tag_name("sheet")) {
        let Some(id) = sheet
            .attributes()
            .find(|a| a.name() == "id")
            .map(|a| a.value())
        else {
            continue;
        };
        let Some(target) = targets.get(id) else {
            continue;
        };
        if target.contains("chartsheet") || target.contains("dialogsheet") {
            continue;
        }
        paths.push(match target.strip_prefix('/') {
            Some(absolute) => absolute.to_owned(),
            None => format!("xl/{target}"),
        });
    }
    ensure!(!paths.is_empty(), "The workbook has no sheets.");
    Ok(paths)
}

fn column_index(reference: &str) -> Option<usize> {
    let mut index = 0usize;
    let mut any = false;
    for b in reference.bytes().take_while(|b| b.is_ascii_alphabetic()) {
        index = index * 26 + usize::from(b.to_ascii_uppercase() - b'A' + 1);
        any = true;
    }
    any.then(|| index - 1)
}

fn cell_text(cell: roxmltree::Node<'_, '_>, strings: &[String]) -> Result<String> {
    let value = || {
        cell.children()
            .find(|n| n.has_tag_name("v"))
            .and_then(|n| n.text())
            .unwrap_or("")
    };
    Ok(match cell.attribute("t") {
        Some("s") => {
            let index: usize = value()
                .trim()
                .parse()
                .map_err(|_| anyhow!("The workbook has a damaged text cell."))?;
            strings
                .get(index)
                .ok_or_else(|| anyhow!("The workbook refers to a text that isn't there."))?
                .trim()
                .to_owned()
        }
        Some("inlineStr") => text_of(cell).trim().to_owned(),
        _ => value().trim().to_owned(),
    })
}

fn sheet_rows(
    text: &str,
    strings: &[String],
    mut take_row: impl FnMut(&[String]) -> Result<()>,
) -> Result<()> {
    let doc = roxmltree::Document::parse(text)?;
    let mut fields: Vec<String> = Vec::new();
    for row in doc.descendants().filter(|n| n.has_tag_name("row")) {
        fields.clear();
        for (position, cell) in row.children().filter(|n| n.has_tag_name("c")).enumerate() {
            let column = cell
                .attribute("r")
                .and_then(column_index)
                .unwrap_or(position);
            if fields.len() <= column {
                fields.resize(column + 1, String::new());
            }
            fields[column] = cell_text(cell, strings)?;
        }
        while fields.last().is_some_and(String::is_empty) {
            fields.pop();
        }
        take_row(&fields)?;
    }
    Ok(())
}

/// Small sample sheets use the same cell and delimiter handling as count tables.
pub(in crate::quick) fn sample_sheet(name: &str, input: impl Read) -> Result<Vec<Vec<String>>> {
    fn collect(rows: &mut Vec<Vec<String>>, fields: &[String]) -> Result<()> {
        ensure!(rows.len() < 10_000, "The sample sheet has too many rows.");
        if fields.iter().any(|field| !field.is_empty()) {
            rows.push(fields.to_vec());
        }
        Ok(())
    }
    if name.ends_with(".xlsx") {
        return workbook(input, |text, strings| {
            let mut rows = Vec::new();
            sheet_rows(text, strings, |fields| collect(&mut rows, fields))?;
            ensure!(!rows.is_empty(), "The sheet is empty.");
            Ok(rows)
        });
    }
    let mut rows = Vec::new();
    delimited(input, name, |fields| collect(&mut rows, fields))?;
    Ok(rows)
}

// ---------------------------------------------------------------- layout

/// Collects the first rows, decides the layout, then streams the rest.
struct Builder<'a> {
    source: &'a Source,
    pending: Vec<Vec<String>>,
    run: Option<Run>,
}

impl<'a> Builder<'a> {
    fn new(source: &'a Source) -> Self {
        Self {
            source,
            pending: Vec::new(),
            run: None,
        }
    }

    fn row(&mut self, fields: &[String]) -> Result<()> {
        if fields.iter().all(String::is_empty) {
            return Ok(());
        }
        if let Some(run) = &mut self.run {
            return run.feed(fields);
        }
        if !self.pending.is_empty() && summary(&fields[0]) {
            return Ok(());
        }
        self.pending.push(fields.to_vec());
        if self.pending.len() > PEEK {
            self.start()?;
        }
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        let rows = std::mem::take(&mut self.pending);
        let (mut run, skip) = Run::plan(self.source, &rows)?;
        for row in &rows[skip..] {
            run.feed(row)?;
        }
        self.run = Some(run);
        Ok(())
    }

    fn finish(mut self) -> Result<Table> {
        if self.run.is_none() {
            self.start()?;
        }
        match self.run.take() {
            Some(run) => run.finish(self.source),
            None => bail!("The file is empty."),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Typ {
    Numeric,
    Text,
    /// Mostly numbers with some text, such as "NA".
    Mixed,
    Empty,
}

fn column_type(data: &[Vec<String>], j: usize) -> Typ {
    let (mut numbers, mut texts) = (0usize, 0usize);
    for cell in data
        .iter()
        .filter_map(|row| row.get(j))
        .filter(|cell| !cell.is_empty())
    {
        if number(cell).is_some() {
            numbers += 1;
        } else {
            texts += 1;
        }
    }
    match (numbers, texts) {
        (0, 0) => Typ::Empty,
        (_, 0) => Typ::Numeric,
        (0, _) => Typ::Text,
        _ if texts >= numbers => Typ::Text,
        _ => Typ::Mixed,
    }
}

fn first_text(data: &[Vec<String>], j: usize) -> String {
    data.iter()
        .filter_map(|row| row.get(j))
        .find(|cell| !cell.is_empty() && number(cell).is_none())
        .cloned()
        .unwrap_or_default()
}

fn ensembl_like(data: &[Vec<String>], j: usize) -> bool {
    let (mut hits, mut all) = (0usize, 0usize);
    for cell in data
        .iter()
        .filter_map(|row| row.get(j))
        .filter(|cell| !cell.is_empty() && !summary(cell))
    {
        all += 1;
        if id_class(cell) == 0 {
            hits += 1;
        }
    }
    all > 0 && hits * 10 >= all * 9
}

fn aside(name: &str) -> bool {
    ASIDE.contains(&name) || name.ends_with("_length")
}

fn symbol_column(names: &[String], types: &[Typ], id: usize) -> Option<usize> {
    (0..names.len()).find(|&j| {
        j != id
            && matches!(types[j], Typ::Text | Typ::Mixed)
            && SYMBOL_HEADERS.contains(&names[j].as_str())
    })
}

struct Run {
    id: usize,
    symbol: Option<usize>,
    /// Field position of each counts column.
    samples: Vec<usize>,
    names: Vec<String>,
    estimated: Option<&'static str>,
    ids: Vec<String>,
    symbols: Vec<String>,
    values: Vec<Vec<u32>>,
    stats: Vec<Stats>,
    classes: [usize; 4],
    row: usize,
}

impl Run {
    fn new(
        id: usize,
        symbol: Option<usize>,
        samples: Vec<usize>,
        names: Vec<String>,
        estimated: Option<&'static str>,
    ) -> Self {
        Self {
            id,
            symbol,
            values: vec![Vec::new(); samples.len()],
            stats: vec![Stats::default(); samples.len()],
            samples,
            names,
            estimated,
            ids: Vec::new(),
            symbols: Vec::new(),
            classes: [0; 4],
            row: 0,
        }
    }

    /// The layout from the first rows, and how many leading rows are header.
    fn plan(source: &Source, rows: &[Vec<String>]) -> Result<(Self, usize)> {
        let Some(first) = rows.first() else {
            bail!("The file is empty.");
        };
        let tail_numbers = first.len() > 1 && first[1..].iter().all(|c| number(c).is_some());
        if tail_numbers && !GENE_HEADERS.contains(&norm(&first[0]).as_str()) {
            ensure!(
                first.len() == 2,
                "The file has {} columns and no header line, so Sandhill can't tell which hold counts.",
                first.len()
            );
            let run = Self::new(0, None, vec![1], vec![source.label.clone()], None);
            return Ok((run, 0));
        }
        let data = &rows[1..];
        ensure!(!data.is_empty(), "The file has a header but no gene rows.");
        let mut header = first.clone();
        // R's write.csv leaves the corner of the header out.
        if data[0].len() == header.len() + 1 {
            header.insert(0, String::new());
        }
        let width = header.len();
        let names: Vec<String> = header.iter().map(|h| norm(h)).collect();
        let types: Vec<Typ> = (0..width).map(|j| column_type(data, j)).collect();
        let find = |name: &str| names.iter().position(|n| n == name);

        let single = if let Some(value) = find("expected_count") {
            Some(("RSEM", find("gene_id").unwrap_or(0), value))
        } else if let (Some(value), Some(_), Some(_)) =
            (find("numreads"), find("effectivelength"), find("tpm"))
        {
            Some(("Salmon", 0, value))
        } else if let (Some(value), Some(_)) = (find("est_counts"), find("eff_length")) {
            Some(("kallisto", 0, value))
        } else {
            None
        };
        if let Some((tool, id, value)) = single {
            ensure!(
                types[value] == Typ::Numeric,
                "The {tool} count column has values that aren't numbers."
            );
            let symbol = symbol_column(&names, &types, id);
            let run = Self::new(
                id,
                symbol,
                vec![value],
                vec![source.label.clone()],
                Some(tool),
            );
            return Ok((run, 1));
        }

        let id = if ensembl_like(data, 0) {
            0
        } else {
            (1..width)
                .find(|&j| types[j] == Typ::Text && ensembl_like(data, j))
                .unwrap_or(0)
        };
        let symbol = if id != 0 && matches!(types[0], Typ::Text | Typ::Mixed) {
            Some(0)
        } else {
            symbol_column(&names, &types, id)
        };
        let mut samples = Vec::new();
        let mut sample_names = Vec::new();
        for j in 0..width {
            if j == id || Some(j) == symbol || aside(&names[j]) {
                continue;
            }
            match types[j] {
                Typ::Numeric => {
                    let name = clean_name(&header[j]);
                    ensure!(
                        !name.is_empty(),
                        "Column {} has numbers but no name.",
                        j + 1
                    );
                    samples.push(j);
                    sample_names.push(name);
                }
                Typ::Mixed => bail!(
                    "The column \"{}\" mixes numbers and text such as \"{}\".",
                    header[j],
                    first_text(data, j)
                ),
                Typ::Text | Typ::Empty => {}
            }
        }
        ensure!(
            !samples.is_empty(),
            "The file has no column of numbers to read as counts."
        );
        if sample_names.len() == 1 && COUNT_HEADERS.contains(&norm(&sample_names[0]).as_str()) {
            sample_names[0] = source.label.clone();
        }
        Ok((Self::new(id, symbol, samples, sample_names, None), 1))
    }

    fn feed(&mut self, fields: &[String]) -> Result<()> {
        self.row += 1;
        let id = fields.get(self.id).map_or("", String::as_str);
        if summary(id) {
            return Ok(());
        }
        ensure!(!id.is_empty(), "Data row {} has no gene ID.", self.row);
        for (k, &j) in self.samples.iter().enumerate() {
            let cell = fields.get(j).map_or("", String::as_str);
            let Some(value) = number(cell) else {
                if cell.is_empty() {
                    bail!(
                        "\"{}\" is empty in data row {} (gene {id}), where a count is needed.",
                        self.names[k],
                        self.row
                    );
                }
                bail!(
                    "\"{}\" has \"{cell}\" in data row {} (gene {id}), where a count is needed.",
                    self.names[k],
                    self.row
                );
            };
            let rounded = value.round();
            ensure!(
                rounded <= f64::from(u32::MAX),
                "\"{}\" has {cell} in data row {} (gene {id}), too large for a count.",
                self.names[k],
                self.row
            );
            let stats = &mut self.stats[k];
            stats.sum += value;
            stats.max = stats.max.max(value);
            if value < 0.0 {
                stats.negative += 1;
            }
            if (value - rounded).abs() > WHOLE {
                stats.decimals += 1;
            }
            self.values[k].push(rounded.max(0.0) as u32);
        }
        self.classes[id_class(id)] += 1;
        if let Some(symbol) = self.symbol {
            self.symbols
                .push(symbol_text(fields.get(symbol).map_or("", String::as_str)));
        }
        self.ids.push(id.to_owned());
        Ok(())
    }

    fn finish(self, source: &Source) -> Result<Table> {
        ensure!(!self.ids.is_empty(), "The file has no gene rows.");
        {
            let mut seen = HashSet::with_capacity(self.ids.len());
            if let Some(repeated) = self.ids.iter().find(|id| !seen.insert(id.as_str())) {
                bail!("{repeated} is listed more than once, so its rows can't be told apart.");
            }
        }
        let majority = |n: usize| n * 10 >= self.ids.len() * 9;
        let kind = if majority(self.classes[0]) {
            IdKind::Ensembl
        } else if majority(self.classes[1]) {
            IdKind::Transcript
        } else if majority(self.classes[2]) {
            IdKind::Entrez
        } else {
            IdKind::Symbol
        };
        let symbols = match kind {
            IdKind::Symbol => Symbols::Ids,
            IdKind::Transcript => Symbols::None,
            _ if self.symbols.iter().any(|s| !s.is_empty()) => Symbols::Column(self.symbols),
            _ => Symbols::None,
        };
        let gsm = if self.names.len() == 1 {
            source.gsm.clone()
        } else {
            None
        };
        Ok(Table {
            columns: self
                .names
                .into_iter()
                .map(|name| Column {
                    name,
                    gsm: gsm.clone(),
                })
                .collect(),
            ids: self.ids,
            kind,
            symbols,
            values: self.values,
            stats: self.stats,
            estimated: self.estimated,
        })
    }
}

// ---------------------------------------------------------------- matching

type Found = Option<(String, GeoMatchMethod)>;

fn rank(method: GeoMatchMethod) -> u8 {
    match method {
        GeoMatchMethod::SampleFile => 0,
        GeoMatchMethod::Exact => 1,
        _ => 2,
    }
}

/// Each column's sample, from the file's own sample, an exact or normalized
/// title, GSM number, description or source name, and otherwise a guess from
/// shared words. A sample is never given to two columns.
fn match_columns(columns: &[Column], samples: &[GeoSample]) -> Vec<Found> {
    let mut found: Vec<Found> = columns
        .iter()
        .map(|column| {
            let gsm = column.gsm.as_ref()?;
            (samples.is_empty() || samples.iter().any(|s| &s.gsm == gsm))
                .then(|| (gsm.clone(), GeoMatchMethod::SampleFile))
        })
        .collect();

    let labels: Vec<[Option<&str>; 4]> = samples
        .iter()
        .map(|s| {
            [
                Some(s.title.as_str()),
                Some(s.gsm.as_str()),
                s.characteristics.get(GEO_DESCRIPTION).map(String::as_str),
                s.characteristics.get(GEO_SOURCE_NAME).map(String::as_str),
            ]
        })
        .collect();
    let exact: fn(&str) -> String = |text| text.trim().to_owned();
    let tiers = [
        (GeoMatchMethod::Exact, exact),
        (GeoMatchMethod::Normalized, fold),
    ];
    for (method, key) in tiers {
        let keys: Vec<[String; 4]> = labels
            .iter()
            .map(|&row| row.map(|label| label.map(key).unwrap_or_default()))
            .collect();
        for (i, column) in columns.iter().enumerate() {
            if found[i].is_some() {
                continue;
            }
            let wanted = key(&column.name);
            if wanted.is_empty() {
                continue;
            }
            for k in 0..4 {
                let mut hits = keys
                    .iter()
                    .enumerate()
                    .filter(|(_, row)| row[k] == wanted)
                    .map(|(s, _)| s);
                if let (Some(only), None) = (hits.next(), hits.next()) {
                    found[i] = Some((samples[only].gsm.clone(), method));
                    break;
                }
            }
        }
    }

    // Two columns for one sample: the stronger match keeps it, a tie loses it.
    let mut claims: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, f) in found.iter().enumerate() {
        if let Some((gsm, _)) = f {
            claims.entry(gsm.clone()).or_default().push(i);
        }
    }
    for claimants in claims.values().filter(|c| c.len() > 1) {
        let ranks: Vec<u8> = claimants
            .iter()
            .map(|&i| found[i].as_ref().map_or(3, |f| rank(f.1)))
            .collect();
        let best = ranks.iter().copied().min().unwrap_or(3);
        let tied = ranks.iter().filter(|&&r| r == best).count() > 1;
        for (&i, &r) in claimants.iter().zip(&ranks) {
            if tied || r != best {
                found[i] = None;
            }
        }
    }

    let taken: HashSet<&str> = found.iter().flatten().map(|(g, _)| g.as_str()).collect();
    let free_samples: Vec<usize> = (0..samples.len())
        .filter(|&s| !taken.contains(samples[s].gsm.as_str()))
        .collect();
    let free_columns: Vec<usize> = (0..columns.len()).filter(|&c| found[c].is_none()).collect();
    for (column, sample) in guess(columns, samples, &free_columns, &free_samples) {
        found[column] = Some((samples[sample].gsm.clone(), GeoMatchMethod::Guess));
    }
    found
}

fn digits_only(token: &str) -> bool {
    token.bytes().all(|b| b.is_ascii_digit())
}

/// The words of a label: its runs of letters and digits, and the letter and
/// digit parts of each (`N1` and `exp1a` also give `exp` and `1`).
fn tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let word = word.to_lowercase();
        out.insert(word.clone());
        let mut piece = String::new();
        let mut digit = false;
        for c in word.chars() {
            let is_digit = c.is_ascii_digit();
            if !piece.is_empty() && is_digit != digit {
                out.insert(std::mem::take(&mut piece));
            }
            digit = is_digit;
            piece.push(c);
        }
        if !piece.is_empty() {
            out.insert(piece);
        }
    }
    out.retain(|t| t.chars().count() > 1 || digits_only(t));
    out
}

fn synonym(token: &str) -> Option<usize> {
    SYNONYMS.iter().position(|group| group.contains(&token))
}

fn subsequence(short: &str, long: &str) -> bool {
    let mut long = long.chars();
    short.chars().all(|c| long.any(|l| l == c))
}

/// 6 same word, 5 same meaning, 4 one starts the other, 3 an abbreviation,
/// 2 the same number.
fn token_score(a: &str, b: &str) -> i32 {
    if a == b {
        return if digits_only(a) { 2 } else { 6 };
    }
    if digits_only(a) || digits_only(b) {
        return 0;
    }
    if let (Some(x), Some(y)) = (synonym(a), synonym(b))
        && x == y
    {
        return 5;
    }
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if short.chars().count() < 2 {
        0
    } else if long.starts_with(short) {
        4
    } else if short.chars().next() == long.chars().next() && subsequence(short, long) {
        3
    } else {
        0
    }
}

/// (words, total) score of a column's words against a sample's.
fn score(column: &BTreeSet<String>, sample: &BTreeSet<String>) -> (i32, i32) {
    let (mut words, mut digits) = (0, 0);
    for a in column {
        let best = sample.iter().map(|b| token_score(a, b)).max().unwrap_or(0);
        if digits_only(a) {
            digits += best;
        } else {
            words += best;
        }
    }
    (words, words + digits)
}

fn unique_best(len: usize, score: impl Fn(usize) -> Option<i32>) -> Option<usize> {
    let mut best: Option<(i32, usize)> = None;
    let mut tied = false;
    for i in 0..len {
        let Some(s) = score(i) else { continue };
        match best {
            Some((b, _)) if s < b => {}
            Some((b, _)) if s == b => tied = true,
            _ => {
                best = Some((s, i));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|(_, i)| i)
}

/// Pairs a column with a sample when each is the other's clear best by shared
/// words, then repeats with what is left. Ties are left for the user.
fn guess(
    columns: &[Column],
    samples: &[GeoSample],
    free_columns: &[usize],
    free_samples: &[usize],
) -> Vec<(usize, usize)> {
    let column_words: Vec<_> = free_columns
        .iter()
        .map(|&c| tokens(&columns[c].name))
        .collect();
    let sample_words: Vec<_> = free_samples
        .iter()
        .map(|&s| {
            let sample = &samples[s];
            let mut words = tokens(&sample.title);
            for value in sample.characteristics.values() {
                words.extend(tokens(value));
            }
            words
        })
        .collect();
    let scores: Vec<Vec<(i32, i32)>> = column_words
        .iter()
        .map(|c| sample_words.iter().map(|s| score(c, s)).collect())
        .collect();
    let mut open_columns = vec![true; free_columns.len()];
    let mut open_samples = vec![true; free_samples.len()];
    let mut pairs = Vec::new();
    loop {
        let mut round = Vec::new();
        for c in (0..free_columns.len()).filter(|&c| open_columns[c]) {
            let Some(s) = unique_best(free_samples.len(), |s| {
                open_samples[s].then(|| scores[c][s].1)
            }) else {
                continue;
            };
            let back = unique_best(free_columns.len(), |c2| {
                open_columns[c2].then(|| scores[c2][s].1)
            });
            if back == Some(c) && scores[c][s].0 >= MIN_WORDS {
                round.push((c, s));
            }
        }
        if round.is_empty() {
            return pairs;
        }
        for (c, s) in round {
            open_columns[c] = false;
            open_samples[s] = false;
            pairs.push((free_columns[c], free_samples[s]));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn read(name: &str, text: &str) -> Table {
        Table::read(name, None, text.as_bytes()).unwrap()
    }

    fn written(table: &Table, selected: &[(usize, &str)]) -> String {
        let mut out = Vec::new();
        table.write(&mut out, selected.iter().copied()).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn sample(gsm: &str, title: &str, labels: &[(&str, &str)]) -> GeoSample {
        GeoSample {
            gsm: gsm.into(),
            title: title.into(),
            characteristics: labels
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
        }
    }

    fn names(table: &Table) -> Vec<&str> {
        table.columns.iter().map(|c| c.name.as_str()).collect()
    }

    fn refused(table: &Table) -> String {
        match table.verdict() {
            GeoAuthorVerdict::Refused { reason } => reason,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn matrix_with_ensembl_ids_and_gene_names() {
        let table = read(
            "GSE1_raw.counts.csv.gz",
            "Geneid,gene_name,WT_Con1A,N1_Het_Exp1A\n\
             ENSG00000000003.15,TSPAN6,150000,250000\n\
             ENSG00000000005.6,TNMD,0,30\n",
        );
        assert_eq!(names(&table), ["WT_Con1A", "N1_Het_Exp1A"]);
        assert_eq!(table.gene_header(), "EnsemblID");
        assert!(table.has_gene_symbols());
        assert_eq!(table.verdict(), GeoAuthorVerdict::Raw);
        assert_eq!(
            written(&table, &[(1, "b"), (0, "a")]),
            "EnsemblID\tgene_symbol\tb\ta\n\
             ENSG00000000003.15\tTSPAN6\t250000\t150000\n\
             ENSG00000000005.6\tTNMD\t30\t0\n"
        );
    }

    #[test]
    fn r_style_header_without_a_corner_cell() {
        let table = read(
            "counts.txt",
            "\"WT1\" \"WT2\"\n\"ENSG00000000003\" 1 2\n\"ENSG00000000005\" 3 4\n",
        );
        assert_eq!(names(&table), ["WT1", "WT2"]);
        assert_eq!(table.ids.len(), 2);
        assert!(!table.has_gene_symbols());
    }

    #[test]
    fn htseq_file_per_sample_drops_summary_lines() {
        let table = read(
            "GSM100_sampleA.counts.txt.gz",
            "ENSG00000000003\t10\nENSG00000000005\t0\n__no_feature\t5\n__ambiguous\t1\n",
        );
        assert_eq!(names(&table), ["sampleA"]);
        assert_eq!(table.columns[0].gsm.as_deref(), Some("GSM100"));
        assert_eq!(table.ids, ["ENSG00000000003", "ENSG00000000005"]);
        assert_eq!(table.values, [[10, 0]]);
    }

    #[test]
    fn feature_counts_sets_annotation_aside_and_names_bam_files() {
        let table = read(
            "all.txt",
            "# Program:featureCounts v2.0\n\
             Geneid\tChr\tStart\tEnd\tStrand\tLength\t/data/WT1.bam\t/data/WT2.Aligned.sortedByCoord.out.bam\n\
             ENSG00000000003\t1;1\t10;20\t15;25\t+;+\t900\t5\t6\n\
             ENSG00000000005\t2\t5\t9\t-\t300\t0\t1\n",
        );
        assert_eq!(names(&table), ["WT1", "WT2"]);
        assert_eq!(table.values, [[5, 0], [6, 1]]);
    }

    #[test]
    fn rsem_estimates_are_rounded_and_reported() {
        let table = read(
            "sampleB/sampleB.genes.results",
            "gene_id\ttranscript_id(s)\tlength\teffective_length\texpected_count\tTPM\tFPKM\n\
             ENSG00000000003\tENST1,ENST2\t1000\t900.5\t150000.4\t3.1\t2.2\n\
             ENSG00000000005\tENST3\t500\t400.0\t60000.6\t0.0\t0.0\n",
        );
        assert_eq!(names(&table), ["sampleB"]);
        assert_eq!(
            table.verdict(),
            GeoAuthorVerdict::Estimated {
                tool: "RSEM".into()
            }
        );
        assert_eq!(
            written(&table, &[(0, "sampleB")]),
            "EnsemblID\tsampleB\nENSG00000000003\t150000\nENSG00000000005\t60001\n"
        );
    }

    #[test]
    fn transcript_level_files_are_refused_and_named_by_their_folder() {
        let table = read(
            "sampleA/quant.sf",
            "Name\tLength\tEffectiveLength\tTPM\tNumReads\nENST00000456328.2\t1657\t1500\t0.5\t10.0\n",
        );
        assert_eq!(names(&table), ["sampleA"]);
        assert!(refused(&table).contains("transcripts"));
        assert!(table.write(Vec::new(), [(0, "s")]).is_err());
    }

    #[test]
    fn values_that_are_not_counts_are_refused_with_the_likely_kind() {
        let fpkm = read("t.csv", "gene,s1,s2\nTP53,150.5,2000.25\nMYC,3.1,4000.5\n");
        assert!(refused(&fpkm).contains("FPKM"));
        assert!(refused(&fpkm).contains("DESeq2 needs raw counts"));
        let logged = read("t.csv", "gene,s1,s2\nTP53,1.5,2.25\nMYC,3.1,4.5\n");
        assert!(refused(&logged).contains("log-scaled"));
        let centred = read("t.csv", "gene,s1\nTP53,-1\nMYC,2\n");
        assert!(refused(&centred).contains("negative"));
        let tpm = read("t.csv", "gene,s1\nTP53,500000.5\nMYC,499999.5\n");
        assert!(refused(&tpm).contains("TPM"));
    }

    #[test]
    fn small_column_totals_are_refused() {
        let table = |count: u32| {
            let mut text = String::from("gene,s1\n");
            for i in 0..6000 {
                text += &format!("g{i},{count}\n");
            }
            read("t.csv", &text)
        };
        assert!(refused(&table(1)).contains("6,000"));
        assert_eq!(table(100).verdict(), GeoAuthorVerdict::Raw);
        let tiny = read("t.csv", "gene,s1,s2\nTP53,100000,1\nMYC,200000,2\n");
        let why = refused(&tiny);
        assert!(why.contains("(s2)") && why.contains("only 3 counts"));
    }

    #[test]
    fn entrez_ids_and_whole_number_checks() {
        let table = read("t.tsv", "GeneID\ts1\n7157\t70000\n4609\t80000\n");
        assert_eq!(table.gene_header(), "GeneID");
        assert_eq!(
            written(&table, &[(0, "s")]),
            "GeneID\ts\n7157\t70000\n4609\t80000\n"
        );
        let bad = Table::read(
            "t.csv",
            None,
            "gene,s1\nTP53,1\nMYC,2\nEGFR,3\nKRAS,NA\n".as_bytes(),
        );
        assert!(
            bad.unwrap_err()
                .to_string()
                .contains("mixes numbers and text")
        );
        let mut late = String::from("gene,s1\n");
        for i in 0..300 {
            late += &format!("g{i},1\n");
        }
        late += "g300,NA\n";
        let err = Table::read("t.csv", None, late.as_bytes()).unwrap_err();
        assert!(err.to_string().contains("\"s1\" has \"NA\""));
        let twice = Table::read("t.csv", None, "gene,s1\nTP53,1\nTP53,2\n".as_bytes());
        assert!(twice.unwrap_err().to_string().contains("more than once"));
    }

    #[test]
    fn symbol_ids_are_their_own_symbols_and_names_are_quoted_when_needed() {
        let table = read("t.csv", "gene,s1\nTP53,100000\n\"A,B\",200000\n");
        assert!(table.has_gene_symbols());
        assert_eq!(
            written(&table, &[(0, "s 1")]),
            "Symbol\tgene_symbol\ts 1\nTP53\tTP53\t100000\nA,B\tA,B\t200000\n"
        );
        assert!(table.write(Vec::new(), [(0, GEO_SYMBOL_COLUMN)]).is_err());
        assert!(table.write(Vec::new(), [(0, "a"), (0, "b")]).is_err());
        assert!(table.write(Vec::new(), [(1, "a")]).is_err());
    }

    #[test]
    fn join_lines_genes_up_and_refuses_different_gene_sets() {
        let a = read("GSM1_a.txt", "ENSG00000000003\t1\nENSG00000000005\t2\n");
        let b = read("GSM2_b.txt", "ENSG00000000005\t20\nENSG00000000003\t10\n");
        let joined = Table::join(vec![a.clone(), b]).unwrap();
        assert_eq!(names(&joined), ["a", "b"]);
        assert_eq!(joined.values, [[1, 2], [10, 20]]);
        assert_eq!(joined.columns[1].gsm.as_deref(), Some("GSM2"));
        let other = read("GSM3_c.txt", "ENSG00000000003\t1\nENSG00000000099\t2\n");
        assert!(Table::join(vec![a.clone(), other]).is_err());
        let shorter = read("GSM3_c.txt", "ENSG00000000003\t1\n");
        assert!(Table::join(vec![a, shorter]).is_err());
        assert!(Table::join(Vec::new()).is_err());
    }

    #[test]
    fn matching_is_exact_then_normalized_and_never_shares_a_sample() {
        let samples = [
            sample("GSM1", "Ctrl_1", &[]),
            sample("GSM2", "Ctrl_2", &[(GEO_SOURCE_NAME, "brain control")]),
            sample("GSM3", "Case_1", &[(GEO_DESCRIPTION, "patient 7")]),
        ];
        let table = read("t.csv", "gene,Ctrl_1,ctrl-2,GSM3\nTP53,1,2,3\nMYC,4,5,6\n");
        let preview = table.preview("t.csv".into(), &samples);
        let got: Vec<_> = preview
            .columns
            .iter()
            .map(|c| (c.gsm.as_deref(), c.method))
            .collect();
        assert_eq!(
            got,
            [
                (Some("GSM1"), Some(GeoMatchMethod::Exact)),
                (Some("GSM2"), Some(GeoMatchMethod::Normalized)),
                (Some("GSM3"), Some(GeoMatchMethod::Exact)),
            ]
        );
        assert_eq!(preview.genes, 2);

        let by_label = read("t.csv", "gene,brain control,patient 7\nTP53,1,2\n");
        let preview = by_label.preview("t.csv".into(), &samples);
        assert_eq!(preview.columns[0].gsm.as_deref(), Some("GSM2"));
        assert_eq!(preview.columns[1].gsm.as_deref(), Some("GSM3"));

        // The same sample twice: the exact match keeps it.
        let twice = read("t.csv", "gene,Ctrl_1,ctrl_1\nTP53,1,2\n");
        let preview = twice.preview("t.csv".into(), &samples[..1]);
        assert_eq!(preview.columns[0].gsm.as_deref(), Some("GSM1"));
        assert_eq!(preview.columns[1].gsm, None);
        assert_eq!(preview.columns[1].method, None);
    }

    #[test]
    fn a_sample_file_names_its_sample() {
        let samples = [sample("GSM5", "Liver", &[]), sample("GSM6", "Lung", &[])];
        let table = Table::read(
            "whatever.txt",
            Some("GSM6".into()),
            "ENSG00000000003\t1\n".as_bytes(),
        )
        .unwrap();
        let preview = table.preview("x".into(), &samples);
        assert_eq!(preview.columns[0].gsm.as_deref(), Some("GSM6"));
        assert_eq!(preview.columns[0].method, Some(GeoMatchMethod::SampleFile));
        assert!(preview.columns[0].method.unwrap().automatic());
    }

    #[test]
    fn guesses_come_from_shared_words_and_are_marked() {
        let samples = [
            sample("GSM1", "Wildtype_Baseline_Rep1", &[]),
            sample("GSM2", "Wildtype_Stretch_Rep1", &[]),
            sample("GSM3", "NOTCH1_Baseline_Rep1", &[("genotype", "NOTCH1+/-")]),
            sample("GSM4", "NOTCH1_Stretch_Rep1", &[("genotype", "NOTCH1+/-")]),
        ];
        let table = read(
            "GSE337220_raw.counts.csv",
            "gene,N1_Het_Exp1,WT_Con1,N1_Het_Con1,WT_Exp1\nTP53,1,2,3,4\n",
        );
        let preview = table.preview("x".into(), &samples);
        let got: Vec<_> = preview
            .columns
            .iter()
            .map(|c| (c.gsm.as_deref().unwrap(), c.method.unwrap()))
            .collect();
        assert_eq!(
            got,
            [
                ("GSM4", GeoMatchMethod::Guess),
                ("GSM1", GeoMatchMethod::Guess),
                ("GSM3", GeoMatchMethod::Guess),
                ("GSM2", GeoMatchMethod::Guess),
            ]
        );
        assert!(!GeoMatchMethod::Guess.automatic());
    }

    #[test]
    fn unrelated_columns_stay_unmatched() {
        let samples = [sample("GSM1", "Liver_1", &[])];
        let table = read("t.csv", "gene,Zebra\nTP53,1\n");
        let preview = table.preview("x".into(), &samples);
        assert_eq!(preview.columns[0].gsm, None);
        let none = table.preview("x".into(), &[]);
        assert_eq!(none.columns[0].method, None);
    }

    fn workbook(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn excel_reads_the_first_sheet_that_holds_counts() {
        let bytes = workbook(&[
            (
                "xl/workbook.xml",
                "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>\
                 <sheet name=\"Readme\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Counts\" sheetId=\"2\" r:id=\"rId2\"/></sheets></workbook>",
            ),
            (
                "xl/_rels/workbook.xml.rels",
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"x\" Target=\"worksheets/sheet1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"x\" Target=\"worksheets/sheet2.xml\"/></Relationships>",
            ),
            (
                "xl/sharedStrings.xml",
                "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si><t>Notes</t></si><si><t>gene</t></si><si><t>S1</t></si>\
                 <si><r><t>S</t></r><r><t>2</t></r></si><si><t>TP53</t></si><si><t>MYC</t></si></sst>",
            ),
            (
                "xl/worksheets/sheet1.xml",
                "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c></row></sheetData></worksheet>",
            ),
            (
                "xl/worksheets/sheet2.xml",
                "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>\
                 <row r=\"1\"><c r=\"A1\" t=\"s\"><v>1</v></c><c r=\"B1\" t=\"s\"><v>2</v></c><c r=\"C1\" t=\"s\"><v>3</v></c></row>\
                 <row r=\"2\"><c r=\"A2\" t=\"s\"><v>4</v></c><c r=\"B2\"><v>10</v></c><c r=\"C2\"><v>20</v></c></row>\
                 <row r=\"3\"><c r=\"A3\" t=\"s\"><v>5</v></c><c r=\"B3\"><v>3</v></c><c r=\"C3\"><v>4</v></c></row>\
                 </sheetData></worksheet>",
            ),
        ]);
        let table = Table::read("counts.xlsx", None, Cursor::new(bytes)).unwrap();
        assert_eq!(names(&table), ["S1", "S2"]);
        assert_eq!(table.ids, ["TP53", "MYC"]);
        assert_eq!(table.values, [[10, 3], [20, 4]]);
        let old = Table::read("counts.xls", None, "x".as_bytes());
        assert!(old.unwrap_err().to_string().contains(".xlsx"));
        let broken = Table::read("counts.xlsx", None, "not a zip".as_bytes());
        assert!(broken.is_err());
    }

    #[test]
    fn reader_errors_come_back_unchanged() {
        struct Cancelled;
        impl Read for Cancelled {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("cancelled"))
            }
        }
        let err = Table::read("t.csv", None, Cancelled).unwrap_err();
        let source = err.downcast_ref::<io::Error>().unwrap();
        assert_eq!(source.to_string(), "cancelled");
    }

    #[test]
    fn labels_come_from_file_names_and_folders() {
        for (name, label, gsm) in [
            ("GSM123_Liver-1.txt.gz", "Liver-1", Some("GSM123")),
            ("GSM123.counts.txt", "GSM123", Some("GSM123")),
            ("a/b/sampleA_salmon/quant.sf", "sampleA", None),
            ("sample.genes.results", "sample", None),
            ("counts.txt", "counts", None),
            ("GSMX_a.txt", "GSMX_a", None),
            (
                "GSM5239329_C2S_1.genes.results.txt",
                "C2S_1",
                Some("GSM5239329"),
            ),
        ] {
            let (got, from_name) = sample_label(name);
            assert_eq!((got.as_str(), from_name.as_deref()), (label, gsm), "{name}");
        }
    }

    #[test]
    fn rsem_files_named_with_a_txt_ending_are_read_the_same() {
        let table = read(
            "GSM5239329_C2S_1.genes.results.txt",
            "gene_id\ttranscript_id(s)\tlength\teffective_length\texpected_count\tTPM\tFPKM\n\
             ENSG00000000003\tENST1\t1000\t900.5\t250000.5\t3.1\t2.2\n",
        );
        assert_eq!(names(&table), ["C2S_1"]);
        assert_eq!(table.columns[0].gsm.as_deref(), Some("GSM5239329"));
        assert_eq!(
            table.verdict(),
            GeoAuthorVerdict::Estimated {
                tool: "RSEM".into()
            }
        );
    }
}
