//! The image view's words (`docs/design/ui/immunofluorescence/screens-page.html`,
//! section 6, approved on 2026-12-01): the bar's place, the row under the
//! picture, the Channels and Z sections, This field, and what a file's tab
//! says when it can't show the picture. Worked out without a window.

use sandhill_proto::{ImageField, ImageProjection, ImageQuality, ImageRange};

use super::mix::{bits, grouped, raw, short};

/// A file's extension, lower case, with `.ome.tif` and `.ome.tiff` as
/// `ome-tiff`.
pub fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    if matches!(ext, "tif" | "tiff") && name.trim_end_matches(ext).ends_with(".ome.") {
        return "ome-tiff".into();
    }
    ext.to_string()
}

/// The file's name, without its folders.
pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The maker's name for a file's format, with its extension: "Nikon .nd2".
pub fn format_name(path: &str) -> String {
    let ext = extension(path);
    match ext.as_str() {
        "czi" => "Zeiss .czi".into(),
        "lif" => "Leica .lif".into(),
        "nd2" => "Nikon .nd2".into(),
        "oir" | "oib" | "oif" | "vsi" => format!("Olympus .{ext}"),
        "ims" => "Imaris .ims".into(),
        "ome-tiff" => "OME-TIFF".into(),
        "tif" | "tiff" => "TIFF".into(),
        _ => format!(".{ext}"),
    }
}

/// What the file is, after its name in the bar: "Nikon microscope file".
pub fn file_kind(path: &str) -> String {
    match extension(path).as_str() {
        "czi" => "Zeiss microscope file".into(),
        "lif" => "Leica microscope file".into(),
        "nd2" => "Nikon microscope file".into(),
        "oir" | "oib" | "oif" | "vsi" => "Olympus microscope file".into(),
        "ims" => "Imaris microscope file".into(),
        "ome-tiff" => "OME-TIFF microscope file".into(),
        _ => "TIFF picture".into(),
    }
}

/// What the maker calls one picture in a file: Nikon's positions, Zeiss's
/// scenes, Leica's series.
pub fn series_word(path: &str, count: usize) -> String {
    match extension(path).as_str() {
        "nd2" if count == 1 => "position".into(),
        "nd2" => "positions".into(),
        "czi" if count == 1 => "scene".into(),
        "czi" => "scenes".into(),
        _ => "series".into(),
    }
}

/// How to get an OME-TIFF out of the maker's software (the daemon's
/// `export`), for formats Sandhill's readers don't open.
pub fn export(path: &str) -> String {
    let software = match extension(path).as_str() {
        "czi" => "ZEN",
        "lif" => "LAS X",
        "nd2" => "NIS-Elements",
        "oir" | "oib" | "oif" | "vsi" => "FluoView or cellSens",
        "ims" => "Imaris",
        _ => "the microscope software",
    };
    format!(
        "Open the original in {software} and export as OME-TIFF. Keep the original bit depth, separate channels, every z-slice and the microscope settings."
    )
}

/// Why a file the readers don't know can't show (`.oib` and `.oif` reach
/// the app as plain pictures, which they aren't).
pub fn no_reader(path: &str) -> String {
    format!(
        "Sandhill’s microscope readers don’t open {} files yet.",
        format_name(path)
    )
}

/// The missing readers' line (`v-missing`): `size` is
/// [`super::review_hook::files_size_line`]'s "about 240 MB", left out when
/// unknown.
pub fn missing_line(path: &str, device: &str, size: Option<&str>) -> String {
    let made = match size {
        Some(size) => format!("{size}, made once"),
        None => "made once".into(),
    };
    format!(
        "{} files are read with sandhill-imaging, which isn’t on {device} yet: {made}, for every microscope file and the immunofluorescence Guide.",
        format_name(path)
    )
}

/// The bar's place in an analysis: "P01_T · field 3 of 6" (bold), then
/// "· P01_T_field03.czi" (muted), or what a flagged field was flagged for
/// ("· saturated: CD31").
pub fn analysis_place(
    sample: &str,
    index: usize,
    count: usize,
    file: &str,
    flagged: Option<&str>,
) -> (String, String) {
    let bold = if sample.is_empty() {
        format!("Field {} of {count}", index + 1)
    } else {
        format!("{sample} · field {} of {count}", index + 1)
    };
    let muted = match flagged {
        Some(words) => format!("· {words}"),
        None => format!("· {}", file_name(file)),
    };
    (bold, muted)
}

