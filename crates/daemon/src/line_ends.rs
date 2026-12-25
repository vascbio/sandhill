//! The line ends of an open file: its editor holds every one as `\n`, and
//! the file keeps those it has, byte for byte. A line changed in place keeps
//! its own; only new lines get an end here, the file's usual one. The daemon
//! writes an agent's edit of a file no window has open the same way
//! (`cells`).

use std::borrow::Cow;
use std::time::{Duration, Instant};

use similar::{Algorithm, capture_diff_slices_deadline};

/// How long comparing the lines of a file with mixed line ends may take.
const COMPARING: Duration = Duration::from_millis(200);

/// `text` as the editor shows it: `\r\n` and `\r` as `\n`.
pub fn shown(text: &str) -> Cow<'_, str> {
    if !text.contains('\r') {
        return text.into();
    }
    text.replace("\r\n", "\n").replace('\r', "\n").into()
}

/// The text as its file has it: `now`, the editor's, with the line ends of
/// `before` (what it was before this change) where that has the same line,
/// or `saved` has, and the file's usual one elsewhere. Back to what was last
/// `saved`, it is that text exactly.
pub fn kept(before: &str, now: &str, saved: Option<&str>) -> String {
    if !before.contains('\r') && !saved.is_some_and(|saved| saved.contains('\r')) {
        return now.to_owned();
    }
    if let Some(saved) = saved.filter(|saved| shown(saved) == now) {
        return saved.to_owned();
    }
    let usual = (usual(before))
        .or_else(|| saved.and_then(usual))
        .unwrap_or("\n");
    let one_kind = |text: &str| ends(text).all(|end| end == usual);
    if one_kind(before) && saved.is_none_or(one_kind) {
        return now.replace('\n', usual);
    }
    let mut own = own_ends(before, now);
    if let Some(saved) = saved.filter(|_| own.contains(&None)) {
        // Taken out and put back: as it was in the file.
        for (own, was) in own.iter_mut().zip(own_ends(saved, now)) {
            *own = own.or(was);
        }
    }
    let mut out = String::with_capacity(now.len() + own.len());
    let mut own = own.into_iter();
    for line in now.split_inclusive('\n') {
        let Some(line) = line.strip_suffix('\n') else {
            out.push_str(line);
            break;
        };
        out.push_str(line);
        let end = own.next().flatten().unwrap_or(usual);
        // An empty line after one that ends in `\r` would be the rest of
        // its end.
        let merged = end == "\n" && out.ends_with('\r');
        out.push_str(if merged { "\r" } else { end });
    }
    out
}

/// The line end most lines of `text` have, the first of those as frequent;
/// none in a text of one line.
fn usual(text: &str) -> Option<&str> {
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for end in ends(text) {
        match kinds.iter_mut().find(|(kind, _)| *kind == end) {
            Some((_, times)) => *times += 1,
            None => kinds.push((end, 1)),
        }
    }
    let most = kinds.iter().map(|(_, times)| *times).max()?;
    let usual = kinds.iter().find(|(_, times)| *times == most);
    usual.map(|(kind, _)| *kind)
}

/// For each line break of `now`, the end its line has in `file`; none for a
/// new line. The lines before and after the change are as they were. Of
/// those between, the ones with the same text are the same line, and where
/// others took the place of some, one after the other are, from the side
/// where they are more alike.
fn own_ends<'a>(file: &'a str, now: &str) -> Vec<Option<&'a str>> {
    let old = shown(file);
    let ends: Vec<&str> = ends(file).collect();
    let breaks = |text: &str| text.matches('\n').count();
    // Whole lines, of which the first and the last can be changed in part.
    let (start, old_end, new_end) = differing(&old, now);
    let start = old[..start].rfind('\n').map_or(0, |at| at + 1);
    let rest = &old[old_end..];
    let rest = rest.find('\n').map_or(rest.len(), |at| at + 1);
    let (was, is) = (&old[start..old_end + rest], &now[start..new_end + rest]);
    let (above, below) = (breaks(&old[..start]), breaks(&old[old_end + rest..]));
    let was_ends = &ends[above..ends.len() - below];
    let mut between = vec![None; breaks(is)];
    let was: Vec<&str> = was.lines().collect();
    let is: Vec<&str> = is.lines().collect();
    let deadline = Some(Instant::now() + COMPARING);
    for op in capture_diff_slices_deadline(Algorithm::Myers, &was, &is, deadline) {
        let (_, old, new) = op.as_tag_tuple();
        let pairs = old.len().min(new.len());
        let (mut old, mut new) = (old.start, new.start);
        if pairs > 0 && more_alike_below(&was[op.old_range()], &is[op.new_range()]) {
            old = op.old_range().end - pairs;
            new = op.new_range().end - pairs;
        }
        // The last line can be without a break, before or now.
        for pair in 0..pairs {
            if let (Some(end), Some(was)) = (between.get_mut(new + pair), was_ends.get(old + pair))
            {
                *end = Some(*was);
            }
        }
    }
    let around = |ends: &[&'a str]| ends.iter().copied().map(Some).collect::<Vec<_>>();
    let mut own = around(&ends[..above]);
    own.append(&mut between);
    own.append(&mut around(&ends[ends.len() - below..]));
    own
}

