//! The options dialog (drawn as `fo` in `docs/design/ui/figure-options/`):
//! the figure as large as fits on the left, a 280-point column of options
//! in groups on the right, Reset to Sandhill's, Preview, Cancel and Keep
//! under them. A card on the floating surface over the window, the page
//! under it left as it was and where it was scrolled to; changes draw
//! nothing until Preview or Keep (Juanjose, 2026-12-15: "最好用新对话窗口来
//! 设置参数，而不是新的页面").

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{
    FigureOption, LABELLED_CHOICES, NAMED_COLOURS, QuickColourScheme, QuickColours, QuickDots,
    QuickFactorPalette, QuickPlot, QuickRequest, TEXT_SIZES, colour_name, dots_choices,
    has_average, look_alike, parse_colour, shows_groups,
};

use super::super::view::{Shown, bold, row, t, thumbnail_box};
use super::{Panel, Swatch, redraws};
use crate::icons::icon;
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _};
use crate::quick::view::{field, gp, line, small_button};
use crate::welcome::widgets::{Kind, checkbox, wrapping_checkbox};
use crate::workbench::Workbench;

/// The options' column, and the width of a label in it.
const COLUMN: f32 = 280.0;
/// The figure's widest: as large as fits beside the column with the
/// buttons still in view at the window's first size (the drawing's 470).
const FIGURE: f32 = 560.0;
const LABEL: f32 = 104.0;
const CONTROL: f32 = COLUMN - LABEL - look::GAP_6;

type Act = Rc<dyn Fn()>;

/// The dialog over the window while a figure's Options… is open, in every
/// Guide whose figures have it. Mounted once, beside the window's other
/// cards; Escape is Cancel.
pub fn dialog(wb: &Workbench) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        let open = wb.guide.options.get()?;
        let s = super::super::view::shown(&wb)?;
        let scrim = look::palette().scrim;
        Some(
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .bg(scrim)
                .test_id("figure-options-dialog")
                .child(panel(&s, &open)),
        )
    })
    .into_element()
}

/// The dialog's card.
pub fn panel(s: &Shown, panel: &Panel) -> View {
    let p = gp();
    let wb = s.wb.clone();
    let escape = wb.clone();
    look::on_escape(move || escape.figure_options_cancel());
    let status = if panel.keeping {
        "Keeping…"
    } else if panel.waiting {
        "Waiting for R…"
    } else if panel.drawing.is_some() {
        "Drawing…"
    } else if panel.drawn.is_some() && panel.drawn != Some(panel.generation) {
        "Changed: Preview draws it, Keep saves it."
    } else {
        ""
    };
    let head = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .child(bold(format!("{} options", panel.label)))
        .children(
            panel
                .comparison
                .as_ref()
                .map(|c| line(format!("· {c}"), p.muted)),
        )
        .child(view().flex_1())
        .child(line(status, p.muted).test_id("figure-options-status"));
    let mut figure = view()
        .flex_1()
        .min_w(px(0.0))
        .max_w(px(FIGURE))
        .gap(px(look::GAP_4))
        .child(thumbnail_box(panel.preview.clone(), "Drawing…").test_id("figure-options-picture"));
    if let Some(note) = &panel.note {
        figure = figure.child(line(note.clone(), p.err).test_id("figure-options-note"));
    }
    if panel.figure.fold_change_limit.is_some() || panel.figure.significance_limit.is_some() {
        figure = figure.child(line(
            "Dots beyond an axis limit are drawn at its edge.",
            p.muted,
        ));
    }
    let body = view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_12))
        .child(figure)
        .child(options(s, panel));
    // Taller than the window, the options scroll inside the card; its head
    // and buttons stay in view.
    let mut card = view()
        .w(px(FIGURE + look::GAP_12 + COLUMN + 2.0 * look::CARD_PAD))
        .max_w(relative(0.95))
        .max_h(relative(0.92))
        .gap(px(look::GAP_8))
        .p(px(look::CARD_PAD))
        .on_float()
        .rises_in()
        .test_id("figure-options")
        // A click on the card is not outside it.
        .on_press(|| {})
        .child(head)
        .child(scroll().flex_shrink(1.0).min_h(px(0.0)).child(body));
    if let Some(tick) = same_for_all(s, panel) {
        card = card.child(tick);
    }
    card.child(foot(s, panel))
}

