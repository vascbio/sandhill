//! What a cell means: a Cq or none, an amount, a well's name, what a well
//! holds. Shared by every reader, so one rule holds everywhere.

use sandhill_proto::QpcrRole;

use super::text::Cell;

/// How files write "no Cq" (section 10): never read as a number.
pub(crate) const NO_CQ: [&str; 12] = [
    "undetermined",
    "n/a",
    "na",
    "nan",
    "-1",
    "-1.0",
    "no ct",
    "no cq",
    "-",
    "—",
    "none",
    "",
];

/// A cell's Cq exactly as it holds it, or none with the text it holds.
/// A spreadsheet's number is kept as stored; a text's number is read with
/// a point, or with a comma in a file that writes its decimals so. No
/// number below zero is a cycle: `-1` and the like are "no Cq".
pub(crate) fn cq(cell: &Cell, comma: bool) -> (Option<f64>, String) {
    match cell {
        Cell::Empty => (None, String::new()),
        Cell::Number(value) => {
            if value.is_finite() && *value >= 0.0 {
                (Some(*value), String::new())
            } else {
                (None, super::text::number_text(*value))
            }
        }
        Cell::Text(text) => {
            let text = text.trim();
            if NO_CQ.contains(&text.to_lowercase().as_str()) {
                return (None, text.to_string());
            }
            match number(text, comma) {
                Some(value) if value >= 0.0 => (Some(value), String::new()),
                _ => (None, text.to_string()),
            }
        }
    }
}

/// A number written with a point, or with a single comma in place of it.
/// `comma` says the file writes its decimals with a comma; a lone comma
/// between digits is read as one anyway, since a Cq never has thousands.
pub(crate) fn number(text: &str, comma: bool) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("inf") || lower.contains("nan") {
        return None;
    }
    let point = if text.contains(',') && !text.contains('.') && text.matches(',').count() == 1 {
        let (a, b) = text.split_once(',')?;
        let a = a.strip_prefix('-').unwrap_or(a);
        if comma || (!a.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && !b.is_empty()) {
            text.replacen(',', ".", 1)
        } else {
            return None;
        }
    } else {
        text.to_string()
    };
    if !point
        .bytes()
        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E'))
    {
        return None;
    }
    point.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A cell's amount (a standard's), as a number.
pub(crate) fn amount(cell: &Cell, comma: bool) -> Option<f64> {
    match cell {
        Cell::Number(value) if value.is_finite() => Some(*value),
        Cell::Text(text) => number(text, comma),
        _ => None,
    }
}

/// `A01`, `a1` and `A1` are `A1`; `P24` the last of 384. None for a name
/// that isn't a well.
pub(crate) fn well_name(text: &str) -> Option<String> {
    let text = text.trim();
    let mut chars = text.chars();
    let row = chars.next()?.to_ascii_uppercase();
    if !row.is_ascii_uppercase() || row > 'P' {
        return None;
    }
    let rest = chars.as_str();
    if rest.is_empty() || rest.len() > 3 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let col: u32 = rest.parse().ok()?;
    if !(1..=24).contains(&col) {
        return None;
    }
    Some(format!("{row}{col}"))
}

/// The rows and columns of a plate of `size` wells.
pub(crate) fn shape(size: u32) -> Option<(u32, u32)> {
    match size {
        96 => Some((8, 12)),
        384 => Some((16, 24)),
        _ => None,
    }
}

/// Well `n` (1-based, along the rows) of a plate of `size`: 13 is `B1` on 96.
pub(crate) fn well_of_number(n: u32, size: u32) -> Option<String> {
    let (rows, cols) = shape(size)?;
    if n == 0 || n > rows * cols {
        return None;
    }
    let row = (n - 1) / cols;
    let col = (n - 1) % cols + 1;
    Some(format!("{}{col}", char::from(b'A' + row as u8)))
}

/// The number of a well on a plate of `size`; none when it isn't on it.
/// The tests hold it against [`well_of_number`]: one to one.
#[cfg(test)]
pub(crate) fn number_of_well(name: &str, size: u32) -> Option<u32> {
    let (rows, cols) = shape(size)?;
    let name = well_name(name)?;
    let row = u32::from(name.as_bytes()[0] - b'A');
    let col: u32 = name[1..].parse().ok()?;
    (row < rows && col <= cols).then(|| row * cols + col)
}

/// 96, or 384 when a well lies past H or 12.
pub(crate) fn size_of<'a>(wells: impl IntoIterator<Item = &'a str>) -> Option<u32> {
    let mut any = false;
    for name in wells {
        let Some(name) = well_name(name) else {
            continue;
        };
        any = true;
        let row = name.as_bytes()[0];
        let col: u32 = name[1..].parse().unwrap_or(0);
        if row > b'H' || col > 12 {
            return Some(384);
        }
    }
    any.then_some(96)
}

