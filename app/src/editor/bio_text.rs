//! Lossless, bounded highlighting for bioinformatics and workflow text
//! (`docs/decisions/files.md`, Juanjose 2026-11-13): FASTA and FASTQ bases,
//! genomics tables' columns, Newick and Nexus trees, and Nextflow, WDL
//! and BibTeX keywords. Ported unchanged from today's
//! `app/src/editor/bio_text.rs`; only the drawing differs (the editor's
//! decorations, through `colour::Piece`). Work and marks are limited so
//! long sequences can't stall editing.
use std::ops::Range;

use super::colour::{self, Look, Piece};

const HIGHLIGHT_BYTES: usize = 262_144;
const MAX_MARKS: usize = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Muted,
    Header,
    Base(u8),
    Column(usize),
    Keyword,
    String,
    Number,
}

#[derive(Debug, PartialEq, Eq)]
struct Mark {
    range: Range<usize>,
    ink: Ink,
}

fn push(out: &mut Vec<Mark>, range: Range<usize>, ink: Ink) {
    if !range.is_empty() && out.len() < MAX_MARKS {
        out.push(Mark { range, ink });
    }
}

fn bases(text: &str, offset: usize, out: &mut Vec<Mark>) {
    let mut start = 0;
    let mut previous = None;
    for (i, byte) in text.bytes().enumerate() {
        let ink = match byte.to_ascii_uppercase() {
            b'A' => Some(Ink::Base(0)),
            b'C' => Some(Ink::Base(1)),
            b'G' => Some(Ink::Base(2)),
            b'T' | b'U' => Some(Ink::Base(3)),
            b'N' => Some(Ink::Base(4)),
            _ => None,
        };
        if ink != previous {
            if let Some(ink) = previous {
                push(out, offset + start..offset + i, ink);
            }
            previous = ink;
            start = i;
        }
        if out.len() == MAX_MARKS {
            return;
        }
    }
    if let Some(ink) = previous {
        push(out, offset + start..offset + text.len(), ink);
    }
}

fn sequence_marks(text: &str, fastq: bool) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut offset = 0;
    // FASTQ sequence/quality may span lines. Quality is counted, not guessed
    // from '@' or '+', both of which are valid quality characters.
    let mut state = 0;
    let mut sequence_len = 0;
    let mut quality_len = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        if !fastq {
            if line.starts_with('>') {
                push(&mut out, offset..offset + line.len(), Ink::Header);
            } else if line.starts_with(';') {
                push(&mut out, offset..offset + line.len(), Ink::Muted);
            } else {
                bases(line, offset, &mut out);
            }
        } else {
            match state {
                0 if line.starts_with('@') => {
                    push(&mut out, offset..offset + line.len(), Ink::Header);
                    sequence_len = 0;
                    quality_len = 0;
                    state = 1;
                }
                1 if line.starts_with('+') => {
                    push(&mut out, offset..offset + line.len(), Ink::Muted);
                    state = 2;
                }
                1 => {
                    sequence_len += line.len();
                    bases(line, offset, &mut out);
                }
                2 => {
                    push(&mut out, offset..offset + line.len(), Ink::Muted);
                    quality_len += line.len();
                    if quality_len >= sequence_len {
                        state = 0;
                    }
                }
                _ => {}
            }
        }
        offset += raw.len();
        if out.len() == MAX_MARKS {
            break;
        }
    }
    out
}

fn table_marks(text: &str) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut offset = 0;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\r', '\n']);
        let declares = ["track", "browser", "fixedStep", "variableStep"]
            .iter()
            .any(|word| {
                line.strip_prefix(word)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
            });
        if declares {
            // UCSC track lines (BED, bedGraph, wiggle) describe what follows.
            push(&mut out, offset..offset + line.len(), Ink::Header);
        } else if line.trim_start().starts_with(['#', '@', '%']) {
            push(&mut out, offset..offset + line.len(), Ink::Muted);
        } else {
            let mut start = 0;
            let mut column = 0;
            let tabs = line.contains('\t');
            for (i, byte) in line.bytes().enumerate() {
                if byte == b'\t' || (!tabs && byte.is_ascii_whitespace()) {
                    push(&mut out, offset + start..offset + i, Ink::Column(column));
                    if tabs || start < i {
                        column += 1;
                    }
                    start = i + 1;
                }
                if out.len() == MAX_MARKS {
                    break;
                }
            }
            push(
                &mut out,
                offset + start..offset + line.len(),
                Ink::Column(column),
            );
        }
        offset += raw.len();
        if out.len() == MAX_MARKS {
            break;
        }
    }
    out
}

