//! Copy the Tracks to This Mac (phase 4 of
//! `docs/design/done/genome-browser-plan.md`, section 7): what the copy
//! takes from an ATAC-seq analysis, each file with its size now. The
//! tracks and the open regions are the run's own files; the opened and
//! closed regions are BED files made from Find changed regions' table.
//! The review only lists them (their sizes from the text they will have);
//! they are written into the analysis when Copy the Tracks is pressed
//! (`write`), so a review that is cancelled leaves the analysis as it
//! was, and every file the Mac copies is then a file on this machine that
//! can be checked against it. The app copies them with `ReadBytes` and
//! writes the IGV session itself.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    ATAC_REGIONS, SIGNAL_BROWSER_DIR, SIGNAL_CLOSED_BED, SIGNAL_OPEN_BED, SIGNAL_OPENED_BED,
    SignalChange, SignalCopy, SignalCopyFile, SignalCopyKind,
};

use super::changed;

/// Answers [`sandhill_proto::Call::SignalCopy`]: with `write`, the
/// opened and closed regions' BED files are written into the analysis
/// first; without, nothing is written.
pub fn list(project: &Path, write: bool) -> Result<SignalCopy> {
    let analysis = crate::quick::guided::read(project)?;
    ensure!(
        analysis.kind.peaks(),
        "Copy the Tracks belongs to a Bulk ATAC-seq or ChIP-seq analysis."
    );
    let pipeline = analysis
        .reads
        .as_ref()
        .and_then(|reads| reads.pipeline.as_deref())
        .context("Find the peaks first.")?;
    let atac = pipeline
        .atac
        .as_ref()
        .context("This analysis has no ATAC-seq run on record. Find the peaks first.")?;
    let mut files = Vec::new();
    // Each group's track, then its samples', in the record's order of
    // groups.
    let mut groups: Vec<&str> = Vec::new();
    for track in &atac.outputs.tracks {
        if let Some(group) = track.group.as_deref()
            && !groups.contains(&group)
        {
            groups.push(group);
        }
    }
    let ordered = groups.iter().flat_map(|group| {
        let of = |sample: bool| {
            atac.outputs.tracks.iter().filter(move |track| {
                track.group.as_deref() == Some(*group) && track.sample.is_some() == sample
            })
        };
        of(false).chain(of(true))
    });
    for track in ordered {
        let path = project.join(&track.path);
        let who = track
            .sample
            .clone()
            .or_else(|| track.group.clone())
            .unwrap_or_default();
        let bytes = fs::metadata(&path)
            .with_context(|| {
                format!(
                    "{who}'s track isn't there any more ({}). Find the peaks again.",
                    track.path
                )
            })?
            .len();
        let name = unique_name(&files, file_name(&track.path), &who);
        files.push(SignalCopyFile {
            path: path.to_string_lossy().into_owned(),
            name,
            bytes,
            kind: SignalCopyKind::Track,
            group: track.group.clone(),
            sample: track.sample.clone(),
            regions: None,
        });
    }
    let open = project.join(atac.outputs.regions.as_deref().unwrap_or(ATAC_REGIONS));
    if let Ok(text) = fs::read_to_string(&open) {
        files.push(SignalCopyFile {
            path: open.to_string_lossy().into_owned(),
            name: SIGNAL_OPEN_BED.into(),
            bytes: text.len() as u64,
            kind: SignalCopyKind::OpenRegions,
            group: None,
            sample: None,
            regions: Some(bed_lines(&text)),
        });
    }
    let mut copy = SignalCopy {
        name: analysis.name.clone(),
        files,
        higher: None,
        lower: None,
        genome: pipeline.reference.genome.clone(),
        chip: analysis.kind == sandhill_proto::GuidedKind::ChipCut,
    };
    if let Some(source) = changed::source(project)? {
        let (found, _, _) = changed::changed_of(&source)?;
        let folder = project.join(SIGNAL_BROWSER_DIR);
        if write {
            fs::create_dir_all(&folder)
                .with_context(|| format!("Could not make {SIGNAL_BROWSER_DIR}."))?;
        }
        for (kind, name, opened) in [
            (SignalCopyKind::Opened, SIGNAL_OPENED_BED, true),
            (SignalCopyKind::Closed, SIGNAL_CLOSED_BED, false),
        ] {
            let rows: Vec<&SignalChange> = found
                .rows
                .iter()
                .filter(|row| (row.fold > 0.0) == opened)
                .collect();
            let text = bed(&rows);
            let path = folder.join(name);
            if write {
                crate::files::write_atomic(&path, text.as_bytes())
                    .with_context(|| format!("Could not write {SIGNAL_BROWSER_DIR}/{name}."))?;
            }
            copy.files.push(SignalCopyFile {
                path: path.to_string_lossy().into_owned(),
                name: name.into(),
                bytes: text.len() as u64,
                kind,
                group: None,
                sample: None,
                regions: Some(rows.len() as u64),
            });
        }
        copy.higher = Some(source.higher);
        copy.lower = Some(source.lower);
    }
    Ok(copy)
}

