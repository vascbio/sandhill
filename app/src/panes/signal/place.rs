//! The Signal tab's arithmetic, with no screen: the place in view, typing
//! a place, zooming about a point and dragging within a chromosome, the
//! pieces of signal kept on the Mac, the ruler's marks and the one scale
//! (`docs/design/done/genome-browser-plan.md`, sections 3 to 5).
//!
//! Places are 0-based with the end excluded, as the daemon's are; they
//! are said 1-based with the end included, as UCSC, IGV and the regions'
//! ids say them (`chr19:50,840,001-50,884,000`).

/// The fewest bases in view (section 5, "Limits").
pub const LEAST_BASES: f64 = 40.0;
/// Going to a gene shows at least this many bases (section 4).
pub const LEAST_GENE_VIEW: f64 = 10_000.0;
/// Columns in one piece of a track kept on the Mac (section 3).
pub const PIECE_COLUMNS: u32 = 1024;
/// Past this many bases in view the genes are plain bars, protein-coding
/// ones only (section 4, "Zoomed far out").
pub const GENES_AS_BARS: f64 = 2_000_000.0;

/// What is in view: `width` bases from `start` on `chromosome`.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub chromosome: String,
    pub start: f64,
    pub width: f64,
}

impl Window {
    pub fn end(&self) -> f64 {
        self.start + self.width
    }

    /// The same place as `other`, to within a base.
    pub fn same_as(&self, other: &Window) -> bool {
        self.chromosome == other.chromosome
            && (self.start - other.start).abs() < 1.0
            && (self.width - other.width).abs() < 1.0
    }

    /// The window kept inside its chromosome of `length` bases, no
    /// narrower than [`LEAST_BASES`] and no wider than the chromosome.
    pub fn clamped(mut self, length: f64) -> Window {
        let length = length.max(1.0);
        self.width = self.width.clamp(LEAST_BASES.min(length), length);
        self.start = self.start.clamp(0.0, length - self.width);
        self
    }

    /// Zoomed by `factor` (above 1 shows more) about the point at
    /// `fraction` of the width from the left, which stays where it was.
    pub fn zoomed(&self, factor: f64, fraction: f64, length: f64) -> Window {
        let fraction = fraction.clamp(0.0, 1.0);
        let anchor = self.start + fraction * self.width;
        let width = (self.width * factor).clamp(LEAST_BASES.min(length), length);
        Window {
            chromosome: self.chromosome.clone(),
            start: anchor - fraction * width,
            width,
        }
        .clamped(length)
    }

    /// Moved by `bases` (positive goes right along the chromosome).
    pub fn moved(&self, bases: f64, length: f64) -> Window {
        Window {
            chromosome: self.chromosome.clone(),
            start: self.start + bases,
            width: self.width,
        }
        .clamped(length)
    }

    /// The whole bases in view, rounded outward.
    pub fn bases(&self) -> (u32, u32) {
        (
            self.start.floor().max(0.0) as u32,
            self.end().ceil().max(0.0) as u32,
        )
    }

    /// "chr19:50,840,001-50,884,000".
    pub fn said(&self) -> String {
        let (start, end) = self.bases();
        place_said(&self.chromosome, start, end)
    }
}

/// The view `t` of the way (0 to 1) from `from` to `to` on one
/// chromosome, easing out: the middle moves evenly, the width by equal
/// ratios, so zooming in and out reads the same.
pub fn between(from: &Window, to: &Window, t: f64) -> Window {
    let t = t.clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - t).powi(3);
    let width = (from.width.ln() + (to.width.ln() - from.width.ln()) * eased).exp();
    let (a, b) = (from.start + from.width / 2.0, to.start + to.width / 2.0);
    let middle = a + (b - a) * eased;
    if t <= 0.0 {
        return from.clone();
    }
    if t >= 1.0 {
        return to.clone();
    }
    Window {
        chromosome: to.chromosome.clone(),
        start: middle - width / 2.0,
        width,
    }
}

/// "chr19:50,840,001-50,884,000" for the 0-based `start..end`.
pub fn place_said(chromosome: &str, start: u32, end: u32) -> String {
    format!(
        "{chromosome}:{}-{}",
        grouped(u64::from(start) + 1),
        grouped(u64::from(end))
    )
}

