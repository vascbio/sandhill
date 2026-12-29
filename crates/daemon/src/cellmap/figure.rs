//! Save as Figure…: the code by which R or Python draws what a cell map
//! shows (`docs/design/done/cell-map-plan.md`, 5.6). The map shows this code
//! before it runs, so it is written to be read, kept and run again, and it
//! leaves nothing behind in the session.
//!
//! It is plain ggplot2 or matplotlib, not `DimPlot` or `sc.pl.embedding`:
//! those have orders, colours and scale ends of their own. What the map
//! chose (a group's colour, the ends of a scale) is written out; what the
//! object holds is read from it.
//!
//! The dots go into a PDF or SVG as a picture, so that millions of them
//! don't make a file of hundreds of megabytes; text and axes stay as they
//! are.

use std::collections::BTreeMap;

use sandhill_proto::{CellMapInSession, CellMapMatrix, CellMapObject, CellMapPlace, CellMapSource};

use super::pick::{self, Listed};
use crate::variables::literal;

/// From each cell to the next, how far around a circle the map's mixed
/// order goes: the golden ratio's turn, which spreads any run of cells
/// evenly. R and Python read these digits as the same number.
pub const TURN: f64 = 0.618_033_988_749_894_9;

/// Every cell in the map's fixed mixed order, so that no group covers the
/// others: by where [`TURN`] times its number, from 1, falls between two
/// whole numbers. The figure's code says the same in one line.
pub fn mixed(cells: usize) -> Vec<u32> {
    // Whole numbers sort faster; no digit is lost.
    let at = |i: usize| ((i + 1) as f64 * TURN % 1.0 * (1_u64 << 53) as f64) as u64;
    let mut order: Vec<(u64, u32)> = (0..cells).map(|i| (at(i), i as u32)).collect();
    order.sort_unstable();
    order.into_iter().map(|(_, i)| i).collect()
}

/// Without a package that makes a picture of the dots, R draws at most this
/// many as shapes (a PDF of about 3 MB).
pub const SHAPES: u64 = 100_000;

/// The dots' resolution in a file, in dots an inch.
const DPI: f64 = 300.0;

/// The room a figure has for its map, in points: 5 by 4.6 inches of the 7
/// by 5.5 that plots are drawn at.
pub const ROOM: (f64, f64) = (360.0, 331.0);

/// What a map shows, for a figure to draw.
pub struct Figure<'a> {
    pub kind: CellMapObject,
    pub object: &'a CellMapInSession,
    /// How many cells the object has.
    pub cells: u64,
    pub place: &'a CellMapPlace,
    /// The embedding as people say it: "UMAP".
    pub on: &'a str,
    /// Some cells have no position.
    pub unplaced: bool,
    pub colour: Colour<'a>,
    /// The part shown (left, right, bottom, top); `None` for every cell.
    pub part: Option<[f64; 4]>,
    /// Its height for its width.
    pub shape: f64,
    /// A dot's size in the figure, in points across, and its opacity.
    pub dot: f64,
    pub alpha: f64,
    /// Names written on the map, and where their middles are.
    pub names: Vec<(&'a str, [f64; 2])>,
    pub picked: Option<Picked<'a>>,
    /// A name that nothing in a Python session has, for the function that
    /// draws.
    pub function: &'a str,
}

/// The cells picked: the others fade.
pub struct Picked<'a> {
    pub cells: &'a Listed,
    /// The file with them, when they are many.
    pub file: &'a str,
}

/// What the cells are coloured by. Colours are `#RRGGBB`, as they look on
/// white.
pub enum Colour<'a> {
    /// Every cell the same.
    One(String),
    Groups {
        source: &'a CellMapSource,
        title: &'a str,
        /// The groups on the map with their colours, in the legend's order.
        groups: Vec<(&'a str, String)>,
        /// Others are hidden, so their cells are left out.
        hidden: bool,
        /// The colour of cells without a value, when there are some.
        missing: Option<String>,
    },
    Numbers {
        source: &'a CellMapSource,
        title: &'a str,
        /// The scale's colours from its low end (0) to its high one (1), as
        /// many as straight lines between them need: matplotlib mixes in
        /// sRGB. ggplot2 mixes by eye, as the map does, from the two ends.
        scale: Vec<(f64, String)>,
        low: f64,
        high: f64,
        /// Some cells have less than `low` or more than `high`, and take
        /// the colour of that end.
        below: bool,
        above: bool,
        /// The two ends as the map writes them.
        said: [String; 2],
        missing: Option<String>,
    },
}

/// What this session needs to draw a figure of `cells` cells and doesn't
/// have, as a sentence.
pub fn lacks(kind: CellMapObject, object: &CellMapInSession, cells: u64) -> Option<String> {
    let has = |name: &str| object.packages.contains_key(name);
    if kind == CellMapObject::AnnData {
        return (!has("matplotlib"))
            .then(|| "This Python doesn't have matplotlib, which draws the figure".into());
    }
    if !has("ggplot2") {
        return Some("This R doesn't have ggplot2, which draws the figure".into());
    }
    (cells > SHAPES && picture(&object.packages).is_none()).then(|| {
        format!(
            "A figure of {} cells needs ggrastr or scattermore, to put its dots in a PDF as a \
             picture. This R has neither",
            pick::grouped(cells)
        )
    })
}

/// The package that makes a picture of R's dots.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Picture {
    /// Draws them with R's own dots, afresh at each size the plot is saved.
    Ggrastr,
    /// Draws them once, on a grid of its own. Comes with Seurat.
    Scattermore,
}

fn picture(packages: &BTreeMap<String, String>) -> Option<Picture> {
    if packages.contains_key("ggrastr") {
        Some(Picture::Ggrastr)
    } else {
        packages
            .contains_key("scattermore")
            .then_some(Picture::Scattermore)
    }
}

/// The code that draws `figure`.
pub fn code(figure: &Figure<'_>) -> String {
    let mut code = about(figure);
    let body = if figure.kind == CellMapObject::AnnData {
        python(figure)
    } else {
        r(figure)
    };
    code.push_str(&body);
    code
}

fn about(figure: &Figure<'_>) -> String {
    let by = match &figure.colour {
        Colour::One(_) => String::new(),
        Colour::Groups { title, .. } => format!(" by {title}"),
        Colour::Numbers { title, source, .. } => match source {
            CellMapSource::Gene { matrix, .. } => format!(" by {title} from {}", said(matrix)),
            CellMapSource::Column { .. } => format!(" by {title}"),
        },
    };
    // A name with a line break in it would end the comment.
    let line = format!(
        "# {}'s {}{by}, as its cell map shows it",
        figure.object.code, figure.on
    );
    let line: String = line
        .chars()
        .map(|c| if pick::breaks_line(c) { ' ' } else { c })
        .collect();
    format!("{line}\n")
}