/// The last part of a path.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `name`, or `<who>-<name>` when a file already copied has it.
fn unique_name(files: &[SignalCopyFile], name: &str, who: &str) -> String {
    let taken = |candidate: &str| files.iter().any(|file| file.name == candidate);
    if !taken(name) {
        return name.to_owned();
    }
    (1..)
        .map(|n| match n {
            1 => format!("{who}-{name}"),
            n => format!("{who}-{n}-{name}"),
        })
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| name.to_owned())
}

/// The regions of a BED file's text: its lines that aren't blank, a
/// comment, a `track` or a `browser` line.
fn bed_lines(text: &str) -> u64 {
    text.lines()
        .filter(|line| {
            let line = line.trim();
            !line.is_empty()
                && !line.starts_with('#')
                && !line.starts_with("track")
                && !line.starts_with("browser")
        })
        .count() as u64
}

/// The regions as a BED file: chromosome, start (0-based), end (excluded)
/// and the nearest gene, else the region's id; sorted by chromosome and
/// start, as genome browsers read them.
pub fn bed(rows: &[&SignalChange]) -> String {
    let mut sorted: Vec<&&SignalChange> = rows.iter().collect();
    sorted.sort_by(|a, b| (&a.chromosome, a.start, a.end).cmp(&(&b.chromosome, b.start, b.end)));
    let mut text = String::new();
    for row in sorted {
        let name = if row.gene.trim().is_empty() {
            row.id.as_str()
        } else {
            row.gene.as_str()
        };
        // A tab or line break in a name would split the line.
        let name: String = name
            .chars()
            .map(|c| if c.is_whitespace() { '_' } else { c })
            .collect();
        text.push_str(&format!(
            "{}\t{}\t{}\t{name}\n",
            row.chromosome, row.start, row.end
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn change(id: &str, gene: &str, fold: f64) -> SignalChange {
        let (chromosome, start, end) = changed::region_place(id).unwrap();
        SignalChange {
            id: id.into(),
            chromosome,
            start,
            end,
            fold,
            padj: 1e-10,
            gene: gene.into(),
            ..SignalChange::default()
        }
    }

    #[test]
    fn a_bed_line_is_the_regions_place_0_based_and_its_nearest_gene() {
        let rows = [
            change("chrX:48786001-48786500", "GATA1", 3.0),
            change("chr19:50850403-50851090", "", 2.0),
            change("chr19:50840001-50840100", "KLK 3", 2.5),
        ];
        let rows: Vec<&SignalChange> = rows.iter().collect();
        assert_eq!(
            bed(&rows),
            "chr19\t50840000\t50840100\tKLK_3\n\
             chr19\t50850402\t50851090\tchr19:50850403-50851090\n\
             chrX\t48786000\t48786500\tGATA1\n"
        );
        assert_eq!(bed(&[]), "");
    }

    #[test]
    fn copied_names_never_collide() {
        let file = |name: &str| SignalCopyFile {
            name: name.into(),
            ..SignalCopyFile::default()
        };
        let files = vec![file("A.bigWig"), file("K562-A.bigWig")];
        assert_eq!(unique_name(&files, "B.bigWig", "K562"), "B.bigWig");
        assert_eq!(unique_name(&files, "A.bigWig", "K562"), "K562-2-A.bigWig");
        assert_eq!(
            unique_name(&files, "A.bigWig", "GM12878"),
            "GM12878-A.bigWig"
        );
        assert_eq!(file_name("results/pipeline/bwa/x.bigWig"), "x.bigWig");
    }

    #[test]
    fn a_bed_files_regions_are_its_data_lines() {
        assert_eq!(
            bed_lines("track name=x\n#c\nchr1\t1\t2\n\nbrowser position chr1\nchr2\t3\t4\n"),
            2
        );
    }

    proptest! {
        /// Every region becomes one line that reads back as its place, in
        /// order of chromosome and start, whatever the names hold.
        #[test]
        fn the_bed_reads_back_as_the_regions(
            spans in proptest::collection::vec(
                (0u8..3, 1u32..1_000_000, 1u32..5_000, "[ -~\\t]{0,12}"),
                0..40,
            ),
        ) {
            let rows: Vec<SignalChange> = spans
                .iter()
                .map(|(c, start, width, gene)| SignalChange {
                    id: format!("chr{c}:{start}-{}", start + width),
                    chromosome: format!("chr{c}"),
                    start: start - 1,
                    end: start + width,
                    fold: 1.0,
                    gene: gene.clone(),
                    ..SignalChange::default()
                })
                .collect();
            let refs: Vec<&SignalChange> = rows.iter().collect();
            let text = bed(&refs);
            let lines: Vec<&str> = text.lines().collect();
            prop_assert_eq!(lines.len(), rows.len());
            let mut want: Vec<(String, u32, u32)> = rows
                .iter()
                .map(|r| (r.chromosome.clone(), r.start, r.end))
                .collect();
            want.sort();
            let got: Vec<(String, u32, u32)> = lines
                .iter()
                .map(|line| {
                    let f: Vec<&str> = line.split('\t').collect();
                    assert_eq!(f.len(), 4, "{line:?}");
                    (f[0].to_owned(), f[1].parse().unwrap(), f[2].parse().unwrap())
                })
                .collect();
            prop_assert_eq!(got, want);
        }
    }
}
