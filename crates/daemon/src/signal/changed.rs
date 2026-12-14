//! The Signal tab's changed regions (phase 2 of
//! `docs/design/done/genome-browser-plan.md`, section 5): Find changed
//! regions' results table, read once into memory and kept while it stays
//! as it was, counted with the step's own cutoffs as `de_changes` in
//! `quick.R` counts them, and answered as pages of the list (biggest
//! change first, or most certain first; all, opened or closed) and as the
//! regions in a window for the Changed regions row.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    GuidedStatus, GuidedStepId, QuickRequest, SIGNAL_MAX_REGIONS, SIGNAL_MAX_ROWS, SignalChange,
    SignalChangeFilter, SignalChangeOrder, SignalChangedBar, SignalChangedPage,
    SignalChangedRegions,
};

use crate::csv_line;

/// Nearby genes' columns, carried into the results table.
const NEAREST_GENE: &str = "nearest_gene";
const PLACE: &str = "place";
const DISTANCE: &str = "distance_to_start";
/// The fold change and adjusted p columns of DESeq2, edgeR and limma,
/// tried when the step's record doesn't name them.
const FOLD_COLUMNS: [&str; 2] = ["log2FoldChange", "logFC"];
const PADJ_COLUMNS: [&str; 3] = ["padj", "FDR", "adj.P.Val"];

/// What the table is and how its rows are counted, from the analysis's
/// record.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub path: PathBuf,
    /// Relative to the project.
    pub file: String,
    pub table: String,
    pub higher: String,
    pub lower: String,
    pub columns: Columns,
    pub cutoffs: Cutoffs,
    /// ChIP-seq's peaks, gained and lost.
    pub chip: bool,
}

/// The table's columns the list reads.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Columns {
    pub id: String,
    pub fold: Option<String>,
    pub padj: Option<String>,
    pub gene: String,
}

/// Changed: adjusted p below `padj` and a log2 fold change further from
/// zero than `lfc` (0 for an omnibus test, whose fold change is only
/// shown).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cutoffs {
    pub padj: f64,
    pub lfc: f64,
}

impl Cutoffs {
    /// Whether a row is changed, and which way: `Some(true)` opened.
    pub fn direction(&self, fold: f64, padj: f64) -> Option<bool> {
        if !fold.is_finite() || !padj.is_finite() || padj >= self.padj {
            return None;
        }
        if fold > self.lfc {
            Some(true)
        } else if fold < -self.lfc {
            Some(false)
        } else {
            None
        }
    }
}

/// The changed regions of one table, with their orders.
#[derive(Debug, Default)]
pub struct Changed {
    pub rows: Vec<SignalChange>,
    /// The rows' places in each order and filter.
    lists: HashMap<(SignalChangeFilter, SignalChangeOrder), Vec<u32>>,
    /// Each chromosome's rows by start, and its longest region.
    by_chromosome: HashMap<String, (Vec<u32>, u32)>,
    pub opened: u32,
    pub closed: u32,
    /// Rows with a fold change and an adjusted p.
    pub tested: u32,
}

