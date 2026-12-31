//! Every line of the immunofluorescence Guide's phase 1, made from the
//! record's numbers, as drawn in
//! `docs/design/ui/immunofluorescence/screens-page.html`.

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{
    FieldChoice, GuidedImaging, ImageAside, ImageChannel, ImageChannelUse, ImageCheckStatus,
    ImageField, ImageProjection, ImageQuality, ImageRole, ImageSampleUnit, ImageSettings,
    PixelFrom,
};

use super::area_facts::Measured;
use super::{sample_groups, usable};
use crate::quick::guided::reads::pipeline::words::listed;
use crate::quick::single_cell::python::download::decimal_size;
use crate::welcome::start_analysis::images::{format_label, formats_line};

pub const IMAGES_EXPLAINED: &str = "Check that Sandhill read every microscope file and knows which sample each picture belongs to. A field is one picture of one place; a sample is one person’s tissue, with several fields. Controls are measured but never counted as samples.";
pub const LINKED: &str = "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.";
pub const CHANNELS_PURPOSE: &str = "each channel’s marker and colour";
pub const SAMPLES_PURPOSE: &str = "groups, and what one sample is";
pub const QUALITY_PURPOSE: &str = "every picture checked before measuring";
pub const FIND_PURPOSE: &str = "an outline around every nucleus";
pub const CHECK_PURPOSE: &str = "the outlines, looked at and fixed";
pub const POSITIVE_PURPOSE: &str = "one line per marker, set once";
pub const COMPARE_PURPOSE: &str = "the samples compared, one value each";
pub const REPORT_PURPOSE: &str = "figures, tables and methods in one document";
/// The Measure menu that brings skipped cell steps back.
pub const SKIPPED_HOW: &str = "To count cells, open Channels and choose Whole cell or Nucleus only under Positive cells in a marker’s Measure menu. Find the cells, Check the cells and Positive cells then come back.";
pub const SKIPPED_FOOTER: &str = "Skipped: Channels counts no cells.";
pub const CHANNELS_EXPLAINED: &str = "Name each channel as its marker and say what it is for. Measure says what each marker is counted as: Positive cells, Positive areas and the vessels use it. The colours start from each dye’s wavelength; they are for looking only and change no numbers.";

/// Measure's note under the Channels table (questions 501, 502 and 532).
pub fn measure_note(growth_um: f64, settings: &sandhill_proto::ImageAreaSettings) -> String {
    format!(
        "Whole cell: the nucleus grown by {} µm. Positive area: the share of each field’s tissue above the marker’s line. Vessels: each separate positive piece is one vessel, covered when at least {}% of a ring {} µm out from its edge is above the coverage marker’s line.",
        number(growth_um, 1),
        number(settings.covered_fraction * 100.0, 0),
        number(settings.ring_um, 1)
    )
}

/// What a marker's name guessed in Measure (questions 502 and 533): a
/// vessel marker's guess with its coverage marker, or the cells' guess.
pub fn measure_guess_note(vessels: Option<(&str, Option<&str>)>) -> String {
    match vessels {
        Some((marker, Some(cover))) => format!(
            "{marker} marks vessels, so its name guesses Vessels, covered by {cover}, marked Guess until you change it or continue."
        ),
        Some((marker, None)) => format!(
            "{marker} marks vessels, so its name guesses Vessels, marked Guess until you change it or continue."
        ),
        None => "Nucleus only, for markers that sit in the nucleus (Ki67, a transcription factor). A marker’s name guesses which, marked Guess until you change it or continue.".into(),
    }
}

/// Measure's summary on its face: what the marker is counted as.
pub fn measure_summary(
    cells: Option<sandhill_proto::CellCompartment>,
    area: bool,
    vessels: bool,
) -> String {
    let mut parts = Vec::new();
    match cells {
        Some(sandhill_proto::CellCompartment::WholeCell) => parts.push("Cells"),
        Some(sandhill_proto::CellCompartment::Nucleus) => parts.push("Cells, nucleus"),
        None => {}
    }
    if area || vessels {
        parts.push("Area");
    }
    if vessels {
        parts.push("Vessels");
    }
    if parts.is_empty() {
        "Not measured".into()
    } else {
        parts.join(" · ")
    }
}
pub const SETTINGS_NOTE: &str = "Read from each file, never written back. A setting a file doesn’t carry shows as unknown; a scanning confocal records pixel time, not exposure. These go into the methods and into Image quality’s check of the settings across groups.";
pub const SAMPLES_EXPLAINED: &str =
    "Check which group each sample belongs to. Tissue of one person in two groups is a pair.";
pub const UNIT_NOTE: &str = "For the words of later steps and the methods.";
pub const QUALITY_EXPLAINED: &str = "Every field was checked before anything is measured, from its pixels and from the settings in its file. A warning names its fields; Leave Out a Field… keeps your reason for the report.";
pub const GO_ON: &str = "You can go on meanwhile: Sandhill tells you when the images are read.";
pub const PLAIN_TIFFS: &str = "These TIFFs carry no microscope settings, so Sandhill can’t check that every field was taken alike.";
pub const PLAIN_TIFFS_NOTE: &str = "The report says the settings weren’t in the files and that you confirmed them. Without the tick, brightness comparisons carry a line saying the settings are unknown.";
pub const SAME_SETTINGS: &str = "I used the same settings for every field";
pub const OIR_NOTE: &str = "oirfile is new (first released in 2026) and made without Olympus’s specification: compare one field’s channels and pixel size with FluoView before going on.";
pub const NO_PIXEL: &str =
    "The files carry no pixel size. Type it once: the report says it was typed in.";
pub const PIXEL_FOR_ALL: &str =
    "Used for every image, in place of the files’ own. Leave it empty to use theirs.";
pub const PIXEL_HINT: &str = "· from the microscope’s software or the objective and camera";
pub const DISPLAY_ONLY_NOTE: &str = "They are kept, with a warning: counts and areas can be measured, but brightness can’t, since display pictures are stretched and rounded. The microscope’s own files would allow brightness too.";
pub const UNREADABLE_NOTE: &str = "Export them as OME-TIFF from the microscope’s software, then choose that folder. A reader for files like these, Bio-Formats, comes in a later version, only if you ask for it.";
/// Footer while only display pictures are there (question 481).
pub const DISPLAY_CHOICE: &str = "Choose the microscope files, or go on without brightness.";
/// Once Go On Without Brightness is chosen.
pub const WITHOUT_BRIGHTNESS: &str = "Going on without brightness: counts and areas are measured, brightness isn’t. The methods say so.";
pub const ENDINGS_EXPLAINED: &str = "How the files’ names end, one ending per channel, in channel order, separated by commas: for example _w1, _w2 or -DAPI, -CD31. A long ID after the channel, as an ImageXpress writes, is passed over.";
pub const AUTOFLUORESCENCE_NOTE: &str = "Small round objects shining in every channel alike, often inside vessels: most likely red blood cells. Lipofuscin and elastin glow too, most in older tissue. A cell can truly carry every marker, so look before leaving them out.";
pub const LEAVE_OUT_BRIGHT: &str = "Leave Out Objects Bright in Every Channel";

// Explanations that name only what is measured (Juanjose, 2026-12-27).

/// Positive areas in the step list, before it has run.
pub fn areas_purpose(m: Measured) -> &'static str {
    if m.only_areas() {
        "tissue and positive areas"
    } else {
        "tissue, positive areas and vessels"
    }
}

/// Why a cell step is skipped, on its page.
pub fn skipped_why(m: Measured) -> String {
    format!(
        "Skipped: only {} measured. No marker’s Measure menu in Channels counts cells, so no cells are found, and Compare groups and the Report leave cells out.",
        areas_are(m)
    )
}

/// The same in the step list, under the pointer.
pub fn skipped_tip(m: Measured) -> String {
    format!("Only {} measured: Channels counts no cells.", areas_are(m))
}

fn areas_are(m: Measured) -> &'static str {
    if m.only_areas() {
        "areas are"
    } else {
        "areas and vessels are"
    }
}

