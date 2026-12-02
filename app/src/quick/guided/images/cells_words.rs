//! Phase 2's lines, made from the record's numbers (drawn in
//! `docs/design/ui/immunofluorescence/phase2-screens-page.html`): Find the
//! cells, Check the cells, Positive cells, Compare groups and the Report.

use sandhill_proto::{
    CellDevice, CellFinder, CellPreparation, FindCellSettings, GuidedImaging, ImageChannelUse,
    ImageRole, SystemStats,
};

use super::facts::{CellProgress, CellRun, Failure, TrialAgreement};
use super::words::{n, number};
use crate::quick::guided::count;

/// The channel used as nuclei, by its marker's name ("DAPI").
pub fn nuclei_name(imaging: &GuidedImaging) -> String {
    imaging
        .channel_map
        .iter()
        .find(|m| m.use_as == ImageChannelUse::Nuclei)
        .map(|m| m.marker.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "nuclei".into())
}

/// The channel marked Cell edge, if any.
pub fn edge_name(imaging: &GuidedImaging) -> Option<String> {
    imaging
        .channel_map
        .iter()
        .find(|m| m.use_as == ImageChannelUse::CellEdge)
        .map(|m| m.marker.trim().to_string())
}

/// The fields cells are found in: the samples', then the controls'.
pub fn field_counts(imaging: &GuidedImaging) -> (usize, usize) {
    let usable = || imaging.fields.iter().filter(|f| f.exclusion.is_none());
    (
        usable().filter(|f| f.role == ImageRole::Sample).count(),
        usable().filter(|f| f.role != ImageRole::Sample).count(),
    )
}

pub fn finder_name(finder: CellFinder) -> &'static str {
    match finder {
        CellFinder::InstanSeg => "InstanSeg",
        CellFinder::Classical => "the classical way",
        CellFinder::Cellpose => "Cellpose",
    }
}

/// What the finder runs on: "This Mac’s graphics chip", "lab-server’s
/// processor".
pub fn device_words(finder: CellFinder, device: CellDevice, place: &str, server: bool) -> String {
    let chip = finder != CellFinder::Classical && device == CellDevice::Default && !server;
    format!(
        "{place}’s {}",
        if chip { "graphics chip" } else { "processor" }
    )
}

/// The step's first lines (`FIND_PROSE`).
pub fn find_prose(imaging: &GuidedImaging, settings: &FindCellSettings) -> String {
    let nuclei = nuclei_name(imaging);
    let cells = match (settings.preparation, edge_name(imaging)) {
        (CellPreparation::Culture, Some(edge)) => {
            format!("each cell is found whole from the {edge} channel")
        }
        _ => format!(
            "each cell is its nucleus grown outwards by {} µm, stopping halfway to a neighbour",
            number(settings.growth_um, 1)
        ),
    };
    format!(
        "Every nucleus is outlined in the {nuclei} channel, and {cells}. Settings are in µm, so 20× and 40× pictures are treated alike."
    )
}

/// What Find the Cells will do (`FIND_SENT`).
pub fn find_sentence(
    imaging: &GuidedImaging,
    settings: &FindCellSettings,
    place: &str,
    server: bool,
) -> String {
    let (samples, controls) = field_counts(imaging);
    let controls = if controls > 0 {
        format!(
            " and the {}",
            n(controls, "control field", "control fields")
        )
    } else {
        String::new()
    };
    let size = match settings.nucleus_diameter_um {
        Some(d) => format!("Nucleus diameter {} µm", number(d, 1)),
        None => "Nucleus size measured on the first fields".into(),
    };
    format!(
        "Finds nuclei in {} with {} on {}, in the {}{controls}. {size}; smallest nucleus {} µm²; cells grown by {} µm.",
        nuclei_name(imaging),
        finder_name(settings.finder),
        device_words(settings.finder, settings.device, place, server),
        n(samples, "field", "fields"),
        number(settings.min_nucleus_um2, 1),
        number(settings.growth_um, 1),
    )
}

