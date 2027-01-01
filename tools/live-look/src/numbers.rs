//! The numbers in a file of the look: where each stands, and which of them
//! can change while Sandhill runs.

use std::collections::HashSet;
use std::ops::Range;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

/// What is wrong with a file, and on which line (from 1).
#[derive(Debug, PartialEq)]
pub struct Wrong {
    pub line: usize,
    pub why: String,
}

fn wrong<T>(line: usize, why: impl Into<String>) -> Result<T, Wrong> {
    let why = why.into();
    Err(Wrong { line, why })
}

/// A number as written, its minus sign included.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    pub line: usize,
    pub at: Range<usize>,
    pub text: String,
    /// It is read each time something is drawn, so that it can change.
    pub live: bool,
}

/// One named value (`const NAME: T = …`) that is made a place in memory.
#[derive(Debug)]
pub struct Named {
    pub name: String,
    /// Where the item starts, after its comments.
    pub start: usize,
    /// The word `const`.
    pub word: Range<usize>,
    /// What it is set to.
    pub value: Range<usize>,
}

/// A file of the look.
#[derive(Debug)]
pub struct File {
    pub numbers: Vec<Number>,
    pub named: Vec<Named>,
    /// The files it takes in (`mod name;`).
    pub mods: Vec<String>,
    /// Everything but the numbers and the comments, each with its line: two
    /// files with the same rest differ in numbers alone.
    rest: Vec<(String, usize)>,
}

const NUMBER: &str = "a number";

impl File {
    pub fn read(text: &str) -> Result<File, Wrong> {
        let tokens: TokenStream = match text.parse() {
            Ok(tokens) => tokens,
            Err(err) => {
                let err: proc_macro2::LexError = err;
                return wrong(
                    err.span().start().line,
                    "this isn't Rust: a bracket or a quote is missing",
                );
            }
        };
        let mut file = File {
            numbers: Vec::new(),
            named: Vec::new(),
            mods: Vec::new(),
            rest: Vec::new(),
        };
        file.take(tokens)?;
        let whole = match syn::parse_file(text) {
            Ok(whole) => whole,
            Err(err) => return wrong(err.span().start().line, format!("this isn't Rust: {err}")),
        };
        let mut finder = Finder::default();
        finder.visit_file(&whole);
        for number in &mut file.numbers {
            number.live = finder.live.contains(&number.at.end);
        }
        file.named = finder.named;
        file.mods = finder.mods;
        Ok(file)
    }

    fn take(&mut self, tokens: TokenStream) -> Result<(), Wrong> {
        let mut tokens = tokens.into_iter().peekable();
        // A minus here is a number's own: nothing stands before it that it
        // could be taken from.
        let mut fresh = true;
        while let Some(token) = tokens.next() {
            let line = token.span().start().line;
            match token {
                TokenTree::Punct(p) if p.as_char() == '#' && is_comment(tokens.clone()) => {
                    tokens.next_if(|t| matches!(t, TokenTree::Punct(_)));
                    tokens.next();
                }
                TokenTree::Punct(p) => {
                    let minus = (p.as_char() == '-' && fresh)
                        .then(|| tokens.next_if(is_number))
                        .flatten();
                    if let Some(number) = minus {
                        self.number(
                            p.span().byte_range().start,
                            line,
                            &format!("-{number}"),
                            &number,
                        )?;
                        fresh = false;
                    } else {
                        self.rest.push((p.to_string(), line));
                        fresh = p.as_char() != '?';
                    }
                }
                TokenTree::Group(group) => {
                    let (open, close) = match group.delimiter() {
                        Delimiter::Parenthesis => ("(", ")"),
                        Delimiter::Brace => ("{", "}"),
                        Delimiter::Bracket => ("[", "]"),
                        Delimiter::None => ("", ""),
                    };
                    self.rest.push((open.into(), line));
                    self.take(group.stream())?;
                    self.rest
                        .push((close.into(), group.span_close().start().line));
                    fresh = false;
                }
                TokenTree::Literal(ref l) if is_number(&token) => {
                    self.number(l.span().byte_range().start, line, &l.to_string(), &token)?;
                    fresh = false;
                }
                other => {
                    let word = other.to_string();
                    fresh = word == "return";
                    self.rest.push((word, line));
                }
            }
        }
        Ok(())
    }