/// Positive areas' explanation.
pub fn areas_explained(m: Measured) -> String {
    format!(
        "The share of each field’s tissue above one line per marker{}. Fields are pooled per sample{}.",
        if m.only_areas() {
            ""
        } else {
            ", and the vessels: each separate positive piece is one vessel"
        },
        if m.cells { ", as for cells" } else { "" }
    )
}

/// How the tissue is found, where it isn't the whole field.
pub fn tissue_found(
    m: Measured,
    nuclei: bool,
    settings: &sandhill_proto::ImageAreaSettings,
) -> String {
    format!(
        "Tissue: where {}any channel in use is above its background, smoothed by {} µm so that the dim tissue between the cells counts. Dark gaps up to {} µm wide count too, wider holes such as tears don’t. {}",
        if nuclei { "there are nuclei or " } else { "" },
        number(settings.tissue_smoothing_um, 1),
        number(settings.tissue_gap_um, 0),
        if m.vessels {
            "A vessel’s lumen counts whatever its size: it is added when the vessels are measured."
        } else {
            "A wide open lumen is left out as well, as no vessels are measured."
        }
    )
}

/// Positive areas' footer until the job says which field it is at.
pub fn measuring_areas(m: Measured) -> &'static str {
    if m.only_areas() {
        "Measuring areas"
    } else {
        "Measuring areas and vessels"
    }
}

/// What to look at in Positive areas.
pub fn areas_look_at(m: Measured) -> &'static str {
    if m.only_areas() {
        "Whether the edge follows the signal in a field of each group, with no background let in and no weak parts lost. The image view shows it on every field."
    } else {
        "Whether the edge follows the vessel walls in a field of each group, not the background between them. The image view shows it on every field."
    }
}

/// Under the settings by group (question 548: counts and areas carry the
/// warning too).
pub fn settings_by_group_note(m: Measured) -> String {
    let what: Vec<&str> = [
        (m.cells, "positive cells"),
        (m.areas, "area"),
        (m.vessels, "vessels"),
    ]
    .into_iter()
    .filter_map(|(on, what)| on.then_some(what))
    .collect();
    let carry = if what == ["area"] { "carries" } else { "carry" };
    format!(
        "A difference that follows the groups can’t be told apart from a real change. That marker’s brightness can’t be compared, and the same line is a lower bar at the higher gain: its {} {carry} the warning in Compare groups and the report. A new set of pictures with one setting would settle it.",
        and_list(&what)
    )
}

/// What a flat-field correction changes.
pub fn corrected_pictures(m: Measured) -> String {
    let what: Vec<&str> = [
        (m.cells, "brightness"),
        (m.areas, "positive areas"),
        (m.vessels, "vessels"),
    ]
    .into_iter()
    .filter_map(|(on, what)| on.then_some(what))
    .collect();
    let mut s = and_list(&what);
    s[..1].make_ascii_uppercase();
    format!(
        "{s} {} the corrected pictures.{} The microscope files are never changed, and the methods say how it was done.",
        if what == ["brightness"] {
            "uses"
        } else {
            "use"
        },
        if m.cells {
            " The cells stay as found, with their fixes."
        } else {
            ""
        }
    )
}

/// The first step that a change in Image quality puts out of date.
pub fn first_out_of_date(m: Measured) -> &'static str {
    if m.cells {
        "Positive cells"
    } else {
        "Positive areas"
    }
}

/// "1 field", "76 fields".
pub fn n(count: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        crate::quick::guided::count(count as u64),
        if count == 1 { one } else { many }
    )
}

/// A number as people read it: no trailing zeros, at most `places`.
pub fn number(value: f64, places: usize) -> String {
    let s = format!("{value:.places$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// "8", "8 to 14".
pub fn span(values: impl IntoIterator<Item = u32>) -> Option<String> {
    let values: BTreeSet<u32> = values.into_iter().collect();
    let (first, last) = (*values.first()?, *values.last()?);
    Some(if first == last {
        crate::quick::guided::count(u64::from(first))
    } else {
        format!(
            "{} to {}",
            crate::quick::guided::count(u64::from(first)),
            crate::quick::guided::count(u64::from(last))
        )
    })
}

/// A file's name, without its folders.
pub fn file_name(path: &str) -> &str {
    crate::welcome::base_name(path)
}

/// What a role reads as in Your images' table.
pub fn role_label(role: ImageRole) -> &'static str {
    match role {
        ImageRole::Sample => "Sample",
        ImageRole::NoPrimary => "No-primary control",
        ImageRole::Isotype => "Isotype control",
        ImageRole::SingleStained => "Single-stained control",
    }
}

pub const ROLES: [ImageRole; 4] = [
    ImageRole::Sample,
    ImageRole::NoPrimary,
    ImageRole::Isotype,
    ImageRole::SingleStained,
];

/// What a channel's use reads as.
pub fn use_label(use_as: ImageChannelUse) -> &'static str {
    match use_as {
        ImageChannelUse::Nuclei => "Nuclei",
        ImageChannelUse::CellEdge => "Cell edge",
        ImageChannelUse::Marker => "Marker",
        ImageChannelUse::NotUsed => "Not used",
    }
}

pub const USES: [ImageChannelUse; 4] = [
    ImageChannelUse::Nuclei,
    ImageChannelUse::CellEdge,
    ImageChannelUse::Marker,
    ImageChannelUse::NotUsed,
];

/// How the fields were chosen, as offered.
pub fn choice_label(choice: FieldChoice) -> &'static str {
    match choice {
        FieldChoice::RandomOrFixed => "At random, or by a fixed pattern",
        FieldChoice::ByNuclei => "By eye, looking at the nuclei only",
        FieldChoice::ByStaining => "By eye, looking at the staining",
        FieldChoice::NotRecorded => "Not recorded",
    }
}

pub const CHOICES: [FieldChoice; 4] = [
    FieldChoice::RandomOrFixed,
    FieldChoice::ByNuclei,
    FieldChoice::ByStaining,
    FieldChoice::NotRecorded,
];

/// The quiet line under the choices.
pub fn choice_note(choice: FieldChoice) -> &'static str {
    if choice == FieldChoice::ByStaining {
        "Looking at the staining while choosing can favour one group: the report says how they were chosen."
    } else {
        "For the methods; it changes no numbers."
    }
}

pub fn unit_label(unit: ImageSampleUnit) -> &'static str {
    match unit {
        ImageSampleUnit::Animal => "An animal",
        ImageSampleUnit::Person => "A person",
        ImageSampleUnit::IndependentExperiment => "An independent experiment",
    }
}

pub const UNITS: [ImageSampleUnit; 3] = [
    ImageSampleUnit::Animal,
    ImageSampleUnit::Person,
    ImageSampleUnit::IndependentExperiment,
];

fn unit_plural(unit: ImageSampleUnit) -> &'static str {
    match unit {
        ImageSampleUnit::Animal => "animals",
        ImageSampleUnit::Person => "people",
        ImageSampleUnit::IndependentExperiment => "experiments",
    }
}

// ---- Your images ---------------------------------------------------------------

/// The folder the images came from: the sources' common folder.
pub fn images_folder(imaging: &GuidedImaging) -> String {
    let mut sources = imaging.sources.iter().map(|s| {
        s.source
            .strip_suffix(&s.relative)
            .unwrap_or(&s.source)
            .trim_end_matches('/')
            .to_string()
    });
    let first = sources.next().unwrap_or_default();
    sources.fold(first, |common, next| {
        let mut parts = Vec::new();
        for (a, b) in common.split('/').zip(next.split('/')) {
            if a != b {
                break;
            }
            parts.push(a);
        }
        parts.join("/")
    })
}

fn total_bytes(imaging: &GuidedImaging) -> u64 {
    imaging.sources.iter().map(|s| s.bytes).sum()
}