/// The options in groups, each only where the figure has them.
fn options(s: &Shown, panel: &Panel) -> View {
    let mut col = view()
        .w(px(COLUMN))
        .flex_none()
        .gap(px(look::GAP_8))
        .test_id("figure-options-column");
    if panel.edits_cutoffs()
        && let Some(inputs) = s.q.inputs
    {
        let cutoff_field = |label, input, id| option_row(label, typed_field(&s.wb, input, "", id));
        let title = if panel.settings.regions {
            "Changed regions cutoffs"
        } else {
            "Changed genes cutoffs"
        };
        let mut cutoffs = view()
            .gap(px(look::GAP_4))
            .child(bold(title))
            .child(cutoff_field(
                "Adjusted p below",
                inputs.figure_padj_cutoff,
                "figure-padj-cutoff",
            ));
        if !panel.settings.omnibus {
            cutoffs = cutoffs.child(cutoff_field(
                "|log₂ FC| above",
                inputs.figure_lfc_cutoff,
                "figure-lfc-cutoff",
            ));
        }
        cutoffs = cutoffs.child(line(
            "Keep applies these cutoffs to the whole step.",
            gp().muted,
        ));
        col = col.child(cutoffs);
    }
    if panel.has(FigureOption::ColourBy)
        || panel.has(FigureOption::HeatmapFactors)
        || panel.has(FigureOption::ShapeBy)
    {
        col = col.child(by_factor(s, panel));
    }
    if panel.has(FigureOption::Colours) {
        col = col.child(colours(s, panel));
    }
    if panel.has(FigureOption::Tracks) || panel.has(FigureOption::ScaleLimit) {
        col = col.child(tracks(s, panel));
    }
    if [
        FigureOption::Labelled,
        FigureOption::LabelGenes,
        FigureOption::GenesShown,
        FigureOption::GeneNames,
        FigureOption::OnlyNamedGenes,
        FigureOption::SampleNames,
        FigureOption::Terms,
        FigureOption::Wrap,
    ]
    .iter()
    .any(|&o| panel.has(o))
    {
        col = col.child(labels(s, panel));
    }
    if panel.has(FigureOption::TextSize)
        || panel.has(FigureOption::Dots)
        || panel.has(FigureOption::Bars)
    {
        col = col.child(text_and_dots(s, panel));
    }
    if panel.has(FigureOption::FoldChangeLimit) || panel.has(FigureOption::SignificanceLimit) {
        col = col.child(axes(s, panel));
    }
    if panel.has(FigureOption::GroupTitles)
        || panel.has(FigureOption::PanelTitles)
        || panel.has(FigureOption::Title)
    {
        col = col.child(titles(s, panel));
    }
    col
}

/// Quality check's figures: Colour by… any factor, the grouping first
/// and by default, and the PCA's Shape by… none or a factor (Juanjose,
/// 2026-12-14, Q1363). They only draw the figure again. A factor chosen
/// that the analysis no longer has falls back, and the panel says so.
fn by_factor(s: &Shown, panel: &Panel) -> View {
    let wb = &s.wb;
    let p = gp();
    let samples = &panel.settings.samples;
    let grouping = panel
        .factors
        .iter()
        .find(|f| {
            f.assignments
                .iter()
                .any(|(sample, _)| samples.contains(sample))
        })
        .map(|f| f.name.clone());
    let present = |name: &Option<String>| {
        name.clone()
            .filter(|n| panel.factors.iter().any(|f| &f.name == n))
    };
    let mut g = group("Samples");
    if panel.has(FigureOption::ColourBy) {
        let shown = present(&panel.figure.colour_by)
            .or_else(|| grouping.clone())
            .unwrap_or_default();
        let items = panel
            .factors
            .iter()
            .map(|f| {
                let is_grouping = Some(&f.name) == grouping.as_ref();
                let name = f.name.clone();
                Some((
                    if is_grouping {
                        format!("{} (the grouping)", f.name)
                    } else {
                        f.name.clone()
                    },
                    f.name == shown,
                    act(wb, move |panel| {
                        panel.figure.colour_by = (!is_grouping).then(|| name.clone())
                    }),
                ))
            })
            .collect();
        g = g.child(option_row(
            "Colour by",
            dropdown(&shown, None, CONTROL, "figure-options-colour-by", items),
        ));
    }
    if panel.has(FigureOption::HeatmapFactors) {
        let selected = &panel.figure.heatmap_factors;
        let shown: Vec<_> = selected
            .iter()
            .filter(|name| panel.available_factors().any(|f| f.name == **name))
            .map(String::as_str)
            .collect();
        let mut items = vec![
            Some((
                "The grouping".to_owned(),
                selected.is_empty(),
                act(wb, |panel| panel.figure.heatmap_factors.clear()),
            )),
            None,
        ];
        items.extend(panel.available_factors().map(|f| {
            let name = f.name.clone();
            let position = shown.iter().position(|n| *n == name);
            Some((
                position.map_or_else(|| name.clone(), |at| format!("{}. {name}", at + 1)),
                position.is_some(),
                act(wb, move |p| p.toggle_heatmap_factor(&name)),
            ))
        }));
        let label = match shown.as_slice() {
            [] => "The grouping".to_owned(),
            [name] => (*name).to_owned(),
            _ => format!("{} factors", shown.len()),
        };
        g = g.child(option_row(
            "Colour by",
            dropdown(
                &label,
                None,
                CONTROL,
                "figure-options-heatmap-factors",
                items,
            ),
        ));
        if shown.len() > 1 {
            g = g.child(
                line(format!("Sample order: {}", shown.join(" → ")), p.muted)
                    .test_id("figure-options-heatmap-order"),
            );
        }
    }
    if panel.has(FigureOption::ShapeBy) {
        let shown = present(&panel.figure.shape_by);
        let mut items = vec![
            Some((
                "None".to_string(),
                shown.is_none(),
                act(wb, |panel| panel.figure.shape_by = None),
            )),
            None,
        ];
        items.extend(panel.factors.iter().map(|f| {
            let name = f.name.clone();
            Some((
                f.name.clone(),
                Some(&f.name) == shown.as_ref(),
                act(wb, move |panel| panel.figure.shape_by = Some(name.clone())),
            ))
        }));
        g = g.child(option_row(
            "Shape by",
            dropdown(
                shown.as_deref().unwrap_or("None"),
                None,
                CONTROL,
                "figure-options-shape-by",
                items,
            ),
        ));
    }
    for gone in panel.gone() {
        let said = if panel.figure.heatmap_factors.contains(&gone) {
            format!("{gone} has no samples in this heatmap.")
        } else if panel.figure.colour_by.as_ref() == Some(&gone) {
            format!(
                "{gone} is no longer a factor, so the samples are coloured by {}, the grouping.",
                grouping.clone().unwrap_or_default()
            )
        } else {
            format!("{gone} is no longer a factor, so the dots have one shape.")
        };
        g = g.child(line(said, p.warn).test_id("figure-options-factor-gone"));
    }
    g
}