    fn number(
        &mut self,
        start: usize,
        line: usize,
        text: &str,
        token: &TokenTree,
    ) -> Result<(), Wrong> {
        if value_of(text).is_none() {
            return wrong(line, format!("{text} isn't a number"));
        }
        self.rest.push((NUMBER.into(), line));
        self.numbers.push(Number {
            line,
            at: start..token.span().byte_range().end,
            text: text.to_string(),
            live: false,
        });
        Ok(())
    }

    /// The numbers of `edited` that differ from this file's, by their place
    /// among this file's numbers; or what in it can't be shown.
    pub fn changed(&self, edited: &File) -> Result<Vec<(usize, f64)>, Wrong> {
        let more = || {
            (
                String::new(),
                edited.rest.last().map_or(1, |(_, line)| *line),
            )
        };
        let pairs = self.rest.len().max(edited.rest.len());
        for at in 0..pairs {
            let (is, line) = edited.rest.get(at).cloned().unwrap_or_else(more);
            let was = self.rest.get(at).map(|(was, _)| was.as_str());
            if was != Some(is.as_str()) {
                let why = match was {
                    Some(NUMBER) => format!("a number is meant to be here, not {is}"),
                    _ => "more than a number changed here: build again to see it".to_string(),
                };
                return wrong(line, why);
            }
        }
        let mut changed = Vec::new();
        for (at, (was, is)) in self.numbers.iter().zip(&edited.numbers).enumerate() {
            if was.text == is.text {
                continue;
            }
            if !was.live {
                return wrong(
                    is.line,
                    format!(
                        "{} is only read as Sandhill is built: build again to see {}",
                        was.text, is.text
                    ),
                );
            }
            changed.push((at, fits(was, is)?));
        }
        Ok(changed)
    }
}

/// The value of `is` where `was` stands, if the code would take it there.
fn fits(was: &Number, is: &Number) -> Result<f64, Wrong> {
    let text = &is.text;
    if is_colour(&was.text) {
        if !is_colour(text) {
            return wrong(
                is.line,
                format!(
                    "{text} isn't a colour: write 0x and six digits, as {}",
                    was.text
                ),
            );
        }
    } else if text.bytes().all(|b| b.is_ascii_digit()) {
        return wrong(
            is.line,
            format!("write {text}.0: this number needs its decimal point"),
        );
    } else if is_colour(text) || !text.contains(['.', 'e', 'E']) {
        return wrong(
            is.line,
            format!("write {} with a decimal point, as {}", text, was.text),
        );
    }
    match value_of(text) {
        Some(value) if (value as f32).is_finite() => Ok(value),
        _ => wrong(is.line, format!("{text} is too large")),
    }
}

/// `0xRRGGBB`.
fn is_colour(text: &str) -> bool {
    text.strip_prefix("0x")
        .is_some_and(|digits| digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()))
}

/// What `text`, a number as Rust writes it, comes to.
pub fn value_of(text: &str) -> Option<f64> {
    let plain = text.replace('_', "");
    let (sign, digits) = match plain.strip_prefix('-') {
        Some(digits) => (-1.0, digits),
        None => (1.0, plain.as_str()),
    };
    for (prefix, base) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = digits.strip_prefix(prefix) {
            return u64::from_str_radix(digits, base)
                .ok()
                .map(|n| sign * n as f64);
        }
    }
    let end = digits.find(['f', 'u', 'i']).unwrap_or(digits.len());
    let (digits, kind) = digits.split_at(end);
    let kinds = [
        "", "f32", "f64", "u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize",
    ];
    let begins = digits.starts_with(|c: char| c.is_ascii_digit());
    (begins && kinds.contains(&kind))
        .then(|| digits.parse::<f64>().ok().map(|n| sign * n))
        .flatten()
}

fn is_number(token: &TokenTree) -> bool {
    matches!(token, TokenTree::Literal(l) if l.to_string().starts_with(|c: char| c.is_ascii_digit()))
}

/// Whether what follows a `#` is a doc comment, as the compiler sees one.
fn is_comment(mut after: impl Iterator<Item = TokenTree>) -> bool {
    let mut next = after.next();
    if matches!(&next, Some(TokenTree::Punct(p)) if p.as_char() == '!') {
        next = after.next();
    }
    let Some(TokenTree::Group(group)) = next else {
        return false;
    };
    matches!(group.stream().into_iter().next(), Some(TokenTree::Ident(word)) if word == "doc")
}

