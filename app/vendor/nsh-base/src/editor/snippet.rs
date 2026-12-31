//! LSP snippet syntax for completion items: the text a snippet item inserts,
//! with the placeholders in it found. [`Parsed::stops`] groups the
//! placeholders the completion session walks with Tab.
//!
//! The subset is the one language servers send in practice: `$n`, `${n}`,
//! `${n:default}`, choices (`${n|one,two|}`), variables (`$VAR`, `${VAR}`
//! and `${VAR:default}`), `$0` and the escapes `\$`, `\}` and `\\`. A choice
//! also recognizes `\,` and `\|`, inserts its first text, and keeps all
//! options for the editor's choice picker. A variable inserts its default or
//! nothing. A nested placeholder inserts its default. The editor asks neither
//! the app nor the environment for values. An unfinished choice stays literal.
//! An unfinished default keeps its opening as text and still expands the
//! complete placeholders inside.

use std::{borrow::Cow, ops::Range};

use super::buffer::{Bias, Change, map_offset};

/// A snippet's text and the placeholders in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Parsed {
    /// The text to insert, with every placeholder's default text in place.
    pub(crate) text: String,
    /// Every placeholder, in the syntax's order.
    pub(crate) placeholders: Vec<Placeholder>,
}

/// One placeholder in a snippet: its number, the bytes of its default text
/// in [`Parsed::text`], and any choice options parsed from `${n|...|}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Placeholder {
    /// The tab stop it belongs to.
    pub(crate) number: u32,
    /// Its default text (empty for a bare `$n`).
    pub(crate) range: Range<usize>,
    /// The options of a choice placeholder (empty for non-choice stops).
    pub(crate) choices: Vec<String>,
}

impl Parsed {
    /// Parses `source` (`\r\n` and `\r` are read as `\n`).
    pub(crate) fn parse(source: &str) -> Parsed {
        let source = match source.contains('\r') {
            true => Cow::Owned(source.replace("\r\n", "\n").replace('\r', "\n")),
            false => Cow::Borrowed(source),
        };
        let mut parser = Parser {
            source: &source,
            at: 0,
            depth: 0,
            text: String::new(),
            placeholders: Vec::new(),
        };
        parser.any(false);
        Parsed {
            text: parser.text,
            placeholders: parser.placeholders,
        }
    }

    /// Whether the snippet has an explicit `$0` (its final stop). Without
    /// one, [`Parsed::stops`] ends at the text's end, which is a place to
    /// put the caret, not a placeholder.
    pub(crate) fn has_final(&self) -> bool {
        self.placeholders
            .iter()
            .any(|placeholder| placeholder.number == 0)
    }

    /// The tab stops in the order Tab takes them: the placeholders by number
    /// (`$0`, the final one, last), each stop every placeholder of that
    /// number; when there is no `$0`, an empty final stop at the text's end.
    /// Empty when there are no placeholders.
    pub(crate) fn stops(&self) -> Vec<Vec<Range<usize>>> {
        self.stops_with_choices()
            .into_iter()
            .map(|(ranges, _)| ranges)
            .collect()
    }

    /// Like [`Parsed::stops`], pairing each tab stop with the first non-empty
    /// choice list among placeholders sharing that stop number (empty for
    /// non-choice stops and an implicit final stop).
    pub(crate) fn stops_with_choices(&self) -> Vec<(Vec<Range<usize>>, Vec<String>)> {
        let mut groups: Vec<(u32, Vec<Range<usize>>, Vec<String>)> = Vec::new();
        for placeholder in &self.placeholders {
            match groups
                .iter_mut()
                .find(|(number, _, _)| *number == placeholder.number)
            {
                Some((_, ranges, choices)) => {
                    ranges.push(placeholder.range.clone());
                    if choices.is_empty() && !placeholder.choices.is_empty() {
                        *choices = placeholder.choices.clone();
                    }
                }
                None => groups.push((
                    placeholder.number,
                    vec![placeholder.range.clone()],
                    placeholder.choices.clone(),
                )),
            }
        }
        if groups.is_empty() {
            return Vec::new();
        }
        let has_final = groups.iter().any(|(number, _, _)| *number == 0);
        groups.sort_by_key(|(number, _, _)| (*number == 0, *number));
        if !has_final {
            let at = self.text.len();
            groups.push((0, std::iter::once(at..at).collect(), Vec::new()));
        }
        groups
            .into_iter()
            .map(|(_, ranges, choices)| (ranges, choices))
            .collect()
    }
}

