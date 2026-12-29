//! The script Script and Methods… writes for a Compare Groups result
//! (`docs/design/stats-graphs-plan.md`, section 5, drawn as `p1-methods`):
//! `compare_groups()` from `stats.R` with named arguments a person can
//! read and change. It runs outside Sandhill with `scripts/sandhill-stats.R`
//! (a copy of [`STATS_R`]) beside it, and writes into `results/redrawn/`.

use sandhill_proto::{
    CompareAs, CompareSpec, CompareWith, GroupTest, Inside, LeftOut, OneRowIs, RepeatIs,
};

/// The statistics engine as Sandhill runs it, copied beside each script as
/// `scripts/sandhill-stats.R` so the two cannot drift.
pub const STATS_R: &str = include_str!("../../assets/quick/stats.R");

/// An R string in double quotes.
fn r(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A name for R's `c(name = value)`: backticks when it isn't a plain name.
fn r_name(name: &str) -> String {
    let plain = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_');
    if plain {
        name.to_string()
    } else {
        format!("`{}`", name.replace('`', "\\`"))
    }
}

/// Where a value left out is in the table's file, for its `list(…)`: the
/// script leaves out that one, whatever else has its names.
fn place(left: &LeftOut) -> String {
    left.at.as_ref().map_or(String::new(), |at| {
        format!(
            ", at = list(line = {}, column = {}, text = {})",
            at.line,
            at.column,
            r(&at.text)
        )
    })
}

fn vector(items: &[String]) -> String {
    format!(
        "c({})",
        items.iter().map(|s| r(s)).collect::<Vec<_>>().join(", ")
    )
}

/// The script for `spec` (as the app keeps it, paths relative to the
/// project), dated `date`, drawing its figure to `results/redrawn/<stem>`.
pub fn compare_script(spec: &CompareSpec, stem: &str, date: &str) -> String {
    compare_script_ran(spec, stem, date, None)
}

/// [`compare_script`], with the test that `ran` in the suggested one's place
/// as an experiment lacks a group: the script says so.
pub fn compare_script_ran(spec: &CompareSpec, stem: &str, date: &str, ran: Option<&str>) -> String {
    if let Some(xy) = &spec.xy {
        return fit_script(spec, xy, stem, date);
    }
    if let Some(sv) = &spec.survival {
        return survival_script(spec, sv, stem, date);
    }
    if let Some(ct) = &spec.counts {
        return counts_script(spec, ct, stem, date);
    }
    let one_row = match spec.one_row_is {
        OneRowIs::Sample => "sample",
        OneRowIs::Experiment => "experiment",
        OneRowIs::Repeat => "repeat",
        OneRowIs::Well => "well",
    };
    let compare_with = match spec.compare {
        CompareWith::Control => r(spec
            .control
            .as_deref()
            .or(spec.groups.first().map(String::as_str))
            .unwrap_or("")),
        CompareWith::EveryPair => r("every pair"),
        CompareWith::Pairs => format!(
            "list({})",
            spec.pairs
                .iter()
                .map(|[a, b]| vector(&[a.clone(), b.clone()]))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let compare_as = match spec.compare_as {
        CompareAs::Differences => "differences",
        CompareAs::Ratios => "ratios",
    };
    let test = match spec.test {
        None => "NULL".to_string(),
        Some(test) => r(match test {
            GroupTest::Anova => "anova",
            GroupTest::WelchAnova => "welch_anova",
            GroupTest::Kruskal => "kruskal",
            GroupTest::Friedman => "friedman",
            GroupTest::Student => "student",
            GroupTest::MannWhitney => "mann_whitney",
            GroupTest::Wilcoxon => "wilcoxon",
            GroupTest::Mixed => "mixed",
        }),
    };
    let left_out = if spec.left_out.is_empty() {
        "NULL".to_string()
    } else {
        format!(
            "list(\n    {}\n  )",
            spec.left_out
                .iter()
                .map(|l| format!(
                    "list(row = {}, group = {}, reason = {}{}{})",
                    r(&l.row),
                    r(&l.group),
                    r(&l.reason),
                    l.measure
                        .as_deref()
                        .map(|m| format!(", measure = {}", r(m)))
                        .unwrap_or_default(),
                    place(l)
                ))
                .collect::<Vec<_>>()
                .join(",\n    ")
        )
    };
    let o = &spec.options;
    let bar = match o.bar.as_str() {
        "sd" => "SD",
        "sem" => "SEM",
        _ => "95% interval",
    };
    let axis = o.axis.clone().unwrap_or_else(|| {
        if spec.compare_as == CompareAs::Ratios {
            "doubling".into()
        } else {
            "even".into()
        }
    });
    let colours = if o.colours.is_empty() {
        "NULL".to_string()
    } else {
        format!(
            "c({})",
            o.colours
                .iter()
                .map(|(group, colour)| format!("{} = {}", r_name(group), r(colour)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let optional = |value: &Option<String>| value.as_deref().map_or("NULL".to_string(), r);
    // The chosen pairs' adjustment, only when pairs are chosen.
    // Several measures (Q1129): the columns, and a two-column width for
    // a panel each.
    let several = if spec.measures.is_empty() {
        String::new()
    } else {
        format!(
            "\x20 measures = {}, group_column = {}, block_column = {},\n",
            vector(&spec.measures),
            optional(&spec.group_column),
            optional(&spec.block_column)
        )
    };
    // Two things varied (phase 2): the two things, what each repeat is,
    // and what is compared.
    let two_way = match spec.repeat_is {
        None => String::new(),
        Some(repeat_is) => format!(
            "\x20 two_things = {}, each_repeat_is = {},  # or \"sample\", \"experiment\", \"subject\"\n\
             \x20 compare_inside = {},  # or \"rows\", \"cells\", \"main\"\n",
            vector(&[
                spec.row_name.clone().unwrap_or_default(),
                spec.column_name.clone().unwrap_or_default()
            ]),
            r(match repeat_is {
                RepeatIs::Sample => "sample",
                RepeatIs::Experiment => "experiment",
                RepeatIs::Subject => "subject",
                RepeatIs::Repeat => "repeat",
            }),
            r(match spec.inside.unwrap_or_default() {
                Inside::Rows => "rows",
                Inside::Cells => "cells",
                Inside::Main => "main",
            })
        ),
    };
    // A table read another way as groups (phase 5, Q1212).
    let as_groups = match &spec.as_groups {
        None => String::new(),
        Some(sandhill_proto::AsGroups::Rows) => {
            "\x20 as_groups = \"rows\",  # each row a group, each other column a sample\n"
                .to_string()
        }
        Some(sandhill_proto::AsGroups::Times {
            value,
            group,
            event,
            event_value,
        }) => format!(
            "\x20 as_groups = list(times = list(value = {}, group = {}, event = {}, event_value = {})),\n",
            r(value),
            r(group),
            r(event),
            r(event_value)
        ),
    };
    // Several measures have a height of their own (80 mm), and more where one
    // row of them would cut a word, until one is typed.
    let (width_mm, height_mm) = if spec.measures.len() > 1 {
        (
            183,
            "NULL  # or a number: NULL is 80, or as high as two rows need where one would cut a word",
        )
    } else if spec.repeat_is.is_some() {
        (120, "80")
    } else {
        (89, "70")
    };
    let comparisons = if spec.compare == CompareWith::Pairs {
        format!(
            "\x20 comparisons = {},  # or \"holm\", \"bonferroni\", \"sidak\"\n",
            r(spec.correction.as_deref().unwrap_or("holm"))
        )
    } else {
        String::new()
    };
    let number = |value: Option<f64>| value.map_or("NULL".to_string(), |v| format!("{v}"));
    let names = if o.names.is_empty() {
        "NULL".to_string()
    } else {
        format!(
            "list({})",
            o.names
                .iter()
                .map(|(group, name)| format!("{} = {}", r_name(group), r(name)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let table = &spec.table;
    // `\x20`: a line ending in `\` swallows the next line's leading
    // spaces, so each argument's indent starts with an escaped space.
    format!(
        "# Compare groups, as Sandhill ran it on {date}. Change the arguments and run again;\n\
# it writes into results/redrawn/, never over what Sandhill saved.\n\
source(\"scripts/sandhill-stats.R\")\n\
compare_groups(\n\
\x20 table = {table},\n\
\x20 groups = {groups},\n\
\x20 row_names = {row_names},\n\
{several}{two_way}{as_groups}\x20 one_row_is = {one_row},       # or \"sample\", \"experiment\", \"repeat\", \"well\"\n\
\x20 compare_with = {compare_with},        # or \"every pair\", or a list of pairs\n\
\x20 compare_as = {compare_as},      # or \"differences\", \"ratios\"\n\
\x20 test = {test},             # NULL: the test the design suggests\n\
{ran}{comparisons}\x20 left_out = {left_out},\n\
\x20 values_name = {values_name}, unit = {unit},\n\
\x20 # How it looks (Options… in Sandhill).\n\
\x20 kind = {kind}, bar = {bar}, marks = {marks}, colours = {colours},\n\
\x20 text_size = {text_size}, axis = {axis}, axis_name = {axis_name}, title = {title},\n\
\x20 caption = {caption}, join = {join}, dot_size = {dot_size}, line_at = {line_at},\n\
\x20 marks_below_0.05_only = {significant_only}, axis_from = {axis_from}, axis_to = {axis_to},\n\
\x20 order = {order}, names = {names},\n\
\x20 output = \"results/redrawn\",\n\
\x20 file = {file}, width_mm = {width_mm}, height_mm = {height_mm}\n\
)\n",
        table = r(table),
        groups = vector(&spec.groups),
        row_names = if spec.row_names { "TRUE" } else { "FALSE" },
        one_row = r(one_row),
        compare_as = r(compare_as),
        ran = ran.map_or(String::new(), |test| format!(
            "  # Here an experiment lacks a group, so this ran: {test}.\n  \
             # It needs nlme; without it, only the experiments with every group are tested.\n"
        )),
        values_name = optional(&spec.values_name),
        unit = optional(&spec.unit),
        kind = r(&o.kind),
        bar = r(bar),
        marks = r(&o.marks),
        text_size = o.text_size,
        axis = r(&axis),
        axis_name = optional(&o.axis_name),
        title = optional(&o.title),
        caption = if o.caption { "TRUE" } else { "FALSE" },
        join = if o.join { "TRUE" } else { "FALSE" },
        dot_size = r(&o.dot_size),
        line_at = optional(&o.line_at),
        significant_only = if o.significant_only { "TRUE" } else { "FALSE" },
        axis_from = number(o.axis_from),
        axis_to = number(o.axis_to),
        order = r(&o.order),
        file = r(&format!("results/redrawn/{stem}-by-group.pdf")),
    )
}

/// X and Y's script (phase 3): `fit_xy()` with the request's arguments.
fn fit_script(spec: &CompareSpec, xy: &sandhill_proto::XySpec, stem: &str, date: &str) -> String {
    use sandhill_proto::{XyKind, XyRepeat};
    let optional = |value: &Option<String>| value.as_deref().map_or("NULL".to_string(), r);
    let number = |value: Option<f64>| value.map_or("NULL".to_string(), |v| format!("{v}"));
    let series = format!(
        "list({})",
        xy.series
            .iter()
            .map(|s| format!(
                "list(name = {}, columns = c({}), reps = {})",
                r(&s.name),
                s.columns
                    .iter()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                vector(&s.reps)
            ))
            .collect::<Vec<_>>()
            .join(",\n           ")
    );
    let kind = match xy.kind {
        XyKind::Curve => "curve",
        XyKind::Line => "line",
        XyKind::Standard => "standard",
    };
    let repeat = match xy.repeat_is.unwrap_or(XyRepeat::Experiment) {
        XyRepeat::Experiment => "experiment",
        XyRepeat::Separate => "separate",
        XyRepeat::Wells => "wells",
    };
    let curve = xy.model.map_or("NULL".to_string(), |m| {
        r(serde_json::to_value(m)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
            .as_str())
    });
    let left_out = if spec.left_out.is_empty() {
        "NULL".to_string()
    } else {
        format!(
            "list({})",
            spec.left_out
                .iter()
                .map(|l| format!(
                    "list(row = {}, group = {}, reason = {}{})",
                    r(&l.row),
                    r(&l.group),
                    r(&l.reason),
                    place(l)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let o = &spec.options;
    let colours = if o.colours.is_empty() {
        "NULL".to_string()
    } else {
        format!(
            "c({})",
            o.colours
                .iter()
                .map(|(group, colour)| format!("{} = {}", r_name(group), r(colour)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let what = match xy.kind {
        XyKind::Curve => "Fit a curve",
        XyKind::Line => "Fit a line",
        XyKind::Standard => "Read off a standard curve",
    };
    format!(
        "# {what}, as Sandhill ran it on {date}. Change the arguments and run again;\n\
# it writes into results/redrawn/, never over what Sandhill saved.\n\
source(\"scripts/sandhill-stats.R\")\n\
fit_xy(\n\
\x20 table = {table},\n\
\x20 kind = {kind},            # or \"curve\", \"line\", \"standard\"\n\
\x20 x_column = {x_column}, names_column = {names_column}, header_lines = {header_lines},\n\
\x20 series = {series},\n\
\x20 each_repeat_is = {repeat},  # or \"experiment\", \"separate\", \"wells\"\n\
\x20 curve = {curve},  # NULL: the curve the table suggests\n\
\x20 bottom_fixed_at = {bottom}, top_fixed_at = {top},\n\
\x20 fit = {fit},             # or \"one\": one curve through every value\n\
\x20 compare = {compare}, correlation = {correlation},  # or \"all\", \"none\"; \"pearson\", \"spearman\"\n\
\x20 dilution = {dilution}, weights = {weights},  # a standard curve's: \"auto\", \"equal\", \"1/Y\", \"1/Y2\"\n\
\x20 x_name = {x_name}, x_unit = {x_unit}, row_word = {row_word}, rows_word = {rows_word},\n\
\x20 values_name = {values_name}, unit = {unit},\n\
\x20 left_out = {left_out},\n\
\x20 # How it looks (Options… in Sandhill).\n\
\x20 colours = {colours}, text_size = {text_size}, title = {title}, axis_name = {axis_name},\n\
\x20 caption = {caption}, dot_size = {dot_size},\n\
\x20 output = \"results/redrawn\",\n\
\x20 file = {file}, width_mm = 120, height_mm = 90\n\
)\n",
        table = r(&spec.table),
        x_column = xy.x_column,
        names_column = xy
            .names_column
            .map_or("NULL".to_string(), |c| c.to_string()),
        header_lines = xy.header_lines,
        repeat = r(repeat),
        kind = r(kind),
        bottom = number(xy.fix_bottom),
        top = number(xy.fix_top),
        fit = r(xy.combine.as_deref().unwrap_or("each")),
        compare = r(xy.compare.as_deref().unwrap_or("ic50")),
        correlation = r(xy.correlation.as_deref().unwrap_or("pearson")),
        dilution = number(xy.dilution),
        weights = xy.weights.map_or("NULL".to_string(), |w| r(&word_of(&w))),
        x_name = optional(&xy.x_name),
        x_unit = optional(&xy.x_unit),
        row_word = optional(&xy.row_word),
        rows_word = optional(&xy.rows_word),
        values_name = optional(&spec.values_name),
        unit = optional(&spec.unit),
        text_size = o.text_size,
        title = optional(&o.title),
        axis_name = optional(&o.axis_name),
        caption = if o.caption { "TRUE" } else { "FALSE" },
        dot_size = r(&o.dot_size),
        file = r(&format!("results/redrawn/{stem}-fit.pdf")),
    )
}

/// An R value's text for an option: its string, or NULL.
fn optional_r(value: &Option<String>) -> String {
    value.as_deref().map_or("NULL".to_string(), r)
}

/// The figure's colours as `c(name = "#...")`, or NULL.
fn colours_r(o: &sandhill_proto::GroupFigureOptions) -> String {
    if o.colours.is_empty() {
        "NULL".to_string()
    } else {
        format!(
            "c({})",
            o.colours
                .iter()
                .map(|(group, colour)| format!("{} = {}", r_name(group), r(colour)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

/// An enum's name as serde writes it (`mantel_haenszel`).
fn word_of<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Time to an event's script (phase 4): `compare_survival()` with the
/// request's arguments.
fn survival_script(
    spec: &CompareSpec,
    sv: &sandhill_proto::SurvivalSpec,
    stem: &str,
    date: &str,
) -> String {
    let column = |c: Option<usize>| c.map_or("NULL".to_string(), |c| c.to_string());
    let left_out = if spec.left_out.is_empty() {
        "NULL".to_string()
    } else {
        format!(
            "list({})",
            spec.left_out
                .iter()
                .map(|l| {
                    format!(
                        "list(row = {}, reason = {}{})",
                        r(&l.row),
                        r(&l.reason),
                        place(l)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let o = &spec.options;
    format!(
        "# Compare survival, as Sandhill ran it on {date}. Change the arguments and run\n\
# again; it writes into results/redrawn/, never over what Sandhill saved.\n\
source(\"scripts/sandhill-stats.R\")\n\
compare_survival(\n\
\x20 table = {table},\n\
\x20 layout = {layout},  # or \"rows\" (one row a person), \"prism\" (Prism's layout)\n\
\x20 time_column = {time}, event_column = {event}, group_column = {group}, names_column = {names},\n\
\x20 event_value = {value},  # the value that means it happened\n\
\x20 groups = {groups},\n\
\x20 test = {test},  # or \"logrank\", \"gehan\", \"stratified\", \"trend\"\n\
\x20 hazard_ratio = {hazard},  # or \"cox\", \"mantel_haenszel\"\n\
\x20 three_or_more = {three},  # or \"pairs\" (then each pair, Holm's), \"all\"\n\
\x20 strata_column = {strata}, strata_name = {strata_name},\n\
\x20 time_name = {time_name}, time_unit = {time_unit}, event_name = {event_name},\n\
\x20 event_word = {event_word}, without_word = {without_word}, events_word = {events_word},\n\
\x20 person_word = {person_word}, people_word = {people_word}, group_name = {group_name},\n\
\x20 on_words = {on_words}, y_name = {y_name},\n\
\x20 left_out = {left_out},\n\
\x20 # How it looks (Options… in Sandhill).\n\
\x20 colours = {colours}, text_size = {text_size}, title = {title}, axis_name = {axis_name},\n\
\x20 caption = {caption},\n\
\x20 output = \"results/redrawn\",\n\
\x20 file = {file}, width_mm = 120, height_mm = 100\n\
)\n",
        table = r(&spec.table),
        layout = r(&word_of(&sv.layout)),
        time = sv.time_column,
        event = sv.event_column,
        group = column(sv.group_column),
        names = column(sv.names_column),
        value = r(&sv.event_value),
        groups = if sv.groups.is_empty() {
            "NULL".to_string()
        } else {
            vector(&sv.groups)
        },
        test = r(&word_of(&sv.test)),
        hazard = r(&word_of(&sv.hazard)),
        three = r(sv.three.as_deref().unwrap_or("pairs")),
        strata = column(sv.strata_column),
        strata_name = optional_r(&sv.strata_name),
        time_name = optional_r(&sv.time_name),
        time_unit = optional_r(&sv.time_unit),
        event_name = optional_r(&sv.event_name),
        event_word = optional_r(&sv.event_word),
        without_word = optional_r(&sv.without_word),
        events_word = optional_r(&sv.events_word),
        person_word = optional_r(&sv.person_word),
        people_word = optional_r(&sv.people_word),
        group_name = optional_r(&sv.group_name),
        on_words = if sv.on_words { "TRUE" } else { "FALSE" },
        y_name = optional_r(&sv.y_name),
        colours = colours_r(o),
        text_size = o.text_size,
        title = optional_r(&o.title),
        axis_name = optional_r(&o.axis_name),
        caption = if o.caption { "TRUE" } else { "FALSE" },
        file = r(&format!("results/redrawn/{stem}-survival.pdf")),
    )
}

/// Counts' script (phase 4): `test_counts()` with the request's arguments.
fn counts_script(
    spec: &CompareSpec,
    ct: &sandhill_proto::CountsSpec,
    stem: &str,
    date: &str,
) -> String {
    let column = |c: Option<usize>| c.map_or("NULL".to_string(), |c| c.to_string());
    let names = |v: &[String]| {
        if v.is_empty() {
            "NULL".to_string()
        } else {
            vector(v)
        }
    };
    let o = &spec.options;
    format!(
        "# Test the counts, as Sandhill ran it on {date}. Change the arguments and run\n\
# again; it writes into results/redrawn/, never over what Sandhill saved.\n\
source(\"scripts/sandhill-stats.R\")\n\
test_counts(\n\
\x20 table = {table},\n\
\x20 layout = {layout},  # or \"counts\", \"people\" (one row a person, counted here)\n\
\x20 rows = {rows}, columns = {columns},\n\
\x20 row_column = {row_column}, column_column = {column_column},\n\
\x20 each_count_is = {each},  # or \"person\", \"cells\"\n\
\x20 compare_with = {control},\n\
\x20 test = {test},  # NULL: Fisher's for 2 by 2 or a small box, else chi-square; or \"fisher\", \"chisq\", \"trend\"\n\
\x20 three_or_more = {three},  # or \"pairs\" (then each pair, Holm's), \"all\"\n\
\x20 ordered = {ordered},\n\
\x20 rows_name = {rows_name}, rows_plural = {rows_plural}, rows_word = {rows_word},\n\
\x20 columns_name = {columns_name}, columns_plural = {columns_plural},\n\
\x20 count_word = {count_word}, count_word_one = {count_word_one}, outcome = {outcome},\n\
\x20 # How it looks (Options… in Sandhill).\n\
\x20 colours = {colours}, text_size = {text_size}, title = {title}, axis_name = {axis_name},\n\
\x20 caption = {caption},\n\
\x20 output = \"results/redrawn\",\n\
\x20 file = {file}, width_mm = 89, height_mm = 90\n\
)\n",
        table = r(&spec.table),
        layout = r(&word_of(&ct.layout)),
        rows = names(&ct.rows),
        columns = names(&ct.columns),
        row_column = column(ct.row_column),
        column_column = column(ct.column_column),
        each = r(&ct.each_is.map_or("person".to_string(), |e| word_of(&e))),
        control = optional_r(&ct.control),
        test = ct.test.map_or("NULL".to_string(), |t| r(&word_of(&t))),
        three = r(ct.three.as_deref().unwrap_or("pairs")),
        ordered = if ct.ordered { "TRUE" } else { "FALSE" },
        rows_name = optional_r(&ct.rows_name),
        rows_plural = optional_r(&ct.rows_plural),
        rows_word = optional_r(&ct.rows_word),
        columns_name = optional_r(&ct.columns_name),
        columns_plural = optional_r(&ct.columns_plural),
        count_word = optional_r(&ct.count_word),
        count_word_one = optional_r(&ct.count_word_one),
        outcome = optional_r(&ct.outcome),
        colours = colours_r(o),
        text_size = o.text_size,
        title = optional_r(&o.title),
        axis_name = optional_r(&o.axis_name),
        caption = if o.caption { "TRUE" } else { "FALSE" },
        file = r(&format!("results/redrawn/{stem}-counts.pdf")),
    )
}

/// A figure page's script (phase 5): the page's request, each panel its
/// table's own, put together again by `figure_page()` into
/// `results/redrawn/<stem>.pdf`. The request is kept as Sandhill sent it,
/// paths relative to the project.
pub fn page_script(spec: &sandhill_proto::FigurePageSpec, stem: &str, date: &str) -> String {
    let mut page = spec.clone();
    page.figure = None;
    let json = serde_json::to_string_pretty(&page).unwrap_or_default();
    format!(
        "# A figure page, as Sandhill drew it on {date}: each panel drawn again by its\n\
# table's own request at its place's size, every word at {pt} pt, the letters at 8 pt.\n\
# Change the request and run again; it writes into results/redrawn/, never over\n\
# what Sandhill saved.\n\
source(\"scripts/sandhill-stats.R\")\n\
page <- r\"---[\n{json}\n]---\"\n\
figure_page(page, file = {file})\n",
        pt = spec.text_pt,
        file = r(&format!("results/redrawn/{stem}.pdf")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::{GroupFigureOptions, LeftOut};

    /// The code goes into the person's project and on to others: the numbers
    /// of our own questions (Q1152), our plans' files, phases and sections,
    /// and who decided what when mean nothing there, in a comment either.
    #[test]
    fn the_code_saved_beside_a_script_holds_none_of_our_own_notes() {
        let numbered = |line: &str| {
            let mut after_q = line.split('Q').skip(1);
            after_q.any(|t| t.bytes().take_while(u8::is_ascii_digit).count() >= 3)
        };
        assert!(numbered("# (Q1152)") && !numbered("# Q1 to Q3"));
        // "phase 2", "(section 5)"; "one-phase decay" is a curve's name.
        let ours = |line: &str| {
            let counted = |word: &str| {
                let mut after = line.split(word).skip(1);
                after.any(|t| t.starts_with(|c: char| c.is_ascii_digit()))
            };
            let files = ["docs/", "tests/", ".rs`", "Juanjose"];
            files.iter().any(|f| line.contains(f)) || counted("phase ") || counted("section ")
        };
        assert!(ours("# X and Y (phase 3 of docs/design/a-plan.md)"));
        assert!(ours("  # (section 5)") && ours("# counts once (Juanjose, 2026-12-27)."));
        let ours = |line: &&str| numbered(line) || ours(line);
        let found: Vec<&str> = STATS_R.lines().filter(ours).collect();
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn the_script_names_every_choice_and_quotes_odd_names() {
        let mut options = GroupFigureOptions::default();
        options
            .colours
            .insert("R1881 + Enza".into(), "#00A087".into());
        options
            .names
            .insert("R1881 + Enza".into(), "With enzalutamide".into());
        options.order = "mean_down".into();
        options.axis_from = Some(0.5);
        options.line_at = Some("median".into());
        options.significant_only = true;
        let spec = CompareSpec {
            table: "tables/psa-elisa.tsv".into(),
            groups: vec!["Vehicle".into(), "R1881 + Enza".into()],
            row_names: true,
            one_row_is: OneRowIs::Experiment,
            compare: CompareWith::Control,
            control: Some("Vehicle".into()),
            pairs: Vec::new(),
            correction: None,
            compare_as: CompareAs::Ratios,
            test: Some(GroupTest::Friedman),
            left_out: vec![LeftOut {
                row: "Exp 2".into(),
                group: "Vehicle".into(),
                reason: "below the kit's \"range\"".into(),
                measure: None,
                ..Default::default()
            }],
            values_name: Some("PSA in the medium".into()),
            unit: Some("ng/mL".into()),
            options,
            output: None,
            figure: None,
            sandhill: None,
            measures: Vec::new(),
            group_column: None,
            block_column: None,
            repeat_is: None,
            inside: None,
            rows: Vec::new(),
            row_name: None,
            column_name: None,
            xy: None,
            survival: None,
            counts: None,
            as_groups: None,
        };
        // Several measures: no height until one is typed.
        let measured = CompareSpec {
            measures: vec!["TNF".into(), "IL-6".into()],
            ..spec.clone()
        };
        for (spec, size) in [
            (&spec, "width_mm = 89, height_mm = 70\n)"),
            (
                &measured,
                "width_mm = 183, height_mm = NULL  # or a number: ",
            ),
        ] {
            let script = compare_script(spec, "psa-elisa", "2026-12-09");
            assert!(script.contains(size), "{script}");
        }
        let script = compare_script(&spec, "psa-elisa", "2026-12-09");
        // Each argument is indented two spaces inside compare_groups().
        assert!(script.contains("compare_groups(\n  table = "), "{script}");
        assert!(script.contains("\n  file = "), "{script}");
        for want in [
            "source(\"scripts/sandhill-stats.R\")",
            "table = \"tables/psa-elisa.tsv\"",
            "groups = c(\"Vehicle\", \"R1881 + Enza\")",
            "one_row_is = \"experiment\"",
            "compare_with = \"Vehicle\"",
            "compare_as = \"ratios\"",
            "test = \"friedman\"",
            "list(row = \"Exp 2\", group = \"Vehicle\", reason = \"below the kit's \\\"range\\\"\")",
            "colours = c(`R1881 + Enza` = \"#00A087\")",
            "axis = \"doubling\"",
            "file = \"results/redrawn/psa-elisa-by-group.pdf\"",
            "dot_size = \"medium\", line_at = \"median\"",
            "marks_below_0.05_only = TRUE, axis_from = 0.5, axis_to = NULL",
            "order = \"mean_down\", names = list(`R1881 + Enza` = \"With enzalutamide\")",
        ] {
            assert!(script.contains(want), "{want}\n{script}");
        }
        assert!(!script.contains("lacks a group"), "{script}");
        let ran = compare_script_ran(&spec, "psa", "2026-12-28", Some("a mixed model"));
        let want = "the test the design suggests\n  # Here an experiment lacks a group, so this ran: a mixed model.\n  # It needs nlme; without it, only the experiments with every group are tested.\n  left_out = ";
        assert!(ran.contains(want), "{ran}");
    }
}
