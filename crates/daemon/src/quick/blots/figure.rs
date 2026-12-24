//! The blot for a figure and the uncropped blots
//! (`docs/design/western-qpcr-plan.md`, section 8; phase 4): one strip
//! for each protein, cut from the imager's own picture of one membrane
//! with room above and below its band, one linear range for the whole
//! strip (written for the methods), the groups over the lanes and the
//! marker's sizes at the right; a dividing line, that can't be taken
//! away, between lanes that didn't sit side by side on the gel. Strips are
//! never joined across membranes. Beside it, one PDF with every whole
//! picture, its lanes and the cuts boxed, and the list of the original
//! files with their SHA-256.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    BLOTS_FIGURE_DIR, BLOTS_UNCROPPED_DIR, BlotDivide, BlotFigure, BlotFigureOptions,
    BlotLaneHolds, BlotMembrane, BlotRole, BlotStrip, GuidedBlots, GuidedStepId, blot_band_names,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::record::{blots_mut, done, measured, read_analysis, revision};
use crate::quick::guided;
use crate::quick::staged::Stage;

#[derive(Deserialize)]
struct FigureReply {
    files: FigureFiles,
    strips: Vec<StripRange>,
}

#[derive(Deserialize)]
struct FigureFiles {
    png: String,
    pdf: String,
    tiff: String,
}

#[derive(Deserialize)]
struct StripRange {
    protein: String,
    low: f64,
    high: f64,
}

#[derive(Deserialize)]
struct UncroppedReply {
    pdf: String,
    originals: String,
}

/// A strip to cut: its protein, picture, band and rows.
struct Cut {
    protein: String,
    picture: String,
    top: f64,
    bottom: f64,
}

fn relative(project: &Path, file: &str) -> String {
    Path::new(file)
        .strip_prefix(project)
        .map_or_else(|_| file.to_string(), |p| p.to_string_lossy().into_owned())
}

/// The proteins' strips from the top: the options' order, else the
/// proteins compared, then the loading control, then total protein.
fn strip_order(blots: &GuidedBlots, membrane: u32, options: &BlotFigureOptions) -> Vec<String> {
    let mut named: Vec<String> = Vec::new();
    for p in blots
        .pictures
        .iter()
        .filter(|p| p.membrane == membrane && measured(blots, p))
    {
        if p.role == BlotRole::LoadingTotal {
            continue;
        }
        for (band, name) in blot_band_names(blots, &p.id) {
            if blots
                .bands
                .iter()
                .any(|b| b.picture == p.id && b.band == band)
                && !named.contains(&name)
            {
                named.push(name);
            }
        }
    }
    let total =
        blots.pictures.iter().any(|p| {
            p.membrane == membrane && p.role == BlotRole::LoadingTotal && measured(blots, p)
        }) && blots.totals.iter().any(|t| {
            blots
                .pictures
                .iter()
                .any(|p| p.id == t.picture && p.membrane == membrane)
        });
    if !options.proteins.is_empty() {
        return options
            .proteins
            .iter()
            .filter(|p| named.contains(p) || (total && p.as_str() == "Total protein"))
            .cloned()
            .collect();
    }
    let n = blots.normalise.as_ref();
    let mut out: Vec<String> = n
        .map(|n| n.proteins.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| named.contains(p))
        .collect();
    if let Some(BlotDivide::Protein(p)) = n.map(|n| &n.divide)
        && named.contains(p)
        && !out.contains(p)
    {
        out.push(p.clone());
    }
    for name in &named {
        if !out.contains(name) {
            out.push(name.clone());
        }
    }
    if total {
        out.push("Total protein".into());
    }
    out
}

