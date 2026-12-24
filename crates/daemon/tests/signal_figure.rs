//! The Signal's figures drawn by R (phase 3 of
//! `docs/design/done/genome-browser-plan.md`, section 6) held to the tab's own
//! rules: each row's columns are the columns the tab reads (the daemon's
//! `signal::read`, in the tab's pieces of 1,024 columns of `detail` bases
//! from the chromosome's start), the scale's top is the tab's
//! (`signal_scale_top`), the rows' colours are the tab's
//! (`QuickColours::group`, so Colour-blind safe changes both), and the
//! step's own picture shows the first regions of the Signal's list
//! (`signal::changed`), each in the tab's view of it
//! (`signal_region_view`).
//!
//! `signal_figure_agrees_with_the_tab` runs on the small human K562 track
//! kept with the tests, in Homebrew's R or `SANDHILL_TEST_RSCRIPT`, and
//! skips with a message when R, rtracklayer or ggplot2 is missing.
//!
//! The same checks on real tracks, not run by default (the plan's phase 3
//! check at 20 places):
//!
//! ```text
//! cargo test -p sandhill-daemon --release --test signal_figure -- --ignored --nocapture
//! ```
//!
//! - `SANDHILL_SIGNAL_FIGURE`: an empty folder for what it writes.
//! - `SANDHILL_SIGNAL_FIGURE_TRACKS`: the tracks, a line each:
//!   `group<TAB>sample<TAB>path`, the sample empty for a group's own.
//! - `SANDHILL_SIGNAL_FIGURE_RESULTS`: Find changed regions' table (CSV),
//!   with `region`, `log2FoldChange`, `padj` and `nearest_gene` columns
//!   (or those named by `SANDHILL_SIGNAL_FIGURE_COLUMNS`, four names
//!   comma-separated).
//! - `SANDHILL_SIGNAL_FIGURE_GROUPS`: the groups in Your samples' order,
//!   the comparison's lower then higher, comma-separated.
//! - `SANDHILL_SIGNAL_FIGURE_RSCRIPT`: `Rscript` of the analysis's R.
//! - `SANDHILL_SIGNAL_FIGURE_PLACES` (optional): how many of the most
//!   changed regions are the places, 20 unless given.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use sandhill_daemon::signal::{self, changed};
use sandhill_proto::{
    QuickColours, QuickComparison, QuickCutoffs, QuickFigure, QuickPlot, QuickRequest,
    QuickSettings, QuickSignal, QuickSignalTrack, SignalChangeFilter, SignalChangeOrder,
    SignalGene, SignalPlace, decode_signal, signal_detail, signal_region_view, signal_scale_top,
};
use serde_json::{Value, json};

/// The tab's columns in one piece (`place::PIECE_COLUMNS` in the app).
const PIECE_COLUMNS: u64 = 1024;
/// The tab's track area in a 1512-point window with the AI hidden.
const TAB_POINTS: f64 = 1360.0;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/signal")
}

fn rscript() -> Option<PathBuf> {
    std::env::var_os("SANDHILL_TEST_RSCRIPT")
        .map_or_else(|| PathBuf::from("/opt/homebrew/bin/Rscript"), PathBuf::from)
        .canonicalize()
        .ok()
        .filter(|path| path.is_file())
}

/// A row as the tab makes it (`rows_of` in the app): each group in order,
/// its own track or its kept samples' mean; with every sample, each
/// sample's under its group, those left out faint.
#[derive(Debug)]
struct TabRow {
    name: String,
    group: String,
    paths: Vec<String>,
    faint: bool,
}

fn tab_rows(
    tracks: &[QuickSignalTrack],
    left_out: &[String],
    levels: &[String],
    every: bool,
) -> (Vec<TabRow>, Vec<String>) {
    let mut groups: Vec<String> = levels
        .iter()
        .filter(|l| tracks.iter().any(|t| &t.group == *l))
        .cloned()
        .collect();
    for t in tracks {
        if !groups.contains(&t.group) {
            groups.push(t.group.clone());
        }
    }
    let mut rows = Vec::new();
    for group in &groups {
        let own = tracks
            .iter()
            .find(|t| &t.group == group && t.sample.is_none());
        let samples: Vec<_> = tracks
            .iter()
            .filter(|t| &t.group == group && t.sample.is_some())
            .collect();
        let paths: Vec<String> = match own {
            Some(t) => vec![t.path.clone()],
            None => samples
                .iter()
                .filter(|t| !left_out.contains(t.sample.as_ref().unwrap()))
                .map(|t| t.path.clone())
                .collect(),
        };
        if !paths.is_empty() {
            rows.push(TabRow {
                name: group.clone(),
                group: group.clone(),
                paths,
                faint: false,
            });
        }
        if every {
            for t in samples {
                let name = t.sample.clone().unwrap();
                rows.push(TabRow {
                    faint: left_out.contains(&name),
                    name,
                    group: group.clone(),
                    paths: vec![t.path.clone()],
                });
            }
        }
    }
    (rows, groups)
}

