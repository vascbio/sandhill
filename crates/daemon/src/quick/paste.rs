//! A table pasted into Explore a Table's grid from Excel, Numbers, Google
//! Sheets or Prism (`docs/design/stats-graphs-plan.md`, section 2, "Typing
//! and pasting", and phase 1's `p1-paste` drawing). The app calls it when
//! something is pasted, so it is pure and quick.
//!
//! The text is split the way Excel writes its clipboard: tabs between
//! cells, a line break between rows, quotes around a cell that holds a
//! tab, a line break or a quote. Each cell is then missing, a number or
//! text. Nothing is turned into a number by guessing: a cell that looks
//! like a number gone wrong ("<0.5", "n.d.", a date Excel made, two
//! numbers in one cell, a comma that reads two ways) stays text, with a
//! reason the app shows beside it.
//!
//! Decimal marks: a dot before the decimals is the usual reading. The
//! paste reads with a comma before the decimals only when it agrees on
//! it: some cell reads only that way (`4,2`, `0,25`, `1.250,5`) and none
//! reads only with a dot (`4.2`, `12,345.6`). A comma that could be a
//! thousands mark (`1,250`) is one only when a cell such as `4.2` or
//! `1,250,000` settles it; otherwise it could be 1250 or 1.25, and the
//! cell is marked.

/// A paste, read.
#[derive(Debug, Clone, PartialEq)]
pub struct Paste {
    /// The rows in the order pasted, each with its cells. Rows keep their
    /// own lengths; Excel's are all the same.
    pub rows: Vec<Vec<Cell>>,
    /// The mark the numbers used before their decimals.
    pub decimals: Decimals,
}

/// One pasted cell.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    /// The cell's text exactly as pasted, spaces included.
    pub text: String,
    pub kind: Kind,
}

/// What a cell holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Blank, or only spaces: a missing value.
    Empty,
    /// A number, as written: `12%` is 12, with `percent` set.
    Number { value: f64, percent: bool },
    /// Text. `reason` says how it looks like a number gone wrong; `None`
    /// for ordinary words, such as a group's or a row's name.
    Text { reason: Option<Reason> },
}

/// The mark a paste's numbers use before their decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decimals {
    /// Nothing says which: whole numbers only, or numbers such as `1,250`
    /// that read two ways (those cells are marked).
    Unsettled,
    /// A dot (`4.2`, or `1.250` when nothing says otherwise). A comma is a
    /// thousands mark where a number such as `4.2` or `1,250,000` settles
    /// it (`12,345.6`); a comma that still reads two ways is marked.
    Point,
    /// A comma (`4,2`), which the whole paste agrees on; dots are
    /// thousands marks (`1.250,5`).
    Comma,
    /// Both: some cells read only with a dot and others only with a
    /// comma. Those with a dot are numbers; those with a comma, or that
    /// read either way, are marked.
    Mixed,
}

/// Why a text cell looks like a number gone wrong, for the app to mark
/// the cell and say what to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// A limit, not a value: `<0.5`, `≤ 2`, `>100`, `≥1e3`.
    Limit { bound: Bound, value: f64 },
    /// No value was measured: `n.d.`, `ND`, `N/A`, `NA`, `-`, `—`,
    /// `Undetermined`, `BLQ`, `LOD` and the like.
    NotDetermined,
    /// A date Excel made from a number: `10-Mar`, `Mar-10`, `3-Oct-26`,
    /// `3/10/2026`, `2026-03-10`, `3月10日`. The day and the month when the
    /// text says them for certain, so the app can say "10 March" and
    /// suggest 10.3.
    Date { day: Option<u8>, month: Option<u8> },
    /// Two numbers or more in one cell: `30.2 / 29.8`, `30.2; 29.8`,
    /// `30.2, 29.8` (when commas are not decimal marks), `30.2 29.8`.
    SeveralNumbers(Vec<f64>),
    /// A number whose mark the paste does not settle: `with_comma` is its
    /// value with a comma before the decimals, `with_point` with a dot,
    /// when it reads that way too. `1,250` with nothing to settle it could
    /// be 1250 or 1.25; `4,2` beside `4.2` reads only as 4.2 with a comma.
    DecimalMark {
        with_comma: f64,
        with_point: Option<f64>,
    },
}

/// The side of a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    /// `<`
    Below,
    /// `≤`, `<=`
    AtMost,
    /// `>`
    Above,
    /// `≥`, `>=`
    AtLeast,
}

impl Cell {
    /// The cell's number, if it is one.
    pub fn number(&self) -> Option<f64> {
        match self.kind {
            Kind::Number { value, .. } => Some(value),
            _ => None,
        }
    }

    /// Why the cell is not a number, if it is text that looks like one.
    pub fn reason(&self) -> Option<&Reason> {
        match &self.kind {
            Kind::Text { reason } => reason.as_ref(),
            _ => None,
        }
    }
}

/// Reads a paste: its rows and cells, each cell classified, and the
/// decimal mark the paste used.
pub fn read(text: &str) -> Paste {
    let rows = split(text);
    let readings: Vec<Vec<Reading>> = rows
        .iter()
        .map(|row| row.iter().map(|cell| reading(cell.trim())).collect())
        .collect();
    let (mut point, mut comma, mut dot) = (false, false, false);
    for reading in readings.iter().flatten() {
        match reading {
            Reading::Point(..) => point = true,
            Reading::Comma(..) => comma = true,
            Reading::Both { dot: true, .. } => dot = true,
            _ => {}
        }
    }
    let convention = match (point, comma) {
        (_, false) => Convention::Point { settled: point },
        (false, true) => Convention::Comma,
        (true, true) => Convention::Mixed,
    };
    let decimals = match convention {
        Convention::Comma => Decimals::Comma,
        Convention::Mixed => Decimals::Mixed,
        Convention::Point { settled } if settled || dot => Decimals::Point,
        Convention::Point { .. } => Decimals::Unsettled,
    };
    let rows = rows
        .into_iter()
        .zip(readings)
        .map(|(row, readings)| {
            row.into_iter()
                .zip(readings)
                .map(|(text, reading)| {
                    let kind = kind(&text, reading, convention);
                    Cell { text, kind }
                })
                .collect()
        })
        .collect();
    Paste { rows, decimals }
}