/// Where each strip is cut: the picture Normalise used for that protein
/// on this membrane, the band's boxes across the lanes shown, and as much
/// background again above and below (PLOS ONE: "some background area
/// above and below bands"), or out to the marker's bands around it.
fn cuts(
    blots: &GuidedBlots,
    m: &BlotMembrane,
    proteins: &[String],
    lanes: &[u32],
    markers: bool,
) -> Result<Vec<Cut>> {
    let mut out = Vec::new();
    let height = |picture: &str| {
        blots
            .pictures
            .iter()
            .find(|p| p.id == picture)
            .map_or(f64::MAX, |p| f64::from(p.height))
    };
    let mut band_rows: Vec<(f64, f64)> = Vec::new();
    for protein in proteins.iter().filter(|p| p.as_str() != "Total protein") {
        let used = blots.normalise.as_ref().and_then(|n| {
            n.rows
                .iter()
                .find(|r| r.protein == *protein && r.membrane == m.membrane)
                .map(|r| (r.picture.clone(), r.band))
        });
        let (picture, band) = match used {
            Some(found) => found,
            None => blots
                .pictures
                .iter()
                .filter(|p| p.membrane == m.membrane && measured(blots, p))
                .find_map(|p| {
                    blot_band_names(blots, &p.id)
                        .into_iter()
                        .find(|(_, n)| n == protein)
                        .map(|(b, _)| (p.id.clone(), b))
                })
                .with_context(|| format!("No band named {protein} on membrane {}.", m.membrane))?,
        };
        let boxes: Vec<(f64, f64)> = blots
            .bands
            .iter()
            .filter(|b| b.picture == picture && b.band == band && lanes.contains(&b.lane))
            .map(|b| (b.top, b.bottom))
            .collect();
        ensure!(
            !boxes.is_empty(),
            "{protein} has no band in the lanes shown."
        );
        let top = boxes.iter().map(|b| b.0).fold(f64::MAX, f64::min);
        let bottom = boxes.iter().map(|b| b.1).fold(f64::MIN, f64::max);
        let tall = bottom - top;
        let (mut from, mut to) = (top - tall, bottom + tall);
        if markers && !m.marker_rows.is_empty() {
            if let Some(above) = m
                .marker_rows
                .iter()
                .copied()
                .filter(|r| *r < top)
                .fold(None, |a: Option<f64>, r| Some(a.map_or(r, |a| a.max(r))))
            {
                from = from.min(above - tall / 2.0);
            }
            if let Some(below) = m
                .marker_rows
                .iter()
                .copied()
                .filter(|r| *r > bottom)
                .fold(None, |a: Option<f64>, r| Some(a.map_or(r, |a| a.min(r))))
            {
                to = to.max(below + tall / 2.0);
            }
        }
        let from = from.max(0.0);
        let to = to.min(height(&picture));
        band_rows.push((from, to));
        out.push(Cut {
            protein: protein.clone(),
            picture,
            top: from,
            bottom: to,
        });
    }
    if proteins.iter().any(|p| p == "Total protein") {
        let picture = blots
            .pictures
            .iter()
            .find(|p| {
                p.membrane == m.membrane && p.role == BlotRole::LoadingTotal && measured(blots, p)
            })
            .context("No total-protein picture on this membrane.")?;
        let h = f64::from(picture.height);
        // The stain across the rows the proteins span, else the middle of
        // the lanes.
        let (from, to) = if band_rows.is_empty() {
            (h * 0.2, h * 0.8)
        } else {
            (
                band_rows.iter().map(|r| r.0).fold(f64::MAX, f64::min),
                band_rows.iter().map(|r| r.1).fold(f64::MIN, f64::max),
            )
        };
        out.push(Cut {
            protein: "Total protein".into(),
            picture: picture.id.clone(),
            top: from.max(0.0),
            bottom: to.min(h),
        });
    }
    let order: Vec<&String> = proteins.iter().collect();
    out.sort_by_key(|c| order.iter().position(|p| **p == c.protein));
    Ok(out)
}

/// The group over each lane, and the experiments' spans above them.
fn header(blots: &GuidedBlots, m: &BlotMembrane, lanes: &[u32]) -> Vec<Value> {
    let factor = blots.samples.group_factor.as_deref().unwrap_or("group");
    let row_of = |lane: u32| {
        let sample = m
            .lanes
            .get(lane as usize)
            .map(|l| l.sample.trim().to_string())?;
        blots.samples.rows.iter().find(|r| r.sample == sample)
    };
    let groups: Vec<String> = lanes
        .iter()
        .map(|&l| {
            row_of(l)
                .and_then(|r| r.factors.get(factor).cloned())
                .unwrap_or_default()
        })
        .collect();
    let mut out = Vec::new();
    if let Some(batch) = blots.samples.batch_factor.as_deref() {
        let values: Vec<String> = lanes
            .iter()
            .map(|&l| {
                row_of(l)
                    .and_then(|r| r.factors.get(batch).cloned())
                    .unwrap_or_default()
            })
            .collect();
        let mut spans = Vec::new();
        let mut start = 0;
        for i in 1..=values.len() {
            if i == values.len() || values[i] != values[start] {
                if !values[start].is_empty() {
                    spans.push(json!({"label": format!("Experiment {}", values[start]),
                                      "from": start, "to": i - 1}));
                }
                start = i;
            }
        }
        // Only when each experiment's lanes sit side by side.
        let wide = spans.iter().all(|s| s["to"].as_u64() > s["from"].as_u64());
        if spans.len() > 1 && wide {
            out.push(json!({"spans": spans}));
        }
    }
    out.push(json!({"label": "", "values": groups}));
    out
}

/// What the figure is cut from with these choices: the membrane, its
/// lanes shown, the dividing lines, the strips' cuts, and the reader's
/// request without where it writes.
struct FigurePlan {
    membrane: u32,
    m: BlotMembrane,
    lanes: Vec<u32>,
    splits: Vec<u32>,
    cut: Vec<Cut>,
    request: Value,
}

