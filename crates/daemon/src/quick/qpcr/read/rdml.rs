//! RDML, the open format for qPCR data ([P6]): a zip holding
//! `rdml_data.xml` (or the XML itself), versions 1.1 to 1.3. Samples carry
//! their type (`unkn`, `ntc`, `nrt`, `std`, `pos`, `neg`...), each run is a
//! plate with its `pcrFormat`, and each reaction (`react`, numbered along
//! the rows) holds one `data` for each target with its `cq`; `-1` or no
//! `cq` is no Cq. Makers fill it in differently ([P3, P7]), so anything
//! missing is read as missing, never filled in.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, bail};
use roxmltree::{Document, Node, ParsingOptions};
use sandhill_proto::{QpcrLayout, QpcrPlate, QpcrRole, QpcrWell};

use super::values::{number, well_of_number};

/// The XML of an RDML file is at most this large.
const MAX_XML: u64 = 256 * 1024 * 1024;

/// A zip with an RDML part, or an XML file whose root is `rdml`.
pub(crate) fn looks(path: &Path) -> bool {
    xml(path).is_ok_and(|text| text.contains("<rdml") || text.contains(":rdml"))
}

fn xml(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)?;
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .context("This RDML file isn't a readable zip.")?;
        let names: Vec<String> = zip
            .file_names()
            .filter_map(|n| n.ok().map(|n| n.into_owned()))
            .collect();
        let name = names
            .iter()
            .find(|n| n.eq_ignore_ascii_case("rdml_data.xml"))
            .or_else(|| {
                names
                    .iter()
                    .find(|n| n.to_ascii_lowercase().ends_with(".xml"))
            })
            .context("This RDML file holds no XML.")?;
        let file = zip.by_name(name)?;
        let mut text = String::new();
        file.take(MAX_XML)
            .read_to_string(&mut text)
            .context("The RDML's XML isn't text.")?;
        return Ok(text);
    }
    let text = String::from_utf8(bytes).context("This RDML file isn't text.")?;
    Ok(text)
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a, 'input>(
    node: Node<'a, 'input>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'input>> + 'a {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn text_of(node: Option<Node<'_, '_>>) -> String {
    node.and_then(|n| n.text())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn role(kind: &str) -> QpcrRole {
    match kind.trim().to_ascii_lowercase().as_str() {
        "ntc" => QpcrRole::Ntc,
        "nrt" => QpcrRole::NoRt,
        "std" => QpcrRole::Standard,
        "pos" => QpcrRole::Positive,
        "neg" | "nac" | "ntp" => QpcrRole::Negative,
        "opt" => QpcrRole::NotUsed,
        _ => QpcrRole::Sample,
    }
}

pub(crate) fn read(path: &Path, file: &str, file_name: &str) -> Result<Vec<QpcrPlate>> {
    let text = xml(path)?;
    let doc = Document::parse_with_options(
        &text,
        ParsingOptions {
            allow_dtd: false,
            ..ParsingOptions::default()
        },
    )
    .with_context(|| format!("{file_name} isn't readable RDML."))?;
    let root = doc.root_element();
    if root.tag_name().name() != "rdml" {
        bail!("{file_name} isn't RDML: its root isn't rdml.");
    }
    // Each sample's type and amount.
    let mut samples: HashMap<String, (QpcrRole, Option<f64>)> = HashMap::new();
    for sample in children(root, "sample") {
        let id = sample.attribute("id").unwrap_or_default().to_string();
        let kind = role(&text_of(child(sample, "type")));
        let quantity = child(sample, "quantity")
            .and_then(|q| child(q, "value"))
            .and_then(|v| v.text())
            .and_then(|v| number(v, false));
        samples.insert(id, (kind, quantity));
    }
    let version = root.attribute("version").map(str::to_string);
    let mut plates = Vec::new();
    for experiment in children(root, "experiment") {
        for run in children(experiment, "run") {
            let run_id = run.attribute("id").unwrap_or_default().to_string();
            let format = child(run, "pcrFormat");
            let rows: u32 = text_of(format.and_then(|f| child(f, "rows")))
                .parse()
                .unwrap_or(8);
            let cols: u32 = text_of(format.and_then(|f| child(f, "columns")))
                .parse()
                .unwrap_or(12);
            let size = if rows * cols > 96 { 384 } else { 96 };
            let machine = Some(text_of(child(run, "instrument"))).filter(|m| !m.is_empty());
            let mut wells = Vec::new();
            for react in children(run, "react") {
                let Some(number_at) = react.attribute("id").and_then(|i| i.trim().parse().ok())
                else {
                    continue;
                };
                let Some(name) = well_of_number(number_at, size) else {
                    continue;
                };
                let sample_id = child(react, "sample")
                    .and_then(|s| s.attribute("id"))
                    .unwrap_or_default()
                    .to_string();
                let (kind, quantity) = samples
                    .get(&sample_id)
                    .copied()
                    .unwrap_or((QpcrRole::Sample, None));
                for data in children(react, "data") {
                    let mut well = QpcrWell::new(name.clone());
                    well.sample = sample_id.clone();
                    well.target = child(data, "tar")
                        .and_then(|t| t.attribute("id"))
                        .unwrap_or_default()
                        .to_string();
                    well.role = kind;
                    if kind == QpcrRole::Standard {
                        well.quantity = quantity;
                    }
                    let cq_text = text_of(child(data, "cq"));
                    match number(&cq_text, false) {
                        Some(value) if value >= 0.0 => well.cq = Some(value),
                        _ => well.no_cq = cq_text,
                    }
                    if let Some(t) = child(data, "meltTemp")
                        .and_then(|t| t.text())
                        .and_then(|t| number(t, false))
                    {
                        well.melt.push(t);
                    }
                    let excluded = text_of(child(data, "excl"));
                    if !excluded.is_empty() {
                        well.omitted = true;
                        well.flags.push(excluded);
                    }
                    wells.push(well);
                }
            }
            if wells.is_empty() {
                continue;
            }
            plates.push(QpcrPlate {
                id: file.to_string(),
                file: file.to_string(),
                sheet: Some(run_id),
                layout: QpcrLayout::Rdml,
                size: Some(size),
                machine,
                software: version.as_ref().map(|v| format!("RDML {v}")),
                thresholds: Vec::new(),
                melt_file: None,
                wells,
                swap: None,
                needs_target: false,
                target_guess: None,
                table: None,
                notes: Vec::new(),
            });
        }
    }
    if plates.is_empty() {
        bail!("{file_name} holds no run with reactions.");
    }
    if plates.len() > 1 {
        for plate in &mut plates {
            plate.id = format!("{file}#{}", plate.sheet.clone().unwrap_or_default());
        }
    } else {
        plates[0].sheet = None;
    }
    for plate in &mut plates {
        plate.needs_target = plate.wells.iter().all(|w| w.target.is_empty());
        plate.swap = super::swap::detect(&plate.wells, file_name);
    }
    Ok(plates)
}
