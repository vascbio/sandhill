//! Turn file names and sample sheets into the same editable sample table.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    AtacAssignment, AtacReadsSheet, ChipControlKind, ReadsExcluded, ReadsFile, ReadsFound,
    ReadsLane, ReadsLayout, ReadsSample, ReadsSelection, ReadsSheet,
};

use crate::quick::{folder, geo, guide_workbook};

pub(super) fn extension(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    [".fastq.gz", ".fq.gz", ".fastq", ".fq"]
        .into_iter()
        .find(|extension| lower.ends_with(extension))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mate {
    First,
    Second,
    Single,
    Index,
}

fn number(token: &str, prefix: char, width: Option<usize>) -> bool {
    token.strip_prefix(prefix).is_some_and(|n| digits(n, width))
}

fn digits(token: &str, width: Option<usize>) -> bool {
    !token.is_empty()
        && width.is_none_or(|n| token.len() == n)
        && token.bytes().all(|c| c.is_ascii_digit())
}

fn split(stem: &str) -> Option<(&str, &str)> {
    stem.trim_end_matches(['_', '.']).rsplit_once(['_', '.'])
}

/// Illumina's optional sample/lane/chunk numbers are independent of the mate.
fn parts(mut stem: &str) -> (&str, String, Mate) {
    let mut chunk = None;
    if let Some((name, token)) = split(stem)
        && digits(token, Some(3))
        && split(name).is_some_and(|(_, end)| mate(end) != Mate::Single)
    {
        chunk = Some(token);
        stem = name;
    }
    let mut read = Mate::Single;
    if let Some((name, token)) = split(stem) {
        read = mate(token);
        if read != Mate::Single {
            stem = name;
        }
    }
    let mut lane = "";
    while let Some((name, token)) = split(stem) {
        let upper = token.to_ascii_uppercase();
        if lane.is_empty() && number(&upper, 'L', Some(3)) {
            lane = token;
        } else if !number(&upper, 'S', None) {
            break;
        }
        stem = name;
    }
    let lane = lane.to_ascii_uppercase();
    let lane = match (lane.is_empty(), chunk) {
        (true, Some(chunk)) => chunk.to_owned(),
        (false, Some(chunk)) if chunk != "001" => format!("{lane}.{chunk}"),
        _ => lane,
    };
    (stem, lane, read)
}

/// Named by a bare `_1` or `_2`, as SRA names the two ends of paired
/// reads, and as some name two replicates; not `R1` or `R2`.
pub(super) fn numbered_end(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let Some(extension) = extension(name) else {
        return false;
    };
    let mut stem = &name[..name.len() - extension.len()];
    if let Some((rest, token)) = split(stem)
        && digits(token, Some(3))
        && split(rest).is_some_and(|(_, end)| mate(end) != Mate::Single)
    {
        stem = rest;
    }
    split(stem).is_some_and(|(_, token)| token == "1" || token == "2")
}

fn mate(token: &str) -> Mate {
    match token.to_ascii_uppercase().as_str() {
        "R1" | "1" => Mate::First,
        "R2" | "2" => Mate::Second,
        "I1" | "I2" => Mate::Index,
        _ => Mate::Single,
    }
}

pub(super) fn sample_name(name: &str) -> String {
    let name = geo::safe_name(name.trim());
    // These are the two annotation columns in the count table.
    if ["gene_id", "gene_name"].contains(&name.to_ascii_lowercase().as_str()) {
        format!("X{name}")
    } else {
        name
    }
}

fn unique(base: String, names: &mut HashSet<String>) -> String {
    if names.insert(base.to_ascii_lowercase()) {
        return base;
    }
    (2..)
        .map(|suffix| format!("{base}.{suffix}"))
        .find(|name| names.insert(name.to_ascii_lowercase()))
        .expect("unlimited sample names")
}

fn visit(root: &Path, depth: u8, files: &mut Vec<ReadsFile>) -> Result<()> {
    for entry in fs::read_dir(root).with_context(|| format!("Can't read {}.", root.display()))? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() && depth > 0 {
            if !entry.file_name().as_encoded_bytes().starts_with(b".") {
                visit(&path, depth - 1, files)?;
            }
        } else if let Some(name) = path.to_str()
            && (extension(name).is_some() || is_alignment(name))
            && let Ok(info) = fs::metadata(&path)
            && info.is_file()
        {
            files.push(ReadsFile {
                path: name.to_owned(),
                bytes: info.len(),
            });
        }
    }
    Ok(())
}