/// The graphics chip's name from the device's facts ("Apple M3 Pro").
pub fn chip_name(stats: Option<&SystemStats>) -> Option<String> {
    let s = stats?;
    s.gpus
        .first()
        .map(|g| g.name.clone())
        .filter(|n| !n.trim().is_empty() && n != "Apple GPU")
        .or_else(|| (!s.cpu.model.trim().is_empty()).then(|| s.cpu.model.clone()))
}

/// Change…'s line under the finder pills.
pub fn finder_note(finder: CellFinder) -> &'static str {
    match finder {
        CellFinder::InstanSeg => {
            "A trained network from QuPath’s team; good with crowded nuclei in tissue. Code and model Apache-2.0."
        }
        CellFinder::Classical => {
            "A brightness line (Otsu’s method), then touching nuclei split at their waists. Simple to explain; best when nuclei are apart, as in most cultures."
        }
        CellFinder::Cellpose => {
            "A trained network for the hardest pictures. On request only: its models are trained on images for non-commercial use."
        }
    }
}

/// The running line: "Sample 5 of 14 · finding cells".
pub fn running_line(progress: &CellProgress) -> String {
    let rows = progress.samples();
    let total = rows.len();
    let at = rows
        .iter()
        .position(|r| r.state == "running")
        .map(|i| i + 1)
        .unwrap_or_else(|| rows.iter().filter(|r| r.state == "done").count().max(1));
    if progress.trial {
        format!(
            "Trying on {} · {}",
            n(progress.fields.len(), "field", "fields"),
            if progress.state == "running" {
                "finding cells"
            } else {
                "done"
            }
        )
    } else {
        format!("Sample {at} of {total} · finding cells")
    }
}

/// Under the running line: the samples, then the controls.
pub fn running_note(progress: &CellProgress, place: &str) -> String {
    let rows = progress.samples();
    let samples = rows.iter().filter(|r| r.role == ImageRole::Sample).count();
    let controls = rows.len() - samples;
    let on = if progress.device == "mps" {
        format!("On {place}’s graphics chip")
    } else {
        format!("On {place}’s processor")
    };
    if progress.trial {
        return format!("Up to 3 fields from different samples. {on}; you can go on meanwhile.");
    }
    let controls = if controls > 0 {
        format!(
            ", then the {}, which Positive cells needs",
            n(controls, "control", "controls")
        )
    } else {
        String::new()
    };
    format!(
        "The {}{controls}. {on}; you can go on meanwhile.",
        n(samples, "sample", "samples")
    )
}

/// The finished samples, of all: (done, total).
pub fn samples_done(progress: &CellProgress) -> (usize, usize) {
    let rows = progress.samples();
    (
        rows.iter().filter(|r| r.state == "done").count(),
        rows.len(),
    )
}

/// The trial's agreement, in words.
pub fn agreement_line(agreement: &TrialAgreement, fields: usize) -> String {
    let share = (agreement.share * 100.0).round();
    if agreement.suggest_classical {
        format!(
            "The classical way found {share}% of the same nuclei as InstanSeg on these {} (outlines overlapping by half or more). It is simpler to explain and needs no PyTorch.",
            n(fields, "field", "fields")
        )
    } else {
        format!(
            "The classical way found {share}% of the same nuclei as InstanSeg on these {}: crowded nuclei in tissue are where InstanSeg does better. InstanSeg stays.",
            n(fields, "field", "fields")
        )
    }
}

/// The finder and its model as the methods name them.
pub fn model_words(run: &CellRun) -> String {
    match run.settings.finder {
        CellFinder::InstanSeg => match &run.model {
            Some(m) => format!("InstanSeg’s fluorescence model {}", m.version),
            None => "InstanSeg".into(),
        },
        CellFinder::Cellpose => match &run.model {
            Some(m) => format!("Cellpose’s {} model", m.name),
            None => "Cellpose".into(),
        },
        CellFinder::Classical => "the classical way".into(),
    }
}

/// The median of `values` (0 when empty).
pub fn median(values: &mut [u64]) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) / 2
    }
}

