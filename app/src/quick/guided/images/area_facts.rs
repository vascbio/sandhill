//! What phase 3 keeps in the record and its saved tables, read into plain
//! values (`docs/protocol.md`, Areas and vessels): Positive areas' facts,
//! `plan_image_areas`'s lines, Image quality's corrections, and the
//! `areas.csv` and `vessels.csv` the measure writes. The tables are read
//! with `read_file` and summed here, so the results need no call of their
//! own. Every part is optional: a record from before a step ran reads as
//! empty.

use std::collections::BTreeMap;

use sandhill_proto::{
    CellThresholdMethod, GuidedAnalysis, GuidedStepId, ImageAreaMarker, ImageAreaSettings,
    ImageCalibration, ImageRegion,
};
use serde::Deserialize;

use super::facts::{Bleed, of, step_of};

/// A histogram of pixel brightness, in signed log units like Positive
/// cells' (`pixels` where cells' has `cells`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PixelHistogram {
    pub edges: Vec<f64>,
    pub counts: Vec<u64>,
    pub pixels: u64,
    pub positive: u64,
}

impl PixelHistogram {
    /// As Positive cells' histogram, for its drawing.
    pub fn as_cells(&self) -> super::facts::Histogram {
        super::facts::Histogram {
            edges: self.edges.clone(),
            counts: self.counts.clone(),
            positive: self.positive,
            cells: self.pixels,
        }
    }
}

/// A pixel near the line, shown as an example.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct PixelExample {
    pub field: String,
    pub sample: String,
    pub value: f64,
    pub x: f64,
    pub y: f64,
    pub above: bool,
}

/// One marker's pixel line as `plan_image_areas` suggests it (question
/// 537: from the control first).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AreaLine {
    pub channel: u32,
    pub label: String,
    pub suggestion: Option<f64>,
    pub method: CellThresholdMethod,
    pub weak: bool,
    pub control_pixels: u64,
    pub control_fields: BTreeMap<String, u64>,
    pub control_level: Option<f64>,
    pub histogram: PixelHistogram,
    pub control_histogram: PixelHistogram,
    pub groups: BTreeMap<String, PixelHistogram>,
    pub examples: Vec<PixelExample>,
}

/// `plan_image_areas`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AreaPlan {
    pub markers: Vec<ImageAreaMarker>,
    pub settings: ImageAreaSettings,
    pub suggestions: Vec<AreaLine>,
}

/// A saved area line.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SavedAreaLine {
    pub channel: u32,
    pub value: f64,
    pub method: CellThresholdMethod,
    pub marker: String,
    pub control_fields: Option<BTreeMap<String, u64>>,
}

/// A measure the saved areas offer Compare groups.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AreaMeasure {
    pub id: String,
    pub label: String,
    pub selected: bool,
    pub pooling: String,
    pub vessel_column: Option<String>,
    pub channel: Option<u32>,
}

/// Positive areas' facts: the regions named in Image quality (question
/// 540), what QuPath brought, and once measured the lines, settings and
/// tables.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct AreaFacts {
    pub regions: Vec<ImageRegion>,
    pub qupath: Option<serde_json::Value>,
    pub qupath_measures: Option<serde_json::Value>,
    pub settings: Option<ImageAreaSettings>,
    pub groups_hidden: bool,
    pub thresholds: Vec<SavedAreaLine>,
    pub histograms: Vec<AreaLine>,
    pub fields: BTreeMap<String, String>,
    pub measures: Vec<AreaMeasure>,
    pub field_count: Option<u64>,
    pub bleed_through: Vec<Bleed>,
    pub areas_table: Option<String>,
    pub vessels_table: Option<String>,
    pub comparison_fields_table: Option<String>,
    /// Vessels left out at the counting edges, by field, sample, region and
    /// marker (`vessel_edge_excluded_<row>`).
    pub edge_excluded: Vec<serde_json::Value>,
    /// Each field's blocks, once measured in blocks.
    pub blocks: Option<serde_json::Value>,
    /// The tissue found before any line (`prepare_image_tissue`), for the
    /// first page's tiles and pictures.
    pub tissue_preview: Option<TissuePreview>,
    /// What a vessel profile measures, for every vessel measure.
    pub vessel_caution: Option<String>,
}