/// Sandhill: one snippet's walk, as [`Walk`] keeps it: its tab stops,
/// the one Tab is on, which were typed into, and the whole text it
/// inserted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Session {
    /// The placeholders by tab stop: each stop has the ranges of every
    /// placeholder with its number, selected together.
    pub(crate) stops: Vec<Vec<Range<usize>>>,
    /// Which stop the selections are on.
    pub(crate) at: usize,
    /// The last stop is the text's end, put there without a `$0`: it is a
    /// place to put the caret, not a placeholder an edit may land in.
    pub(crate) implicit_final: bool,
    /// Which stops an edit has landed in (typed into, deleted, a
    /// suggestion accepted there).
    pub(crate) typed: Vec<bool>,
    /// The text the snippet inserted, carried through edits: the walk
    /// lasts while the caret stays in it.
    pub(crate) span: Range<usize>,
}

impl Session {
    /// The walk of `parsed`, inserted at byte `at`; `None` without
    /// placeholders.
    pub(crate) fn new(at: usize, parsed: &Parsed) -> Option<Session> {
        let stops: Vec<Vec<Range<usize>>> = parsed
            .stops()
            .into_iter()
            .map(|stop| {
                stop.into_iter()
                    .map(|range| at + range.start..at + range.end)
                    .collect()
            })
            .collect();
        if stops.is_empty() {
            return None;
        }
        Some(Session {
            typed: vec![false; stops.len()],
            stops,
            at: 0,
            implicit_final: !parsed.has_final(),
            span: at..at + parsed.text.len(),
        })
    }

    /// The stops an edit may land in: all but an implicit final one.
    fn editable(&self) -> &[Vec<Range<usize>>] {
        match self.implicit_final {
            true => &self.stops[..self.stops.len().saturating_sub(1)],
            false => &self.stops[..],
        }
    }

    /// Whether every change is inside a placeholder (an insertion at its
    /// edge included): the walk goes on. An edit outside them ends it.
    pub(crate) fn contains(&self, changes: &[Change]) -> bool {
        changes.iter().all(|change| {
            self.editable()
                .iter()
                .flatten()
                .any(|range| inside(&change.range, range))
        })
    }

    /// The placeholders and the span moved with `changes`, and the stop
    /// each landed in marked as typed into (the one Tab is on first, where
    /// two meet). The current stop grows with what is typed at either of
    /// its edges, so typing on at a blank's end stays in it; the others
    /// keep what is typed against them out.
    pub(crate) fn update(&mut self, changes: &[Change]) {
        let editable = self.editable().len();
        for change in changes {
            let holds = |stop: usize| {
                self.stops[stop]
                    .iter()
                    .any(|range| inside(&change.range, range))
            };
            let landed = (self.at < editable && holds(self.at))
                .then_some(self.at)
                .or_else(|| (0..editable).find(|stop| holds(*stop)));
            if let Some(stop) = landed {
                self.typed[stop] = true;
            }
        }
        for (stop, ranges) in self.stops.iter_mut().enumerate() {
            let (from, to) = match stop == self.at {
                true => (Bias::Left, Bias::Right),
                false => (Bias::Right, Bias::Left),
            };
            for range in ranges {
                let start = map_offset(changes, range.start, from);
                let end = map_offset(changes, range.end, to);
                *range = start.min(end)..start.max(end);
            }
        }
        // The span grows with what is typed at either of its ends.
        self.span = map_offset(changes, self.span.start, Bias::Left)
            ..map_offset(changes, self.span.end, Bias::Right);
    }

    /// Whether the caret at `offset` is in the snippet's text (at either
    /// end included).
    pub(crate) fn holds(&self, offset: usize) -> bool {
        self.span.start <= offset && offset <= self.span.end
    }

    /// Whether Tab is on the last stop.
    fn at_last(&self) -> bool {
        self.at + 1 >= self.stops.len()
    }

    /// How many stops are blanks: all but the last, the final one (`$0`
    /// or the text's end, as [`Parsed::stops`] puts it), a place for the
    /// caret.
    fn blanks(&self) -> usize {
        self.stops.len().saturating_sub(1)
    }
}