/// The bar's place for a file from Files: its name, then "· 1 of 4
/// microscope files in data".
pub fn files_place(path: &str, index: usize, count: usize, folder: &str) -> (String, String) {
    let muted = if count <= 1 {
        format!("· {}", file_kind(path))
    } else {
        format!("· {} of {count} microscope files in {folder}", index + 1)
    };
    (file_name(path).to_string(), muted)
}

/// "x 412 · y 288" (full-resolution pixels).
pub fn xy(x: u32, y: u32) -> String {
    format!("x {} · y {}", grouped(u64::from(x)), grouped(u64::from(y)))
}

/// The facts at the row's right: "P01_T · Tumour · 0.31 µm per pixel ·
/// 12-bit" in an analysis, "Not in an analysis" from Files.
pub fn facts(field: &ImageField, group: Option<&str>, in_analysis: bool) -> String {
    if !in_analysis {
        return "Not in an analysis".into();
    }
    let mut parts = Vec::new();
    if !field.sample.is_empty() {
        parts.push(field.sample.clone());
    }
    if let Some(group) = group.filter(|g| !g.is_empty()) {
        parts.push(group.to_string());
    }
    if let Some(um) = field.pixel_x_um.filter(|um| *um > 0.0) {
        parts.push(format!("{} µm per pixel", short(um)));
    }
    if let Some(b) = field.channels.iter().map(bits).max() {
        parts.push(format!("{b}-bit"));
    }
    parts.join(" · ")
}

/// Under a channel's histogram: its low, "of 0 to 4,095", its high.
pub fn range_words(range: ImageRange, max: f64) -> (String, String, String) {
    (
        raw(range.low.round()),
        format!("of 0 to {}", raw(max.round())),
        raw(range.high.round()),
    )
}

/// What a channel is for, at its row's right.
pub fn channel_use(use_as: Option<sandhill_proto::ImageChannelUse>) -> &'static str {
    use sandhill_proto::ImageChannelUse as U;
    match use_as {
        Some(U::Nuclei) => "Nuclei",
        Some(U::CellEdge) => "Cell edge",
        Some(U::Marker) => "Marker",
        // It starts switched off: the words say why.
        Some(U::NotUsed) => "Not used",
        None => "",
    }
}

/// The line under the Channels: where the range starts, and that it is for
/// looking only (question 489).
pub fn ranges_line(in_analysis: bool, same: bool) -> String {
    let start = match (in_analysis, same) {
        (true, true) => {
            "The same range for every field, from all fields’ darkest and brightest 0.1%."
        }
        (true, false) => "This field’s own range, from its darkest and brightest 0.1%.",
        (false, _) => "Each field’s range starts from its darkest and brightest 0.1%.",
    };
    format!("{start} Brightness here is for looking only; it never changes the numbers.")
}

/// The Z section's words for a stack: what is shown, the detail (the
/// slices summed for brightness), and the thickness warning.
#[derive(Clone, Debug, PartialEq)]
pub struct ZWords {
    pub line: String,
    pub detail: String,
    pub warning: Option<String>,
}

/// The thickness over which projecting is warned about (question 467).
pub const THICK_UM: f64 = 10.0;

/// [`ZWords`] for `field` with `slice` shown (zero-based; `None` shows
/// the projection); none for a single plane. Slices are named one-based.
pub fn z_words(
    field: &ImageField,
    slice: Option<u32>,
    projection: ImageProjection,
    in_analysis: bool,
) -> Option<ZWords> {
    let n = field.slices;
    if n <= 1 {
        return None;
    }
    let sharpest = field.sharpest + 1;
    let thickness = field.thickness_um();
    let summed = if field.sum_count >= n || field.sum_count == 0 {
        if n == 2 {
            "the sum of both slices".to_string()
        } else {
            format!("the sum of all {n} slices")
        }
    } else {
        format!(
            "the sum of slices {} to {}",
            field.sum_first + 1,
            field.sum_first + field.sum_count
        )
    };
    let chose_sharpest = in_analysis && projection == ImageProjection::Sharpest;
    let line = match slice {
        Some(z) => match field.z_step_um {
            Some(step) => format!(
                "Slice {} of {n} · {} µm from the top",
                z + 1,
                format_step(f64::from(z) * step)
            ),
            None => format!("Slice {} of {n}", z + 1),
        },
        None if chose_sharpest => format!("The sharpest slice: slice {sharpest} of {n}"),
        None => match thickness {
            Some(t) => format!("Maximum projection of {n} slices ({} µm)", short(t)),
            None => format!("Maximum projection of {n} slices"),
        },
    };
    let detail = match (slice, in_analysis) {
        (_, true) if chose_sharpest => format!(
            "Your images uses each stack’s sharpest slice: cells, areas and brightness are all measured on slice {sharpest}."
        ),
        (Some(_), true) => format!("The sharpest is slice {sharpest}; brightness is {summed}."),
        (None, true) if field.sum_count > 0 && field.sum_count < n => format!(
            "Cells and areas are found on it. Brightness is measured on {summed}, the {} around the sharpest: every stack sums {}, as many as the thinnest has.",
            field.sum_count, field.sum_count
        ),
        (None, true) => {
            format!("Cells and areas are found on it. Brightness is measured on {summed}.")
        }
        (_, false) => format!("The sharpest is slice {sharpest}."),
    };
    let warning = thickness
        .filter(|t| *t > THICK_UM && !chose_sharpest)
        .map(|_| {
            if in_analysis {
                "Thicker than 10 µm: projecting can merge cells lying at different depths. Your images offers the sharpest slice instead."
            } else {
                "Thicker than 10 µm: projecting can merge cells lying at different depths. Look through the slices too."
            }
            .to_string()
        });
    Some(ZWords {
        line,
        detail,
        warning,
    })
}