/// The tab's columns of `paths` over `start..end` at `detail`: read piece
/// by piece as the tab asks for them, a group's files averaged in 32-bit
/// numbers as the tab averages them, the columns overlapping the view.
fn tab_columns(
    paths: &[String],
    chromosome: &str,
    start: u32,
    end: u32,
    detail: u32,
    length: u32,
) -> Vec<(u32, u32, f32)> {
    let wide = u64::from(detail) * PIECE_COLUMNS;
    let first = u64::from(start) / wide;
    let last = u64::from(end).div_ceil(wide);
    let mut out = Vec::new();
    for index in first..last {
        let ps = index * wide;
        if ps >= u64::from(length) {
            break;
        }
        let pe = (ps + wide).min(u64::from(length));
        let columns = (pe - ps).div_ceil(u64::from(detail)) as u32;
        let answer = signal::read(paths, chromosome, ps as u32, pe as u32, columns).unwrap();
        let means: Vec<Vec<f32>> = answer
            .tracks
            .iter()
            .map(|t| {
                assert!(t.error.is_none(), "{:?}", t.error);
                decode_signal(&t.mean).unwrap()
            })
            .collect();
        for i in 0..answer.columns {
            let edge = |i: u32| (ps + (pe - ps) * u64::from(i) / u64::from(answer.columns)) as u32;
            let (from, to) = (edge(i), edge(i + 1));
            if to <= start || from >= end {
                continue;
            }
            let (mut sum, mut n) = (0.0f32, 0u32);
            for m in &means {
                let v = m[i as usize];
                if !v.is_nan() {
                    sum += v;
                    n += 1;
                }
            }
            out.push((from, to, if n == 0 { f32::NAN } else { sum / n as f32 }));
        }
    }
    out
}