/// Whether `change` lies within `range` (an insertion at its edge
/// included).
fn inside(change: &Range<usize>, range: &Range<usize>) -> bool {
    change.start >= range.start && change.end <= range.end
}

/// One of a walk's blanks, for the app ([`Walk::blanks`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Blank {
    /// Every place of its stop.
    pub(crate) ranges: Vec<Range<usize>>,
    /// Typed into.
    pub(crate) typed: bool,
    /// Tab is on it.
    pub(crate) current: bool,
    /// Where it is: the session (from the outermost) and its stop.
    place: (usize, usize),
}

/// Sandhill: the snippets being walked, the innermost (a snippet accepted
/// inside another's blank) last. Tab walks the innermost; when it reaches
/// its final stop it ends and the one around it goes on. An edit outside
/// a snippet's placeholders, or the caret leaving its text, ends it and
/// those inside it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Walk {
    sessions: Vec<Session>,
}

impl Walk {
    /// Whether a snippet is being walked.
    pub(crate) fn is_on(&self) -> bool {
        !self.sessions.is_empty()
    }

    /// Ends every walk.
    pub(crate) fn end(&mut self) {
        self.sessions.clear();
    }

    /// Starts walking `session` (inside the current one, if any): the
    /// ranges to select, its first stop. A snippet whose only stop is its
    /// final one is not walked: the caret just goes there.
    pub(crate) fn start(&mut self, session: Session) -> Vec<Range<usize>> {
        let first = session.stops[0].clone();
        if !session.at_last() {
            self.sessions.push(session);
        }
        first
    }

    /// Whether `range` (what an accepted suggestion replaces) lies in the
    /// innermost walk's current stop.
    pub(crate) fn inside_current(&self, range: &Range<usize>) -> bool {
        self.sessions.last().is_some_and(|session| {
            session.stops[session.at]
                .iter()
                .any(|stop| inside(range, stop))
        })
    }

    /// The text changed: each walk whose placeholders hold every change
    /// goes on, its places carried through; the first that doesn't ends,
    /// with those inside it.
    pub(crate) fn edited(&mut self, changes: &[Change]) {
        if changes.is_empty() {
            return;
        }
        let keep = self
            .sessions
            .iter()
            .position(|session| !session.contains(changes))
            .unwrap_or(self.sessions.len());
        self.sessions.truncate(keep);
        for session in &mut self.sessions {
            session.update(changes);
        }
    }

    /// The caret moved to `offset`: the walks whose text it left end.
    pub(crate) fn moved(&mut self, offset: usize) {
        let keep = self
            .sessions
            .iter()
            .position(|session| !session.holds(offset))
            .unwrap_or(self.sessions.len());
        self.sessions.truncate(keep);
    }

    /// Tab (`back`: Shift+Tab): the ranges of the stop to select. Tab
    /// reaching the innermost walk's final stop ends that walk (the next
    /// Tab is the walk around it, else an ordinary Tab); Shift+Tab on the
    /// first stop selects it again.
    pub(crate) fn step(&mut self, back: bool) -> Option<Vec<Range<usize>>> {
        let session = self.sessions.last_mut()?;
        if back {
            session.at = session.at.saturating_sub(1);
            return Some(session.stops[session.at].clone());
        }
        if session.at_last() {
            self.sessions.pop();
            return None;
        }
        session.at += 1;
        let ranges = session.stops[session.at].clone();
        if session.at_last() {
            self.sessions.pop();
        }
        Some(ranges)
    }

    /// Every blank still walked: the innermost walk's in Tab order, then
    /// those of the walks around it, each but the stop holding the inner
    /// one. Final stops are left out.
    pub(crate) fn blanks(&self) -> Vec<Blank> {
        let depth = self.sessions.len();
        let mut out = Vec::new();
        for (level, session) in self.sessions.iter().enumerate().rev() {
            for stop in 0..session.blanks() {
                if level + 1 < depth && stop == session.at {
                    continue;
                }
                out.push(Blank {
                    ranges: session.stops[stop].clone(),
                    typed: session.typed[stop],
                    current: level + 1 == depth && stop == session.at,
                    place: (level, stop),
                });
            }
        }
        out
    }

