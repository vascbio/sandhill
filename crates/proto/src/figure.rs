//! A Guide figure's options and the project's colours
//! (`docs/design/figure-options-plan.md`): how a figure of the Bulk
//! RNA-seq and ATAC-seq Guides looks, never what it shows. A request with
//! no options draws with Sandhill's choices, as before them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{GuidedFigure, QuickPlot, QuickRequest, QuickSettings};

/// How the volcano's and MA plot's dots are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickDots {
    /// Sized by average expression (the volcano with an average).
    ByAverage,
    Small,
    Medium,
    Large,
}

impl QuickDots {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ByAverage => "By average expression",
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }
}

/// One figure's options, in `QuickSettings.figure`. Each is `None` (or
/// empty) for Sandhill's choice; [`QuickFigure::sandhill`] gives those.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct QuickFigure {
    /// Genes (or regions, or gene sets) labelled on each side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labelled: Option<u32>,
    /// Also labelled, by name, as typed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub label_genes: Vec<String>,
    /// The figure's text, in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dots: Option<QuickDots>,
    /// The fold change axis runs to ± this; `None` is automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fold_change_limit: Option<f64>,
    /// The significance axis runs to this; `None` is automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub significance_limit: Option<f64>,
    /// The names above the volcano's higher and lower regions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_titles: Option<(String, String)>,
    /// `None`: Sandhill's title (none for the volcano).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The heatmap of changed genes: the most significant on each side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genes_shown: Option<u32>,
    /// The heatmap's gene names, shown or hidden.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gene_names: Option<bool>,
    /// Only genes with a name get an automatic label or a heatmap row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_named_genes: Option<bool>,
    /// The PCA's sample names, shown or hidden.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_names: Option<bool>,
    /// Pathways: terms (or gene sets) on each side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms: Option<u32>,
    /// Pathways: term names wrap at this many letters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<u32>,
    /// The dot plot's two panel titles, higher then lower.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_titles: Option<(String, String)>,
    /// A Signal figure's tracks: each sample's under its group, or the
    /// groups' alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every_sample: Option<bool>,
    /// A Signal figure's scale runs to this; `None` is fitted to the
    /// highest point shown, rounded up, as in the tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_limit: Option<f64>,
    /// RT-qPCR's targets by group: bars for the means instead of a line
    /// (Q1031); every sample stays a dot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bars: Option<bool>,
    /// Quality check's figures: the factor the samples are coloured by;
    /// `None` is the grouping, the first factor (Juanjose, 2026-12-14,
    /// Q1363). It only draws the figure again: the grouping stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour_by: Option<String>,
    /// A sample heatmap's colour bars, in the order used to sort samples.
    /// Empty keeps the original grouping and order (Q1369).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heatmap_factors: Vec<String>,
    /// The PCA: the factor its dots' shapes tell apart; `None`, one shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape_by: Option<String>,
}

/// One option of a figure, in the order the panel and the script give
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FigureOption {
    Colours,
    Labelled,
    LabelGenes,
    TextSize,
    Dots,
    FoldChangeLimit,
    SignificanceLimit,
    GroupTitles,
    Title,
    GenesShown,
    GeneNames,
    OnlyNamedGenes,
    SampleNames,
    Terms,
    Wrap,
    PanelTitles,
    /// A Signal figure's Groups | Every sample.
    Tracks,
    /// A Signal figure's scale: fitted, or up to a number.
    ScaleLimit,
    /// RT-qPCR's targets by group: Dots and mean | Bars (Q1031).
    Bars,
    /// Quality check's figures: Colour by… a factor (Q1363).
    ColourBy,
    /// Sample heatmaps: an ordered list of factors under Colour by… (Q1369).
    HeatmapFactors,
    /// The PCA: Shape by… none or a factor (Q1363).
    ShapeBy,
}

/// The choices of the volcano's Genes labelled, on each side.
pub const LABELLED_CHOICES: [u32; 6] = [0, 5, 10, 15, 20, 30];
/// The heatmap's genes on each side.
pub const GENES_SHOWN_CHOICES: [u32; 3] = [10, 25, 50];
/// Pathways' terms on each side.
pub const TERMS_CHOICES: [u32; 4] = [5, 10, 15, 20];
/// Where pathway term names wrap.
pub const WRAP_CHOICES: [u32; 3] = [30, 40, 50];
/// Text sizes, in points.
pub const TEXT_SIZES: std::ops::RangeInclusive<u32> = 10..=24;
/// Sandhill's text size.
pub const TEXT_SIZE: f64 = 13.0;