/// A Signal figure's tracks: Groups or Every sample, and its scale,
/// fitted or up to a number (genome-browser-plan, section 6).
fn tracks(s: &Shown, panel: &Panel) -> View {
    let wb = &s.wb;
    let mut g = group("Tracks");
    if panel.has(FigureOption::Tracks) {
        let every = panel.figure.every_sample.unwrap_or(false);
        let items = [("Groups", false), ("Every sample", true)]
            .into_iter()
            .map(|(word, on)| {
                Some((
                    word.to_string(),
                    on == every,
                    act(wb, move |panel| panel.figure.every_sample = Some(on)),
                ))
            })
            .collect();
        g = g.child(option_row(
            "Shown",
            dropdown(
                if every { "Every sample" } else { "Groups" },
                None,
                CONTROL,
                "figure-options-tracks",
                items,
            ),
        ));
    }
    if panel.has(FigureOption::ScaleLimit)
        && let Some(inputs) = wb.with_quick_untracked(|q| q.inputs).flatten()
    {
        g = g.child(option_row(
            "Scale up to",
            typed_field(wb, inputs.figure_scale, "Fitted", "figure-options-scale"),
        ));
    }
    g
}

fn group(name: &str) -> View {
    view().gap(px(look::GAP_4)).child(bold(name.to_string()))
}

/// A label and its control, on one line.
fn option_row(label: &str, control: View) -> View {
    let p = gp();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .min_w(px(0.0))
        .child(
            line(label.to_string(), p.muted)
                .w(px(LABEL))
                .flex_none()
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail),
        )
        .child(control)
}

/// A dropdown's face; its menu of `items` (`None` separates).
fn dropdown(
    value: &str,
    swatch: Option<&str>,
    width: f32,
    id: &str,
    items: Vec<Option<(String, bool, Act)>>,
) -> View {
    let p = gp();
    let mut face = view()
        .flex_row()
        .items_center()
        .flex_none()
        .w(px(width))
        .h(move || px(look::control_row()))
        .px(px(look::GAP_6))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .bg(p.bg)
        .role(AccessibilityRole::Button)
        .label(value.to_string())
        .test_id(id)
        .on_press(move || {
            let menu = items
                .iter()
                .map(|item| match item {
                    Some((label, on, act)) => {
                        let act = act.clone();
                        MenuItem::new(label.clone())
                            .checked(*on)
                            .on_select(move || act())
                    }
                    None => MenuItem::separator(),
                })
                .collect();
            drop(popup_menu(menu));
        });
    if let Some(colour) = swatch.and_then(parse_colour) {
        face = face.child(crate::quick::guided::images::view::swatch(look::both(
            colour.as_u32(),
            colour.as_u32(),
        )));
    }
    face.child(
        t(value.to_string())
            .number_of_lines(1)
            .text_overflow(nsh_core::EllipsizeMode::Tail)
            .flex_1()
            .min_w(px(0.0)),
    )
    .child(icon("chevron.down", look::icon_tick, p.muted))
}

fn act(wb: &Workbench, change: impl Fn(&mut Panel) + 'static) -> Act {
    let wb = wb.clone();
    Rc::new(move || wb.figure_options_change(&change))
}

/// The names of the higher, lower and not changed colours' rows.
fn change_names(panel: &Panel) -> [String; 3] {
    let more = if panel.settings.regions {
        "More open in"
    } else {
        "Higher in"
    };
    match &panel.settings.comparison {
        Some(c) => [
            format!("{more} {}", c.higher),
            format!("{more} {}", c.lower),
            "Not changed".into(),
        ],
        None => ["Higher".into(), "Lower".into(), "Not changed".into()],
    }
}

/// Whether a figure of `plot` uses the higher, lower and not changed
/// colours (the heatmaps' scales are made from them).
pub fn uses_change_colours(plot: QuickPlot) -> bool {
    matches!(
        plot,
        QuickPlot::Volcano
            | QuickPlot::Ma
            | QuickPlot::ResultsHeatmap
            | QuickPlot::Correlation
            | QuickPlot::VariableHeatmap
            | QuickPlot::SignalView
            | QuickPlot::SignalTop
    ) || !shows_groups(plot)
}

/// The colours a figure of `plot` uses, named, for the colour-blind
/// check: its change colours and its groups' colours.
pub fn used_colours(
    plot: QuickPlot,
    colours: &QuickColours,
    groups: &[String],
) -> Vec<(String, String)> {
    let named = |code: &String| (colour_name(code), code.clone());
    let mut used = match plot {
        QuickPlot::Volcano => vec![
            named(&colours.higher),
            named(&colours.higher_light),
            named(&colours.lower),
            named(&colours.lower_light),
            named(&colours.unchanged),
        ],
        QuickPlot::Ma => vec![
            named(&colours.higher),
            named(&colours.lower),
            named(&colours.unchanged),
        ],
        plot if uses_change_colours(plot) => {
            vec![named(&colours.higher), named(&colours.lower)]
        }
        _ => Vec::new(),
    };
    if shows_groups(plot) {
        used.extend(
            groups
                .iter()
                .enumerate()
                .map(|(at, group)| named(&colours.group(group, at, groups.len()))),
        );
    }
    used
}