/// A window around a gene: the whole gene with a fifth of its length on
/// each side, never less than [`LEAST_GENE_VIEW`] bases.
pub fn around_gene(chromosome: &str, start: u32, end: u32, length: f64) -> Window {
    let gene = f64::from(end.saturating_sub(start)).max(1.0);
    let width = (gene * 1.4).max(LEAST_GENE_VIEW);
    let middle = f64::from(start) + gene / 2.0;
    Window {
        chromosome: chromosome.to_owned(),
        start: middle - width / 2.0,
        width,
    }
    .clamped(length)
}

/// The widest a gene search opens the view to take in the gene's changed
/// regions (Juanjose, 2026-12-14): 100 kb, where Nearby genes' own
/// distance figure ends its last measured bin (10 to 100 kb); a gene
/// longer than that is still shown whole.
pub const GENE_REGIONS_MOST: f64 = 100_000.0;

/// A searched gene's window with the changed regions that belong to it
/// (`regions`, nearest first, of `total`; the daemon's
/// `SignalChangedNear`): the gene and its regions together, with the room
/// [`around_gene`] gives, while that is at most [`GENE_REGIONS_MOST`] bases
/// or the gene's own window when wider. Past that the nearest only: the
/// first region that would go past it and every farther one are left out,
/// and counted. Regions already inside the gene's own window change
/// nothing (Juanjose, 2026-12-14).
pub fn around_gene_and_regions(
    chromosome: &str,
    start: u32,
    end: u32,
    regions: &[(u32, u32)],
    total: usize,
    length: f64,
) -> (Window, usize) {
    let own = around_gene(chromosome, start, end, length);
    let most = GENE_REGIONS_MOST.max(own.width);
    let in_own = |&(s, e): &(u32, u32)| f64::from(s) >= own.start && f64::from(e) <= own.end();
    let (mut from, mut to) = (start, end);
    let (mut taken, mut widened) = (0, false);
    for region in regions {
        let (f, t) = (from.min(region.0), to.max(region.1));
        // One the gene's own window shows already costs nothing, and stays
        // in view if another widens it.
        if in_own(region) {
            (from, to) = (f, t);
            taken += 1;
            continue;
        }
        if around_gene(chromosome, f, t, length).width > most + 0.5 {
            break;
        }
        (from, to, widened) = (f, t, true);
        taken += 1;
    }
    let left_out = total.max(regions.len()) - taken;
    let window = if widened {
        around_gene(chromosome, from, to, length)
    } else {
        own
    };
    (window, left_out)
}

/// The bar's line after a gene search that left `more` of the gene's
/// changed regions (a ChIP-seq analysis's peaks) out of view.
pub fn more_regions_said(more: usize, gene: &str, chip: bool) -> String {
    let what = if chip {
        "changed peak"
    } else {
        "changed region"
    };
    if more == 1 {
        format!("1 more {what} of {gene} lies farther away")
    } else {
        format!(
            "{} more {what}s of {gene} lie farther away",
            grouped(more as u64)
        )
    }
}

/// Going to a changed region shows it in the middle with room on both
/// sides: twenty times its width, never less than this (section 5).
pub const REGION_ROOM: f64 = 20.0;

/// A window around a changed region `start..end`: the region in the
/// middle, twenty times its width, never less than [`LEAST_GENE_VIEW`]
/// bases, kept inside the chromosome.
pub fn around_region(chromosome: &str, start: u32, end: u32, length: f64) -> Window {
    // The step's own picture shows each region so too (phase 3).
    let (start, width) = sandhill_proto::signal_region_view(start, end, length);
    Window {
        chromosome: chromosome.to_owned(),
        start,
        width,
    }
    .clamped(length)
}

/// A gene's drawn line: its transcript's first exon to its last, else the
/// gene's own span.
pub fn drawn_span(gene: &sandhill_proto::SignalGene) -> (u32, u32) {
    match (gene.exons.first(), gene.exons.last()) {
        (Some(first), Some(last)) => (first.0, last.1),
        _ => (gene.start, gene.end),
    }
}

