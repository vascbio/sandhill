//! A figure's colours: the names they go by, and the palettes that
//! Options… offers. A colour picked is a name's own and follows it
//! (`named`); a group that comes after they were picked is drawn with the
//! next one of the same palette, which What we know doesn't keep: only what
//! the person picked is a group's own.

use std::collections::BTreeMap;

use sandhill_proto::{GroupFigureOptions, MeasureFacts, NPG_GROUPS, OKABE_ITO_GROUPS, XyKind};

use super::grid::Grid;
use super::{counts, spec, xy};

/// Sandhill's for the parts of a stacked bar (`stats.R`'s
/// `figure_shares`): the first outcome stands out, the second is grey.
const OUTCOMES: [&str; 6] = [
    "#4DBBD5", "#D9D9D9", "#00A087", "#3C5488", "#F39B7F", "#8491B4",
];

/// What the figure colours, by the names that `stats.R` has for them: the
/// groups, X and Y's series, or a table of counts' outcomes.
pub fn names(facts: &MeasureFacts, grid: &Grid) -> Vec<String> {
    let counts = facts.counts.as_ref();
    if let Some(shape) = counts.and_then(|c| counts::shape(grid, c.picked)) {
        return counts::names(grid, &shape).1;
    }
    let xy = facts.xy.as_ref();
    if let Some(shape) = xy.and_then(|x| xy::shape(grid, x.picked)) {
        return shape.series.iter().map(xy::series_name).collect();
    }
    spec::group_names(facts, grid)
}

/// The colour picked for `name`. Until 26 December 2026 an unnamed series'
/// was kept by no name.
fn picked<'a>(options: &'a GroupFigureOptions, name: &str) -> Option<&'a String> {
    let unnamed = || options.colours.get("").filter(|_| name == xy::UNNAMED);
    options.colours.get(name).or_else(unnamed)
}

/// Sandhill's palette for the table's figure, as `stats.R` draws it.
pub fn sandhill(facts: &MeasureFacts) -> &'static [&'static str] {
    let line = facts.xy.as_ref().is_some_and(|x| x.kind == XyKind::Line);
    match facts.counts {
        Some(_) => &OUTCOMES,
        None if line => &NPG_GROUPS[1..2],
        None => &NPG_GROUPS,
    }
}

/// `palette` over `names`, by their order.
pub fn in_order(names: &[String], palette: &[&str]) -> BTreeMap<String, String> {
    let colours = palette.iter().cycle().map(|c| c.to_string());
    names.iter().cloned().zip(colours).collect()
}

/// The palette that every one of `colours` is of.
fn palette_of<'a>(
    mut colours: impl Iterator<Item = &'a String> + Clone,
    facts: &MeasureFacts,
) -> Option<&'static [&'static str]> {
    [sandhill(facts), &OKABE_ITO_GROUPS]
        .into_iter()
        .find(|palette| colours.clone().all(|c| palette.contains(&c.as_str())))
        .filter(|_| colours.next().is_some())
}

/// Which colours the options hold: Sandhill's, Colour-blind safe, or the
/// person's own.
pub fn scheme(
    facts: &MeasureFacts,
    options: &GroupFigureOptions,
    names: &[String],
) -> &'static str {
    let picked = names.iter().filter_map(|name| picked(options, name));
    if picked.clone().next().is_none() {
        return "Sandhill’s";
    }
    match palette_of(picked, facts) {
        None => "Your own",
        Some(palette) if palette == OKABE_ITO_GROUPS => "Colour-blind safe",
        Some(_) => "Sandhill’s",
    }
}

/// The colour of each name, once some were picked: a group that came since
/// has the first of their palette that no other has. None were picked: none,
/// and the figure takes Sandhill's.
pub fn shown(facts: &MeasureFacts, grid: &Grid) -> BTreeMap<String, String> {
    let options = &facts.options;
    if options.colours.is_empty() {
        return BTreeMap::new();
    }
    let names = names(facts, grid);
    let palette = palette_of(options.colours.values(), facts).unwrap_or(sandhill(facts));
    let its = |name: &String| Some((name.clone(), picked(options, name)?.clone()));
    let mut colours: BTreeMap<String, String> = names.iter().filter_map(its).collect();
    for (at, name) in names.iter().enumerate() {
        if !colours.contains_key(name) {
            let free = |c: &&&str| !colours.values().any(|taken| taken == *c);
            let colour = palette.iter().find(free);
            let colour = colour.unwrap_or(&palette[at % palette.len()]).to_string();
            colours.insert(name.clone(), colour);
        }
    }
    colours
}