/// Before anything is read: "79 files found in … and below it, by their
/// names: 78 Zeiss .czi and 1 JPEG, 7.1 GB."
pub fn found_by_name(imaging: &GuidedImaging) -> String {
    format!(
        "{} found in {} and below it, by their names: {}, {}.",
        n(imaging.sources.len(), "file", "files"),
        images_folder(imaging),
        formats_line(&imaging.sources),
        decimal_size(total_bytes(imaging))
    )
}

/// "Their channels, samples and settings are read with sandhill-imaging,
/// which isn’t on this Mac yet."
pub fn not_there_yet(device: &str) -> String {
    format!(
        "Their channels, samples and settings are read with sandhill-imaging, which isn’t on {} yet.",
        lower_mac(device)
    )
}

/// "this Mac" inside a sentence; a server's name as it is.
pub fn lower_mac(device: &str) -> String {
    if device == "This Mac" {
        "this Mac".into()
    } else {
        device.into()
    }
}

/// After reading: "79 files found in … and below it: 76 fields read, all
/// Zeiss .czi from one LSM 980."
pub fn read_line(imaging: &GuidedImaging) -> String {
    let fields: Vec<&ImageField> = imaging.fields.iter().collect();
    let mut formats: BTreeMap<&str, usize> = BTreeMap::new();
    for field in &fields {
        *formats.entry(field.format.as_str()).or_default() += 1;
    }
    let microscopes: BTreeSet<&str> = fields
        .iter()
        .filter_map(|f| f.serial_settings.get("microscope").map(String::as_str))
        .collect();
    let what = match formats.len() {
        0 => String::new(),
        1 => {
            let (format, count) = formats.iter().next().expect("one format");
            let label = format_label(format, *count);
            let all = if *count > 1 { "all " } else { "" };
            match (microscopes.len(), microscopes.iter().next()) {
                (1, Some(scope))
                    if fields.len()
                        == fields
                            .iter()
                            .filter(|f| f.serial_settings.contains_key("microscope"))
                            .count() =>
                {
                    format!(", {all}{label} from one {}", short_microscope(scope))
                }
                _ => format!(", {all}{label}"),
            }
        }
        _ => {
            let parts: Vec<String> = formats
                .iter()
                .map(|(format, count)| format!("{count} {}", format_label(format, *count)))
                .collect();
            format!(": {}", listed(&parts))
        }
    };
    format!(
        "{} found in {} and below it: {} read{what}.",
        n(imaging.sources.len(), "file", "files"),
        images_folder(imaging),
        n(fields.len(), "field", "fields"),
    )
}

/// "Zeiss LSM 980" → "LSM 980", as the drawing says it after "Zeiss .czi".
fn short_microscope(name: &str) -> &str {
    for maker in ["Zeiss ", "Leica ", "Nikon ", "Olympus ", "Evident "] {
        if let Some(rest) = name.strip_prefix(maker) {
            return rest;
        }
    }
    name
}

/// The sample fields' channel counts agree (and their names, when given).
pub fn same_channels(imaging: &GuidedImaging) -> Option<String> {
    // The originals; pictures saved for display when there are none.
    let samples = || usable(imaging).filter(|f| f.role == ImageRole::Sample);
    let mut fields: Vec<&ImageField> = samples().filter(|f| !f.display_only).collect();
    if fields.is_empty() {
        fields = samples().collect();
    }
    let first = fields.first()?;
    let count = first.channels.len();
    if fields.iter().all(|f| f.channels.len() == count) {
        Some(format!(
            "Every field has the same {} in the same order.",
            n(count, "channel", "channels")
        ))
    } else {
        None
    }
}

/// The guesses' line, with an example from the record.
pub fn guesses(imaging: &GuidedImaging) -> String {
    let example = imaging
        .fields
        .iter()
        .find(|f| f.role == ImageRole::Sample)
        .and_then(|f| {
            let file = file_name(&f.planes.first()?.file).to_string();
            (file != f.sample).then(|| format!(" ({file} gives {})", f.sample))
        })
        .unwrap_or_default();
    format!(
        "The samples and controls are guesses from the names{example}. Check them, then Confirm the Samples."
    )
}

fn control_words(imaging: &GuidedImaging) -> Option<String> {
    let groups = sample_groups(imaging);
    let controls: Vec<ImageRole> = groups
        .iter()
        .filter(|(_, role, _)| *role != ImageRole::Sample)
        .map(|(_, role, _)| *role)
        .collect();
    if controls.is_empty() {
        return None;
    }
    let kinds: BTreeSet<&str> = controls
        .iter()
        .map(|role| match role {
            ImageRole::NoPrimary => "no-primary",
            ImageRole::Isotype => "isotype",
            ImageRole::SingleStained => "single-stained",
            ImageRole::Sample => "",
        })
        .collect();
    let kind = if kinds.len() == 1 {
        format!("{} ", kinds.iter().next().expect("one kind"))
    } else {
        String::new()
    };
    Some(format!(
        "{} {kind}{}",
        controls.len(),
        if controls.len() == 1 {
            "control"
        } else {
            "controls"
        }
    ))
}

/// "Samples confirmed: 12 samples and 2 no-primary controls."
pub fn confirmed(imaging: &GuidedImaging) -> String {
    let samples = sample_groups(imaging)
        .iter()
        .filter(|(_, role, _)| *role == ImageRole::Sample)
        .count();
    match control_words(imaging) {
        Some(controls) => format!(
            "Samples confirmed: {} and {controls}.",
            n(samples, "sample", "samples")
        ),
        None => format!("Samples confirmed: {}.", n(samples, "sample", "samples")),
    }
}

fn pixel_words(fields: &[&ImageField], settings: &ImageSettings) -> Option<String> {
    let sizes: BTreeSet<String> = fields
        .iter()
        .filter_map(|f| settings.pixel_um(f)[0])
        .map(|um| number(um, 2))
        .collect();
    match sizes.len() {
        0 => None,
        1 => Some(format!(
            "at {} µm per pixel",
            sizes.iter().next().expect("one size")
        )),
        _ => Some(format!(
            "at {} to {} µm per pixel",
            sizes.iter().next().expect("first"),
            sizes.iter().last().expect("last")
        )),
    }
}

fn bits_words(fields: &[&ImageField]) -> Option<String> {
    let bits: BTreeSet<u8> = fields
        .iter()
        .flat_map(|f| f.channels.iter())
        .map(|c| c.bit_depth.unwrap_or(c.stored_bits))
        .collect();
    let (first, last) = (*bits.first()?, *bits.last()?);
    Some(if first == last {
        format!("{first}-bit")
    } else {
        format!("{first}- to {last}-bit")
    })
}

/// "76 fields from 12 samples and 2 controls · 4 channels · 1024 × 1024 at
/// 0.31 µm per pixel · 8 to 14 slices · 12-bit · 7.1 GB; 3 files set aside".
pub fn summary(imaging: &GuidedImaging) -> String {
    let fields: Vec<&ImageField> = usable(imaging).collect();
    let groups = sample_groups(imaging);
    let samples = groups
        .iter()
        .filter(|(_, role, _)| *role == ImageRole::Sample)
        .count();
    let controls = groups.len() - samples;
    let mut parts = vec![if controls > 0 {
        format!(
            "{} from {} and {}",
            n(fields.len(), "field", "fields"),
            n(samples, "sample", "samples"),
            n(controls, "control", "controls")
        )
    } else {
        format!(
            "{} from {}",
            n(fields.len(), "field", "fields"),
            n(samples, "sample", "samples")
        )
    }];
    if let Some(channels) = span(fields.iter().map(|f| f.channels.len() as u32)) {
        parts.push(format!(
            "{channels} {}",
            if channels == "1" {
                "channel"
            } else {
                "channels"
            }
        ));
    }
    let sizes: BTreeSet<(u32, u32)> = fields.iter().map(|f| (f.width, f.height)).collect();
    let size = match (sizes.first(), sizes.last()) {
        (Some(a), Some(b)) if a == b => Some(format!("{} × {}", a.0, a.1)),
        (Some(a), Some(b)) => Some(format!("{} × {} to {} × {}", a.0, a.1, b.0, b.1)),
        _ => None,
    };
    let pixel = pixel_words(&fields, &imaging.settings);
    match (size, pixel) {
        (Some(size), Some(pixel)) => parts.push(format!("{size} {pixel}")),
        (Some(size), None) => parts.push(format!("{size} · no pixel size")),
        _ => {}
    }
    if let Some(slices) = span(fields.iter().map(|f| f.slices)) {
        parts.push(if slices == "1" {
            "single planes".into()
        } else {
            format!("{slices} slices")
        });
    }
    if let Some(bits) = bits_words(&fields) {
        parts.push(bits);
    }
    parts.push(decimal_size(total_bytes(imaging)));
    let mut line = parts.join(" · ");
    let aside = imaging.aside.len();
    if aside > 0 {
        line.push_str(&format!("; {} set aside", n(aside, "file", "files")));
    }
    line
}