/// Splits a paste into rows and cells as Excel writes them: tabs between
/// cells; CR LF, LF or a lone CR between rows; a cell that starts with a
/// quote is quoted and may hold tabs, line breaks and doubled quotes. A
/// line break at the end does not start another row. A quote that does
/// not close right before a tab, a line break or the end is read as
/// written, up to the next tab or line break.
pub fn split(text: &str) -> Vec<Vec<String>> {
    let bytes = text.as_bytes();
    let mut rows = Vec::new();
    if text.is_empty() {
        return rows;
    }
    let mut row = Vec::new();
    let mut at = 0;
    loop {
        let (cell, end) = cell_at(text, at);
        row.push(cell);
        match bytes.get(end) {
            None => {
                rows.push(row);
                return rows;
            }
            Some(b'\t') => at = end + 1,
            // A line break: CR LF, LF or a lone CR.
            Some(&first) => {
                rows.push(std::mem::take(&mut row));
                at = end + 1;
                if first == b'\r' && bytes.get(at) == Some(&b'\n') {
                    at += 1;
                }
                if at == bytes.len() {
                    return rows;
                }
            }
        }
    }
}

/// Writes rows as Excel puts them on the clipboard: tabs between cells,
/// CR LF after every row, and a cell holding a tab, a line break or a
/// quote in quotes, its quotes doubled. A row with no cells reads back as
/// one empty cell.
pub fn to_paste(rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                out.push('\t');
            }
            if cell.contains(['\t', '\n', '\r', '"']) {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
        out.push_str("\r\n");
    }
    out
}

/// The cell starting at byte `at`, and the byte where it ends: a tab, a
/// line break or the end of the text.
fn cell_at(text: &str, at: usize) -> (String, usize) {
    let bytes = text.as_bytes();
    if bytes.get(at) == Some(&b'"')
        && let Some(quoted) = quoted_at(text, at)
    {
        return quoted;
    }
    let end = bytes[at..]
        .iter()
        .position(|b| matches!(b, b'\t' | b'\r' | b'\n'))
        .map_or(bytes.len(), |n| at + n);
    (text[at..end].to_string(), end)
}

/// A quoted cell from its opening quote at `at`: its text, with doubled
/// quotes made single, and where it ends. `None` when the quotes do not
/// close right before a tab, a line break or the end.
fn quoted_at(text: &str, at: usize) -> Option<(String, usize)> {
    let bytes = text.as_bytes();
    let mut cell = String::new();
    let mut from = at + 1;
    loop {
        let quote = from + bytes[from..].iter().position(|&b| b == b'"')?;
        cell.push_str(&text[from..quote]);
        match bytes.get(quote + 1) {
            Some(b'"') => {
                cell.push('"');
                from = quote + 2;
            }
            None | Some(b'\t' | b'\r' | b'\n') => return Some((cell, quote + 1)),
            Some(_) => return None,
        }
    }
}

/// How a paste reads its numbers' marks.
#[derive(Debug, Clone, Copy)]
enum Convention {
    /// A comma before the decimals: some cell reads only that way and none
    /// reads only with a dot.
    Comma,
    /// A dot before the decimals. `settled` when some cell reads only that
    /// way, which makes a comma such as `1,250`'s a thousands mark.
    Point { settled: bool },
    /// Some cells read only with a dot and others only with a comma.
    Mixed,
}

/// How one cell's trimmed text reads as a number, with a dot or a comma
/// before its decimals. Each carries the value and whether `%` followed.
#[derive(Debug, Clone, Copy)]
enum Reading {
    /// Not a number either way.
    None,
    /// The same either way: no mark at all (`42`, `-3`, `2e5`).
    Plain(f64, bool),
    /// Only with a dot before the decimals (`4.2`, `12,345.6`, `1,250,000`).
    Point(f64, bool),
    /// Only with a comma before the decimals (`4,2`, `1.250,5`, `1.250.000`).
    Comma(f64, bool),
    /// Both ways, to different numbers: `1,250` or, with `dot`, `1.250`.
    Both {
        point: f64,
        comma: f64,
        percent: bool,
        dot: bool,
    },
}

fn reading(text: &str) -> Reading {
    match (number(text, Mark::Point), number(text, Mark::Comma)) {
        (None, None) => Reading::None,
        (Some((value, percent)), None) => Reading::Point(value, percent),
        (None, Some((value, percent))) => Reading::Comma(value, percent),
        (Some((point, percent)), Some((comma, _))) if point == comma => {
            Reading::Plain(point, percent)
        }
        (Some((point, percent)), Some((comma, _))) => Reading::Both {
            point,
            comma,
            percent,
            dot: text.contains('.'),
        },
    }
}

fn kind(text: &str, reading: Reading, convention: Convention) -> Kind {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Kind::Empty;
    }
    let as_number = |value, percent| Kind::Number { value, percent };
    let marked = |with_comma, with_point| Kind::Text {
        reason: Some(Reason::DecimalMark {
            with_comma,
            with_point,
        }),
    };
    match (reading, convention) {
        // A paste reads with a decimal comma only when no cell reads only
        // with a dot, so a cell that does is always a number.
        (Reading::Plain(value, percent) | Reading::Point(value, percent), _) => {
            as_number(value, percent)
        }
        (Reading::Comma(value, percent), Convention::Comma) => as_number(value, percent),
        (Reading::Comma(value, _), _) => marked(value, None),
        (Reading::Both { comma, percent, .. }, Convention::Comma) => as_number(comma, percent),
        // A dot is a decimal point unless the paste agrees on commas.
        (
            Reading::Both {
                point,
                percent,
                dot: true,
                ..
            },
            Convention::Point { .. },
        ) => as_number(point, percent),
        (Reading::Both { point, percent, .. }, Convention::Point { settled: true }) => {
            as_number(point, percent)
        }
        (Reading::Both { point, comma, .. }, _) => marked(comma, Some(point)),
        (Reading::None, _) => Kind::Text {
            reason: reason(trimmed, convention),
        },
    }
}