/// Whether the last of the lines `was` and `is` share more of their ends
/// than the first share of their starts (Return pressed before a line, not
/// after it).
fn more_alike_below(was: &[&str], is: &[&str]) -> bool {
    let (first, last) = ((was[0], is[0]), (was[was.len() - 1], is[is.len() - 1]));
    let above = differing(first.0, first.1).0;
    let below = differing(last.0, last.1);
    last.0.len() - below.1 > above
}

/// Where `old` and `new` differ, in bytes on character boundaries:
/// `old[start..old_end]` becomes `new[start..new_end]`, what comes before
/// and after being the same in both.
pub fn differing(old: &str, new: &str) -> (usize, usize, usize) {
    let start = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((at, _), _)| at);
    let mut same = 0;
    for (a, b) in old[start..].chars().rev().zip(new[start..].chars().rev()) {
        if a != b {
            break;
        }
        same += a.len_utf8();
    }
    (start, old.len() - same, new.len() - same)
}

/// The end of each line of `text` that has one.
fn ends(text: &str) -> impl Iterator<Item = &str> {
    let breaks = text.match_indices(['\n', '\r']);
    breaks.filter_map(|(at, end)| {
        let bytes = text.as_bytes();
        match bytes[at] {
            b'\r' if bytes.get(at + 1) == Some(&b'\n') => Some(&text[at..at + 2]),
            b'\n' if at > 0 && bytes[at - 1] == b'\r' => None,
            _ => Some(end),
        }
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const PAGE: &str = "---\r\ntitle: QC\r\n---\r\n\r\n```{r}\r\nmean(TP53)\r\n```\r\n";

    #[test]
    fn a_windows_file_keeps_its_line_ends() {
        let typed = shown(PAGE).replace("mean(TP53)", "x <- 1\nmean(TP53)");
        assert_eq!(
            kept(PAGE, &typed, Some(PAGE)),
            PAGE.replace("mean(TP53)", "x <- 1\r\nmean(TP53)")
        );
        assert_eq!(kept("TP53", "TP53\nGAPDH", None), "TP53\nGAPDH");
        // Everything taken out, then something typed.
        assert_eq!(kept(PAGE, "", Some(PAGE)), "");
        assert_eq!(kept("", "TP53\nMYC\n", Some(PAGE)), "TP53\r\nMYC\r\n");
    }

    #[test]
    fn a_file_with_mixed_line_ends_keeps_each_lines_own() {
        let mixed = "TP53\r\nMYC\nKRAS\r\nEGFR\r\nend";
        // A line changed in place.
        assert_eq!(
            kept(mixed, "TP53\nMYC2\nKRAS\nEGFR\nend", Some(mixed)),
            "TP53\r\nMYC2\nKRAS\r\nEGFR\r\nend"
        );
        // A new line after one with the other end gets the usual one, also
        // when the line before it is changed at the same time.
        let added = kept(mixed, "TP53\nMYC\nnew\nKRAS\nEGFR\nend", Some(mixed));
        assert_eq!(added, "TP53\r\nMYC\nnew\r\nKRAS\r\nEGFR\r\nend");
        assert_eq!(
            kept(mixed, "TP53\nMYC2\nnew\nKRAS\nEGFR\nend", Some(mixed)),
            "TP53\r\nMYC2\nnew\r\nKRAS\r\nEGFR\r\nend"
        );
        assert_eq!(
            kept(mixed, "TP53\nnew\n#MYC\nKRAS\nEGFR\nend", Some(mixed)),
            "TP53\r\nnew\r\n#MYC\nKRAS\r\nEGFR\r\nend"
        );
        // An empty line doesn't melt into the end before it: found by the
        // property below (2026-12-24), where the first is the one shrunk.
        let old = "TP53 é0\nTP53 é1\rTP53 é2\n";
        let typed = "TP53 é0\n\n\nKRASTP53 é1\nTP53 é2\n";
        assert_eq!(shown(&kept(old, typed, Some(old))), typed);
        assert_eq!(kept("a\rb\nc\n", "a\n\nc\n", None), "a\r\rc\n");
        // Several changes at once.
        assert_eq!(
            kept(mixed, "one\nTP53\nMYC\nKRAS\nend", Some(mixed)),
            "one\r\nTP53\r\nMYC\nKRAS\r\nend"
        );
        // Taken out, then put back by another way than undoing everything.
        let without = kept(&added, "TP53\nnew\nKRAS\nEGFR\nend", Some(mixed));
        assert_eq!(without, "TP53\r\nnew\r\nKRAS\r\nEGFR\r\nend");
        assert_eq!(
            kept(&without, "TP53\nMYC\nnew\nKRAS\nEGFR\nend", Some(mixed)),
            added
        );
    }

    /// Lines that are each another, with every kind of line end.
    fn page() -> impl Strategy<Value = String> {
        let end = prop::sample::select(vec!["\n", "\r\n", "\r\n", "\r"]);
        (prop::collection::vec(end, 0..8), any::<bool>()).prop_map(|(ends, last)| {
            let lines = (ends.iter().enumerate()).map(|(i, end)| format!("TP53 é{i}{end}"));
            let mut text: String = lines.collect();
            if last {
                text.push_str("MYC");
            }
            text
        })
    }

    fn ends_of(text: &str) -> Vec<&str> {
        ends(text).collect()
    }

    proptest! {
        /// The file holds what the editor shows, whatever was typed where,
        /// and its lines before and after the change are as they were. A new
        /// line has the file's usual end, and one changed in place its own.
        #[test]
        fn only_new_lines_get_new_ends(
            before in page(),
            from in any::<prop::sample::Index>(),
            to in any::<prop::sample::Index>(),
            typed in "(KRAS|\n|é| ){0,5}",
        ) {
            let old = shown(&before).into_owned();
            let at = |i: prop::sample::Index| {
                let mut at = i.index(old.len() + 1);
                while !old.is_char_boundary(at) {
                    at -= 1;
                }
                at
            };
            let (from, to) = (at(from).min(at(to)), at(from).max(at(to)));
            let now = format!("{}{typed}{}", &old[..from], &old[to..]);
            let file = kept(&before, &now, Some(&before));
            prop_assert_eq!(shown(&file), &*now);
            let whole = |text: &str| text.matches('\n').count();
            let (first, rest) = (whole(&old[..from]), whole(&old[to..]));
            let (was, is) = (ends_of(&before), ends_of(&file));
            prop_assert_eq!(&was[..first], &is[..first]);
            // The line the change ends in keeps its end too, unless it is the
            // rest of one split in two.
            let sure = rest.saturating_sub(1);
            prop_assert_eq!(&was[was.len() - sure..], &is[is.len() - sure..]);
            let (gone, new) = (whole(&old[from..to]), whole(&typed));
            if gone == new {
                let mut own = was.clone();
                for (i, line) in now.lines().enumerate().skip(1) {
                    if line.is_empty() && own[i - 1] == "\r" && own.get(i) == Some(&"\n") {
                        own[i] = "\r";
                    }
                }
                prop_assert_eq!(&own, &is);
            }
            // No end but the usual one is there more often than before (but
            // for an empty line after a `\r`).
            let times = |ends: &[&str], kind| ends.iter().filter(|end| **end == kind).count();
            for kind in ["\n", "\r\n"] {
                if usual(&before).unwrap_or("\n") != kind {
                    prop_assert!(times(&is, kind) <= times(&was, kind), "{file:?}");
                }
            }
        }

        /// Words changed in many places at once (Replace All, an agent's
        /// edits) leave every line its end, and lines added in many places
        /// leave the others theirs.
        #[test]
        fn changes_in_many_places_keep_the_other_lines(
            before in page(),
            lines in prop::collection::vec(any::<bool>(), 8),
        ) {
            let old = shown(&before);
            let changed = kept(&before, &old.replace("TP53", "KRAS"), Some(&before));
            prop_assert_eq!(ends_of(&before), ends_of(&changed));
            let mut now = String::new();
            let mut expected = Vec::new();
            for (i, line) in old.split_inclusive('\n').enumerate() {
                if lines.get(i) == Some(&true) {
                    now.push_str("new\n");
                    expected.push(usual(&before).unwrap_or("\n"));
                }
                now.push_str(line);
                expected.extend(ends_of(&before).get(i));
            }
            let file = kept(&before, &now, Some(&before));
            prop_assert_eq!(shown(&file), &*now);
            prop_assert_eq!(ends_of(&file), expected);
        }

        #[test]
        fn a_file_with_one_kind_of_line_end_keeps_one_kind(
            before in "(TP53|GAPDH|\n|```){0,4}\n(TP53|GAPDH|\n|```){0,4}",
            now in "(TP53|GAPDH|\n|```){0,8}",
        ) {
            let file = kept(&before.replace('\n', "\r\n"), &now, None);
            prop_assert_eq!(file, now.replace('\n', "\r\n"));
        }
    }
}