impl Changed {
    /// Reads a results table's text: the changed rows, as `cutoffs`
    /// count them. A row whose region id isn't a place
    /// (`chr19:50850403-50851090`, 1-based) is counted but not listed.
    pub fn parse(text: &str, columns: &Columns, cutoffs: Cutoffs) -> Result<Changed> {
        let mut lines = text.lines();
        let header = csv_line::fields(lines.next().context("The results table is empty.")?);
        let at = |name: &str| header.iter().position(|column| column == name);
        let id = at(&columns.id)
            .with_context(|| format!("The results table has no {} column.", columns.id))?;
        let fold = columns
            .fold
            .as_deref()
            .and_then(at)
            .or_else(|| FOLD_COLUMNS.iter().find_map(|name| at(name)))
            .context("The results table has no fold change column.")?;
        let padj = columns
            .padj
            .as_deref()
            .and_then(at)
            .or_else(|| PADJ_COLUMNS.iter().find_map(|name| at(name)))
            .context("The results table has no adjusted p column.")?;
        let gene = at(&columns.gene).or_else(|| at(NEAREST_GENE));
        let place = at(PLACE);
        let distance = at(DISTANCE);
        let mut changed = Changed::default();
        for line in lines {
            let line = line.trim_end_matches('\r');
            if line.is_empty() {
                continue;
            }
            let fields = csv_line::fields(line);
            let number = |at: usize| {
                fields
                    .get(at)
                    .and_then(|text| text.trim().parse::<f64>().ok())
                    .unwrap_or(f64::NAN)
            };
            let (f, p) = (number(fold), number(padj));
            if f.is_finite() && p.is_finite() {
                changed.tested += 1;
            }
            let Some(opened) = cutoffs.direction(f, p) else {
                continue;
            };
            if opened {
                changed.opened += 1;
            } else {
                changed.closed += 1;
            }
            let text = |at: Option<usize>| {
                at.and_then(|at| fields.get(at))
                    .cloned()
                    .unwrap_or_default()
            };
            let region = text(Some(id));
            let Some((chromosome, start, end)) = region_place(&region) else {
                continue;
            };
            changed.rows.push(SignalChange {
                id: region,
                chromosome,
                start,
                end,
                fold: f,
                padj: p,
                gene: text(gene),
                place: text(place),
                distance: distance
                    .and_then(|at| fields.get(at))
                    .and_then(|text| text.trim().parse::<i64>().ok()),
            });
        }
        changed.sort();
        Ok(changed)
    }

    /// The orders, the filters and the places by chromosome.
    fn sort(&mut self) {
        let rows = &self.rows;
        let mut biggest: Vec<u32> = (0..rows.len() as u32).collect();
        biggest.sort_by(|&a, &b| {
            let (a, b) = (&rows[a as usize], &rows[b as usize]);
            b.fold
                .abs()
                .total_cmp(&a.fold.abs())
                .then(a.padj.total_cmp(&b.padj))
        });
        let mut certain: Vec<u32> = (0..rows.len() as u32).collect();
        certain.sort_by(|&a, &b| {
            let (a, b) = (&rows[a as usize], &rows[b as usize]);
            a.padj
                .total_cmp(&b.padj)
                .then(b.fold.abs().total_cmp(&a.fold.abs()))
        });
        for (order, list) in [
            (SignalChangeOrder::Biggest, biggest),
            (SignalChangeOrder::Certain, certain),
        ] {
            for filter in [
                SignalChangeFilter::All,
                SignalChangeFilter::Opened,
                SignalChangeFilter::Closed,
            ] {
                let kept = list
                    .iter()
                    .copied()
                    .filter(|&at| keeps(filter, &rows[at as usize]))
                    .collect();
                self.lists.insert((filter, order), kept);
            }
        }
        for (at, row) in rows.iter().enumerate() {
            let entry = self
                .by_chromosome
                .entry(row.chromosome.clone())
                .or_default();
            entry.0.push(at as u32);
            entry.1 = entry.1.max(row.end - row.start);
        }
        for (list, _) in self.by_chromosome.values_mut() {
            list.sort_by_key(|&at| (rows[at as usize].start, rows[at as usize].end));
        }
    }