/// A set-aside file's mark: can't be read (with how to export it), or a
/// warning.
pub fn aside_unreadable(aside: &ImageAside) -> bool {
    aside.export.is_some()
}

/// A set-aside file's line after its name.
pub fn aside_reason(aside: &ImageAside) -> String {
    let reason = plain_reason(&aside.reason);
    let reason = reason.trim_end_matches('.');
    match &aside.export {
        Some(export) => format!("{reason}. {export}"),
        None => format!("{reason}."),
    }
}

/// "P01_N_field01 to 06.czi", "NoPrimary_N_field01 and 02.czi",
/// "donor1.lif: series 1 to 6".
pub fn files_cell(fields: &[&ImageField]) -> String {
    let mut files: Vec<&str> = fields
        .iter()
        .filter_map(|f| f.planes.first().map(|p| file_name(&p.file)))
        .collect();
    files.dedup();
    match files.as_slice() {
        [] => String::new(),
        [one] if fields.len() > 1 => {
            let series = span(
                fields
                    .iter()
                    .filter_map(|f| f.planes.first().map(|p| p.series + 1)),
            )
            .unwrap_or_default();
            format!("{one}: series {series}")
        }
        [one] => (*one).to_string(),
        [first, .., last] => {
            let joiner = if files.len() == 2 { "and" } else { "to" };
            let (stem, ext) = split_ext(first);
            let (last_stem, last_ext) = split_ext(last);
            let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            let prefix = &stem[..stem.len() - digits];
            if digits > 0 && ext == last_ext && last_stem.starts_with(prefix) {
                format!("{stem} {joiner} {}{ext}", &last_stem[prefix.len()..])
            } else {
                format!("{first} {joiner} {last}")
            }
        }
    }
}

/// A field whose channels came from separate files, joined by the ends of
/// their names.
pub struct Joined<'a> {
    pub field: &'a ImageField,
    /// Its channel files' names, in channel order.
    pub files: Vec<&'a str>,
    /// The ending each file was joined by ("_w1").
    pub endings: Vec<String>,
}

/// The fields joined from one-channel files.
pub fn joined(imaging: &GuidedImaging) -> Vec<Joined<'_>> {
    let custom = &imaging.settings.channel_endings;
    imaging
        .fields
        .iter()
        .filter_map(|field| {
            let mut planes: Vec<_> = field.planes.iter().collect();
            planes.sort_by_key(|p| p.channel);
            let mut files: Vec<&str> = Vec::new();
            for plane in planes {
                let name = file_name(&plane.file);
                if !files.contains(&name) {
                    files.push(name);
                }
            }
            (files.len() > 1).then(|| Joined {
                field,
                endings: endings_of(&files, custom),
                files,
            })
        })
        .collect()
}

/// The ending each file was joined by: the person's own when they gave
/// them, else what differs between the names from the last `_`, `-`,
/// space or dot before it, past a long ID after the channel.
pub fn endings_of(files: &[&str], custom: &[String]) -> Vec<String> {
    let stems: Vec<&str> = files.iter().map(|f| without_id(split_ext(f).0)).collect();
    if !custom.is_empty() {
        return stems
            .iter()
            .map(|stem| {
                let lower = stem.to_lowercase();
                custom
                    .iter()
                    .find(|e| lower.ends_with(&e.to_lowercase()))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
    }
    let first = stems.first().copied().unwrap_or_default();
    let mut common = first.len();
    for stem in &stems[1..] {
        common = common.min(
            first
                .char_indices()
                .zip(stem.chars())
                .find(|((_, a), b)| a != b)
                .map_or(first.len().min(stem.len()), |((i, _), _)| i),
        );
    }
    let start = first[..common]
        .rfind(['_', '-', ' ', '.'])
        .unwrap_or(common);
    stems
        .iter()
        .map(|stem| stem.get(start..).unwrap_or_default().to_string())
        .collect()
}

/// A name without the long ID an ImageXpress writes after the channel:
/// 36 characters as 8-4-4-4-12 hex, or 32 hex after a digit.
fn without_id(stem: &str) -> &str {
    let hex = |s: &str| s.chars().all(|c| c.is_ascii_hexdigit());
    if stem.len() > 36 && stem.is_char_boundary(stem.len() - 36) {
        let (rest, id) = stem.split_at(stem.len() - 36);
        let parts: Vec<&str> = id.split('-').collect();
        if parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12]) && parts.iter().all(|p| hex(p)) {
            return rest;
        }
    }
    if stem.len() > 32 && stem.is_char_boundary(stem.len() - 32) {
        let (rest, id) = stem.split_at(stem.len() - 32);
        if hex(id) && rest.ends_with(|c: char| c.is_ascii_digit()) {
            return rest;
        }
    }
    stem
}

/// The endings in channel order, each once: "_w1, _w2".
pub fn endings_list(joined: &[Joined]) -> Vec<String> {
    let mut by_channel: Vec<String> = Vec::new();
    for j in joined {
        for ending in &j.endings {
            if !ending.is_empty() && !by_channel.contains(ending) {
                by_channel.push(ending.clone());
            }
        }
    }
    by_channel
}

/// "144 files found in … and below it: one channel per file, joined into
/// 72 fields by their names’ endings (_w1, _w2)."; when only some fields
/// were joined, "72 fields joined from one-channel files by …".
pub fn joined_line(imaging: &GuidedImaging, joined: &[Joined]) -> String {
    let endings = endings_list(joined);
    let shown = if endings.len() > 4 {
        format!("{}…", endings[..4].join(", "))
    } else {
        endings.join(", ")
    };
    if joined.len() == imaging.fields.len() {
        let files: BTreeSet<&str> = joined.iter().flat_map(|j| j.files.clone()).collect();
        let formats: BTreeSet<&str> = joined.iter().map(|j| j.field.format.as_str()).collect();
        let kind = match formats.iter().next() {
            Some(format) if formats.len() == 1 => {
                format!("{} ", format_label(format, 1))
            }
            _ => String::new(),
        };
        format!(
            "{} {kind}files found in {} and below it: one channel per file, joined into {} by their names’ endings ({shown}).",
            crate::quick::guided::count(files.len() as u64),
            images_folder(imaging),
            n(joined.len(), "field", "fields"),
        )
    } else {
        format!(
            "{} joined from one-channel files by their names’ endings ({shown}).",
            n(joined.len(), "field", "fields")
        )
    }
}

/// Nothing joined, though every field is one channel from a file of its
/// own: perhaps the names end in a way Sandhill doesn't know.
pub fn one_channel_line(imaging: &GuidedImaging) -> Option<String> {
    let fields: Vec<&ImageField> = imaging.fields.iter().collect();
    if fields.len() < 2 || !fields.iter().all(|f| f.channels.len() == 1) {
        return None;
    }
    let custom = &imaging.settings.channel_endings;
    Some(if custom.is_empty() {
        "Each file holds one channel, so each is a field of its own. If a field’s channels are in separate files, say how their names end.".into()
    } else {
        format!(
            "No files were joined by the endings {}: each file is a field of its own.",
            custom.join(", ")
        )
    })
}