/// Runs each request in R with `quick.R`, its figure drawn into `dir`,
/// and returns each result; none when R lacks a package the figures need.
fn run_in_r(rscript: &Path, dir: &Path, requests: &[(String, QuickRequest)]) -> Option<Vec<Value>> {
    let quick = dir.join("quick.R");
    std::fs::write(&quick, sandhill_daemon::quick::run::SCRIPT).unwrap();
    let mut listed = Vec::new();
    for (at, (name, request)) in requests.iter().enumerate() {
        let file = dir.join(format!("request-{at}.json"));
        std::fs::write(&file, serde_json::to_string(request).unwrap()).unwrap();
        listed.push(json!({"file": file, "name": name}));
    }
    std::fs::write(
        dir.join("requests.json"),
        serde_json::to_string(&listed).unwrap(),
    )
    .unwrap();
    let script = r#"
needed <- c("jsonlite", "ggplot2", "gtable", "rtracklayer", "GenomicRanges", "IRanges", "GenomeInfoDb")
missing <- Filter(function(p) !requireNamespace(p, quietly = TRUE), needed)
if (length(missing)) { cat("MISSING", missing, "\n"); quit(status = 0) }
source("quick.R")
invisible(sandhill_quick(list(action = "load", file = "results.csv", name = "results")))
listed <- jsonlite::fromJSON("requests.json", simplifyVector = FALSE)
dir.create("figures", showWarnings = FALSE)
out <- lapply(listed, function(one) {
  request <- jsonlite::fromJSON(readLines(one$file, warn = FALSE), simplifyVector = FALSE)
  request$figure_directory <- file.path(getwd(), "figures")
  request$figure_prefix <- "find-changed-regions"
  request$figure_name <- one$name
  request$figure_label <- one$name
  request$figure_quiet <- TRUE
  sandhill_quick(request)
})
writeLines(as.character(jsonlite::toJSON(out, auto_unbox = TRUE, null = "null", na = "null", digits = NA)), "results.json")
cat("DONE\n")
"#;
    std::fs::write(dir.join("figures.R"), script).unwrap();
    let out = Command::new(rscript)
        .args(["--vanilla", "figures.R"])
        .current_dir(dir)
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    if let Some(line) = stdout.lines().find(|l| l.starts_with("MISSING")) {
        eprintln!("skipping the Signal's figures: R lacks{}", &line[7..]);
        return None;
    }
    assert!(
        out.status.success() && stdout.contains("DONE"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(dir.join("results.json")).unwrap();
    let results: Vec<Value> = serde_json::from_str(&text).unwrap();
    for result in &results {
        assert!(result["problem"].is_null(), "{result}");
    }
    Some(results)
}

/// What the figures are drawn from: the tracks, the groups in order, the
/// comparison and the table's columns.
struct Study {
    tracks: Vec<QuickSignalTrack>,
    left_out: Vec<String>,
    levels: Vec<String>,
    comparison: QuickComparison,
    columns: [String; 4],
    cutoffs: QuickCutoffs,
}

impl Study {
    fn settings(&self, colours: QuickColours) -> QuickSettings {
        QuickSettings {
            gene: Some(self.columns[0].clone()),
            fc: Some(self.columns[1].clone()),
            padj: Some(self.columns[2].clone()),
            label: Some(self.columns[3].clone()),
            comparison: Some(self.comparison.clone()),
            cutoffs: self.cutoffs,
            group_levels: self.levels.clone(),
            regions: true,
            colours: Some(colours),
            ..Default::default()
        }
    }

    fn view(&self, colours: QuickColours, place: SignalPlace, every: bool) -> QuickRequest {
        let mut settings = self.settings(colours);
        settings.figure = Some(QuickFigure {
            every_sample: Some(every),
            ..Default::default()
        });
        settings.signal = Some(Box::new(QuickSignal {
            name: place.chromosome.clone(),
            place: Some(place),
            tracks: self.tracks.clone(),
            left_out: self.left_out.clone(),
            genome: "GRCh38".into(),
            columns_in_facts: true,
            ..Default::default()
        }));
        QuickRequest::Plot {
            plot: QuickPlot::SignalView,
            table: "results".into(),
            settings: Box::new(settings),
            output: None,
        }
    }

    fn top(&self, colours: QuickColours, regions: u32) -> QuickRequest {
        let mut settings = self.settings(colours);
        settings.signal = Some(Box::new(QuickSignal {
            tracks: self.tracks.clone(),
            left_out: self.left_out.clone(),
            regions: Some(regions),
            ..Default::default()
        }));
        QuickRequest::Plot {
            plot: QuickPlot::SignalTop,
            table: "results".into(),
            settings: Box::new(settings),
            output: None,
        }
    }

    /// The Signal's list of changed regions, biggest change first.
    fn listed(&self, results: &Path) -> Vec<sandhill_proto::SignalChange> {
        let text = std::fs::read_to_string(results).unwrap();
        let columns = changed::Columns {
            id: self.columns[0].clone(),
            fold: Some(self.columns[1].clone()),
            padj: Some(self.columns[2].clone()),
            gene: self.columns[3].clone(),
        };
        let cutoffs = changed::Cutoffs {
            padj: self.cutoffs.padj,
            lfc: self.cutoffs.lfc,
        };
        let changed = changed::Changed::parse(&text, &columns, cutoffs).unwrap();
        changed
            .list(SignalChangeFilter::All, SignalChangeOrder::Biggest)
            .iter()
            .map(|&at| changed.rows[at as usize].clone())
            .collect()
    }
}

/// What one comparison of a figure with the tab found.
#[derive(Default, Debug)]
struct Compared {
    columns: usize,
    rows: usize,
    largest_difference: f64,
    tops: Vec<(f64, f64)>,
}

/// One drawn view's facts against the tab's own columns, rows, scale and
/// colours; panics with the place on any difference.
fn compare_view(
    study: &Study,
    place: &SignalPlace,
    every: bool,
    colours: &QuickColours,
    facts: &Value,
    length: u32,
    compared: &mut Compared,
) {
    let said = format!(
        "{}:{}-{} at {} ({})",
        place.chromosome,
        place.start,
        place.end,
        place.detail,
        if every { "every sample" } else { "groups" }
    );
    let (rows, groups) = tab_rows(&study.tracks, &study.left_out, &study.levels, every);
    let drawn = facts["rows"].as_array().unwrap();
    assert_eq!(drawn.len(), rows.len(), "{said}: rows");
    let mut highest = 0.0f64;
    for (row, fig) in rows.iter().zip(drawn) {
        assert_eq!(fig["name"].as_str(), Some(row.name.as_str()), "{said}");
        // The row's colour is the tab's for its group.
        let at = groups.iter().position(|g| g == &row.group).unwrap();
        let colour = colours
            .group(&row.group, at, groups.len())
            .to_ascii_uppercase();
        let drew = fig["colour"].as_str().unwrap().to_ascii_uppercase();
        assert_eq!(&drew[..7], colour, "{said}: {}'s colour", row.name);
        let tab = tab_columns(
            &row.paths,
            &place.chromosome,
            place.start,
            place.end,
            place.detail,
            length,
        );
        let means = fig["means"].as_array().unwrap();
        assert_eq!(means.len(), tab.len(), "{said}: {}'s columns", row.name);
        for ((_, _, tab), fig) in tab.iter().zip(means) {
            match fig.as_f64() {
                None => assert!(tab.is_nan(), "{said}: {} empty in R only", row.name),
                Some(fig) => {
                    assert!(!tab.is_nan(), "{said}: {} empty in the tab only", row.name);
                    let tab = f64::from(*tab);
                    let difference = (fig - tab).abs() / tab.abs().max(1e-6);
                    compared.largest_difference = compared.largest_difference.max(difference);
                    assert!(
                        difference < 1e-5,
                        "{said}: {} drew {fig}, the tab {tab}",
                        row.name
                    );
                    if !row.faint {
                        highest = highest.max(tab);
                    }
                }
            }
        }
        compared.columns += tab.len();
        compared.rows += 1;
    }
    let tab_top = signal_scale_top(highest);
    let fig_top = facts["top"].as_f64().unwrap();
    assert_eq!(fig_top, tab_top, "{said}: the scale's top");
    compared.tops.push((fig_top, tab_top));
}

/// The top picture's regions against the Signal's list, each in the tab's
/// view of it.
fn compare_top(
    study: &Study,
    results: &Path,
    facts: &Value,
    regions: usize,
    length: &dyn Fn(&str) -> u32,
) {
    let listed = study.listed(results);
    let drawn = facts["regions"].as_array().unwrap();
    assert_eq!(drawn.len(), regions.min(listed.len()));
    for (fig, row) in drawn.iter().zip(&listed) {
        assert_eq!(fig["id"].as_str(), Some(row.id.as_str()));
        let (start, width) =
            signal_region_view(row.start, row.end, f64::from(length(&row.chromosome)));
        assert_eq!(fig["start"].as_f64(), Some(start), "{}", row.id);
        assert_eq!(fig["end"].as_f64(), Some(start + width), "{}", row.id);
    }
}

/// A chromosome's length, from a track's header.
fn length_of(path: &str, chromosome: &str) -> u32 {
    let reader = bigtools::BigWigRead::open_file(path).unwrap();
    reader
        .chroms()
        .iter()
        .find(|c| c.name == chromosome)
        .map(|c| c.length)
        .unwrap()
}

#[test]
fn signal_figure_agrees_with_the_tab() {
    let Some(rscript) = rscript() else {
        eprintln!(
            "skipping the Signal's figures: R is needed (SANDHILL_TEST_RSCRIPT or /opt/homebrew/bin/Rscript)"
        );
        return;
    };
    let track = fixtures()
        .join("k562-chrX-48-50Mb.bigWig")
        .to_string_lossy()
        .into_owned();
    // One human track, standing for each kind of row: a group with its
    // own track, and a group made from its samples, one left out.
    let tracks = vec![
        QuickSignalTrack {
            group: "Vehicle".into(),
            sample: Some("Vehicle_1".into()),
            path: track.clone(),
            control: None,
            scale: None,
        },
        QuickSignalTrack {
            group: "Vehicle".into(),
            sample: Some("Vehicle_2".into()),
            path: track.clone(),
            control: None,
            scale: None,
        },
        QuickSignalTrack {
            group: "R1881".into(),
            sample: None,
            path: track.clone(),
            control: None,
            scale: None,
        },
        QuickSignalTrack {
            group: "R1881".into(),
            sample: Some("R1881_1".into()),
            path: track.clone(),
            control: None,
            scale: None,
        },
    ];
    let study = Study {
        tracks,
        left_out: vec!["Vehicle_2".into()],
        levels: vec!["Vehicle".into(), "R1881".into()],
        comparison: QuickComparison {
            higher: "R1881".into(),
            lower: "Vehicle".into(),
        },
        columns: [
            "region".into(),
            "log2FoldChange".into(),
            "padj".into(),
            "nearest_gene".into(),
        ],
        cutoffs: QuickCutoffs {
            padj: 0.05,
            lfc: 1.0,
        },
    };
    let dir = tempfile::tempdir().unwrap();
    // Made-up changed regions over GATA1's two million bases, two with the
    // same fold to check the order's tie (the smaller adjusted p first).
    std::fs::write(
        dir.path().join("results.csv"),
        "region,log2FoldChange,padj,nearest_gene\n\
         chrX:48786001-48786800,3.2,1e-10,GATA1\n\
         chrX:48783001-48783500,-2.5,1e-6,HDAC6\n\
         chrX:48795001-48795600,2.5,1e-8,GLOD5\n\
         chrX:48900001-48900500,0.2,0.9,PQBP1\n\
         chrX:49000001-49000400,4.0,1e-3,PLP2\n\
         chrX:48800001-48800300,-1.5,1e-3,ERAS\n\
         chrX:48850001-48850300,1.8,0.2,\n\
         chrX:49900001-49900800,-1.2,1e-4,CCNB3\n",
    )
    .unwrap();
    let length = length_of(&track, "chrX");
    // Three views the tab can show: GATA1 (44 kb), 2 kb base by base, and
    // 600 kb, each at the detail of a 1360-point track area.
    let places: Vec<SignalPlace> = [
        (48_762_000u32, 48_806_000u32),
        (48_786_000, 48_788_000),
        (48_500_000, 49_100_000),
    ]
    .into_iter()
    .map(|(start, end)| SignalPlace {
        chromosome: "chrX".into(),
        start,
        end,
        detail: signal_detail(f64::from(end - start) / TAB_POINTS),
    })
    .collect();
    let mut requests = Vec::new();
    let mut asked = Vec::new();
    for colours in [QuickColours::sandhill(), QuickColours::colour_blind()] {
        for place in &places {
            for every in [false, true] {
                requests.push((
                    format!("view-{}", requests.len()),
                    study.view(colours.clone(), place.clone(), every),
                ));
                asked.push((colours.clone(), place.clone(), every));
            }
        }
    }
    requests.push(("top".into(), study.top(QuickColours::colour_blind(), 6)));
    let Some(results) = run_in_r(&rscript, dir.path(), &requests) else {
        return;
    };
    let mut compared = Compared::default();
    for ((colours, place, every), result) in asked.iter().zip(&results) {
        compare_view(
            &study,
            place,
            *every,
            colours,
            &result["facts"],
            length,
            &mut compared,
        );
    }
    assert!(compared.columns > 10_000, "{compared:?}");
    // The picture's regions: the list's first six, ties by adjusted p.
    let top = &results.last().unwrap()["facts"];
    compare_top(&study, &dir.path().join("results.csv"), top, 6, &|_| length);
    let ids: Vec<&str> = top["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "chrX:49000001-49000400",
            "chrX:48786001-48786800",
            "chrX:48795001-48795600",
            "chrX:48783001-48783500",
            "chrX:48800001-48800300",
            "chrX:49900001-49900800",
        ]
    );
    // Colour-blind safe: Okabe and Ito's blue and vermillion, the tab's.
    assert_eq!(
        top["colours"],
        json!([
            QuickColours::colour_blind().group("Vehicle", 0, 2),
            QuickColours::colour_blind().group("R1881", 1, 2)
        ])
    );
    for name in ["view-0", "top"] {
        let picture = dir
            .path()
            .join(format!("figures/find-changed-regions-{name}.png"));
        assert!(picture.is_file(), "{}", picture.display());
    }
}

/// The plan's check on real tracks (phase 3): at the most changed regions,
/// each in the tab's view at a 1360-point track area, in Groups and Every
/// sample, with Sandhill's colours and Colour-blind safe, the figure's
/// heights and scale are the tab's.
#[test]
#[ignore]
fn signal_figure_trial() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is needed"));
    let dir = PathBuf::from(var("SANDHILL_SIGNAL_FIGURE"));
    let tracks: Vec<QuickSignalTrack> =
        std::fs::read_to_string(var("SANDHILL_SIGNAL_FIGURE_TRACKS"))
            .unwrap()
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|line| {
                let parts: Vec<&str> = line.split('\t').collect();
                QuickSignalTrack {
                    group: parts[0].into(),
                    sample: (!parts[1].is_empty()).then(|| parts[1].into()),
                    path: parts[2].into(),
                    control: None,
                    scale: None,
                }
            })
            .collect();
    let levels: Vec<String> = var("SANDHILL_SIGNAL_FIGURE_GROUPS")
        .split(',')
        .map(str::to_owned)
        .collect();
    let columns: Vec<String> = std::env::var("SANDHILL_SIGNAL_FIGURE_COLUMNS")
        .unwrap_or_else(|_| "region,log2FoldChange,padj,nearest_gene".into())
        .split(',')
        .map(str::to_owned)
        .collect();
    let places: usize = std::env::var("SANDHILL_SIGNAL_FIGURE_PLACES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(20);
    let rscript = PathBuf::from(var("SANDHILL_SIGNAL_FIGURE_RSCRIPT"));
    std::fs::copy(
        var("SANDHILL_SIGNAL_FIGURE_RESULTS"),
        dir.join("results.csv"),
    )
    .unwrap();
    let study = Study {
        tracks,
        left_out: Vec::new(),
        comparison: QuickComparison {
            lower: levels[0].clone(),
            higher: levels[1].clone(),
        },
        levels,
        columns: [
            columns[0].clone(),
            columns[1].clone(),
            columns[2].clone(),
            columns[3].clone(),
        ],
        cutoffs: QuickCutoffs {
            padj: 0.05,
            lfc: 1.0,
        },
    };
    let listed = study.listed(&dir.join("results.csv"));
    let mut lengths: HashMap<String, u32> = HashMap::new();
    let first = study.tracks[0].path.clone();
    let mut length = |chromosome: &str| -> u32 {
        *lengths
            .entry(chromosome.to_owned())
            .or_insert_with(|| length_of(&first, chromosome))
    };
    let mut requests = Vec::new();
    let mut asked = Vec::new();
    for row in listed.iter().take(places) {
        let (start, width) =
            signal_region_view(row.start, row.end, f64::from(length(&row.chromosome)));
        // The tab's window rounded outward to whole bases, as Save as
        // Figure records it.
        let place = SignalPlace {
            chromosome: row.chromosome.clone(),
            start: start.floor() as u32,
            end: (start + width).ceil() as u32,
            detail: signal_detail(width / TAB_POINTS),
        };
        for colours in [QuickColours::sandhill(), QuickColours::colour_blind()] {
            for every in [false, true] {
                requests.push((
                    format!("view-{}", requests.len()),
                    study.view(colours.clone(), place.clone(), every),
                ));
                asked.push((colours.clone(), place.clone(), every, row.id.clone()));
            }
        }
    }
    requests.push(("top".into(), study.top(QuickColours::sandhill(), 6)));
    let results = run_in_r(&rscript, &dir, &requests).expect("R has the figures' packages");
    let mut compared = Compared::default();
    let mut lines = Vec::new();
    for ((colours, place, every, id), result) in asked.iter().zip(&results) {
        let length = length(&place.chromosome);
        let before = compared.columns;
        compare_view(
            &study,
            place,
            *every,
            colours,
            &result["facts"],
            length,
            &mut compared,
        );
        lines.push(format!(
            "{id}\t{}\t{:?}\t{}\t{}\ttop {}",
            if *every { "every sample" } else { "groups" },
            colours.scheme,
            place.detail,
            compared.columns - before,
            result["facts"]["top"]
        ));
    }
    let top = &results.last().unwrap()["facts"];
    compare_top(&study, &dir.join("results.csv"), top, 6, &|c| {
        length_of(&first, c)
    });
    let report = format!(
        "places {}\nviews {}\nrows {}\ncolumns {}\nlargest relative difference {:e}\ntops equal {} of {}\n{}\n",
        places.min(listed.len()),
        asked.len(),
        compared.rows,
        compared.columns,
        compared.largest_difference,
        compared.tops.iter().filter(|(a, b)| a == b).count(),
        compared.tops.len(),
        lines.join("\n")
    );
    std::fs::write(dir.join("report.txt"), &report).unwrap();
    println!("{report}");
}