/// The tissue pass as saved: the revision it is for, the settings it
/// used, and each field's tissue.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TissuePreview {
    pub revision: u64,
    pub settings: Option<ImageAreaSettings>,
    pub fields: BTreeMap<String, TissueField>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TissueField {
    /// A count, read as a number so a float never loses the whole record.
    pub tissue_pixels: f64,
    pub tissue_um2: f64,
}

impl TissuePreview {
    /// Still current: made at the record's revision with these settings
    /// (a later save needs a new pass).
    pub fn current(&self, revision: u64, settings: &ImageAreaSettings) -> bool {
        self.revision == revision && self.settings.as_ref().is_none_or(|s| s == settings)
    }
}

/// The current tissue pass, if any.
pub fn tissue_preview(a: &GuidedAnalysis) -> Option<TissuePreview> {
    let revision = a.imaging.as_ref()?.revision;
    areas(a)
        .tissue_preview
        .filter(|p| p.revision == revision && !p.fields.is_empty())
}

/// The first page's tiles from the current tissue pass: the tissue, the
/// fields' own area, the excluded regions in them, and the fields under
/// half tissue.
pub fn tissue(a: &GuidedAnalysis) -> Option<TissueFacts> {
    let preview = tissue_preview(a)?;
    let imaging = a.imaging.as_ref()?;
    let excluded: Vec<ImageRegion> = regions(a).into_iter().filter(|r| r.exclude).collect();
    let mut out = TissueFacts::default();
    for (id, t) in &preview.fields {
        let Some(f) = imaging.fields.iter().find(|f| &f.id == id) else {
            continue;
        };
        let pixels = u64::from(f.width) * u64::from(f.height);
        let um2 = f.pixel_x_um.unwrap_or(1.0) * f.pixel_y_um.unwrap_or(f.pixel_x_um.unwrap_or(1.0));
        out.fields += 1;
        out.tissue_um2 += t.tissue_um2;
        out.fields_um2 += pixels as f64 * um2;
        out.excluded_um2 += excluded
            .iter()
            .filter(|r| &r.field == id)
            .flat_map(|r| &r.polygons)
            .map(|p| polygon_pixels(p) * um2)
            .sum::<f64>();
        if pixels > 0 && t.tissue_pixels < 0.5 * pixels as f64 {
            out.under_half.push(id.clone());
        }
    }
    Some(out)
}