/// What a figure saved from `w` is named after ("Signal at KLK3"): the
/// gene typed in the field when its line is in view; else the gene whose
/// line is nearest the view's middle, protein-coding ones first; else the
/// place (genome-browser-plan, section 6: "the gene in view, or the
/// place").
pub fn figure_name(genes: &[sandhill_proto::SignalGene], w: &Window, typed: &str) -> String {
    let (start, end) = (w.start, w.end());
    let middle = start + w.width / 2.0;
    let shown: Vec<&sandhill_proto::SignalGene> = genes
        .iter()
        .filter(|gene| {
            let (s, e) = drawn_span(gene);
            f64::from(e) > start && f64::from(s) < end && !gene.name.is_empty()
        })
        .collect();
    let typed = typed.trim();
    if let Some(gene) = shown
        .iter()
        .find(|gene| !typed.is_empty() && gene.name.eq_ignore_ascii_case(typed))
    {
        return gene.name.clone();
    }
    let distance = |gene: &sandhill_proto::SignalGene| {
        let (s, e) = drawn_span(gene);
        let (s, e) = (f64::from(s), f64::from(e));
        if middle < s {
            s - middle
        } else if middle > e {
            middle - e
        } else {
            0.0
        }
    };
    shown
        .iter()
        .min_by(|a, b| {
            let coding = |g: &sandhill_proto::SignalGene| g.kind != "protein_coding";
            coding(a)
                .cmp(&coding(b))
                .then(distance(a).total_cmp(&distance(b)))
        })
        .map_or_else(|| w.said(), |gene| gene.name.clone())
}

/// A log2 fold change as the fold it is, whichever way: "11.3-fold",
/// "245-fold".
pub fn fold_said(log2: f64) -> String {
    let fold = 2f64.powf(log2.abs());
    if !fold.is_finite() {
        return "–".into();
    }
    if fold < 100.0 {
        format!("{fold:.1}-fold")
    } else {
        format!("{}-fold", grouped(fold.round() as u64))
    }
}

/// An adjusted p-value in words: two digits down to 0.001, then
/// "3 × 10⁻²¹²"; "< 1 × 10⁻³⁰⁰" where it was too small to keep.
pub fn padj_said(p: f64) -> String {
    if !p.is_finite() || p < 0.0 {
        return "–".into();
    }
    if p == 0.0 || p < 1e-300 {
        return "< 1 × 10⁻³⁰⁰".into();
    }
    if p >= 0.001 {
        let text = format!("{p:.1e}");
        return format!("{}", text.parse::<f64>().unwrap_or(p));
    }
    let text = format!("{p:.0e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    format!("{mantissa} × 10{}", superscript(exponent))
}

/// `-212` as "⁻²¹²".
fn superscript(n: i32) -> String {
    let digits = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut out = String::new();
    if n < 0 {
        out.push('⁻');
    }
    for c in n.unsigned_abs().to_string().chars() {
        out.push(digits[c.to_digit(10).unwrap_or(0) as usize]);
    }
    out
}

/// What a typed place says: a stretch, or one base to centre on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// 0-based, end excluded.
    Stretch {
        chromosome: String,
        start: u32,
        end: u32,
    },
    /// 0-based.
    Base { chromosome: String, at: u32 },
}

