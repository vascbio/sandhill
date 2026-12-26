//! Where a Quarto page's text has a picture (`![Volcano](figures/volcano.png)`):
//! a pure function of the text. Pictures are read as Pandoc reads them: in
//! the text, not in the YAML header, a fenced block, code between backticks
//! or an HTML comment; the caption may run over several lines and hold
//! brackets; the address may hold spaces and matched parentheses, stand
//! between `<` and `>`, and be followed by a title and by `{...}`, whose
//! `width` is read.

use crate::quarto_page::{attributes, shape};

/// A picture in the text.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// The line it ends on, from 0: it is shown under that one.
    pub line: u32,
    /// Its address as written, without what quotes it.
    pub address: String,
    /// What it shows, as written between the brackets.
    pub caption: String,
    /// The width asked for after it: `{width=50%}`.
    pub width: Option<Width>,
}

/// How wide a picture is asked to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Points(f32),
    /// So much of the page's width.
    Part(f32),
}

impl Width {
    /// The width `text` says, in the units Pandoc knows: `50%`, `300px`,
    /// `300`, `8cm`, `80mm`, `3in`.
    fn read(text: &str) -> Option<Width> {
        let digits = text.find(|c: char| !c.is_ascii_digit() && c != '.');
        let (number, unit) = text.split_at(digits.unwrap_or(text.len()));
        let number: f32 = number.parse().ok().filter(|n: &f32| *n > 0.0)?;
        Some(match unit.trim() {
            "%" => Width::Part(number / 100.0),
            "" | "px" => Width::Points(number),
            "in" | "inch" => Width::Points(number * 96.0),
            "cm" => Width::Points(number * 96.0 / 2.54),
            "mm" => Width::Points(number * 96.0 / 25.4),
            _ => return None,
        })
    }
}

/// The pictures of `text`, down the page.
pub fn find(text: &str) -> Vec<Picture> {
    let mut found = Vec::new();
    read(text, |paragraph, at| {
        let inside = paragraph.text[at..].strip_prefix("![")?;
        let (picture, end) = paragraph.picture(at + 2, inside)?;
        found.push(picture);
        Some(end)
    });
    found
}

/// Goes over the text of `text`, a paragraph at a time, outside code between
/// backticks and HTML comments: `take` is asked at each byte where something
/// may start, and says where what it took ends.
pub fn read(text: &str, mut take: impl FnMut(&Paragraph, usize) -> Option<usize>) {
    let mut comment = false;
    let mut paragraph = Paragraph::default();
    let mut last = None;
    for (line, source) in shape::prose(text) {
        // A fenced block parts what is before it from what is after.
        if source.trim().is_empty() || last.is_some_and(|last| last + 1 != line) {
            paragraph.read(&mut comment, &mut take);
        }
        paragraph.push(line, source);
        last = Some(line);
    }
    paragraph.read(&mut comment, &mut take);
}

/// Lines of text with no empty one between them.
#[derive(Default)]
pub struct Paragraph {
    pub text: String,
    /// Where each line starts in `text`, and which it is.
    lines: Vec<(usize, usize)>,
}

impl Paragraph {
    fn push(&mut self, line: usize, source: &str) {
        self.lines.push((self.text.len(), line));
        self.text.push_str(source);
        self.text.push('\n');
    }

    /// The line that holds byte `at`.
    pub fn line(&self, at: usize) -> u32 {
        self.place(at).0
    }

    /// The line that holds byte `at`, and the column there, as the editor
    /// counts it (UTF-16).
    pub fn place(&self, at: usize) -> (u32, u32) {
        let after = self.lines.partition_point(|(start, _)| *start <= at);
        let (start, line) = self.lines[after.max(1) - 1];
        let column = self.text[start..at].encode_utf16().count();
        (line as u32, column as u32)
    }

    /// Goes over it (see [`read`]) and starts the next paragraph.
    /// `comment`: an HTML comment is open before it, and then after it.
    fn read(
        &mut self,
        comment: &mut bool,
        take: &mut impl FnMut(&Paragraph, usize) -> Option<usize>,
    ) {
        let text = self.text.as_str();
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            if *comment {
                let Some(end) = rest.find("-->") else {
                    break;
                };
                *comment = false;
                at += end + 3;
            } else if rest.starts_with("<!--") {
                *comment = true;
                at += 4;
            } else if rest.starts_with('`') {
                at += code(rest);
            } else if let Some(end) = take(self, at) {
                at = end;
            } else {
                at += step(rest);
            }
        }
        self.text.clear();
        self.lines.clear();
    }

    /// The picture whose caption starts at byte `from`, where `inside` is,
    /// and the byte after it.
    fn picture(&self, from: usize, inside: &str) -> Option<(Picture, usize)> {
        let caption = closing(inside, '[', ']')?;
        let after = inside[caption + 1..].strip_prefix('(')?;
        let (address, end) = address(after)?;
        let asked = attributes::read(&after[end..]).map(|(asked, _)| asked);
        let end = from + caption + 2 + end;
        let picture = Picture {
            line: self.line(end - 1),
            address,
            caption: inside[..caption].to_string(),
            width: asked.and_then(|asked| Width::read(asked.get("width")?)),
        };
        (!picture.address.is_empty()).then_some((picture, end))
    }
}