/// The options a Guide figure of `plot` has, or `None` for a figure that
/// has none (plan, section 1).
pub fn figure_options(plot: QuickPlot) -> Option<&'static [FigureOption]> {
    use FigureOption as O;
    Some(match plot {
        QuickPlot::Volcano => &[
            O::Colours,
            O::Labelled,
            O::LabelGenes,
            O::OnlyNamedGenes,
            O::TextSize,
            O::Dots,
            O::FoldChangeLimit,
            O::SignificanceLimit,
            O::GroupTitles,
            O::Title,
        ],
        QuickPlot::Ma => &[
            O::Colours,
            O::Labelled,
            O::LabelGenes,
            O::OnlyNamedGenes,
            O::TextSize,
            O::Dots,
            O::FoldChangeLimit,
        ],
        QuickPlot::ResultsHeatmap => &[
            O::Colours,
            O::HeatmapFactors,
            O::GenesShown,
            O::GeneNames,
            O::OnlyNamedGenes,
            O::TextSize,
            O::Title,
        ],
        // Quality check's figures colour the samples by a factor, the PCA's
        // dots also shaped by one (Q1363).
        QuickPlot::Pca => &[
            O::Colours,
            O::ColourBy,
            O::ShapeBy,
            O::SampleNames,
            O::Dots,
            O::TextSize,
            O::Title,
        ],
        QuickPlot::LibrarySizes | QuickPlot::CountDistribution => {
            &[O::Colours, O::ColourBy, O::TextSize]
        }
        QuickPlot::Correlation => &[O::Colours, O::HeatmapFactors, O::TextSize],
        QuickPlot::VariableHeatmap => &[
            O::Colours,
            O::HeatmapFactors,
            O::OnlyNamedGenes,
            O::TextSize,
        ],
        QuickPlot::EnrichmentDot => &[O::Colours, O::Terms, O::Wrap, O::PanelTitles, O::TextSize],
        QuickPlot::EnrichmentBar | QuickPlot::GseaRidge | QuickPlot::GseaBar => {
            &[O::Colours, O::Terms, O::TextSize]
        }
        QuickPlot::GseaVolcano => &[O::Colours, O::Labelled, O::LabelGenes, O::TextSize],
        // The Signal's figures (genome-browser-plan, section 6): title, text
        // size, which tracks, the scale's height, gene names.
        QuickPlot::SignalView => &[
            O::Colours,
            O::Tracks,
            O::ScaleLimit,
            O::GeneNames,
            O::OnlyNamedGenes,
            O::TextSize,
            O::Title,
        ],
        QuickPlot::SignalTop => &[
            O::Colours,
            O::OnlyNamedGenes,
            O::ScaleLimit,
            O::TextSize,
            O::Title,
        ],
        // RT-qPCR (western-qpcr-plan, section 15; Q1031).
        QuickPlot::QpcrByGroup => &[O::Colours, O::Bars, O::TextSize, O::Title],
        QuickPlot::QpcrFoldChanges => &[O::Colours, O::TextSize, O::Title],
        QuickPlot::QpcrReferenceCq => &[O::Colours, O::TextSize],
        QuickPlot::QpcrStability => &[O::TextSize],
        // Western blot's Normalise (western-qpcr-plan, section 6).
        QuickPlot::BlotLoading | QuickPlot::BlotHousekeeping => {
            &[O::Colours, O::TextSize, O::Title]
        }
        QuickPlot::BlotLinear => &[O::TextSize, O::Title],
        _ => return None,
    })
}

/// The dots a figure offers.
pub fn dots_choices(plot: QuickPlot, average: bool) -> &'static [QuickDots] {
    use QuickDots as D;
    match plot {
        QuickPlot::Volcano if average => &[D::ByAverage, D::Small, D::Medium, D::Large],
        QuickPlot::Volcano | QuickPlot::Ma => &[D::Small, D::Medium, D::Large],
        QuickPlot::Pca => &[D::Medium, D::Large],
        _ => &[],
    }
}

/// Whether the volcano of `settings` sizes its dots by average expression
/// (the table has a usable average, as `quick.R` hands it on).
pub fn has_average(settings: &QuickSettings) -> bool {
    settings.mean.is_some() && !settings.mean_log
}

impl QuickFigure {
    /// Sandhill's choices for a figure of `plot` drawn with `settings`:
    /// the defaults the panel opens with and Reset to Sandhill's brings
    /// back.
    pub fn sandhill(plot: QuickPlot, settings: &QuickSettings) -> Self {
        let mut figure = QuickFigure {
            text_size: Some(TEXT_SIZE),
            only_named_genes: figure_options(plot)
                .is_some_and(|options| options.contains(&FigureOption::OnlyNamedGenes))
                .then_some(true),
            ..Default::default()
        };
        let comparison = settings
            .comparison
            .as_ref()
            .map(|c| (c.higher.clone(), c.lower.clone()));
        match plot {
            QuickPlot::Volcano => {
                figure.labelled = Some(if settings.gene.is_some() { 10 } else { 0 });
                figure.dots = Some(if has_average(settings) {
                    QuickDots::ByAverage
                } else {
                    QuickDots::Medium
                });
                figure.group_titles = comparison;
            }
            QuickPlot::Ma => {
                figure.dots = Some(QuickDots::Medium);
                if !settings.regions {
                    figure.labelled = Some(if settings.gene.is_some() { 10 } else { 0 });
                }
            }
            QuickPlot::ResultsHeatmap => {
                figure.genes_shown = Some(50);
                figure.gene_names = Some(true);
            }
            QuickPlot::Pca => {
                figure.sample_names = Some(true);
                figure.dots = Some(QuickDots::Medium);
            }
            QuickPlot::EnrichmentDot => {
                // The panels' titles stay R's ("Higher in", or "More open
                // in" for regions) unless typed.
                figure.terms = Some(10);
                figure.wrap = Some(40);
            }
            QuickPlot::EnrichmentBar | QuickPlot::GseaRidge | QuickPlot::GseaBar => {
                figure.terms = Some(10);
            }
            QuickPlot::GseaVolcano => figure.labelled = Some(10),
            QuickPlot::SignalView => {
                figure.every_sample = Some(false);
                figure.gene_names = Some(true);
            }
            QuickPlot::QpcrByGroup => figure.bars = Some(false),
            _ => {}
        }
        figure
    }