/// A depth with one decimal, as the drawing has it: "4.0".
fn format_step(um: f64) -> String {
    format!("{um:.1}")
}

/// This field's lines (from Files): the format, the series and size; the
/// pixel size, bit depth and z-stack; the objective and microscope where
/// the file says; that the file is only read.
pub fn this_field(field: &ImageField, path: &str, series: usize, count: usize) -> Vec<String> {
    let mut lines = vec![format!(
        "{} · {} of {count} {} · {} × {}",
        format_name(path),
        series + 1,
        series_word(path, count),
        grouped(u64::from(field.width)),
        grouped(u64::from(field.height)),
    )];
    let mut second = Vec::new();
    second.push(match field.pixel_x_um.filter(|um| *um > 0.0) {
        Some(um) => format!("{} µm per pixel", short(um)),
        None => "pixel size unknown".into(),
    });
    if let Some(b) = field.channels.iter().map(bits).max() {
        second.push(format!("{b}-bit"));
    }
    second.push(match (field.slices, field.z_step_um) {
        (0 | 1, _) => "no z-stack".into(),
        (n, Some(step)) => format!("{n} slices {} µm apart", short(step)),
        (n, None) => format!("{n} slices"),
    });
    if field.time_points > 1 {
        second.push(format!(
            "the first of {} time points",
            grouped(u64::from(field.time_points))
        ));
    }
    lines.push(second.join(" · "));
    let instrument: Vec<&str> = ["objective", "microscope"]
        .iter()
        .filter_map(|key| field.serial_settings.get(*key).map(String::as_str))
        .filter(|s| !s.trim().is_empty())
        .collect();
    if !instrument.is_empty() {
        lines.push(instrument.join(" · "));
    }
    lines.push("Read-only: Sandhill never writes to the file.".into());
    lines
}