/// A polygon's area in pixels: its outer ring less its holes.
fn polygon_pixels(p: &sandhill_proto::ImagePolygon) -> f64 {
    let ring = |r: &Vec<[f64; 2]>| {
        let n = r.len();
        (0..n)
            .map(|i| {
                let (a, b) = (r[i], r[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            .abs()
            / 2.0
    };
    let mut rings = p.rings.iter();
    let outer = rings.next().map(ring).unwrap_or_default();
    (outer - rings.map(ring).sum::<f64>()).max(0.0)
}

/// The tissue found in the sample fields, before any marker's line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TissueFacts {
    pub tissue_um2: f64,
    /// The fields' own area, tissue or not.
    pub fields_um2: f64,
    pub excluded_um2: f64,
    pub fields: u64,
    /// Fields under half tissue.
    pub under_half: Vec<String>,
}

impl TissueFacts {
    /// The share of the fields' area that is tissue.
    pub fn share(&self) -> Option<f64> {
        (self.fields_um2 > 0.0).then(|| self.tissue_um2 / self.fields_um2)
    }
}

/// An area in mm², as the tiles show it: "5.65 mm²", "23.6 mm²".
pub fn mm2(um2: f64) -> String {
    let v = um2 / 1e6;
    if v >= 100.0 {
        format!("{v:.0} mm²")
    } else if v >= 10.0 {
        format!("{v:.1} mm²")
    } else {
        format!("{v:.2} mm²")
    }
}

impl AreaFacts {
    pub fn measured(&self) -> bool {
        self.areas_table.is_some()
    }

    /// Vessels of a marker left out at the bottom or right edge: in one
    /// field, or all (whole fields only).
    pub fn edge_left_out(&self, channel: u32, field: Option<&str>) -> u64 {
        let measure = format!("vessel_edge_excluded_{channel}");
        self.edge_excluded
            .iter()
            .filter(|r| r["measure"].as_str() == Some(measure.as_str()))
            .filter(|r| r["region"].as_str().unwrap_or_default().is_empty())
            .filter(|r| field.is_none_or(|f| r["field"].as_str() == Some(f)))
            .map(|r| r["value"].as_f64().unwrap_or_default() as u64)
            .sum()
    }
}

/// One measured bleed-through pair, from the single-stained controls.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CalibrationPair {
    /// From, into.
    pub channels: Vec<u32>,
    pub markers: Vec<String>,
    pub fraction: Option<f64>,
    pub fields: Vec<String>,
    /// Above 5%: correcting is suggested (question 536).
    pub suggest_correction: bool,
}

/// A single-stained control's tissue pixels for one dye pair: each its
/// stained channel against the channel its dye reaches, for the
/// bleed-through card's scatter.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct BleedScatter {
    /// From, into.
    pub channels: Vec<u32>,
    pub markers: Vec<String>,
    pub fraction: Option<f64>,
    /// The control field the pixels are from.
    pub field: Option<String>,
    /// [from, into] brightness, a sample of the tissue's pixels.
    pub pixels: Vec<[f64; 2]>,
}

impl BleedScatter {
    /// `read_image_bleed_scatter`'s reply: every control's points, the
    /// first control's field for its picture.
    pub fn read(v: &serde_json::Value) -> Self {
        let controls = v["controls"].as_array().cloned().unwrap_or_default();
        let pixels = controls
            .iter()
            .flat_map(|c| c["points"].as_array().cloned().unwrap_or_default())
            .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
            .collect();
        BleedScatter {
            channels: serde_json::from_value(v["channels"].clone()).unwrap_or_default(),
            markers: serde_json::from_value(v["markers"].clone()).unwrap_or_default(),
            fraction: v["fraction"].as_f64(),
            field: controls
                .first()
                .and_then(|c| c["field"].as_str())
                .map(str::to_string),
            pixels,
        }
    }
}

impl CalibrationPair {
    /// Correcting this direction is suggested.
    pub fn suggested(&self) -> bool {
        self.suggest_correction || self.fraction.is_some_and(|f| f > 0.05)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CalibrationModel {
    pub flat: BTreeMap<String, serde_json::Value>,
    pub matrix: Option<serde_json::Value>,
    pub pairs: Vec<CalibrationPair>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Calibration {
    pub settings: ImageCalibration,
    pub model: CalibrationModel,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct QualityFacts {
    calibration: Option<Calibration>,
    regions: Option<Vec<ImageRegion>>,
    qupath_region_fixes: Vec<serde_json::Value>,
}

/// Image quality's corrections, once asked for.
pub fn calibration(a: &GuidedAnalysis) -> Option<Calibration> {
    of::<QualityFacts>(step_of(a, GuidedStepId::ImageQuality)).calibration
}

/// Channels' area choices, once saved.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct ChannelAreas {
    area_markers: Option<Vec<ImageAreaMarker>>,
    suggested_area_markers: Option<Vec<ImageAreaMarker>>,
}

pub fn area_markers(a: &GuidedAnalysis) -> Option<Vec<ImageAreaMarker>> {
    of::<ChannelAreas>(step_of(a, GuidedStepId::Channels)).area_markers
}

/// Save for QuPath's starting ticks: cells only when cells were found,
/// vessels whenever they were measured.
pub fn qupath_export_defaults(a: &GuidedAnalysis) -> sandhill_proto::ImageQuPathExport {
    let cells = step_of(a, GuidedStepId::FindCells).is_some_and(|s| {
        matches!(
            s.status,
            sandhill_proto::GuidedStatus::Done | sandhill_proto::GuidedStatus::Warning
        )
    });
    let vessels = area_markers(a)
        .unwrap_or_default()
        .iter()
        .any(|m| m.vessels);
    sandhill_proto::ImageQuPathExport {
        cells,
        vessels,
        ..Default::default()
    }
}

/// The daemon's name guesses for the pixel choices (question 533).
pub fn suggested_area_markers(a: &GuidedAnalysis) -> Option<Vec<ImageAreaMarker>> {
    of::<ChannelAreas>(step_of(a, GuidedStepId::Channels)).suggested_area_markers
}

/// The regions saved under Image quality (question 540), else Positive
/// areas' copy.
pub fn regions(a: &GuidedAnalysis) -> Vec<ImageRegion> {
    of::<QualityFacts>(step_of(a, GuidedStepId::ImageQuality))
        .regions
        .unwrap_or_else(|| areas(a).regions)
}

/// Region fixes brought back from QuPath (question 543), oldest first.
pub fn qupath_region_fixes(a: &GuidedAnalysis) -> Vec<serde_json::Value> {
    of::<QualityFacts>(step_of(a, GuidedStepId::ImageQuality)).qupath_region_fixes
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct SampleStains {
    single_stains: BTreeMap<String, u32>,
}

/// Each single-stained control's stained Channels row, as saved in Your
/// samples.
pub fn single_stains(a: &GuidedAnalysis) -> BTreeMap<String, u32> {
    of::<SampleStains>(step_of(a, GuidedStepId::Samples)).single_stains
}

pub fn areas(a: &GuidedAnalysis) -> AreaFacts {
    of(step_of(a, GuidedStepId::PositiveAreas))
}

/// The vessel markers measured, with their names: for the Report's
/// vessel outlines.
pub fn measured_vessels(a: &GuidedAnalysis) -> Vec<(u32, String)> {
    let done = step_of(a, GuidedStepId::PositiveAreas)
        .is_some_and(|s| crate::quick::guided::finished(s.status));
    let facts = areas(a);
    if !done || !facts.measured() {
        return Vec::new();
    }
    let names = a.imaging.as_ref().map(|i| &i.channel_map);
    area_markers(a)
        .unwrap_or_default()
        .iter()
        .filter(|m| m.vessels)
        .map(|m| {
            let name = facts
                .thresholds
                .iter()
                .find(|t| t.channel == m.channel)
                .map(|t| t.marker.clone())
                .or_else(|| {
                    names
                        .and_then(|n| n.get(m.channel as usize))
                        .map(|r| r.marker.trim().to_string())
                })
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("Channel {}", m.channel + 1));
            (m.channel, name)
        })
        .collect()
}

/// The Report's vessel outlines: as chosen, else as the report was
/// written, else the first vessel marker measured.
pub fn report_vessels(a: &GuidedAnalysis, chosen: Option<Option<u32>>) -> Option<u32> {
    let measured = measured_vessels(a);
    let pick = chosen.unwrap_or_else(|| {
        if a.report_file.is_some() {
            super::facts::report(a)
                .panels
                .iter()
                .find_map(|p| p.vessel_channel)
        } else {
            measured.first().map(|m| m.0)
        }
    });
    pick.filter(|c| measured.iter().any(|m| m.0 == *c))
}

// ---- The saved tables ------------------------------------------------------------

/// A CSV file's rows, by its header's names. Quotes hold commas and
/// doubled quotes, as Python's `csv` writes them.
pub fn csv_rows(text: &str) -> Vec<BTreeMap<String, String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => record.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                record.push(std::mem::take(&mut cell));
                records.push(std::mem::take(&mut record));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !record.is_empty() {
        record.push(cell);
        records.push(record);
    }
    let mut it = records.into_iter();
    let Some(header) = it.next() else {
        return Vec::new();
    };
    it.filter(|r| r.iter().any(|c| !c.is_empty()))
        .map(|r| header.iter().cloned().zip(r).collect())
        .collect()
}

fn num(row: &BTreeMap<String, String>, key: &str) -> Option<f64> {
    row.get(key)?.trim().parse().ok()
}

fn text(row: &BTreeMap<String, String>, key: &str) -> String {
    row.get(key).cloned().unwrap_or_default()
}

/// One vessel profile, a row of `vessels.csv`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vessel {
    pub field: String,
    pub sample: String,
    pub region: String,
    pub channel: u32,
    pub vessel: u32,
    pub area_um2: Option<f64>,
    pub diameter_um: Option<f64>,
    pub longest_um: Option<f64>,
    pub lumen_um2: Option<f64>,
    pub ring_fraction: Option<f64>,
    pub covered: Option<bool>,
    /// False for a vessel touching the bottom or right edge, left out of
    /// the counts (the counting frame, question 539).
    pub counted: Option<bool>,
}

/// Areas summed over whole fields: tissue and each marker's positive area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AreaSum {
    pub tissue_um2: f64,
    /// By Channels row.
    pub positive_um2: BTreeMap<u32, f64>,
}

impl AreaSum {
    pub fn share(&self, channel: u32) -> Option<f64> {
        (self.tissue_um2 > 0.0)
            .then(|| self.positive_um2.get(&channel).copied().unwrap_or(0.0) / self.tissue_um2)
    }
}

/// A group of vessels' summary.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VesselSum {
    pub count: u64,
    pub median_um2: Option<f64>,
    pub covered: u64,
    pub judged: u64,
}