/// Reads a typed place: `chr19:50,840,001-50,884,000` (an en dash, a
/// space or `..` between the two also do), `chr19:50850700`, or a
/// region's id (`chr19:50850403-50851090`). The chromosome is one of
/// `chromosomes`, matched in any case and with or without `chr`. `None`
/// when it isn't a place.
pub fn parse_place(text: &str, chromosomes: &[String]) -> Option<Typed> {
    let text = text.trim();
    let (name, rest) = text.rsplit_once(':')?;
    let chromosome = chromosome_named(name.trim(), chromosomes)?;
    let rest: String = rest.chars().filter(|c| *c != ',' && *c != '_').collect();
    let rest = rest.trim();
    let number = |s: &str| -> Option<u32> {
        let s = s.trim();
        (!s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    for between in ["..", "-", "–", "—", " "] {
        if let Some((a, b)) = rest.split_once(between) {
            let (a, b) = (number(a)?, number(b)?);
            let (low, high) = (a.min(b), a.max(b));
            if low == 0 {
                return None;
            }
            return Some(Typed::Stretch {
                chromosome,
                start: low - 1,
                end: high,
            });
        }
    }
    let at = number(rest)?;
    (at > 0).then(|| Typed::Base {
        chromosome,
        at: at - 1,
    })
}

/// The chromosome `name` stands for: the same name, in any case, with or
/// without `chr`.
pub fn chromosome_named(name: &str, chromosomes: &[String]) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let bare = |n: &str| -> String {
        let lower = n.to_ascii_lowercase();
        lower.strip_prefix("chr").unwrap_or(&lower).to_string()
    };
    chromosomes
        .iter()
        .find(|c| c.as_str() == name)
        .or_else(|| chromosomes.iter().find(|c| c.eq_ignore_ascii_case(name)))
        .or_else(|| chromosomes.iter().find(|c| bare(c) == bare(name)))
        .cloned()
}

/// `n` with commas between thousands.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A width in words: "640 bases", "44 kb", "1.2 Mb".
pub fn width_said(bases: f64) -> String {
    let bases = bases.round().max(0.0);
    if bases < 1_000.0 {
        format!("{} bases", bases as u64)
    } else if bases < 1_000_000.0 {
        let kb = bases / 1_000.0;
        if kb < 10.0 {
            format!("{:.1} kb", kb).replace(".0 kb", " kb")
        } else {
            format!("{} kb", kb.round() as u64)
        }
    } else {
        let mb = bases / 1_000_000.0;
        if mb < 10.0 {
            format!("{:.1} Mb", mb).replace(".0 Mb", " Mb")
        } else {
            format!("{} Mb", mb.round() as u64)
        }
    }
}

/// The detail kept for a view `bases_per_point` wide: the largest power
/// of two bases a column no coarser than a point, so the screen never
/// shows fewer columns than points.
pub fn detail(bases_per_point: f64) -> u32 {
    // The figures R draws read the same columns (phase 3).
    sandhill_proto::signal_detail(bases_per_point)
}

/// One piece of a track kept on the Mac: [`PIECE_COLUMNS`] columns of
/// `detail` bases each, the `index`-th from the chromosome's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Piece {
    pub detail: u32,
    pub index: u32,
}

impl Piece {
    /// The bases it covers in a chromosome of `length`, and how many
    /// columns it is read in (fewer at the chromosome's end).
    pub fn span(self, length: u32) -> Option<(u32, u32, u32)> {
        let wide = u64::from(self.detail) * u64::from(PIECE_COLUMNS);
        let start = u64::from(self.index) * wide;
        if start >= u64::from(length) {
            return None;
        }
        let end = (start + wide).min(u64::from(length));
        let columns = (end - start).div_ceil(u64::from(self.detail)) as u32;
        Some((start as u32, end as u32, columns.max(1)))
    }
}

/// The pieces that cover `start..end` at `detail`, and `margin` bases
/// more on each side (a screen's worth is fetched ahead).
pub fn pieces(start: f64, end: f64, margin: f64, detail: u32, length: u32) -> Vec<Piece> {
    let wide = f64::from(detail) * f64::from(PIECE_COLUMNS);
    let from = ((start - margin).max(0.0) / wide).floor() as u32;
    let to = ((end + margin).min(f64::from(length)) / wide).ceil() as u32;
    (from..to.max(from + 1))
        .map(|index| Piece { detail, index })
        .filter(|piece| piece.span(length).is_some())
        .collect()
}

/// Column `i`'s first base of `columns` over `start..end`, as the daemon
/// cuts them (`SignalColumns`).
pub fn column_edge(start: u32, end: u32, columns: u32, i: u32) -> u32 {
    start + (u64::from(end - start) * u64::from(i) / u64::from(columns.max(1))) as u32
}

/// The ruler's step: the smallest of 1, 2 and 5 times a power of ten
/// bases that puts marks at least `least` points apart.
pub fn ruler_step(bases_per_point: f64, least: f64) -> f64 {
    let want = (bases_per_point * least).max(1.0);
    let power = 10f64.powf(want.log10().floor());
    for times in [1.0, 2.0, 5.0, 10.0] {
        if power * times >= want {
            return power * times;
        }
    }
    power * 10.0
}

