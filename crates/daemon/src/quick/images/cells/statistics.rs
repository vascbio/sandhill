use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use sandhill_proto::*;
use serde_json::{Value, json};

use super::super::areas;
use super::*;
use crate::quick::{guided, own_lock};

// quick.R with the statistics engine (stats.R) the image Guide's tests
// and SuperPlots now come from (phase 2, Q1073).
const QUICK: &str = crate::quick::run::SCRIPT;
const IMAGE_R: &str = include_str!("../../../../assets/quick/images/compare.R");
/// What `Rscript` runs, with Sandhill's own code in a file beside it. R
/// reads the script it runs line by line, starting an unfinished function
/// again at every line, which took it over a minute for that code;
/// `source` reads a file in one go (Juanjose, 2026-12-22). Before it comes
/// [`crate::startup::R_CHARACTERS`]: a server may set no language.
const R_DRIVER: &str = r#"
args <- commandArgs(trailingOnly = TRUE)
source(args[[3L]], keep.source = FALSE)
if (!requireNamespace("jsonlite", quietly = TRUE)) stop("Install jsonlite for comparisons.")
request <- jsonlite::fromJSON(args[[1L]], simplifyVector = FALSE)
result <- sandhill_quick(request)
jsonlite::write_json(result, args[[2L]], auto_unbox = TRUE, null = "null", na = "null", digits = NA)
"#;

fn figures_folder(project: &Path) -> Result<PathBuf> {
    let results = project.join("results");
    temp_files(&results)?;
    let folder = results.join("figures");
    temp_files(&folder)?;
    Ok(folder)
}

fn publish_figures(folder: &Path, figures: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let file = entry.file_name().to_string_lossy().into_owned();
        ensure!(
            entry.file_type()?.is_file()
                && file
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)),
            "Unexpected figure filename."
        );
        let destination = figures.join(&file);
        ensure!(
            destination.symlink_metadata().is_err(),
            "A figure already has this name."
        );
        fs::rename(entry.path(), destination)?;
        names.push(format!("results/figures/{file}"));
    }
    names.sort_unstable();
    Ok(names)
}

fn as_figure(file: String, label: String) -> GuidedFigure {
    GuidedFigure {
        file,
        label,
        plot: None,
        table: None,
    }
}

fn published_figures(entries: &Value, files: &[String]) -> Result<Vec<GuidedFigure>> {
    Ok(entries
        .as_array()
        .context("R didn't return the figures.")?
        .iter()
        .filter_map(|entry| {
            Some(as_figure(
                format!("results/figures/{}", entry["file"].as_str()?),
                entry["label"].as_str()?.into(),
            ))
        })
        .filter(|figure| files.contains(&figure.file))
        .collect())
}

fn table_path(project: &Path, positive: &GuidedStep, key: &str) -> Result<PathBuf> {
    checked_path(
        project,
        positive.facts[key]
            .as_str()
            .context("The cell table is missing.")?,
    )
}