impl VesselSum {
    pub fn of<'a>(vessels: impl Iterator<Item = &'a Vessel>) -> VesselSum {
        let mut sizes = Vec::new();
        let (mut covered, mut judged, mut count) = (0, 0, 0);
        for v in vessels {
            count += 1;
            if let Some(a) = v.area_um2 {
                sizes.push(a);
            }
            if let Some(c) = v.covered {
                judged += 1;
                covered += u64::from(c);
            }
        }
        VesselSum {
            count,
            median_um2: median(&mut sizes),
            covered,
            judged,
        }
    }

    pub fn covered_share(&self) -> Option<f64> {
        (self.judged > 0).then(|| self.covered as f64 / self.judged as f64)
    }
}

pub fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

/// The saved `areas.csv` and `vessels.csv`, read and summed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AreaTables {
    /// Whole fields over the experiment.
    pub all: AreaSum,
    /// Whole fields by sample, in the tables' order.
    pub by_sample: Vec<(String, AreaSum)>,
    /// By region name (fields' regions pooled).
    pub by_region: Vec<(String, AreaSum)>,
    /// Whole fields, each on its own.
    pub by_field: Vec<(String, AreaSum)>,
    /// Every vessel profile in whole fields.
    pub vessels: Vec<Vessel>,
    pub area_rows: usize,
    pub vessel_rows: usize,
}