    /// Makes `blank` (of [`Self::blanks`]) the one Tab is on, ending the
    /// walks inside its own: the ranges to select.
    pub(crate) fn go_to(&mut self, blank: &Blank) -> Option<Vec<Range<usize>>> {
        let (level, stop) = blank.place;
        let session = self.sessions.get_mut(level)?;
        session.at = stop;
        let ranges = session.stops.get(stop)?.clone();
        self.sessions.truncate(level + 1);
        Some(ranges)
    }
}

/// How deep placeholders nest in the defaults of others: reading one
/// recurses. Deeper ones go in as they were written.
const MAX_DEPTH: usize = 64;

struct Parser<'a> {
    source: &'a str,
    at: usize,
    /// How many defaults are being read.
    depth: usize,
    text: String,
    placeholders: Vec<Placeholder>,
}

impl Parser<'_> {
    /// Reads text, a placeholder or an escape, up to the end or, with
    /// `stop_at_brace`, the `}` that closes the placeholder now parsed.
    fn any(&mut self, stop_at_brace: bool) {
        while let Some(c) = self.source[self.at..].chars().next() {
            match c {
                '}' if stop_at_brace => return,
                '\\' => Self::escape(self.source, &mut self.at, &mut self.text, false),
                '$' => self.dollar(),
                c => {
                    self.text.push(c);
                    self.at += c.len_utf8();
                }
            }
        }
    }

    fn escape(source: &str, at: &mut usize, out: &mut String, in_choice: bool) {
        *at += 1;
        match source[*at..].chars().next() {
            Some(c) if matches!(c, '$' | '}' | '\\') || in_choice && matches!(c, ',' | '|') => {
                out.push(c);
                *at += c.len_utf8();
            }
            _ => out.push('\\'),
        }
    }

    fn dollar(&mut self) {
        let after = self.at + 1;
        let Some(next) = self.source.as_bytes().get(after).copied() else {
            self.text.push('$');
            self.at += 1;
            return;
        };
        if next.is_ascii_digit() {
            self.at = after;
            let number = self.number();
            self.placeholder(number, self.text.len());
        } else if next == b'{' && self.depth < MAX_DEPTH {
            self.depth += 1;
            self.braced();
            self.depth -= 1;
        } else if next.is_ascii_alphabetic() || next == b'_' {
            self.at = after;
            self.variable();
        } else {
            self.text.push('$');
            self.at += 1;
        }
    }

    /// A braced placeholder, choice or variable, at its `$`.
    fn braced(&mut self) {
        let open = self.at;
        self.at += 2;
        let number = match self.source.as_bytes().get(self.at).copied() {
            Some(b) if b.is_ascii_digit() => Some(self.number()),
            Some(b) if b.is_ascii_alphabetic() || b == b'_' => {
                self.variable();
                None
            }
            _ => return self.literal(open),
        };
        let start = self.text.len();
        match self.source.as_bytes().get(self.at) {
            Some(b'}') => {}
            Some(b':') => {
                self.at += 1;
                let prefix = &self.source[open..self.at];
                let stops = self.placeholders.len();
                self.any(true);
                if self.at == self.source.len() {
                    // Like Monaco, keep the opening as text but retain the
                    // completed placeholders inside the unfinished default.
                    self.text.insert_str(start, prefix);
                    for stop in &mut self.placeholders[stops..] {
                        stop.range.start += prefix.len();
                        stop.range.end += prefix.len();
                    }
                    return;
                }
            }
            Some(b'|') => {
                self.at += 1;
                let choices = self.choice();
                if self.source.as_bytes().get(self.at) != Some(&b'}') {
                    self.text.push_str(&self.source[open..self.at]);
                    return;
                }
                if let Some(first) = choices.first() {
                    self.text.push_str(first);
                }
                self.at += 1;
                if let Some(number) = number {
                    self.placeholders.push(Placeholder {
                        number,
                        range: start..self.text.len(),
                        choices,
                    });
                }
                return;
            }
            _ => return self.literal(open),
        }
        self.at += 1;
        if let Some(number) = number {
            self.placeholder(number, start);
        }
    }

    fn variable(&mut self) {
        while self
            .source
            .as_bytes()
            .get(self.at)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            self.at += 1;
        }
    }

    /// A choice's comma-separated options up to the closing `|`, unescaped
    /// with choice rules (`\$`, `\}`, `\\`, `\,`, `\|`).
    fn choice(&mut self) -> Vec<String> {
        let mut choices = Vec::new();
        let mut current = String::new();
        while let Some(c) = self.source[self.at..].chars().next() {
            match c {
                '|' => {
                    self.at += 1;
                    choices.push(current);
                    return choices;
                }
                ',' => {
                    self.at += 1;
                    choices.push(std::mem::take(&mut current));
                }
                '\\' => Self::escape(self.source, &mut self.at, &mut current, true),
                c => {
                    current.push(c);
                    self.at += c.len_utf8();
                }
            }
        }
        choices
    }

    fn number(&mut self) -> u32 {
        let mut number = 0u32;
        while let Some(b) = self.source.as_bytes().get(self.at).copied() {
            if !b.is_ascii_digit() {
                break;
            }
            number = number
                .saturating_mul(10)
                .saturating_add(u32::from(b - b'0'));
            self.at += 1;
        }
        number
    }

    fn placeholder(&mut self, number: u32, start: usize) {
        self.placeholders.push(Placeholder {
            number,
            range: start..self.text.len(),
            choices: Vec::new(),
        });
    }

    /// What is not a valid construct goes in as it was written, its `$` and
    /// `{` included, and parsing goes on after them.
    fn literal(&mut self, open: usize) {
        self.text.push_str("${");
        self.at = open + 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(source: &str) -> String {
        Parsed::parse(source).text
    }

    #[test]
    fn placeholders_with_defaults_and_escapes_expand() {
        assert_eq!(
            text(r"a $1 b ${2:two} c ${3} d \$ e \\ f \} g"),
            "a  b two c  d $ e \\ f } g"
        );
        let parsed = Parsed::parse(r"a ${2:two} $1");
        assert_eq!(
            parsed.placeholders,
            vec![
                Placeholder {
                    number: 2,
                    range: 2..5,
                    choices: Vec::new(),
                },
                Placeholder {
                    number: 1,
                    range: 6..6,
                    choices: Vec::new(),
                },
            ]
        );
    }

    /// Defaults nested past the depth read stay as written, on the stack of
    /// a small thread too.
    #[test]
    fn deeply_nested_placeholders_stay_as_written() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let nested = |n: usize| format!("{}x{}", "${1:".repeat(n), "}".repeat(n));
                assert_eq!(text(&nested(MAX_DEPTH)), "x");
                assert!(text(&nested(MAX_DEPTH + 1)).starts_with("${1:x"));
                assert!(text(&"${1:".repeat(50_000)).starts_with("${1:"));
                assert!(text(&"${VAR:".repeat(50_000)).starts_with("${VAR:"));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn choices_variables_and_nested_placeholders_use_their_text() {
        let parsed = Parsed::parse(r"${1|one,two|} ${VAR:seen} $VAR ${2:outer ${3:inner}}");
        assert_eq!(parsed.text, "one seen  outer inner");
        assert_eq!(
            parsed.placeholders[0],
            Placeholder {
                number: 1,
                range: 0..3,
                choices: vec!["one".into(), "two".into()],
            }
        );
        assert_eq!(
            parsed.stops_with_choices(),
            vec![
                (
                    std::iter::once(0..3).collect(),
                    vec!["one".into(), "two".into()],
                ),
                (std::iter::once(10..21).collect(), Vec::new()),
                (std::iter::once(16..21).collect(), Vec::new()),
                (std::iter::once(21..21).collect(), Vec::new()),
            ]
        );
    }

    #[test]
    fn commas_and_pipes_are_escapable_only_in_choices() {
        let parsed = Parsed::parse(r"${1|甲\|乙\,丙,丁|}");
        assert_eq!(parsed.text, "甲|乙,丙");
        assert_eq!(
            parsed.placeholders,
            [Placeholder {
                number: 1,
                range: 0.."甲|乙,丙".len(),
                choices: vec!["甲|乙,丙".into(), "丁".into()],
            }]
        );
        let parsed = Parsed::parse(r"${1|a\\,b\|c|} end");
        assert_eq!(parsed.text, "a\\ end");
        assert_eq!(
            parsed.placeholders,
            [Placeholder {
                number: 1,
                range: 0..2,
                choices: vec!["a\\".into(), "b|c".into()],
            }]
        );
        assert_eq!(text(r"\,\| ${1:\,\|}"), r"\,\| \,\|");
    }

    #[test]
    fn single_and_empty_choices_parse_without_losing_options() {
        let single = Parsed::parse("${1|only|}");
        assert_eq!(single.text, "only");
        assert_eq!(single.placeholders[0].choices, vec!["only"]);

        let empty = Parsed::parse("${1||}");
        assert_eq!(empty.text, "");
        assert_eq!(empty.placeholders[0].choices, vec![""]);

        let mixed = Parsed::parse("${1|a,|} ${1|b,c|} $1");
        assert_eq!(
            mixed.stops_with_choices(),
            vec![
                (vec![0..1, 2..3, 4..4], vec!["a".into(), "".into()],),
                (std::iter::once(4..4).collect(), Vec::new()),
            ]
        );

        let later = Parsed::parse("${1:a} ${1|b,c|}");
        assert_eq!(
            later.stops_with_choices(),
            vec![
                (vec![0..1, 2..3], vec!["b".into(), "c".into()]),
                (std::iter::once(3..3).collect(), Vec::new()),
            ]
        );
    }

    #[test]
    fn unfinished_defaults_and_choices_stay_literal() {
        for source in [
            "${1:unfinished",
            "${VAR:unfinished",
            "${1|one,two",
            "${1|one|",
            "${1|one,two| tail",
        ] {
            let parsed = Parsed::parse(source);
            assert_eq!(parsed.text, source);
            assert!(parsed.placeholders.is_empty());
        }
    }

    #[test]
    fn unfinished_defaults_keep_completed_inner_stops() {
        let parsed = Parsed::parse("${1:bar${2:foobar}");
        assert_eq!(parsed.text, "${1:barfoobar");
        assert_eq!(
            parsed.placeholders,
            [Placeholder {
                number: 2,
                range: 7..13,
                choices: Vec::new(),
            }]
        );

        let parsed = Parsed::parse("${1:bar${2|a,b|}");
        assert_eq!(parsed.text, "${1:bara");
        assert_eq!(
            parsed.placeholders,
            [Placeholder {
                number: 2,
                range: 7..8,
                choices: vec!["a".into(), "b".into()],
            }]
        );

        let parsed = Parsed::parse("${1:ok} ${2:甲 ${3:乙}");
        assert_eq!(parsed.text, "ok ${2:甲 乙");
        assert_eq!(
            parsed.placeholders,
            [
                Placeholder {
                    number: 1,
                    range: 0..2,
                    choices: Vec::new(),
                },
                Placeholder {
                    number: 3,
                    range: 11..14,
                    choices: Vec::new(),
                },
            ]
        );

        let parsed = Parsed::parse("${VAR:a ${1:b}$0");
        assert_eq!(parsed.text, "${VAR:a b");
        assert_eq!(parsed.stops(), vec![vec![8..9], vec![9..9]]);
    }

    #[test]
    fn stops_go_by_number_and_end_at_zero() {
        let parsed = Parsed::parse(r"$2 ${1:a} ${1:b}");
        assert_eq!(
            parsed.stops(),
            vec![vec![1..2, 3..4], vec![0..0], vec![4..4]]
        );
        // The final stop is `$0` when there is one; otherwise the text's end.
        let parsed = Parsed::parse(r"$1 x $0");
        assert_eq!(parsed.stops(), vec![vec![0..0], vec![3..3]]);
        assert!(Parsed::parse("plain").stops().is_empty());
    }

    // Sandhill's walk.

    fn change(range: Range<usize>, new_len: usize) -> Change {
        Change { range, new_len }
    }

    /// R's `for` template, inserted at byte 0.
    fn for_loop() -> (String, Session) {
        let parsed = Parsed::parse("for (${1:variable} in ${2:vector}) {\n  ${0}\n}");
        let session = Session::new(0, &parsed).unwrap();
        (parsed.text, session)
    }

    #[test]
    fn a_walk_goes_blank_by_blank_and_ends_on_its_final_stop() {
        let (text, session) = for_loop();
        assert_eq!(text, "for (variable in vector) {\n  \n}");
        let mut walk = Walk::default();
        assert_eq!(walk.start(session), vec![5..13]);
        assert!(walk.is_on());
        assert_eq!(walk.step(false), Some(vec![17..23]));
        // Back, and on again.
        assert_eq!(walk.step(true), Some(vec![5..13]));
        assert_eq!(walk.step(true), Some(vec![5..13]));
        assert_eq!(walk.step(false), Some(vec![17..23]));
        // The body: the walk is over, so the next Tab is an ordinary one.
        assert_eq!(walk.step(false), Some(vec![29..29]));
        assert!(!walk.is_on());
        assert_eq!(walk.step(false), None);
    }

    #[test]
    fn typing_in_a_blank_moves_the_others_and_marks_it_typed() {
        let (_, session) = for_loop();
        let mut walk = Walk::default();
        walk.start(session);
        // `gene` over `variable`.
        walk.edited(&[change(5..13, 4)]);
        assert!(walk.is_on());
        let blanks = walk.blanks();
        assert_eq!(blanks.len(), 2);
        assert_eq!(
            (blanks[0].ranges.clone(), blanks[0].typed, blanks[0].current),
            (vec![5..9], true, true)
        );
        assert_eq!(
            (blanks[1].ranges.clone(), blanks[1].typed),
            (vec![13..19], false)
        );
        // Typing on at the blank's end stays in it (`genes`), and the
        // blank after it moves on.
        walk.edited(&[change(9..9, 1)]);
        let blanks = walk.blanks();
        assert_eq!(blanks[0].ranges, vec![5..10]);
        assert_eq!((blanks[1].ranges.clone(), blanks[1].typed), (vec![14..20], false));
        // An edit outside every blank ends the walk.
        walk.edited(&[change(0..0, 1)]);
        assert!(!walk.is_on());
    }

    #[test]
    fn a_suggestion_accepted_in_a_blank_keeps_the_walk() {
        let (_, session) = for_loop();
        let mut walk = Walk::default();
        walk.start(session);
        walk.step(false);
        // `ro` typed over `vector`, then `rownames()` accepted over it.
        walk.edited(&[change(17..23, 2)]);
        assert!(walk.inside_current(&(17..19)));
        assert!(!walk.inside_current(&(16..19)));
        walk.edited(&[change(17..19, 10)]);
        assert!(walk.is_on());
        let blanks = walk.blanks();
        assert_eq!(blanks[1].ranges, vec![17..27]);
        assert!(blanks[1].typed);
        // The caret inside the call stays in the text; leaving it ends the
        // walk.
        walk.moved(26);
        assert!(walk.is_on());
        walk.moved(100);
        assert!(!walk.is_on());
    }

    #[test]
    fn a_snippet_accepted_in_a_blank_is_walked_first() {
        // `fun`'s name and arguments, then `if` accepted in the name.
        let outer = Parsed::parse("${1:name} <- function(${2:variables}) {\n  ${0}\n}");
        let mut walk = Walk::default();
        walk.start(Session::new(0, &outer).unwrap());
        let inner = Parsed::parse("if (${1:condition}) {\n  ${0}\n}");
        walk.edited(&[change(0..4, inner.text.len())]);
        assert_eq!(walk.start(Session::new(0, &inner).unwrap()), vec![4..13]);
        let blanks = walk.blanks();
        assert_eq!(blanks.len(), 2);
        assert!(blanks[0].current);
        // The inner walk ends on its body; the outer goes on from its name.
        assert_eq!(walk.step(false), Some(vec![19..19]));
        assert!(walk.is_on());
        let shift = inner.text.len() - 4;
        assert_eq!(walk.step(false), Some(vec![17 + shift..26 + shift]));
    }

    #[test]
    fn a_snippet_with_only_a_final_stop_is_not_walked() {
        let parsed = Parsed::parse("else {\n  ${0}\n}");
        let mut walk = Walk::default();
        assert_eq!(walk.start(Session::new(3, &parsed).unwrap()), vec![12..12]);
        assert!(!walk.is_on());
        assert!(Session::new(0, &Parsed::parse("plain")).is_none());
    }

    #[test]
    fn going_to_a_blank_makes_it_current() {
        let (_, session) = for_loop();
        let mut walk = Walk::default();
        walk.start(session);
        walk.step(false);
        let first = walk.blanks()[0].clone();
        assert_eq!(walk.go_to(&first), Some(vec![5..13]));
        assert!(walk.blanks()[0].current);
        assert_eq!(walk.step(false), Some(vec![17..23]));
    }
}