/// "_w1, _w2" or "-DAPI,-CD31" typed in Change the Endings…: each ending
/// once, in order.
pub fn parse_endings(typed: &str) -> Vec<String> {
    let mut endings: Vec<String> = Vec::new();
    for part in typed.split(',') {
        let part = part.trim();
        if !part.is_empty() && !endings.iter().any(|e| e.eq_ignore_ascii_case(part)) {
            endings.push(part.to_string());
        }
    }
    endings
}

fn split_ext(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    for ext in [".ome.tiff", ".ome.tif"] {
        if lower.ends_with(ext) {
            return name.split_at(name.len() - ext.len());
        }
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

/// A row's bytes: each file once.
pub fn row_bytes(fields: &[&ImageField]) -> u64 {
    let mut seen = BTreeSet::new();
    fields
        .iter()
        .flat_map(|f| f.planes.iter().map(move |p| (p.file.as_str(), f.bytes)))
        .filter(|(file, _)| seen.insert(*file))
        .map(|(_, bytes)| bytes)
        .sum()
}

/// The thickest stack's facts, for the z-stacks card.
pub struct Stacks {
    pub slices: String,
    pub step: Option<String>,
    pub sum: u32,
    pub thick: usize,
}

pub fn stacks(imaging: &GuidedImaging) -> Option<Stacks> {
    let fields: Vec<&ImageField> = usable(imaging)
        .filter(|f| !f.display_only && f.slices > 1)
        .collect();
    let slices = span(fields.iter().map(|f| f.slices))?;
    let steps: BTreeSet<String> = fields
        .iter()
        .filter_map(|f| f.z_step_um.map(|z| number(z, 2)))
        .collect();
    let step = match steps.len() {
        0 => None,
        1 => Some(format!(
            "{} µm apart",
            format_step(steps.iter().next().expect("one"))
        )),
        _ => Some(format!(
            "{} to {} µm apart",
            format_step(steps.iter().next().expect("first")),
            format_step(steps.iter().last().expect("last"))
        )),
    };
    let sum = fields.iter().map(|f| f.sum_count).min().unwrap_or(1);
    let thick = fields
        .iter()
        .filter(|f| f.thickness_um().is_some_and(|t| t > 10.0))
        .count();
    Some(Stacks {
        slices,
        step,
        sum,
        thick,
    })
}

/// "1.0", not "1": a step reads with one decimal at least.
fn format_step(s: &str) -> String {
    if s.contains('.') {
        s.to_string()
    } else {
        format!("{s}.0")
    }
}

/// The z-stacks card's text and its warning.
pub fn stacks_text(stacks: &Stacks, projection: ImageProjection) -> (String, Option<String>) {
    let step = stacks
        .step
        .as_ref()
        .map(|s| format!(", {s}"))
        .unwrap_or_else(|| ", the z-step unknown".into());
    let text = match projection {
        ImageProjection::Projection => format!(
            "{} slices{step}. Cells and areas are found on each stack’s maximum projection; brightness is measured on the sum of the {} slices around each stack’s sharpest, so every stack adds up alike.",
            stacks.slices, stacks.sum
        ),
        ImageProjection::Sharpest => format!(
            "{} slices{step}. Cells, areas and brightness use each stack’s sharpest slice, so cells above and below it are left out.",
            stacks.slices
        ),
    };
    let warning = (stacks.thick > 0 && projection == ImageProjection::Projection).then(|| {
        format!(
            "{} thicker than 10 µm: projecting merges cells lying at different depths and makes vessels look bigger.",
            if stacks.thick == 1 {
                "1 stack is".to_string()
            } else {
                format!("{} stacks are", stacks.thick)
            }
        )
    });
    (text, warning)
}

/// The display copies' card.
pub fn copies_text(bytes: Option<u64>) -> String {
    match bytes {
        Some(0) => "None yet: Read Again makes each field’s projections, made for looking. The image view reads these, never the microscope files.".into(),
        Some(bytes) => format!(
            "{} in results/images/displays: each field’s projections, made for looking. The image view reads these, never the microscope files.",
            decimal_size(bytes)
        ),
        None => "Each field’s projections in results/images/displays, made for looking. The image view reads these, never the microscope files.".into(),
    }
}

pub const DELETE_COPIES: &str = "Delete the display copies?";
pub const DELETE_COPIES_NOTE: &str =
    "The image view can’t show these fields until Read Again makes them again.";

/// Every sample field in use is a picture saved for display: the daemon
/// takes Your images only with Go On Without Brightness.
pub fn only_display(imaging: &GuidedImaging) -> bool {
    let samples: Vec<&ImageField> = usable(imaging)
        .filter(|f| f.role == ImageRole::Sample)
        .collect();
    !samples.is_empty() && samples.iter().all(|f| f.display_only)
}

/// All its channels are in one file.
fn one_file(field: &ImageField) -> bool {
    field
        .planes
        .windows(2)
        .all(|two| two[0].file == two[1].file)
}

/// Display pictures with no microscope file beside them.
pub fn display_only(imaging: &GuidedImaging) -> Option<String> {
    if !only_display(imaging) {
        return None;
    }
    let fields: Vec<&ImageField> = usable(imaging).filter(|f| f.display_only).collect();
    let mut formats: Vec<String> = fields
        .iter()
        .map(|f| format_label(&f.format, 1))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    formats.sort();
    let merged = if fields.iter().any(|f| f.channels.len() > 1 && one_file(f)) {
        ", the channels merged"
    } else {
        ""
    };
    Some(format!(
        "These {} look saved for display (8-bit colour {}{merged}), and no microscope file is beside them.",
        n(fields.len(), "picture", "pictures"),
        listed(&formats)
    ))
}

/// Nothing readable: what was there, by kind.
pub fn nothing_readable(imaging: &GuidedImaging) -> String {
    let files: Vec<&str> = imaging.aside.iter().map(|a| a.file.as_str()).collect();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for file in &files {
        let ext = file
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        *counts.entry(ext).or_default() += 1;
    }
    let parts: Vec<String> = counts
        .iter()
        .map(|(ext, count)| {
            let label = match ext.as_str() {
                "ims" => "Imaris .ims".into(),
                "vsi" => "Olympus .vsi".into(),
                "tif" | "tiff" => format_label("tiff", *count),
                "jpg" | "jpeg" => format_label("jpeg", *count),
                other => format_label(other, *count),
            };
            format!("{count} {label}")
        })
        .collect();
    if parts.is_empty() {
        "Nothing here can be read.".into()
    } else {
        format!(
            "Nothing here can be read: {}, each set aside with its reason below.",
            listed(&parts)
        )
    }
}

/// The file of a field in use has no pixel size.
pub fn needs_pixel(imaging: &GuidedImaging) -> bool {
    usable(imaging).any(|f| !f.dab() && !own_pixel(f))
}

/// Its file has a pixel size. An older Sandhill's reading of a print
/// resolution is none.
fn own_pixel(field: &ImageField) -> bool {
    let sizes = ImageSettings::default().pixel_um(field);
    sizes.iter().all(Option::is_some)
}

/// Why a pixel size is asked for: no file has one, or only some have.
pub fn no_pixel(imaging: &GuidedImaging) -> String {
    let fields: Vec<bool> = usable(imaging).map(own_pixel).collect();
    match fields.iter().filter(|own| !**own).count() {
        none if none == fields.len() => NO_PIXEL.into(),
        1 => "1 image carries no pixel size. Type it once: the report says it was typed in.".into(),
        none => format!(
            "{none} of the {} images carry no pixel size. Type it once: the report says it was typed in.",
            fields.len()
        ),
    }
}

/// Some files have a pixel size: the typed one can stand in its place too.
pub fn has_pixel(imaging: &GuidedImaging) -> bool {
    usable(imaging).any(own_pixel)
}

/// "The pixel size comes from the microscope’s own files.": whose word it
/// is, where the files have one.
pub fn pixel_from(imaging: &GuidedImaging) -> Option<String> {
    let of: BTreeSet<Option<PixelFrom>> = usable(imaging)
        .filter(|f| own_pixel(f))
        .map(|f| f.pixel_from)
        .collect();
    if of.is_empty() {
        return None;
    }
    let named: Vec<&str> = of
        .iter()
        .map(|from| match from {
            None => "the files",
            Some(PixelFrom::Microscope) => "the microscope’s own files",
            Some(PixelFrom::Ome) => "the files’ OME data",
            Some(PixelFrom::ImageJ) => "ImageJ’s calibration in the files",
            Some(PixelFrom::Resolution) => "the TIFFs’ resolution",
        })
        .collect();
    let compare = if of.contains(&Some(PixelFrom::Resolution)) {
        " Compare it with the microscope’s software."
    } else {
        ""
    };
    Some(format!(
        "The pixel size comes from {}.{compare}",
        and_list(&named)
    ))
}

/// Any field read with the young `.oir` reader.
pub fn has_oir(imaging: &GuidedImaging) -> bool {
    usable(imaging).any(|f| f.format == "oir")
}

// ---- Channels ----------------------------------------------------------------

/// "405 / 461 nm", "— / 670 nm".
pub fn light(channel: &ImageChannel) -> String {
    let nm = |v: Option<f64>| v.map_or_else(|| "—".to_string(), |v| format!("{}", v.round()));
    // A wavelength of 0 is a file's way of saying none.
    let known = |v: Option<f64>| v.filter(|v| *v > 0.0);
    match (known(channel.excitation_nm), known(channel.emission_nm)) {
        (None, None) => "unknown".into(),
        (a, b) => format!("{} / {} nm", nm(a), nm(b)),
    }
}

/// A channel's name in the files: its name, else its dye, else "Channel N".
pub fn channel_name(channel: &ImageChannel, index: usize) -> String {
    channel
        .name
        .clone()
        .or_else(|| channel.dye.clone())
        .unwrap_or_else(|| format!("Channel {}", index + 1))
}

/// A suggested marker name from the file's, without a dye written after
/// it: "CD31 AF532" starts as "CD31" (question 533's drawing).
pub fn suggested_marker(channel: &ImageChannel, index: usize) -> String {
    sandhill_proto::without_dye(&channel_name(channel, index)).to_string()
}

/// A suggested use: the bluest channel (DAPI, Hoechst) is the nuclei's.
pub fn suggested_uses(channels: &[ImageChannel]) -> Vec<ImageChannelUse> {
    let named = |c: &ImageChannel| {
        let name = c.name.as_deref().or(c.dye.as_deref()).unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        lower.contains("dapi") || lower.contains("hoechst") || lower.contains("nuc")
    };
    let nuclei = channels.iter().position(named).or_else(|| {
        channels
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.emission_nm.map(|e| (i, e)))
            .filter(|(_, e)| *e < 500.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    });
    channels
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let name = c
                .name
                .as_deref()
                .or(c.dye.as_deref())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if Some(i) == nuclei {
                ImageChannelUse::Nuclei
            } else if name.contains("brightfield")
                || name.contains("transmitted")
                || name.contains("t-pmt")
                || name == "tl"
                || name == "dic"
            {
                ImageChannelUse::NotUsed
            } else {
                ImageChannelUse::Marker
            }
        })
        .collect()
}