    /// These options over Sandhill's: what the figure is drawn with.
    pub fn over(&self, sandhill: &QuickFigure) -> QuickFigure {
        QuickFigure {
            labelled: self.labelled.or(sandhill.labelled),
            label_genes: self.label_genes.clone(),
            text_size: self.text_size.or(sandhill.text_size),
            dots: self.dots.or(sandhill.dots),
            fold_change_limit: self.fold_change_limit.or(sandhill.fold_change_limit),
            significance_limit: self.significance_limit.or(sandhill.significance_limit),
            group_titles: self
                .group_titles
                .clone()
                .or_else(|| sandhill.group_titles.clone()),
            title: self.title.clone().or_else(|| sandhill.title.clone()),
            genes_shown: self.genes_shown.or(sandhill.genes_shown),
            gene_names: self.gene_names.or(sandhill.gene_names),
            only_named_genes: self.only_named_genes.or(sandhill.only_named_genes),
            sample_names: self.sample_names.or(sandhill.sample_names),
            terms: self.terms.or(sandhill.terms),
            wrap: self.wrap.or(sandhill.wrap),
            panel_titles: self
                .panel_titles
                .clone()
                .or_else(|| sandhill.panel_titles.clone()),
            every_sample: self.every_sample.or(sandhill.every_sample),
            scale_limit: self.scale_limit.or(sandhill.scale_limit),
            bars: self.bars.or(sandhill.bars),
            colour_by: self
                .colour_by
                .clone()
                .or_else(|| sandhill.colour_by.clone()),
            heatmap_factors: self.heatmap_factors.clone(),
            shape_by: self.shape_by.clone().or_else(|| sandhill.shape_by.clone()),
        }
    }

    /// The figure's options as drawn: its recorded ones over Sandhill's.
    pub fn drawn(plot: QuickPlot, settings: &QuickSettings) -> QuickFigure {
        let sandhill = Self::sandhill(plot, settings);
        settings
            .figure
            .as_ref()
            .map_or_else(|| sandhill.clone(), |figure| figure.over(&sandhill))
    }

    /// Whether these options, as drawn, differ from Sandhill's ("Your
    /// options").
    pub fn is_own(plot: QuickPlot, settings: &QuickSettings) -> bool {
        settings.figure.is_some() && Self::drawn(plot, settings) != Self::sandhill(plot, settings)
    }
}

/// A Guide figure saved from the plot window at a paper's size: written
/// to `file` (a full path) as `format` (`png`, `svg`, `pdf` or `tiff`),
/// `width` by `height` inches at `dpi`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigureExport {
    pub file: String,
    pub format: String,
    pub width: f64,
    pub height: f64,
    /// `CompareFigure::grows`: the height isn't a typed one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grows: bool,
    pub dpi: u32,
}

/// Whether a figure of `plot` shows the samples' groups in colour.
pub fn shows_groups(plot: QuickPlot) -> bool {
    matches!(
        plot,
        QuickPlot::Pca
            | QuickPlot::LibrarySizes
            | QuickPlot::CountDistribution
            | QuickPlot::Correlation
            | QuickPlot::VariableHeatmap
            | QuickPlot::ResultsHeatmap
            | QuickPlot::SignalView
            | QuickPlot::SignalTop
            | QuickPlot::QpcrReferenceCq
            | QuickPlot::QpcrByGroup
            | QuickPlot::QpcrFoldChanges
            | QuickPlot::BlotLoading
            | QuickPlot::BlotHousekeeping
            | QuickPlot::BlotLinear
    )
}

/// Whether `request` is the one a figure of `plot` drawn from `table` and
/// named `label` came from: a plot of the same kind and table, and for a
/// figure saved from the Signal, of the same name too, since a step keeps
/// several of those (`docs/design/done/genome-browser-plan.md`, section 6).
pub fn draws(request: &QuickRequest, plot: QuickPlot, table: &str, label: &str) -> bool {
    let QuickRequest::Plot {
        plot: p,
        table: t,
        settings,
        ..
    } = request
    else {
        return false;
    };
    *p == plot
        && t == table
        && (plot != QuickPlot::SignalView
            || settings
                .signal
                .as_ref()
                .is_some_and(|signal| crate::signal_label(&signal.name) == label))
}

/// Whether `request` drew `figure` ([`draws`]).
pub fn draws_figure(request: &QuickRequest, figure: &GuidedFigure) -> bool {
    match (figure.plot, figure.table.as_deref()) {
        (Some(plot), Some(table)) => draws(request, plot, table, &figure.label),
        _ => false,
    }
}

/// The name a figure of `plot` drawn with `settings` is saved under, when
/// it isn't the kind's own ("Signal at KLK3").
pub fn figure_label(plot: QuickPlot, settings: &QuickSettings) -> Option<String> {
    match plot {
        QuickPlot::SignalView => settings
            .signal
            .as_ref()
            .map(|signal| crate::signal_label(&signal.name)),
        _ => None,
    }
}

