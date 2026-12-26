//! How large a chunk asks its plots to be, in inches. Three places say it, and
//! each side of a plot is what the first of them to name it says, as when
//! Quarto renders the document: the chunk's own options; what a chunk that ran
//! gave knitr's `opts_chunk$set`; and the document's header, whose sizes are
//! knitr's defaults (or Matplotlib's) as the rendering starts, before any
//! chunk runs (`rmd/execute.R` and `jupyter/lang/python/setup.py` of Quarto
//! 1.11).

use serde_yaml_ng::Value;

use super::{Chunk, engine, front_matter_end, open_fence};

/// The largest side a plot is asked for, in inches, as `ggsave` has it.
const MOST_INCHES: f64 = 50.0;

/// The size that a run asks its plots to have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub width: f64,
    pub height: f64,
    /// It is the whole document's: the chunk itself asks for none.
    pub whole: bool,
}

/// What one place says of a plot's size. `asp` is the height as so much of
/// the width.
#[derive(Clone, Copy, Default, PartialEq)]
struct Sizes {
    width: Option<f64>,
    height: Option<f64>,
    asp: Option<f64>,
}

impl Sizes {
    /// The option `key`, in Quarto's writing or knitr's. One that is no
    /// number is left out.
    fn take(&mut self, key: &str, value: Option<f64>) {
        let side = match key.trim().replace('-', ".").as_str() {
            "fig.width" => &mut self.width,
            "fig.height" => &mut self.height,
            "fig.asp" => &mut self.asp,
            _ => return,
        };
        *side = value.filter(|n| *n > 0.0 && *n <= MOST_INCHES);
    }

    /// Options written as R's arguments are.
    fn take_all(&mut self, options: &str) {
        for (key, value) in arguments(options) {
            self.take(key, number(value));
        }
    }

    /// These, and what `under` says of the sides they don't name.
    fn over(self, under: Sizes) -> Sizes {
        Sizes {
            width: self.width.or(under.width),
            height: self.height.or(under.height),
            asp: self.asp.or(under.asp),
        }
    }
}

/// The size that the options of `chunk`, one of the document `text`, ask its
/// plots to have. `ran` is code of the document that ran before it in the
/// same session, for what it gave knitr's `opts_chunk$set`. One side alone
/// goes with Quarto's own 7 by 5. None when nothing says any.
pub fn figure_size(text: &str, chunk: &Chunk, ran: &[String]) -> Option<Asked> {
    let own = own(text, chunk);
    let header = header(text);
    let mut all = own;
    if by_knitr(&header) {
        for code in ran.iter().rev() {
            all = all.over(set_for_all(code));
        }
    }
    let all = all.over(of_header(&header));
    all.width.or(all.height).or(all.asp)?;
    let width = all.width.unwrap_or(7.0);
    // knitr's `fig.asp` wins over a height, wherever that is written.
    let height = all.asp.map(|asp| width * asp).or(all.height);
    Some(Asked {
        width,
        height: height.unwrap_or(5.0).min(MOST_INCHES),
        whole: own == Sizes::default(),
    })
}

/// `#| fig-width: 5` under the fence, or `fig.width=5` in it as knitr's are.
fn own(text: &str, chunk: &Chunk) -> Sizes {
    let mut sizes = Sizes::default();
    let fence = text.get(chunk.from..chunk.code_from).unwrap_or_default();
    let options = open_fence(fence.trim_end_matches(['\r', '\n'])).and_then(|(_, i)| engine(i));
    sizes.take_all(options.map_or("", |(_, rest)| rest));
    let mut lines = chunk.code.lines().map(str::trim_start);
    while let Some(option) = lines.next().and_then(|line| line.strip_prefix("#|")) {
        match option.split_once(':').filter(|(key, _)| !key.contains('=')) {
            Some((key, value)) => sizes.take(key, number(value)),
            None => sizes.take_all(option),
        }
    }
    sizes
}

