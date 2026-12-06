//! Rainbow brackets for R and Python: `()`, `[]` and `{}` take a colour by
//! nesting depth, ignoring brackets inside strings and comments. The
//! scanning is `app/src/editor/rainbow.rs`'s, unchanged; the colours join
//! the syntax colours in `colour.rs`.

/// Larger texts get no bracket colours, as `bio_text` does.
pub const LIMIT: usize = 262_144;
/// At most this many brackets are coloured.
pub const MAX_MARKS: usize = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    R,
    Python,
}

/// One bracket: its byte offset, and its nesting depth, or `None` for a
/// closer that closes nothing open.
#[derive(Debug, PartialEq, Eq)]
pub struct Bracket {
    pub at: usize,
    pub depth: Option<usize>,
}

/// Past a string or backtick name opened by `quote` at `start`. Backslash
/// escapes the next byte. Python's single-quoted strings end at a line break.
fn skip_quoted(b: &[u8], start: usize, quote: u8, ends_at_line: bool) -> usize {
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'\n' if ends_at_line => return i,
            c if c == quote => return i + 1,
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// Past a Python triple-quoted string opened at `start`.
fn skip_triple(b: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start + 3;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 2;
            continue;
        }
        if b[i..].starts_with(&[quote; 3]) {
            return i + 3;
        }
        i += 1;
    }
    b.len()
}

/// Past a Python string, using the editor's grammar for f-strings. Quotes
/// inside an interpolation can have the same delimiter as the string.
fn skip_python_string(bytes: &[u8], quote_at: usize, tree: &tree_sitter::Tree) -> usize {
    let start = bytes[..quote_at]
        .iter()
        .rposition(|&c| !matches!(c, b'f' | b'F' | b'r' | b'R'))
        .map_or(0, |before| before + 1);
    let prefix = &bytes[start..quote_at];
    let formatted = matches!(
        prefix,
        [b'f' | b'F'] | [b'f' | b'F', b'r' | b'R'] | [b'r' | b'R', b'f' | b'F']
    ) && !start.checked_sub(1).is_some_and(|before| {
        let c = bytes[before];
        c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
    });
    if formatted
        && let Some(mut node) = tree
            .root_node()
            .descendant_for_byte_range(start, quote_at + 1)
    {
        while node.start_byte() == start {
            if node.kind() == "string" && !node.has_error() {
                return node.end_byte();
            }
            let Some(parent) = node.parent() else { break };
            node = parent;
        }
    }
    let quote = bytes[quote_at];
    if bytes[quote_at..].starts_with(&[quote; 3]) {
        skip_triple(bytes, quote_at, quote)
    } else {
        skip_quoted(bytes, quote_at, quote, true)
    }
}

fn r_name_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'.' || c == b'_' || c >= 0x80
}