/// The groups a figure drawn with `settings` shows, in their order: the
/// levels first, as `quick.R` orders them.
pub fn group_names(settings: &QuickSettings) -> Vec<String> {
    let present: Vec<&String> = settings.groups.iter().map(|(_, g)| g).collect();
    let mut names: Vec<String> = settings
        .group_levels
        .iter()
        .filter(|level| present.contains(level))
        .cloned()
        .collect();
    for group in present {
        if !names.contains(group) {
            names.push(group.clone());
        }
    }
    names
}

/// Which colours the project uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickColourScheme {
    /// PubOmixR's red and blue and D3's groups.
    #[default]
    Sandhill,
    /// Okabe and Ito's (2008).
    ColourBlind,
    /// Chosen one by one.
    Own,
}

impl QuickColourScheme {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sandhill => "Sandhill's red and blue",
            Self::ColourBlind => "Colour-blind safe",
            Self::Own => "Your own",
        }
    }
}

/// A project's palette for one sample factor (Q1370).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickFactorPalette {
    Npg,
    OkabeIto,
    Set2,
    Dark2,
    Viridis,
}

impl QuickFactorPalette {
    pub const ALL: [Self; 5] = [
        Self::Npg,
        Self::OkabeIto,
        Self::Set2,
        Self::Dark2,
        Self::Viridis,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Npg => "NPG",
            Self::OkabeIto => "Okabe–Ito",
            Self::Set2 => "Set2",
            Self::Dark2 => "Dark2",
            Self::Viridis => "Viridis",
        }
    }
}

/// The colours a figure is drawn with: the project's (`figure_colours`)
/// and each request's (`QuickSettings.colours`), as R colours (`#RRGGBB`
/// or R's grey names).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickColours {
    #[serde(default)]
    pub scheme: QuickColourScheme,
    pub higher: String,
    pub higher_light: String,
    pub lower: String,
    pub lower_light: String,
    pub unchanged: String,
    /// `(group, colour)`, for the groups that have one; any other group
    /// takes the scheme's colour for its place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<(String, String)>,
    /// A factor name's palette overrides the project defaults for that
    /// factor. The factor's full level order determines its colours.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub factor_palettes: BTreeMap<String, QuickFactorPalette>,
}

impl Default for QuickColours {
    fn default() -> Self {
        Self::sandhill()
    }
}

/// NPG's NRC palette, Sandhill's default for up to ten groups (ggsci).
pub const NPG_GROUPS: [&str; 10] = [
    "#E64B35", "#4DBBD5", "#00A087", "#3C5488", "#F39B7F", "#8491B4", "#91D1C2", "#DC0000",
    "#7E6148", "#B09C85",
];

/// D3 category10, the first ten colours of D3 category20.
pub const D3_GROUPS: [&str; 10] = [
    "#1F77B4", "#FF7F0E", "#2CA02C", "#D62728", "#9467BD", "#8C564B", "#E377C2", "#7F7F7F",
    "#BCBD22", "#17BECF",
];
/// Okabe and Ito's groups, in the plan's order.
pub const OKABE_ITO_GROUPS: [&str; 8] = [
    "#0072B2", "#D55E00", "#009E73", "#E69F00", "#CC79A7", "#56B4E9", "#F0E442", "#000000",
];

impl QuickColours {
    /// PubOmixR's change colours, as drawn before options.
    pub fn sandhill() -> Self {
        Self {
            scheme: QuickColourScheme::Sandhill,
            higher: "#E41A1C".into(),
            higher_light: "#FB9A99".into(),
            lower: "#1F78B4".into(),
            lower_light: "#A6CEE3".into(),
            unchanged: "grey70".into(),
            groups: Vec::new(),
            factor_palettes: BTreeMap::new(),
        }
    }

    /// Okabe and Ito's vermillion and blue, their light shades and grey.
    pub fn colour_blind() -> Self {
        Self {
            scheme: QuickColourScheme::ColourBlind,
            higher: "#D55E00".into(),
            higher_light: "#E8A673".into(),
            lower: "#0072B2".into(),
            lower_light: "#73B1D5".into(),
            unchanged: "grey70".into(),
            groups: Vec::new(),
            factor_palettes: BTreeMap::new(),
        }
    }

    pub fn of(scheme: QuickColourScheme) -> Self {
        match scheme {
            QuickColourScheme::ColourBlind => Self::colour_blind(),
            _ => Self::sandhill(),
        }
    }

    /// Change the project's defaults, keeping its named factor palettes.
    pub fn set_scheme(&mut self, scheme: QuickColourScheme) {
        if scheme == QuickColourScheme::Own {
            self.scheme = scheme;
        } else {
            *self = Self {
                factor_palettes: std::mem::take(&mut self.factor_palettes),
                ..Self::of(scheme)
            };
        }
    }