/// Finds the numbers that are read each time something is drawn: the decimal
/// ones and the colours in what functions do and in the named values. The
/// others (a pattern, a length, a count, a test) stay as built.
#[derive(Default)]
struct Finder {
    /// Where each ends.
    live: HashSet<usize>,
    named: Vec<Named>,
    mods: Vec<String>,
    /// How many functions and modules deep.
    inside: usize,
}

impl Finder {
    fn within(&mut self, go: impl FnOnce(&mut Self)) {
        self.inside += 1;
        go(self);
        self.inside -= 1;
    }
}

fn for_tests(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("test")
            || a.path().is_ident("cfg")
                && a.parse_args::<syn::Path>()
                    .is_ok_and(|p| p.is_ident("test"))
    })
}

/// A type made of decimal numbers and colours alone.
fn of_numbers(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Path(p) => p.path.segments.last().is_some_and(|s| {
            ["f32", "f64", "u32", "AdaptiveColor"]
                .iter()
                .any(|name| s.ident == name)
        }),
        syn::Type::Tuple(t) => !t.elems.is_empty() && t.elems.iter().all(of_numbers),
        syn::Type::Array(a) => of_numbers(&a.elem),
        _ => false,
    }
}

impl<'a> Visit<'a> for Finder {
    fn visit_item(&mut self, item: &'a syn::Item) {
        let attrs = match item {
            syn::Item::Mod(m) => &m.attrs,
            syn::Item::Fn(f) => &f.attrs,
            syn::Item::Impl(i) => &i.attrs,
            syn::Item::Const(c) => &c.attrs,
            _ => &Vec::new(),
        };
        if !for_tests(attrs) {
            visit::visit_item(self, item);
        }
    }

    fn visit_item_mod(&mut self, m: &'a syn::ItemMod) {
        match &m.content {
            None => self.mods.push(m.ident.to_string()),
            Some(_) => self.within(|f| visit::visit_item_mod(f, m)),
        }
    }