/// Why a trimmed text that is not a number looks like one gone wrong.
fn reason(text: &str, convention: Convention) -> Option<Reason> {
    if not_determined(text) {
        return Some(Reason::NotDetermined);
    }
    if let Some((bound, rest)) = limit_sign(text)
        && let Some(value) = part(rest.trim(), convention)
    {
        return Some(Reason::Limit { bound, value });
    }
    if let Some((day, month)) = excel_date(text) {
        return Some(Reason::Date { day, month });
    }
    several(text, convention).map(Reason::SeveralNumbers)
}

/// A number inside a cell (after `<`, or one of two), read with the mark
/// it can only have, else with the paste's.
fn part(text: &str, convention: Convention) -> Option<f64> {
    match reading(text) {
        Reading::None => None,
        Reading::Plain(value, _) | Reading::Point(value, _) | Reading::Comma(value, _) => {
            Some(value)
        }
        Reading::Both {
            point, comma, dot, ..
        } => match convention {
            Convention::Comma => Some(comma),
            Convention::Point { settled } if settled || dot => Some(point),
            _ => None,
        },
    }
}

/// Words for "no value", lower case and without spaces.
const NOT_DETERMINED: &[&str] = &[
    "n.d.",
    "n.d",
    "nd",
    "n/d",
    "n.a.",
    "n.a",
    "na",
    "n/a",
    "#n/a",
    "nan",
    "-",
    "--",
    "—",
    "–",
    "−",
    "?",
    "undetermined",
    "undet",
    "undet.",
    "notdetected",
    "notdetermined",
    "nodata",
    "blq",
    "bql",
    "bloq",
    "bdl",
    "lod",
    "<lod",
    "loq",
    "<loq",
    "lloq",
    "<lloq",
    "belowlod",
    "n.q.",
    "nq",
];

fn not_determined(text: &str) -> bool {
    let words: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    NOT_DETERMINED.contains(&words.as_str())
}

/// The limit's sign at the start of a text, and what follows it. Two-
/// character signs come before their first character.
fn limit_sign(text: &str) -> Option<(Bound, &str)> {
    const SIGNS: &[(&str, Bound)] = &[
        ("<=", Bound::AtMost),
        ("=<", Bound::AtMost),
        (">=", Bound::AtLeast),
        ("=>", Bound::AtLeast),
        ("≤", Bound::AtMost),
        ("≦", Bound::AtMost),
        ("≥", Bound::AtLeast),
        ("≧", Bound::AtLeast),
        ("<", Bound::Below),
        ("＜", Bound::Below),
        (">", Bound::Above),
        ("＞", Bound::Above),
    ];
    SIGNS
        .iter()
        .find_map(|(sign, bound)| text.strip_prefix(sign).map(|rest| (*bound, rest)))
}

/// Month names as Excel shows them in a date, in English and the other
/// languages a lab's Excel may use: lower case, without a final dot.
const MONTHS: &[(&str, u8)] = &[
    ("jan", 1),
    ("january", 1),
    ("ene", 1),
    ("enero", 1),
    ("janv", 1),
    ("janvier", 1),
    ("januar", 1),
    ("jän", 1),
    ("feb", 2),
    ("february", 2),
    ("febrero", 2),
    ("févr", 2),
    ("fevr", 2),
    ("février", 2),
    ("februar", 2),
    ("mar", 3),
    ("march", 3),
    ("marzo", 3),
    ("mrz", 3),
    ("mär", 3),
    ("märz", 3),
    ("mars", 3),
    ("apr", 4),
    ("april", 4),
    ("abr", 4),
    ("abril", 4),
    ("avr", 4),
    ("avril", 4),
    ("may", 5),
    ("mayo", 5),
    ("mai", 5),
    ("jun", 6),
    ("june", 6),
    ("junio", 6),
    ("juin", 6),
    ("juni", 6),
    ("jul", 7),
    ("july", 7),
    ("julio", 7),
    ("juil", 7),
    ("juillet", 7),
    ("juli", 7),
    ("aug", 8),
    ("august", 8),
    ("ago", 8),
    ("agosto", 8),
    ("août", 8),
    ("aout", 8),
    ("sep", 9),
    ("sept", 9),
    ("september", 9),
    ("septiembre", 9),
    ("septembre", 9),
    ("oct", 10),
    ("october", 10),
    ("octubre", 10),
    ("octobre", 10),
    ("okt", 10),
    ("oktober", 10),
    ("nov", 11),
    ("november", 11),
    ("noviembre", 11),
    ("novembre", 11),
    ("dec", 12),
    ("december", 12),
    ("dic", 12),
    ("diciembre", 12),
    ("déc", 12),
    ("décembre", 12),
    ("dez", 12),
    ("dezember", 12),
];

fn month(text: &str) -> Option<u8> {
    let name = text.strip_suffix('.').unwrap_or(text).to_lowercase();
    MONTHS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, month)| *month)
}

/// One or two digits from 1 to `most`.
fn small(text: &str, most: u8) -> Option<u8> {
    if text.is_empty() || text.len() > 2 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u8 = text.parse().ok()?;
    (1..=most).contains(&value).then_some(value)
}

fn year(text: &str) -> bool {
    matches!(text.len(), 2 | 4) && text.bytes().all(|b| b.is_ascii_digit())
}

/// A date as Excel shows one it made: the day and the month when the
/// text says them for certain.
fn excel_date(text: &str) -> Option<(Option<u8>, Option<u8>)> {
    chinese_date(text)
        .or_else(|| named_month_date(text))
        .or_else(|| numeric_date(text))
}