/// Found the cells: the sentence under the tiles.
pub fn found_sentence(
    imaging: &GuidedImaging,
    run: &CellRun,
    place: &str,
    chip: Option<&str>,
    seconds: Option<u64>,
) -> String {
    let role = |id: &str| imaging.fields.iter().find(|f| f.id == id).map(|f| f.role);
    let sample_fields: Vec<_> = run
        .fields
        .iter()
        .filter(|f| role(&f.field) == Some(ImageRole::Sample))
        .collect();
    let control_fields: Vec<_> = run
        .fields
        .iter()
        .filter(|f| matches!(role(&f.field), Some(r) if r != ImageRole::Sample))
        .collect();
    let samples = {
        let mut names: Vec<&str> = sample_fields
            .iter()
            .filter_map(|f| imaging.fields.iter().find(|x| x.id == f.field))
            .map(|f| f.sample.as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        names.len()
    };
    let cells =
        |fs: &[&super::facts::FoundField]| fs.iter().map(|f| u64::from(f.cells)).sum::<u64>();
    let controls = if control_fields.is_empty() {
        String::new()
    } else {
        format!(
            ", and {} in the {}",
            count(cells(&control_fields)),
            n(control_fields.len(), "control field", "control fields")
        )
    };
    let device = if run.on_chip() {
        match chip {
            Some(c) => format!("{place}’s graphics chip ({c})"),
            None => format!("{place}’s graphics chip"),
        }
    } else {
        format!("{place}’s processor")
    };
    let time = seconds
        .map(|s| format!(", in {}", crate::units::duration(s as i64 * 1000)))
        .unwrap_or_default();
    let diameter = match (run.settings.nucleus_diameter_um, run.diameter()) {
        (Some(d), _) => format!(" Nucleus diameter {} µm, as set.", number(d, 1)),
        (None, Some(d)) => format!(
            " Nucleus diameter {} µm, measured on the first fields.",
            number(d, 1)
        ),
        (None, None) => String::new(),
    };
    format!(
        "Found {} cells in {} of {}{controls}, with {} on {device}{time}.{diameter} Saved each field’s cells and outlines in results/cells/.",
        count(cells(&sample_fields)),
        n(sample_fields.len(), "field", "fields"),
        n(samples, "sample", "samples"),
        model_words(run),
    )
}

/// A failure's first line, by kind.
pub fn failure_head(failure: &Failure, progress: Option<&CellProgress>) -> String {
    let done = progress.map(samples_done);
    let tools = matches!(failure.kind.as_str(), "checksum" | "no_network");
    if tools && progress.is_none() {
        return "Adding cell finding stopped.".into();
    }
    match (failure.kind.as_str(), done) {
        // Every sample was done: it stopped while finishing, after them.
        (_, Some((d, t))) if d == t && t == 1 => {
            "Finding cells stopped after its sample was done.".into()
        }
        (_, Some((d, t))) if d == t && t == 2 => {
            "Finding cells stopped after both samples were done.".into()
        }
        (_, Some((d, t))) if d == t && t > 2 => {
            format!("Finding cells stopped after all {t} samples were done.")
        }
        (_, Some((_, 0))) => "Finding cells stopped.".into(),
        ("interrupted", Some((d, t))) => format!(
            "Finding cells stopped before the end: {d} of {} were done.",
            n(t, "sample", "samples")
        ),
        (_, Some((d, t))) => format!(
            "Finding cells stopped: {d} of {} are done.",
            n(t, "sample", "samples")
        ),
        _ => "Finding cells stopped.".into(),
    }
}

/// The footer's line for a failure.
pub fn failure_footer(failure: &Failure) -> String {
    match failure.kind.as_str() {
        "graphics_chip" => "Finding cells stopped on the graphics chip.".into(),
        "checksum" => "The model download was damaged and thrown away.".into(),
        "no_network" => "The model couldn’t be fetched.".into(),
        "interrupted" => "Finding cells stopped before the end.".into(),
        "mac_too_old" => "This Mac’s macOS is too old for the graphics chip.".into(),
        "environment" => "sandhill-imaging doesn’t match the tested list.".into(),
        _ => "Finding cells stopped.".into(),
    }
}
