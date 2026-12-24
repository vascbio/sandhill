//! The line ends of a Quarto page: its editor holds every one as `\n`, and
//! the file keeps those it has, byte for byte. Only lines typed or changed
//! get an end here: that of the line before them. The daemon writes an
//! agent's edit of a page no window has open the same way (`cells`).

use std::borrow::Cow;

/// `text` as the editor shows it: `\r\n` and `\r` as `\n`.
pub fn shown(text: &str) -> Cow<'_, str> {
    if !text.contains('\r') {
        return text.into();
    }
    text.replace("\r\n", "\n").replace('\r', "\n").into()
}

/// The page's text as its file has it: `now`, the editor's, with the line
/// ends of `before` (what it was before this change) outside the change.
/// Back to what was last `saved`, it is that text exactly.
pub fn kept(before: &str, now: &str, saved: Option<&str>) -> String {
    if !before.contains('\r') && !saved.is_some_and(|saved| saved.contains('\r')) {
        return now.to_owned();
    }
    if let Some(saved) = saved.filter(|saved| shown(saved) == now) {
        return saved.to_owned();
    }
    let old = lines(before);
    let new: Vec<&str> = now.split_inclusive('\n').collect();
    let same = |(old, new): &(&(&str, &str), &&str)| {
        old.0 == new.trim_end_matches('\n') && old.1.is_empty() != new.ends_with('\n')
    };
    let start = old.iter().zip(&new).take_while(same).count();
    let most = old.len().min(new.len()) - start;
    let (old_rest, new_rest) = (old.iter().rev(), new.iter().rev());
    let end = old_rest.zip(new_rest).take(most).take_while(same).count();
    let mut out = String::with_capacity(before.len().max(now.len()) + 16);
    let mut last = old.first().map_or("\n", |line| line.1);
    for (i, line) in new.iter().enumerate() {
        out.push_str(line.trim_end_matches('\n'));
        if !line.ends_with('\n') {
            continue;
        }
        if i < start {
            last = old[i].1;
        } else if i >= new.len() - end {
            last = old[old.len() - (new.len() - i)].1;
        }
        out.push_str(if last.is_empty() { "\n" } else { last });
    }
    out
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

/// Each line of `text` and its end, the last one's empty.
fn lines(text: &str) -> Vec<(&str, &str)> {
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['\n', '\r']) {
        let end = if rest[at..].starts_with("\r\n") { 2 } else { 1 };
        lines.push((&rest[..at], &rest[at..at + end]));
        rest = &rest[at + end..];
    }
    if !rest.is_empty() {
        lines.push((rest, ""));
    }
    lines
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

    proptest! {
        /// The file holds what the editor shows, whatever was typed where,
        /// and its lines before and after the change are as they were.
        #[test]
        fn only_the_lines_changed_get_new_ends(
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
            let (was, is) = (lines(&before), lines(&file));
            prop_assert_eq!(&was[..first], &is[..first]);
            // The line the change ends in keeps its end; those after it,
            // everything.
            if rest > 0 {
                let tail = |lines: &[(&str, &str)]| -> Vec<String> {
                    let ended = lines.iter().filter(|line| !line.1.is_empty());
                    let ends: Vec<String> = ended.map(|line| line.1.to_owned()).collect();
                    ends[ends.len() - rest + 1..].to_vec()
                };
                prop_assert_eq!(tail(&was), tail(&is));
            }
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