/// The nuclei line under the checks. Without cells to find, the tissue
/// uses a nuclei channel when there is one and asks for none.
pub fn nuclei_line(marker: Option<&str>, cells: bool) -> (bool, String) {
    match marker.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => (
            true,
            format!(
                "{name} is the nuclei channel: {} it.",
                if cells {
                    "Find the cells and the tissue area use"
                } else {
                    "the tissue area uses"
                }
            ),
        ),
        None if cells => (
            false,
            "Choose the nuclei channel: Find the cells needs one.".into(),
        ),
        None => (
            true,
            "No nuclei channel is needed: no cells are counted, and the tissue area comes from the other channels.".into(),
        ),
    }
}

/// What the nuclei channel is for, in its Measure cell.
pub fn nuclei_for(cells: bool) -> &'static str {
    if cells {
        "Finds the cells and the tissue"
    } else {
        "Helps find the tissue"
    }
}

/// The settings a channel's files carry, in the table's order.
pub const CHANNEL_SETTINGS: [(&str, &str); 8] = [
    ("laser_power", "Laser power"),
    ("gain", "Detector gain"),
    ("offset", "Offset"),
    ("pinhole", "Pinhole"),
    ("pixel_time", "Pixel time"),
    ("averaging", "Averaging"),
    ("exposure", "Exposure"),
    ("binning", "Binning"),
];

/// One setting's values across fields: one value, a range (which differs
/// between fields: the warning colour) or unknown.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    One(String),
    Differs(String),
    Unknown,
}

/// The values of `key` across `values`: "640 V", "640 to 700 V".
pub fn setting(values: &[&str]) -> Setting {
    let distinct: BTreeSet<&str> = values.iter().copied().filter(|v| !v.is_empty()).collect();
    match distinct.len() {
        0 => Setting::Unknown,
        1 => Setting::One(distinct.iter().next().expect("one").to_string()),
        _ => {
            // Numbers with one unit read as a range; text is listed.
            let parsed: Vec<(f64, &str)> = distinct
                .iter()
                .filter_map(|v| {
                    let (num, unit) = v.split_once(' ').unwrap_or((v, ""));
                    num.parse::<f64>().ok().map(|n| (n, unit))
                })
                .collect();
            let units: BTreeSet<&str> = parsed.iter().map(|(_, u)| *u).collect();
            if parsed.len() == distinct.len() && units.len() == 1 {
                let unit = units.iter().next().expect("one unit");
                let lo = parsed.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
                let hi = parsed.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
                let suffix = if unit.is_empty() {
                    String::new()
                } else {
                    format!(" {unit}")
                };
                Setting::Differs(format!("{} to {}{suffix}", number(lo, 3), number(hi, 3)))
            } else {
                let list: Vec<String> = distinct.iter().map(|v| (*v).to_string()).collect();
                Setting::Differs(listed(&list))
            }
        }
    }
}

/// The field-wide rows under the channels' settings.
pub fn field_settings(imaging: &GuidedImaging) -> Vec<(&'static str, Setting)> {
    let fields: Vec<&ImageField> = usable(imaging)
        .filter(|f| f.role == ImageRole::Sample && !f.display_only)
        .collect();
    let values = |key: &str| -> Vec<&str> {
        fields
            .iter()
            .filter_map(|f| f.serial_settings.get(key).map(String::as_str))
            .collect()
    };
    let pixel = match pixel_words(&fields, &imaging.settings) {
        Some(words) => {
            let size = words.trim_start_matches("at ").replace(" per pixel", "");
            let z = fields
                .iter()
                .filter_map(|f| f.z_step_um)
                .map(|z| format_step(&number(z, 2)))
                .collect::<BTreeSet<_>>();
            let z = match z.len() {
                0 => String::new(),
                1 => format!("; z-step {} µm", z.iter().next().expect("one")),
                _ => format!(
                    "; z-step {} to {} µm",
                    z.iter().next().expect("first"),
                    z.iter().last().expect("last")
                ),
            };
            Setting::One(format!("{size}{z}"))
        }
        None => Setting::Unknown,
    };
    let bits = fields
        .first()
        .and_then(|f| f.channels.first())
        .map(|c| match c.bit_depth {
            Some(depth) if depth < c.stored_bits => Setting::One(format!(
                "{depth}-bit, stored in {} bits (the top step is {})",
                c.stored_bits,
                crate::quick::guided::count((1u64 << depth) - 1)
            )),
            Some(depth) => Setting::One(format!("{depth}-bit")),
            None => Setting::One(format!("{}-bit stored", c.stored_bits)),
        });
    let dates: BTreeSet<&str> = values("date")
        .into_iter()
        .map(|d| d.get(..10).unwrap_or(d))
        .collect();
    let microscope = match (setting(&values("microscope")), dates.first(), dates.last()) {
        (Setting::One(scope), Some(a), Some(b)) if a == b => Setting::One(format!("{scope}, {a}")),
        (Setting::One(scope), Some(a), Some(b)) => Setting::One(format!("{scope}, {a} to {b}")),
        (other, ..) => other,
    };
    vec![
        ("Objective", setting(&values("objective"))),
        ("Pixel size", pixel),
        ("Bit depth", bits.unwrap_or(Setting::Unknown)),
        ("Microscope", microscope),
    ]
}