    fn visit_item_const(&mut self, c: &'a syn::ItemConst) {
        if self.inside > 0 || !of_numbers(&c.ty) {
            return;
        }
        let word = c.const_token.span().byte_range();
        let start = match &c.vis {
            syn::Visibility::Inherited => word.start,
            vis => vis.span().byte_range().start,
        };
        self.named.push(Named {
            name: c.ident.to_string(),
            start,
            word,
            value: c.expr.span().byte_range(),
        });
        self.visit_expr(&c.expr);
    }

    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        if f.sig.constness.is_none() {
            self.within(|this| this.visit_block(&f.block));
        }
    }

    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        if f.sig.constness.is_none() && !for_tests(&f.attrs) {
            self.within(|this| this.visit_block(&f.block));
        }
    }

    fn visit_expr_lit(&mut self, e: &'a syn::ExprLit) {
        let live = match &e.lit {
            syn::Lit::Float(_) => true,
            syn::Lit::Int(n) => is_colour(&n.token().to_string()),
            _ => false,
        };
        if live {
            self.live.insert(e.lit.span().byte_range().end);
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        // What a list (`vec![…]`) holds is drawn as what stands outside one.
        let list = syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
        if m.path.is_ident("vec")
            && let Ok(items) = m.parse_body_with(list)
        {
            // Visited as if it stood in the file, where it does.
            let mut within = Finder::default();
            for item in &items {
                within.visit_expr(item);
            }
            self.live.extend(within.live);
        }
    }

    fn visit_expr_repeat(&mut self, e: &'a syn::ExprRepeat) {
        self.visit_expr(&e.expr);
    }

    fn visit_item_static(&mut self, _: &'a syn::ItemStatic) {}
    fn visit_impl_item_const(&mut self, _: &'a syn::ImplItemConst) {}
    fn visit_expr_const(&mut self, _: &'a syn::ExprConst) {}
    fn visit_pat(&mut self, _: &'a syn::Pat) {}
    fn visit_type(&mut self, _: &'a syn::Type) {}
    fn visit_attribute(&mut self, _: &'a syn::Attribute) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const LOOK: &str = "\
/// Corners, 12 since 2026-11-26.
pub const RADIUS: f32 = 12.0;
pub const LINE: (u32, u32) = (0x000000, 0xFFFFFF);
const SHOWN: usize = 3;

/// Its shadow.
fn shadows(dark: bool) -> Vec<Shadow> {
    if dark { return vec![layer(hex(0x0A0A0A), -2.0, 0.5)]; }
    vec![layer(hex(0x000000), 12.0 - 1.0, 32.0)]
}

#[cfg(test)]
mod tests {
    fn old() -> f32 { 4.0 }
}
";

    fn read(text: &str) -> File {
        File::read(text).unwrap()
    }

    /// What `edited` changes, or its first mistake as `line: why`.
    fn changes(edited: &str) -> Result<Vec<f64>, String> {
        let edited = File::read(edited);
        let changed = edited.and_then(|edited| read(LOOK).changed(&edited));
        match changed {
            Ok(changed) => Ok(changed.into_iter().map(|(_, value)| value).collect()),
            Err(wrong) => Err(format!("{}: {}", wrong.line, wrong.why)),
        }
    }

    #[test]
    fn sizes_and_colours_can_change_and_counts_and_tests_stay() {
        let file = read(LOOK);
        let live = |live: bool| {
            let all = file.numbers.iter().filter(move |n| n.live == live);
            all.map(|n| n.text.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(
            live(true),
            [
                "12.0", "0x000000", "0xFFFFFF", "0x0A0A0A", "-2.0", "0.5", "0x000000", "12.0",
                "1.0", "32.0"
            ]
        );
        assert_eq!(live(false), ["3", "4.0"]);
        let named: Vec<_> = file.named.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(named, ["RADIUS", "LINE"]);
    }

    #[test]
    fn a_changed_number_is_found_and_a_comment_is_not_one() {
        assert_eq!(changes(LOOK), Ok(vec![]));
        let edited = LOOK
            .replace("RADIUS: f32 = 12.0", "RADIUS: f32 = 2.5")
            .replace("0xFFFFFF", "0x2C2C2C")
            .replace("-2.0", "2.0")
            .replace("32.0", "-32.0")
            .replace("Corners, 12 since", "// Tried 2 and\n/// 3 since");
        assert_eq!(changes(&edited), Ok(vec![2.5, 2894892.0, 2.0, -32.0]));
    }

    #[test]
    fn a_mistake_is_told_with_its_line() {
        for (from, to, said) in [
            (
                "= 12.0",
                "= 13",
                "2: write 13.0: this number needs its decimal point",
            ),
            ("= 12.0", "= 1e", "2: 1e isn't a number"),
            (
                "= 12.0",
                "= twelve",
                "2: a number is meant to be here, not twelve",
            ),
            ("= 12.0", "= 9e99", "2: 9e99 is too large"),
            (
                "= 12.0",
                "= 0x0000FF",
                "2: write 0x0000FF with a decimal point, as 12.0",
            ),
            ("0xFFFFFF", "0xFFFFGG", "3: 0xFFFFGG isn't a number"),
            (
                "0xFFFFFF",
                "0xFFF",
                "3: 0xFFF isn't a colour: write 0x and six digits, as 0xFFFFFF",
            ),
            (
                "usize = 3",
                "usize = 4",
                "4: 3 is only read as Sandhill is built: build again to see 4",
            ),
            (
                "12.0 - 1.0",
                "12.0 + 1.0",
                "9: more than a number changed here: build again to see it",
            ),
        ] {
            let edited = LOOK.replacen(from, to, 1);
            assert_ne!(edited, LOOK, "{from}");
            assert_eq!(changes(&edited), Err(said.to_string()), "{to}");
        }
        for (from, to) in [("32.0)", "32.0"), ("= 12.0;", "= ;")] {
            let said = changes(&LOOK.replacen(from, to, 1)).unwrap_err();
            assert!(said.contains(": this isn't Rust"), "{said}");
        }
    }

    proptest! {
        /// Whatever is in the copy, it is read or refused with a line of it.
        #[test]
        fn no_copy_stops_the_tool(at in 0..LOOK.len(), cut in 0..12usize, put in "[-0-9a-fxX.(){}\"'/,; é]{0,6}") {
            let end = (at + cut).min(LOOK.len());
            let edited = format!("{}{put}{}", &LOOK[..at], &LOOK[end..]);
            let lines = edited.lines().count().max(1);
            if let Err(wrong) = File::read(&edited).and_then(|file| read(LOOK).changed(&file)) {
                prop_assert!((1..=lines + 1).contains(&wrong.line), "{wrong:?}");
            }
        }

        /// A number comes back as it was written.
        #[test]
        fn a_size_is_read_as_written(size in -999.0f32..999.0) {
            let edited = LOOK.replacen("= 12.0", &format!("= {size:?}"), 1);
            let changed = changes(&edited).unwrap().into_iter().map(|v| v as f32);
            prop_assert_eq!(changed.collect::<Vec<_>>(), [size]);
        }
    }
}