/// Whether `code` was picked by hand: neither preset's colour for its
/// place (Sandhill's or the colour-blind safe one).
fn picked(code: &str, presets: [&str; 2]) -> bool {
    let colour = parse_colour(code);
    !presets.iter().any(|preset| parse_colour(preset) == colour)
}

/// "Green and red look alike to some colour-blind readers.": only for
/// colours picked by hand under Your own, never for Sandhill's or the
/// colour-blind safe ones (Juanjose, 2026-12-07, Q873). A pair warns when
/// one of its colours was picked and protan or deutan readers can hardly
/// tell them apart.
pub fn look_alike_line(
    plot: QuickPlot,
    colours: &QuickColours,
    groups: &[String],
) -> Option<String> {
    if colours.scheme != QuickColourScheme::Own {
        return None;
    }
    let (sandhill, safe) = (QuickColours::sandhill(), QuickColours::colour_blind());
    let higher = picked(&colours.higher, [&sandhill.higher, &safe.higher]);
    let lower = picked(&colours.lower, [&sandhill.lower, &safe.lower]);
    let unchanged = picked(&colours.unchanged, [&sandhill.unchanged, &safe.unchanged]);
    // Each used colour, in `used_colours`' order, with whether it was
    // picked; the light shades go with their colour.
    let mut flags = match plot {
        QuickPlot::Volcano => vec![higher, higher, lower, lower, unchanged],
        QuickPlot::Ma => vec![higher, lower, unchanged],
        plot if uses_change_colours(plot) => vec![higher, lower],
        _ => Vec::new(),
    };
    if shows_groups(plot) {
        flags.extend(groups.iter().enumerate().map(|(at, group)| {
            picked(
                &colours.group(group, at, groups.len()),
                [
                    &sandhill.group(group, at, groups.len()),
                    &safe.group(group, at, groups.len()),
                ],
            )
        }));
    }
    let used = used_colours(plot, colours, groups);
    let mut pair = None;
    'pairs: for (i, (name_a, a)) in used.iter().enumerate() {
        for (j, (name_b, b)) in used.iter().enumerate().skip(i + 1) {
            if !(flags[i] || flags[j]) {
                continue;
            }
            if !look_alike(&[(name_a.clone(), a.clone()), (name_b.clone(), b.clone())]).is_empty() {
                pair = Some((name_a.clone(), name_b.clone()));
                break 'pairs;
            }
        }
    }
    let (a, b) = pair?;
    Some(if a == b {
        "Two of these colours look alike to some colour-blind readers.".into()
    } else {
        let mut first = a;
        if let Some(c) = first.get_mut(0..1) {
            c.make_ascii_uppercase();
        }
        let second = if b.starts_with('#') {
            b
        } else {
            b.to_lowercase()
        };
        format!("{first} and {second} look alike to some colour-blind readers.")
    })
}

fn colours(s: &Shown, panel: &Panel) -> View {
    let p = gp();
    let wb = &s.wb;
    let scheme = panel.colours.scheme;
    let schemes = [
        QuickColourScheme::Sandhill,
        QuickColourScheme::ColourBlind,
        QuickColourScheme::Own,
    ]
    .into_iter()
    .map(|choice| {
        Some((
            choice.label().to_string(),
            choice == scheme,
            act(wb, move |panel| panel.colours.set_scheme(choice)),
        ))
    })
    .collect();
    let mut g = group("Colours")
        .child(line("Project defaults", p.muted))
        .child(dropdown(
            scheme.label(),
            None,
            COLUMN,
            "figure-options-scheme",
            schemes,
        ));
    if shows_groups(panel.plot) {
        let factors = panel.palette_factors();
        if panel.has(FigureOption::HeatmapFactors) && !factors.is_empty() {
            let mut palettes = group("Factor palettes").child(line(
                "Used wherever this project colours by the factor.",
                p.muted,
            ));
            for (at, name) in factors.into_iter().enumerate() {
                palettes = palettes.child(factor_palette_row(wb, panel, name, at));
            }
            g = g.child(palettes);
        } else {
            for name in factors {
                if let Some(palette) = panel.colours.factor_palettes.get(&name) {
                    g = g.child(line(
                        format!("{name} · {} palette", palette.label()),
                        p.muted,
                    ));
                }
            }
        }
    }
    let mut swatches: Vec<(Swatch, String, String, String)> = Vec::new();
    if uses_change_colours(panel.plot) {
        let names = change_names(panel);
        for ((swatch, colour, id), name) in [
            (Swatch::Higher, &panel.colours.higher, "higher"),
            (Swatch::Lower, &panel.colours.lower, "lower"),
            (Swatch::Unchanged, &panel.colours.unchanged, "unchanged"),
        ]
        .into_iter()
        .zip(names)
        {
            swatches.push((swatch, colour.clone(), id.to_string(), name));
        }
    }
    if shows_groups(panel.plot) {
        for (at, (name, colour)) in panel.group_swatches().into_iter().enumerate() {
            swatches.push((Swatch::Group(at), colour, format!("group-{at}"), name));
        }
    }
    for (swatch, colour, id, name) in swatches {
        g = g.child(option_row(&name, swatch_menu(wb, swatch, &colour, &id)));
        if panel.other_colour == Some(swatch) {
            g = g.child(other_colour(wb, swatch));
        }
    }
    let fallback_groups = panel.colour_groups();
    let warning = if fallback_groups.is_empty() {
        look_alike_line(panel.plot, &panel.colours, &[])
    } else {
        fallback_groups
            .iter()
            .find_map(|groups| look_alike_line(panel.plot, &panel.colours, groups))
    };
    if let Some(warning) = warning {
        let mut warn = view()
            .gap(px(look::GAP_4))
            .test_id("figure-options-colour-warning")
            .child(line(warning, p.warn));
        if scheme != QuickColourScheme::ColourBlind {
            warn = warn.child(row().child(small_button(
                "Use Colour-Blind Safe",
                Kind::Plain,
                true,
                {
                    let act = act(wb, |panel| {
                        panel.colours.set_scheme(QuickColourScheme::ColourBlind)
                    });
                    move || act()
                },
            )));
        }
        g = g.child(warn);
    }
    g
}