    /// The rows in `filter`, in `order`.
    pub fn list(&self, filter: SignalChangeFilter, order: SignalChangeOrder) -> &[u32] {
        self.lists
            .get(&(filter, order))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// `limit` rows from `offset` of the list, and where `find` is in it.
    pub fn page(
        &self,
        filter: SignalChangeFilter,
        order: SignalChangeOrder,
        offset: u32,
        limit: u32,
        find: Option<&str>,
    ) -> SignalChangedPage {
        let list = self.list(filter, order);
        let limit = limit.min(SIGNAL_MAX_ROWS) as usize;
        let from = (offset as usize).min(list.len());
        let to = from.saturating_add(limit).min(list.len());
        SignalChangedPage {
            ran: true,
            opened: self.opened,
            closed: self.closed,
            total: list.len() as u32,
            offset: from as u32,
            rows: list[from..to]
                .iter()
                .map(|&at| self.rows[at as usize].clone())
                .collect(),
            found: find.and_then(|id| {
                list.iter()
                    .position(|&at| self.rows[at as usize].id == id)
                    .map(|at| at as u32)
            }),
            ..SignalChangedPage::default()
        }
    }

    /// The changed regions overlapping `start..end` of `chromosome`,
    /// neighbours of the same direction closer than `(end - start) /
    /// columns` bases joined, at most `limit` after joining.
    pub fn window(
        &self,
        chromosome: &str,
        start: u32,
        end: u32,
        columns: u32,
        limit: usize,
    ) -> SignalChangedRegions {
        let mut answer = SignalChangedRegions {
            ran: true,
            ..SignalChangedRegions::default()
        };
        let Some((list, longest)) = self.by_chromosome.get(chromosome) else {
            return answer;
        };
        let gap = end.saturating_sub(start) / columns.max(1);
        let earliest = start.saturating_sub(*longest);
        let first = list.partition_point(|&at| self.rows[at as usize].start < earliest);
        for &at in &list[first..] {
            let row = &self.rows[at as usize];
            if row.start >= end {
                break;
            }
            if row.end <= start {
                continue;
            }
            answer.total += 1;
            let opened = row.fold > 0.0;
            // Joined with the last bar of the same direction when close.
            let count = answer.regions.len();
            let near = answer
                .regions
                .iter_mut()
                .rev()
                .take(2)
                .find(|bar| bar.opened == opened && row.start <= bar.end.saturating_add(gap));
            if let Some(bar) = near {
                bar.end = bar.end.max(row.end);
            } else if count < limit {
                answer.regions.push(SignalChangedBar {
                    start: row.start,
                    end: row.end,
                    opened,
                });
            }
        }
        answer
    }
}

impl Changed {
    /// The changed regions that belong to the gene `name` at `start..end`
    /// of `chromosome` (Juanjose, 2026-12-14): those whose nearest gene it
    /// is, and those within `reach` bases of either end of it, the nearest
    /// first (by the bases between the region and the gene, 0 inside it),
    /// at most `limit`; with how many there are.
    pub fn near_gene(
        &self,
        name: &str,
        chromosome: &str,
        start: u32,
        end: u32,
        reach: u32,
        limit: usize,
    ) -> (Vec<SignalChange>, u32) {
        let Some((list, _)) = self.by_chromosome.get(chromosome) else {
            return (Vec::new(), 0);
        };
        let (from, to) = (start.saturating_sub(reach), end.saturating_add(reach));
        let name = name.trim();
        let mut near: Vec<(u32, u32)> = list
            .iter()
            .filter(|&&at| {
                let row = &self.rows[at as usize];
                (!name.is_empty() && row.gene.trim().eq_ignore_ascii_case(name))
                    || (row.end > from && row.start < to)
            })
            .map(|&at| {
                let row = &self.rows[at as usize];
                // The bases between the region and the gene, 0 across it.
                let apart = if row.end <= start {
                    start - row.end
                } else {
                    row.start.saturating_sub(end)
                };
                (apart, at)
            })
            .collect();
        near.sort_by_key(|&(apart, at)| (apart, self.rows[at as usize].start));
        let total = near.len() as u32;
        let rows = near
            .into_iter()
            .take(limit)
            .map(|(_, at)| self.rows[at as usize].clone())
            .collect();
        (rows, total)
    }
}

fn keeps(filter: SignalChangeFilter, row: &SignalChange) -> bool {
    match filter {
        SignalChangeFilter::All => true,
        SignalChangeFilter::Opened => row.fold > 0.0,
        SignalChangeFilter::Closed => row.fold < 0.0,
    }
}

/// `chr19:50850403-50851090` (1-based, the end included) as the 0-based
/// place `("chr19", 50850402, 50851090)`.
pub fn region_place(id: &str) -> Option<(String, u32, u32)> {
    let (chromosome, span) = id.trim().rsplit_once(':')?;
    let (start, end) = span.split_once('-')?;
    let number = |text: &str| -> Option<u32> {
        let text: String = text.chars().filter(|c| *c != ',').collect();
        text.trim().parse().ok()
    };
    let (start, end) = (number(start)?, number(end)?);
    (!chromosome.is_empty() && start >= 1 && end >= start)
        .then(|| (chromosome.to_owned(), start - 1, end))
}

/// The table of the ATAC-seq analysis in `project`, from its record:
/// Find changed regions' first comparison. None until the step has run.
pub fn source(project: &Path) -> Result<Option<Source>> {
    let analysis = crate::quick::guided::read(project)?;
    // ChIP-seq's Find changed regions comes later: none yet, no refusal.
    ensure!(
        analysis.kind.peaks(),
        "The Signal belongs to a Bulk ATAC-seq or ChIP-seq analysis."
    );
    let Some(step) = analysis
        .steps
        .iter()
        .find(|step| step.id == GuidedStepId::Changed)
        .filter(|step| step.status != GuidedStatus::NotRun)
    else {
        return Ok(None);
    };
    let Some(settings) = step.requests.iter().find_map(|request| match request {
        QuickRequest::Differential { settings, .. } => Some(settings),
        _ => None,
    }) else {
        return Ok(None);
    };
    let Some(output) = settings.outputs.first() else {
        return Ok(None);
    };
    let file = step
        .outputs
        .iter()
        .find(|file| {
            let path = Path::new(file.as_str());
            path.file_stem()
                .is_some_and(|stem| stem == output.name.as_str())
                && path.extension().is_some_and(|ext| ext == "csv")
        })
        .cloned()
        .unwrap_or_else(|| format!("{}/{}.csv", settings.directory, output.name));
    // The figures' requests name the table's columns.
    let plotted = step.requests.iter().find_map(|request| match request {
        QuickRequest::Plot {
            table, settings, ..
        } if *table == output.name => Some(settings),
        _ => None,
    });
    let omnibus = settings.reduced.is_some() || plotted.is_some_and(|s| s.omnibus);
    Ok(Some(Source {
        chip: analysis.kind == sandhill_proto::GuidedKind::ChipCut,
        path: project.join(&file),
        file,
        table: output.name.clone(),
        higher: output.comparison.higher.clone(),
        lower: output.comparison.lower.clone(),
        columns: Columns {
            id: settings.gene.clone(),
            fold: plotted.and_then(|s| s.fc.clone()),
            padj: plotted.and_then(|s| s.padj.clone()),
            gene: settings
                .label
                .clone()
                .unwrap_or_else(|| NEAREST_GENE.into()),
        },
        cutoffs: Cutoffs {
            padj: settings.cutoffs.padj,
            lfc: if omnibus { 0.0 } else { settings.cutoffs.lfc },
        },
    }))
}

struct Kept {
    source: Source,
    size: u64,
    modified: Option<SystemTime>,
    changed: Arc<Changed>,
}

static READ: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
const KEPT_READ: usize = 4;

/// The changed regions of `source`'s table: read once and kept while the
/// file and the way it is counted stay as they were. With the file's size
/// and date in milliseconds.
pub fn changed_of(source: &Source) -> Result<(Arc<Changed>, u64, i64)> {
    let meta = fs::metadata(&source.path).with_context(|| {
        format!(
            "Find changed regions' table {} isn't there. Run the step again.",
            source.file
        )
    })?;
    let (size, modified) = (meta.len(), meta.modified().ok());
    let mtime_ms = modified
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as i64);
    {
        let read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(kept) = read
            .iter()
            .find(|kept| kept.source == *source && kept.size == size && kept.modified == modified)
        {
            return Ok((kept.changed.clone(), size, mtime_ms));
        }
    }
    let text = fs::read_to_string(&source.path)
        .with_context(|| format!("Could not read {}.", source.file))?;
    let changed = Arc::new(Changed::parse(&text, &source.columns, source.cutoffs)?);
    let mut read = READ.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    read.retain(|kept| kept.source.path != source.path);
    read.push(Kept {
        source: source.clone(),
        size,
        modified,
        changed: changed.clone(),
    });
    if read.len() > KEPT_READ {
        read.remove(0);
    }
    Ok((changed, size, mtime_ms))
}