/// `3月10日`, `2026年3月10日`, `2026年3月`.
fn chinese_date(text: &str) -> Option<(Option<u8>, Option<u8>)> {
    let (year_part, rest) = match text.split_once('年') {
        Some((y, rest)) => (Some(y), rest),
        None => (None, text),
    };
    if year_part.is_some_and(|y| !year(y)) {
        return None;
    }
    let (m, d) = rest.split_once('月')?;
    let month = small(m, 12)?;
    let d = d.strip_suffix('日').unwrap_or(d);
    if d.is_empty() {
        return year_part.map(|_| (None, Some(month)));
    }
    Some((Some(small(d, 31)?), Some(month)))
}

/// `10-Mar`, `10-Mar-26`, `Mar-10` (Excel's month and year), `Mar 10 2026`.
fn named_month_date(text: &str) -> Option<(Option<u8>, Option<u8>)> {
    let parts: Vec<&str> = text
        .split(['-', ' ', '/'])
        .filter(|p| !p.is_empty())
        .collect();
    match parts.as_slice() {
        [a, b] => match (month(a), month(b)) {
            (None, Some(month)) => Some((Some(small(a, 31)?), Some(month))),
            // Excel's month and year (`mmm-yy`), or a month and its day.
            (Some(month), None) => {
                (small(b, 31).is_some() || year(b)).then_some((None, Some(month)))
            }
            _ => None,
        },
        [a, b, y] if year(y) => {
            let (day, month) = match (month(a), month(b)) {
                (None, Some(month)) => (a, month),
                (Some(month), None) => (b, month),
                _ => return None,
            };
            Some((Some(small(day, 31)?), Some(month)))
        }
        _ => None,
    }
}

/// `2026-03-10`, `2026/3/10`, `10.03.2026` (day first), `3/10/2026` and
/// `10-03-26` (day or month first: certain only when one is above 12).
fn numeric_date(text: &str) -> Option<(Option<u8>, Option<u8>)> {
    for sep in ['-', '/', '.'] {
        let parts: Vec<&str> = text.split(sep).collect();
        let [a, b, c] = parts.as_slice() else {
            continue;
        };
        if [a, b, c]
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        if a.len() == 4 {
            if let (Some(month), Some(day)) = (small(b, 12), small(c, 31)) {
                return Some((Some(day), Some(month)));
            }
            continue;
        }
        if !year(c) {
            continue;
        }
        let (Some(first), Some(second)) = (small(a, 31), small(b, 31)) else {
            continue;
        };
        if sep == '.' {
            if second <= 12 {
                return Some((Some(first), Some(second)));
            }
        } else if first > 12 && second <= 12 {
            return Some((Some(first), Some(second)));
        } else if second > 12 && first <= 12 {
            return Some((Some(second), Some(first)));
        } else if first <= 12 && second <= 12 {
            return Some((None, None));
        }
    }
    None
}

/// Two numbers or more in one cell, split at `/`, `;`, a comma before a
/// space, a comma when commas are not decimal marks, or spaces.
fn several(text: &str, convention: Convention) -> Option<Vec<f64>> {
    let parts: Vec<&str> = if text.contains(['/', '／']) {
        text.split(['/', '／']).collect()
    } else if text.contains([';', '；']) {
        text.split([';', '；']).collect()
    } else if let Some(parts) = split_at_comma_and_space(text) {
        parts
    } else if text.contains(',') && !matches!(convention, Convention::Comma) {
        text.split(',').collect()
    } else {
        text.split_whitespace().collect()
    };
    if parts.len() < 2 {
        return None;
    }
    parts.iter().map(|p| part(p.trim(), convention)).collect()
}

/// The text split at each comma followed by a space, if there is one.
fn split_at_comma_and_space(text: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if c == ',' && text[at + 1..].starts_with(char::is_whitespace) {
            parts.push(&text[start..at]);
            start = at + 1;
        }
    }
    if parts.is_empty() {
        return None;
    }
    parts.push(&text[start..]);
    Some(parts)
}

/// The mark before the decimals; the other is the thousands mark.
#[derive(Debug, Clone, Copy)]
enum Mark {
    Point,
    Comma,
}

/// A trimmed text as a number written with `mark` before its decimals:
/// an optional sign (`-`, `+`, `−`), digits with thousands marks between
/// groups of three, the decimals, an exponent (`1.5E-3`) and a `%`. The
/// value and whether `%` followed.
fn number(text: &str, mark: Mark) -> Option<(f64, bool)> {
    let (text, percent) = match text.strip_suffix('%') {
        Some(rest) => (rest.trim_end(), true),
        None => (text, false),
    };
    let (negative, text) = if let Some(rest) = text.strip_prefix(['-', '−']) {
        (true, rest)
    } else {
        (false, text.strip_prefix('+').unwrap_or(text))
    };
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(at) => (&text[..at], Some(exponent_digits(&text[at + 1..])?)),
        None => (text, None),
    };
    let (decimal, group) = match mark {
        Mark::Point => ('.', ','),
        Mark::Comma => (',', '.'),
    };
    let (whole, fraction) = match mantissa.split_once(decimal) {
        Some((whole, fraction)) => {
            if !digits(fraction) {
                return None;
            }
            (whole, fraction)
        }
        None => (mantissa, ""),
    };
    let whole = if whole.contains(group) {
        if exponent.is_some() {
            return None;
        }
        let mut groups = whole.split(group);
        let first = groups.next()?;
        if !digits(first) || first.len() > 3 || first.starts_with('0') {
            return None;
        }
        let mut joined = first.to_string();
        for g in groups {
            if g.len() != 3 || !digits(g) {
                return None;
            }
            joined.push_str(g);
        }
        joined
    } else {
        if !whole.is_empty() && !digits(whole) {
            return None;
        }
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        whole.to_string()
    };
    let written = format!(
        "{}{}.{}e{}",
        if negative { "-" } else { "" },
        if whole.is_empty() { "0" } else { &whole },
        if fraction.is_empty() { "0" } else { fraction },
        exponent.as_deref().unwrap_or("0"),
    );
    let value: f64 = written.parse().ok()?;
    value.is_finite().then_some((value, percent))
}