fn factor_palette_row(wb: &Workbench, panel: &Panel, name: String, at: usize) -> View {
    let selected = panel.colours.factor_palettes.get(&name).copied();
    let choice = |palette: Option<QuickFactorPalette>| {
        let factor = name.clone();
        Some((
            palette
                .map_or("Project palette", QuickFactorPalette::label)
                .to_string(),
            palette == selected,
            act(wb, move |p| p.set_factor_palette(&factor, palette)),
        ))
    };
    let items = std::iter::once(choice(None))
        .chain(QuickFactorPalette::ALL.into_iter().map(|p| choice(Some(p))))
        .collect();
    option_row(
        &name,
        dropdown(
            selected.map_or("Project palette", QuickFactorPalette::label),
            None,
            CONTROL,
            &format!("figure-options-factor-palette-{at}"),
            items,
        ),
    )
}

/// A colour's swatch and name; its menu holds the named colours and
/// Other Colour….
fn swatch_menu(wb: &Workbench, swatch: Swatch, colour: &str, id: &str) -> View {
    let set = |code: &'static str| {
        act(wb, move |panel| {
            let names: Vec<_> = panel
                .group_swatches()
                .into_iter()
                .map(|(name, _)| name)
                .collect();
            set_colour(&mut panel.colours, swatch, code, &names);
            panel.other_colour = None;
        })
    };
    let mut items = Vec::new();
    let mut section = "";
    let current = parse_colour(colour);
    for (heading, name, code) in NAMED_COLOURS {
        if heading != section {
            if !section.is_empty() {
                items.push(None);
            }
            section = heading;
        }
        items.push(Some((
            name.to_string(),
            parse_colour(code) == current,
            set(code),
        )));
    }
    items.push(None);
    let other = {
        let wb = wb.clone();
        Rc::new(move || {
            let wb2 = wb.clone();
            wb.guide.options.update(|o| {
                if let Some(panel) = o.as_mut() {
                    panel.other_colour = Some(swatch);
                }
            });
            wb2.with_quick_untracked(|q| q.inputs.map(|i| i.figure_colour.set(String::new())));
        }) as Act
    };
    items.push(Some(("Other Colour…".to_string(), false, other)));
    dropdown(
        &colour_name(colour),
        Some(colour),
        CONTROL,
        &format!("figure-options-{id}"),
        items,
    )
}

/// Your own colour for one swatch: the scheme becomes Your own, the
/// higher and lower colours bring their light shades, and the other
/// groups keep the colours they showed.
pub fn set_colour(colours: &mut QuickColours, swatch: Swatch, code: &str, groups: &[String]) {
    if colours.scheme != QuickColourScheme::Own {
        // Pin the groups' colours as the scheme drew them.
        for (at, group) in groups.iter().enumerate() {
            if !colours.groups.iter().any(|(g, _)| g == group) {
                let colour = colours.group(group, at, groups.len());
                colours.groups.push((group.clone(), colour));
            }
        }
    }
    colours.scheme = QuickColourScheme::Own;
    match swatch {
        Swatch::Higher => colours.set_higher(code),
        Swatch::Lower => colours.set_lower(code),
        Swatch::Unchanged => colours.unchanged = code.to_string(),
        Swatch::Group(at) => {
            if let Some(group) = groups.get(at) {
                colours.groups.retain(|(g, _)| g != group);
                colours.groups.push((group.clone(), code.to_string()));
            }
        }
    }
}

/// Other Colour…: a code typed, used when it reads as one colour.
fn other_colour(wb: &Workbench, swatch: Swatch) -> View {
    let p = gp();
    let Some(inputs) = wb.with_quick_untracked(|q| q.inputs).flatten() else {
        return view();
    };
    let typed = inputs.figure_colour.get();
    let read = parse_colour(&typed);
    let use_wb = wb.clone();
    let mut v = view().gap(px(look::GAP_4)).child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .child(view().w(px(LABEL)).flex_none())
            .child(
                view().flex_1().min_w(px(0.0)).child(
                    field(inputs.figure_colour, "#7B3294")
                        .w_full()
                        .test_id("figure-options-other-colour")
                        .on_change({
                            let wb = wb.clone();
                            move |text: &str| {
                                inputs.figure_colour.set(text.to_string());
                                // Use wakes as the code reads whole.
                                wb.update_quick(|_| {});
                            }
                        }),
                ),
            )
            .child(small_button(
                "Use",
                Kind::Plain,
                read.is_some(),
                move || {
                    if let Some(colour) = read {
                        let code = colour.hex();
                        use_wb.figure_options_change(move |panel| {
                            let names: Vec<_> = panel
                                .group_swatches()
                                .into_iter()
                                .map(|(name, _)| name)
                                .collect();
                            set_colour(&mut panel.colours, swatch, &code, &names);
                            panel.other_colour = None;
                        });
                    }
                },
            )),
    );
    if !typed.trim().is_empty() && read.is_none() {
        v = v.child(line("Type a colour code such as #7B3294.", p.muted));
    }
    v
}

