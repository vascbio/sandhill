//! Phase 2's check of the Signal tab's list of changed regions
//! (`docs/design/done/genome-browser-plan.md`, section 10), on a real study;
//! not run by default:
//!
//! ```text
//! cargo test -p sandhill-daemon --release --test all signal_changed_trial:: -- --ignored --nocapture
//! ```
//!
//! - `SANDHILL_SIGNAL_CHANGED_PROJECT`: a Bulk ATAC-seq analysis whose
//!   Find changed regions has run, its tracks where its record says.
//! - `SANDHILL_SIGNAL_CHANGED_REPORT` (optional): a file for the report,
//!   as JSON.
//!
//! The line, written before the run: for the 200 most changed regions
//! (the list's own first 200, biggest change first), the group whose
//! track is higher in the region is the group the table says, in at
//! least 95%. A group's height is the mean of its group track over the
//! region's bases with data (the samples' mean when the run has no group
//! tracks), read by `signal::read` in one column, as the tab reads it.
//! An opened region agrees when the comparison's first group is higher,
//! a closed one when the second is; a tie, or a track with no data there,
//! counts as differing. Every region that differs is listed with its fold
//! change, its mean count (`baseMean`) and both heights. It also checks
//! that the list counts as many opened and closed regions as the step
//! recorded, and says in how many regions every sample of the higher
//! group is above every sample of the other.

use std::collections::HashMap;
use std::path::Path;

use sandhill_daemon::{csv_line, signal};
use sandhill_proto::{SignalChangeFilter, SignalChangeOrder, decode_signal, skips};

const MOST_CHANGED: u32 = 200;
const LINE: f64 = 0.95;

/// The mean over a region of each track, one column.
fn heights(paths: &[String], chromosome: &str, start: u32, end: u32) -> Vec<f64> {
    let read = signal::read(paths, chromosome, start, end, 1).expect("the tracks read");
    read.tracks
        .iter()
        .map(|track| {
            assert!(track.error.is_none(), "{}: {:?}", track.path, track.error);
            f64::from(decode_signal(&track.mean).unwrap()[0])
        })
        .collect()
}

fn mean(values: &[f64]) -> f64 {
    let kept: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
    if kept.is_empty() {
        f64::NAN
    } else {
        kept.iter().sum::<f64>() / kept.len() as f64
    }
}