/// Past an R raw string (`r"(…)"`, `R'---[…]---'`) whose quote is at
/// `quote_at`, or `None` when the text there is not one.
fn skip_r_raw(b: &[u8], quote_at: usize) -> Option<usize> {
    let prefix = quote_at.checked_sub(1)?;
    if !matches!(b[prefix], b'r' | b'R') || prefix.checked_sub(1).is_some_and(|i| r_name_byte(b[i]))
    {
        return None;
    }
    let quote = b[quote_at];
    let dashes = b[quote_at + 1..].iter().take_while(|&&c| c == b'-').count();
    let open_at = quote_at + 1 + dashes;
    let close = match b.get(open_at)? {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    let mut end = Vec::with_capacity(dashes + 2);
    end.push(close);
    end.extend(std::iter::repeat_n(b'-', dashes));
    end.push(quote);
    let body = open_at + 1;
    Some(
        b[body..]
            .windows(end.len())
            .position(|w| w == end.as_slice())
            .map_or(b.len(), |at| body + at + end.len()),
    )
}

/// Every bracket outside strings and comments, with its depth. A closer
/// takes the depth of the opener it closes; one that does not match the
/// innermost open bracket closes nothing and leaves it open.
pub fn brackets(text: &str, lang: Lang, tree: &tree_sitter::Tree) -> Vec<Bracket> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut open: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'#' => {
                i = b[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |n| i + n);
                continue;
            }
            b'"' | b'\'' => {
                i = match lang {
                    Lang::R => skip_r_raw(b, i).unwrap_or_else(|| skip_quoted(b, i, c, false)),
                    Lang::Python => skip_python_string(b, i, tree),
                };
                continue;
            }
            b'`' if lang == Lang::R => {
                i = skip_quoted(b, i, c, false);
                continue;
            }
            // R's `%in%`-style operators stay on one line.
            b'%' if lang == Lang::R => {
                if let Some(n) = b[i + 1..].iter().position(|&c| c == b'%' || c == b'\n')
                    && b[i + 1 + n] == b'%'
                {
                    i += n + 2;
                    continue;
                }
            }
            b'(' | b'[' | b'{' => {
                out.push(Bracket {
                    at: i,
                    depth: Some(open.len()),
                });
                open.push(c);
            }
            b')' | b']' | b'}' => {
                let opener = match c {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                let depth = if open.last() == Some(&opener) {
                    open.pop();
                    Some(open.len())
                } else {
                    None
                };
                out.push(Bracket { at: i, depth });
            }
            _ => {}
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Bracket, Lang};

    fn brackets(text: &str, lang: Lang) -> Vec<Bracket> {
        let mut parser = tree_sitter::Parser::new();
        let language = match lang {
            Lang::R => tree_sitter_r::LANGUAGE,
            Lang::Python => tree_sitter_python::LANGUAGE,
        };
        parser.set_language(&language.into()).unwrap();
        super::brackets(text, lang, &parser.parse(text, None).unwrap())
    }

    /// The depths of the brackets, in order, as text: digits for depths,
    /// `x` for a closer that closes nothing.
    fn depths(text: &str, lang: Lang) -> String {
        brackets(text, lang)
            .iter()
            .map(|Bracket { depth, .. }| depth.map_or('x', |d| char::from(b'0' + d as u8)))
            .collect()
    }

    #[test]
    fn pairs_share_their_depth() {
        assert_eq!(depths("f(x[1], {g(2)})", Lang::R), "01112210");
        let marks = brackets("a(b)", Lang::Python);
        assert_eq!(marks.iter().map(|m| m.at).collect::<Vec<_>>(), [1, 3]);
    }

    #[test]
    fn unmatched_closers_close_nothing() {
        assert_eq!(depths(")(]", Lang::R), "x0x");
        // A wrong closer leaves the open bracket for its real closer.
        assert_eq!(depths("f(x])", Lang::Python), "0x0");
        assert_eq!(depths("((", Lang::R), "01");
    }

    #[test]
    fn strings_and_comments_hide_brackets() {
        assert_eq!(depths("f(\"(\", '[') # ) {\ng()", Lang::R), "0000");
        assert_eq!(depths("f(\"a\\\"(\")", Lang::R), "00");
        assert_eq!(depths("`a(b`(1)", Lang::R), "00");
        assert_eq!(depths("x %in% y; a %)% b; 5 %% (2)", Lang::R), "00");
        assert_eq!(depths("s = '(' # (\nf(\"[\")", Lang::Python), "00");
    }

    #[test]
    fn r_raw_strings_end_at_their_own_delimiter() {
        assert_eq!(depths(r#"f(r"(a")b)", 1)"#, Lang::R), "00");
        assert_eq!(depths(r#"f(R'--[x]-'y]--', 1)"#, Lang::R), "00");
        assert_eq!(depths(r#"r"{(}"(1)"#, Lang::R), "00");
        // `r` ending a longer name is not a raw-string prefix.
        assert_eq!(depths(r#"var"(" )"#, Lang::R), "x");
    }

    #[test]
    fn python_triple_quotes_span_lines() {
        assert_eq!(depths("f(\"\"\"\n(\n\"\"\")[0]", Lang::Python), "0000");
        assert_eq!(depths("'''a ' ( '''(1)", Lang::Python), "00");
        // An unclosed single-quoted string ends at its line.
        assert_eq!(depths("s = '(\nf(1)", Lang::Python), "00");
    }

    #[test]
    fn python_f_string_quotes_do_not_change_following_bracket_depths() {
        let text = "label = f\"{TP53}{\"(\" if paired else \"\"}\"\nprint(GAPDH[0])";
        let after_string = text.find("print").unwrap();
        assert!(
            brackets(text, Lang::Python)
                .iter()
                .all(|mark| mark.at >= after_string)
        );
        assert_eq!(depths(text, Lang::Python), "0110");
    }

    mod pairs {
        //! Each closing bracket's colour is its opening bracket's, at the
        //! depth still open (`docs/design/property-tests-plan.md`, section
        //! 3.6): checked against bracket trees whose depths are known, with
        //! strings, comments and stray closers put in.
        use super::*;
        use proptest::prelude::*;

        #[derive(Debug, Clone)]
        enum Piece {
            Text(&'static str),
            Group(u8, Vec<Piece>),
            /// A string or comment holding brackets, which count for nothing.
            Hidden,
            /// A closer that matches no open bracket here.
            Stray,
        }

        fn piece() -> impl Strategy<Value = Piece> {
            let leaf = prop_oneof![
                4 => prop::sample::select(vec!["x", " ", "\n", "TP53", "1", ", "]).prop_map(Piece::Text),
                1 => Just(Piece::Hidden),
                1 => Just(Piece::Stray),
            ];
            leaf.prop_recursive(4, 32, 4, |inner| {
                (
                    prop::sample::select(vec![b'(', b'[', b'{']),
                    prop::collection::vec(inner, 0..4),
                )
                    .prop_map(|(open, inside)| Piece::Group(open, inside))
            })
        }

        fn close(open: u8) -> u8 {
            match open {
                b'(' => b')',
                b'[' => b']',
                _ => b'}',
            }
        }

        /// Writes the pieces, noting where each counted bracket is and the
        /// depth it should show (`None` for a stray closer).
        fn write(
            pieces: &[Piece],
            lang: Lang,
            open: &mut Vec<u8>,
            text: &mut String,
            marks: &mut Vec<Bracket>,
            hidden: &mut usize,
        ) {
            for piece in pieces {
                match piece {
                    Piece::Text(t) => text.push_str(t),
                    Piece::Group(o, inside) => {
                        marks.push(Bracket {
                            at: text.len(),
                            depth: Some(open.len()),
                        });
                        text.push(char::from(*o));
                        open.push(*o);
                        write(inside, lang, open, text, marks, hidden);
                        open.pop();
                        marks.push(Bracket {
                            at: text.len(),
                            depth: Some(open.len()),
                        });
                        text.push(char::from(close(*o)));
                    }
                    Piece::Hidden => {
                        let forms: &[&str] = match lang {
                            Lang::R => {
                                &["\"([\"", "'{)'", "`a(b`", "# ( ]\n", "r\"(])\"", "x %(% y"]
                            }
                            Lang::Python => {
                                &["\"([\"", "'{)'", "# ( ]\n", "\"\"\"\n(\n\"\"\"", "'''])'''"]
                            }
                        };
                        text.push(' ');
                        text.push_str(forms[*hidden % forms.len()]);
                        text.push(' ');
                        *hidden += 1;
                    }
                    Piece::Stray => {
                        // A closer of a kind other than the innermost open one.
                        let stray = b")]}"
                            .iter()
                            .copied()
                            .find(|c| open.last().is_none_or(|o| close(*o) != *c))
                            .unwrap();
                        marks.push(Bracket {
                            at: text.len(),
                            depth: None,
                        });
                        text.push(char::from(stray));
                    }
                }
            }
        }

        proptest! {
            #[test]
            fn each_closer_shows_its_openers_depth(
                pieces in prop::collection::vec(piece(), 0..6),
                python in any::<bool>(),
            ) {
                let lang = if python { Lang::Python } else { Lang::R };
                let (mut text, mut marks, mut open, mut hidden) = (String::new(), Vec::new(), Vec::new(), 0);
                write(&pieces, lang, &mut open, &mut text, &mut marks, &mut hidden);
                prop_assert_eq!(brackets(&text, lang), marks, "{:?}", text);
            }
        }
    }
}