fn said(matrix: &CellMapMatrix) -> String {
    match matrix {
        CellMapMatrix::Raw => "raw".into(),
        CellMapMatrix::X => "X".into(),
        CellMapMatrix::Layer { name } | CellMapMatrix::Assay { name } => name.clone(),
        CellMapMatrix::SeuratLayer { assay, layer } => format!("{assay} {layer}"),
    }
}

/// A number both languages read as this one, in as few digits as that
/// takes.
fn number(v: f64) -> String {
    let text = format!("{v:?}");
    text.strip_suffix(".0").map_or(text.clone(), Into::into)
}

/// `v` to a ten-thousandth of `span`, for places on the map.
fn near(v: f64, span: f64) -> String {
    let step = 10_f64.powf((span.abs().max(1e-12) / 10_000.0).log10().floor());
    // Divided by a whole number where it can be: 0.1 has no exact double.
    let rounded = if step < 1.0 {
        let per = (1.0 / step).round();
        (v * per).round() / per
    } else {
        (v / step).round() * step
    };
    number(if rounded == 0.0 { 0.0 } else { rounded })
}

/// `item`s between brackets, on one line when they fit there after `before`
/// letters, else as many to a line as do.
fn row(open: &str, items: impl IntoIterator<Item = String>, close: &str, before: usize) -> String {
    const LINE: usize = 76;
    let items: Vec<String> = items.into_iter().collect();
    let one = format!("{open}{}{close}", items.join(", "));
    if before + one.chars().count() <= LINE {
        return one;
    }
    let mut text = format!("{open}\n   ");
    let mut line = 3;
    for (i, item) in items.iter().enumerate() {
        let wide = item.chars().count() + 2;
        if line > 3 && line + wide > LINE - 4 {
            text.push_str("\n   ");
            line = 3;
        }
        text.push(' ');
        text.push_str(item);
        if i + 1 < items.len() {
            text.push(',');
        }
        line += wide;
    }
    format!("{text}\n{close}")
}