type Bucket = BTreeMap<(PathBuf, String), BTreeMap<String, Vec<(Mate, ReadsFile)>>>;

fn is_alignment(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".bam", ".sam", ".cram"]
        .iter()
        .any(|ext| name.ends_with(ext))
}

fn excluded(file: ReadsFile, reason: &str) -> ReadsExcluded {
    ReadsExcluded {
        file,
        reason: reason.into(),
    }
}

pub(crate) fn find(root: &Path, single_cell: bool) -> Result<ReadsFound> {
    ensure!(
        root.is_absolute(),
        "Choose a full path for the reads folder."
    );
    let root = root
        .canonicalize()
        .context("Can't open the reads folder.")?;
    let mut files = Vec::new();
    visit(&root, if single_cell { 4 } else { 2 }, &mut files)?;
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut groups = Bucket::new();
    let mut aside = Vec::new();
    for file in files {
        let path = Path::new(&file.path);
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if is_alignment(name) {
            aside.push(excluded(
                file,
                if single_cell {
                    "This is an alignment file, not FASTQ reads."
                } else {
                    "An alignment file, not reads."
                },
            ));
            continue;
        }
        let stem = &name[..name.len() - extension(name).expect("FASTQ extension").len()];
        let (sample, mut lane, read) = parts(stem);
        if stem.to_ascii_lowercase().starts_with("undetermined") {
            aside.push(excluded(
                file,
                "The sequencer did not assign it to a sample.",
            ));
        } else if read == Mate::Index {
            aside.push(excluded(file, "This is a barcode index read."));
        } else {
            let parent = path.parent().unwrap_or(&root);
            let dir = parent.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let parent = if parent != root && number(&dir.to_ascii_uppercase(), 'L', Some(3)) {
                if lane.is_empty() {
                    lane = dir.to_ascii_uppercase();
                }
                parent.parent().unwrap_or(&root)
            } else {
                parent
            };
            let key = (parent.to_path_buf(), sample.to_owned());
            groups
                .entry(key)
                .or_default()
                .entry(lane)
                .or_default()
                .push((read, file));
        }
    }
    let paired = groups.values().flat_map(BTreeMap::values).any(|files| {
        files.iter().any(|(read, _)| *read == Mate::First)
            && files.iter().any(|(read, _)| *read == Mate::Second)
    });
    let mut names = HashSet::new();
    let mut folders = BTreeMap::new();
    for (parent, _) in groups.keys() {
        *folders.entry(parent.clone()).or_insert(0) += 1;
    }
    let mut samples = Vec::<ReadsSample>::new();
    let mut libraries = BTreeMap::<String, usize>::new();
    for ((parent, stem), lanes) in groups {
        let folder_name = parent.file_name().and_then(|s| s.to_str());
        let base = match folder_name {
            Some(folder) if !single_cell && parent != root && folders[&parent] == 1 => folder,
            _ => &stem,
        };
        let run = single_cell
            .then(|| {
                parent
                    .strip_prefix(&root)
                    .unwrap_or(&parent)
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|path| !path.is_empty());
        let mut kept = Vec::new();
        for (lane, mut files) in lanes {
            files.sort_by_key(|(mate, _)| match mate {
                Mate::First => 0,
                Mate::Second => 1,
                _ => 2,
            });
            if matches!(files.as_slice(), [(Mate::First, _), (Mate::Second, _)]) {
                let (_, read2) = files.pop().expect("second read");
                let (_, read1) = files.pop().expect("first read");
                kept.push(ReadsLane {
                    lane,
                    run: run.clone(),
                    read1,
                    read2: Some(read2),
                });
            } else if !single_cell
                && (matches!(files.as_slice(), [(Mate::Single, _)])
                    || (!paired && matches!(files.as_slice(), [(Mate::First, _)])))
            {
                let (_, read1) = files.pop().expect("one read");
                kept.push(ReadsLane {
                    lane,
                    run: None,
                    read1,
                    read2: None,
                });
            } else {
                let reason = if files.len() > 1 {
                    "More than one file claims the same read in this lane."
                } else if files[0].0 == Mate::Single {
                    "A single-cell library needs matching R1 and R2 files."
                } else if files[0].0 == Mate::Second {
                    "Read 2 has no matching read 1."
                } else {
                    "Read 1 has no matching read 2 among these paired reads."
                };
                aside.extend(files.into_iter().map(|(_, file)| excluded(file, reason)));
            }
        }
        // A sample cannot be partly single and partly paired. Keep its pairs
        // and leave any ambiguous single files visible for correction.
        if kept.iter().any(|lane| lane.read2.is_some()) {
            kept.retain(|lane| {
                if lane.read2.is_none() {
                    aside.push(excluded(
                        lane.read1.clone(),
                        "This sample's other lanes have pairs.",
                    ));
                    return false;
                }
                true
            });
        }
        if kept.is_empty() {
            continue;
        }
        if single_cell {
            if let Some(&at) = libraries.get(&stem) {
                samples[at].lanes.extend(kept);
                continue;
            }
            libraries.insert(stem.clone(), samples.len());
        }
        samples.push(ReadsSample {
            name: unique(sample_name(base), &mut names),
            sample_name: None,
            included: true,
            lanes: kept,
            kit: None,
            expected_cells: None,
            experiment: None,
        });
    }
    let mut single = false;
    let mut paired = false;
    let bytes = samples
        .iter()
        .flat_map(|sample| &sample.lanes)
        .map(|lane| {
            single |= lane.read2.is_none();
            paired |= lane.read2.is_some();
            lane.files().map(|file| file.bytes).sum::<u64>()
        })
        .sum();
    let layout = match (single, paired) {
        (false, false) => ReadsLayout::Empty,
        (true, false) => ReadsLayout::SingleEnd,
        (false, true) => ReadsLayout::PairedEnd,
        (true, true) => ReadsLayout::Mixed,
    };
    aside.sort_by(|a, b| a.file.path.cmp(&b.file.path));
    Ok(ReadsFound {
        folder: root.to_string_lossy().into_owned(),
        samples,
        excluded: aside,
        layout,
        bytes,
    })
}

fn file_at(path: &Path) -> Result<ReadsFile> {
    let path = path.to_str().context("A reads path must be text.")?;
    ensure!(
        Path::new(path).is_absolute() && extension(path).is_some(),
        "Choose a FASTQ file at a full path: {path}."
    );
    let info = fs::metadata(path).with_context(|| format!("Can't open {path}."))?;
    ensure!(
        info.is_file() && info.len() > 0,
        "{path} isn't a nonempty FASTQ file."
    );
    Ok(ReadsFile {
        path: path.to_owned(),
        bytes: info.len(),
    })
}

pub(super) fn validate(selection: &mut ReadsSelection, single_cell: bool) -> Result<()> {
    let mut names = HashSet::new();
    let mut sources = HashSet::new();
    let mut sample_names = HashMap::new();
    ensure!(
        selection.samples.len() <= 5_000,
        "There are too many samples."
    );
    for sample in &mut selection.samples {
        ensure!(!sample.name.trim().is_empty(), "Give each sample a name.");
        sample.name = sample_name(&sample.name);
        ensure!(
            sample.name.len() <= 100,
            "Sample names can have up to 100 characters."
        );
        ensure!(
            names.insert(sample.name.to_ascii_lowercase()),
            "More than one sample is named {}.",
            sample.name
        );
        if single_cell {
            let label = sample_name(sample.sample_name());
            ensure!(
                label.len() <= 100,
                "Sample names can have up to 100 characters."
            );
            let label = sample_names
                .entry(label.to_ascii_lowercase())
                .or_insert(label);
            sample.sample_name = (*label != sample.name).then(|| label.clone());
        } else {
            sample.sample_name = None;
        }
        if !sample.included {
            continue;
        }
        let paired = sample
            .lanes
            .first()
            .context("An included sample needs some reads.")?
            .read2
            .is_some();
        if single_cell {
            ensure!(paired, "{} needs both read 1 and read 2.", sample.name);
            ensure!(
                sample
                    .expected_cells
                    .is_none_or(|value| (1..=100_000).contains(&value)),
                "Enter between 1 and 100,000 cells for {}.",
                sample.name
            );
            ensure!(
                ![
                    "logs",
                    "report",
                    "samples",
                    "work",
                    "read-quality",
                    "read_quality.tsv"
                ]
                .contains(&sample.name.to_ascii_lowercase().as_str()),
                "Choose another name for {}.",
                sample.name
            );
        }
        for lane in &mut sample.lanes {
            ensure!(
                lane.read2.is_some() == paired,
                "Use either single or paired reads throughout {}.",
                sample.name
            );
            for file in std::iter::once(&mut lane.read1).chain(lane.read2.as_mut()) {
                *file = file_at(Path::new(&file.path))?;
                let info = fs::metadata(&file.path)?;
                ensure!(
                    sources.insert((info.dev(), info.ino())),
                    "{} is used more than once.",
                    file.path
                );
            }
        }
    }
    ensure!(
        selection.samples.iter().any(|sample| sample.included),
        "Tick at least one sample to count."
    );
    Ok(())
}

pub(crate) fn read_sheet(path: &str, single_cell: bool) -> Result<ReadsSheet> {
    Ok(read_sheet_for(path, single_cell, false)?.sheet)
}

pub(crate) fn read_atac_sheet(path: &str) -> Result<AtacReadsSheet> {
    read_sheet_for(path, false, true)
}

/// A sample sheet's rows, its header first: CSV, TSV, text or Excel.
pub(super) fn sheet_rows(path: &Path) -> Result<Vec<Vec<String>>> {
    let input = fs::File::open(path)?;
    ensure!(
        input.metadata()?.len() <= 5_000_000,
        "The sample sheet is larger than 5 MB."
    );
    let text_path = path
        .to_str()
        .context("Choose a sample sheet with a text path.")?;
    let rows = if guide_workbook::is_excel(text_path) {
        guide_workbook::values(text_path, None)?
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|cell| cell.unwrap_or_default().trim().to_owned())
                    .collect::<Vec<_>>()
            })
            .filter(|row| row.iter().any(|cell| !cell.is_empty()))
            .collect()
    } else {
        geo::counts::sample_sheet(&text_path.to_ascii_lowercase(), input)?
    };
    ensure!(rows.len() <= 10_000, "The sample sheet has too many rows.");
    Ok(rows)
}

