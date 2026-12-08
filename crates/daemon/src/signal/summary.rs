//! A window's columns and each column's mean and highest value, by the
//! rules of UCSC's `bbiRead.c` (`bbiSummaryArrayExtended`, `bbiBestZoom`,
//! `bbiSummaryArrayFromZoom`, `bbiSummaryArrayFromFull`), which
//! rtracklayer's `summary()` runs, so the Signal tab and a figure drawn
//! by R agree (`docs/design/done/genome-browser-plan.md`, section 3):
//!
//! - column `i` of `n` covers `start + i * width / n` up to the next one,
//!   in whole bases;
//! - the summary level read is the coarsest one no coarser than half a
//!   column, so a record split between two columns moves little; below
//!   two bases a record, the base-by-base data;
//! - a column's mean is over the bases with data in it, not its width
//!   (nf-core's tracks leave out the bases no read covers), and a record
//!   that only partly overlaps a column counts in proportion to the
//!   overlap.

/// The columns of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Columns {
    pub start: u32,
    pub end: u32,
    pub count: u32,
}

impl Columns {
    /// `wanted` columns over `start..end`, at most one a base; none for an
    /// empty window or no columns.
    pub fn new(start: u32, end: u32, wanted: u32) -> Option<Self> {
        (start < end && wanted > 0).then(|| Self {
            start,
            end,
            count: wanted.min(end - start),
        })
    }

    pub fn width(&self) -> u32 {
        self.end - self.start
    }

    /// Where column `i` starts; `edge(count)` is the window's end.
    pub fn edge(&self, i: u32) -> u32 {
        let offset = u64::from(self.width()) * u64::from(i) / u64::from(self.count);
        // Never past the end: `i <= count` keeps `offset <= width`.
        self.start + offset as u32
    }
}

/// The summary level to read, in bases a record, from the file's
/// `levels`: the coarsest no coarser than half a column; none for the
/// base-by-base data.
pub fn level(levels: impl IntoIterator<Item = u32>, columns: &Columns) -> Option<u32> {
    let wanted = columns.width() / columns.count / 2;
    if wanted <= 1 {
        return None;
    }
    levels.into_iter().filter(|&level| level <= wanted).max()
}

/// A stretch of a track: a summary record, or one value of the
/// base-by-base data (covering every base, its sum the value times its
/// length).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Record {
    pub start: u32,
    pub end: u32,
    /// Bases with data in the stretch.
    pub covered: f64,
    pub sum: f64,
    pub max: f64,
}

impl Record {
    pub fn value(start: u32, end: u32, value: f32) -> Self {
        let value = f64::from(value);
        Self {
            start,
            end,
            covered: f64::from(end - start),
            sum: value * f64::from(end - start),
            max: value,
        }
    }
}