/// `text`'s lines, each `by` spaces further in.
fn indented(text: &str, by: usize) -> String {
    let pad = " ".repeat(by);
    let lines = text.lines().map(|line| {
        if line.is_empty() {
            String::new()
        } else {
            format!("{pad}{line}")
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// A legend's columns for this many groups.
fn columns(groups: usize) -> usize {
    groups.div_ceil(16).max(1)
}

/// What cells without a value are called: "No value", unless a group is.
fn no_value(groups: &[(&str, String)]) -> String {
    ["No value", "NA", "Without a value"]
        .into_iter()
        .map(String::from)
        .chain((2..).map(|k| format!("No value {k}")))
        .find(|name| groups.iter().all(|(label, _)| label != name))
        .unwrap_or_default()
}

/// A scale's two ends to six digits, or as many as tell them apart.
fn ends(low: f64, high: f64) -> [String; 2] {
    let six = |v: f64| format!("{v:.5e}").parse().unwrap_or(v);
    let short = [six(low), six(high)];
    (if short[0] < short[1] {
        short
    } else {
        [low, high]
    })
    .map(number)
}

/// The labels of a colour bar's two ends.
fn end_labels(said: &[String; 2], below: bool, above: bool) -> [String; 2] {
    let mark = |on: bool, mark: &str, said: &str| {
        literal(&if on {
            format!("{mark} {said}")
        } else {
            said.to_string()
        })
    };
    [mark(below, "≤", &said[0]), mark(above, "≥", &said[1])]
}

const VEIL: &str = "A veil over the cells that are not picked: they fade, as on the map";
const MIXED: &str = "In a fixed mixed order, so that no group covers the others";
const MORE: &str = "Cells with more on top; equal ones in a fixed mixed order";

// ---- Python ----

fn python(figure: &Figure<'_>) -> String {
    let object = &figure.object.code;
    let mut imports = vec!["import matplotlib.pyplot as plt", "import numpy as np"];
    let mut body: Vec<String> = Vec::new();
    let [a, b] = figure.place.components.map(|c| c - 1);
    let dense = if figure.object.sparse {
        ".toarray()"
    } else {
        ""
    };
    body.push(format!(
        "x, y = np.asarray({object}.obsm[{}]{dense})[:, [{a}, {b}]].T",
        literal(&figure.place.embedding)
    ));
    let mut leave_out = false;
    // What `order` sorts by, the last key first.
    let mut keys = vec!["mixed"];
    match &figure.colour {
        Colour::One(_) => {}
        Colour::Groups {
            source,
            groups,
            hidden,
            missing,
            ..
        } => {
            imports.push("import pandas as pd");
            imports.push("from matplotlib.colors import to_rgba_array");
            leave_out = *hidden;
            let none = no_value(groups);
            let entry =
                |label: &str, colour: &String| format!("{}: {},", literal(label), literal(colour));
            let mut entries: Vec<String> = groups.iter().map(|(l, c)| entry(l, c)).collect();
            entries.extend(missing.as_ref().map(|c| entry(&none, c)));
            body.push(format!(
                "colours = {{\n{}\n}}",
                indented(&entries.join("\n"), 4)
            ));
            let fill = match missing {
                Some(_) => format!(".fillna({})", literal(&none)),
                None => String::new(),
            };
            body.push(format!(
                "group = {object}.obs[{}].astype(\"string\"){fill}",
                literal(name_of(source))
            ));
            body.push("number = pd.Categorical(group, list(colours)).codes".into());
            body.push("colour = to_rgba_array(list(colours.values()))[number]".into());
        }
        Colour::Numbers {
            source,
            scale,
            low,
            high,
            missing,
            ..
        } => {
            imports.push("from matplotlib.cm import ScalarMappable");
            imports.push("from matplotlib.colors import LinearSegmentedColormap, Normalize");
            body.extend(python_values(object, source));
            if missing.is_some() {
                body.push("value[~np.isfinite(value)] = np.nan".into());
            }
            let stops = scale
                .iter()
                .map(|(at, c)| format!("({}, {})", number(*at), literal(c)));
            body.push(format!(
                "colours = LinearSegmentedColormap.from_list(\"map\", {})",
                row("[", stops, "]", 56)
            ));
            if let Some(missing) = missing {
                body.push(format!("colours.set_bad({})", literal(missing)));
            }
            let [low, high] = ends(*low, *high);
            body.push(format!(
                "scale = ScalarMappable(Normalize({low}, {high}), colours)"
            ));
            body.push("colour = colours(scale.norm(value))".into());
            keys.push(if missing.is_some() {
                "np.nan_to_num(value, nan=-np.inf)"
            } else {
                "value"
            });
        }
    }
    let one = match &figure.colour {
        Colour::One(hex) => Some(literal(hex)),
        _ => None,
    };
    if let Some(picked) = &figure.picked {
        let which = pick::which(picked.cells, figure.kind, object, figure.cells, picked.file);
        body.extend(which.checks.iter().cloned());
        body.push(format!("picked = {}", which.python(object)));
        if let Some(one) = &one {
            imports.push("from matplotlib.colors import to_rgba_array");
            body.push(format!(
                "colour = to_rgba_array({one}).repeat(len(x), axis=0)"
            ));
        }
        body.push("# Cells that are not picked fade into the paper, as on the map".into());
        body.push("colour[~picked, :3] = 0.8 + 0.2 * colour[~picked, :3]".into());
        keys.push("picked");
    }
    let numbers = matches!(figure.colour, Colour::Numbers { .. });
    body.push(format!("# {}", if numbers { MORE } else { MIXED }));
    body.push(format!(
        "mixed = np.arange(1, len(x) + 1) * {} % 1",
        number(TURN)
    ));
    body.push(if keys.len() == 1 {
        "order = np.argsort(mixed)".into()
    } else {
        format!("order = np.lexsort(({}))", keys.join(", "))
    });
    if leave_out {
        body.push("order = order[number[order] >= 0]  # Not the groups hidden on the map".into());
    }
    let beyond = beyond(figure);
    if !beyond.is_empty() {
        imports.push("from matplotlib.font_manager import fontManager");
        body.push(python_fonts(&beyond));
    }
    body.push(String::new());
    let drawing = body.len();
    body.push("fig, ax = plt.subplots(figsize=(7, 5.5), layout=\"compressed\")".into());
    let colours = match (&one, &figure.picked) {
        (Some(one), None) => format!("color={one}"),
        _ => "c=colour[order]".into(),
    };
    body.push(format!(
        "ax.scatter(\n    x[order], y[order], {colours}, s={}, alpha={}, linewidths=0,\n    \
         rasterized=True,  # The dots as a picture in a PDF; text stays text\n)",
        number(((figure.dot * figure.dot) * 1000.0).round().max(1.0) / 1000.0),
        number(figure.alpha)
    ));
    match &figure.colour {
        Colour::One(_) => {}
        Colour::Groups {
            title,
            groups,
            missing,
            ..
        } => {
            let ncol = match columns(groups.len() + usize::from(missing.is_some())) {
                1 => String::new(),
                n => format!(", ncol={n}"),
            };
            body.push(
                "keys = [plt.Line2D([], [], ls=\"\", marker=\"o\", color=c) for c in \
                 colours.values()]"
                    .into(),
            );
            // Between two dollar signs matplotlib sets a formula.
            let labels = if groups.iter().any(|(label, _)| label.contains('$')) {
                "[label.replace(\"$\", r\"\\$\") for label in colours]"
            } else {
                "colours"
            };
            body.push(format!(
                "ax.legend(\n    keys, {labels},\n    title={}, alignment=\"left\", frameon=False,\n    \
                 loc=\"center left\", bbox_to_anchor=(1, 0.5), handletextpad=0{ncol},\n)",
                plain(title)
            ));
        }
        Colour::Numbers {
            title,
            low,
            high,
            below,
            above,
            said,
            ..
        } => {
            body.push("bar = fig.colorbar(scale, ax=ax, shrink=0.4)".into());
            let [from, to] = end_labels(said, *below, *above);
            let [low, high] = ends(*low, *high);
            body.push(format!(
                "bar.set_ticks([{low}, {high}], labels=[{from}, {to}])"
            ));
            body.push("bar.outline.set_visible(False)".into());
            body.push(format!(
                "bar.ax.set_title({}, weight=\"normal\", loc=\"left\", pad=9)",
                plain(title)
            ));
        }
    }
    if !figure.names.is_empty() {
        let names = figure.names.iter().map(|(name, at)| {
            let [x, y] = places(figure, *at);
            format!("({}, {x}, {y})", plain(name))
        });
        body.push(format!(
            "for name, at, up in {}:\n    ax.text(\n        at, up, name, ha=\"center\", \
             va=\"center\",\n        bbox=dict(fc=\"white\", ec=\"none\", alpha=0.78, pad=1.5),\n    )",
            row("[", names, "]", 21)
        ));
    }
    body.push("ax.set_aspect(\"equal\")".into());
    if let Some([left, right, bottom, top]) = part(figure) {
        body.push(format!("ax.set_xlim({left}, {right})"));
        body.push(format!("ax.set_ylim({bottom}, {top})"));
    }
    for (axis, component) in ["x", "y"].into_iter().zip(figure.place.components) {
        body.push(format!(
            "ax.set_{axis}label({}, weight=\"normal\")",
            plain(&format!("{} {component}", figure.on))
        ));
    }
    body.push("ax.spines[[\"top\", \"right\"]].set_visible(False)".into());
    body.push("plt.show()".into());
    if !beyond.is_empty() {
        // For this figure alone: the session's own fonts stay as they are.
        let drawn = body.split_off(drawing).join("\n");
        body.push(format!(
            "with plt.rc_context({{\"font.family\": plt.rcParams[\"font.family\"] + fonts}}):\n{}",
            indented(&drawn, 4)
        ));
    }
    // `import` lines before `from` lines, each once.
    imports.sort_by_key(|line| line.starts_with("from"));
    imports.dedup();
    let name = figure.function;
    format!(
        "def {name}():\n{}\n\n{}\n\n\ntry:\n    {name}()\nfinally:\n    del {name}",
        indented(&imports.join("\n"), 4),
        indented(&body.join("\n"), 4)
    )
}

/// The line by which Python finds the computer's `fonts` for `letters`.
/// Matplotlib takes each letter from the first font of its list that has it,
/// and warns under the cell of one that none has.
fn python_fonts(letters: &[char]) -> String {
    let such: Vec<String> = letters.iter().map(char::to_string).collect();
    let fonts = [
        "Arial Unicode MS",
        "Heiti SC",
        "Noto Sans CJK SC",
        "Noto Sans CJK JP",
        "WenQuanYi Micro Hei",
        "WenQuanYi Zen Hei",
        "Droid Sans Fallback",
    ];
    format!(
        "# matplotlib's usual font has no letters such as {}\n\
         here = {{font.name for font in fontManager.ttflist}}\n\
         fonts = [font for font in {} if font in here]",
        such.join(", "),
        row("[", fonts.iter().map(|font| literal(font)), "]", 26)
    )
}

/// Text for matplotlib to write as it is.
fn plain(text: &str) -> String {
    literal(&text.replace('$', "\\$"))
}

fn name_of(source: &CellMapSource) -> &str {
    match source {
        CellMapSource::Column { name } | CellMapSource::Gene { name, .. } => name,
    }
}

/// The lines by which Python reads every cell's number from the object.
fn python_values(object: &str, source: &CellMapSource) -> Vec<String> {
    let (gene, nth, matrix) = match source {
        CellMapSource::Column { name } => {
            return vec![format!(
                "value = {object}.obs[{}].to_numpy(dtype=float, na_value=np.nan, copy=True)",
                literal(name)
            )];
        }
        CellMapSource::Gene { name, nth, matrix } => (literal(name), *nth, matrix),
    };
    let raw = *matrix == CellMapMatrix::Raw;
    let of = if raw {
        format!("{object}.raw")
    } else {
        object.to_string()
    };
    let mut lines = Vec::new();
    // One of several genes of this name.
    if let Some(nth) = nth {
        lines.push(format!(
            "gene = np.flatnonzero({of}.var_names == {gene})[[{}]]",
            nth.saturating_sub(1)
        ));
    }
    let at = if nth.is_some() { "gene" } else { &gene };
    lines.push(match matrix {
        CellMapMatrix::Raw => {
            let one = nth.map_or(String::new(), |_| "[:, gene]".into());
            format!("value = {of}{one}.obs_vector({gene}).astype(float)")
        }
        other => {
            let layer = match other {
                CellMapMatrix::Layer { name } => format!("layer={}", literal(name)),
                _ => String::new(),
            };
            format!("value = {of}[:, {at}].to_df({layer}).to_numpy(float, copy=True)[:, 0]")
        }
    });
    lines
}

/// Of the words in a figure, a letter of each alphabet that neither
/// Helvetica nor matplotlib's own font has all of: Chinese, Korean, arrows.
fn beyond(figure: &Figure<'_>) -> Vec<char> {
    let mut words = vec![figure.on];
    words.extend(figure.names.iter().map(|(name, _)| *name));
    match &figure.colour {
        Colour::One(_) => {}
        Colour::Groups { title, groups, .. } => {
            words.push(title);
            words.extend(groups.iter().map(|(label, _)| *label));
        }
        Colour::Numbers { title, .. } => words.push(title),
    }
    // Hebrew to the last alphabets of its kind, arrows, then signs, kana,
    // Chinese and Korean; between them are Greek's accents, dashes and
    // mathematics, which both have.
    const FIRST: [u32; 9] = [
        0x590, 0x1d00, 0x2190, 0x2200, 0x2460, 0x3040, 0x3100, 0xac00, 0xd7b0,
    ];
    let mut found: BTreeMap<usize, char> = BTreeMap::new();
    for letter in words.iter().flat_map(|word| word.chars()) {
        let block = FIRST.partition_point(|first| *first <= letter as u32);
        if !matches!(block, 0 | 2 | 4) {
            found.entry(block).or_insert(letter);
        }
    }
    found.into_values().collect()
}

// ---- R ----

/// The lines by which R finds a `font` for `letters`. On Linux it borrows
/// those that a font lacks from others by itself; on a Mac it doesn't.
fn r_font(letters: &[char]) -> String {
    let all: Vec<String> = letters.iter().map(|l| literal(&l.to_string())).collect();
    format!(
        r#"# On a Mac, R's usual font has no letters such as {}
font <- ""
if (Sys.info()[["sysname"]] == "Darwin") {{
  font <- "Arial Unicode MS"
  # pdf() has to be told of a font before it draws in it
  if (is.null(grDevices::pdfFonts()[[font]])) {{
    grDevices::pdfFonts("Arial Unicode MS" = grDevices::pdfFonts()$GB1)
  }}
}} else if (nzchar(Sys.which("fc-list"))) {{
  for (letter in c({})) {{
    has <- system2("fc-list", sprintf(":charset=%x", utf8ToInt(letter)), stdout = TRUE)
    if (!length(has)) {{
      message("No font on this computer has ", letter, ": such letters are empty boxes here")
    }}
  }}
}}"#,
        letters[0],
        all.join(", ")
    )
}

fn r(figure: &Figure<'_>) -> String {
    let object = &figure.object.code;
    let [a, b] = figure.place.components;
    let embedding = literal(&figure.place.embedding);
    let seurat = figure.kind == CellMapObject::Seurat;
    let mut body: Vec<String> = Vec::new();
    if seurat {
        body.push(format!(
            "at <- SeuratObject::Embeddings({object}, {embedding})"
        ));
        // A reduction may have its cells in another order, or only some.
        body.push(format!(
            "at <- at[match(colnames({object}), rownames(at)), c({a}, {b})]"
        ));
    } else {
        body.push(format!(
            "at <- as.matrix(SingleCellExperiment::reducedDim({object}, {embedding})[, c({a}, {b})])"
        ));
    }
    let mut fields = vec!["x = at[, 1], y = at[, 2]".to_string()];
    let mut keys: Vec<&str> = Vec::new();
    let mut keep: Vec<&str> = Vec::new();
    let mut shade = "";
    match &figure.colour {
        Colour::One(_) => {}
        Colour::Groups {
            source,
            groups,
            hidden,
            missing,
            ..
        } => {
            let none = no_value(groups);
            let mut all: Vec<(&str, &String)> = groups.iter().map(|(l, c)| (*l, c)).collect();
            all.extend(missing.as_ref().map(|c| (none.as_str(), c)));
            body.push(if all.iter().any(|(label, _)| label.is_empty()) {
                // R has no way to write an empty name in c().
                let names = row("c(", all.iter().map(|(l, _)| literal(l)), ")", 2);
                let hex = row("c(", all.iter().map(|(_, c)| literal(c)), ")", 2);
                format!(
                    "colours <- stats::setNames(\n{},\n{}\n)",
                    indented(&hex, 2),
                    indented(&names, 2)
                )
            } else {
                let last = all.len().saturating_sub(1);
                let entry = |(i, (label, colour)): (usize, &(&str, &String))| {
                    let comma = if i < last { "," } else { "" };
                    format!("  {} = {}{comma}", literal(label), literal(colour))
                };
                let entries: Vec<String> = all.iter().enumerate().map(entry).collect();
                format!("colours <- c(\n{}\n)", entries.join("\n"))
            });
            let column = r_column(object, figure.kind, name_of(source));
            body.push(format!("group <- as.character({column})"));
            if missing.is_some() {
                body.push(format!("group[is.na(group)] <- {}", literal(&none)));
            }
            fields.push("group = factor(group, names(colours))".into());
            shade = ", colour = group";
            if *hidden {
                body.push("# The groups hidden on the map are not in colours, so left out".into());
                keep.push("!is.na(cells$group)");
            }
        }
        Colour::Numbers { source, .. } => {
            body.extend(r_values(figure, source));
            fields.push("value".into());
            shade = ", colour = value";
            keys.push("cells$value");
        }
    }
    if matches!(
        &figure.colour,
        Colour::Numbers {
            missing: Some(_),
            ..
        }
    ) {
        body.push("value[!is.finite(value)] <- NA".into());
    }
    if let Some(picked) = &figure.picked {
        let which = pick::which(picked.cells, figure.kind, object, figure.cells, picked.file);
        body.extend(which.checks.iter().cloned());
        body.push(format!("picked <- {}", which.r(object)));
        fields.push("picked".into());
        keys.insert(0, "cells$picked");
    }
    // Without the cells' names, which it doesn't need.
    fields.push("row.names = NULL".into());
    let fields = fields.join(", ");
    body.push(if fields.len() > 60 {
        format!("cells <- data.frame(\n  {fields}\n)")
    } else {
        format!("cells <- data.frame({fields})")
    });
    let numbers = matches!(figure.colour, Colour::Numbers { .. });
    body.push(format!("# {}", if numbers { MORE } else { MIXED }));
    body.push(format!(
        "mixed <- (seq_len(nrow(cells)) * {}) %% 1",
        number(TURN)
    ));
    keys.push("mixed");
    let nulls = if numbers { ", na.last = FALSE" } else { "" };
    body.push(format!(
        "cells <- cells[order({}{nulls}), ]",
        keys.join(", ")
    ));
    if figure.unplaced {
        keep.push("is.finite(cells$x + cells$y)");
    }
    if !keep.is_empty() {
        body.push(format!("cells <- cells[{}, ]", keep.join(" & ")));
    }
    let beyond = beyond(figure);
    // Said only where it is another, so that other figures' code stays as short.
    let [family, base] = if beyond.is_empty() {
        ["", ""]
    } else {
        body.push(r_font(&beyond));
        [", family = font", ", base_family = font"]
    };
    body.push(String::new());
    let mut plot = vec![format!("ggplot2::ggplot(cells, ggplot2::aes(x, y{shade}))")];
    let one = match &figure.colour {
        Colour::One(hex) => format!("colour = {}, ", literal(hex)),
        _ => String::new(),
    };
    if figure.picked.is_some() {
        plot.push(r_dots(figure, "data = ~ .x[!.x$picked, ], ", &one));
        plot.push(format!(
            "# {VEIL}\nggplot2::annotate(\n  \"rect\", xmin = -Inf, xmax = Inf, ymin = -Inf, ymax = Inf,\n  \
             fill = \"white\", alpha = 0.8\n)"
        ));
        plot.push(r_dots(figure, "data = ~ .x[.x$picked, ], ", &one));
    } else {
        plot.push(r_dots(figure, "", &one));
    }
    let mut title = String::new();
    match &figure.colour {
        Colour::One(_) => {}
        Colour::Groups {
            title: said,
            groups,
            missing,
            ..
        } => {
            title = format!(", colour = {}", literal(said));
            // By their order, a group without a cell to draw counted too:
            // names can't match an empty one.
            plot.push(
                "ggplot2::scale_colour_manual(values = unname(colours), drop = FALSE)".into(),
            );
            let ncol = match columns(groups.len() + usize::from(missing.is_some())) {
                1 => String::new(),
                n => format!(", ncol = {n}"),
            };
            plot.push(format!(
                "ggplot2::guides(colour = ggplot2::guide_legend(\n  override.aes = list(size = 3, \
                 alpha = 1){ncol}\n))"
            ));
        }
        Colour::Numbers {
            title: said,
            scale,
            low,
            high,
            below,
            above,
            said: said_ends,
            missing,
            ..
        } => {
            title = format!(", colour = {}", literal(said));
            let [from, to] = end_labels(said_ends, *below, *above);
            let [low, high] = ends(*low, *high);
            let none = missing
                .as_ref()
                .map(|c| format!(", na.value = {}", literal(c)))
                .unwrap_or_default();
            let colour = |end: Option<&(f64, String)>| literal(end.map_or("", |(_, c)| c));
            plot.push(format!(
                "ggplot2::scale_colour_gradient(\n  low = {}, high = {}{none},\n  \
                 limits = c({low}, {high}), oob = scales::squish,\n  breaks = c({low}, {high}), \
                 labels = c({from}, {to})\n)",
                colour(scale.first()),
                colour(scale.last())
            ));
        }
    }
    if !figure.names.is_empty() {
        let at: Vec<[String; 2]> = figure
            .names
            .iter()
            .map(|(_, at)| places(figure, *at))
            .collect();
        let names = row(
            "name = c(",
            figure.names.iter().map(|(name, _)| literal(name)),
            ")",
            8,
        );
        let x = row("x = c(", at.iter().map(|at| at[0].clone()), ")", 8);
        let y = row("y = c(", at.iter().map(|at| at[1].clone()), ")", 8);
        let data = indented(&format!("{names},\n{x},\n{y}"), 4);
        plot.push(format!(
            "ggplot2::geom_label(\n  ggplot2::aes(x, y, label = name),\n  data.frame(\n{data}\n  ),\n  \
             inherit.aes = FALSE, size = 3.5, fill = \"white\", alpha = 0.78, {}{family}\n)",
            // The border's name changed in ggplot2 4.
            if major(&figure.object.packages, "ggplot2") >= 4 {
                "linewidth = 0"
            } else {
                "label.size = 0"
            }
        ));
    }
    plot.push(match part(figure) {
        Some([left, right, bottom, top]) => format!(
            "ggplot2::coord_fixed(\n  xlim = c({left}, {right}), ylim = c({bottom}, {top}), \
             expand = FALSE\n)"
        ),
        None => "ggplot2::coord_fixed()".into(),
    });
    plot.push(format!(
        "ggplot2::labs(x = {}, y = {}{title})",
        literal(&format!("{} {a}", figure.on)),
        literal(&format!("{} {b}", figure.on))
    ));
    plot.push(format!("ggplot2::theme_classic(base_size = 13{base})"));
    let (first, rest) = plot.split_first().expect("a plot");
    let rest: Vec<String> = rest.iter().map(|layer| indented(layer, 2)).collect();
    body.push(format!("{first} +\n{}", rest.join(" +\n")));
    format!("local({{\n{}\n}})", indented(&body.join("\n"), 2))
}

/// A layer of dots.
fn r_dots(figure: &Figure<'_>, data: &str, colour: &str) -> String {
    let alpha = number(figure.alpha);
    // ggplot2's sizes are such that its round dot without an edge is this
    // much wider in points.
    const ACROSS: f64 = 0.75 * 72.27 / 25.4;
    let size = near(figure.dot / ACROSS, 10.0);
    let dots = format!(
        "ggplot2::geom_point(\n  {data}{colour}shape = 16, stroke = 0, size = {size}, alpha = {alpha}\n)"
    );
    match picture(&figure.object.packages) {
        // ragg comes with it. Its other device draws a dark edge around
        // every dot, which makes a dense map darker than it is.
        Some(Picture::Ggrastr) => format!(
            "# The dots as a picture in a PDF; text stays text\nggrastr::rasterise(\n{},\n  dpi = {DPI}, dev = \"ragg\"\n)",
            indented(&dots, 2)
        ),
        Some(Picture::Scattermore) => {
            // As many pixels as the panel has, or its dots would be ovals.
            let (w, h) = (ROOM.0, ROOM.0 * figure.shape);
            let fit = (ROOM.1 / h).min(1.0);
            let pixels = [w, h].map(|side| number((side * fit * DPI / 72.0).round().max(1.0)));
            format!(
                "# The dots as a picture in a PDF; text stays text\nscattermore::geom_scattermore(\n  \
                 {data}{colour}pointsize = {}, alpha = {alpha},\n  pixels = c({}, {})\n)",
                near(figure.dot / 2.0 * DPI / 72.0, 100.0),
                pixels[0],
                pixels[1]
            )
        }
        None => dots,
    }
}

/// A column of `meta.data` or `colData`, as R reads it.
fn r_column(object: &str, kind: CellMapObject, name: &str) -> String {
    let name = literal(name);
    if kind == CellMapObject::Seurat {
        format!("{object}@meta.data[[{name}]]")
    } else {
        format!("SummarizedExperiment::colData({object})[[{name}]]")
    }
}

/// The lines by which R reads every cell's number from the object.
fn r_values(figure: &Figure<'_>, source: &CellMapSource) -> Vec<String> {
    let object = &figure.object.code;
    let (name, nth, matrix) = match source {
        CellMapSource::Column { name } => {
            let column = r_column(object, figure.kind, name);
            return vec![format!("value <- as.numeric({column})")];
        }
        CellMapSource::Gene { name, nth, matrix } => (name, nth, matrix),
    };
    match matrix {
        CellMapMatrix::SeuratLayer { assay, layer } => {
            // The assay's key says which assay's gene is meant.
            let gene = match figure.object.keys.get(assay) {
                Some(key) => literal(&format!("{key}{name}")),
                None => literal(name),
            };
            // SeuratObject 5 says layer where 4 said slot.
            let layers = match major(&figure.object.packages, "SeuratObject") {
                1..=4 => "slot",
                _ => "layer",
            };
            // It leaves out the cells that the assay doesn't have.
            vec![
                format!(
                    "value <- SeuratObject::FetchData({object}, {gene}, {layers} = {})",
                    literal(layer)
                ),
                format!("value <- value[match(colnames({object}), rownames(value)), 1]"),
            ]
        }
        CellMapMatrix::Assay { name: assay } => {
            let gene = match nth {
                None => literal(name),
                Some(nth) => format!("which(rownames({object}) == {})[{nth}]", literal(name)),
            };
            vec![format!(
                "value <- as.numeric(SummarizedExperiment::assay({object}, {})[{gene}, ])",
                literal(assay)
            )]
        }
        // An AnnData's, which R doesn't have.
        _ => Vec::new(),
    }
}

fn major(packages: &BTreeMap<String, String>, name: &str) -> u32 {
    let version = packages.get(name).map_or("", String::as_str);
    let first = version.split(['.', '-']).next().unwrap_or_default();
    first.parse().unwrap_or(u32::MAX)
}

/// The part of the map shown, outward to a ten-thousandth of it.
fn part(figure: &Figure<'_>) -> Option<[String; 4]> {
    let [left, right, bottom, top] = figure.part?;
    let span = (right - left).max(top - bottom);
    Some([left, right, bottom, top].map(|v| near(v, span)))
}

/// Where a name goes, near enough to see no difference.
fn places(figure: &Figure<'_>, at: [f64; 2]) -> [String; 2] {
    let span = match figure.part {
        Some([left, right, bottom, top]) => (right - left).max(top - bottom),
        None => at[0].abs().max(at[1].abs()).max(1e-6),
    };
    at.map(|v| near(v, span))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::cellmap::pick::CellSet;

    fn object(packages: &[(&str, &str)]) -> CellMapInSession {
        let own = |(name, version): &(&str, &str)| (name.to_string(), version.to_string());
        CellMapInSession {
            code: "pbmc".into(),
            packages: packages.iter().map(own).collect(),
            keys: BTreeMap::from([("RNA".to_string(), "rna_".to_string())]),
            ..CellMapInSession::default()
        }
    }

    fn place() -> CellMapPlace {
        CellMapPlace {
            embedding: "umap".into(),
            components: [1, 2],
        }
    }

    fn figure<'a>(
        kind: CellMapObject,
        object: &'a CellMapInSession,
        place: &'a CellMapPlace,
        colour: Colour<'a>,
    ) -> Figure<'a> {
        Figure {
            kind,
            object,
            cells: 2_638,
            place,
            on: "UMAP",
            unplaced: false,
            colour,
            part: None,
            shape: 0.75,
            dot: 2.0,
            alpha: 0.9,
            names: Vec::new(),
            picked: None,
            function: "cell_map",
        }
    }

    fn by(name: &str) -> CellMapSource {
        CellMapSource::Column { name: name.into() }
    }

    #[test]
    fn a_figure_is_code_to_read_and_keep() {
        let (source, place) = (by("cell_type"), place());
        let groups = || Colour::Groups {
            source: &source,
            title: "cell_type",
            groups: vec![("B", "#D93A21".into()), ("NK", "#1F8FB0".into())],
            hidden: true,
            missing: None,
        };
        let r = object(&[("ggplot2", "4.0.5"), ("ggrastr", "1.0.3")]);
        let mut shown = figure(CellMapObject::Seurat, &r, &place, groups());
        shown.part = Some([-4.0, 6.0, -3.0, 4.5]);
        assert_eq!(
            code(&shown),
            r##"# pbmc's UMAP by cell_type, as its cell map shows it
local({
  at <- SeuratObject::Embeddings(pbmc, "umap")
  at <- at[match(colnames(pbmc), rownames(at)), c(1, 2)]
  colours <- c(
    "B" = "#D93A21",
    "NK" = "#1F8FB0"
  )
  group <- as.character(pbmc@meta.data[["cell_type"]])
  # The groups hidden on the map are not in colours, so left out
  cells <- data.frame(
    x = at[, 1], y = at[, 2], group = factor(group, names(colours)), row.names = NULL
  )
  # In a fixed mixed order, so that no group covers the others
  mixed <- (seq_len(nrow(cells)) * 0.6180339887498949) %% 1
  cells <- cells[order(mixed), ]
  cells <- cells[!is.na(cells$group), ]

  ggplot2::ggplot(cells, ggplot2::aes(x, y, colour = group)) +
    # The dots as a picture in a PDF; text stays text
    ggrastr::rasterise(
      ggplot2::geom_point(
        shape = 16, stroke = 0, size = 0.937, alpha = 0.9
      ),
      dpi = 300, dev = "ragg"
    ) +
    ggplot2::scale_colour_manual(values = unname(colours), drop = FALSE) +
    ggplot2::guides(colour = ggplot2::guide_legend(
      override.aes = list(size = 3, alpha = 1)
    )) +
    ggplot2::coord_fixed(
      xlim = c(-4, 6), ylim = c(-3, 4.5), expand = FALSE
    ) +
    ggplot2::labs(x = "UMAP 1", y = "UMAP 2", colour = "cell_type") +
    ggplot2::theme_classic(base_size = 13)
})"##
        );
        let python = object(&[("matplotlib", "3.11.2")]);
        let mut shown = figure(CellMapObject::AnnData, &python, &place, groups());
        shown.part = Some([-4.0, 6.0, -3.0, 4.5]);
        assert_eq!(
            code(&shown),
            r##"# pbmc's UMAP by cell_type, as its cell map shows it
def cell_map():
    import matplotlib.pyplot as plt
    import numpy as np
    import pandas as pd
    from matplotlib.colors import to_rgba_array

    x, y = np.asarray(pbmc.obsm["umap"])[:, [0, 1]].T
    colours = {
        "B": "#D93A21",
        "NK": "#1F8FB0",
    }
    group = pbmc.obs["cell_type"].astype("string")
    number = pd.Categorical(group, list(colours)).codes
    colour = to_rgba_array(list(colours.values()))[number]
    # In a fixed mixed order, so that no group covers the others
    mixed = np.arange(1, len(x) + 1) * 0.6180339887498949 % 1
    order = np.argsort(mixed)
    order = order[number[order] >= 0]  # Not the groups hidden on the map

    fig, ax = plt.subplots(figsize=(7, 5.5), layout="compressed")
    ax.scatter(
        x[order], y[order], c=colour[order], s=4, alpha=0.9, linewidths=0,
        rasterized=True,  # The dots as a picture in a PDF; text stays text
    )
    keys = [plt.Line2D([], [], ls="", marker="o", color=c) for c in colours.values()]
    ax.legend(
        keys, colours,
        title="cell_type", alignment="left", frameon=False,
        loc="center left", bbox_to_anchor=(1, 0.5), handletextpad=0,
    )
    ax.set_aspect("equal")
    ax.set_xlim(-4, 6)
    ax.set_ylim(-3, 4.5)
    ax.set_xlabel("UMAP 1", weight="normal")
    ax.set_ylabel("UMAP 2", weight="normal")
    ax.spines[["top", "right"]].set_visible(False)
    plt.show()


try:
    cell_map()
finally:
    del cell_map"##
        );
    }

    #[test]
    fn names_get_a_font_that_has_their_letters() {
        let r = object(&[("ggplot2", "4.0.5"), ("matplotlib", "3.11.2")]);
        let (source, place) = (by("cell_type"), place());
        let of = |kind, title, label: &'static str, name: &'static str| {
            let colour = Colour::Groups {
                source: &source,
                title,
                groups: vec![(label, "#D93A21".into()), ("NK", "#1F8FB0".into())],
                hidden: false,
                missing: None,
            };
            let mut figure = figure(kind, &r, &place, colour);
            figure.names = vec![(name, [1.0, 2.0])];
            (beyond(&figure), code(&figure))
        };
        for (title, label, name, letters) in [
            ("cell_type", "CD8 T", "B", ""),
            ("TGFβ, °C", "γδ T – naïve", "CD4⁺ ≥ 2 µm", ""),
            ("细胞类型", "B", "B", "细"),
            ("cell_type", "内皮细胞", "B", "内"),
            ("cell_type", "내피 → 内皮", "か", "→か内내"),
        ] {
            let (found, code) = of(CellMapObject::Seurat, title, label, name);
            assert_eq!(
                found,
                letters.chars().collect::<Vec<_>>(),
                "{title} {label}"
            );
            let told = code.contains("Arial Unicode MS");
            let used = code.matches("family = font").count();
            assert_eq!(
                (told, used),
                if letters.is_empty() {
                    (false, 0)
                } else {
                    (true, 2)
                }
            );
            let code = of(CellMapObject::AnnData, title, label, name).1;
            assert_eq!(code.contains("fontManager"), !letters.is_empty(), "{code}");
            assert_eq!(code.contains("rc_context"), !letters.is_empty(), "{code}");
        }
        let code = of(CellMapObject::AnnData, "cell_type", "内皮细胞", "か").1;
        assert!(code.contains("such as か, 内\n"), "{code}");
        let code = of(CellMapObject::Seurat, "cell_type", "内皮细胞", "か").1;
        assert!(
            code.contains("such as か\n") && code.contains("in c(\"か\", \"内\")"),
            "{code}"
        );
    }

    #[test]
    fn a_missing_package_is_named() {
        use CellMapObject::{AnnData, Seurat, SingleCellExperiment};
        let of = |kind, packages: &[(&str, &str)], cells| lacks(kind, &object(packages), cells);
        assert!(of(AnnData, &[], 1).unwrap().contains("matplotlib"));
        assert_eq!(of(AnnData, &[("matplotlib", "3.11")], 2_000_000), None);
        assert!(
            of(Seurat, &[("ggrastr", "1.0")], 1)
                .unwrap()
                .contains("ggplot2")
        );
        let plain = &[("ggplot2", "4.0.5")][..];
        assert_eq!(of(SingleCellExperiment, plain, SHAPES), None);
        assert_eq!(
            of(SingleCellExperiment, plain, SHAPES + 1).unwrap(),
            "A figure of 100,001 cells needs ggrastr or scattermore, to put its dots in a PDF as \
             a picture. This R has neither"
        );
        let scattermore = &[("ggplot2", "4.0.5"), ("scattermore", "1.2")][..];
        assert_eq!(of(Seurat, scattermore, 2_000_000), None);
    }

    #[test]
    fn older_packages_get_the_words_they_know() {
        let (place, source) = (
            place(),
            CellMapSource::Gene {
                name: "CD3E".into(),
                nth: None,
                matrix: CellMapMatrix::SeuratLayer {
                    assay: "RNA".into(),
                    layer: "data".into(),
                },
            },
        );
        let of = |ggplot2, seurat| {
            let object = object(&[("ggplot2", ggplot2), ("SeuratObject", seurat)]);
            let colour = Colour::Numbers {
                source: &source,
                title: "CD3E",
                scale: vec![(0.0, "#D4D4D4".into()), (1.0, "#008171".into())],
                low: 0.0,
                high: 3.0,
                below: false,
                above: true,
                said: ["0".into(), "3".into()],
                missing: None,
            };
            let mut figure = figure(CellMapObject::Seurat, &object, &place, colour);
            figure.names = vec![("B", [1.0, 2.0])];
            code(&figure)
        };
        let new = of("4.0.5", "5.4.0");
        assert!(new.contains("FetchData(pbmc, \"rna_CD3E\", layer = \"data\")"));
        assert!(new.contains("linewidth = 0"));
        let old = of("3.5.1", "4.1.4");
        assert!(old.contains("slot = \"data\")") && old.contains("label.size = 0"));
        assert!(new.contains("labels = c(\"0\", \"\u{2265} 3\")"), "{new}");
    }

    proptest! {
        /// Every cell once, by where its turn falls: what the code that R
        /// and Python run says.
        #[test]
        fn the_mixed_order_is_the_one_the_code_says(cells in 0_usize..3_000) {
            let order = mixed(cells);
            let turn: f64 = number(TURN).parse().unwrap();
            let at = |i: &u32| f64::from(*i + 1) * turn % 1.0;
            prop_assert!(order.is_sorted_by(|a, b| at(a) < at(b)));
            let mut all = order;
            all.sort_unstable();
            prop_assert!(all.into_iter().eq(0..cells as u32));
        }

        /// The number written is the number meant, and a rounded one is
        /// near it.
        #[test]
        fn numbers_are_written_as_they_are(v in prop::num::f64::NORMAL | prop::num::f64::ZERO, share in -1.0..1.0_f64) {
            prop_assert_eq!(number(v).parse::<f64>().unwrap(), v);
            let span = v.abs().clamp(1e-9, 1e9);
            let at = span * share;
            let written: f64 = near(at, span).parse().unwrap();
            prop_assert!((written - at).abs() <= span / 10_000.0, "{written} for {at}");
        }

        /// A scale's ends stay two numbers, the lower first.
        #[test]
        fn a_scales_ends_stay_apart(low in -1e6..1e6_f64, more in 1e-9..1e6_f64) {
            let high = low + more;
            prop_assume!(high > low);
            let [a, b] = ends(low, high).map(|v| v.parse::<f64>().unwrap());
            prop_assert!(a < b);
            let near = |x: f64, y: f64| (x - y).abs() <= y.abs() * 5e-6;
            prop_assert!(near(a, low) && near(b, high), "{a} {b} for {low} {high}");
        }

        /// Whatever its name, a group keeps its own colour, and no name
        /// gets out of its quotes into the code.
        #[test]
        fn a_group_keeps_its_colour_whatever_its_name(
            names in prop::collection::btree_set("[a-z\"'\\\\$#(){}\n\r\u{2028} ]{0,6}", 1..12),
            title in "[a-z\"'\\\\$\n]{0,5}",
            missing: bool,
            picked: bool,
        ) {
            let names: Vec<String> = names.into_iter().collect();
            let hex = |i: usize| format!("#0000{i:02X}");
            let (place, source) = (place(), by(&title));
            let cells: Vec<Option<String>> = vec![Some("A-1".into()), Some("B-1".into())];
            let listed = Listed::new(&cells, &CellSet::of(2, |i| i == 1));
            for (kind, equals) in [(CellMapObject::AnnData, ": "), (CellMapObject::Seurat, " = ")] {
                let object = object(&[("ggplot2", "4.0.5"), ("ggrastr", "1.0.3")]);
                let mut figure = figure(kind, &object, &place, Colour::Groups {
                    source: &source,
                    title: &title,
                    groups: names.iter().enumerate().map(|(i, n)| (n.as_str(), hex(i))).collect(),
                    hidden: false,
                    missing: missing.then(|| "#DEDEDE".into()),
                });
                figure.names = names.iter().map(|n| (n.as_str(), [0.0, 1.0])).collect();
                figure.picked = picked.then_some(Picked { cells: &listed, file: "f.txt" });
                let code = code(&figure);
                prop_assert!(!code.contains('\r'), "{code}");
                if kind == CellMapObject::Seurat && names[0].is_empty() {
                    let both = [names.iter().map(|n| literal(n)).collect::<Vec<_>>()];
                    let all: String = code.split_whitespace().collect();
                    for name in &both[0] {
                        let name: String = name.split_whitespace().collect();
                        prop_assert!(all.contains(&name));
                    }
                } else {
                    for (i, name) in names.iter().enumerate() {
                        let entry = format!("{}{equals}\"{}\"", literal(name), hex(i));
                        prop_assert!(code.contains(&entry), "{entry}\n{code}");
                    }
                }
                // Outside its strings, the code has as many opened brackets
                // as closed ones, and one more comment for each line said.
                let (mut quoted, mut escaped, mut open, mut comment) = (false, false, 0_i32, false);
                for c in code.chars() {
                    match c {
                        _ if escaped => escaped = false,
                        '\\' if quoted => escaped = true,
                        '\n' => {
                            prop_assert!(!quoted, "a line break in a string\n{code}");
                            comment = false;
                        }
                        '"' if !comment => quoted = !quoted,
                        '#' if !quoted => comment = true,
                        '\u{2028}' => prop_assert!(!comment, "a comment that breaks\n{code}"),
                        '(' | '[' | '{' if !quoted && !comment => open += 1,
                        ')' | ']' | '}' if !quoted && !comment => open -= 1,
                        _ => {}
                    }
                    prop_assert!(open >= 0);
                }
                prop_assert_eq!((open, quoted), (0, false), "{}", code);
            }
        }
    }
}
