//! The Signal tab's arithmetic, with no screen: the place in view, typing
//! a place, zooming about a point and dragging within a chromosome, the
//! pieces of signal kept on the Mac, the ruler's marks and the one scale
//! (`docs/design/genome-browser-plan.md`, sections 3 to 5).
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
    if !(bases_per_point.is_finite()) || bases_per_point <= 1.0 {
        return 1;
    }
    let power = bases_per_point.log2().floor().clamp(0.0, 30.0) as u32;
    1u32 << power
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
    if !(highest.is_finite()) || highest <= 0.0 {
        return 1.0;
    }
    let power = 10f64.powf(highest.log10().floor());
    for times in [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0] {
        // Twelve significant digits, so 4 × 0.1 is 0.4.
        let top: f64 = format!("{:.12e}", power * times)
            .parse()
            .unwrap_or(power * times);
        if top >= highest * (1.0 - 1e-9) {
            return top;
        }
    }
    power * 10.0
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