/// Answers [`sandhill_proto::Call::SignalChanged`].
pub fn page(
    project: &Path,
    filter: SignalChangeFilter,
    order: SignalChangeOrder,
    offset: u32,
    limit: u32,
    find: Option<&str>,
) -> Result<SignalChangedPage> {
    let Some(source) = source(project)? else {
        return Ok(SignalChangedPage::default());
    };
    let (changed, size, mtime_ms) = changed_of(&source)?;
    Ok(SignalChangedPage {
        chip: source.chip,
        table: source.table,
        file: source.file,
        higher: source.higher,
        lower: source.lower,
        padj: source.cutoffs.padj,
        lfc: source.cutoffs.lfc,
        size,
        mtime_ms,
        ..changed.page(filter, order, offset, limit, find)
    })
}

/// Answers [`sandhill_proto::Call::SignalChangedIn`].
pub fn in_window(
    project: &Path,
    chromosome: &str,
    start: u32,
    end: u32,
    columns: u32,
) -> Result<SignalChangedRegions> {
    let Some(source) = source(project)? else {
        return Ok(SignalChangedRegions::default());
    };
    let (changed, _, _) = changed_of(&source)?;
    Ok(changed.window(chromosome, start, end, columns, SIGNAL_MAX_REGIONS))
}