/// A dropdown row of numbers: "10 on each side".
fn number_row(
    wb: &Workbench,
    label: &str,
    id: &str,
    now: u32,
    choices: &[u32],
    word: fn(u32) -> String,
    set: fn(&mut Panel, u32),
) -> View {
    let items = choices
        .iter()
        .map(|&n| Some((word(n), n == now, act(wb, move |panel| set(panel, n)))))
        .collect();
    option_row(label, dropdown(&word(now), None, CONTROL, id, items))
}

/// A Shown or Hidden row.
fn shown_row(
    wb: &Workbench,
    label: &str,
    id: &str,
    shown: bool,
    set: fn(&mut Panel, bool),
) -> View {
    let items = [("Shown", true), ("Hidden", false)]
        .into_iter()
        .map(|(word, on)| {
            Some((
                word.to_string(),
                on == shown,
                act(wb, move |panel| set(panel, on)),
            ))
        })
        .collect();
    option_row(
        label,
        dropdown(
            if shown { "Shown" } else { "Hidden" },
            None,
            CONTROL,
            id,
            items,
        ),
    )
}

fn labels(s: &Shown, panel: &Panel) -> View {
    let p = gp();
    let wb = &s.wb;
    let pathways = panel.has(FigureOption::Terms);
    let gsea = matches!(
        panel.plot,
        QuickPlot::GseaVolcano | QuickPlot::GseaRidge | QuickPlot::GseaBar
    );
    let mut g = group(if pathways && !panel.has(FigureOption::Labelled) {
        "Terms"
    } else {
        "Labels"
    });
    let regions = panel.settings.regions;
    if panel.has(FigureOption::OnlyNamedGenes) {
        let update = wb.clone();
        g = g.child(
            wrapping_checkbox(
                panel.figure.only_named_genes.unwrap_or(true),
                "Only genes with names",
                move |on| {
                    update.figure_options_change(move |p| p.figure.only_named_genes = Some(on))
                },
            )
            .test_id("figure-options-only-named-genes"),
        );
    }
    if panel.has(FigureOption::GenesShown) {
        g = g.child(number_row(
            wb,
            if regions {
                "Regions shown"
            } else {
                "Genes shown"
            },
            "figure-options-genes-shown",
            panel.figure.genes_shown.unwrap_or(50),
            &sandhill_proto::GENES_SHOWN_CHOICES,
            |n| format!("{n} on each side"),
            |panel, n| panel.figure.genes_shown = Some(n),
        ));
    }
    if panel.has(FigureOption::GeneNames) {
        g = g.child(shown_row(
            wb,
            // A Signal figure's Genes row names genes, not regions.
            if regions && panel.plot != QuickPlot::SignalView {
                "Region names"
            } else {
                "Gene names"
            },
            "figure-options-gene-names",
            panel.figure.gene_names.unwrap_or(true),
            |panel, on| panel.figure.gene_names = Some(on),
        ));
    }
    if panel.has(FigureOption::SampleNames) {
        g = g.child(shown_row(
            wb,
            "Sample names",
            "figure-options-sample-names",
            panel.figure.sample_names.unwrap_or(true),
            |panel, on| panel.figure.sample_names = Some(on),
        ));
    }
    if panel.has(FigureOption::Terms) {
        g = g.child(number_row(
            wb,
            if gsea {
                "Sets per side"
            } else {
                "Terms per side"
            },
            "figure-options-terms",
            panel.figure.terms.unwrap_or(10),
            &sandhill_proto::TERMS_CHOICES,
            |n| n.to_string(),
            |panel, n| panel.figure.terms = Some(n),
        ));
    }
    if panel.has(FigureOption::Wrap) {
        g = g.child(number_row(
            wb,
            "Names wrap at",
            "figure-options-wrap",
            panel.figure.wrap.unwrap_or(40),
            &sandhill_proto::WRAP_CHOICES,
            |n| format!("{n} letters"),
            |panel, n| panel.figure.wrap = Some(n),
        ));
    }
    if panel.has(FigureOption::Labelled) {
        let now = panel.figure.labelled.unwrap_or(0);
        let label = |n: u32| {
            if n == 0 {
                "None".to_string()
            } else {
                format!("{n} on each side")
            }
        };
        let items = LABELLED_CHOICES
            .iter()
            .map(|&n| {
                Some((
                    label(n),
                    n == now,
                    act(wb, move |panel| panel.figure.labelled = Some(n)),
                ))
            })
            .collect();
        let control = dropdown(&label(now), None, CONTROL, "figure-options-labelled", items);
        g = g.child(if gsea || regions {
            option_row(
                if gsea {
                    "Sets labelled"
                } else {
                    "Regions labelled"
                },
                control,
            )
        } else {
            let beyond = panel.only_beyond_cutoff();
            let update = wb.clone();
            view()
                .gap(px(look::GAP_4))
                .child(
                    wrapping_checkbox(
                        beyond,
                        "Only genes beyond the fold-change cutoff",
                        move |on| {
                            update.figure_options_change(move |panel| {
                                panel.settings.label_beyond_threshold = Some(on);
                            });
                        },
                    )
                    .test_id("figure-options-label-cutoff"),
                )
                .child(line(
                    if beyond {
                        "Genes labelled beyond the cutoff"
                    } else {
                        "Significant genes labelled"
                    },
                    gp().muted,
                ))
                .child(control)
        });
    }
    if panel.has(FigureOption::LabelGenes)
        && let Some(inputs) = wb.with_quick_untracked(|q| q.inputs).flatten()
    {
        g = g.child(option_row(
            "Also label",
            view().w(px(CONTROL)).flex_none().child(
                field(
                    inputs.figure_genes,
                    if gsea {
                        "Gene set names, commas between"
                    } else {
                        "Gene names, commas between"
                    },
                )
                .w_full()
                .test_id("figure-options-genes")
                .key("figure-options-genes")
                // Typing stores the text and draws nothing, so the field
                // keeps the keyboard (Juanjose, 2026-12-15).
                .on_change(move |text: &str| inputs.figure_genes.set(text.to_string())),
            ),
        ));
        if !panel.not_found.is_empty() {
            g = g.child(
                line(
                    format!("Not in this table: {}", panel.not_found.join(", ")),
                    p.warn,
                )
                .test_id("figure-options-not-found"),
            );
        }
        if !panel.unnamed.is_empty() {
            g = g.child(
                line(
                    format!("No gene name: {}", panel.unnamed.join(", ")),
                    p.warn,
                )
                .test_id("figure-options-unnamed-genes"),
            );
        }
        if !panel.no_changed.is_empty() {
            g = g.child(line(
                format!("No changed region: {}", panel.no_changed.join(", ")),
                p.warn,
            ));
        }
    }
    g
}