/// The document's YAML header, null without one that can be read.
fn header(text: &str) -> Value {
    let lines = front_matter_end(text).map_or(0, |end| end - 2);
    let yaml: Vec<&str> = text.lines().skip(1).take(lines).collect();
    serde_yaml_ng::from_str(&yaml.join("\n")).unwrap_or_default()
}

/// Whether Quarto gives the chunks to knitr: not where the header names
/// Jupyter.
fn by_knitr(header: &Value) -> bool {
    header.get("jupyter").is_none()
        && header.get("engine").and_then(Value::as_str) != Some("jupyter")
}

/// `fig-width: 6` in the header, or under its `execute:`. A format's own win
/// over the document's: HTML's, as a page is what Sandhill shows.
fn of_header(header: &Value) -> Sizes {
    let html = header.get("format").and_then(|formats| formats.get("html"));
    let mut all = Sizes::default();
    for options in [html, Some(header)].into_iter().flatten() {
        for options in [Some(options), options.get("execute")]
            .into_iter()
            .flatten()
        {
            let mut sizes = Sizes::default();
            for key in ["fig-width", "fig-height", "fig-asp"] {
                sizes.take(key, options.get(key).and_then(Value::as_f64));
            }
            all = all.over(sizes);
        }
    }
    all
}

/// What `code` gives knitr's `opts_chunk$set`, for the chunks after it.
fn set_for_all(code: &str) -> Sizes {
    let mut sizes = Sizes::default();
    let code = plain(code);
    for (at, call) in code.match_indices("opts_chunk$set(") {
        if code[..at].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.')) {
            continue;
        }
        let options = &code[at + call.len()..];
        let mut depth = 1;
        let end = options.find(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            depth == 0
        });
        sizes.take_all(&options[..end.unwrap_or(options.len())]);
    }
    sizes
}

/// R code without its comments and what its strings hold.
fn plain(code: &str) -> String {
    let (mut kept, mut chars) = (String::with_capacity(code.len()), code.chars());
    while let Some(c) = chars.next() {
        match c {
            '#' => {
                chars.find(|c| *c == '\n');
                kept.push('\n');
            }
            '"' | '\'' => {
                kept.push(c);
                while let Some(inside) = chars.next().filter(|inside| *inside != c) {
                    if inside == '\\' {
                        chars.next();
                    }
                }
                kept.push(c);
            }
            c => kept.push(c),
        }
    }
    kept
}

/// Options written as R's arguments are, `fig.cap="A, b", fig.width=5`: the
/// name and value of each that has both.
fn arguments(options: &str) -> impl Iterator<Item = (&str, &str)> {
    let (mut quote, mut depth) = (None, 0);
    options
        .split(move |c| {
            match (quote, c) {
                (Some(open), _) => quote = Some(open).filter(|open| *open != c),
                (None, '"' | '\'') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => depth -= 1,
                _ => {}
            }
            c == ',' && quote.is_none() && depth <= 0
        })
        .filter_map(|part| part.split_once('='))
}