/// A column heading made plain: lowercase, letters and digits only, the
/// Cyrillic `т` of StepOnePlus's `Cт` kept so it reads as `cт`.
pub(crate) fn heading(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A heading that names a well's Cq: `Cq`, `CT`, `Ct`, `Cт` (Cyrillic),
/// `Cp`, `Crt`, `C(t)`.
pub(crate) fn is_cq_heading(text: &str) -> bool {
    matches!(
        heading(text).as_str(),
        "cq" | "ct" | "cт" | "cp" | "crt" | "cqvalue" | "ctvalue" | "cpvalue"
    )
}

/// What a well holds, from CFX's Content, Applied Biosystems' Task, an
/// RDML type or a table's word for it; with CFX's replicate group
/// (`Unkn-3`).
pub(crate) fn role_of(text: &str) -> (QpcrRole, Option<u32>) {
    let text = text.trim();
    if no_rt_word(text) {
        return (QpcrRole::NoRt, None);
    }
    let (word, group) = match text.rsplit_once('-') {
        Some((word, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            (word.trim(), n.parse().ok())
        }
        _ => (text, None),
    };
    let role = match heading(word).as_str() {
        "unkn" | "unknown" | "sample" | "unk" | "unkown" | "" => QpcrRole::Sample,
        "ntc" | "notemplate" | "notemplatecontrol" | "water" | "h2o" => QpcrRole::Ntc,
        "nrt" | "nort" | "minusrt" | "nac" | "noamplificationcontrol" => QpcrRole::NoRt,
        "std" | "standard" | "stnd" => QpcrRole::Standard,
        "pos" | "positive" | "positivecontrol" | "posctrl" | "ipc" => QpcrRole::Positive,
        "neg" | "negative" | "negativecontrol" | "negctrl" | "ntp" => QpcrRole::Negative,
        "blocked" | "notused" | "empty" | "opt" | "blockedipc" => QpcrRole::NotUsed,
        _ => QpcrRole::Sample,
    };
    (role, group)
}

/// A blank guessed from a sample's name, for files with no column saying
/// what a well holds (LightCycler, a plain table): `NTC`, `H2O`, `No RT`.
pub(crate) fn blank_by_name(name: &str) -> Option<QpcrRole> {
    let plain = heading(name);
    match plain.as_str() {
        "ntc" | "h2o" | "water" | "notemplate" | "notemplatecontrol" | "blank" => {
            Some(QpcrRole::Ntc)
        }
        "nrt" | "nort" | "minusrt" | "rtminus" => Some(QpcrRole::NoRt),
        _ => no_rt_word(name).then_some(QpcrRole::NoRt),
    }
}

/// `-RT`, `RT-`, `No-RT`, `no RT`: RNA never copied into DNA.
fn no_rt_word(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "-rt" | "rt-" | "no-rt" | "no rt" | "minus rt" | "rt minus" | "-rt control"
    )
}

/// A cell that says yes: `Y`, `Yes`, `TRUE`, `1`.
pub(crate) fn yes(cell: &Cell) -> bool {
    match cell {
        Cell::Number(value) => *value != 0.0,
        Cell::Text(text) => matches!(
            text.trim().to_ascii_lowercase().as_str(),
            "y" | "yes" | "true" | "1" | "x"
        ),
        Cell::Empty => false,
    }
}

/// A cell that says yes or no, or nothing: a flag column's values.
pub(crate) fn yes_or_no(cell: &Cell) -> bool {
    match cell {
        Cell::Empty => true,
        Cell::Number(value) => *value == 0.0 || *value == 1.0,
        Cell::Text(text) => matches!(
            text.trim().to_ascii_lowercase().as_str(),
            "y" | "n" | "yes" | "no" | "true" | "false" | "0" | "1" | ""
        ),
    }
}

/// A name that looks like a gene's symbol: `KLK3`, `PTENP1`, `TMPRSS2`,
/// `GAPDH`, `18S`; not a date, a number or a word like `Results`.
pub(crate) fn gene_like(token: &str) -> bool {
    let token = token.trim();
    if token.len() < 2 || token.len() > 12 {
        return false;
    }
    if sandhill_proto::qpcr_reference_guess(token) {
        return true;
    }
    let letters = token.chars().filter(|c| c.is_ascii_alphabetic()).count();
    letters >= 1
        && token
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-' || c == '.')
        && token
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && !STOP_WORDS.contains(&token)
}

/// Uppercase words in file names that aren't genes.
const STOP_WORDS: [&str; 22] = [
    "CQ", "CT", "CFX", "QPCR", "PCR", "RT", "RTQPCR", "RESULTS", "PLATE", "RUN", "DATA", "NTC",
    "NRT", "SYBR", "FAM", "HEX", "VIC", "ROX", "QS", "ABI", "RNA", "DNA",
];