fn text_and_dots(s: &Shown, panel: &Panel) -> View {
    let wb = &s.wb;
    let mut g = group("Text and dots");
    if panel.has(FigureOption::TextSize) {
        let now = panel.figure.text_size.unwrap_or(sandhill_proto::TEXT_SIZE);
        let items = TEXT_SIZES
            .map(|size| {
                let size = f64::from(size);
                Some((
                    format!("{size} points"),
                    (size - now).abs() < 1e-9,
                    act(wb, move |panel| panel.figure.text_size = Some(size)),
                ))
            })
            .collect();
        g = g.child(option_row(
            "Text size",
            dropdown(
                &format!("{now} points"),
                None,
                CONTROL,
                "figure-options-text-size",
                items,
            ),
        ));
    }
    // RT-qPCR's targets by group: the means as a line or as bars, every
    // sample a dot either way (Q1031).
    if panel.has(FigureOption::Bars) {
        let bars = panel.figure.bars.unwrap_or(false);
        let items = [
            ("A line, every sample a dot", false),
            ("Bars, every sample a dot", true),
        ]
        .into_iter()
        .map(|(word, on)| {
            Some((
                word.to_string(),
                on == bars,
                act(wb, move |panel| panel.figure.bars = Some(on)),
            ))
        })
        .collect();
        g = g.child(option_row(
            "Means",
            dropdown(
                if bars {
                    "Bars, every sample a dot"
                } else {
                    "A line, every sample a dot"
                },
                None,
                CONTROL,
                "figure-options-bars",
                items,
            ),
        ));
    }
    if panel.has(FigureOption::Dots) {
        let choices = dots_choices(panel.plot, has_average(&panel.settings));
        let now = panel.figure.dots.unwrap_or(QuickDots::Medium);
        let items = choices
            .iter()
            .map(|&dots| {
                Some((
                    dots.label().to_string(),
                    dots == now,
                    act(wb, move |panel| panel.figure.dots = Some(dots)),
                ))
            })
            .collect();
        g = g.child(option_row(
            "Dots",
            dropdown(now.label(), None, CONTROL, "figure-options-dots", items),
        ));
    }
    g
}

/// A typed field of the panel: drawn again after a pause in typing.
/// A typed option: typing stores the text and draws nothing (Juanjose,
/// 2026-12-15), so the field keeps the keyboard; Preview and Keep read it.
fn typed_field(_wb: &Workbench, value: Signal<String>, placeholder: &str, id: &str) -> View {
    view().w(px(CONTROL)).flex_none().key(id.to_string()).child(
        field(value, placeholder)
            .w_full()
            .test_id(id)
            .key(id.to_string())
            .on_change(move |text: &str| value.set(text.to_string())),
    )
}

fn axes(s: &Shown, panel: &Panel) -> View {
    let wb = &s.wb;
    let mut g = group("Axes");
    let Some(inputs) = wb.with_quick_untracked(|q| q.inputs).flatten() else {
        return g;
    };
    if panel.has(FigureOption::FoldChangeLimit) {
        g = g.child(option_row(
            "Fold change ±",
            typed_field(wb, inputs.figure_fold, "Automatic", "figure-options-fold"),
        ));
    }
    if panel.has(FigureOption::SignificanceLimit) {
        g = g.child(option_row(
            "Significance",
            typed_field(
                wb,
                inputs.figure_significance,
                "Automatic",
                "figure-options-significance",
            ),
        ));
    }
    g
}