/// Each column's mean and highest value from the records of the window;
/// NaN for both where a column has no data.
pub fn summarise(columns: &Columns, mut records: Vec<Record>) -> (Vec<f32>, Vec<f32>) {
    records.retain(|record| record.start < record.end);
    records.sort_by_key(|record| record.start);
    let count = columns.count as usize;
    let mut means = Vec::with_capacity(count);
    let mut maxes = Vec::with_capacity(count);
    let mut first = 0;
    for i in 0..columns.count {
        let (from, to) = (columns.edge(i), columns.edge(i + 1));
        while records.get(first).is_some_and(|record| record.end <= from) {
            first += 1;
        }
        let mut covered = 0.0;
        let mut sum = 0.0;
        let mut max = f64::NEG_INFINITY;
        let mut any = false;
        for record in records[first..]
            .iter()
            .take_while(|record| record.start < to)
        {
            let overlap = record.end.min(to).saturating_sub(record.start.max(from));
            if overlap == 0 {
                continue;
            }
            let share = f64::from(overlap) / f64::from(record.end - record.start);
            covered += record.covered * share;
            sum += record.sum * share;
            max = max.max(record.max);
            any = true;
        }
        if any && covered > 0.0 {
            means.push((sum / covered) as f32);
            maxes.push(max as f32);
        } else {
            means.push(f32::NAN);
            maxes.push(f32::NAN);
        }
    }
    (means, maxes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_record_split_between_columns_counts_in_proportion() {
        let columns = Columns::new(0, 20, 2).unwrap();
        // 10 bases at 1 in the first column; a record from 5 to 15 with 4
        // of its 10 bases covered, summing 20: half of it in each column.
        let (means, maxes) = summarise(
            &columns,
            vec![
                Record::value(0, 5, 1.0),
                Record {
                    start: 5,
                    end: 15,
                    covered: 4.0,
                    sum: 20.0,
                    max: 9.0,
                },
            ],
        );
        assert_eq!(means, vec![(5.0 + 10.0) / (5.0 + 2.0), 10.0 / 2.0]);
        assert_eq!(maxes, vec![9.0, 9.0]);
    }

    #[test]
    fn columns_without_data_are_nan_and_gaps_do_not_lower_the_mean() {
        let columns = Columns::new(100, 400, 3).unwrap();
        let (means, maxes) = summarise(&columns, vec![Record::value(110, 120, 4.0)]);
        assert_eq!(means[0], 4.0);
        assert_eq!(maxes[0], 4.0);
        assert!(means[1].is_nan() && maxes[1].is_nan());
        assert!(means[2].is_nan() && maxes[2].is_nan());
    }

    #[test]
    fn levels_are_picked_as_ucsc_picks_them() {
        let levels = [40, 160, 640, 2560];
        // 1,360 columns over 2,000 bases: under two bases a column.
        assert_eq!(level(levels, &Columns::new(0, 2_000, 1_360).unwrap()), None);
        // 100 bases a column: no level as fine as 50.
        assert_eq!(
            level(levels, &Columns::new(0, 136_000, 1_360).unwrap()),
            Some(40)
        );
        assert_eq!(
            level(levels, &Columns::new(0, 1_360_000, 1_360).unwrap()),
            Some(160)
        );
        assert_eq!(level([], &Columns::new(0, 1_360_000, 1_360).unwrap()), None);
        assert_eq!(
            level([900], &Columns::new(0, 1_360_000, 1_360).unwrap()),
            None
        );
    }

    fn values() -> impl Strategy<Value = Vec<(u32, u32, f32)>> {
        // Stretches separated by gaps, as a bedGraph has them.
        proptest::collection::vec((0u32..50, 1u32..60, -5.0f32..100.0), 0..40).prop_map(|steps| {
            let mut at = 0;
            steps
                .into_iter()
                .map(|(gap, length, value)| {
                    let start = at + gap;
                    at = start + length;
                    (start, at, value)
                })
                .collect()
        })
    }

    proptest! {
        /// The columns cover the window with no gap or overlap, each at
        /// least a base wide.
        #[test]
        fn columns_cover_the_window(start in 0u32..u32::MAX, width in 1u32..u32::MAX, wanted in 1u32..20_000) {
            let end = start.saturating_add(width);
            prop_assume!(start < end);
            let columns = Columns::new(start, end, wanted).unwrap();
            prop_assert_eq!(columns.count, wanted.min(end - start));
            prop_assert_eq!(columns.edge(0), start);
            prop_assert_eq!(columns.edge(columns.count), end);
            // Every edge, for small counts; a sample of them otherwise.
            let step = (columns.count / 512).max(1);
            let mut i = 0;
            while i < columns.count {
                let next = (i + step).min(columns.count);
                prop_assert!(columns.edge(next) > columns.edge(i));
                prop_assert!(columns.edge(i + 1) > columns.edge(i));
                i = next;
            }
        }

        /// Base by base, a column's mean lies between the lowest and
        /// highest value in it, its highest is the highest value in it,
        /// and a column with no value has neither.
        #[test]
        fn a_mean_lies_within_its_column(stretches in values(), start in 0u32..200, width in 1u32..2_000, wanted in 1u32..300) {
            let columns = Columns::new(start, start + width, wanted).unwrap();
            let records = stretches.iter().map(|&(s, e, v)| Record::value(s, e, v)).collect();
            let (means, maxes) = summarise(&columns, records);
            prop_assert_eq!(means.len(), columns.count as usize);
            for i in 0..columns.count {
                let (from, to) = (columns.edge(i), columns.edge(i + 1));
                let inside: Vec<f32> = stretches
                    .iter()
                    .filter(|&&(s, e, _)| s < to && e > from)
                    .map(|&(_, _, v)| v)
                    .collect();
                let (mean, max) = (means[i as usize], maxes[i as usize]);
                if inside.is_empty() {
                    prop_assert!(mean.is_nan() && max.is_nan());
                    continue;
                }
                let low = inside.iter().copied().fold(f32::INFINITY, f32::min);
                let high = inside.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let slack = 1e-4 * high.abs().max(low.abs()).max(1.0);
                prop_assert!(mean >= low - slack && mean <= high + slack, "{mean} not in {low}..{high}");
                prop_assert_eq!(max, high);
            }
        }

        /// From summary records, a column's mean lies between the lowest
        /// and highest value of the records it overlaps.
        #[test]
        fn a_summary_mean_lies_within_its_records(
            stretches in proptest::collection::vec((1u32..40, 1u32..40, 0.0f32..1.0, -5.0f32..50.0, 0.0f32..30.0), 0..40),
            width in 1u32..3_000,
            wanted in 1u32..200,
        ) {
            let mut at = 0;
            let records: Vec<Record> = stretches
                .iter()
                .map(|&(gap, length, share, low, spread)| {
                    let start = at + gap;
                    at = start + length;
                    let covered = (f64::from(length) * f64::from(share)).ceil().max(1.0);
                    let high = f64::from(low + spread);
                    let mean = (f64::from(low) + high) / 2.0;
                    Record { start, end: at, covered, sum: mean * covered, max: high }
                })
                .collect();
            let lows: Vec<f64> = stretches.iter().map(|s| f64::from(s.3)).collect();
            let columns = Columns::new(0, width, wanted).unwrap();
            let (means, maxes) = summarise(&columns, records.clone());
            for i in 0..columns.count {
                let (from, to) = (columns.edge(i), columns.edge(i + 1));
                let inside: Vec<usize> = (0..records.len())
                    .filter(|&k| records[k].start < to && records[k].end > from)
                    .collect();
                let (mean, max) = (f64::from(means[i as usize]), f64::from(maxes[i as usize]));
                if inside.is_empty() {
                    prop_assert!(mean.is_nan() && max.is_nan());
                    continue;
                }
                let low = inside.iter().map(|&k| lows[k]).fold(f64::INFINITY, f64::min);
                let high = inside.iter().map(|&k| records[k].max).fold(f64::NEG_INFINITY, f64::max);
                let slack = 1e-4 * high.abs().max(low.abs()).max(1.0);
                prop_assert!(mean >= low - slack && mean <= high + slack, "{mean} not in {low}..{high}");
                prop_assert!((max - high).abs() <= slack);
            }
        }

        /// The level picked is no coarser than half a column, and no level
        /// of the file lies between it and half a column.
        #[test]
        fn the_level_is_the_coarsest_fine_enough(
            levels in proptest::collection::vec(2u32..5_000_000, 0..10),
            width in 1u32..300_000_000,
            wanted in 1u32..8_192,
        ) {
            let columns = Columns::new(0, width, wanted).unwrap();
            let half = width / columns.count / 2;
            match level(levels.iter().copied(), &columns) {
                None => prop_assert!(half <= 1 || levels.iter().all(|&l| l > half)),
                Some(picked) => {
                    prop_assert!(half > 1 && picked <= half && levels.contains(&picked));
                    prop_assert!(levels.iter().all(|&l| l <= picked || l > half));
                }
            }
        }
    }
}