fn keyword_marks(text: &str, language: &str) -> Vec<Mark> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() && out.len() < MAX_MARKS {
        let start = i;
        let byte = bytes[i];
        if byte == b'#' || bytes.get(i..i + 2) == Some(b"//") {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            push(&mut out, start..i, Ink::Muted);
        } else if bytes.get(i..i + 2) == Some(b"/*") {
            i += 2;
            while i < bytes.len() && bytes.get(i..i + 2) != Some(b"*/") {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            push(&mut out, start..i, Ink::Muted);
        } else if byte == b'\'' || byte == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == byte {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            push(&mut out, start..i, Ink::String);
        } else if language == "bibtex" && byte == b'%' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            push(&mut out, start..i, Ink::Muted);
        } else if byte.is_ascii_alphabetic()
            || byte == b'_'
            || (language == "bibtex" && byte == b'@')
        {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &text[start..i];
            let keyword = match language {
                "nextflow" => matches!(
                    word,
                    "process"
                        | "workflow"
                        | "input"
                        | "output"
                        | "script"
                        | "shell"
                        | "exec"
                        | "when"
                        | "include"
                        | "from"
                        | "params"
                        | "Channel"
                        | "emit"
                        | "take"
                        | "main"
                        | "publishDir"
                        | "container"
                        | "conda"
                ),
                "wdl" => matches!(
                    word,
                    "version"
                        | "task"
                        | "workflow"
                        | "call"
                        | "input"
                        | "output"
                        | "command"
                        | "runtime"
                        | "meta"
                        | "parameter_meta"
                        | "scatter"
                        | "in"
                        | "if"
                        | "as"
                        | "import"
                        | "String"
                        | "Int"
                        | "Float"
                        | "Boolean"
                        | "File"
                        | "Array"
                        | "Map"
                        | "Object"
                ),
                "bibtex" => word.starts_with('@') || text[i..].trim_start().starts_with('='),
                _ => false,
            };
            if keyword {
                push(&mut out, start..i, Ink::Keyword);
            }
        } else {
            // Advance a whole codepoint, so all decoration endpoints are UTF-8 boundaries.
            i += text[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// Newick and Nexus trees: comments in brackets, quoted names, and the
/// branch lengths after colons. Nexus's words count only in a file that
/// says it is Nexus, as a Newick tree may name a taxon `tree` or `end`.
fn tree_marks(text: &str) -> Vec<Mark> {
    const WORDS: [&str; 19] = [
        "begin",
        "end",
        "endblock",
        "taxa",
        "trees",
        "tree",
        "data",
        "characters",
        "dimensions",
        "format",
        "matrix",
        "taxlabels",
        "translate",
        "sets",
        "assumptions",
        "charset",
        "taxset",
        "mrbayes",
        "paup",
    ];
    let bytes = text.as_bytes();
    let nexus = text
        .trim_start()
        .get(..6)
        .is_some_and(|s| s.eq_ignore_ascii_case("#nexus"));
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() && out.len() < MAX_MARKS {
        let start = i;
        let byte = bytes[i];
        if byte == b'[' {
            // Comments nest.
            let mut depth = 0usize;
            while i < bytes.len() {
                match bytes[i] {
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    _ => {}
                }
                i += 1;
                if depth == 0 {
                    break;
                }
            }
            push(&mut out, start..i, Ink::Muted);
        } else if byte == b'\'' || byte == b'"' {
            i += 1;
            while i < bytes.len() {
                i += 1;
                if bytes[i - 1] == byte {
                    // A doubled quote is a quote inside the name.
                    if bytes.get(i) == Some(&byte) {
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            push(&mut out, start..i, Ink::String);
        } else if byte == b':' {
            i += 1;
            let number = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit()
                    || matches!(bytes[i], b'.' | b'-' | b'+' | b'e' | b'E'))
            {
                i += 1;
            }
            push(&mut out, number..i, Ink::Number);
        } else if nexus && (byte.is_ascii_alphabetic() || byte == b'#') {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = text[start..i].to_ascii_lowercase();
            if word == "#nexus" || WORDS.contains(&word.as_str()) {
                push(&mut out, start..i, Ink::Keyword);
            }
        } else {
            i += text[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

fn marks(text: &str, language: &str) -> Vec<Mark> {
    match language {
        "fasta" => sequence_marks(text, false),
        "fastq" => sequence_marks(text, true),
        "bio-table" => table_marks(text),
        "tree" => tree_marks(text),
        _ => keyword_marks(text, language),
    }
}

/// The languages coloured here (a colouring's key).
pub fn colours(language: &str) -> bool {
    matches!(
        language,
        "fasta" | "fastq" | "bio-table" | "tree" | "nextflow" | "wdl" | "bibtex" | "csv" | "tsv"
    )
}

/// `text`'s pieces as `language` (one of [`colours`]'), with today's
/// terminal colours: the first 256 KB, at most 50,000 marks.
pub fn pieces(text: &str, language: &str) -> Vec<Piece> {
    let mut end = text.len().min(HIGHLIGHT_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let text = &text[..end];
    if let sep @ ("csv" | "tsv") = language {
        return colour::pieces(
            text,
            &delimited_spans(text, if sep == "csv" { b',' } else { b'\t' }),
        );
    }
    let spans: Vec<(Range<usize>, Look)> = marks(text, language)
        .into_iter()
        .map(|mark| {
            let ink = match mark.ink {
                Ink::Muted => colour::Ink::Ansi(8),
                Ink::Header => colour::Ink::Ansi(4),
                Ink::Base(index) => colour::Ink::Ansi([2, 4, 3, 1, 8][index as usize]),
                Ink::Column(column) => colour::Ink::Ansi([4, 2, 5, 6, 3, 1][column % 6]),
                Ink::Keyword => colour::Ink::Ansi(5),
                Ink::String => colour::Ink::Ansi(2),
                Ink::Number => colour::Ink::Ansi(3),
            };
            (mark.range, Look::coloured(ink))
        })
        .collect();
    colour::pieces(text, &spans)
}

/// A CSV or TSV file's fields coloured by column, the header row bold
/// (today's `app/src/editor/delimited.rs`: quote-aware, a quote opening
/// only at a field's start, doubled quotes staying in the field).
pub(crate) fn delimited_spans(text: &str, sep: u8) -> Vec<(Range<usize>, Look)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut field_start = i;
    let mut column = 0;
    let mut quoted = false;
    let mut header = true;
    let mut push = |range: Range<usize>, column: usize, header: bool| {
        if range.is_empty() || out.len() >= MAX_MARKS {
            return;
        }
        let look = Look::coloured(colour::Ink::Ansi([4, 2, 5, 6, 3, 1][column % 6]));
        out.push((range, if header { look.bolded() } else { look }));
    };
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            if quoted && bytes.get(i + 1) == Some(&b'"') {
                i += 2;
                continue;
            }
            if quoted || i == field_start {
                quoted = !quoted;
            }
        } else if !quoted && (b == sep || b == b'\r' || b == b'\n') {
            push(start..i, column, header);
            if b == sep {
                column += 1;
            } else {
                header = false;
                column = 0;
                if b == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
            }
            start = i + 1;
            field_start = start;
        }
        i += 1;
    }
    push(start..text.len(), column, header);
    out
}

#[cfg(test)]
mod tests {
    use super::{Ink, keyword_marks, sequence_marks, table_marks, tree_marks};

    #[test]
    fn fasta_headers_and_base_ranges_preserve_original_offsets() {
        let text = ">α\r\nAACtN\r\n";
        let marks = sequence_marks(text, false);
        assert_eq!(marks[0].range, 0..3);
        assert_eq!(marks[0].ink, Ink::Header);
        assert_eq!(&text[marks[1].range.clone()], "AA");
        assert_eq!(marks[1].ink, Ink::Base(0));
        assert_eq!(&text[marks[4].range.clone()], "N");
        assert!(marks.iter().all(|m| text.get(m.range.clone()).is_some()));
    }

    #[test]
    fn fastq_multiline_quality_is_not_mistaken_for_headers() {
        let text = "@one\nAC\nGT\n+\n@@\n++\n@two\nN\n+\n!\n";
        let marks = sequence_marks(text, true);
        let headers: Vec<_> = marks
            .iter()
            .filter(|m| m.ink == Ink::Header)
            .map(|m| &text[m.range.clone()])
            .collect();
        assert_eq!(headers, ["@one", "@two"]);
        for quality in ["@@", "++", "!"] {
            assert!(
                marks
                    .iter()
                    .any(|m| m.ink == Ink::Muted && &text[m.range.clone()] == quality)
            );
        }
    }

    #[test]
    fn vcf_and_bed_headers_columns_and_empty_fields() {
        for text in [
            "##vcf\r\n#CHROM\tPOS\r\nchrα\t\t42\r\n",
            "chr1\t10\t20\n",
            "@HD\tVN:1\n%matrix\n",
        ] {
            let marks = table_marks(text);
            assert!(marks.iter().all(|m| text.get(m.range.clone()).is_some()));
            for mark in &marks {
                if let Ink::Column(_) = mark.ink {
                    assert!(!text[mark.range.clone()].contains(['\t', '\r', '\n']));
                }
            }
            if text.starts_with("##") {
                assert!(
                    marks
                        .iter()
                        .any(|m| m.ink == Ink::Column(2) && &text[m.range.clone()] == "42")
                );
                assert_eq!(marks[0].ink, Ink::Muted);
            }
        }
    }

    #[test]
    fn keyword_strings_comments_and_bib_fields() {
        let text = "workflow { process X // task\n script: \"input α\" }";
        let marks = keyword_marks(text, "nextflow");
        assert!(
            marks
                .iter()
                .any(|m| m.ink == Ink::Keyword && &text[m.range.clone()] == "workflow")
        );
        assert!(
            marks
                .iter()
                .any(|m| m.ink == Ink::Muted && &text[m.range.clone()] == "// task")
        );
        assert!(
            marks
                .iter()
                .any(|m| m.ink == Ink::String && &text[m.range.clone()] == "\"input α\"")
        );
        let bib = "@article{key, title = \"Hi\", year={2026}}";
        let fields: Vec<_> = keyword_marks(bib, "bibtex")
            .into_iter()
            .filter(|m| m.ink == Ink::Keyword)
            .map(|m| bib[m.range].to_string())
            .collect();
        assert_eq!(fields, ["@article", "title", "year"]);
        let wdl = "task hello { input { File x } command { echo hi } }";
        assert!(
            keyword_marks(wdl, "wdl")
                .iter()
                .any(|m| &wdl[m.range.clone()] == "File")
        );
    }

    #[test]
    fn track_lines_head_bed_and_wiggle_data() {
        let text = "track type=wiggle_0 name=\"α\"\nfixedStep chrom=chr1 start=1 step=1\n1.5\ntracker\t1\n";
        let marks = table_marks(text);
        let headers: Vec<_> = marks
            .iter()
            .filter(|m| m.ink == Ink::Header)
            .map(|m| &text[m.range.clone()])
            .collect();
        assert_eq!(
            headers,
            [
                "track type=wiggle_0 name=\"α\"",
                "fixedStep chrom=chr1 start=1 step=1"
            ]
        );
        // A value that merely starts with the word is data.
        assert!(
            marks
                .iter()
                .any(|m| m.ink == Ink::Column(0) && &text[m.range.clone()] == "tracker")
        );
    }

    #[test]
    fn trees_mark_lengths_names_and_comments_and_nexus_words_only_in_nexus() {
        let of = |text: &str, ink: Ink| -> Vec<String> {
            tree_marks(text)
                .into_iter()
                .filter(|m| m.ink == ink)
                .map(|m| text[m.range].to_string())
                .collect()
        };
        let newick = "(tree:0.1,'B''s α':2e-3,(C,D)90:-1)[a [nested] α]:0;";
        assert_eq!(of(newick, Ink::Number), ["0.1", "2e-3", "-1", "0"]);
        assert_eq!(of(newick, Ink::String), ["'B''s α'"]);
        assert_eq!(of(newick, Ink::Muted), ["[a [nested] α]"]);
        assert!(of(newick, Ink::Keyword).is_empty());
        let nexus = "#NEXUS\nBegin Trees;\n  tree t1 = (A:1,B:2);\nEND;\n";
        assert_eq!(
            of(nexus, Ink::Keyword),
            ["#NEXUS", "Begin", "Trees", "tree", "END"]
        );
        // Unfinished comments and names end with the text.
        for cut in ["(A,B)[open α", "('open α"] {
            assert!(
                tree_marks(cut)
                    .iter()
                    .all(|m| cut.get(m.range.clone()).is_some())
            );
        }
    }

    #[test]
    fn csv_fields_take_their_columns_colour_and_quotes_hold_commas() {
        use super::delimited_spans;
        let spans = delimited_spans("a,b\n\"x,y\",2\n", b',');
        let ranges: Vec<_> = spans.iter().map(|(r, _)| r.clone()).collect();
        assert_eq!(ranges, vec![0..1, 2..3, 4..9, 10..11]);
        assert!(spans[0].1.bold && !spans[2].1.bold);
        assert_eq!(spans[0].1.ink, spans[2].1.ink);
        assert_ne!(spans[0].1.ink, spans[1].1.ink);
    }
}
