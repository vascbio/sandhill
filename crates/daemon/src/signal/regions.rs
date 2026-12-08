//! The Signal tab's region rows: a BED file (the consensus open regions)
//! read once into memory, sorted, and answered window by window, with
//! neighbours closer than a column joined so a far view stays small
//! (`docs/design/done/genome-browser-plan.md`, section 3).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use sandhill_proto::{SIGNAL_MAX_REGIONS, SignalRegions};

/// A BED file's regions by chromosome, sorted by start, with each
/// chromosome's longest region.
#[derive(Debug, Default)]
pub struct Bed {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
    chromosomes: HashMap<String, (Vec<(u32, u32)>, u32)>,
}

impl Bed {
    /// Reads a BED file's text: chromosome, start and end, tab-separated,
    /// 0-based with the end excluded; `#`, `track` and `browser` lines and
    /// blank lines are skipped, as are regions with no width.
    pub fn parse(text: &str) -> Result<Bed> {
        let mut chromosomes: HashMap<String, (Vec<(u32, u32)>, u32)> = HashMap::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with("track")
                || line.starts_with("browser")
            {
                continue;
            }
            let mut fields = line.split('\t');
            let (Some(chromosome), Some(start), Some(end)) =
                (fields.next(), fields.next(), fields.next())
            else {
                bail!(
                    "Line {} of the regions file has no start and end.",
                    number + 1
                );
            };
            let start: u32 = start
                .parse()
                .with_context(|| format!("Line {} of the regions file", number + 1))?;
            let end: u32 = end
                .parse()
                .with_context(|| format!("Line {} of the regions file", number + 1))?;
            if end <= start {
                continue;
            }
            let entry = chromosomes.entry(chromosome.to_owned()).or_default();
            entry.0.push((start, end));
            entry.1 = entry.1.max(end - start);
        }
        for (regions, _) in chromosomes.values_mut() {
            regions.sort_unstable();
        }
        Ok(Bed {
            chromosomes,
            ..Bed::default()
        })
    }

    /// The regions overlapping `start..end` of `chromosome`, neighbours
    /// closer than `(end - start) / columns` bases joined into one, at most
    /// `limit` after joining; and how many regions overlap.
    pub fn window(
        &self,
        chromosome: &str,
        start: u32,
        end: u32,
        columns: u32,
        limit: usize,
    ) -> SignalRegions {
        let Some((regions, longest)) = self.chromosomes.get(chromosome) else {
            return SignalRegions::default();
        };
        let gap = (end.saturating_sub(start)) / columns.max(1);
        let earliest = start.saturating_sub(*longest);
        let first = regions.partition_point(|(s, _)| *s < earliest);
        let mut joined: Vec<(u32, u32)> = Vec::new();
        let mut total = 0u32;
        for &(s, e) in &regions[first..] {
            if s >= end {
                break;
            }
            if e <= start {
                continue;
            }
            total += 1;
            match joined.last_mut() {
                Some(last) if s <= last.1.saturating_add(gap) => last.1 = last.1.max(e),
                _ => {
                    if joined.len() == limit {
                        continue;
                    }
                    joined.push((s, e));
                }
            }
        }
        SignalRegions {
            regions: joined,
            total,
        }
    }
}

static READ: Mutex<Vec<Arc<Bed>>> = Mutex::new(Vec::new());
const KEPT_READ: usize = 4;

/// Answers [`sandhill_proto::Call::SignalRegions`]: the file is read once
/// and kept while it stays as it was.
pub fn window(
    path: &Path,
    chromosome: &str,
    start: u32,
    end: u32,
    columns: u32,
) -> Result<SignalRegions> {
    let meta = fs::metadata(path)
        .with_context(|| format!("The regions file {} isn't there.", path.display()))?;
    let (size, modified) = (meta.len(), meta.modified().ok());
    let found = {
        let read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        read.iter()
            .find(|bed| bed.path == path && bed.size == size && bed.modified == modified)
            .cloned()
    };
    let bed = match found {
        Some(bed) => bed,
        None => {
            let text = fs::read_to_string(path)
                .with_context(|| format!("Could not read {}.", path.display()))?;
            let mut bed = Bed::parse(&text)?;
            bed.path = path.to_owned();
            bed.size = size;
            bed.modified = modified;
            let bed = Arc::new(bed);
            let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            read.retain(|kept| kept.path != path);
            read.push(bed.clone());
            if read.len() > KEPT_READ {
                read.remove(0);
            }
            bed
        }
    };
    Ok(bed.window(chromosome, start, end, columns, SIGNAL_MAX_REGIONS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn nf_cores_consensus_lines_read() {
        let bed = Bed::parse(
            "GL000008.2\t296\t1070\tGL000008.2:297-1070\t0\t.\t635\t636\n\
             chr19\t50850402\t50851090\tchr19:50850403-50851090\t0\t.\t1\t2\n\
             track name=x\n\n",
        )
        .unwrap();
        let answer = bed.window("chr19", 50_840_000, 50_884_000, 1000, 10);
        assert_eq!(answer.regions, [(50_850_402, 50_851_090)]);
        assert_eq!(answer.total, 1);
        assert!(Bed::parse("chr1\tx\t5\n").is_err());
    }

    proptest! {
        /// Whatever the regions and the window: every region that
        /// overlaps is inside one answered region, every answered region
        /// begins and ends where an overlapping region does, answered
        /// regions are in order and further apart than a column, and the
        /// count is the number of overlapping regions.
        #[test]
        fn the_answer_covers_exactly_the_overlapping_regions(
            spans in proptest::collection::vec((0u32..20_000, 0u32..2_000), 0..80),
            start in 0u32..20_000,
            width in 1u32..10_000,
            columns in 1u32..400,
        ) {
            let text: String = spans
                .iter()
                .map(|(s, w)| format!("chr1\t{s}\t{}\tx\n", s + w))
                .collect();
            let bed = Bed::parse(&text).unwrap();
            let end = start + width;
            let answer = bed.window("chr1", start, end, columns, usize::MAX);
            let over: Vec<(u32, u32)> = spans
                .iter()
                .map(|(s, w)| (*s, s + w))
                .filter(|(s, e)| e > s && *s < end && *e > start)
                .collect();
            prop_assert_eq!(answer.total as usize, over.len());
            for (s, e) in &over {
                prop_assert!(answer.regions.iter().any(|(a, b)| a <= s && e <= b));
            }
            for (a, b) in &answer.regions {
                prop_assert!(over.iter().any(|(s, _)| s == a));
                prop_assert!(over.iter().any(|(_, e)| e == b));
            }
            let gap = width / columns;
            for pair in answer.regions.windows(2) {
                prop_assert!(pair[1].0 > pair[0].1.saturating_add(gap));
            }
        }
    }
}