/// What Image quality flagged `field` for, in the bar ("saturated: CD31"),
/// from its warnings about the field's own pixels (the experiment's,
/// such as the settings by group, flag no field: `super::strip::flags`);
/// `channel_name` names a source channel.
pub fn flag_words(
    quality: Option<&ImageQuality>,
    field: &str,
    channel_name: impl Fn(u32) -> Option<String>,
) -> Option<String> {
    let quality = quality?;
    let mut words = Vec::new();
    for check in &quality.checks {
        if !super::strip::flags(check) {
            continue;
        }
        let names_it = check.fields.iter().any(|f| f == field)
            || check.findings.iter().any(|f| f.field == field);
        if !names_it {
            continue;
        }
        let what = match check.id.as_str() {
            "saturation" => "saturated",
            "dim" => "dim",
            "uneven_light" => "uneven light",
            "focus" => "out of focus",
            "background" => "background",
            "autofluorescence" => "autofluorescence",
            other => other,
        }
        .replace('_', " ");
        let mut channels: Vec<String> = Vec::new();
        for finding in check.findings.iter().filter(|f| f.field == field) {
            if let Some(name) = finding.channel.and_then(&channel_name)
                && !channels.contains(&name)
            {
                channels.push(name);
            }
        }
        if channels.is_empty() {
            words.push(what);
        } else {
            words.push(format!("{what}: {}", channels.join(", ")));
        }
    }
    (!words.is_empty()).then(|| words.join("; "))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sandhill_proto::{
        ImageChannel, ImageCheck, ImageCheckStatus, ImageFinding, ImagePlane, ImageRole,
    };
    use std::collections::BTreeMap;

    pub(crate) fn channel(name: &str, colour: &str, bit_depth: u8) -> ImageChannel {
        ImageChannel {
            name: Some(name.into()),
            dye: None,
            excitation_nm: None,
            emission_nm: None,
            colour: Some(colour.into()),
            bit_depth: Some(bit_depth),
            stored_bits: 16,
            settings: BTreeMap::new(),
        }
    }

    /// P01_T field 3 of the drawings: 1024 × 1024 at 0.31 µm, 12 slices
    /// 1 µm apart, the sharpest slice 6, slices 3 to 10 summed.
    pub(crate) fn field(id: &str, sample: &str) -> ImageField {
        ImageField {
            id: id.into(),
            name: format!("{sample}_{id}"),
            sample: sample.into(),
            role: ImageRole::Sample,
            format: "czi".into(),
            bytes: 90_000_000,
            width: 1024,
            height: 1024,
            slices: 12,
            time_points: 1,
            pixel_x_um: Some(0.31),
            pixel_from: None,
            pixel_y_um: Some(0.31),
            z_step_um: Some(1.0),
            stage_x_um: None,
            stage_y_um: None,
            channels: vec![
                channel("DAPI", "#596bff", 12),
                channel("CD31", "#39df69", 12),
                channel("αSMA", "#ff5273", 12),
            ],
            planes: (0..3)
                .map(|c| ImagePlane {
                    file: format!("data/{sample}_{id}.czi"),
                    series: 0,
                    channel: c,
                    reader_version: "1".into(),
                    sha256: String::new(),
                    modified: None,
                })
                .collect(),
            serial_settings: BTreeMap::new(),
            display_only: false,
            thumbnail: false,
            warnings: Vec::new(),
            exclusion: None,
            sharpest: 5,
            sum_first: 2,
            sum_count: 8,
            ranges: vec![ImageRange {
                low: 96.0,
                high: 3210.0,
            }],
        }
    }

    #[test]
    fn formats_are_named_by_their_maker() {
        assert_eq!(extension("data/a.OME.TIF"), "ome-tiff");
        assert_eq!(extension("a.tiff"), "tiff");
        assert_eq!(format_name("data/HUVEC_ctrl_01.nd2"), "Nikon .nd2");
        assert_eq!(format_name("x.ome.tiff"), "OME-TIFF");
        assert_eq!(file_kind("HUVEC_ctrl_01.nd2"), "Nikon microscope file");
        assert_eq!(series_word("a.nd2", 1), "position");
        assert_eq!(series_word("a.czi", 3), "scenes");
        assert!(export("a.oib").contains("FluoView or cellSens"));
    }

    #[test]
    fn the_missing_readers_line_names_the_format_the_device_and_the_size() {
        assert_eq!(
            missing_line("data/HUVEC_ctrl_01.nd2", "This Mac", Some("about 240 MB")),
            "Nikon .nd2 files are read with sandhill-imaging, which isn’t on This Mac yet: about 240 MB, made once, for every microscope file and the immunofluorescence Guide."
        );
        assert_eq!(
            missing_line("a.czi", "lab-server", None),
            "Zeiss .czi files are read with sandhill-imaging, which isn’t on lab-server yet: made once, for every microscope file and the immunofluorescence Guide."
        );
    }

    #[test]
    fn the_bar_says_where_the_field_is() {
        assert_eq!(
            analysis_place("P01_T", 2, 6, "data/P01_T_field03.czi", None),
            ("P01_T · field 3 of 6".into(), "· P01_T_field03.czi".into())
        );
        assert_eq!(
            analysis_place("P04_T", 1, 6, "data/x.czi", Some("saturated: CD31")).1,
            "· saturated: CD31"
        );
        assert_eq!(
            files_place("data/HUVEC_ctrl_01.nd2", 0, 4, "data"),
            (
                "HUVEC_ctrl_01.nd2".into(),
                "· 1 of 4 microscope files in data".into()
            )
        );
        assert_eq!(
            files_place("HUVEC.nd2", 0, 1, "data").1,
            "· Nikon microscope file"
        );
    }

    #[test]
    fn the_row_under_the_picture_reads_as_drawn() {
        assert_eq!(xy(412, 288), "x 412 · y 288");
        assert_eq!(xy(1204, 830), "x 1,204 · y 830");
        let f = field("f3", "P01_T");
        assert_eq!(
            facts(&f, Some("Tumour"), true),
            "P01_T · Tumour · 0.31 µm per pixel · 12-bit"
        );
        assert_eq!(facts(&f, None, false), "Not in an analysis");
        assert_eq!(
            range_words(
                ImageRange {
                    low: 96.0,
                    high: 3210.4
                },
                4095.0
            ),
            ("96".into(), "of 0 to 4,095".into(), "3,210".into())
        );
    }

    #[test]
    fn the_ranges_line_follows_question_489() {
        assert!(ranges_line(true, true).starts_with("The same range for every field"));
        assert!(ranges_line(false, false).starts_with("Each field’s range starts"));
        assert!(ranges_line(true, false).ends_with("it never changes the numbers."));
    }

    #[test]
    fn the_z_section_names_the_slices_summed_one_based() {
        let f = field("f3", "P01_T");
        let z = z_words(&f, None, ImageProjection::Projection, true).unwrap();
        assert_eq!(z.line, "Maximum projection of 12 slices (11 µm)");
        assert_eq!(
            z.detail,
            "Cells and areas are found on it. Brightness is measured on the sum of slices 3 to 10, the 8 around the sharpest: every stack sums 8, as many as the thinnest has."
        );
        assert_eq!(
            z.warning.as_deref(),
            Some(
                "Thicker than 10 µm: projecting can merge cells lying at different depths. Your images offers the sharpest slice instead."
            )
        );
        let slice = z_words(&f, Some(4), ImageProjection::Projection, true).unwrap();
        assert_eq!(slice.line, "Slice 5 of 12 · 4.0 µm from the top");
        assert_eq!(
            slice.detail,
            "The sharpest is slice 6; brightness is the sum of slices 3 to 10."
        );
        // From Files: no analysis to sum alike.
        let files = z_words(&f, None, ImageProjection::Projection, false).unwrap();
        assert_eq!(files.detail, "The sharpest is slice 6.");
        // A thin stack has no warning; a single plane no section.
        let mut thin = f.clone();
        thin.slices = 6;
        assert_eq!(
            z_words(&thin, None, ImageProjection::Projection, true)
                .unwrap()
                .warning,
            None
        );
        thin.slices = 1;
        assert_eq!(
            z_words(&thin, None, ImageProjection::Projection, true),
            None
        );
        // The analysis chose the sharpest slice.
        let sharp = z_words(&f, None, ImageProjection::Sharpest, true).unwrap();
        assert_eq!(sharp.line, "The sharpest slice: slice 6 of 12");
        assert_eq!(sharp.warning, None);
    }

    #[test]
    fn this_field_lists_what_the_file_says() {
        let mut f = field("f1-1", "");
        f.width = 2048;
        f.height = 2048;
        f.slices = 1;
        f.pixel_x_um = Some(0.33);
        f.channels = vec![
            channel("DAPI", "#596bff", 16),
            channel("FITC", "#39df69", 16),
        ];
        f.serial_settings
            .insert("objective".into(), "Plan Apo λ 20×/0.75".into());
        f.serial_settings
            .insert("microscope".into(), "Nikon Ti2-E".into());
        assert_eq!(
            this_field(&f, "data/HUVEC_ctrl_01.nd2", 0, 1),
            vec![
                "Nikon .nd2 · 1 of 1 position · 2,048 × 2,048".to_string(),
                "0.33 µm per pixel · 16-bit · no z-stack".into(),
                "Plan Apo λ 20×/0.75 · Nikon Ti2-E".into(),
                "Read-only: Sandhill never writes to the file.".into(),
            ]
        );
    }

    #[test]
    fn flagged_fields_say_what_for() {
        let quality = ImageQuality {
            fields_checked: 76,
            checks: vec![
                ImageCheck {
                    id: "saturation".into(),
                    status: ImageCheckStatus::Warning,
                    text: String::new(),
                    fields: vec!["f42".into()],
                    findings: vec![ImageFinding {
                        field: "f42".into(),
                        channel: Some(1),
                        value: Some(0.004),
                        limit: None,
                        example_field: None,
                        points: Vec::new(),
                    }],
                },
                ImageCheck {
                    id: "background".into(),
                    status: ImageCheckStatus::Passed,
                    text: String::new(),
                    fields: vec!["f42".into()],
                    findings: Vec::new(),
                },
                // About the experiment: names the field, flags nothing.
                ImageCheck {
                    id: "settings".into(),
                    status: ImageCheckStatus::Warning,
                    text: String::new(),
                    fields: vec!["f42".into(), "f1".into()],
                    findings: Vec::new(),
                },
            ],
            settings_by_group: Vec::new(),
            needs_settings_confirmation: false,
            suggest_exclude_autofluorescence: false,
        };
        let name = |c: u32| (c == 1).then(|| "CD31".to_string());
        assert_eq!(
            flag_words(Some(&quality), "f42", name).as_deref(),
            Some("saturated: CD31")
        );
        assert_eq!(flag_words(Some(&quality), "f1", name), None);
    }
}