fn comparison_options(analysis: &GuidedAnalysis) -> Result<Vec<Value>> {
    ensure!(
        ready(analysis, POSITIVE) || areas::ready(analysis),
        "Confirm Positive cells or measure Positive areas before comparing groups."
    );
    let state = imaging(analysis);
    let empty = Vec::new();
    let thresholds = if ready(analysis, POSITIVE) {
        analysis.steps[POSITIVE].facts["thresholds"]
            .as_array()
            .context("No saved thresholds.")?
    } else {
        &empty
    };
    let option = |id: String, label: String, selected: bool, reason: Option<String>| json!({"id":id,"label":label,"selected":selected,"requires_confirmation":reason.is_some(),"reason":reason});
    if analysis.kind == GuidedKind::Brightfield {
        return Ok(vec![
            option(
                "positive_1".into(),
                "DAB-positive nuclei".into(),
                true,
                None,
            ),
            option("h_score".into(), "H-score".into(), true, None),
        ]);
    }
    let mut options = Vec::new();
    for threshold in thresholds {
        let channel = threshold["channel"]
            .as_u64()
            .context("Invalid marker channel.")?;
        let marker = threshold["marker"].as_str().unwrap_or("Marker");
        options.push(option(
            format!("positive_{channel}"),
            format!("{marker}-positive share"),
            true,
            None,
        ));
    }
    if ready(analysis, POSITIVE) && !analysis.steps[POSITIVE].facts["double_positive"].is_null() {
        options.push(option(
            "double_positive".into(),
            "Double-positive share".into(),
            true,
            None,
        ));
    }
    for threshold in thresholds {
        let channel = threshold["channel"]
            .as_u64()
            .context("Invalid marker channel.")?;
        let marker = threshold["marker"].as_str().unwrap_or("Marker");
        let reasons = state
            .quality
            .iter()
            .flat_map(|quality| &quality.settings_by_group)
            .filter(|change| {
                change.differs_by_group && change.channel.is_none_or(|c| u64::from(c) == channel)
            })
            .map(|change| {
                format!(
                    "{} ({})",
                    change.setting,
                    change
                        .values
                        .iter()
                        .map(|(group, values)| format!(
                            "{group}: {}",
                            values.keys().cloned().collect::<Vec<_>>().join(", ")
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
            .collect::<Vec<_>>();
        let reason = (!reasons.is_empty()).then(|| {
            format!(
                "Microscope settings differed between groups. {}.",
                reasons.join(". ")
            )
        });
        options.push(option(
            format!("brightness_{channel}"),
            format!("{marker} brightness among positive cells"),
            false,
            reason,
        ));
    }
    if ready(analysis, POSITIVE) {
        options.extend([
            option(
                "cell_count".into(),
                "Cells counted".into(),
                thresholds.is_empty(),
                None,
            ),
            option("cell_area".into(), "Cell area (µm²)".into(), false, None),
            option(
                "cell_roundness".into(),
                "Cell roundness".into(),
                false,
                None,
            ),
        ]);
    }
    if areas::ready(analysis) {
        options.extend(
            analysis.steps[areas::STEP].facts["measures"]
                .as_array()
                .context("No saved area measures.")?
                .iter()
                .cloned(),
        );
    }
    for option in &mut options {
        let id = option["id"].as_str().unwrap_or_default();
        let channels = measure_channels(analysis, id);
        option["acquisition_warning"] = json!(acquisition_warning(imaging(analysis), &channels));
    }
    if !options.iter().any(|row| row["selected"] == true)
        && let Some(first) = options.first_mut()
    {
        first["selected"] = json!(true);
    }
    Ok(options)
}

fn measure_channels(analysis: &GuidedAnalysis, id: &str) -> Vec<u32> {
    if id == "double_positive" {
        return analysis.steps[POSITIVE].facts["double_positive"]["channels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_u64().map(|i| i as u32))
            .collect();
    }
    let Some((prefix, channel)) = id.rsplit_once('_') else {
        return Vec::new();
    };
    if !matches!(
        prefix,
        "positive"
            | "brightness"
            | "area_fraction"
            | "positive_area"
            | "vessel_edge_excluded"
            | "vessel_count"
            | "vessel_density"
            | "vessel_size"
            | "vessel_diameter"
            | "vessel_width"
            | "vessel_lumen"
            | "vessels_covered"
            | "ring_coverage"
    ) {
        return Vec::new();
    }
    let Ok(channel) = channel.parse() else {
        return Vec::new();
    };
    let mut channels = vec![channel];
    if matches!(prefix, "vessels_covered" | "ring_coverage")
        && let Ok(choices) = areas::choices(analysis)
        && let Some(coverage) = choices
            .iter()
            .find(|choice| choice.channel == channel)
            .and_then(|choice| choice.coverage)
    {
        channels.push(coverage);
    }
    channels
}

fn acquisition_warning(state: &GuidedImaging, channels: &[u32]) -> Option<String> {
    let notes: Vec<_> = state.quality.iter().flat_map(|quality| &quality.settings_by_group)
        .filter(|change| change.differs_by_group &&
            matches!(change.setting.as_str(), "gain" | "exposure") &&
            change.channel.is_some_and(|c| channels.contains(&c)))
        .filter_map(|change| {
            let name = &state.channel_map.get(change.channel? as usize)?.marker;
            Some(format!("{name}’s detector {} followed the groups. A shared threshold can give different results because of acquisition.",
                change.setting))
        }).collect();
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn region_groups(
    analysis: &GuidedAnalysis,
) -> Result<BTreeMap<String, BTreeMap<String, BTreeSet<String>>>> {
    let state = imaging(analysis);
    let mut groups = BTreeMap::<String, BTreeMap<String, BTreeSet<String>>>::new();
    for region in areas::regions(analysis)?.into_iter().filter(|r| !r.exclude) {
        let field = areas::field(state, &region.field)?;
        if field.exclusion.is_none()
            && field.role == ImageRole::Sample
            && state
                .samples
                .rows
                .iter()
                .any(|row| row.sample == field.sample && row.keep)
        {
            let group = super::super::quality::group(state, field).unwrap_or("All samples");
            groups
                .entry(region.name)
                .or_default()
                .entry(group.into())
                .or_default()
                .insert(field.sample.clone());
        }
    }
    Ok(groups)
}

pub(crate) fn comparison_plan(project: &Path, expected: u64) -> Result<Value> {
    let analysis = read(project)?;
    revision(&analysis, expected)?;
    let defaults = ImageComparison::default();
    Ok(
        json!({"measures":comparison_options(&analysis)?, "region_groups":region_groups(&analysis)?,
        "defaults":{"adjustment":defaults.adjustment,"min_fields":defaults.min_fields,"min_cells":defaults.min_cells},
        "r_packages":["ggplot2","PubOmixR"], "mixed_model_packages":["nlme"],
        "mixed_model_missing": missing_r_packages(project, &["nlme"])}),
    )
}

/// Which of `packages` this analysis's R lacks (phase 5 of the
/// statistics plan: "Needs the Statistics kit" beside the mixed model);
/// `None` when R could not be asked.
fn missing_r_packages(project: &Path, packages: &[&str]) -> Option<Vec<String>> {
    let script =
        crate::jobs::project_rscript(project).or_else(|| crate::agents::find("Rscript"))?;
    let names = packages
        .iter()
        .map(|p| format!("'{p}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut command = Command::new(script);
    command
        .current_dir(project)
        .args(["--no-save", "--no-restore", "--no-site-file", "-e"])
        .arg(format!(
            "x <- c({names}); cat(x[!vapply(x, requireNamespace, logical(1), quietly = TRUE)], sep = '\\n')"
        ))
        .envs(crate::preview::env(project));
    let out = command.output().ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

fn selected_measures(comparison: &ImageComparison, options: &[Value]) -> Result<Vec<String>> {
    let requested = comparison.measures.clone().unwrap_or_else(|| {
        options
            .iter()
            .filter(|row| row["selected"] == true)
            .filter_map(|row| row["id"].as_str().map(str::to_owned))
            .collect()
    });
    ensure!(
        !requested.is_empty() && requested.iter().collect::<HashSet<_>>().len() == requested.len(),
        "Choose at least one different measure to compare."
    );
    for id in &requested {
        let option = options
            .iter()
            .find(|row| row["id"] == id.as_str())
            .context("Unknown measure.")?;
        ensure!(
            option["requires_confirmation"] != true || comparison.test_anyway.contains(id),
            "Confirm Test Anyway for {}. {}",
            option["label"].as_str().unwrap_or(id),
            option["reason"].as_str().unwrap_or_default()
        );
    }
    Ok(requested)
}

pub(super) fn validate_comparison(
    analysis: &GuidedAnalysis,
    comparison: &ImageComparison,
) -> Result<()> {
    selected_measures(comparison, &comparison_options(analysis)?)?;
    let regions = region_groups(analysis)?;
    let region_groups = |name: &str| regions.get(name).context("Choose a saved region name.");
    for [a, b] in &comparison.region_pairs {
        let a_groups = region_groups(a)?;
        let b_groups = region_groups(b)?;
        ensure!(
            a != b
                && a_groups.iter().any(|(group, samples)| b_groups
                    .get(group)
                    .is_some_and(|other| samples.intersection(other).next().is_some())),
            "Choose two regions present within the same samples."
        );
    }
    for region in &comparison.within_regions {
        let groups = region_groups(region)?;
        let state = imaging(analysis);
        ensure!(
            state
                .samples
                .rows
                .iter()
                .filter(|row| row.keep && row.usable_fields > 0)
                .all(|row| {
                    let group = state
                        .samples
                        .group_factor
                        .as_ref()
                        .and_then(|f| row.factors.get(f))
                        .map_or("All samples", String::as_str);
                    groups.contains_key(group)
                }),
            "Every group needs this region."
        );
    }
    Ok(())
}

fn design(state: &GuidedImaging, comparison: &mut ImageComparison) -> Result<Vec<Value>> {
    let rows = state
        .samples
        .rows
        .iter()
        .filter(|r| r.keep && r.usable_fields > 0);
    let group_factor = state.samples.group_factor.as_ref();
    let factor = |r: &ImageSample, col: Option<&String>| {
        col.and_then(|name| r.factors.get(name))
            .cloned()
            .unwrap_or_default()
    };
    let mut rows = rows.map(|r| {
        let group = if group_factor.is_some() {
            factor(r, group_factor)
        } else { "All samples".into() };
        json!({"sample":r.sample,"group":group,
            "pair":factor(r, comparison.pair_factor.as_ref()),"second":factor(r, comparison.second_factor.as_ref())})
    }).collect::<Vec<_>>();
    ensure!(
        !rows.is_empty()
            && rows
                .iter()
                .all(|r| r["group"].as_str().is_some_and(|g| !g.trim().is_empty())),
        "Set a group for every sample in use."
    );
    // `compare.R` takes the groups in the samples' order, and the first as
    // the control: a sample left out gives its group's place to no other.
    let order = state.groups();
    let mut sent: Vec<&str> = Vec::new();
    for group in rows.iter().filter_map(|row| row["group"].as_str()) {
        if !sent.contains(&group) {
            sent.push(group);
        }
    }
    if sent != order {
        rows.sort_by_key(|row| order.iter().position(|g| Some(*g) == row["group"].as_str()));
    }
    let groups: BTreeSet<_> = rows
        .iter()
        .filter_map(|row| row["group"].as_str())
        .collect();
    ensure!(
        comparison
            .reference
            .as_deref()
            .is_none_or(|g| groups.contains(g))
            && comparison
                .pairs
                .iter()
                .all(|[a, b]| a != b && groups.contains(a.as_str()) && groups.contains(b.as_str())),
        "Choose existing groups for the comparisons."
    );
    if comparison.test == ImageGroupTest::Automatic && comparison.pair_factor.is_some() {
        comparison.test = if groups.len() >= 3 {
            ImageGroupTest::Blocked
        } else {
            ImageGroupTest::Paired
        };
    }
    // The rank test runs for any number of groups on the engine (Q1078):
    // Kruskal–Wallis or Friedman's beyond two.
    if comparison.test == ImageGroupTest::Paired {
        ensure!(groups.len() == 2, "This test needs exactly two groups.");
    }
    if comparison.test == ImageGroupTest::Blocked {
        ensure!(
            groups.len() >= 3,
            "The blocked ANOVA needs at least three groups."
        );
    }
    if matches!(
        comparison.test,
        ImageGroupTest::Paired | ImageGroupTest::Blocked
    ) || (comparison.test == ImageGroupTest::RankSum && comparison.pair_factor.is_some())
    {
        ensure!(
            comparison.pair_factor.is_some()
                && comparison.pair_factor.as_ref() != group_factor
                && rows.iter().all(|row| row["pair"] != ""),
            "Choose the sample factor that identifies each matched experiment."
        );
        let mut blocks: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
        for row in &rows {
            let block = row["pair"].as_str().unwrap_or_default();
            let group = row["group"].as_str().unwrap_or_default();
            ensure!(
                blocks.entry(block).or_default().insert(group),
                "Each matched experiment needs one sample per group."
            );
        }
        ensure!(
            blocks.len() >= 2 && blocks.values().all(|seen| seen.len() == groups.len()),
            "Use at least two complete matched experiments."
        );
    }
    if comparison.test == ImageGroupTest::TwoWay {
        let second: HashSet<_> = rows
            .iter()
            .filter_map(|row| row["second"].as_str())
            .collect();
        ensure!(
            second.len() >= 2
                && !second.contains("")
                && comparison.second_factor.as_ref() != group_factor,
            "Choose a separate second factor with at least two levels."
        );
    }
    Ok(rows)
}

fn run_r(record: &Path, project: &Path, request: &Value) -> Result<Value> {
    let script = crate::jobs::project_rscript(project)
        .or_else(|| crate::agents::find("Rscript"))
        .context("Choose R for this analysis before comparing groups.")?;
    let work = tempfile::tempdir()?;
    let source = work.path().join("compare.R");
    fs::write(&source, [crate::startup::R_CHARACTERS, R_DRIVER].concat())?;
    let code = work.path().join("sandhill.R");
    fs::write(&code, [QUICK, IMAGE_R].join("\n"))?;
    let input = work.path().join("request.json");
    fs::write(&input, serde_json::to_vec(request)?)?;
    let output = work.path().join("result.json");
    let mut command = Command::new(script);
    command
        .current_dir(project)
        .args(["--no-save", "--no-restore", "--no-site-file"])
        .arg(&source)
        .arg(input)
        .arg(&output)
        .arg(&code)
        .envs(crate::preview::env(project));
    if let Some(lock) = own_lock::current(record)
        && let Some(wrapped) = lock.wrap(&command, &[], own_lock::Run::Host)
    {
        command = wrapped;
    }
    let result = command.output()?;
    ensure!(
        result.status.success(),
        "R couldn't compare the samples. {}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    Ok(serde_json::from_slice(&fs::read(output)?)?)
}

/// R's request for a comparison, without where it writes (`plots`,
/// `positive_plots`, `area_plots`, `output`, `prefix`), and what it was
/// made from that the record keeps beside R's answer.
struct Request {
    body: Value,
    comparison: ImageComparison,
    rows: Vec<Value>,
    options: Vec<Value>,
    measures: Vec<String>,
    has_cells: bool,
}

fn request(
    record: &Path,
    project: &Path,
    analysis: &GuidedAnalysis,
    comparison: &ImageComparison,
) -> Result<Request> {
    let has_cells = ready(analysis, POSITIVE);
    let positive = &analysis.steps[POSITIVE];
    let area = areas::ready(analysis).then_some(&analysis.steps[areas::STEP].facts);
    let area_path = |key: &str| {
        area.and_then(|row| row[key].as_str())
            .map(|path| checked_path(project, path))
            .transpose()
    };
    let state = imaging(analysis);
    let options = comparison_options(analysis)?;
    let mut comparison = comparison.clone();
    let rows = design(state, &mut comparison)?;
    let no_fields: Vec<_> = state
        .samples
        .rows
        .iter()
        .filter(|row| row.keep && row.usable_fields == 0)
        .map(|row| &row.sample)
        .collect();
    let measures = selected_measures(&comparison, &options)?;
    let labels: BTreeMap<_, _> = options
        .iter()
        .filter_map(|row| Some((row["id"].as_str()?, row["label"].as_str()?)))
        .collect();
    let acquisition: BTreeMap<_, _> = options
        .iter()
        .filter_map(|row| Some((row["id"].as_str()?, row["acquisition_warning"].as_str()?)))
        .collect();
    let (lines, histograms, marker_labels) = if has_cells {
        let lines =
            serde_json::from_value::<Vec<CellThreshold>>(positive.facts["thresholds"].clone())?;
        let histograms = super::suggestions(record, project, analysis, true, &lines)?;
        (lines, histograms, marker_rows(analysis)?)
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };
    let body = json!({"action":"compare_image_groups", "samples":rows, "no_fields":no_fields,
    "comparison":comparison,"measures":measures,"acquisition":acquisition,
    "cells":has_cells.then(|| table_path(project, positive, "cells_table")).transpose()?,
    "fields":has_cells.then(|| table_path(project, positive, "fields_table")).transpose()?,
    "area_fields":area_path("comparison_fields_table")?, "vessels":area_path("vessels_table")?,
    "area_measures":area.map(|a| &a["measures"]), "area_histograms":area.map(|a| &a["histograms"]),
    "area_thresholds":area.map(|a| &a["thresholds"]),
    "histograms":histograms, "thresholds":lines, "double_positive":positive.facts["double_positive"],
    "scatter":has_cells.then(|| &positive.facts["scatter"]), "marker_labels":marker_labels,
    "labels":labels});
    Ok(Request {
        body,
        comparison,
        rows,
        options,
        measures,
        has_cells,
    })
}

/// The SuperPlots with `comparison`'s figure options, drawn into
/// `.sandhill/figure-preview/` only: Options…' Preview (Q1378). R works
/// the comparison out again into a folder of its own there; nothing is
/// published, and the analysis is left as it is. Returns each SuperPlot
/// with its name, its picture relative to the project.
pub(crate) fn preview_superplots(
    record: &Path,
    project: &Path,
    expected: u64,
    comparison: &ImageComparison,
) -> Result<Vec<GuidedFigure>> {
    let _worker = worker_lock(project)?;
    let analysis = read(project)?;
    can_run(
        &analysis,
        &Work::Compare(expected, Box::new(comparison.clone())),
    )?;
    let Request { mut body, .. } = request(record, project, &analysis, comparison)?;
    let folder = crate::quick::figure_options::preview_folder(project)?;
    let scratch = tempfile::Builder::new()
        .prefix(".image-preview-")
        .tempdir_in(&folder)?;
    for key in ["plots", "positive_plots", "area_plots", "output"] {
        let at = scratch.path().join(key);
        fs::create_dir(&at)?;
        body[key] = json!(at);
    }
    body["prefix"] = json!("superplot-preview");
    let result = run_r(record, project, &body)?;
    let mut drawn = Vec::new();
    for entry in result["figures"].as_array().into_iter().flatten() {
        let (Some(file), Some(label)) = (entry["file"].as_str(), entry["label"].as_str()) else {
            continue;
        };
        let from = scratch.path().join("plots").join(file);
        if !file.ends_with(".png") || !from.is_file() {
            continue;
        }
        let name = format!("superplot-{}.png", drawn.len() + 1);
        fs::copy(&from, folder.join(&name))?;
        drawn.push(as_figure(
            format!("{}/{name}", crate::quick::figure_options::PREVIEW),
            label.to_string(),
        ));
    }
    ensure!(!drawn.is_empty(), "R drew no SuperPlot.");
    Ok(drawn)
}

/// The comparison before goes out of date as another starts, and so does the
/// report after it (Juanjose, 2026-12-23): in the record and before the job is
/// there, since it can be stopped, or its program lost, at any moment after,
/// with no window open. Only a run that ends well has a result to show. What
/// the photographs gave stays, and so does the revision, which the job still
/// answers to.
pub(in super::super) fn put_away(project: &Path, expected: u64) -> Result<()> {
    let _guard = record_lock(project)?;
    let mut analysis = read(project)?;
    revision(&analysis, expected)?;
    invalidate(&mut analysis, COMPARE);
    guided::save_record(project, &analysis)
}

pub(in super::super) fn compare(
    record: &Path,
    project: &Path,
    expected: u64,
    comparison: &ImageComparison,
) -> Result<()> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    can_run(
        &analysis,
        &Work::Compare(expected, Box::new(comparison.clone())),
    )?;
    let Request {
        mut body,
        comparison,
        rows,
        options,
        measures,
        has_cells,
    } = request(record, project, &analysis, comparison)?;
    let state = imaging(&analysis);
    // Dunnett's compares each group with this one: the reference, or
    // `compare.R`'s first group in the samples' order.
    let control = comparison
        .reference
        .clone()
        .or_else(|| {
            rows.first()
                .and_then(|r| r["group"].as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "the first group".into());
    let acquisition: BTreeMap<_, _> = options
        .iter()
        .filter_map(|row| Some((row["id"].as_str()?, row["acquisition_warning"].as_str()?)))
        .collect();
    let output = bundle(project, "tables", "image-groups-")?;
    let plots = bundle(project, "figures", ".image-plots-")?;
    let positive_plots = bundle(project, "figures", ".image-positive-plots-")?;
    let area_plots = bundle(project, "figures", ".image-area-plots-")?;
    body["plots"] = json!(plots.path());
    body["positive_plots"] = json!(positive_plots.path());
    body["area_plots"] = json!(area_plots.path());
    body["output"] = json!(output.path());
    body["prefix"] = json!(format!("image-{}", uuid::Uuid::new_v4().simple()));
    let mut result = run_r(record, project, &body)?;
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    let folder = figures_folder(project)?;
    let mut files = publish_figures(plots.path(), &folder)?;
    let positive_files = publish_figures(positive_plots.path(), &folder)?;
    let area_files = publish_figures(area_plots.path(), &folder)?;
    for file in ["samples.csv", "comparisons.csv"] {
        files.push(relative(project, &output.path().join(file))?);
    }
    let prism = output.path().join("prism");
    for entry in fs::read_dir(prism)? {
        files.push(relative(project, &entry?.path())?);
    }
    let figures = published_figures(&result["figures"], &files)?;
    let positive_entries = result
        .as_object_mut()
        .and_then(|result| result.remove("positive_figures"))
        .context("R didn't return the Positive cells figures.")?;
    let positive_figures = published_figures(&positive_entries, &positive_files)?;
    let mut checks: Vec<_> = result["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|text| warning(text.into()))
        .collect();
    for option in &options {
        if option["requires_confirmation"] == true
            && measures.iter().any(|id| option["id"] == id.as_str())
        {
            checks.push(warning(format!(
                "Tested anyway. {}. {}",
                option["label"].as_str().unwrap_or_default(),
                option["reason"].as_str().unwrap_or_default()
            )));
        }
    }
    let bleed = all_bleed(&analysis)?;
    let affected = |pair: &&Value| {
        pair["measures"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|id| measures.iter().any(|measure| id == measure.as_str()))
    };
    let pairs = json!(
        bleed
            .as_array()
            .into_iter()
            .flatten()
            .filter(affected)
            .collect::<Vec<_>>()
    );
    checks.extend(bleed_checks(&pairs));
    for test in result["tests"].as_array_mut().into_iter().flatten() {
        let id = test["source_measure"]
            .as_str()
            .or_else(|| test["measure"].as_str())
            .unwrap_or_default();
        if let Some(note) = acquisition.get(id) {
            let check = warning((*note).into());
            if !checks.contains(&check) {
                checks.push(check);
            }
        }
        let id = json!(id);
        test["bleed_through"] = json!(
            pairs
                .as_array()
                .into_iter()
                .flatten()
                .filter(|pair| pair["measures"]
                    .as_array()
                    .is_some_and(|ids| ids.contains(&id)))
                .collect::<Vec<_>>()
        );
    }
    result["acquisition_warnings"] = json!(
        result["tests"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|test| test["acquisition_warning"].as_str())
            .collect::<BTreeSet<_>>()
    );
    result["bleed_through"] = pairs;
    result["selected_measures"] = json!(measures);
    result["comparison"] = json!(comparison);
    result["control"] = json!(control);
    result["samples_table"] = json!(relative(project, &output.path().join("samples.csv"))?);
    result["comparisons_table"] = json!(relative(project, &output.path().join("comparisons.csv"))?);
    // Explore This Table's samples (Q1150), beside the Guide's tables.
    let explore = output.path().join("measures-per-sample.tsv");
    result["explore_table"] = if explore.is_file() {
        files.push(relative(project, &explore)?);
        json!(relative(project, &explore)?)
    } else {
        Value::Null
    };
    let versions = result["versions"]
        .as_object()
        .into_iter()
        .flat_map(|v| v.iter())
        .map(|(k, v)| format!("{k} {}", v.as_str().unwrap_or_default()))
        .collect::<Vec<_>>()
        .join(", ");
    let unit = match state.samples.unit {
        Some(ImageSampleUnit::Animal) => "one animal",
        Some(ImageSampleUnit::Person) => "one person",
        Some(ImageSampleUnit::IndependentExperiment) => "one independent experiment",
        None => "one biological sample",
    };
    // What the engine runs (stats.R, phase 2; Q1078 fixed): Dunnett's
    // against the control worked out exactly, Tukey's when every pair is
    // asked for, Kruskal–Wallis then Dunn's for a rank test of three groups
    // or more, nlme's mixed model.
    let groups_n = rows
        .iter()
        .filter_map(|r| r["group"].as_str())
        .collect::<BTreeSet<_>>()
        .len();
    let every_pair = comparison.compare == sandhill_proto::CompareWith::EveryPair
        || (!comparison.pairs.is_empty()
            && comparison.pairs.len() >= groups_n * (groups_n - 1) / 2);
    let then = if every_pair {
        "Tukey's comparisons of every pair".to_string()
    } else if comparison.compare == sandhill_proto::CompareWith::Pairs {
        "the chosen pairs, adjusted with Holm's method".to_string()
    } else {
        format!(
            "Dunnett's comparisons of each group with {control} (two-sided; p-values and intervals worked out exactly, by numerical integration)"
        )
    };
    // A test picked from Explore's list in Change… (phase 2).
    let picked = comparison.engine_test.and_then(|t| {
        use sandhill_proto::GroupTest as G;
        Some(match t {
            G::WelchAnova => format!(
                "Samples were compared with Welch's ANOVA, followed by {}.",
                if every_pair { "Games-Howell comparisons of every pair" } else { "Dunnett's T3 comparisons" }
            ),
            G::Kruskal => "Samples were compared with the Kruskal–Wallis test, then by Dunn's test with Holm's adjustment.".into(),
            G::Friedman => "Matched samples were compared with Friedman's test, then by the rank sums within each experiment with Holm's adjustment.".into(),
            G::Student => "Two groups were compared with Student's t-test.".into(),
            G::MannWhitney => "Samples were compared with the Mann–Whitney test.".into(),
            G::Wilcoxon => "Paired samples were compared with Wilcoxon's signed-rank test.".into(),
            G::Anova | G::Mixed => return None,
        })
    });
    let test = match comparison.test {
        _ if picked.is_some() => picked.unwrap_or_default(),
        ImageGroupTest::Automatic => format!(
            "Two groups were compared with Welch's t-test. More groups used one-way ANOVA, followed by {then}."
        ),
        ImageGroupTest::Paired => "Paired samples were compared with a paired t-test.".into(),
        ImageGroupTest::Blocked => format!(
            "ANOVA used the experiment as a block, followed by {then}."
        ),
        ImageGroupTest::TwoWay => {
            "The two sample factors were compared using two-way ANOVA.".into()
        }
        ImageGroupTest::RankSum if comparison.pair_factor.is_some() => {
            "Paired samples were compared with Wilcoxon's signed-rank test.".into()
        }
        ImageGroupTest::RankSum if groups_n > 2 => {
            "Samples were compared with the Kruskal–Wallis test, then each pair by Dunn's test with Holm's adjustment.".into()
        }
        ImageGroupTest::RankSum => "Samples were compared with the Mann–Whitney test.".into(),
        ImageGroupTest::MixedModel => format!(
            "A mixed model (nlme, REML, its degrees of freedom nlme's own) used field values with a random intercept for the sample, followed by {then}."
        ),
        // A Western blot's choice; the image Guide never offers it.
        ImageGroupTest::Fixed => format!(
            "Each experiment was divided by its {control} sample, and each group's log ratios were tested against 0 with a one-sample t-test."
        ),
    };
    if has_cells {
        save_figures(
            &mut analysis.steps[POSITIVE],
            positive_figures,
            positive_files,
        );
    }
    if areas::ready(&analysis) {
        let area_figures = published_figures(&result["area_figures"], &area_files)?;
        save_figures(&mut analysis.steps[areas::STEP], area_figures, area_files);
    }
    let area_pooling = if areas::ready(&analysis) {
        areas::pooling_methods(&areas::choices(&analysis)?)
    } else {
        ""
    };
    let manual = analysis.kind == GuidedKind::Brightfield;
    let step = &mut analysis.steps[COMPARE];
    let adjustment = match comparison.adjustment {
        ImageMeasureAdjustment::Holm => {
            "Holm adjustment was applied across every comparison of every measure together."
        }
        ImageMeasureAdjustment::None => "P-values were left unadjusted across measures.",
    };
    let min_fields = comparison.min_fields;
    let fields_floor = format!("{min_fields} usable fields");
    let (cell_pooling, floors, positive_floor) = if manual {
        (
            " Manual grades were pooled by patient and region before calculating positive percentages and H-scores.",
            format!("{fields_floor} or {} nuclei", comparison.min_cells),
            " Each patient contributed one value per comparison condition.",
        )
    } else if has_cells {
        (
            " Positive shares pooled cells across kept fields. Sample brightness and cell shape were medians over cells, and counts were added across fields.",
            format!(
                "{fields_floor} or {} cells per measure",
                comparison.min_cells
            ),
            " The cell floor for a positive share used its denominator.",
        )
    } else {
        ("", fields_floor, "")
    };
    step.status = if checks.is_empty() {
        GuidedStatus::Done
    } else {
        GuidedStatus::Warning
    };
    step.figures = figures;
    step.outputs = files;
    step.checks = checks;
    let plots = result["plot_methods"]
        .as_str()
        .context("Missing SuperPlot description.")?;
    step.methods = Some(format!(
        "One sample represented {unit}.{cell_pooling} {test} {adjustment} Samples below {floors} were flagged and retained whenever a value was available.{positive_floor}{area_pooling} Named regions were compared within samples as pairs, or between groups when each group had the region.{plots} {versions}."
    ));
    step.facts = result;
    let state = super::super::analysis::imaging_mut(&mut analysis);
    state.compared = state.bench_samples();
    invalidate(&mut analysis, REPORT);
    advance(project, analysis)?;
    let _ = output.keep();
    Ok(())
}

fn save_figures(step: &mut GuidedStep, figures: Vec<GuidedFigure>, files: Vec<String>) {
    step.figures = figures;
    step.outputs
        .retain(|file| !file.starts_with("results/figures/"));
    step.outputs.extend(files);
}

fn report_fields<'a>(
    record: &Path,
    project: &Path,
    analysis: &'a GuidedAnalysis,
    supplied: &[String],
) -> Result<(Vec<&'a ImageField>, Option<String>)> {
    let state = imaging(analysis);
    let available: Vec<_> = sample_fields(state).collect();
    let (ids, measure) = if supplied.is_empty() {
        let positive = &analysis.steps[POSITIVE];
        let compared = ready(analysis, COMPARE).then_some(&analysis.steps[COMPARE].facts);
        let default = comparison_options(analysis)?
            .into_iter()
            .find(|row| row["selected"] == true)
            .and_then(|row| row["id"].as_str().map(str::to_owned))
            .context("No measure for the paper fields.")?;
        let measure = compared
            .and_then(|facts| facts["selected_measures"][0].as_str())
            .map(str::to_owned)
            .unwrap_or(default);
        let samples = compared
            .and_then(|facts| facts["samples_table"].as_str())
            .map(|path| checked_path(project, path))
            .transpose()?;
        let candidates = available
            .iter()
            .map(|f| json!({"field":f.id, "group":super::super::quality::group(state,f)}))
            .collect::<Vec<_>>();
        let area_table = analysis.steps[areas::STEP].facts["comparison_fields_table"].as_str();
        let fields_table = if super::ready(analysis, POSITIVE)
            && !analysis.steps[areas::STEP].facts["measures"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|row| row["id"] == measure))
        {
            table_path(project, positive, "fields_table")?
        } else {
            checked_path(project, area_table.context("No current area table.")?)?
        };
        let ids: Vec<String> = run(
            record,
            project,
            &json!({"task":"report_fields",
            "fields":fields_table,"samples":samples,"measure":measure,"candidates":candidates}),
        )?;
        (ids, Some(measure))
    } else {
        ensure!(
            supplied.len() <= 64 && supplied.iter().collect::<HashSet<_>>().len() == supplied.len(),
            "Choose up to 64 different fields for paper figures."
        );
        (supplied.to_vec(), None)
    };
    let selected = ids
        .iter()
        .map(|id| {
            available
                .iter()
                .copied()
                .find(|field| &field.id == id)
                .context("Choose a kept field from a sample.")
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((selected, measure))
}

fn report_channel_ranges(
    state: &GuidedImaging,
    reference: &ImageField,
    field: &ImageField,
) -> Vec<Value> {
    state
        .channel_map
        .iter()
        .enumerate()
        .filter(|(_, marker)| marker.use_as != ImageChannelUse::NotUsed)
        .map(|(i, marker)| {
            let source = marker_channel(marker, reference, field, i);
            let range = state
                .ranges
                .get(i)
                .copied()
                .filter(|r| r.high > r.low)
                .or_else(|| {
                    let mut all = sample_fields(state).filter_map(|f| {
                        let c = marker_channel(marker, reference, f, i)?;
                        f.ranges.get(c).copied()
                    });
                    let first = all.next()?;
                    Some(all.fold(first, |a, b| ImageRange {
                        low: a.low.min(b.low),
                        high: a.high.max(b.high),
                    }))
                })
                .unwrap_or_default();
            let rgb = hex_rgb(&state.channel_colour(i)).unwrap_or([255; 3]);
            json!({"source":source,"range":range,"channel":i,"marker":marker.marker,"rgb":rgb})
        })
        .collect()
}

fn positive_bleed(analysis: &GuidedAnalysis) -> Result<Value> {
    let facts = &analysis.steps[POSITIVE].facts;
    let lines: Vec<CellThreshold> = serde_json::from_value(facts["thresholds"].clone())?;
    let both: Option<DoublePositive> = serde_json::from_value(facts["double_positive"].clone())?;
    let mut pairs = super::measured_bleed(&facts["bleed_through"], &lines, both.as_ref());
    super::name_bleed(imaging(analysis), &mut pairs);
    Ok(pairs)
}

fn all_bleed(analysis: &GuidedAnalysis) -> Result<Value> {
    let mut pairs = Vec::new();
    if ready(analysis, POSITIVE) {
        pairs.extend(
            positive_bleed(analysis)?
                .as_array()
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    if areas::ready(analysis) {
        pairs.extend(
            analysis.steps[areas::STEP].facts["bleed_through"]
                .as_array()
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    Ok(json!(pairs))
}

fn bleed_checks(pairs: &Value) -> Vec<GuidedCheck> {
    let mut unique = Vec::new();
    for check in super::bleed_checks(pairs) {
        if !unique.contains(&check) {
            unique.push(check);
        }
    }
    unique
}

pub(in super::super) fn report(
    record: &Path,
    project: &Path,
    expected: u64,
    fields: &[String],
    vessel_channel: Option<u32>,
) -> Result<()> {
    let _worker = worker_lock(project)?;
    let mut analysis = read(project)?;
    can_run(
        &analysis,
        &Work::Report(expected, fields.to_vec(), vessel_channel),
    )?;
    let state = imaging(&analysis);
    let manual = analysis.kind == GuidedKind::Brightfield;
    let (report_fields, representative_measure) = if manual {
        (vec![], None)
    } else {
        report_fields(record, project, &analysis, fields)?
    };

    let reference = template(&state.fields).context("No fields are available.")?;
    let plots = bundle(project, "figures", ".image-paper-")?;
    let prefix = format!("paper-{}", uuid::Uuid::new_v4().simple());
    let mut figures = Vec::new();
    let mut panels = Vec::new();
    let mut no_font = BTreeSet::new();
    for (i, field) in report_fields.into_iter().enumerate() {
        println!("Drawing paper figures for {}", field.name);
        let work = tempfile::tempdir()?;
        let mut data = areas::field_data(project, &analysis, field)?;
        ensure!(
            data["spacing"][0].is_number(),
            "Enter the pixel calibration before drawing paper panels."
        );
        data["correction"] = super::super::calibration::for_field(&analysis, field)?;
        let channels = report_channel_ranges(state, reference, field);
        let vessels = vessel_channel.map(|channel| -> Result<_> {
            let area = &analysis.steps[areas::STEP].facts;
            let folder = area["fields"][&field.id].as_str().context("Measure vessels in the selected field first.")?;
            let mask = checked_path(project, folder)?.join(format!("vessels-{channel}.tif"));
            ensure!(mask.symlink_metadata().is_ok_and(|m| m.is_file()), "Measure the selected vessel marker in this field first.");
            Ok(json!({"path":mask,"channel":channel,"marker":areas::marker(state, channel)?.marker}))
        }).transpose()?;
        let images: Value = run(
            record,
            project,
            &json!({"task":"paper_panels","field":data,"channels":channels,"vessels":vessels,"output":work.path()}),
        )?;
        for file in images["files"]
            .as_array()
            .context("No paper figures were returned.")?
        {
            let name = file[0].as_str().context("Missing figure filename.")?;
            let target = format!("{prefix}-{}-{name}", i + 1);
            fs::copy(work.path().join(name), plots.path().join(&target))?;
            if target.ends_with(".png") {
                figures.push(as_figure(
                    format!("results/figures/{target}"),
                    format!("{} · {}", field.name, file[1].as_str().unwrap_or("Image")),
                ));
            }
        }
        no_font.extend(images["no_font"].as_str().map(str::to_owned));
        panels.push(json!({"field":field.id,"name":field.name,"channels":channels,"scale_um":images["scale_um"],"vessel_channel":vessel_channel}));
    }
    let _guard = record_lock(project)?;
    revision(&read(project)?, expected)?;
    let mut files = publish_figures(plots.path(), &figures_folder(project)?)?;
    let chosen_by = if representative_measure.is_some() {
        "Each default field was chosen closest to its group’s median for the first selected measure."
    } else {
        "The report fields were chosen by eye."
    };
    let methods = if manual {
        "Patient scores use manual grades only. The report includes counts from all eligible fields. No automatic grade or scale bar was inferred.".to_string()
    } else {
        format!(
            "Paper panels were made from projections at source resolution, using the same channel brightness limits across samples. {chosen_by} The channel names, exact display limits and scale bars are recorded. Display limits did not enter the brightness measurements."
        )
    };
    let methods_file = project.join("results").join(format!("{prefix}-methods.md"));
    let chosen = match state.settings.field_choice {
        FieldChoice::NotRecorded => "Field selection was not recorded.",
        FieldChoice::RandomOrFixed => "Fields were selected at random or by a fixed pattern.",
        FieldChoice::ByNuclei => "Fields were selected by eye on the nuclei.",
        FieldChoice::ByStaining => "Fields were selected by eye on the staining.",
    };
    let images_method = format!(
        "{chosen} Acquisition metadata, calibration, slice selection, field roles, exclusions, original SHA-256 values and reader versions are in {}. Missing settings are shown as unknown.{}",
        IMAGE_FIELDS,
        super::super::analysis::pixel_methods(state)
    );
    let bleed = all_bleed(&analysis)?;
    let acquisition: BTreeSet<String> = comparison_options(&analysis)?
        .iter()
        .filter_map(|row| row["acquisition_warning"].as_str().map(str::to_owned))
        .collect();
    analysis.steps[0].methods = Some(images_method);
    // The report, its Methods file and the page say the same.
    analysis.steps[SAMPLES].methods = super::super::left_out_methods(&analysis);
    analysis.steps[REPORT].status = GuidedStatus::Done;
    analysis.steps[REPORT].figures = figures;
    analysis.steps[REPORT].checks = bleed_checks(&bleed);
    analysis.steps[REPORT]
        .checks
        .extend(acquisition.iter().cloned().chain(no_font).map(warning));
    analysis.steps[REPORT].facts = json!({"panels":panels,"selection":if manual {"manual_counts"}else if fields.is_empty() {"group_median"} else {"by_eye"},"representative_measure":representative_measure,"methods_file":relative(project, &methods_file)?, "bleed_through":bleed});
    analysis.steps[REPORT].methods = Some(format!(
        "{methods} {}",
        acquisition.into_iter().collect::<Vec<_>>().join(" ")
    ));
    let mut text = String::from("# Methods\n\n");
    for step in &analysis.steps {
        if matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
            && let Some(method) = &step.methods
        {
            text.push_str(method);
            text.push_str("\n\n");
        }
    }
    let further = crate::quick::guide_work::report_figures(project)?;
    let ai = guided::ai_methods(
        &analysis,
        &guided::completed_steps(&analysis),
        !further.is_empty(),
    );
    analysis.steps[REPORT].facts[guided::AI_METHODS] = json!(ai);
    for sentence in ai.assisted.into_iter().chain(ai.notebooks) {
        text.push_str(&sentence);
        text.push_str("\n\n");
    }
    for panel in &panels {
        text.push_str(&format!(
            "Field {}. Scale bar {} µm. ",
            panel["name"].as_str().unwrap_or(""),
            panel["scale_um"]
        ));
        for channel in panel["channels"].as_array().into_iter().flatten() {
            text.push_str(&format!(
                "{} {}–{}; ",
                channel["marker"].as_str().unwrap_or(""),
                channel["range"]["low"],
                channel["range"]["high"]
            ));
        }
        text.push_str("\n\n");
    }
    // Unique result filenames never replace someone else's files.
    use std::io::Write;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&methods_file)?
        .write_all(text.as_bytes())?;
    files.push(relative(project, &methods_file)?);
    crate::quick::run::write_templates(project)?;
    let report = guided::report_target(project, &analysis)?;
    files.push(report.clone());
    analysis.steps[REPORT].outputs = files;
    let text = guided::report_text_with(&analysis, &crate::quick::record::today(), None);
    let text = crate::quick::guide_work::further_analysis(analysis.kind, text, &further);
    crate::files::write_atomic(&project.join(&report), text.as_bytes())?;
    analysis.report_file = Some(report);
    analysis.report_sha256 = Some(hex(&Sha256::digest(text.as_bytes())));
    advance(project, analysis)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::test_runtime::r_has;
    use sandhill_proto::skips;
    use std::time::{Duration, Instant};

    use super::*;

    /// Compare groups in real R. Reading Sandhill's code line by line took
    /// R over a minute of work; in one go it takes a moment, so half of that
    /// is time enough on a busy computer. What R says when it stops keeps
    /// the words it had, with nothing about how its code was read.
    #[test]
    fn r_reads_the_code_of_a_comparison_in_one_go() {
        let Some(r) = crate::agents::find("Rscript") else {
            skips::test(skips::r());
            return;
        };
        if !r_has(&r, &["jsonlite", "ggplot2", "PubOmixR"]) {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path();
        fs::write(project.join("cells.csv"), "field,sample,role,excluded\n").unwrap();
        let mut fields = String::from("field,sample,measure,numerator,denominator,value,cells\n");
        let mut samples = Vec::new();
        for n in 1..=6 {
            let group = if n > 3 { "R1881" } else { "Vehicle" };
            samples
                .push(json!({"sample": format!("S{n}"), "group": group, "pair": "", "second": ""}));
            for part in 1..=2 {
                let share = f64::from(n * 10 + part) / 100.0;
                fields.push_str(&format!(
                    "F{n}-{part},S{n},positive_1,{},100,{share},100\n",
                    n * 10 + part
                ));
            }
        }
        fs::write(project.join("fields.csv"), fields).unwrap();
        fs::create_dir(project.join("tables")).unwrap();
        fs::create_dir(project.join("plots")).unwrap();
        let mut request = json!({
            "action": "compare_image_groups", "samples": samples,
            "comparison": {"test": "automatic", "reference": "Vehicle", "pairs": []},
            "cells": "cells.csv", "fields": "fields.csv", "plots": "plots", "output": "tables",
            "prefix": "trial", "labels": {"positive_1": "PSMA"}
        });
        let started = Instant::now();
        let found = run_r(project, project, &request).unwrap();
        let took = started.elapsed();
        assert!(!found["tests"].as_array().unwrap().is_empty(), "{found}");
        assert!(took < Duration::from_secs(30), "R took {took:?}");

        request["fields"] = json!("no-such-table.csv");
        let error = run_r(project, project, &request).unwrap_err().to_string();
        assert!(
            error.starts_with("R couldn't compare the samples."),
            "{error}"
        );
        assert!(!error.contains("source("), "{error}");
    }
}