/// The number an option is written as, before a comment.
fn number(value: &str) -> Option<f64> {
    value.split('#').next()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::super::parse_chunks;
    use super::*;

    /// What the first chunk of `text` asks for, after `ran`: its width and
    /// height, and whether they are the whole document's.
    fn asked(text: &str, ran: &[&str]) -> Option<(f64, f64, bool)> {
        let ran: Vec<String> = ran.iter().map(|code| code.to_string()).collect();
        let size = figure_size(text, &parse_chunks(text)[0], &ran)?;
        Some((size.width, size.height, size.whole))
    }

    /// The size the options of a chunk alone ask for.
    fn own(header: &str, code: &str) -> Option<(f64, f64)> {
        let (width, height, whole) =
            asked(&format!("Text.\n\n```{{{header}}}\n{code}\n```\n"), &[])?;
        assert!(!whole);
        Some((width, height))
    }

    #[test]
    fn a_chunks_options_say_how_large_its_plots_are() {
        for (header, code, size) in [
            ("r", "plot(1)", None),
            ("r", "#| fig-width: 5\n#| fig-height: 3", Some((5.0, 3.0))),
            ("python", "#| fig-width: 5.5  # wide", Some((5.5, 5.0))),
            ("r", "#| label: a\n#| fig-height: 12.5", Some((7.0, 12.5))),
            ("r, fig.height=3, fig.width = 5", "", Some((5.0, 3.0))),
            (
                "r volcano, fig.cap=\"A, fig.width=9\", fig.height=3",
                "",
                Some((7.0, 3.0)),
            ),
            ("r", "#| fig.width=5, fig.height=3", Some((5.0, 3.0))),
            ("r, fig.width=9", "#| fig-width: 5", Some((5.0, 5.0))),
            ("r, fig.width=6, fig.asp=0.5", "", Some((6.0, 3.0))),
            // R's own expressions, and what is no size, are left out.
            ("r, fig.width=c(5, 6), fig.height=h", "", None),
            ("r", "#| fig-width: 0\n#| fig-height: 800", None),
            ("r", "#| fig-width: inf\n#| fig-height: NaN", None),
            ("r", "plot(1)\n#| fig-width: 5", None),
        ] {
            assert_eq!(own(header, code), size, "{header} / {code}");
        }
    }

    proptest! {
        /// Whichever way they are written, among whatever else.
        #[test]
        fn sizes_are_read_however_they_are_written(
            width in 1u32..500, height in 1u32..500, header in any::<bool>(), dots in any::<bool>(),
            other in "[ a-z0-9.\"'(),#:-]{0,12}",
        ) {
            let (width, height) = (f64::from(width) / 10.0, f64::from(height) / 10.0);
            let mark = if dots { '.' } else { '-' };
            let found = match header {
                true => own(&format!("r, fig.width={width}, fig.height={height}, eval=FALSE"), &other),
                false => own("r", &format!("#| fig{mark}width: {width}\n#| echo: {other}\n#| fig{mark}height: {height}")),
            };
            prop_assert_eq!(found, Some((width, height)));
        }

        #[test]
        fn any_options_are_read(header in "[ a-z.,=0-9\"'()-]{0,30}", code in "(#\\| |[ a-z.,=0-9\"'():\n-]){0,30}") {
            if let Some((width, height)) = own(&format!("r {header}"), &code) {
                prop_assert!(width > 0.0 && width <= MOST_INCHES, "{}", width);
                prop_assert!(height > 0.0 && height <= MOST_INCHES, "{}", height);
            }
        }
    }

    #[test]
    fn a_document_says_how_large_all_its_plots_are() {
        let html = "format:\n  html:\n    fig-width: 6\n    toc: true\n";
        for (header, size) in [
            ("title: A\nfig-width: 5\nfig-height: 3\n", Some((5.0, 3.0))),
            ("fig-width: 5.5 # wide\n", Some((5.5, 5.0))),
            ("fig-width: 8\nfig-asp: 0.5\n", Some((8.0, 4.0))),
            (html, Some((6.0, 5.0))),
            // HTML's own over the document's, side by side.
            (
                &format!("fig-width: 9\nfig-height: 4\n{html}"),
                Some((6.0, 4.0)),
            ),
            (
                "format: {html: {fig-height: 4}, pdf: {fig-height: 2}}\n",
                Some((7.0, 4.0)),
            ),
            (
                "execute:\n  echo: false\n  fig-width: 5\n",
                Some((5.0, 5.0)),
            ),
            ("format:\n  pdf:\n    fig-width: 9\n", None),
            ("format: html\n", None),
            ("fig-width: wide\nfig-height: 800\n", None),
            ("# fig-width: 5\ntitle: \"fig-width: 5\"\n", None),
            ("fig-width: 5\ntitle: [\n", None),
        ] {
            let text = format!("---\n{header}---\n\n```{{r}}\nplot(1)\n```\n");
            let size = size.map(|(width, height)| (width, height, true));
            assert_eq!(asked(&text, &[]), size, "{header}");
        }
        // Not a header.
        assert_eq!(
            asked("\n---\nfig-width: 5\n---\n\n```{r}\n```\n", &[]),
            None
        );
    }

    #[test]
    fn what_ran_goes_between_the_header_and_the_chunk() {
        let (of_all, of_chunk) = (
            "---\nfig-width: 9\nfig-height: 4\n---\n",
            "#| fig-width: 5\n",
        );
        let r = |header: &str, own: &str| format!("{header}\n```{{r}}\n{own}plot(1)\n```\n");
        let set = "library(knitr)\nknitr::opts_chunk$set(\n  echo = FALSE, # don't, (yet)\n  comment = \"#>, fig.width=1)\",\n  fig.width = 8,\n  dev = c('png', 'pdf')\n)\n";
        for (text, ran, expected) in [
            (r("", ""), vec![set], Some((8.0, 5.0, true))),
            (r(of_all, ""), vec![set], Some((8.0, 4.0, true))),
            (r(of_all, of_chunk), vec![set], Some((5.0, 4.0, false))),
            // The last one wins, for the sides it names.
            (
                r(of_all, ""),
                vec!["opts_chunk$set(fig.width=3, fig.height=2)", set],
                Some((8.0, 2.0, true)),
            ),
            (
                r("", ""),
                vec!["opts_chunk$set(fig.width=3); opts_chunk$set(fig.width=6, fig.asp=.5)"],
                Some((6.0, 3.0, true)),
            ),
            (
                r("", ""),
                vec![
                    "# opts_chunk$set(fig.width=3)",
                    "cat('opts_chunk$set(fig.width=3)')",
                    "my_opts_chunk$set(fig.width=3)",
                    "opts_chunk$set(echo=FALSE); f(fig.width=3)",
                ],
                None,
            ),
            // Quarto gives these to Jupyter, which has no knitr.
            (r("---\njupyter: ir\n---\n", ""), vec![set], None),
            (r("---\nengine: jupyter\n---\n", ""), vec![set], None),
            (
                r("---\nengine: knitr\n---\n", ""),
                vec![set],
                Some((8.0, 5.0, true)),
            ),
        ] {
            assert_eq!(asked(&text, &ran), expected, "{text}{ran:?}");
        }
    }

    proptest! {
        /// Whatever is beside them, and wherever they stand among it.
        #[test]
        fn the_whole_documents_sizes_are_read_however_they_are_written(
            width in 1u32..500, height in 1u32..500, way in 0..4,
            said in "[ a-zé0-9.,(){}'#=-]{0,14}",
        ) {
            let (width, height) = (f64::from(width) / 10.0, f64::from(height) / 10.0);
            let quoted = said.replace('\'', "\\'");
            let (header, ran) = match way {
                0 => (format!("title: \"{said}\"\nfig-height: {height} # {said}\nfig-width: {width}\n"), String::new()),
                1 => (format!("format:\n  html:\n    fig-width: {width}\n    title: \"{said}\"\n    fig-height: {height}\n"), String::new()),
                2 => (String::new(), format!("x <- 1 # {said}\nopts_chunk$set(fig.cap = '{quoted}', fig.width={width}, # {said}\n fig.height = {height})")),
                _ => (String::new(), format!("knitr::opts_chunk$set(\n\tfig.height={height},fig.width={width}\n); y <- '{quoted}'")),
            };
            let text = format!("---\n{header}---\n```{{r}}\n```\n");
            prop_assert_eq!(asked(&text, &[&ran]), Some((width, height, true)));
        }

        #[test]
        fn any_document_is_read(
            header in "(fig-(width|height|asp): |format:|  html:|execute:|[\n a-z0-9.:{}'\"#-]){0,20}",
            ran in "(opts_chunk\\$set\\(|fig\\.(width|asp)=|[\n a-zé0-9.,()'\"#\\\\]){0,20}",
        ) {
            let text = format!("---\n{header}\n---\n```{{r}}\n```\n");
            if let Some((width, height, _)) = parse_chunks(&text).first().and_then(|_| asked(&text, &[&ran])) {
                prop_assert!(width > 0.0 && width <= MOST_INCHES, "{}", width);
                prop_assert!(height > 0.0 && height <= MOST_INCHES, "{}", height);
            }
        }
    }
}