/// How many bytes the character `text` starts with takes, with the one a
/// backslash quotes.
fn step(text: &str) -> usize {
    let mut chars = text.chars();
    let first = chars.next().map_or(0, char::len_utf8);
    match text.starts_with('\\') {
        true => first + chars.next().map_or(0, char::len_utf8),
        false => first,
    }
}

/// How many bytes the code between backticks `text` starts with takes; the
/// backticks alone when nothing closes them.
fn code(text: &str) -> usize {
    let ticks = text.len() - text.trim_start_matches('`').len();
    let mut at = ticks;
    while let Some(next) = text[at..].find('`') {
        at += next;
        let run = text[at..].len() - text[at..].trim_start_matches('`').len();
        at += run;
        if run == ticks {
            return at;
        }
    }
    ticks
}

/// Where in `text` the `close` is that closes an `open` before it.
pub fn closing(text: &str, open: char, close: char) -> Option<usize> {
    let (mut at, mut depth) = (0, 0);
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with(close) {
            if depth == 0 {
                return Some(at);
            }
            depth -= 1;
        } else if rest.starts_with(open) {
            depth += 1;
        }
        at += if rest.starts_with('`') {
            code(rest)
        } else {
            step(rest)
        };
    }
    None
}

/// The address after a picture's or link's `(`, and how many bytes it takes
/// with its title and the `)`.
pub fn address(text: &str) -> Option<(String, usize)> {
    let start = text.len() - text.trim_start().len();
    if let Some(quoted) = text[start..].strip_prefix('<') {
        let end = quoted.find(['>', '\n'])?;
        let after = quoted[end..].strip_prefix('>')?;
        return Some((quoted[..end].to_string(), start + end + 2 + ended(after)?));
    }
    let mut address = String::new();
    let (mut at, mut depth) = (start, 0);
    while at < text.len() {
        let rest = &text[at..];
        if let Some(end) = ended(rest).filter(|_| depth == 0) {
            return Some((address, at + end));
        }
        let next = rest.chars().next()?;
        match next {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        // A space in the address, as in a file's name; what a backslash
        // quotes stands for itself.
        let taken = match next.is_whitespace() {
            true => rest.len() - rest.trim_start().len(),
            false => step(rest),
        };
        let quoted = rest[..taken].strip_prefix('\\');
        let quoted = quoted.filter(|c| c.starts_with(|c: char| c.is_ascii_punctuation()));
        match next.is_whitespace() {
            true => address.push(' '),
            false => address.push_str(quoted.unwrap_or(&rest[..taken])),
        }
        at += taken;
    }
    None
}

/// How many bytes the end of a picture takes, when `text` starts with it: a
/// title after a space, when there is one, and the `)`.
fn ended(text: &str) -> Option<usize> {
    let title = text.trim_start();
    let quote = title.chars().next().filter(|c| matches!(c, '"' | '\''));
    let after = match quote {
        Some(quote) if title.len() < text.len() => {
            title[1 + closing(&title[1..], '\0', quote)?..][1..].trim_start()
        }
        _ => title,
    };
    after.strip_prefix(')').map(|rest| text.len() - rest.len())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn found(text: &str) -> Vec<(u32, String)> {
        let found = find(text).into_iter();
        found.map(|p| (p.line, p.address)).collect()
    }

    fn one(text: &str) -> Option<String> {
        let found = found(text);
        assert!(found.len() < 2, "{text}: {found:?}");
        found.into_iter().next().map(|(_, address)| address)
    }

    #[test]
    fn a_picture_is_under_the_line_it_ends_on() {
        let text = "---\ntitle: \"![](no.png)\"\n---\n\n# Airway\n\n![Volcano](figures/volcano.png)\n\nBoth: ![](a.png) and ![](b.png \"B\")\n![A long caption\nover two lines](c.png){width=60%}\n\n```{r}\n# ![](no.png)\n```\n![](d.png)\n";
        let expected = [
            (6, "figures/volcano.png"),
            (8, "a.png"),
            (8, "b.png"),
            (10, "c.png"),
            (15, "d.png"),
        ];
        assert_eq!(found(text), expected.map(|(n, a)| (n, a.to_string())));
        assert_eq!(find(text)[3].caption, "A long caption\nover two lines");
    }

    #[test]
    fn addresses_are_read_as_pandoc_reads_them() {
        for (text, address) in [
            ("![](my plot.png)", "my plot.png"),
            ("![](<my plot (1).png>)", "my plot (1).png"),
            ("![](<my plot.png> \"Title\")", "my plot.png"),
            ("![](plot(1).png)", "plot(1).png"),
            ("![](plot\\).png)", "plot).png"),
            ("![]( a.png )", "a.png"),
            ("![](a.png 'It is (B)')", "a.png"),
            ("![A [1] and `]`](a.png)", "a.png"),
            ("[![](a.png)](https://example.org)", "a.png"),
            (
                "![](https://example.org/a.png?b=(c))",
                "https://example.org/a.png?b=(c)",
            ),
            ("- a list\n    ![](a.png)", "a.png"),
        ] {
            assert_eq!(one(text).as_deref(), Some(address), "{text}");
        }
    }

    #[test]
    fn the_width_asked_for_is_read() {
        let points = |n: f32| Some(Width::Points(n));
        for (after, width) in [
            ("{width=50%}", Some(Width::Part(0.5))),
            ("{width=300px}", points(300.0)),
            ("{#fig-a .wide width=\"300\"}", points(300.0)),
            ("{width=2.5in}", points(240.0)),
            ("{width=2.54cm}", points(96.0)),
            ("{width=25.4mm}", points(96.0)),
            ("", None),
            (" {width=50%}", None),
            ("{height=50%}", None),
            ("{width=0}", None),
            ("{width=wide}", None),
            ("{width=1.2.3px}", None),
        ] {
            let found = find(&format!("![A \"b\"](a.png \"T\"){after}"));
            assert_eq!(found.len(), 1, "{after}");
            assert_eq!(found[0].width, width, "{after}");
        }
    }

    #[test]
    fn what_is_no_picture_is_left_alone() {
        for text in [
            "[a link](a.png)",
            "![no address]",
            "![]()",
            "![ref][a]",
            "![](a.png",
            "![](a.png\n\n)",
            "\\![](a.png)",
            "`![](a.png)`",
            "`` ` ![](a.png) ``",
            "<!-- ![](a.png) -->",
            "<!-- one\n\n![](a.png)\n\n-->",
            "```\n![](a.png)\n```",
        ] {
            assert_eq!(one(text), None, "{text}");
        }
        assert_eq!(one("`` ![](a.png)").as_deref(), Some("a.png"));
        assert_eq!(one("<!-- a --> ![](a.png)").as_deref(), Some("a.png"));
    }

    /// What a page is made of here: its text, and the address of the
    /// picture on its last line, when it has one.
    fn part() -> impl Strategy<Value = (String, Option<String>)> {
        let words = "[a-zA-Z é中,.]{0,20}";
        let name = "[a-zé中0-9][a-zé中0-9 _()%-]{0,12}[a-z0-9]"
            .prop_filter("matched", |name: &String| {
                let mut depth = 0;
                let ok = name.chars().all(|c| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth >= 0
                });
                ok && depth == 0 && !name.contains("  ")
            })
            .prop_map(|name| format!("{name}.png"));
        let title = prop_oneof![Just(""), Just(" \"A (title)\""), Just(" 'one'")];
        let after = prop_oneof![Just(""), Just("{width=50%}"), Just(" and more")];
        let caption = "[a-z ]{0,8}(\\[[a-z]{0,4}\\])?(\n[a-z]{1,8})?";
        let picture = (words, caption, name, title, after, any::<bool>()).prop_map(
            |(before, caption, name, title, after, quoted)| {
                let address = match quoted {
                    true => format!("<{name}>"),
                    false => name.clone(),
                };
                (
                    format!("{before}![{caption}]({address}{title}){after}"),
                    Some(name),
                )
            },
        );
        let none = prop_oneof![
            words.prop_map(String::from),
            Just("# A heading".to_string()),
            Just("```{r}\nplot(1)\n# ![](no.png)\n\n![](no.png)\n```".to_string()),
            Just("Code: `![](no.png)` here".to_string()),
            Just("<!-- ![](no.png)\n\n![](no.png) -->".to_string()),
            Just("[a link](no.png)".to_string()),
            Just(String::new()),
        ]
        .prop_map(|text| (text, None));
        prop_oneof![picture, none]
    }

    proptest! {
        /// Every picture is found once, under its own line, and nothing else
        /// is, whatever stands around it.
        #[test]
        fn pictures_are_found_where_they_are(
            parts in proptest::collection::vec((part(), 1usize..3), 0..12)
        ) {
            let (mut text, mut expected) = (String::new(), Vec::new());
            for ((part, address), blank) in parts {
                text.push_str(&part);
                if let Some(address) = address {
                    expected.push((text.matches('\n').count() as u32, address));
                }
                // A paragraph of its own.
                text.push_str(&"\n".repeat(blank + 1));
            }
            prop_assert_eq!(found(&text), expected);
        }

        /// Any text is read to its end, and a picture's line is one of it.
        #[test]
        fn any_text_is_read(text in "([!\\[\\]()<>`'\"\\\\ {}a-cé\n-]|!\\[|\\]\\(){0,60}") {
            for picture in find(&text) {
                let line = text.split('\n').nth(picture.line as usize);
                prop_assert!(line.is_some_and(|line| line.contains(')')));
                prop_assert!(!picture.address.is_empty());
            }
        }
    }
}