fn figure_plan(
    project: &Path,
    blots: &GuidedBlots,
    options: &BlotFigureOptions,
) -> Result<FigurePlan> {
    let membranes: BTreeSet<u32> = blots
        .bands
        .iter()
        .filter_map(|b| blots.pictures.iter().find(|p| p.id == b.picture))
        .map(|p| p.membrane)
        .collect();
    let membrane = options
        .membrane
        .filter(|m| membranes.contains(m))
        .or_else(|| membranes.first().copied())
        .context("Measure a band first.")?;
    let m = blots
        .membranes
        .iter()
        .find(|x| x.membrane == membrane)
        .cloned()
        .context("That membrane has no lanes.")?;
    let samples: Vec<u32> = m
        .lanes
        .iter()
        .enumerate()
        .filter(|(_, l)| l.holds == BlotLaneHolds::Sample)
        .map(|(i, _)| i as u32)
        .collect();
    let lanes: Vec<u32> = if options.lanes.is_empty() {
        samples.clone()
    } else {
        options
            .lanes
            .iter()
            .copied()
            .filter(|l| (*l as usize) < m.lanes.len())
            .collect()
    };
    ensure!(!lanes.is_empty(), "Choose at least one lane to show.");
    // A dividing line wherever two lanes shown didn't sit side by side.
    let splits: Vec<u32> = (1..lanes.len())
        .filter(|&i| lanes[i] != lanes[i - 1] + 1)
        .map(|i| i as u32)
        .collect();
    let proteins = strip_order(blots, membrane, options);
    ensure!(!proteins.is_empty(), "No protein on this membrane to show.");
    let cut = cuts(blots, &m, &proteins, &lanes, options.markers)?;
    let picture_item = |id: &str| -> Value {
        let p = blots
            .pictures
            .iter()
            .find(|p| p.id == id)
            .expect("a picture of the analysis");
        json!({"id": p.id, "path": project.join(&p.file), "page": p.page, "turn": m.turn})
    };
    let edges: Vec<Value> = lanes
        .iter()
        .map(|&l| {
            let lane = &m.lanes[l as usize];
            json!([lane.left, lane.right, l + 1])
        })
        .collect();
    let marks = |c: &Cut| -> Vec<Value> {
        let mut marks: Vec<Value> = m
            .marker_rows
            .iter()
            .zip(&m.marker_sizes)
            .filter(|(r, _)| **r >= c.top && **r <= c.bottom)
            .map(|(r, k)| json!([r, k]))
            .collect();
        if marks.is_empty() {
            // The band's own size, when the marker gave one.
            let sizes: Vec<(f64, f64)> = blots
                .bands
                .iter()
                .filter(|b| b.picture == c.picture && lanes.contains(&b.lane))
                .filter(|b| {
                    (b.top + b.bottom) / 2.0 >= c.top && (b.top + b.bottom) / 2.0 <= c.bottom
                })
                .filter_map(|b| Some((b.peak, b.kda?)))
                .collect();
            if !sizes.is_empty() {
                let row = sizes.iter().map(|s| s.0).sum::<f64>() / sizes.len() as f64;
                let kda = sizes.iter().map(|s| s.1).sum::<f64>() / sizes.len() as f64;
                marks.push(json!([row, kda.round()]));
            }
        }
        marks
    };
    let strips: Vec<Value> = cut
        .iter()
        .map(|c| {
            json!({"protein": c.protein, "picture": picture_item(&c.picture), "top": c.top,
                   "bottom": c.bottom, "slant": m.slant, "marks": marks(c)})
        })
        .collect();
    let request = json!({
        "action": "figure", "strips": strips, "lanes": edges,
        "splits": splits, "header": header(blots, &m, &lanes),
    });
    Ok(FigurePlan {
        membrane,
        m,
        lanes,
        splits,
        cut,
        request,
    })
}

/// The blot for a figure with these choices, drawn into
/// `.sandhill/figure-preview/` only: Options…' Preview (Q1378). The
/// analysis, its revision, its figure and the uncropped blots are left as
/// they are. Returns the picture, relative to the project.
pub(crate) fn preview_figure(
    project: &Path,
    expected: u64,
    options: BlotFigureOptions,
) -> Result<String> {
    let analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Bands),
        "Continue Bands first."
    );
    let blots = analysis
        .blots
        .as_deref()
        .expect("read Western blot analysis");
    let mut plan = figure_plan(project, blots, &options)?;
    let folder = crate::quick::figure_options::preview_folder(project)?;
    let scratch = tempfile::Builder::new()
        .prefix(".blot-figure-")
        .tempdir_in(&folder)?;
    plan.request["out"] = json!(scratch.path());
    let reply: FigureReply = super::run(&plan.request)?;
    let name = "blot-figure.png";
    std::fs::copy(&reply.files.png, folder.join(name)).context("The preview couldn't be kept.")?;
    Ok(format!("{}/{name}", crate::quick::figure_options::PREVIEW))
}