fn titles(s: &Shown, panel: &Panel) -> View {
    let wb = &s.wb;
    let mut g = group("Titles");
    let Some(inputs) = wb.with_quick_untracked(|q| q.inputs).flatten() else {
        return g;
    };
    if panel.has(FigureOption::PanelTitles) {
        g = g
            .child(option_row(
                "Higher panel",
                typed_field(
                    wb,
                    inputs.figure_up,
                    "Sandhill's title",
                    "figure-options-up",
                ),
            ))
            .child(option_row(
                "Lower panel",
                typed_field(
                    wb,
                    inputs.figure_down,
                    "Sandhill's title",
                    "figure-options-down",
                ),
            ));
    }
    if panel.has(FigureOption::GroupTitles) {
        g = g
            .child(option_row(
                "Right",
                typed_field(wb, inputs.figure_up, "None", "figure-options-up"),
            ))
            .child(option_row(
                "Left",
                typed_field(wb, inputs.figure_down, "None", "figure-options-down"),
            ));
    }
    if panel.has(FigureOption::Title) {
        // The heatmap and a figure saved from the Signal have a title of
        // Sandhill's; the volcano, PCA and the Signal's own picture none.
        let placeholder = if matches!(
            panel.plot,
            QuickPlot::ResultsHeatmap | QuickPlot::SignalView
        ) {
            "Sandhill's title"
        } else {
            "None"
        };
        g = g.child(option_row(
            "Title",
            typed_field(wb, inputs.figure_title, placeholder, "figure-options-title"),
        ));
    }
    g
}

/// "The same for every comparison's volcano", with two or more.
fn same_for_all(s: &Shown, panel: &Panel) -> Option<View> {
    if panel.plot != QuickPlot::Volcano {
        return None;
    }
    let step = super::step(&s.analysis, panel.step)?;
    let volcanoes = step
        .requests
        .iter()
        .filter(|r| {
            matches!(
                r,
                QuickRequest::Plot {
                    plot: QuickPlot::Volcano,
                    ..
                }
            )
        })
        .count();
    (volcanoes >= 2).then(|| {
        let wb = s.wb.clone();
        let on = panel.same_for_all;
        checkbox(on, "The same for every comparison's volcano", move |on| {
            wb.guide.options.update(|o| {
                if let Some(panel) = o.as_mut() {
                    panel.same_for_all = on;
                }
            });
        })
        .test_id("figure-options-same")
    })
}

/// "the MA plot", "the heatmap".
fn the(label: &str) -> String {
    let shouting = label.chars().take(2).all(|c| c.is_ascii_uppercase());
    if shouting {
        format!("the {label}")
    } else {
        let mut chars = label.chars();
        match chars.next() {
            Some(first) => format!("the {}{}", first.to_lowercase(), chars.as_str()),
            None => String::new(),
        }
    }
}

/// What Keep also draws again in the new colours.
pub fn redraw_note(s: &Shown, panel: &Panel) -> Option<String> {
    if panel.colours == panel.kept_colours {
        return None;
    }
    let mut others = Vec::new();
    for (id, request) in redraws(&s.analysis, panel) {
        if !matches!(request, QuickRequest::Plot { .. }) {
            continue;
        }
        if let Some(figure) = super::step(&s.analysis, id).and_then(|step| {
            step.figures
                .iter()
                .find(|f| sandhill_proto::draws_figure(&request, f))
        }) {
            others.push(figure.label.clone());
        }
    }
    if others.is_empty() {
        return None;
    }
    let mut unique: Vec<String> = Vec::new();
    for label in &others {
        if !unique.contains(label) {
            unique.push(label.clone());
        }
    }
    // Named while they are few; counted when many (a study with the
    // Signal's figures has eight or more).
    let what = if unique.len() == others.len() && unique.len() <= 3 {
        let named: Vec<String> = unique.iter().map(|l| the(l)).collect();
        super::super::listed(&named)
    } else {
        format!("{} other figures", others.len())
    };
    Some(format!("Keep also draws {what} again in these colours."))
}

fn foot(s: &Shown, panel: &Panel) -> View {
    let p = gp();
    let wb = s.wb.clone();
    let reset = wb.clone();
    let preview = wb.clone();
    let cancel = wb.clone();
    let keep = wb.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(
            small_button(
                "Reset to Sandhill's",
                Kind::Plain,
                !panel.keeping,
                move || reset.figure_options_reset(),
            )
            .test_id("figure-options-reset"),
        )
        // The note takes the room between, shortened before it can push
        // Cancel and Keep out of the card.
        .child(match redraw_note(s, panel) {
            Some(note) => view().flex_1().min_w(px(0.0)).items_end().child(
                line(note, p.muted)
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .min_w(px(0.0))
                    .w_full()
                    .text_right()
                    .test_id("figure-options-redraw-note"),
            ),
            None => view().flex_1(),
        })
        .child(
            small_button("Preview", Kind::Plain, !panel.keeping, move || {
                preview.figure_options_preview()
            })
            .flex_none()
            .test_id("figure-options-preview"),
        )
        .child(
            small_button("Cancel", Kind::Plain, !panel.keeping, move || {
                cancel.figure_options_cancel()
            })
            .flex_none()
            .test_id("figure-options-cancel"),
        )
        .child(
            small_button(
                "Keep",
                Kind::Primary,
                panel.can_keep() || panel.busy() && !panel.keeping,
                move || keep.figure_options_keep(),
            )
            .flex_none()
            .test_id("figure-options-keep"),
        )
}