impl AreaTables {
    pub fn read(areas_csv: &str, vessels_csv: &str) -> AreaTables {
        let mut t = AreaTables::default();
        let mut samples: Vec<(String, AreaSum)> = Vec::new();
        let mut regions: Vec<(String, AreaSum)> = Vec::new();
        let rows = csv_rows(areas_csv);
        t.area_rows = rows.len();
        for row in &rows {
            let region = text(row, "region");
            let name = text(row, "region_name");
            let sample = text(row, "sample");
            let sum = if region.is_empty() {
                let at = match samples.iter().position(|(s, _)| *s == sample) {
                    Some(i) => i,
                    None => {
                        samples.push((sample, AreaSum::default()));
                        samples.len() - 1
                    }
                };
                add(&mut t.all, row);
                let field = text(row, "field");
                let here = match t.by_field.iter().position(|(f, _)| *f == field) {
                    Some(i) => i,
                    None => {
                        t.by_field.push((field, AreaSum::default()));
                        t.by_field.len() - 1
                    }
                };
                add(&mut t.by_field[here].1, row);
                &mut samples[at].1
            } else {
                let at = match regions.iter().position(|(s, _)| *s == name) {
                    Some(i) => i,
                    None => {
                        regions.push((name, AreaSum::default()));
                        regions.len() - 1
                    }
                };
                &mut regions[at].1
            };
            add(sum, row);
        }
        t.by_sample = samples;
        t.by_region = regions;
        let rows = csv_rows(vessels_csv);
        t.vessel_rows = rows.len();
        t.vessels = rows
            .iter()
            .filter(|r| text(r, "region").is_empty())
            .filter_map(|r| {
                Some(Vessel {
                    field: text(r, "field"),
                    sample: text(r, "sample"),
                    region: text(r, "region"),
                    channel: num(r, "channel")? as u32,
                    vessel: num(r, "vessel").unwrap_or_default() as u32,
                    area_um2: num(r, "area_um2"),
                    diameter_um: num(r, "diameter_um"),
                    longest_um: num(r, "longest_um"),
                    lumen_um2: num(r, "lumen_um2"),
                    ring_fraction: num(r, "ring_fraction"),
                    covered: match text(r, "covered").as_str() {
                        "True" | "true" | "1" => Some(true),
                        "False" | "false" | "0" => Some(false),
                        _ => None,
                    },
                    counted: match text(r, "counted").as_str() {
                        "True" | "true" | "1" => Some(true),
                        "False" | "false" | "0" => Some(false),
                        _ => None,
                    },
                })
            })
            .collect();
        t
    }