/// An exponent's digits after `e`, with its sign, as Rust reads them.
fn exponent_digits(text: &str) -> Option<String> {
    let (negative, text) = match text.strip_prefix(['-', '−']) {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    digits(text).then(|| format!("{}{text}", if negative { "-" } else { "" }))
}

/// One ASCII digit or more, and nothing else.
fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn cells(text: &str) -> Vec<Cell> {
        read(text).rows.into_iter().flatten().collect()
    }

    fn one(text: &str) -> Cell {
        let mut cells = cells(text);
        assert_eq!(cells.len(), 1, "{text:?}");
        cells.remove(0)
    }

    fn number_of(text: &str) -> Kind {
        one(text).kind
    }

    fn num(value: f64) -> Kind {
        Kind::Number {
            value,
            percent: false,
        }
    }

    fn text(reason: Option<Reason>) -> Kind {
        Kind::Text { reason }
    }

    #[test]
    fn rows_end_at_cr_lf_lf_or_a_lone_cr_and_cells_at_tabs() {
        assert_eq!(split("a\tb\r\nc\td"), [vec!["a", "b"], vec!["c", "d"]]);
        assert_eq!(split("a\nb\rc\r\nd"), [["a"], ["b"], ["c"], ["d"]]);
        // CR then CR LF: two line breaks, so two rows.
        assert_eq!(split("a\r\r\n"), [vec!["a"], vec![""]]);
        assert_eq!(split("a\t\tb\t"), [vec!["a", "", "b", ""]]);
    }

    #[test]
    fn a_line_break_at_the_end_does_not_make_another_row() {
        assert_eq!(split("a\tb\r\n"), [vec!["a", "b"]]);
        assert_eq!(split("a\n"), [vec!["a"]]);
        assert_eq!(split("a\r"), [vec!["a"]]);
        assert_eq!(split("a\r\n\r\n"), [vec!["a"], vec![""]]);
        assert!(split("").is_empty());
        assert_eq!(split("\r\n"), [vec![""]]);
    }

    #[test]
    fn a_quoted_cell_holds_tabs_line_breaks_and_doubled_quotes() {
        let rows = split("\"Exp 1\nday 2\"\t\"a\tb\"\t\"say \"\"n.d.\"\"\"\r\n\"x\ry\"\t2");
        assert_eq!(
            rows,
            [
                vec!["Exp 1\nday 2", "a\tb", "say \"n.d.\""],
                vec!["x\ry", "2"]
            ]
        );
        assert_eq!(split("\"\""), [vec![""]]);
    }

    #[test]
    fn a_quote_that_does_not_close_is_read_as_written() {
        // Unclosed: the rest of the paste is not swallowed.
        assert_eq!(
            split("\"Vehicle\t4.2\r\nExp 2\t3.9"),
            [vec!["\"Vehicle", "4.2"], vec!["Exp 2", "3.9"]]
        );
        // Closed, but followed by more text in the same cell.
        assert_eq!(
            split("\"R1881\" high\t27.0\n5\"\t1"),
            [vec!["\"R1881\" high", "27.0"], vec!["5\"", "1"]]
        );
        // A quote inside a cell that does not start with one is text.
        assert_eq!(split("a\"b\tc"), [vec!["a\"b", "c"]]);
    }

    #[test]
    fn cells_are_written_back_as_excel_writes_them() {
        let rows = vec![
            vec!["Vehicle".to_string(), "a\tb".into(), "".into()],
            vec!["say \"hi\"".into(), "x\ny".into(), " 3.1 ".into()],
        ];
        assert_eq!(
            to_paste(&rows),
            "Vehicle\t\"a\tb\"\t\r\n\"say \"\"hi\"\"\"\t\"x\ny\"\t 3.1 \r\n"
        );
        assert_eq!(split(&to_paste(&rows)), rows);
        assert_eq!(to_paste(&[]), "");
    }

    #[test]
    fn blanks_are_missing_and_each_cell_keeps_its_text() {
        let cells = cells("\t   \t 4.2 \tVehicle ");
        assert_eq!(cells[0].kind, Kind::Empty);
        assert_eq!(cells[1].kind, Kind::Empty);
        assert_eq!(cells[1].text, "   ");
        assert_eq!(cells[2].kind, num(4.2));
        assert_eq!(cells[2].text, " 4.2 ");
        assert_eq!(cells[3].kind, text(None));
        assert_eq!(cells[3].text, "Vehicle ");
    }

    #[test]
    fn signs_percents_and_scientific_notation() {
        assert_eq!(number_of("−3.5"), num(-3.5));
        assert_eq!(number_of("-3.5"), num(-3.5));
        assert_eq!(number_of("+2"), num(2.0));
        assert_eq!(number_of("1.5E-3"), num(1.5e-3));
        assert_eq!(number_of("2e5"), num(2e5));
        assert_eq!(number_of("1.5e−3"), num(1.5e-3));
        assert_eq!(number_of(".5"), num(0.5));
        assert_eq!(
            number_of("12%"),
            Kind::Number {
                value: 12.0,
                percent: true
            }
        );
        assert_eq!(
            number_of("12,5 %"),
            Kind::Number {
                value: 12.5,
                percent: true
            }
        );
        for word in ["1.", "e5", "1e", "--5", "- 5", "1e999", "%", "(3.5)", "$5"] {
            assert_eq!(one(word).number(), None, "{word}");
        }
    }

    #[test]
    fn commas_are_thousands_marks_where_they_fit_beside_dot_decimals() {
        let paste = read("12,345.6\t1,250,000\t1,250\t4.2\t1.250");
        let values: Vec<_> = paste.rows[0].iter().map(Cell::number).collect();
        assert_eq!(
            values,
            [
                Some(12345.6),
                Some(1_250_000.0),
                Some(1250.0),
                Some(4.2),
                Some(1.25)
            ]
        );
        assert_eq!(paste.decimals, Decimals::Point);
        // `1,250,000` alone says commas are thousands marks.
        assert_eq!(read("1,250,000\t1,250").rows[0][1].number(), Some(1250.0));
    }

    #[test]
    fn a_comma_that_nothing_settles_could_be_1250_or_1_25() {
        let paste = read("1,250\t3\tExp 1");
        assert_eq!(
            paste.rows[0][0].kind,
            text(Some(Reason::DecimalMark {
                with_comma: 1.25,
                with_point: Some(1250.0)
            }))
        );
        assert_eq!(paste.rows[0][1].kind, num(3.0));
        assert_eq!(paste.decimals, Decimals::Unsettled);
    }

    #[test]
    fn decimal_commas_when_the_whole_paste_agrees_on_them() {
        let paste = read("4,2\t1.250,5\t0,25\t12,3456\t1.250\t1,250\t1.250.000\t7");
        let values: Vec<_> = paste.rows[0].iter().map(Cell::number).collect();
        assert_eq!(
            values,
            [
                Some(4.2),
                Some(1250.5),
                Some(0.25),
                Some(12.3456),
                Some(1250.0),
                Some(1.25),
                Some(1_250_000.0),
                Some(7.0)
            ]
        );
        assert_eq!(paste.decimals, Decimals::Comma);
    }

    #[test]
    fn a_decimal_comma_beside_dot_decimals_is_marked() {
        let paste = read("4,2\t4.2\t1,250\t1.250");
        let row = &paste.rows[0];
        assert_eq!(
            row[0].kind,
            text(Some(Reason::DecimalMark {
                with_comma: 4.2,
                with_point: None
            }))
        );
        assert_eq!(row[1].kind, num(4.2));
        assert_eq!(
            row[2].kind,
            text(Some(Reason::DecimalMark {
                with_comma: 1.25,
                with_point: Some(1250.0)
            }))
        );
        assert_eq!(
            row[3].kind,
            text(Some(Reason::DecimalMark {
                with_comma: 1250.0,
                with_point: Some(1.25)
            }))
        );
        assert_eq!(paste.decimals, Decimals::Mixed);
    }

    #[test]
    fn three_decimals_after_a_dot_are_decimals_unless_the_paste_uses_commas() {
        let paste = read("1.250\t24.125");
        assert_eq!(paste.rows[0][0].number(), Some(1.25));
        assert_eq!(paste.rows[0][1].number(), Some(24.125));
        assert_eq!(paste.decimals, Decimals::Point);
        assert_eq!(read("1.250\t4,2").rows[0][0].number(), Some(1250.0));
        // Whole numbers settle nothing.
        assert_eq!(read("3\t-17\t2e5").decimals, Decimals::Unsettled);
    }

    #[test]
    fn limits_are_not_values() {
        let limit = |bound, value| text(Some(Reason::Limit { bound, value }));
        assert_eq!(number_of("<0.5"), limit(Bound::Below, 0.5));
        assert_eq!(number_of(">100"), limit(Bound::Above, 100.0));
        assert_eq!(number_of("≤ 2"), limit(Bound::AtMost, 2.0));
        assert_eq!(number_of("≥1e3"), limit(Bound::AtLeast, 1000.0));
        assert_eq!(number_of("<=5%"), limit(Bound::AtMost, 5.0));
        assert_eq!(number_of(">= 7"), limit(Bound::AtLeast, 7.0));
        assert_eq!(number_of("＜0.1"), limit(Bound::Below, 0.1));
        // With decimal commas, the limit reads with them too.
        assert_eq!(read("<0,5\t4,2").rows[0][0].kind, limit(Bound::Below, 0.5));
        assert_eq!(number_of("<LOD"), text(Some(Reason::NotDetermined)));
        assert_eq!(number_of("<"), text(None));
    }

    #[test]
    fn words_for_no_value_are_not_determined() {
        for word in [
            "n.d.",
            "ND",
            "N/A",
            "NA",
            "n/a",
            "-",
            "—",
            "undetermined",
            "Undetermined",
            "BLQ",
            "LOD",
            "#N/A",
            "n. d.",
            "Not detected",
        ] {
            assert_eq!(number_of(word), text(Some(Reason::NotDetermined)), "{word}");
        }
    }

    #[test]
    fn dates_excel_made_from_numbers() {
        let date = |day, month| text(Some(Reason::Date { day, month }));
        assert_eq!(number_of("10-Mar"), date(Some(10), Some(3)));
        assert_eq!(number_of("Mar-10"), date(None, Some(3)));
        assert_eq!(number_of("3-Oct-26"), date(Some(3), Some(10)));
        assert_eq!(number_of("10-mar-2026"), date(Some(10), Some(3)));
        assert_eq!(number_of("3/10/2026"), date(None, None));
        assert_eq!(number_of("13/3/2026"), date(Some(13), Some(3)));
        assert_eq!(number_of("3/13/26"), date(Some(13), Some(3)));
        assert_eq!(number_of("2026-03-10"), date(Some(10), Some(3)));
        assert_eq!(number_of("2026/3/10"), date(Some(10), Some(3)));
        assert_eq!(number_of("10.03.2026"), date(Some(10), Some(3)));
        assert_eq!(number_of("3月10日"), date(Some(10), Some(3)));
        assert_eq!(number_of("2026年3月10日"), date(Some(10), Some(3)));
        assert_eq!(number_of("1-Sep"), date(Some(1), Some(9)));
        // Not dates: a month with too large a day, or no number at all.
        assert_eq!(number_of("Mar-456"), text(None));
        assert_eq!(number_of("March"), text(None));
        assert_eq!(number_of("12.34.56"), text(None));
    }

    #[test]
    fn two_numbers_in_one_cell() {
        let two = |a, b| text(Some(Reason::SeveralNumbers(vec![a, b])));
        assert_eq!(number_of("30.2 / 29.8"), two(30.2, 29.8));
        assert_eq!(number_of("30.2; 29.8"), two(30.2, 29.8));
        assert_eq!(number_of("30.2, 29.8"), two(30.2, 29.8));
        assert_eq!(number_of("30.2,29.8"), two(30.2, 29.8));
        assert_eq!(number_of("30.2 29.8"), two(30.2, 29.8));
        assert_eq!(number_of("\"30.2\n29.8\""), two(30.2, 29.8));
        assert_eq!(
            number_of("30.2 / 29.8 / 31"),
            text(Some(Reason::SeveralNumbers(vec![30.2, 29.8, 31.0])))
        );
        // With decimal commas, a comma alone is a decimal mark.
        let paste = read("30,2; 29,8\t30,2, 29,8\t4,2");
        assert_eq!(paste.rows[0][0].kind, two(30.2, 29.8));
        assert_eq!(paste.rows[0][1].kind, two(30.2, 29.8));
    }

    #[test]
    fn names_are_text_with_no_reason() {
        for name in [
            "Vehicle",
            "R1881",
            "R1881 + Enza",
            "Exp 1",
            "24 h",
            "10 nM",
            "TP53",
            "March",
        ] {
            assert_eq!(number_of(name), text(None), "{name}");
        }
    }

    /// The `p1-paste` drawing: PSA by group from five experiments, with a
    /// name over each column and before each row, and four cells the
    /// reader will not guess.
    #[test]
    fn the_drawings_paste_has_eleven_numbers_and_four_marked_cells() {
        let paste = read(concat!(
            "\tVehicle\tR1881\tR1881 + Enza\r\n",
            "Exp 1\t3.4\t27.9\t9.8\r\n",
            "Exp 2\t<0.5\t24.6\t8.1\r\n",
            "Exp 3\t3.9\t31.2\tn.d.\r\n",
            "Exp 4\t2.6\t23.4\t10-Mar\r\n",
            "Exp 5\t3.3\t30.2 / 29.8\t9.9\r\n",
        ));
        assert_eq!(paste.decimals, Decimals::Point);
        assert_eq!(paste.rows.len(), 6);
        assert!(paste.rows.iter().all(|row| row.len() == 4));
        assert_eq!(paste.rows[0][0].kind, Kind::Empty);
        for name in paste.rows[0][1..]
            .iter()
            .chain(paste.rows[1..].iter().map(|row| &row[0]))
        {
            assert_eq!(name.kind, text(None), "{}", name.text);
        }
        let data: Vec<&Cell> = paste.rows[1..].iter().flat_map(|row| &row[1..]).collect();
        assert_eq!(data.len(), 15);
        assert_eq!(data.iter().filter(|c| c.number().is_some()).count(), 11);
        assert_eq!(
            paste.rows[2][1].reason(),
            Some(&Reason::Limit {
                bound: Bound::Below,
                value: 0.5
            })
        );
        assert_eq!(paste.rows[3][3].reason(), Some(&Reason::NotDetermined));
        assert_eq!(
            paste.rows[4][3].reason(),
            Some(&Reason::Date {
                day: Some(10),
                month: Some(3)
            })
        );
        assert_eq!(
            paste.rows[5][2].reason(),
            Some(&Reason::SeveralNumbers(vec![30.2, 29.8]))
        );
    }

    /// A number printed with a dot before its decimals, or with a comma.
    fn printed(x: f64, decimals: Option<usize>, scientific: bool) -> String {
        match (decimals, scientific) {
            (_, true) => format!("{x:e}"),
            (Some(n), false) => format!("{x:.n$}"),
            (None, false) => format!("{x}"),
        }
    }

    /// The same number with thousands marks between groups of three.
    fn grouped(dotted: &str, decimal: char, group: char) -> String {
        let (sign, rest) = match dotted.strip_prefix('-') {
            Some(rest) => ("-", rest),
            None => ("", dotted),
        };
        let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
        let mut marked = String::new();
        for (i, d) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                marked.push(group);
            }
            marked.push(d);
        }
        if fraction.is_empty() {
            format!("{sign}{marked}")
        } else {
            format!("{sign}{marked}{decimal}{fraction}")
        }
    }

    fn finite() -> impl Strategy<Value = f64> {
        prop_oneof![
            any::<f64>().prop_filter("a finite number", |x| x.is_finite()),
            -1e6..1e6f64,
            -10.0..10.0f64,
        ]
    }

    /// One thing that is not a number, and whether it is a comma that
    /// reads two ways (a number once the paste settles its mark). Every
    /// kind but words also says which reason it must get.
    fn not_a_number() -> impl Strategy<Value = (String, Option<&'static str>)> {
        let small = (0u32..1000, 0u32..10).prop_map(|(a, b)| format!("{a}.{b}"));
        let words = "[A-Za-z][A-Za-z0-9 +]{0,12}".prop_map(|w| (w, None::<&'static str>));
        let not_determined = prop::sample::select(vec![
            "n.d.",
            "ND",
            "N/A",
            "NA",
            "n/a",
            "-",
            "—",
            "Undetermined",
            "BLQ",
            "LOD",
            "nd",
        ])
        .prop_map(|w| (w.to_string(), Some("not determined")));
        let limits = (
            prop::sample::select(vec!["<", ">", "≤", "≥", "<=", ">=", "< ", "> "]),
            small.clone(),
        )
            .prop_map(|(sign, value)| (format!("{sign}{value}"), Some("limit")));
        let months = vec!["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Oct", "Dec"];
        let dates = prop_oneof![
            (1u8..=28, prop::sample::select(months.clone())).prop_map(|(d, m)| format!("{d}-{m}")),
            (prop::sample::select(months.clone()), 0u8..100)
                .prop_map(|(m, y)| format!("{m}-{y:02}")),
            (1u8..=28, prop::sample::select(months), 0u8..100)
                .prop_map(|(d, m, y)| format!("{d}-{m}-{y:02}")),
            (1u8..=12, 1u8..=28, 1990u16..2100).prop_map(|(m, d, y)| format!("{m}/{d}/{y}")),
            (1990u16..2100, 1u8..=12, 1u8..=28).prop_map(|(y, m, d)| format!("{y}-{m:02}-{d:02}")),
            (1u8..=28, 1u8..=12, 1990u16..2100).prop_map(|(d, m, y)| format!("{d}.{m}.{y}")),
            (1u8..=12, 1u8..=28).prop_map(|(m, d)| format!("{m}月{d}日")),
        ]
        .prop_map(|d| (d, Some("date")));
        let two = (
            small.clone(),
            prop::sample::select(vec![" / ", "/", "; ", ";", ", ", " ", "  "]),
            small,
        )
            .prop_map(|(a, sep, b)| (format!("{a}{sep}{b}"), Some("several numbers")));
        let ambiguous = "-?[1-9][0-9]{0,2},[0-9]{3}%?".prop_map(|t| (t, Some("comma")));
        prop_oneof![words, not_determined, limits, dates, two, ambiguous]
    }

    fn reason_name(reason: Option<&Reason>) -> Option<&'static str> {
        Some(match reason? {
            Reason::Limit { .. } => "limit",
            Reason::NotDetermined => "not determined",
            Reason::Date { .. } => "date",
            Reason::SeveralNumbers(_) => "several numbers",
            Reason::DecimalMark { .. } => "comma",
        })
    }

    proptest! {
        /// Any table of cells written as Excel writes its clipboard reads
        /// back to the same cells, in the same shape.
        #[test]
        fn a_table_written_as_excel_writes_it_reads_back_the_same(
            rows in prop::collection::vec(
                prop::collection::vec(
                    "(Vehicle|TP53|4,2|−3.5| |\t|\n|\r|\r\n|\"|\"\"|é|中|😀){0,6}",
                    1..6,
                ),
                0..6,
            ),
        ) {
            let text = to_paste(&rows);
            prop_assert_eq!(&split(&text), &rows);
            let texts: Vec<Vec<String>> = read(&text)
                .rows
                .into_iter()
                .map(|row| row.into_iter().map(|cell| cell.text).collect())
                .collect();
            prop_assert_eq!(texts, rows);
        }

        /// Nothing that is not a number becomes one: words, "n.d." and its
        /// kin, limits, dates, two numbers in a cell, and a comma that
        /// reads two ways with nothing to settle it. Beside numbers with a
        /// dot or a comma before their decimals they stay text too (all but
        /// the two-way comma, which those numbers settle), and each kind
        /// but words gets its reason.
        #[test]
        fn nothing_that_is_not_a_number_becomes_one(
            cells in prop::collection::vec(not_a_number(), 1..12),
            beside in prop::sample::select(vec![None, Some("4.2"), Some("4,2")]),
        ) {
            let cells: Vec<_> = match beside {
                None => cells,
                Some(_) => cells.into_iter().filter(|(_, kind)| *kind != Some("comma")).collect(),
            };
            let mut row: Vec<String> = cells.iter().map(|(text, _)| text.clone()).collect();
            row.extend(beside.map(str::to_string));
            let paste = read(&to_paste(&[row]));
            for ((text, kind), cell) in cells.iter().zip(&paste.rows[0]) {
                prop_assert_eq!(cell.number(), None, "{:?} read as a number", text);
                if kind.is_some() {
                    prop_assert_eq!(reason_name(cell.reason()), *kind, "{:?}: {:?}", text, cell);
                }
            }
        }

        /// Numbers printed with a dot before their decimals (Rust's
        /// shortest form, a fixed number of decimals, or scientific) read
        /// back to the same value, with nothing else in the paste to
        /// settle the mark.
        #[test]
        fn numbers_with_dot_decimals_read_back_to_the_same_value(
            numbers in prop::collection::vec(
                (finite(), prop::option::of(0usize..6), prop::bool::weighted(0.1)),
                1..10,
            ),
        ) {
            let row: Vec<String> = numbers.iter().map(|&(x, n, e)| printed(x, n, e)).collect();
            let paste = read(&to_paste(std::slice::from_ref(&row)));
            for (text, cell) in row.iter().zip(&paste.rows[0]) {
                let expected: f64 = text.parse().unwrap();
                prop_assert_eq!(cell.number(), Some(expected), "{}", text);
            }
            prop_assert_ne!(paste.decimals, Decimals::Comma);
            prop_assert_ne!(paste.decimals, Decimals::Mixed);
        }

        /// The same numbers with thousands marks (`12,345.6`) read back
        /// when one number settles the dot as the decimal mark.
        #[test]
        fn numbers_with_thousands_marks_and_dot_decimals_read_back(
            numbers in prop::collection::vec((finite(), prop::option::of(0usize..6)), 1..10),
        ) {
            let dotted: Vec<String> = numbers.iter().map(|&(x, n)| printed(x, n, false)).collect();
            let mut row: Vec<String> = dotted.iter().map(|t| grouped(t, '.', ',')).collect();
            row.push("0.25".into());
            let paste = read(&to_paste(&[row.clone()]));
            for ((dotted, text), cell) in dotted.iter().zip(&row).zip(&paste.rows[0]) {
                let expected: f64 = dotted.parse().unwrap();
                prop_assert_eq!(cell.number(), Some(expected), "{}", text);
            }
            prop_assert_eq!(paste.decimals, Decimals::Point);
        }

        /// Numbers printed with a comma before their decimals, with or
        /// without dots between thousands, read back to the same value
        /// when the paste agrees on decimal commas (here `0,25` settles
        /// it, as it would in a German or Spanish lab's sheet).
        #[test]
        fn numbers_with_comma_decimals_read_back_to_the_same_value(
            numbers in prop::collection::vec(
                (finite(), prop::option::of(0usize..6), prop::bool::weighted(0.1), any::<bool>()),
                1..10,
            ),
        ) {
            let dotted: Vec<String> = numbers.iter().map(|&(x, n, e, _)| printed(x, n, e)).collect();
            let mut row: Vec<String> = dotted
                .iter()
                .zip(&numbers)
                .map(|(t, &(_, _, e, thousands))| {
                    if thousands && !e { grouped(t, ',', '.') } else { t.replace('.', ",") }
                })
                .collect();
            row.push("0,25".into());
            let paste = read(&to_paste(&[row.clone()]));
            for ((dotted, text), cell) in dotted.iter().zip(&row).zip(&paste.rows[0]) {
                let expected: f64 = dotted.parse().unwrap();
                prop_assert_eq!(cell.number(), Some(expected), "{}", text);
            }
            prop_assert_eq!(paste.decimals, Decimals::Comma);
        }
    }
}