    /// The colour of group `name`, at position `at` in a figure with `count` groups.
    pub fn group(&self, name: &str, at: usize, count: usize) -> String {
        if let Some((_, colour)) = self.groups.iter().find(|(group, _)| group == name) {
            return colour.clone();
        }
        let palette: &[&str] = match self.scheme {
            QuickColourScheme::ColourBlind => &OKABE_ITO_GROUPS,
            _ if count <= NPG_GROUPS.len() => &NPG_GROUPS,
            _ => &D3_GROUPS,
        };
        palette[at % palette.len()].to_string()
    }

    /// Your own higher or lower colour, with its light shade made from it.
    pub fn set_higher(&mut self, colour: &str) {
        self.higher = colour.to_string();
        self.higher_light = light_shade(colour).unwrap_or_else(|| colour.to_string());
    }

    pub fn set_lower(&mut self, colour: &str) {
        self.lower = colour.to_string();
        self.lower_light = light_shade(colour).unwrap_or_else(|| colour.to_string());
    }
}

/// An sRGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    pub fn as_u32(self) -> u32 {
        (u32::from(self.0) << 16) | (u32::from(self.1) << 8) | u32::from(self.2)
    }
}

/// A colour as typed under Other Colour… or recorded: `#RRGGBB`,
/// `RRGGBB`, `#RGB`, `black`, `white`, or R's `grey0` to `grey100`
/// (`gray` too). Anything else is refused whole: never half-read.
pub fn parse_colour(text: &str) -> Option<Rgb> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    match lower.as_str() {
        "black" => return Some(Rgb(0, 0, 0)),
        "white" => return Some(Rgb(255, 255, 255)),
        _ => {}
    }
    if let Some(level) = lower
        .strip_prefix("grey")
        .or_else(|| lower.strip_prefix("gray"))
    {
        if level.is_empty() || level.len() > 3 || !level.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let level: u32 = level.parse().ok()?;
        if level > 100 {
            return None;
        }
        // R's greyN: N% of the way to white, rounded.
        let v = ((f64::from(level) * 255.0 / 100.0) + 0.5).floor() as u8;
        return Some(Rgb(v, v, v));
    }
    let digits = lower.strip_prefix('#').unwrap_or(&lower);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = |s: &str| u8::from_str_radix(s, 16).ok();
    match digits.len() {
        6 => Some(Rgb(
            value(&digits[0..2])?,
            value(&digits[2..4])?,
            value(&digits[4..6])?,
        )),
        3 => {
            let one = |i: usize| value(&digits[i..=i]).map(|v| v * 17);
            Some(Rgb(one(0)?, one(1)?, one(2)?))
        }
        _ => None,
    }
}

/// A colour mixed with 45% white, as Your own colours' light shades are.
pub fn light_shade(colour: &str) -> Option<String> {
    let Rgb(r, g, b) = parse_colour(colour)?;
    let mix = |c: u8| (f64::from(c) + 0.45 * (255.0 - f64::from(c))).round() as u8;
    Some(Rgb(mix(r), mix(g), mix(b)).hex())
}

/// The names typed in Also label: split at commas, semicolons, spaces and
/// new lines, each trimmed, none empty, each once (the first spelling).
pub fn parse_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let name = name.trim();
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// Readers of a figure, for the colour check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vision {
    Most,
    Protan,
    Deutan,
}

/// Machado, Oliveira and Fernandes (2009) at full strength, on linear RGB.
const PROTAN: [[f64; 3]; 3] = [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
];
const DEUTAN: [[f64; 3]; 3] = [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.011820, 0.042940, 0.968881],
];