// ---- Your samples ----------------------------------------------------------------

/// "12 samples · 2 tissues (Normal 6, Tumour 6) · 6 people, paired".
pub fn samples_summary(
    rows: &[(String, BTreeMap<String, String>)],
    group: Option<&str>,
    pairs: Option<&str>,
    unit: Option<ImageSampleUnit>,
) -> String {
    let mut line = n(rows.len(), "sample", "samples");
    if let Some(group) = group {
        let mut levels: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, factors) in rows {
            if let Some(level) = factors.get(group).filter(|l| !l.is_empty()) {
                *levels.entry(level.as_str()).or_default() += 1;
            }
        }
        if !levels.is_empty() {
            let listed: Vec<String> = levels.iter().map(|(l, k)| format!("{l} {k}")).collect();
            line.push_str(&format!(
                " · {} {} ({})",
                levels.len(),
                plural(group, levels.len()),
                listed.join(", ")
            ));
        }
    }
    if let Some(pairs) = pairs {
        let people: BTreeSet<&str> = rows
            .iter()
            .filter_map(|(_, f)| f.get(pairs).map(String::as_str))
            .filter(|v| !v.is_empty())
            .collect();
        let who = unit.map_or("pairs", unit_plural);
        line.push_str(&format!(" · {} {who}, paired", people.len()));
    }
    line
}

fn plural(word: &str, count: usize) -> String {
    if count == 1 || word.ends_with('s') {
        word.to_string()
    } else {
        format!("{word}s")
    }
}

/// When the record's checks have nothing to say: the ticks, and what is
/// short. The record counts the samples in each group only once a group
/// is chosen, so they are counted here before a tick says there are 2.
pub fn samples_ok(
    rows: &[(String, BTreeMap<String, String>)],
    group: Option<&str>,
    usable_fields: &[u32],
) -> (Vec<String>, Vec<String>) {
    let (mut ok, mut short) = (Vec::new(), Vec::new());
    let mut levels: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, factors) in rows {
        // A sample with no value for the group is the record's own check.
        if let Some(level) = group.map_or(Some(""), |g| {
            factors.get(g).map(String::as_str).filter(|l| !l.is_empty())
        }) {
            *levels.entry(level).or_default() += 1;
        }
    }
    let few: Vec<(&str, usize)> = levels
        .iter()
        .filter(|(_, k)| **k < 2)
        .map(|(l, k)| (*l, *k))
        .collect();
    if rows.len() < 2 {
        short.push(format!(
            "{}: Compare groups needs at least 2 samples in each group.",
            if rows.is_empty() {
                "No sample is kept"
            } else {
                "Only 1 sample"
            }
        ));
    } else if few.is_empty() {
        ok.push("At least 2 samples in each group.".to_string());
    } else {
        for (level, k) in few {
            short.push(format!(
                "{level} has only {}: Compare groups needs at least 2 in each group.",
                n(k, "sample", "samples")
            ));
        }
    }
    if let Some(span) = span(usable_fields.iter().copied()) {
        ok.push(format!("Every sample has usable fields: {span} each."));
    }
    (ok, short)
}

/// The Pairs card's line.
pub fn pairs_line(pairs: &str, group: &str, unit: Option<ImageSampleUnit>) -> String {
    let who = match unit {
        Some(ImageSampleUnit::Person) => "each person’s",
        Some(ImageSampleUnit::Animal) => "each animal’s",
        _ => "each experiment’s",
    };
    format!(
        "{pairs} pairs {who} samples across the {group} groups, so Compare groups compares them within each one (a paired test)."
    )
}

/// The Controls card's line.
pub fn controls_line(imaging: &GuidedImaging) -> Option<String> {
    let controls: Vec<(String, usize)> = sample_groups(imaging)
        .into_iter()
        .filter(|(_, role, _)| *role != ImageRole::Sample)
        .map(|(name, _, fields)| (name, fields.len()))
        .collect();
    if controls.is_empty() {
        return None;
    }
    let names: Vec<String> = controls.iter().map(|(n, _)| n.clone()).collect();
    let counts = span(controls.iter().map(|(_, k)| *k as u32)).unwrap_or_default();
    Some(format!(
        "{}, {counts} {} each: measured to set the thresholds, never counted as samples.",
        listed(&names),
        if counts == "1" { "field" } else { "fields" }
    ))
}

// ---- Image quality -----------------------------------------------------------------

/// A check's name on its row.
pub fn check_name(id: &str) -> &'static str {
    match id {
        "settings" => "Same settings across groups",
        "display_copies" => "Pictures saved for display",
        "saturation" => "Saturated pixels",
        "dim" => "Dim pictures",
        "uneven_light" => "Uneven illumination",
        "focus" => "Out of focus",
        "background" => "Background",
        "autofluorescence" => "Autofluorescence",
        "channel_order" => "Channel order",
        "balance" => "Balance",
        "bleed_through" | "single_stained_bleed" => "Bleed-through",
        "read_error" => "Pixels not read",
        _ => "Check",
    }
}

/// The order the drawn rows go in: warnings, notes, passes, later.
pub fn check_rank(status: ImageCheckStatus) -> u8 {
    match status {
        ImageCheckStatus::Warning => 0,
        ImageCheckStatus::Note => 1,
        ImageCheckStatus::Passed => 2,
        ImageCheckStatus::Later => 3,
    }
}

/// How many warnings and notes.
pub fn quality_counts(quality: &ImageQuality) -> (usize, usize) {
    let count = |s| quality.checks.iter().filter(|c| c.status == s).count();
    (
        count(ImageCheckStatus::Warning),
        count(ImageCheckStatus::Note),
    )
}

/// The rail's and the footer's words for Image quality.
pub fn quality_rail(quality: &ImageQuality) -> String {
    match quality_counts(quality) {
        (0, 0) => "No warnings".into(),
        (w, 0) => n(w, "warning", "warnings"),
        (0, k) => n(k, "note", "notes"),
        (w, k) => format!("{}, {}", n(w, "warning", "warnings"), n(k, "note", "notes")),
    }
}

pub fn quality_footer(quality: &ImageQuality) -> (bool, String) {
    match quality_counts(quality).0 {
        0 => (true, "Ready to continue".into()),
        w => (
            false,
            format!(
                "{}: look at each, then continue.",
                n(w, "warning", "warnings")
            ),
        ),
    }
}

/// A field's place for people: "P05_T · field 4".
pub fn field_place(imaging: &GuidedImaging, id: &str) -> String {
    let Some(field) = imaging.fields.iter().find(|f| f.id == id) else {
        return id.to_string();
    };
    if let Some(named) = name_in_folder(imaging, field) {
        return named;
    }
    let siblings: Vec<&ImageField> = imaging
        .fields
        .iter()
        .filter(|f| f.sample == field.sample && f.role == field.role)
        .collect();
    let at = siblings.iter().position(|f| f.id == id).unwrap_or(0) + 1;
    if siblings.len() > 1 {
        format!("{} · field {at}", field.sample)
    } else {
        field.sample.clone()
    }
}

// ---- The rail and the header ------------------------------------------------------