/// Genes of every length on either strand, in views from 300 bases to the
/// tab's far view, in Groups and Every sample. A figure stopped at a gene
/// of which less than a sixtieth of the view showed (FKBP5's 218 kb).
#[test]
fn signal_figures_draw_genes_of_every_length() {
    let Some(rscript) = rscript() else {
        eprintln!("skipping the Signal's genes: R is needed");
        return;
    };
    let track = fixtures()
        .join("k562-chrX-48-50Mb.bigWig")
        .to_string_lossy()
        .into_owned();
    let tracks =
        [("Vehicle", "Vehicle_1"), ("R1881", "R1881_1")].map(|(group, sample)| QuickSignalTrack {
            group: group.into(),
            sample: Some(sample.into()),
            path: track.clone(),
            control: None,
            scale: None,
        });
    let study = Study {
        tracks: tracks.to_vec(),
        left_out: Vec::new(),
        levels: vec!["Vehicle".into(), "R1881".into()],
        comparison: QuickComparison {
            higher: "R1881".into(),
            lower: "Vehicle".into(),
        },
        columns: ["region", "log2FoldChange", "padj", "nearest_gene"].map(String::from),
        cutoffs: QuickCutoffs {
            padj: 0.05,
            lfc: 1.0,
        },
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("results.csv"),
        "region,log2FoldChange,padj,nearest_gene\n\
         chrX:48786001-48786800,3.2,1e-10,GATA1\n",
    )
    .unwrap();
    // Made-up genes, one after another and out over both edges of the view.
    let genes = |start: u32, end: u32| -> Vec<SignalGene> {
        let width = f64::from(end - start);
        let part = |share: f64| (width * share) as u32;
        let shares = [
            (-0.2, 0.21),
            (0.02, 1e-6),
            (0.05, 1e-3),
            (0.1, 1.0 / 61.0),
            (0.2, 1.0 / 59.0),
            (0.3, 0.2),
            (0.55, 0.01),
            (0.995, 0.4),
        ];
        let made = shares.iter().enumerate().flat_map(|(at, &(from, long))| {
            ["+", "-", "."].map(|strand| {
                let from = (f64::from(start) + width * from) as u32;
                let to = from + part(long).max(1);
                SignalGene {
                    name: format!("MADE{at}{strand}"),
                    id: format!("ENSG0000000000{at}"),
                    kind: "protein_coding".into(),
                    start: from,
                    end: to,
                    strand: strand.into(),
                    exons: vec![(from, to)],
                    coding: (to - from > 3).then_some((from + 1, to - 1)),
                }
            })
        });
        made.collect()
    };
    let mut requests = Vec::new();
    for width in [300u32, 5_000, 44_000, 218_000, 1_900_000, 2_100_000] {
        for every in [false, true] {
            let (start, end) = (48_000_000, 48_000_000 + width);
            let place = SignalPlace {
                chromosome: "chrX".into(),
                start,
                end,
                detail: signal_detail(f64::from(width) / TAB_POINTS),
            };
            let mut request = study.view(QuickColours::sandhill(), place, every);
            if let QuickRequest::Plot { settings, .. } = &mut request {
                settings.signal.as_mut().unwrap().genes = genes(start, end);
            }
            requests.push((format!("genes-{width}-{every}"), request));
        }
    }
    if run_in_r(&rscript, dir.path(), &requests).is_none() {
        return;
    }
    for (name, _) in &requests {
        let picture = (dir.path()).join(format!("figures/find-changed-regions-{name}.png"));
        assert!(picture.is_file(), "{}", picture.display());
    }
}