fn read_sheet_for(path: &str, single_cell: bool, atac: bool) -> Result<AtacReadsSheet> {
    let path = folder::table_path(path)?;
    let rows = sheet_rows(&path)?;
    let mut rows = rows.into_iter();
    let headers = rows.next().context("The sample sheet is empty.")?;
    let keys: Vec<_> = headers
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();
    let sample = keys
        .iter()
        .position(|name| matches!(name.as_str(), "sample" | "sample_id" | "sample_name"))
        .context("Give the sheet a sample column.")?;
    let rows = rows
        .map(|mut row| {
            ensure!(
                row.len() <= headers.len(),
                "A row has more columns than the header."
            );
            row.resize(headers.len(), String::new());
            ensure!(!row[sample].is_empty(), "Each row needs a sample name.");
            Ok(row)
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(!rows.is_empty(), "The sample sheet has no samples.");
    if let Some(r1) = keys.iter().position(|key| key == "fastq_1") {
        let r2 = keys.iter().position(|key| key == "fastq_2");
        ensure!(
            !single_cell || r2.is_some(),
            "Give the sheet a fastq_2 column."
        );
        let expected = single_cell
            .then(|| keys.iter().position(|key| key == "expected_cells"))
            .flatten();
        let parent = path.parent().context("No folder for the sample sheet.")?;
        let reads_at = |file: &str| file_at(&parent.join(file));
        let mut samples = Vec::<ReadsSample>::new();
        let mut assignments = Vec::new();
        let replicate = if atac {
            Some(
                keys.iter()
                    .position(|key| key == "replicate")
                    .context("Give the ATAC-seq sheet a replicate column.")?,
            )
        } else {
            None
        };
        // nf-core/chipseq's sheet: each sample's antibody and its control,
        // by the control's sample and replicate; a control is a row with
        // neither (`docs/design/chip-cut-plan.md`, section 7).
        let antibody = keys.iter().position(|key| key == "antibody");
        let antibody_column = antibody.is_some();
        let control = keys.iter().position(|key| key == "control");
        let control_replicate = keys.iter().position(|key| key == "control_replicate");
        let mut indexes = BTreeMap::new();
        let mut used = HashSet::new();
        for row in rows {
            let number = replicate
                .map(|col| {
                    row[col]
                        .parse::<u32>()
                        .ok()
                        .filter(|n| *n > 0)
                        .context("Each replicate needs a positive whole number.")
                })
                .transpose()?;
            let group = &row[sample];
            let at = *indexes.entry((group.clone(), number)).or_insert_with(|| {
                let name = match number {
                    Some(n) => unique(sample_name(&format!("{group}_REP{n}")), &mut used),
                    None => unique(sample_name(group), &mut used),
                };
                if let Some(replicate) = number {
                    let cell = |col: Option<usize>| {
                        col.map(|col| row[col].trim().to_owned())
                            .filter(|value| !value.is_empty())
                    };
                    let (antibody, control) = (cell(antibody), cell(control));
                    let control = control.map(|control| {
                        let n = cell(control_replicate)
                            .and_then(|n| n.parse::<u32>().ok())
                            .unwrap_or(1);
                        sample_name(&format!("{control}_REP{n}"))
                    });
                    let is_control = antibody_column && antibody.is_none() && control.is_none();
                    assignments.push(AtacAssignment {
                        sample: name.clone(),
                        group: if is_control {
                            String::new()
                        } else {
                            group.clone()
                        },
                        replicate: if is_control { 0 } else { replicate },
                        antibody,
                        control,
                        control_kind: is_control.then_some(ChipControlKind::InputDna),
                    });
                }
                samples.push(ReadsSample {
                    name,
                    sample_name: None,
                    included: true,
                    lanes: Vec::new(),
                    kit: None,
                    expected_cells: None,
                    experiment: None,
                });
                samples.len() - 1
            });
            let entry = &mut samples[at];
            if let Some(expected) = expected.filter(|&col| !row[col].is_empty()) {
                let n: u32 = row[expected]
                    .parse()
                    .context("Cells loaded must be a whole number.")?;
                ensure!(
                    (1..=100_000).contains(&n),
                    "Enter between 1 and 100,000 cells for {}.",
                    entry.name
                );
                ensure!(
                    entry.expected_cells.is_none_or(|prior| prior == n),
                    "Use the same cells loaded for every row of {}.",
                    entry.name
                );
                entry.expected_cells = Some(n);
            }
            let read2 = r2
                .filter(|&i| !row[i].is_empty())
                .map(|i| reads_at(&row[i]))
                .transpose()?;
            ensure!(
                !single_cell || read2.is_some(),
                "{} needs both read 1 and read 2.",
                entry.name
            );
            entry.lanes.push(ReadsLane {
                lane: (entry.lanes.len() + 1).to_string(),
                run: None,
                read1: reads_at(&row[r1])?,
                read2,
            });
        }
        return Ok(AtacReadsSheet {
            sheet: ReadsSheet::NfCore { samples },
            assignments,
        });
    }
    let columns: Vec<_> = headers
        .into_iter()
        .enumerate()
        .filter_map(|(i, key)| (i != sample).then_some(key))
        .collect();
    let mut ids = Vec::new();
    let rows = rows
        .into_iter()
        .map(|mut row| {
            ids.push(row.remove(sample));
            row
        })
        .collect();
    Ok(AtacReadsSheet {
        sheet: ReadsSheet::Conditions {
            samples: ids,
            columns,
            rows,
        },
        assignments: Vec::new(),
    })
}

pub(super) fn csv_field(path: &str) -> String {
    if path.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", path.replace('"', "\"\""))
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::test_common::tempdir;

    #[derive(serde::Deserialize)]
    struct Names {
        #[serde(default)]
        single_cell: bool,
        files: Vec<String>,
        samples: BTreeMap<String, Vec<(String, Option<String>)>>,
        excluded: Vec<String>,
    }

    #[test]
    fn finds_samples_pairs_lanes_plain_reads_and_files_set_aside() {
        let cases: Vec<Names> = serde_json::from_str(include_str!(
            "../../../../../tests/fixtures/reads-names.json"
        ))
        .unwrap();
        for case in cases {
            let dir = tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            for path in &case.files {
                let path = root.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, b"reads").unwrap();
            }
            let found = find(&root, case.single_cell).unwrap();
            let relative = |file: &ReadsFile| {
                Path::new(&file.path)
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            };
            let actual: BTreeMap<_, _> = found
                .samples
                .iter()
                .map(|sample| {
                    (
                        sample.name.clone(),
                        sample
                            .lanes
                            .iter()
                            .map(|lane| (relative(&lane.read1), lane.read2.as_ref().map(relative)))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            assert_eq!(actual, case.samples, "{:?}", case.files);
            assert_eq!(
                found
                    .excluded
                    .iter()
                    .map(|row| relative(&row.file))
                    .collect::<Vec<_>>(),
                case.excluded
            );
        }
    }

    #[test]
    fn reads_lane_rows_and_condition_labels_from_sheets() {
        let dir = tempdir().unwrap();
        for name in ["a1.fq", "a2.fq", "a3.fq", "a4.fq"] {
            fs::write(dir.path().join(name), b"reads").unwrap();
        }
        let sheet = dir.path().join("reads.csv");
        fs::write(
            &sheet,
            "sample,fastq_1,fastq_2,strandedness\nKO,a1.fq,a2.fq,auto\nKO,a3.fq,a4.fq,auto\n",
        )
        .unwrap();
        let ReadsSheet::NfCore { samples } = read_sheet(sheet.to_str().unwrap(), false).unwrap()
        else {
            panic!()
        };
        assert_eq!(samples[0].name, "KO");
        assert_eq!(samples[0].lanes.len(), 2);
        assert!(
            samples[0].lanes[1]
                .read2
                .as_ref()
                .unwrap()
                .path
                .ends_with("a4.fq")
        );
        fs::write(
            &sheet,
            "sample,fastq_1,fastq_2,expected_cells\nKO,a1.fq,a2.fq,300\nKO,a3.fq,a4.fq,300\n",
        )
        .unwrap();
        let ReadsSheet::NfCore { samples } = read_sheet(sheet.to_str().unwrap(), true).unwrap()
        else {
            panic!()
        };
        assert_eq!(samples[0].expected_cells, Some(300));
        assert_eq!(samples[0].lanes.len(), 2);
        let sheet = dir.path().join("groups.tsv");
        fs::write(&sheet, "condition\tsample\nbaseline\tKO\n").unwrap();
        assert_eq!(
            read_sheet(sheet.to_str().unwrap(), false).unwrap(),
            ReadsSheet::Conditions {
                columns: vec!["condition".into()],
                samples: vec!["KO".into()],
                rows: vec![vec!["baseline".into()]],
            }
        );
    }

    mod alignments {
        use super::*;
        use proptest::prelude::*;

        /// A file name ending in an alignment extension in any letter case,
        /// whatever comes before it: a sample name, read and lane tokens,
        /// even a FASTQ extension (`TP53_R1.fastq.gz.bam`).
        fn alignment_name() -> impl Strategy<Value = String> {
            let stem = "[A-Za-z0-9][A-Za-z0-9_.-]{0,16}";
            let middle = prop::sample::select(vec![
                "",
                "_R1",
                "_R2",
                "_1",
                "_2",
                "_S1_L001_R1_001",
                ".fastq",
                ".fq.gz",
                ".fastq.gz",
                ".sorted",
                "_I1",
            ]);
            let extension = prop::sample::select(vec!["bam", "sam", "cram"]);
            (
                stem,
                middle,
                extension,
                prop::collection::vec(any::<bool>(), 4),
            )
                .prop_map(|(stem, middle, extension, upper)| {
                    let extension: String = extension
                        .chars()
                        .zip(upper.iter().cycle())
                        .map(|(c, up)| if *up { c.to_ascii_uppercase() } else { c })
                        .collect();
                    format!("{stem}{middle}.{extension}")
                })
        }

        /// No BAM, CRAM or SAM file is taken as a FASTQ read file, whatever
        /// it is named (b927d8c6): the folder's alignment files are all set
        /// aside, none is a sample's reads, and none can be chosen as one.
        /// One temporary folder for every case (removing one looks for
        /// kernels), each case in its own folder inside it.
        #[test]
        fn no_alignment_file_is_taken_as_reads() {
            let dir = tempdir().unwrap();
            let base = dir.path().canonicalize().unwrap();
            let case = std::cell::Cell::new(0u32);
            let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig {
                source_file: Some(file!()),
                ..ProptestConfig::default()
            });
            let inputs = (
                prop::collection::btree_set(alignment_name(), 1..5),
                any::<bool>(),
            );
            let ran = runner.run(&inputs, |(names, single_cell)| {
                case.set(case.get() + 1);
                let root = base.join(format!("case-{}", case.get()));
                fs::create_dir(&root).unwrap();
                // Real reads beside them, so the folder has samples.
                let mut reads = vec!["GAPDH_KO_1_R1.fastq.gz", "GAPDH_KO_1_R2.fastq.gz"];
                if !single_cell {
                    reads.push("ACTB_WT_1.fq");
                }
                for name in &reads {
                    fs::write(root.join(name), b"reads").unwrap();
                }
                // Case-blind disks keep one of two names that differ by case.
                let mut written = BTreeMap::new();
                for name in &names {
                    written.insert(name.to_ascii_lowercase(), name.clone());
                }
                for name in written.values() {
                    fs::write(root.join(name), b"alignment").unwrap();
                    prop_assert!(extension(name).is_none(), "{name} has a FASTQ extension");
                    prop_assert!(file_at(&root.join(name)).is_err(), "{name} was accepted");
                }
                let found = find(&root, single_cell).unwrap();
                let in_samples: Vec<&str> = found
                    .samples
                    .iter()
                    .flat_map(|sample| &sample.lanes)
                    .flat_map(|lane| std::iter::once(&lane.read1).chain(lane.read2.as_ref()))
                    .map(|file| file.path.as_str())
                    .collect();
                for name in written.values() {
                    let path = root.join(name);
                    let path = path.to_str().unwrap();
                    prop_assert!(!in_samples.contains(&path), "{name} counted as reads");
                    prop_assert!(
                        found.excluded.iter().any(|row| row.file.path == path),
                        "{name} not set aside"
                    );
                }
                Ok(())
            });
            if let Err(failure) = ran {
                panic!("{failure}\n{runner}");
            }
        }
    }
}