fn linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A colour as CIELAB (D65), as `vision` sees it.
fn lab(colour: Rgb, vision: Vision) -> [f64; 3] {
    let mut rgb = [linear(colour.0), linear(colour.1), linear(colour.2)];
    let matrix = match vision {
        Vision::Most => None,
        Vision::Protan => Some(PROTAN),
        Vision::Deutan => Some(DEUTAN),
    };
    if let Some(m) = matrix {
        let seen: Vec<f64> = (0..3)
            .map(|i| (m[i][0] * rgb[0] + m[i][1] * rgb[1] + m[i][2] * rgb[2]).clamp(0.0, 1.0))
            .collect();
        rgb = [seen[0], seen[1], seen[2]];
    }
    let [r, g, b] = rgb;
    let x = 0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b;
    let z = 0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b;
    let f = |t: f64| {
        if t > 216.0 / 24389.0 {
            t.cbrt()
        } else {
            (24389.0 / 27.0 * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (f(x / 0.950_47), f(y), f(z / 1.088_83));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// CIEDE2000.
fn ciede2000(a: [f64; 3], b: [f64; 3]) -> f64 {
    use std::f64::consts::PI;
    let [l1, a1, b1] = a;
    let [l2, a2, b2] = b;
    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let c_bar = (c1 + c2) / 2.0;
    let g = 0.5 * (1.0 - (c_bar.powi(7) / (c_bar.powi(7) + 25f64.powi(7))).sqrt());
    let a1p = (1.0 + g) * a1;
    let a2p = (1.0 + g) * a2;
    let c1p = a1p.hypot(b1);
    let c2p = a2p.hypot(b2);
    let hue = |b: f64, a: f64| {
        if b == 0.0 && a == 0.0 {
            0.0
        } else {
            let h = b.atan2(a).to_degrees();
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let h1p = hue(b1, a1p);
    let h2p = hue(b2, a2p);
    let dl = l2 - l1;
    let dc = c2p - c1p;
    let dh = if c1p * c2p == 0.0 {
        0.0
    } else if (h2p - h1p).abs() <= 180.0 {
        h2p - h1p
    } else if h2p - h1p > 180.0 {
        h2p - h1p - 360.0
    } else {
        h2p - h1p + 360.0
    };
    let dh_big = 2.0 * (c1p * c2p).sqrt() * (dh.to_radians() / 2.0).sin();
    let l_bar = (l1 + l2) / 2.0;
    let c_bar_p = (c1p + c2p) / 2.0;
    let h_bar = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        (h1p + h2p) / 2.0
    } else if h1p + h2p < 360.0 {
        (h1p + h2p + 360.0) / 2.0
    } else {
        (h1p + h2p - 360.0) / 2.0
    };
    let t = 1.0 - 0.17 * (h_bar - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_bar).to_radians().cos()
        + 0.32 * (3.0 * h_bar + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_bar - 63.0).to_radians().cos();
    let d_theta = 30.0 * (-((h_bar - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * (c_bar_p.powi(7) / (c_bar_p.powi(7) + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (l_bar - 50.0).powi(2) / (20.0 + (l_bar - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * c_bar_p;
    let sh = 1.0 + 0.015 * c_bar_p * t;
    let rt = -(2.0 * d_theta * PI / 180.0).sin() * rc;
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dh_big / sh).powi(2) + rt * (dc / sc) * (dh_big / sh))
        .sqrt()
}

/// How far apart two colours look to `vision` (CIEDE2000; under about 10
/// they are hard to tell apart as small dots).
pub fn colour_distance(a: Rgb, b: Rgb, vision: Vision) -> f64 {
    ciede2000(lab(a, vision), lab(b, vision))
}

/// Closer than this to protan or deutan readers, two colours a figure
/// uses get the warning.
pub const LOOK_ALIKE: f64 = 10.0;

/// The pairs of `colours` (name, colour) that look alike to protan or
/// deutan readers, in order.
pub fn look_alike(colours: &[(String, String)]) -> Vec<(&str, &str)> {
    let mut pairs = Vec::new();
    for (i, (name_a, a)) in colours.iter().enumerate() {
        for (name_b, b) in &colours[i + 1..] {
            let (Some(a), Some(b)) = (parse_colour(a), parse_colour(b)) else {
                continue;
            };
            if a == b {
                continue;
            }
            if [Vision::Protan, Vision::Deutan]
                .iter()
                .any(|&vision| colour_distance(a, b, vision) < LOOK_ALIKE)
            {
                pairs.push((name_a.as_str(), name_b.as_str()));
            }
        }
    }
    pairs
}

/// The named colours of a swatch's menu: Sandhill's, NPG's groups, the
/// colour-blind safe ones, black and greys.
pub const NAMED_COLOURS: [(&str, &str, &str); 35] = [
    ("Sandhill's", "Red", "#E41A1C"),
    ("Sandhill's", "Light red", "#FB9A99"),
    ("Sandhill's", "Blue", "#1F78B4"),
    ("Sandhill's", "Light blue", "#A6CEE3"),
    ("Groups", "Tomato red", NPG_GROUPS[0]),
    ("Groups", "Cyan", NPG_GROUPS[1]),
    ("Groups", "Teal", NPG_GROUPS[2]),
    ("Groups", "Deep blue", NPG_GROUPS[3]),
    ("Groups", "Salmon", NPG_GROUPS[4]),
    ("Groups", "Slate blue", NPG_GROUPS[5]),
    ("Groups", "Mint", NPG_GROUPS[6]),
    ("Groups", "Crimson", NPG_GROUPS[7]),
    ("Groups", "Brown", NPG_GROUPS[8]),
    ("Groups", "Taupe", NPG_GROUPS[9]),
    ("D3", "Blue", D3_GROUPS[0]),
    ("D3", "Orange", D3_GROUPS[1]),
    ("D3", "Green", D3_GROUPS[2]),
    ("D3", "Red", D3_GROUPS[3]),
    ("D3", "Purple", D3_GROUPS[4]),
    ("D3", "Brown", D3_GROUPS[5]),
    ("D3", "Pink", D3_GROUPS[6]),
    ("D3", "Olive", D3_GROUPS[8]),
    ("D3", "Cyan", D3_GROUPS[9]),
    ("Colour-blind safe", "Vermillion", "#D55E00"),
    ("Colour-blind safe", "Blue", "#0072B2"),
    ("Colour-blind safe", "Bluish green", "#009E73"),
    ("Colour-blind safe", "Orange", "#E69F00"),
    ("Colour-blind safe", "Reddish purple", "#CC79A7"),
    ("Colour-blind safe", "Sky blue", "#56B4E9"),
    ("Colour-blind safe", "Yellow", "#F0E442"),
    ("Black and greys", "Black", "#000000"),
    ("Black and greys", "Dark grey", "grey40"),
    ("Black and greys", "Grey", "grey70"),
    ("Black and greys", "Light grey", "grey85"),
    ("Black and greys", "D3 grey", "#7F7F7F"),
];

/// A colour's name in the menus, else its code.
pub fn colour_name(colour: &str) -> String {
    let parsed = parse_colour(colour);
    NAMED_COLOURS
        .iter()
        .find(|(_, _, code)| parse_colour(code) == parsed && parsed.is_some())
        .map_or_else(|| colour.to_string(), |(_, name, _)| (*name).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A step keeps several figures saved from the Signal, all of the same
    /// kind and table: each is its own request's by its name; any other
    /// figure is matched by its kind and table alone.
    #[test]
    fn a_figure_saved_from_the_signal_is_told_apart_by_its_name() {
        let request = |plot: QuickPlot, name: &str| QuickRequest::Plot {
            plot,
            table: "regions_deseq2".into(),
            settings: Box::new(QuickSettings {
                signal: (plot == QuickPlot::SignalView).then(|| {
                    Box::new(crate::QuickSignal {
                        name: name.into(),
                        ..Default::default()
                    })
                }),
                ..Default::default()
            }),
            output: None,
        };
        let figure = |plot: QuickPlot, label: &str| GuidedFigure {
            file: String::new(),
            label: label.into(),
            plot: Some(plot),
            table: Some("regions_deseq2".into()),
        };
        let (klk3, fkbp5) = (
            request(QuickPlot::SignalView, "KLK3"),
            request(QuickPlot::SignalView, "FKBP5"),
        );
        let saved = figure(QuickPlot::SignalView, "Signal at FKBP5");
        assert!(!draws_figure(&klk3, &saved));
        assert!(draws_figure(&fkbp5, &saved));
        assert_eq!(
            figure_label(QuickPlot::SignalView, &QuickSettings::default()),
            None
        );
        // Kind and table alone for the rest.
        let volcano = request(QuickPlot::Volcano, "");
        assert!(draws_figure(
            &volcano,
            &figure(QuickPlot::Volcano, "Volcano")
        ));
        assert!(draws_figure(
            &volcano,
            &figure(QuickPlot::Volcano, "Anything")
        ));
        assert!(!draws_figure(&volcano, &figure(QuickPlot::Ma, "Volcano")));
        // The tab's mode and the fitted scale are Sandhill's for a view.
        let drawn = QuickFigure::drawn(QuickPlot::SignalView, &QuickSettings::default());
        assert_eq!(
            (drawn.every_sample, drawn.scale_limit, drawn.gene_names),
            (Some(false), None, Some(true))
        );
    }

    fn rgb(text: &str) -> Rgb {
        parse_colour(text).unwrap()
    }

    fn near(value: f64, expected: f64, within: f64) {
        assert!(
            (value - expected).abs() <= within,
            "{value} is not within {within} of {expected}"
        );
    }

    #[test]
    fn the_plans_colour_blind_numbers_come_out() {
        let d = |a: &str, b: &str, v| colour_distance(rgb(a), rgb(b), v);
        near(d("#E41A1C", "#1F78B4", Vision::Most), 50.0, 1.5);
        near(d("#E41A1C", "#1F78B4", Vision::Protan), 46.0, 1.5);
        near(d("#E41A1C", "#1F78B4", Vision::Deutan), 54.0, 1.5);
        near(d("#FB9A99", "grey70", Vision::Most), 23.0, 1.5);
        near(d("#FB9A99", "grey70", Vision::Protan), 8.0, 1.0);
        near(d("#FB9A99", "grey70", Vision::Deutan), 14.0, 1.5);
        near(d("#FF7F0E", "#2CA02C", Vision::Most), 55.0, 1.5);
        near(d("#FF7F0E", "#2CA02C", Vision::Protan), 1.3, 0.5);
        near(d("#FF7F0E", "#2CA02C", Vision::Deutan), 15.0, 1.5);
        near(d("#2CA02C", "#D62728", Vision::Most), 72.0, 1.5);
        near(d("#2CA02C", "#D62728", Vision::Protan), 25.0, 1.5);
        near(d("#2CA02C", "#D62728", Vision::Deutan), 4.6, 0.5);
    }

    #[test]
    fn colour_blind_safe_colours_hold_up_and_npg_has_close_pairs() {
        let safe = QuickColours::colour_blind();
        let mut used: Vec<(String, String)> = [
            &safe.higher,
            &safe.higher_light,
            &safe.lower,
            &safe.lower_light,
            &safe.unchanged,
        ]
        .iter()
        .enumerate()
        .map(|(i, c)| (format!("change {i}"), (*c).clone()))
        .collect();
        assert!(look_alike(&used).is_empty(), "{:?}", look_alike(&used));
        used = (0..8)
            .map(|at| {
                (
                    format!("group {at}"),
                    safe.group("", at, OKABE_ITO_GROUPS.len()),
                )
            })
            .collect();
        assert!(look_alike(&used).is_empty(), "{:?}", look_alike(&used));
        for vision in [Vision::Protan, Vision::Deutan] {
            for (i, a) in OKABE_ITO_GROUPS.iter().enumerate() {
                for b in &OKABE_ITO_GROUPS[i + 1..] {
                    assert!(colour_distance(rgb(a), rgb(b), vision) >= LOOK_ALIKE);
                }
            }
        }
        let npg: Vec<_> = NPG_GROUPS
            .iter()
            .map(|colour| (colour_name(colour), (*colour).to_string()))
            .collect();
        assert!(look_alike(&npg[..3]).is_empty());
        assert_eq!(
            look_alike(&npg),
            vec![
                ("Tomato red", "Crimson"),
                ("Tomato red", "Brown"),
                ("Cyan", "Slate blue"),
                ("Teal", "Salmon"),
                ("Teal", "Taupe"),
                ("Salmon", "Taupe"),
            ]
        );
    }

    #[test]
    fn light_shades_are_mixed_with_45_percent_white() {
        assert_eq!(light_shade("#D55E00").as_deref(), Some("#E8A673"));
        assert_eq!(light_shade("#0072B2").as_deref(), Some("#73B1D5"));
        let mut own = QuickColours::sandhill();
        own.set_higher("#7B3294");
        assert_eq!(own.higher, "#7B3294");
        assert_eq!(own.higher_light, light_shade("#7B3294").unwrap());
    }

    #[test]
    fn colours_are_read_whole_or_refused() {
        assert_eq!(parse_colour("#7b3294"), Some(Rgb(0x7B, 0x32, 0x94)));
        assert_eq!(parse_colour(" 7B3294 "), Some(Rgb(0x7B, 0x32, 0x94)));
        assert_eq!(parse_colour("#fff"), Some(Rgb(255, 255, 255)));
        assert_eq!(parse_colour("grey70"), Some(Rgb(179, 179, 179)));
        assert_eq!(parse_colour("Gray40"), Some(Rgb(102, 102, 102)));
        for refused in [
            "", "#", "#12345", "#1234567", "red", "grey101", "grey", "#12g456",
        ] {
            assert_eq!(parse_colour(refused), None, "{refused}");
        }
        assert_eq!(colour_name("#d55e00"), "Vermillion");
        assert_eq!(colour_name("#7B3294"), "#7B3294");
    }

    #[test]
    fn names_are_split_trimmed_and_kept_once() {
        assert_eq!(
            parse_names(" TMPRSS2, AR,,MYC\nAR ; KLK3 "),
            vec!["TMPRSS2", "AR", "MYC", "KLK3"]
        );
        assert!(parse_names(" , ;\n").is_empty());
    }

    #[test]
    fn options_go_over_sandhills_and_back() {
        let settings = QuickSettings {
            gene: Some("gene_id".into()),
            mean: Some("baseMean".into()),
            comparison: Some(crate::QuickComparison {
                higher: "R1881".into(),
                lower: "Vehicle".into(),
            }),
            ..Default::default()
        };
        let sandhill = QuickFigure::sandhill(QuickPlot::Volcano, &settings);
        assert_eq!(sandhill.labelled, Some(10));
        assert_eq!(sandhill.dots, Some(QuickDots::ByAverage));
        assert_eq!(
            sandhill.group_titles,
            Some(("R1881".into(), "Vehicle".into()))
        );
        assert!(!QuickFigure::is_own(QuickPlot::Volcano, &settings));
        let mut kept = settings.clone();
        kept.figure = Some(QuickFigure {
            labelled: Some(5),
            label_genes: vec!["TMPRSS2".into()],
            ..Default::default()
        });
        kept.colours = Some(QuickColours::colour_blind());
        let json = serde_json::to_string(&kept).unwrap();
        let back: QuickSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, kept);
        let drawn = QuickFigure::drawn(QuickPlot::Volcano, &back);
        assert_eq!(drawn.labelled, Some(5));
        assert_eq!(drawn.text_size, Some(TEXT_SIZE));
        assert!(QuickFigure::is_own(QuickPlot::Volcano, &back));
        // A request recorded before options reads as Sandhill's.
        let old: QuickSettings = serde_json::from_str(r#"{"gene":"gene_id"}"#).unwrap();
        assert!(old.figure.is_none() && old.colours.is_none());
    }

    proptest! {
        #[test]
        fn any_typed_names_give_trimmed_nonempty_names(text in "\\PC{0,80}") {
            for name in parse_names(&text) {
                prop_assert!(!name.is_empty());
                prop_assert_eq!(name.trim(), name.as_str());
                prop_assert!(!name.contains([',', ';']));
                prop_assert!(!name.chars().any(char::is_whitespace));
            }
        }

        #[test]
        fn any_typed_colour_is_read_whole_or_refused(text in "\\PC{0,12}") {
            if let Some(colour) = parse_colour(&text) {
                // Read whole: writing it back reads the same colour.
                prop_assert_eq!(parse_colour(&colour.hex()), Some(colour));
                let t = text.trim().to_ascii_lowercase();
                let t = t.strip_prefix('#').unwrap_or(&t);
                let named = ["black", "white"].contains(&t)
                    || t.starts_with("grey")
                    || t.starts_with("gray");
                prop_assert!(named || ((t.len() == 6 || t.len() == 3)
                    && t.bytes().all(|b| b.is_ascii_hexdigit())));
            }
        }

        #[test]
        fn any_hex_colour_is_read_exactly(r in any::<u8>(), g in any::<u8>(), b in any::<u8>()) {
            let colour = Rgb(r, g, b);
            prop_assert_eq!(parse_colour(&colour.hex()), Some(colour));
            prop_assert_eq!(parse_colour(&colour.hex()[1..].to_lowercase()), Some(colour));
        }
    }
}