/// The arrowheads along a gene, in 20,000 made-up genes and views: on its
/// drawn line, pointing the way it reads, a thirtieth of the view apart as
/// they always were, and one in the middle of a line too short for that.
#[test]
fn a_genes_arrowheads_lie_on_its_line_the_way_it_reads() {
    let Some(rscript) = rscript() else {
        eprintln!("skipping the Signal's arrowheads: R is needed");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("quick.R"),
        sandhill_daemon::quick::run::SCRIPT,
    )
    .unwrap();
    let code = r#"
source("quick.R")
heads <- environment(sandhill_quick)$signal_heads
set.seed(5)
short <- 0L
for (i in seq_len(20000L)) {
  width <- floor(10^runif(1, 1, 8.39))
  start <- floor(runif(1, 0, 2.5e8 - width))
  # What shows of the gene: any length up to the view's, at any place.
  length <- max(1, floor(width * 10^runif(1, -7, 0)))
  from <- start + floor(runif(1, 0, width - length + 1))
  to <- from + length
  strand <- c("+", "-")[1L + i %% 2L]
  h <- heads(from, to, width, strand)
  step <- width / 30
  stopifnot(nrow(h) >= 1L, all(is.finite(h$x)), all(h$xend >= from), all(h$xend <= to),
            all(sign(h$xend - h$x) == if (strand == "+") 1 else -1))
  before <- tryCatch(seq(from + step / 2, to, by = step), error = function(e) NULL)
  if (is.null(before)) {
    short <- short + 1L
    stopifnot(to - from < step / 2, identical(h$xend, (from + to) / 2))
  } else {
    way <- if (strand == "+") 1 else -1
    stopifnot(identical(h$xend, before), identical(h$x, before - way * width * 1e-4))
  }
}
stopifnot(short > 5000L, short < 15000L)
# The very edge between the two, and a gene with no strand.
stopifnot(identical(heads(100, 105, 300, "+")$xend, 105), identical(heads(100, 104, 300, "-")$xend, 102),
          is.null(heads(100, 200, 300, ".")))
cat("DONE\n")
"#;
    std::fs::write(dir.path().join("heads.R"), code).unwrap();
    let out = Command::new(rscript)
        .args(["--vanilla", "heads.R"])
        .current_dir(dir.path())
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("DONE"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// ChIP-seq's controls in the Signal's figures (`docs/design/chip-cut-plan.md`,
/// section 11): a control is never in its group's mean, is drawn grey under
/// its group, and the scale is fitted to the samples. The control is the
/// fixture's track at a quarter of its height, made with rtracklayer.
#[test]
fn signal_figures_keep_chipseqs_control_out_of_the_mean_and_grey() {
    let Some(rscript) = rscript() else {
        eprintln!("skipping the Signal's controls: R is needed");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let track = fixtures().join("k562-chrX-48-50Mb.bigWig");
    let control = dir.path().join("control.bigWig");
    let made = Command::new(&rscript)
        .args(["--vanilla", "-e"])
        .arg(format!(
            "if (!requireNamespace('rtracklayer', quietly = TRUE)) quit(status = 0); \
             x <- rtracklayer::import({:?}); x$score <- x$score / 4; \
             rtracklayer::export.bw(x, {:?})",
            track.to_string_lossy(),
            control.to_string_lossy()
        ))
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .output()
        .unwrap();
    if !control.is_file() {
        eprintln!(
            "skipping the Signal's controls: R couldn't make the control ({})",
            String::from_utf8_lossy(&made.stderr)
        );
        return;
    }
    let track = track.to_string_lossy().into_owned();
    let tracks = vec![
        QuickSignalTrack {
            group: "Vehicle".into(),
            sample: Some("Vehicle_AR_1".into()),
            path: track.clone(),
            control: None,
            scale: None,
        },
        QuickSignalTrack {
            group: "R1881".into(),
            sample: Some("R1881_AR_1".into()),
            path: track.clone(),
            control: None,
            scale: None,
        },
        QuickSignalTrack {
            group: "R1881".into(),
            sample: Some("R1881_input_1".into()),
            path: control.to_string_lossy().into_owned(),
            control: Some(sandhill_proto::ChipControlKind::InputDna),
            scale: None,
        },
    ];
    let study = Study {
        tracks,
        left_out: Vec::new(),
        levels: vec!["Vehicle".into(), "R1881".into()],
        comparison: QuickComparison {
            higher: "R1881".into(),
            lower: "Vehicle".into(),
        },
        columns: [
            "region".into(),
            "log2FoldChange".into(),
            "padj".into(),
            "nearest_gene".into(),
        ],
        cutoffs: QuickCutoffs {
            padj: 0.05,
            lfc: 1.0,
        },
    };
    std::fs::write(
        dir.path().join("results.csv"),
        "region,log2FoldChange,padj,nearest_gene\n\
         chrX:48786001-48786800,3.2,1e-10,GATA1\n\
         chrX:48783001-48783500,-2.5,1e-6,HDAC6\n",
    )
    .unwrap();
    let place = SignalPlace {
        chromosome: "chrX".into(),
        start: 48_762_000,
        end: 48_806_000,
        detail: signal_detail(44_000.0 / TAB_POINTS),
    };
    let mut chip_view = study.view(QuickColours::sandhill(), place.clone(), true);
    let mut chip_top = study.top(QuickColours::sandhill(), 2);
    for request in [&mut chip_view, &mut chip_top] {
        if let QuickRequest::Plot { settings, .. } = request {
            settings.chip = true;
        }
    }
    let Some(results) = run_in_r(
        &rscript,
        dir.path(),
        &[("view".into(), chip_view), ("top".into(), chip_top)],
    ) else {
        return;
    };
    let rows = results[0]["facts"]["rows"].as_array().unwrap();
    let names: Vec<&str> = rows.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "Vehicle",
            "Vehicle_AR_1",
            "R1881",
            "R1881_AR_1",
            "R1881 input",
            "R1881_input_1"
        ]
    );
    let means = |at: usize| -> Vec<f64> {
        rows[at]["means"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap_or(f64::NAN))
            .collect()
    };
    // R1881's mean is its one sample's, not pulled down by its input.
    let (vehicle, r1881, input) = (means(0), means(2), means(4));
    let close =
        |a: f64, b: f64| (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-6 * a.abs().max(1.0);
    assert!(vehicle.iter().zip(&r1881).all(|(a, b)| close(*a, *b)));
    assert!(
        r1881
            .iter()
            .zip(&input)
            .filter(|(a, _)| a.is_finite() && **a > 0.0)
            .all(|(a, b)| close(*a / 4.0, *b)),
        "the input row is the control's own track"
    );
    for at in [4, 5] {
        assert_eq!(rows[at]["colour"], "#8c8c8c", "{}", rows[at]);
    }
    // The scale is the samples': their highest column, not the control's.
    let highest = results[0]["facts"]["highest"].as_f64().unwrap();
    let samples_highest = r1881
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0, f64::max);
    assert!(
        close(highest, samples_highest),
        "{highest} {samples_highest}"
    );
    let groups: Vec<&str> = results[1]["facts"]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g.as_str().unwrap())
        .collect();
    assert_eq!(groups, ["Vehicle", "R1881", "R1881 input"]);
}