#[test]
#[ignore = "a check on a real study: see the file's comment"]
fn the_most_changed_regions_are_higher_in_the_group_the_table_says() {
    let Some(project) = std::env::var_os("SANDHILL_SIGNAL_CHANGED_PROJECT") else {
        skips::test(skips::data("project", "SANDHILL_SIGNAL_CHANGED_PROJECT"));
        return;
    };
    let project = Path::new(&project);
    let described = signal::describe(project).expect("the analysis describes");
    let page = signal::changed::page(
        project,
        SignalChangeFilter::All,
        SignalChangeOrder::Biggest,
        0,
        MOST_CHANGED,
        None,
    )
    .expect("the list reads");
    assert!(page.ran, "Find changed regions hasn't run");

    // The counts against the step's own.
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(project.join(".sandhill/analysis.json")).unwrap())
            .unwrap();
    let recorded = record["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["id"] == "changed")
        .and_then(|step| {
            step["facts"]["comparisons"]
                .as_array()?
                .iter()
                .find(|c| c["table"] == page.table.as_str())
                .map(|c| (c["counts"]["up"].as_u64(), c["counts"]["down"].as_u64()))
        });
    println!(
        "Counted: {} opened, {} closed; the step recorded {:?}",
        page.opened, page.closed, recorded
    );
    assert_eq!(
        recorded,
        Some((Some(u64::from(page.opened)), Some(u64::from(page.closed)))),
        "the list counts what the step counted"
    );

    // Each group's tracks: its group track, else its samples'.
    let groups = [page.higher.clone(), page.lower.clone()];
    let group_paths: Vec<Vec<String>> = groups
        .iter()
        .map(|group| {
            let own: Vec<String> = described
                .tracks
                .iter()
                .filter(|t| &t.group == group && t.sample.is_none())
                .map(|t| t.path.clone())
                .collect();
            if own.is_empty() {
                described
                    .tracks
                    .iter()
                    .filter(|t| &t.group == group && t.sample.is_some())
                    .map(|t| t.path.clone())
                    .collect()
            } else {
                own
            }
        })
        .collect();
    let sample_paths: Vec<Vec<String>> = groups
        .iter()
        .map(|group| {
            described
                .tracks
                .iter()
                .filter(|t| &t.group == group && t.sample.is_some())
                .filter(|t| !described.left_out.contains(t.sample.as_ref().unwrap()))
                .map(|t| t.path.clone())
                .collect()
        })
        .collect();
    assert!(group_paths.iter().all(|paths| !paths.is_empty()));

    // The table's mean counts, for the regions that differ.
    let text = std::fs::read_to_string(project.join(&page.file)).unwrap();
    let mut lines = text.lines();
    let header = csv_line::fields(lines.next().unwrap());
    let id_at = header.iter().position(|c| c == "region_id").unwrap_or(0);
    let base_at = header.iter().position(|c| c == "baseMean");
    let wanted: std::collections::HashSet<&str> = page.rows.iter().map(|r| r.id.as_str()).collect();
    let mut base_means: HashMap<String, String> = HashMap::new();
    for line in lines {
        let fields = csv_line::fields(line);
        if let Some(id) = fields.get(id_at).filter(|id| wanted.contains(id.as_str())) {
            let base = base_at
                .and_then(|at| fields.get(at))
                .cloned()
                .unwrap_or_default();
            base_means.insert(id.clone(), base);
        }
    }

    let mut agree = 0usize;
    let mut every_sample = 0usize;
    let mut differ = Vec::new();
    let mut rows = Vec::new();
    for (rank, row) in page.rows.iter().enumerate() {
        let higher = mean(&heights(
            &group_paths[0],
            &row.chromosome,
            row.start,
            row.end,
        ));
        let lower = mean(&heights(
            &group_paths[1],
            &row.chromosome,
            row.start,
            row.end,
        ));
        let opened = row.fold > 0.0;
        let ok = if opened {
            higher > lower
        } else {
            lower > higher
        };
        let samples: Vec<Vec<f64>> = sample_paths
            .iter()
            .map(|paths| heights(paths, &row.chromosome, row.start, row.end))
            .collect();
        let (up, down) = if opened {
            (&samples[0], &samples[1])
        } else {
            (&samples[1], &samples[0])
        };
        let least_up = up.iter().copied().fold(f64::INFINITY, f64::min);
        let most_down = down.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let all = !up.is_empty() && !down.is_empty() && least_up > most_down;
        if ok {
            agree += 1;
        } else {
            differ.push(format!(
                "{:>3}. {} ({}) {} log2 fold change {:.2}, adjusted p {:.1e}, baseMean {}: {} {:.3}, {} {:.3}",
                rank + 1,
                row.id,
                row.gene,
                if opened { "opened" } else { "closed" },
                row.fold,
                row.padj,
                base_means.get(&row.id).map_or("?", String::as_str),
                page.higher,
                higher,
                page.lower,
                lower,
            ));
        }
        if all {
            every_sample += 1;
        }
        rows.push(serde_json::json!({
            "rank": rank + 1, "id": row.id, "gene": row.gene, "fold": row.fold,
            "padj": row.padj, "higher": higher, "lower": lower, "agrees": ok,
            "every_sample": all, "samples": samples,
        }));
    }
    let n = page.rows.len();
    let share = agree as f64 / n.max(1) as f64;
    println!(
        "{} against {}: the {n} most changed regions (biggest change first) of {} ({} opened, {} closed)",
        page.higher, page.lower, page.total, page.opened, page.closed
    );
    println!(
        "Agree: {agree} of {n} ({:.1}%), the line is {:.0}%: {}",
        share * 100.0,
        LINE * 100.0,
        if share >= LINE { "pass" } else { "FAIL" }
    );
    println!(
        "Every sample of the higher group above every sample of the other: {every_sample} of {n}"
    );
    println!("Differ ({}):", differ.len());
    for line in &differ {
        println!("  {line}");
    }
    if let Some(report) = std::env::var_os("SANDHILL_SIGNAL_CHANGED_REPORT") {
        std::fs::write(
            report,
            serde_json::to_vec_pretty(&serde_json::json!({
                "higher": page.higher, "lower": page.lower, "total": page.total,
                "opened": page.opened, "closed": page.closed, "agree": agree,
                "checked": n, "every_sample": every_sample, "rows": rows,
            }))
            .unwrap(),
        )
        .unwrap();
    }
    assert!(share >= LINE, "under the line: {agree} of {n}");
}