/// The marks of a ruler over `start..end` every `step` bases.
pub fn ruler_marks(start: f64, end: f64, step: f64) -> Vec<f64> {
    let first = (start / step).ceil() * step;
    let mut marks = Vec::new();
    let mut at = first;
    while at <= end && marks.len() < 1000 {
        marks.push(at);
        at += step;
    }
    marks
}

/// The one scale's top: the highest value in view rounded up to 1, 1.5,
/// 2, 2.5, 3, 4, 5, 6 or 8 times a power of ten; 1 when nothing is in
/// view.
pub fn scale_top(highest: f64) -> f64 {
    // The figures R draws round the same way (phase 3).
    sandhill_proto::signal_scale_top(highest)
}

/// A scale's top in words: "10", "2.5", "0.4".
pub fn scale_said(top: f64) -> String {
    if top >= 10.0 || (top.fract()).abs() < 1e-9 {
        format!("{}", top.round() as u64)
    } else {
        let text = format!("{top:.3}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// A signal value in words, to one decimal (two below 1).
pub fn value_said(value: f32) -> String {
    if value.is_nan() {
        return "no data".into();
    }
    if value.abs() < 1.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn names() -> Vec<String> {
        ["chr1", "chr19", "chrX", "chrM", "GL000008.2"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    /// "Signal at KLK3": the gene typed while its line is in view, else the
    /// protein-coding gene nearest the middle, else the place.
    #[test]
    fn a_saved_figure_is_named_after_the_gene_in_view_or_the_place() {
        let gene = |name: &str, kind: &str, start: u32, end: u32| sandhill_proto::SignalGene {
            name: name.into(),
            kind: kind.into(),
            start,
            end,
            exons: vec![(start, start + 100), (end - 100, end)],
            ..Default::default()
        };
        // The KLK locus as the drawing shows it, 44 kb.
        let w = Window {
            chromosome: "chr19".into(),
            start: 50_840_000.0,
            width: 44_000.0,
        };
        let genes = [
            gene("KLK3", "protein_coding", 50_854_914, 50_860_767),
            gene(
                "KLKP1",
                "transcribed_unprocessed_pseudogene",
                50_861_000,
                50_866_000,
            ),
            gene("KLK2", "protein_coding", 50_873_000, 50_880_000),
        ];
        // The middle, 50,862,000, is in KLKP1, but protein-coding first.
        assert_eq!(figure_name(&genes, &w, ""), "KLK3");
        assert_eq!(figure_name(&genes, &w, "klk2"), "KLK2");
        // A gene typed but out of view doesn't name it.
        assert_eq!(figure_name(&genes, &w, "FKBP5"), "KLK3");
        // No gene's line in view: the place.
        let far = Window {
            chromosome: "chr19".into(),
            start: 1_000.0,
            width: 10_000.0,
        };
        assert_eq!(figure_name(&genes, &far, ""), "chr19:1,001-11,000");
    }

    #[test]
    fn places_are_read_as_people_type_them() {
        let n = names();
        let stretch = |c: &str, s, e| {
            Some(Typed::Stretch {
                chromosome: c.into(),
                start: s,
                end: e,
            })
        };
        assert_eq!(
            parse_place("chr19:50,840,001-50,884,000", &n),
            stretch("chr19", 50_840_000, 50_884_000)
        );
        assert_eq!(
            parse_place(" 19:50840001–50884000 ", &n),
            stretch("chr19", 50_840_000, 50_884_000)
        );
        assert_eq!(
            parse_place("CHRX:48,762,001..48,806,000", &n),
            stretch("chrX", 48_762_000, 48_806_000)
        );
        assert_eq!(
            parse_place("chr19:50850403-50851090", &n),
            stretch("chr19", 50_850_402, 50_851_090)
        );
        assert_eq!(
            parse_place("chr19:50850700", &n),
            Some(Typed::Base {
                chromosome: "chr19".into(),
                at: 50_850_699
            })
        );
        assert_eq!(
            parse_place("GL000008.2:297-1070", &n),
            stretch("GL000008.2", 296, 1070)
        );
        for not in ["KLK3", "chr23:1-5", "chr19:", "chr19:0-5", "chr19:a-b", ""] {
            assert_eq!(parse_place(not, &n), None, "{not}");
        }
    }

    #[test]
    fn widths_and_numbers_are_said_plainly() {
        assert_eq!(grouped(50_840_000), "50,840,000");
        assert_eq!(grouped(999), "999");
        assert_eq!(width_said(44_000.0), "44 kb");
        assert_eq!(width_said(2_500.0), "2.5 kb");
        assert_eq!(width_said(640.0), "640 bases");
        assert_eq!(width_said(156_040_895.0), "156 Mb");
        assert_eq!(width_said(1_200_000.0), "1.2 Mb");
        assert_eq!(scale_said(10.0), "10");
        assert_eq!(scale_said(2.5), "2.5");
        assert_eq!(scale_said(0.4), "0.4");
        assert_eq!(value_said(9.24), "9.2");
        assert_eq!(value_said(0.374), "0.37");
    }

    #[test]
    fn a_gene_is_shown_whole_with_room_never_under_ten_thousand_bases() {
        // KLK3: 5,853 bases, so 10,000 around its middle.
        let w = around_gene("chr19", 50_854_914, 50_860_767, 58_617_616.0);
        assert_eq!(w.width, LEAST_GENE_VIEW);
        assert!(w.start < 50_854_914.0 && w.end() > 50_860_767.0);
        // TMPRSS2: 66,821 bases, a fifth on each side.
        let w = around_gene("chr21", 41_464_295, 41_531_116, 46_709_983.0);
        assert!((w.width - 66_821.0 * 1.4).abs() < 1e-6);
        // Near the chromosome's start, the window stays inside it.
        let w = around_gene("chrM", 10, 100, 16_569.0);
        assert_eq!(w.start, 0.0);
    }

    /// A gene searched (Juanjose, 2026-12-14): KLK3's enhancer, 3.8 kb
    /// before it, was just outside its own window.
    #[test]
    fn a_searched_gene_is_shown_with_its_changed_regions_up_to_a_cap() {
        let chr19 = 58_617_616.0;
        let (start, end) = (50_854_914, 50_860_767);
        let own = around_gene("chr19", start, end, chr19);
        let enhancer = (50_850_402, 50_851_090);
        assert!(f64::from(enhancer.1) < own.start, "outside before");

        // Alone: as before, to the base.
        assert_eq!(
            around_gene_and_regions("chr19", start, end, &[], 0, chr19),
            (own.clone(), 0)
        );
        // A region inside the gene's own window changes nothing.
        let inside = (50_856_000, 50_856_500);
        assert_eq!(
            around_gene_and_regions("chr19", start, end, &[inside], 1, chr19),
            (own.clone(), 0)
        );

        // With the enhancer: both whole, with a fifth of the span's room.
        let (w, more) = around_gene_and_regions("chr19", start, end, &[inside, enhancer], 2, chr19);
        assert_eq!(more, 0);
        assert!(w.start < f64::from(enhancer.0) && w.end() > f64::from(end));
        let span = f64::from(end - enhancer.0);
        assert!((w.width - span * 1.4).abs() < 1e-6, "{} {span}", w.width);
        assert!(w.width <= GENE_REGIONS_MOST);

        // Past the cap: the nearest only, the rest counted, those the
        // daemon didn't send too.
        let near = (50_870_000, 50_870_600);
        let far = (51_060_000, 51_060_400);
        let farther = (51_200_000, 51_200_400);
        let (w, more) = around_gene_and_regions(
            "chr19",
            start,
            end,
            &[enhancer, near, far, farther],
            6,
            chr19,
        );
        assert_eq!(more, 4);
        assert!(w.width <= GENE_REGIONS_MOST + 0.5);
        assert!(w.start < f64::from(enhancer.0) && w.end() > f64::from(near.1));
        assert!(w.end() < f64::from(far.0));
        // Nearest first: 35 kb after it, then 37 kb before it, which would
        // pass the cap, so 38 kb after it is left out too though it would
        // fit: the nearest only.
        let after = (50_895_767, 50_896_267);
        let before = (50_817_414, 50_817_914);
        let after_farther = (50_898_767, 50_899_267);
        let (w, more) = around_gene_and_regions(
            "chr19",
            start,
            end,
            &[after, before, after_farther],
            3,
            chr19,
        );
        assert_eq!(more, 2);
        assert_eq!(w, around_gene("chr19", start, after.1, chr19));

        // A gene longer than the cap (AR, about 186 kb) is still whole.
        let (ar_start, ar_end) = (67_544_020, 67_730_619);
        let chrx = 156_040_895.0;
        let ar = around_gene("chrX", ar_start, ar_end, chrx);
        assert!(ar.width > GENE_REGIONS_MOST);
        let beside = (67_740_000, 67_740_500);
        let (w, more) = around_gene_and_regions("chrX", ar_start, ar_end, &[beside], 1, chrx);
        assert_eq!(more, 0);
        assert!(w.start <= f64::from(ar_start) && w.end() >= f64::from(beside.1));
    }

    #[test]
    fn going_to_a_place_starts_where_it_was_and_ends_where_asked() {
        let from = Window {
            chromosome: "chr19".into(),
            start: 1_000.0,
            width: 10_000.0,
        };
        let to = Window {
            chromosome: "chr19".into(),
            start: 50_000.0,
            width: 40_000.0,
        };
        assert_eq!(between(&from, &to, 0.0), from);
        assert_eq!(between(&from, &to, 1.0), to);
        let half = between(&from, &to, 0.5);
        assert!(half.width > from.width && half.width < to.width);
    }

    #[test]
    fn the_scale_rounds_up_to_a_plain_number() {
        assert_eq!(scale_top(9.2), 10.0);
        assert_eq!(scale_top(10.0), 10.0);
        assert_eq!(scale_top(11.0), 15.0);
        assert_eq!(scale_top(0.37), 0.4);
        assert_eq!(scale_top(0.0), 1.0);
        assert_eq!(scale_top(f64::NAN), 1.0);
    }

    #[test]
    fn changes_are_said_as_the_drawing_says_them() {
        assert_eq!(fold_said(3.5), "11.3-fold");
        assert_eq!(fold_said(-2.76), "6.8-fold");
        assert_eq!(fold_said(8.0), "256-fold");
        assert_eq!(padj_said(3e-212), "3 × 10⁻²¹²");
        assert_eq!(padj_said(1.2e-5), "1 × 10⁻⁵");
        assert_eq!(padj_said(0.0123), "0.012");
        assert_eq!(padj_said(0.04), "0.04");
        assert_eq!(padj_said(0.0), "< 1 × 10⁻³⁰⁰");
        let w = around_region("chr21", 41_544_300, 41_545_030, 46_709_983.0);
        assert_eq!(w.width, 14_600.0);
        assert_eq!(w.start + w.width / 2.0, 41_544_665.0);
    }

    #[test]
    fn ruler_marks_are_round_and_apart() {
        // 44 kb in 1,360 points: a mark every 5,000 bases, as drawn.
        assert_eq!(ruler_step(44_000.0 / 1_360.0, 110.0), 5_000.0);
        let marks = ruler_marks(50_840_000.0, 50_884_000.0, 5_000.0);
        assert_eq!(marks.first(), Some(&50_840_000.0));
        assert_eq!(marks.len(), 9);
    }

    proptest! {
        /// A place said by Sandhill reads back as itself (the project's
        /// rule for parsers).
        #[test]
        fn a_said_place_parses_to_itself(
            which in 0usize..5,
            start in 0u32..250_000_000,
            width in 1u32..10_000_000,
        ) {
            let n = names();
            let end = start.saturating_add(width);
            let said = place_said(&n[which], start, end);
            prop_assert_eq!(
                parse_place(&said, &n),
                Some(Typed::Stretch { chromosome: n[which].clone(), start, end })
            );
        }

        /// Going to a changed region shows all of it, in the middle
        /// unless a chromosome's end is near, with at least the least
        /// room, inside the chromosome.
        #[test]
        fn a_changed_region_is_shown_whole_with_room(
            length in 20_000u32..250_000_000,
            start_share in 0.0f64..1.0,
            width in 1u32..20_000,
        ) {
            let length_f = f64::from(length);
            let width = width.min(length - 1);
            let start = (start_share * f64::from(length - width)) as u32;
            let end = start + width;
            let w = around_region("chr1", start, end, length_f);
            prop_assert!(w.start >= 0.0 && w.end() <= length_f + 1e-6);
            prop_assert!(w.start <= f64::from(start) + 1e-6 && w.end() >= f64::from(end) - 1e-6);
            prop_assert!(w.width >= LEAST_GENE_VIEW.min(length_f) - 1e-6);
            let wanted = (f64::from(width) * REGION_ROOM).max(LEAST_GENE_VIEW);
            let middle = f64::from(start) + f64::from(width) / 2.0;
            if middle - wanted / 2.0 >= 0.0 && middle + wanted / 2.0 <= length_f {
                prop_assert!((w.start + w.width / 2.0 - middle).abs() < 1e-6);
            }
        }

        /// Zooming about a point keeps that point where it was, as long
        /// as no limit is met; the window always stays inside the
        /// chromosome and between the limits.
        #[test]
        fn zooming_keeps_the_pointed_base_under_the_pointer(
            length in 1_000u32..250_000_000,
            start_share in 0.0f64..1.0,
            width_share in 0.0f64..1.0,
            fraction in 0.0f64..1.0,
            factor in 0.1f64..10.0,
        ) {
            let length = f64::from(length);
            let width = LEAST_BASES + width_share * (length - LEAST_BASES);
            let w = Window { chromosome: "chr1".into(), start: start_share * (length - width), width };
            let z = w.zoomed(factor, fraction, length);
            prop_assert!(z.start >= 0.0 && z.end() <= length + 1e-6);
            prop_assert!(z.width >= LEAST_BASES - 1e-9 && z.width <= length + 1e-9);
            let wanted = width * factor;
            let anchor = w.start + fraction * w.width;
            let free = wanted >= LEAST_BASES && wanted <= length
                && anchor - fraction * wanted >= 0.0
                && anchor + (1.0 - fraction) * wanted <= length;
            if free {
                prop_assert!((z.start + fraction * z.width - anchor).abs() < 1e-6 * length.max(1.0));
            }
        }

        /// Dragging moves the window by exactly the bases asked, unless a
        /// chromosome's end stops it there.
        #[test]
        fn dragging_moves_by_the_bases_or_stops_at_an_end(
            length in 1_000u32..250_000_000,
            start_share in 0.0f64..1.0,
            width_share in 0.0f64..1.0,
            by in -1e8f64..1e8,
        ) {
            let length = f64::from(length);
            let width = LEAST_BASES + width_share * (length - LEAST_BASES);
            let w = Window { chromosome: "chr1".into(), start: start_share * (length - width), width };
            let m = w.moved(by, length);
            prop_assert_eq!(m.width, w.width);
            let wanted = w.start + by;
            if wanted >= 0.0 && wanted + width <= length {
                prop_assert!((m.start - wanted).abs() < 1e-6);
            } else {
                prop_assert!(m.start == 0.0 || (m.end() - length).abs() < 1e-6);
            }
        }

        /// The pieces cover the window and its margins with no gap, each
        /// starting where the one before ends, and a piece's columns are
        /// whole bases of its detail (fewer only at the chromosome's end).
        #[test]
        fn pieces_cover_the_view_without_gaps(
            length in 100u32..250_000_000,
            start_share in 0.0f64..1.0,
            width in 40.0f64..5_000_000.0,
            points in 200.0f64..3_000.0,
        ) {
            let length_f = f64::from(length);
            let width = width.min(length_f);
            let start = start_share * (length_f - width);
            let d = detail(width / points);
            prop_assert!(f64::from(d) <= (width / points).max(1.0));
            let list = pieces(start, start + width, width, d, length);
            prop_assert!(!list.is_empty());
            let first = list[0].span(length).unwrap();
            let last = list[list.len() - 1].span(length).unwrap();
            prop_assert!(f64::from(first.0) <= (start - width).max(0.0));
            prop_assert!(f64::from(last.1) >= (start + 2.0 * width).min(length_f));
            for pair in list.windows(2) {
                prop_assert_eq!(pair[0].span(length).unwrap().1, pair[1].span(length).unwrap().0);
            }
            for piece in &list {
                let (s, e, columns) = piece.span(length).unwrap();
                prop_assert!(columns <= PIECE_COLUMNS);
                if u64::from(e - s) == u64::from(d) * u64::from(PIECE_COLUMNS) {
                    for i in 0..=columns {
                        prop_assert_eq!(column_edge(s, e, columns, i), s + i * d);
                    }
                }
            }
        }
    }
}