/// The blot for a figure and the uncropped blots, made again with these
/// choices in `stage`: the ones there stay until all of the new ones and
/// the record can take their places together.
pub(crate) fn make_figure(
    project: &Path,
    expected: u64,
    options: BlotFigureOptions,
    stage: &Stage,
) -> Result<GuidedBlots> {
    let made = draw_figure(project, expected, options, stage);
    stage.discard();
    made
}

fn draw_figure(
    project: &Path,
    expected: u64,
    options: BlotFigureOptions,
    stage: &Stage,
) -> Result<GuidedBlots> {
    let _guard = guided::record_lock(project)?;
    let mut analysis = read_analysis(project)?;
    revision(&analysis, expected)?;
    ensure!(
        done(&analysis, GuidedStepId::Bands),
        "Continue Bands first."
    );
    let blots = blots_mut(&mut analysis);
    let FigurePlan {
        membrane,
        m,
        lanes,
        splits,
        cut,
        mut request,
    } = figure_plan(project, blots, &options)?;
    let into = stage.place(&[BLOTS_FIGURE_DIR, BLOTS_UNCROPPED_DIR])?;
    request["out"] = json!(into.join(BLOTS_FIGURE_DIR));
    let reply: FigureReply = super::run(&request)?;
    // Every whole picture measured, the cuts boxed across the lanes shown.
    let cut_left = lanes
        .iter()
        .map(|&l| m.lanes[l as usize].left)
        .fold(f64::MAX, f64::min);
    let cut_right = lanes
        .iter()
        .map(|&l| m.lanes[l as usize].right)
        .fold(f64::MIN, f64::max);
    let pictures: Vec<Value> = blots
        .pictures
        .iter()
        .filter(|p| measured(blots, p) || p.role == BlotRole::Marker)
        .map(|p| {
            let pm = blots.membranes.iter().find(|x| x.membrane == p.membrane);
            let named: Vec<Value> = pm
                .map(|pm| {
                    pm.lanes
                        .iter()
                        .map(|l| {
                            let name = match l.holds {
                                BlotLaneHolds::Sample => l.sample.clone(),
                                other => other.label().to_string(),
                            };
                            let used =
                                matches!(l.holds, BlotLaneHolds::Sample | BlotLaneHolds::Marker);
                            json!([l.left, l.right, name, used])
                        })
                        .collect()
                })
                .unwrap_or_default();
            let marker: Vec<Value> = pm
                .map(|pm| {
                    pm.marker_rows
                        .iter()
                        .zip(&pm.marker_sizes)
                        .map(|(r, k)| json!([r, k]))
                        .collect()
                })
                .unwrap_or_default();
            let boxes: Vec<Value> = cut
                .iter()
                .filter(|c| c.picture == p.id)
                .map(|c| {
                    json!({"left": cut_left, "right": cut_right, "top": c.top, "bottom": c.bottom,
                           "label": format!("{} (figure)", c.protein)})
                })
                .collect();
            json!({
                "id": p.id, "path": project.join(&p.file), "page": p.page,
                "turn": pm.map_or(0.0, |pm| pm.turn), "slant": pm.map_or(0.0, |pm| pm.slant),
                "name": p.file.strip_prefix("data/").unwrap_or(&p.file),
                "sha256": p.sha256, "width": p.width, "height": p.height,
                "bits": p.stored_bits, "lanes": named, "marker": marker, "cuts": boxes,
            })
        })
        .collect();
    let uncropped: UncroppedReply = super::run(&json!({
        "action": "uncropped", "out": into.join(BLOTS_UNCROPPED_DIR), "pictures": pictures,
    }))?;
    let strips = cut
        .iter()
        .map(|c| {
            let range = reply.strips.iter().find(|s| s.protein == c.protein);
            BlotStrip {
                protein: c.protein.clone(),
                picture: c.picture.clone(),
                top: c.top,
                bottom: c.bottom,
                low: range.map_or(0.0, |r| r.low),
                high: range.map_or(0.0, |r| r.high),
            }
        })
        .collect();
    blots.figure = Some(BlotFigure {
        options,
        membrane,
        png: relative(into, &reply.files.png),
        pdf: relative(into, &reply.files.pdf),
        tiff: relative(into, &reply.files.tiff),
        strips,
        splits,
        uncropped: relative(into, &uncropped.pdf),
        originals: relative(into, &uncropped.originals),
    });
    blots.revision += 1;
    stage.publish(Some(&serde_json::to_vec_pretty(&analysis)?))?;
    Ok(*analysis.blots.context("read Western blot analysis")?)
}