/// Answers [`sandhill_proto::Call::SignalChangedNear`]: the changed
/// regions that belong to a gene searched in the Signal, with Nearby
/// genes' promoter reach ([`sandhill_proto::ATAC_PROMOTER`], ChIPseeker's
/// `tssRegion`).
pub fn near_gene(
    project: &Path,
    gene: &str,
    chromosome: &str,
    start: u32,
    end: u32,
) -> Result<SignalChangedPage> {
    let Some(source) = source(project)? else {
        return Ok(SignalChangedPage::default());
    };
    let (changed, size, mtime_ms) = changed_of(&source)?;
    let (rows, total) = changed.near_gene(
        gene,
        chromosome,
        start,
        end,
        sandhill_proto::ATAC_PROMOTER,
        SIGNAL_MAX_ROWS as usize,
    );
    Ok(SignalChangedPage {
        ran: true,
        chip: source.chip,
        table: source.table,
        file: source.file,
        higher: source.higher,
        lower: source.lower,
        padj: source.cutoffs.padj,
        lfc: source.cutoffs.lfc,
        size,
        mtime_ms,
        opened: changed.opened,
        closed: changed.closed,
        total,
        rows,
        ..SignalChangedPage::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const CUTOFFS: Cutoffs = Cutoffs {
        padj: 0.05,
        lfc: 1.0,
    };

    fn table_columns() -> Columns {
        Columns {
            id: "region_id".into(),
            fold: Some("log2FoldChange".into()),
            padj: Some("padj".into()),
            gene: "nearest_gene".into(),
        }
    }

    const HEADER: &str = "\"region_id\",\"nearest_gene\",\"nearest_gene_id\",\"distance_to_start\",\"place\",\"baseMean\",\"log2FoldChange\",\"lfcSE\",\"stat\",\"pvalue\",\"padj\"";

    fn line(id: &str, gene: &str, distance: i64, place: &str, fold: f64, padj: &str) -> String {
        format!("\"{id}\",\"{gene}\",\"ENSG0\",{distance},\"{place}\",100,{fold},0.1,1,0.01,{padj}")
    }

    #[test]
    fn a_results_table_is_read_as_its_step_counts_it() {
        let text = [
            HEADER.to_string(),
            line(
                "chr19:50850403-50851090",
                "KLK3",
                -4194,
                "Between genes",
                3.27,
                "1e-187",
            ),
            line(
                "chr6:35601205-35601988",
                "FKBP5",
                28000,
                "Other intron",
                3.5,
                "3e-212",
            ),
            // Not far enough from zero, or not certain enough.
            line("chr1:1001-1500", "A", 0, "Promoter", 0.9, "1e-10"),
            line("chr1:2001-2500", "B", 0, "Promoter", -2.0, "0.05"),
            line(
                "chr4:68566311-68566902",
                "UGT2B17",
                0,
                "Promoter",
                -2.76,
                "8e-131",
            ),
            // Not tested: R writes NA.
            line("chr1:3001-3500", "C", 0, "Promoter", 2.0, "NA"),
            // An underflow to zero is the most certain.
            line("chr2:101-300", "D", 10, "First exon", 1.5, "0"),
        ]
        .join("\n");
        let changed = Changed::parse(&text, &table_columns(), CUTOFFS).unwrap();
        assert_eq!((changed.opened, changed.closed, changed.tested), (3, 1, 6));
        let ids = |list: &[u32]| -> Vec<String> {
            list.iter()
                .map(|&at| changed.rows[at as usize].gene.clone())
                .collect()
        };
        assert_eq!(
            ids(changed.list(SignalChangeFilter::All, SignalChangeOrder::Biggest)),
            ["FKBP5", "KLK3", "UGT2B17", "D"]
        );
        assert_eq!(
            ids(changed.list(SignalChangeFilter::All, SignalChangeOrder::Certain)),
            ["D", "FKBP5", "KLK3", "UGT2B17"]
        );
        assert_eq!(
            ids(changed.list(SignalChangeFilter::Closed, SignalChangeOrder::Biggest)),
            ["UGT2B17"]
        );
        let klk3 = changed.rows.iter().find(|r| r.gene == "KLK3").unwrap();
        assert_eq!(
            (klk3.chromosome.as_str(), klk3.start, klk3.end),
            ("chr19", 50_850_402, 50_851_090)
        );
        assert_eq!(klk3.place, "Between genes");
        assert_eq!(klk3.distance, Some(-4194));
        let page = changed.page(
            SignalChangeFilter::Opened,
            SignalChangeOrder::Biggest,
            1,
            10,
            Some("chr2:101-300"),
        );
        assert_eq!(page.total, 3);
        assert_eq!(page.offset, 1);
        assert_eq!(page.rows.len(), 2);
        assert_eq!(page.found, Some(2));
        // The Changed regions row on chr19 and chr4.
        let bars = changed.window("chr19", 50_840_000, 50_884_000, 1360, 10);
        assert_eq!(
            bars.regions,
            [SignalChangedBar {
                start: 50_850_402,
                end: 50_851_090,
                opened: true
            }]
        );
        assert!(changed.window("chr4", 0, 1000, 10, 10).regions.is_empty());
    }

    /// A gene searched in the Signal (Juanjose, 2026-12-14): its own
    /// regions and those within the promoter reach of either end, nearest
    /// first; not a neighbour's far off, another chromosome's or an
    /// unchanged one.
    #[test]
    fn a_genes_changed_regions_are_its_own_and_those_within_reach() {
        // KLK3 is chr19:50,854,915-50,860,764 in GRCh38 (0-based start).
        let (start, end) = (50_854_914, 50_860_764);
        let text = [
            HEADER.to_string(),
            // Its enhancer, 3.8 kb before it, given to it by Nearby genes.
            line(
                "chr19:50850403-50851090",
                "KLK3",
                -4194,
                "Distal intergenic",
                2.4,
                "1e-30",
            ),
            line(
                "chr19:50856001-50856500",
                "KLK3",
                1086,
                "First intron",
                -1.6,
                "1e-8",
            ),
            // KLK2's, 1.2 kb past KLK3's end: within the reach.
            line(
                "chr19:50862001-50862400",
                "KLK2",
                -300,
                "Promoter",
                1.3,
                "1e-6",
            ),
            // KLK2's, 40 kb off: not KLK3's.
            line(
                "chr19:50900001-50900400",
                "KLK2",
                5000,
                "Downstream",
                3.0,
                "1e-12",
            ),
            // KLK3's own, 200 kb off, still its own.
            line(
                "chr19:51060001-51060400",
                "KLK3",
                205_000,
                "Distal intergenic",
                1.1,
                "1e-3",
            ),
            // Another chromosome's, and an unchanged one beside the gene.
            line("chr1:1001-1500", "KLK3", 0, "Promoter", 2.0, "1e-9"),
            line(
                "chr19:50854001-50854400",
                "KLK3",
                -800,
                "Promoter",
                0.2,
                "0.9",
            ),
        ]
        .join("\n");
        let changed = Changed::parse(&text, &table_columns(), CUTOFFS).unwrap();
        let (rows, total) = changed.near_gene("klk3", "chr19", start, end, 3000, 1000);
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "chr19:50856001-50856500",
                "chr19:50862001-50862400",
                "chr19:50850403-50851090",
                "chr19:51060001-51060400",
            ]
        );
        assert_eq!(total, 4);
        // Kept to the limit, all of them counted.
        let (rows, total) = changed.near_gene("KLK3", "chr19", start, end, 3000, 2);
        assert_eq!((rows.len(), total), (2, 4));
        // A gene with nothing near, and a chromosome the table lacks.
        assert_eq!(
            changed
                .near_gene("GAPDH", "chr12", 6_534_000, 6_538_000, 3000, 10)
                .1,
            0
        );
        assert_eq!(changed.near_gene("KLK3", "chrY", start, end, 3000, 10).1, 0);
    }

    #[test]
    fn region_ids_are_read_as_places() {
        assert_eq!(
            region_place("GL000008.2:297-1070"),
            Some(("GL000008.2".into(), 296, 1070))
        );
        assert_eq!(region_place("chr1:0-5"), None);
        assert_eq!(region_place("chr1"), None);
        assert_eq!(region_place("chr1:9-5"), None);
    }

    proptest! {
        /// Whatever the rows: the counts are the step's definition, each
        /// order is in its order, each filter keeps its direction, pages
        /// cover the list with no gap or overlap, and every region overlapping a window lies in one bar of its direction.
        #[test]
        fn the_list_follows_the_cutoffs_and_its_orders(
            rows in proptest::collection::vec(
                (-6.0f64..6.0, prop_oneof![Just(0.0f64), 0.0f64..0.2], 1u32..5000, 1u32..800),
                0..120,
            ),
            page_size in 1u32..40,
            start in 0u32..6000,
            width in 1u32..4000,
            columns in 1u32..300,
        ) {
            let mut text = vec![HEADER.to_string()];
            for (at, (fold, padj, from, len)) in rows.iter().enumerate() {
                text.push(line(&format!("chr1:{from}-{}", from + len), &format!("G{at}"), 0, "Promoter", *fold, &padj.to_string()));
            }
            let changed = Changed::parse(&text.join("\n"), &table_columns(), CUTOFFS).unwrap();
            let opened = rows.iter().filter(|(f, p, _, _)| *p < 0.05 && *f > 1.0).count();
            let closed = rows.iter().filter(|(f, p, _, _)| *p < 0.05 && *f < -1.0).count();
            prop_assert_eq!(changed.opened as usize, opened);
            prop_assert_eq!(changed.closed as usize, closed);
            prop_assert_eq!(changed.rows.len(), opened + closed);
            for filter in [SignalChangeFilter::All, SignalChangeFilter::Opened, SignalChangeFilter::Closed] {
                for order in [SignalChangeOrder::Biggest, SignalChangeOrder::Certain] {
                    let list = changed.list(filter, order);
                    let rows: Vec<&SignalChange> = list.iter().map(|&at| &changed.rows[at as usize]).collect();
                    prop_assert!(rows.iter().all(|r| keeps(filter, r)));
                    for pair in rows.windows(2) {
                        match order {
                            SignalChangeOrder::Biggest => prop_assert!(pair[0].fold.abs() >= pair[1].fold.abs()),
                            SignalChangeOrder::Certain => prop_assert!(pair[0].padj <= pair[1].padj),
                        }
                    }
                    let mut seen = Vec::new();
                    let mut offset = 0;
                    loop {
                        let page = changed.page(filter, order, offset, page_size, None);
                        prop_assert_eq!(page.offset, offset.min(page.total));
                        if page.rows.is_empty() {
                            break;
                        }
                        offset += page.rows.len() as u32;
                        seen.extend(page.rows.into_iter().map(|r| r.id));
                    }
                    let all: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
                    prop_assert_eq!(seen, all);
                }
            }
            let end = start + width;
            let bars = changed.window("chr1", start, end, columns, usize::MAX);
            let over: Vec<&SignalChange> = changed.rows.iter().filter(|r| r.start < end && r.end > start).collect();
            prop_assert_eq!(bars.total as usize, over.len());
            for r in over {
                prop_assert!(bars.regions.iter().any(|b| b.opened == (r.fold > 0.0) && b.start <= r.start && r.end <= b.end));
            }
        }
    }
}