    /// One marker's vessels, over the experiment or in one sample.
    pub fn vessels_of(&self, channel: u32, sample: Option<&str>) -> VesselSum {
        VesselSum::of(
            self.vessels
                .iter()
                .filter(|v| v.channel == channel && sample.is_none_or(|s| v.sample == s))
                .filter(|v| v.counted != Some(false)),
        )
    }

    /// Vessels per mm² of tissue.
    pub fn density(&self, channel: u32, sample: Option<&str>) -> Option<f64> {
        let tissue = match sample {
            None => self.all.tissue_um2,
            Some(s) => self
                .by_sample
                .iter()
                .find(|(n, _)| n == s)
                .map(|(_, a)| a.tissue_um2)?,
        };
        (tissue > 0.0).then(|| self.vessels_of(channel, sample).count as f64 / (tissue / 1e6))
    }
}

fn add(sum: &mut AreaSum, row: &BTreeMap<String, String>) {
    match num(row, "channel") {
        None => sum.tissue_um2 += num(row, "tissue_um2").unwrap_or(0.0),
        Some(c) => {
            *sum.positive_um2.entry(c as u32).or_default() +=
                num(row, "positive_um2").unwrap_or(0.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREAS: &str = "field,sample,region,region_name,channel,tissue_um2,positive_um2,positive_fraction\r\n\
        f1,A,,,,1000000,,\r\n\
        f1,A,,,1,1000000,50000,0.05\r\n\
        f1,A,r1,\"Tumour, core\",,400000,,\r\n\
        f1,A,r1,\"Tumour, core\",1,400000,30000,0.075\r\n\
        f2,B,,,,500000,,\r\n\
        f2,B,,,1,500000,10000,0.02\r\n";
    const VESSELS: &str = "field,sample,region,region_name,channel,coverage_channel,vessel,area_um2,diameter_um,longest_um,lumen_um2,ring_um2,ring_positive_um2,ring_fraction,covered\r\n\
        f1,A,,,1,2,1,100,11,14,20,50,20,0.4,True\r\n\
        f1,A,,,1,2,2,300,19,25,,50,5,0.1,False\r\n\
        f1,A,r1,x,1,2,1,100,11,14,20,50,20,0.4,True\r\n\
        f2,B,,,1,2,1,200,16,20,,50,30,0.6,True\r\n";

    #[test]
    fn tables_sum_whole_fields_and_keep_regions_apart() {
        let t = AreaTables::read(AREAS, VESSELS);
        assert_eq!(t.all.tissue_um2, 1_500_000.0);
        assert!((t.all.share(1).unwrap() - 0.04).abs() < 1e-9);
        assert_eq!(t.by_sample.len(), 2);
        assert_eq!(t.by_region[0].0, "Tumour, core");
        assert_eq!(t.by_region[0].1.positive_um2[&1], 30000.0);
        let all = t.vessels_of(1, None);
        assert_eq!((all.count, all.covered, all.judged), (3, 2, 3));
        assert_eq!(all.median_um2, Some(200.0));
        assert!((t.density(1, Some("A")).unwrap() - 2.0).abs() < 1e-9);
        assert!((t.density(1, None).unwrap() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn quotes_hold_commas_and_doubled_quotes() {
        let rows = csv_rows("a,b\n\"x, \"\"y\"\"\",2\n");
        assert_eq!(rows[0]["a"], "x, \"y\"");
        assert_eq!(rows[0]["b"], "2");
    }
}