/// Your images' line on the rail.
pub fn images_rail(imaging: &GuidedImaging, confirmed: bool) -> String {
    if imaging.fields.is_empty() {
        if imaging.aside.is_empty() {
            return format!(
                "{} found, not read yet",
                n(imaging.sources.len(), "file", "files")
            );
        }
        return "Nothing readable".into();
    }
    if !confirmed {
        return format!(
            "{} read · samples to confirm",
            n(usable(imaging).count(), "field", "fields")
        );
    }
    let groups = sample_groups(imaging);
    let samples = groups
        .iter()
        .filter(|(_, role, _)| *role == ImageRole::Sample)
        .count();
    let controls = groups.len() - samples;
    let channels = usable(imaging)
        .map(|f| f.channels.len())
        .max()
        .unwrap_or_default();
    let mut line = format!(
        "{} from {}",
        n(usable(imaging).count(), "field", "fields"),
        n(samples, "sample", "samples")
    );
    if controls > 0 {
        line.push_str(&format!(" and {}", n(controls, "control", "controls")));
    }
    line.push_str(&format!(", {}", n(channels, "channel", "channels")));
    line
}

/// The markers in use: "DAPI, CD31, αSMA".
pub fn markers(imaging: &GuidedImaging) -> Option<String> {
    let names: Vec<String> = imaging
        .channel_map
        .iter()
        .filter(|m| m.use_as != ImageChannelUse::NotUsed && !m.marker.trim().is_empty())
        .map(|m| m.marker.trim().to_string())
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// The header's facts after the kind.
pub fn header(imaging: &GuidedImaging) -> String {
    if imaging.fields.is_empty() {
        let state = if imaging.aside.is_empty() {
            "not read yet"
        } else {
            "none readable"
        };
        return format!("{}, {state}", n(imaging.sources.len(), "file", "files"));
    }
    let samples = imaging.samples.rows.len().max(
        sample_groups(imaging)
            .iter()
            .filter(|(_, role, _)| *role == ImageRole::Sample)
            .count(),
    );
    let mut line = format!(
        "{} · {}",
        n(samples, "sample", "samples"),
        n(usable(imaging).count(), "field", "fields")
    );
    if let Some(markers) = markers(imaging) {
        line.push_str(&format!(" · {markers}"));
    }
    line
}

/// The folder chip: "tumour-vessels · 79 files".
pub fn folder_chip(imaging: &GuidedImaging) -> String {
    let folder = images_folder(imaging);
    format!(
        "{} · {}",
        file_name(&folder),
        n(imaging.sources.len(), "file", "files")
    )
}

/// A reader's own words made plain: "not a CZI file magic=b'…'" says the
/// file can't be opened, as if damaged or copied part way.
pub fn plain_reason(reason: &str) -> String {
    let lower = reason.to_ascii_lowercase();
    if lower.contains("magic=")
        || lower.starts_with("not a ")
        || lower.contains("unexpected end")
        || lower.contains("truncated")
    {
        return "can’t be read: the file is damaged or ends early, as if copied part way. Copy it again from the microscope’s computer, then Read Again".into();
    }
    let mut chars = reason.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A recorded setting's name for people: "Exposure", "Pixel size (x)".
pub fn setting_name(key: &str) -> String {
    match key {
        "bit_depth" => "Bit depth".into(),
        "exposure" => "Exposure".into(),
        "laser_power" => "Laser power".into(),
        "gain" => "Detector gain".into(),
        "offset" => "Offset".into(),
        "pinhole" => "Pinhole".into(),
        "averaging" => "Averaging".into(),
        "pixel_time" => "Pixel time".into(),
        "binning" => "Binning".into(),
        "objective" => "Objective".into(),
        "microscope" => "Microscope".into(),
        "pixel_x_um" => "Pixel size (x)".into(),
        "pixel_y_um" => "Pixel size (y)".into(),
        "z_step_um" => "Z-step".into(),
        "background" => "Background".into(),
        other => {
            let words = other.replace('_', " ");
            let mut chars = words.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        }
    }
}

/// A recorded value tidied: "0.310000 µm" reads "0.31 µm".
pub fn setting_value(value: &str) -> String {
    let (num, rest) = value.split_once(' ').unwrap_or((value, ""));
    match num.parse::<f64>() {
        Ok(n) if num.contains('.') => {
            let n = number(n, 3);
            if rest.is_empty() {
                n
            } else {
                format!("{n} {rest}")
            }
        }
        _ => value.to_string(),
    }
}

/// The fields a check names: "P04_T · field 3, P05_T · field 1 and 2 more".
/// A field whose name repeats between folders (BBBC006 keeps each focus
/// level in a folder of its own, its names alike): its name and the part
/// of its folder that tells it apart, "mcf-z-stacks-03212011_a01_s1 ·
/// z_00". `None` for a name of its own, or twins in one folder.
pub fn name_in_folder(imaging: &GuidedImaging, field: &ImageField) -> Option<String> {
    let twins: Vec<&ImageField> = imaging
        .fields
        .iter()
        .filter(|f| !f.thumbnail && f.name == field.name)
        .collect();
    let at = twins.iter().position(|f| f.id == field.id)?;
    folders_apart(&twins).map(|folders| format!("{} · {}", field.name, folders[at]))
}

/// Every field's [`name_in_folder`] at once, by field id (the image
/// view's strip).
pub fn names_in_folders(imaging: &GuidedImaging) -> BTreeMap<String, String> {
    let mut by_name: BTreeMap<&str, Vec<&ImageField>> = BTreeMap::new();
    for field in imaging.fields.iter().filter(|f| !f.thumbnail) {
        by_name.entry(field.name.as_str()).or_default().push(field);
    }
    let mut named = BTreeMap::new();
    for (name, twins) in by_name {
        if let Some(folders) = folders_apart(&twins) {
            for (field, folder) in twins.iter().zip(folders) {
                named.insert(field.id.clone(), format!("{name} · {folder}"));
            }
        }
    }
    named
}

/// The folders that tell fields of one name apart. Keep the final
/// folder of the shortest path even if every path starts with it.
/// Twins that share a folder while others are elsewhere (`data/s2.tif`
/// and `data/s2.czi` beside `data/z/s2.tif`) add their file's name.
/// `None` when one name is alone or all are in one folder.
fn folders_apart(twins: &[&ImageField]) -> Option<Vec<String>> {
    if twins.len() < 2 {
        return None;
    }
    let files: Vec<&str> = twins
        .iter()
        .map(|f| f.planes.first().map_or("", |p| p.file.as_str()))
        .collect();
    let dirs: Vec<Vec<&str>> = files
        .iter()
        .map(|file| {
            file.rsplit_once('/')
                .map_or("", |(dir, _)| dir)
                .split('/')
                .filter(|part| !part.is_empty())
                .collect()
        })
        .collect();
    if dirs.iter().all(|d| *d == dirs[0]) {
        return None;
    }
    let shortest = dirs.iter().map(Vec::len).min().unwrap_or(0);
    let common = (0..shortest.saturating_sub(1))
        .take_while(|&i| dirs.iter().all(|d| d[i] == dirs[0][i]))
        .count();
    Some(
        dirs.iter()
            .enumerate()
            .map(|(at, d)| {
                let folder = if d.is_empty() {
                    ".".into()
                } else {
                    d[common..].join("/")
                };
                let shared = dirs
                    .iter()
                    .enumerate()
                    .any(|(other, o)| other != at && o == d);
                if shared {
                    format!("{folder}/{}", file_name(files[at]))
                } else {
                    folder
                }
            })
            .collect(),
    )
}

pub fn fields_named(imaging: &GuidedImaging, ids: &[String]) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    // Three, then how many more; never "and 1 more": that one is named.
    let take = if ids.len() <= 4 { ids.len() } else { 3 };
    let shown: Vec<String> = ids
        .iter()
        .take(take)
        .map(|id| field_place(imaging, id))
        .collect();
    let more = ids.len() - take;
    let mut line = shown.join(", ");
    if more > 0 {
        line.push_str(&format!(" and {more} more"));
    }
    Some(line)
}

/// A number with a true minus sign: "−2.91".
pub fn signed(value: f64, places: usize) -> String {
    let n = number(value.abs(), places);
    if value < 0.0 { format!("−{n}") } else { n }
}

/// "CD31", "CD31 and αSMA", "CD31, αSMA and Ki67".
pub fn and_list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
