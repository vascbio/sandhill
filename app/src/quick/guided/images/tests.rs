//! The immunofluorescence Guide's words and pages, without a window.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedImaging, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep,
    GuidedStepId, ImageAside, ImageCandidate, ImageChannel, ImageCheck, ImageCheckStatus,
    ImageField, ImageFinding, ImagePlane, ImageProjection, ImageQuality, ImageRange, ImageRole,
    ImageSample, ImageSamples,
};

use super::view::{self as pages, Actions, Page};
use super::{ImagesGuide, words};
use crate::quick::guided::whole_tables;

mod cells;
mod measured;
mod widths;

fn channel(name: &str, em: f64, gain: &str) -> ImageChannel {
    ImageChannel {
        name: Some(name.into()),
        dye: None,
        excitation_nm: Some(em - 60.0),
        emission_nm: Some(em),
        colour: None,
        bit_depth: Some(12),
        stored_bits: 16,
        settings: BTreeMap::from([("gain".to_string(), gain.to_string())]),
    }
}

fn field(id: &str, sample: &str, role: ImageRole, n: u32, slices: u32, gain: &str) -> ImageField {
    ImageField {
        id: id.into(),
        name: format!("{sample}_field{n:02}"),
        sample: sample.into(),
        role,
        format: "czi".into(),
        bytes: 90_000_000,
        width: 1024,
        height: 1024,
        slices,
        time_points: 1,
        pixel_x_um: Some(0.31),
        pixel_from: None,
        pixel_y_um: Some(0.31),
        z_step_um: Some(1.0),
        stage_x_um: None,
        stage_y_um: None,
        channels: vec![
            channel("DAPI", 461.0, "640 V"),
            channel("AF488", 520.0, gain),
            channel("AF647", 670.0, "680 V"),
        ],
        planes: (0..3)
            .map(|c| ImagePlane {
                file: format!("data/{sample}_field{n:02}.czi"),
                series: 0,
                channel: c,
                reader_version: "czifile".into(),
                sha256: "0".repeat(64),
                modified: None,
            })
            .collect(),
        serial_settings: BTreeMap::from([("microscope".to_string(), "Zeiss LSM 980".to_string())]),
        display_only: false,
        thumbnail: false,
        warnings: Vec::new(),
        exclusion: None,
        sharpest: slices / 2,
        sum_first: 0,
        sum_count: 8.min(slices),
        ranges: vec![
            ImageRange {
                low: 0.0,
                high: 4095.0
            };
            3
        ],
    }
}

/// Four people's tumour and normal tissue, two fields each, and a
/// no-primary control; one file set aside.
fn imaging() -> GuidedImaging {
    let mut fields = Vec::new();
    let mut id = 0;
    for person in ["P01", "P02"] {
        for (tissue, gain) in [("N", "640 V"), ("T", "700 V")] {
            for n in 1..=2 {
                id += 1;
                let slices = if tissue == "T" { 12 } else { 8 };
                fields.push(field(
                    &format!("f{id}"),
                    &format!("{person}_{tissue}"),
                    ImageRole::Sample,
                    n,
                    slices,
                    gain,
                ));
            }
        }
    }
    fields.push(field(
        "f9",
        "NoPrimary_T",
        ImageRole::NoPrimary,
        1,
        10,
        "700 V",
    ));
    let sources = fields
        .iter()
        .map(|f| ImageCandidate {
            source: format!("/Volumes/Imaging/tumour-vessels/{}.czi", f.name),
            relative: format!("{}.czi", f.name),
            format: "czi".into(),
            bytes: f.bytes,
        })
        .chain(std::iter::once(ImageCandidate {
            source: "/Volumes/Imaging/tumour-vessels/P03_T_merged.jpg".into(),
            relative: "P03_T_merged.jpg".into(),
            format: "jpeg".into(),
            bytes: 1_000_000,
        }))
        .collect();
    GuidedImaging {
        revision: 3,
        sources,
        fields,
        aside: vec![ImageAside {
            file: "data/P03_T_merged.jpg".into(),
            field: None,
            reason: "A picture saved for display (8-bit colour, JPEG)".into(),
            export: None,
        }],
        ..GuidedImaging::default()
    }
}

fn analysis(imaging: &GuidedImaging, confirmed: bool) -> GuidedAnalysis {
    let mut steps: Vec<GuidedStep> = GuidedKind::Immunofluorescence
        .steps()
        .iter()
        .copied()
        .map(GuidedStep::new)
        .collect();
    if confirmed {
        steps[0].status = GuidedStatus::Done;
    }
    GuidedAnalysis {
        figure_colours: None,
        version: 1,
        kind: GuidedKind::Immunofluorescence,
        language: GuidedLanguage::R,
        name: "tumour-vessels".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: Some(Box::new(imaging.clone())),
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps,
        report_file: None,
        report_sha256: None,
        design: None,
    }
}

#[test]
fn your_images_reads_as_drawn() {
    let i = imaging();
    assert_eq!(
        words::read_line(&i),
        "10 files found in /Volumes/Imaging/tumour-vessels and below it: 9 fields read, all Zeiss .czi from one LSM 980."
    );
    assert_eq!(
        words::summary(&i),
        "9 fields from 4 samples and 1 control · 3 channels · 1024 × 1024 at 0.31 µm per pixel · 8 to 12 slices · 12-bit · 811 MB; 1 file set aside"
    );
    assert_eq!(
        words::guesses(&i),
        "The samples and controls are guesses from the names (P01_N_field01.czi gives P01_N). Check them, then Confirm the Samples."
    );
    assert_eq!(
        words::confirmed(&i),
        "Samples confirmed: 4 samples and 1 no-primary control."
    );
    assert_eq!(
        words::found_by_name(&i),
        "10 files found in /Volumes/Imaging/tumour-vessels and below it, by their names: 9 Zeiss .czi and 1 JPEG, 811 MB."
    );
    assert_eq!(
        words::images_rail(&i, false),
        "9 fields read · samples to confirm"
    );
    assert_eq!(
        words::images_rail(&i, true),
        "9 fields from 4 samples and 1 control, 3 channels"
    );
    assert_eq!(words::folder_chip(&i), "tumour-vessels · 10 files");
    let groups = super::sample_groups(&i);
    let first: Vec<&ImageField> = groups[0].2.clone();
    assert_eq!(words::files_cell(&first), "P01_N_field01 and 02.czi");
    assert_eq!(groups.last().unwrap().0, "NoPrimary_T");
}

#[test]
fn the_files_cell_names_a_range_or_a_file_s_series() {
    let mut i = imaging();
    let three: Vec<ImageField> = (1..=6)
        .map(|n| field(&format!("x{n}"), "P01_T", ImageRole::Sample, n, 1, "700 V"))
        .collect();
    let refs: Vec<&ImageField> = three.iter().collect();
    assert_eq!(words::files_cell(&refs), "P01_T_field01 to 06.czi");
    for (n, f) in i.fields.iter_mut().enumerate() {
        for p in &mut f.planes {
            p.file = "data/donor1.lif".into();
            p.series = n as u32;
        }
    }
    let refs: Vec<&ImageField> = i.fields.iter().take(6).collect();
    assert_eq!(words::files_cell(&refs), "donor1.lif: series 1 to 6");
}

#[test]
fn z_stacks_say_what_is_summed_and_warn_when_thick() {
    let i = imaging();
    let stacks = words::stacks(&i).unwrap();
    assert_eq!(stacks.slices, "8 to 12");
    let (text, warning) = words::stacks_text(&stacks, ImageProjection::Projection);
    assert_eq!(
        text,
        "8 to 12 slices, 1.0 µm apart. Cells and areas are found on each stack’s maximum projection; brightness is measured on the sum of the 8 slices around each stack’s sharpest, so every stack adds up alike."
    );
    assert_eq!(
        warning.as_deref(),
        Some(
            "4 stacks are thicker than 10 µm: projecting merges cells lying at different depths and makes vessels look bigger."
        )
    );
    let (_, none) = words::stacks_text(&stacks, ImageProjection::Sharpest);
    assert!(none.is_none());
}

#[test]
fn channel_settings_show_ranges_and_unknowns() {
    assert_eq!(
        words::setting(&["640 V", "700 V", "640 V"]),
        words::Setting::Differs("640 to 700 V".into())
    );
    assert_eq!(
        words::setting(&["680 V"]),
        words::Setting::One("680 V".into())
    );
    assert_eq!(words::setting(&[]), words::Setting::Unknown);
    let rows = words::field_settings(&imaging());
    assert_eq!(rows[1].0, "Pixel size");
    assert_eq!(
        rows[1].1,
        words::Setting::One("0.31 µm; z-step 1.0 µm".into())
    );
    assert_eq!(
        rows[2].1,
        words::Setting::One("12-bit, stored in 16 bits (the top step is 4,095)".into())
    );
    let uses = words::suggested_uses(&imaging().fields[0].channels);
    assert_eq!(uses[0], sandhill_proto::ImageChannelUse::Nuclei);
    assert_eq!(uses[1], sandhill_proto::ImageChannelUse::Marker);
    // A dye after the marker's name is left out (question 533's drawing).
    let mut dyed = imaging().fields[0].channels[1].clone();
    dyed.name = Some("CD31 AF532".into());
    assert_eq!(words::suggested_marker(&dyed, 1), "CD31");
}

#[test]
fn samples_and_quality_read_as_drawn() {
    let rows: Vec<(String, BTreeMap<String, String>)> = ["P01_N", "P01_T", "P02_N", "P02_T"]
        .iter()
        .map(|s| {
            let (person, tissue) = s.split_once('_').unwrap();
            (
                s.to_string(),
                BTreeMap::from([
                    ("tissue".to_string(), tissue.to_string()),
                    ("patient".to_string(), person.to_string()),
                ]),
            )
        })
        .collect();
    assert_eq!(
        words::samples_summary(
            &rows,
            Some("tissue"),
            Some("patient"),
            Some(sandhill_proto::ImageSampleUnit::Person)
        ),
        "4 samples · 2 tissues (N 2, T 2) · 2 people, paired"
    );
    let quality = quality();
    assert_eq!(words::quality_rail(&quality), "2 warnings, 1 note");
    assert_eq!(
        words::quality_footer(&quality),
        (
            false,
            "2 warnings: look at each, then continue.".to_string()
        )
    );
    assert_eq!(words::field_place(&imaging(), "f2"), "P01_N · field 2");
}

fn quality() -> ImageQuality {
    let check = |id: &str, status, text: &str| ImageCheck {
        id: id.into(),
        status,
        text: text.into(),
        fields: vec!["f4".into()],
        findings: vec![ImageFinding {
            field: "f4".into(),
            channel: Some(1),
            value: Some(-2.91),
            limit: Some(-2.4),
            example_field: Some("f3".into()),
            points: vec![[100, 120]],
        }],
    };
    ImageQuality {
        fields_checked: 9,
        checks: vec![
            check(
                "background",
                ImageCheckStatus::Passed,
                "Close between the groups.",
            ),
            check(
                "focus",
                ImageCheckStatus::Warning,
                "P01_T field 2 is blurred.",
            ),
            check("saturation", ImageCheckStatus::Warning, "CD31 in 1 field."),
            check(
                "autofluorescence",
                ImageCheckStatus::Note,
                "2.4% shine in every channel.",
            ),
            check(
                "bleed_through",
                ImageCheckStatus::Later,
                "Checked in Check the cells.",
            ),
        ],
        settings_by_group: Vec::new(),
        needs_settings_confirmation: false,
        suggest_exclude_autofluorescence: true,
    }
}

// ---- Pages, drawn without a window ------------------------------------------------

// The engine draws on its own thread: the state goes through a lock, and
// the drawings take turns.
/// The state drawn: the record, the analysis, the step, and a change to
/// the Guide's state made inside the drawing (its fields need the window).
type Drawn = (
    GuidedImaging,
    GuidedAnalysis,
    GuidedStepId,
    fn(&mut ImagesGuide),
);
static STATE: std::sync::Mutex<Option<Drawn>> = std::sync::Mutex::new(None);
/// The analysis is on a server ("lab-server") rather than This Mac.
static ON_SERVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// A table's words to measure, for the next drawing only.
static WORDS: std::sync::Mutex<whole_tables::Words> = std::sync::Mutex::new(Vec::new());

#[component]
fn Shown() -> impl IntoElement {
    let (imaging, analysis, step, edit) = STATE.lock().unwrap().clone().unwrap();
    let mut g = ImagesGuide {
        imaging: Some(imaging.clone()),
        ..ImagesGuide::default()
    };
    g.draft = Some(super::run::tests_draft(&imaging));
    g.channels = super::run::tests_channels(&imaging);
    g.samples = super::run::tests_samples(&imaging);
    edit(&mut g);
    let a = Actions::none();
    let server = ON_SERVER.load(std::sync::atomic::Ordering::SeqCst);
    let page = Page {
        analysis: &analysis,
        imaging: &imaging,
        g: &g,
        device: if server { "lab-server" } else { "This Mac" },
        server,
        now_ms: 0,
        wide: true,
        html: Default::default(),
    };
    let (body, footer) = match step {
        GuidedStepId::Channels => (
            pages::channels_body(&page, &a),
            pages::channels_footer(&page, &a),
        ),
        GuidedStepId::Samples => (
            pages::samples_body(&page, &a),
            pages::samples_footer(&page, &a),
        ),
        GuidedStepId::ImageQuality => (
            pages::quality_body(&page, &a, None),
            pages::quality_footer(&page, &a),
        ),
        GuidedStepId::FindCells => (
            pages::find_body(&page, &a, None),
            pages::find_footer(&page, &a),
        ),
        GuidedStepId::CheckCells => (pages::check_body(&page, &a), pages::check_footer(&page, &a)),
        GuidedStepId::PositiveCells => (
            pages::positive_body(&page, &a),
            pages::positive_footer(&page, &a),
        ),
        GuidedStepId::PositiveAreas => {
            (pages::areas_body(&page, &a), pages::areas_footer(&page, &a))
        }
        GuidedStepId::CompareGroups => (
            pages::compare_body(&page, &a, None),
            pages::compare_footer(&page, &a),
        ),
        GuidedStepId::Report => (
            pages::report_body(&page, &a),
            pages::report_footer(&page, &a),
        ),
        _ => (
            pages::images_body(&page, &a),
            pages::images_footer(&page, &a),
        ),
    };
    let shown = view()
        .child(scroll().h(px(900.0)).child(body))
        .child(footer);
    whole_tables::below(shown, &WORDS.lock().unwrap())
}

fn draw(imaging: GuidedImaging, analysis: GuidedAnalysis, step: GuidedStepId) -> Vec<String> {
    draw_with(imaging, analysis, step, |_| {})
}

fn draw_with(
    imaging: GuidedImaging,
    analysis: GuidedAnalysis,
    step: GuidedStepId,
    edit: fn(&mut ImagesGuide),
) -> Vec<String> {
    draw_on(imaging, analysis, step, edit, false)
}

/// A drawing of the analysis on This Mac, or on "lab-server".
fn draw_on(
    imaging: GuidedImaging,
    analysis: GuidedAnalysis,
    step: GuidedStepId,
    edit: fn(&mut ImagesGuide),
    server: bool,
) -> Vec<String> {
    look_on(imaging, analysis, step, edit, server, |app| {
        app.screen()
            .texts()
            .into_iter()
            .map(str::to_string)
            .collect()
    })
}

/// Whether the button `id` takes a click in the drawing.
fn enabled(
    imaging: GuidedImaging,
    analysis: GuidedAnalysis,
    step: GuidedStepId,
    edit: fn(&mut ImagesGuide),
    id: &str,
) -> bool {
    look_on(imaging, analysis, step, edit, false, |app| {
        app.screen().enabled(&format!("id:{id}")).unwrap()
    })
}

/// A line page drawn (Positive cells or Positive areas): its texts, and
/// for each of `ids` whether it is there, takes a click and is picked
/// (has a background), as "id: on picked", "id: off" or "id: absent".
fn line_page(
    analysis: GuidedAnalysis,
    step: GuidedStepId,
    edit: fn(&mut ImagesGuide),
    ids: &[&str],
) -> (Vec<String>, Vec<String>) {
    look_on(imaging_quality(), analysis, step, edit, false, |app| {
        let screen = app.screen();
        let texts = screen.texts().into_iter().map(str::to_string).collect();
        let states = ids
            .iter()
            .map(|id| {
                let sel = format!("id:{id}");
                if !screen.matches(&sel).unwrap() {
                    return format!("{id}: absent");
                }
                let on = if screen.enabled(&sel).unwrap() {
                    "on"
                } else {
                    "off"
                };
                let picked = screen
                    .view_style(&sel)
                    .unwrap()
                    .is_some_and(|s| s.background_color.is_some());
                format!("{id}: {on}{}", if picked { " picked" } else { "" })
            })
            .collect();
        (texts, states)
    })
}

/// The imaging record with its quality read.
fn imaging_quality() -> GuidedImaging {
    let mut i = imaging();
    i.quality = Some(quality());
    i
}

/// The drawing, read with `look`.
fn look_on<T>(
    imaging: GuidedImaging,
    analysis: GuidedAnalysis,
    step: GuidedStepId,
    edit: fn(&mut ImagesGuide),
    server: bool,
    look: impl FnOnce(&mut nsh_testing::Headless) -> T,
) -> T {
    look_in(1100.0, imaging, analysis, step, edit, server, look)
}

/// The same in a step `width` wide, its notes beside.
fn look_in<T>(
    width: f32,
    imaging: GuidedImaging,
    analysis: GuidedAnalysis,
    step: GuidedStepId,
    edit: fn(&mut ImagesGuide),
    server: bool,
    look: impl FnOnce(&mut nsh_testing::Headless) -> T,
) -> T {
    let _turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    ON_SERVER.store(server, std::sync::atomic::Ordering::SeqCst);
    look_now((width, 1000.0), (imaging, analysis, step, edit), look)
}

/// Compare groups in a step `width` wide, Holm's across its measures, with
/// `words` to measure.
fn look_at_words(
    width: f32,
    analysis: GuidedAnalysis,
    words: whole_tables::Words,
    look: impl FnOnce(&mut nsh_testing::Headless),
) {
    let _turn = TURN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *WORDS.lock().unwrap() = words;
    let edit = |g: &mut ImagesGuide| {
        g.cells.adjustment = sandhill_proto::ImageMeasureAdjustment::Holm;
    };
    let drawn = (imaging(), analysis, GuidedStepId::CompareGroups, edit as _);
    look_now((width, 1400.0), drawn, |app| {
        WORDS.lock().unwrap().clear();
        look(app);
    });
}

fn config_of((width, height): (f32, f32)) -> nsh_engine::EngineConfig {
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(width), px(height));
    config
}

fn look_now<T>(
    (width, height): (f32, f32),
    drawn: Drawn,
    look: impl FnOnce(&mut nsh_testing::Headless) -> T,
) -> T {
    *STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(drawn);
    let mut app = crate::quick::guided::fading_tables::start(config_of((width, height)));
    app.wait_for_within("id:guided-footer", std::time::Duration::from_secs(5))
        .unwrap();
    look(&mut app)
}

#[test]
fn your_images_asks_to_confirm_the_guesses_then_goes_on() {
    let i = imaging();
    let texts = draw(i.clone(), analysis(&i, false), GuidedStepId::Images);
    for want in [
        "Your images",
        "Set aside",
        "Confirm the samples to continue.",
        "Confirm the Samples",
        "How the fields were chosen",
        "Z-stacks",
        "Display copies",
        "Guess",
        "No-primary control",
        "P01_N_field01 and 02.czi",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    let texts = draw(i.clone(), analysis(&i, true), GuidedStepId::Images);
    assert!(texts.iter().any(|t| t == "Ready to continue"));
    assert!(!texts.iter().any(|t| t == "Guess"));
    assert!(
        texts
            .iter()
            .any(|t| t == "Samples confirmed: 4 samples and 1 no-primary control.")
    );
}

#[test]
fn channels_list_each_channel_and_the_settings_read() {
    let i = imaging();
    let texts = draw(i.clone(), analysis(&i, true), GuidedStepId::Channels);
    for want in [
        "Channels",
        "In the files",
        "Light (in / out)",
        "401 / 461 nm",
        "Settings read from the files",
        "640 to 700 V",
        "Open in a Tab",
        "DAPI is the nuclei channel: Find the cells and the tissue area use it.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn image_quality_lists_each_check_and_its_actions() {
    let mut i = imaging();
    i.quality = Some(quality());
    let mut a = analysis(&i, true);
    for s in a.steps.iter_mut().take(3) {
        s.status = GuidedStatus::Done;
    }
    let texts = draw(i, a, GuidedStepId::ImageQuality);
    for want in [
        "Image quality",
        "fields checked",
        "Out of focus",
        "Show Beside the Sharpest",
        "Leave Out a Field…",
        "Show Examples",
        "Bleed-through",
        "2 warnings: look at each, then continue.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn a_corrected_warning_no_longer_counts() {
    let mut q = quality();
    for c in &mut q.checks {
        if c.status == ImageCheckStatus::Warning {
            c.status = ImageCheckStatus::Passed;
        }
    }
    let mut uneven = q.checks[0].clone();
    uneven.id = "uneven_light".into();
    uneven.status = ImageCheckStatus::Warning;
    let mut bleed = uneven.clone();
    bleed.id = "single_stained_bleed".into();
    q.checks.extend([uneven, bleed]);
    let mut i = imaging();
    i.quality = Some(q);
    let mut a = analysis(&i, true);
    for s in a.steps.iter_mut().take(3) {
        s.status = GuidedStatus::Done;
    }
    let quality = a
        .steps
        .iter_mut()
        .find(|s| s.id == GuidedStepId::ImageQuality)
        .unwrap();
    quality.facts =
        serde_json::json!({"calibration": {"settings": {"flat_field": true, "unmix": true}}});
    let texts = draw(i, a, GuidedStepId::ImageQuality);
    for want in ["Ready to continue", "Uneven illumination", "Bleed-through"] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(
        !texts.iter().any(|t| t.contains("look at each")),
        "{texts:?}"
    );
}

#[test]
fn your_samples_asks_what_one_sample_is() {
    let mut i = imaging();
    i.samples = ImageSamples {
        unit: None,
        group_factor: None,
        batch_factor: None,
        rows: ["P01_N", "P01_T", "P02_N", "P02_T"]
            .iter()
            .map(|s| {
                let (id, group) = s.split_once('_').unwrap();
                ImageSample {
                    sample: s.to_string(),
                    fields: 2,
                    usable_fields: 2,
                    keep: true,
                    factors: BTreeMap::from([
                        ("group".to_string(), group.to_string()),
                        ("sample_id".to_string(), id.to_string()),
                    ]),
                }
            })
            .collect(),
        checks: Vec::new(),
        table: None,
    };
    let mut a = analysis(&i, true);
    a.steps[1].status = GuidedStatus::Done;
    let texts = draw(i, a, GuidedStepId::Samples);
    for want in [
        "What one sample is:",
        "A person",
        "Say what one sample is to continue.",
        "Controls",
        "Use as Pairs",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

// ---- Display pictures, channel files, factor dropdowns -----------------------------

/// BBBC006's names, as an ImageXpress writes them: the channel, then a
/// long ID, before `.tif`. Two sites, two channels each, joined.
fn imagexpress() -> GuidedImaging {
    let ids = [
        ("w1", "97083f74-b742-4ab9-ae46-d58ae8bfa7b6"),
        ("w2", "376ffd1a-e96b-43ca-9d96-fd2a282c9573"),
    ];
    let fields: Vec<ImageField> = (1..=2)
        .map(|site| {
            let mut f = field(
                &format!("f{site}"),
                "mcf-z-stacks-03212011_a01",
                ImageRole::Sample,
                site,
                1,
                "",
            );
            f.name = format!("mcf-z-stacks-03212011_a01_s{site}");
            f.format = "tiff".into();
            f.channels.truncate(2);
            f.planes = ids
                .iter()
                .enumerate()
                .map(|(c, (w, id))| ImagePlane {
                    file: format!("data/mcf-z-stacks-03212011_a01_s{site}_{w}{id}.tif"),
                    series: 0,
                    channel: c as u32,
                    reader_version: "tifffile".into(),
                    sha256: "0".repeat(64),
                    modified: None,
                })
                .collect();
            f
        })
        .collect();
    let sources = fields
        .iter()
        .flat_map(|f| f.planes.iter())
        .map(|p| ImageCandidate {
            source: format!("/Volumes/Imaging/BBBC006/{}", words::file_name(&p.file)),
            relative: words::file_name(&p.file).to_string(),
            format: "tiff".into(),
            bytes: 720_000,
        })
        .collect();
    GuidedImaging {
        revision: 2,
        sources,
        fields,
        ..GuidedImaging::default()
    }
}

#[test]
fn channel_files_are_joined_past_an_imagexpress_id() {
    let i = imagexpress();
    let joined = words::joined(&i);
    assert_eq!(joined.len(), 2);
    assert_eq!(joined[0].endings, ["_w1", "_w2"]);
    assert_eq!(
        words::joined_line(&i, &joined),
        "4 TIFF files found in /Volumes/Imaging/BBBC006 and below it: one channel per file, joined into 2 fields by their names’ endings (_w1, _w2)."
    );
    // The person's own endings name the files that matched them.
    assert_eq!(
        words::endings_of(
            &["A01_s1-DAPI.tif", "A01_s1-Actin.tif"],
            &["-dapi".to_string(), "-Actin".to_string()]
        ),
        ["-dapi", "-Actin"]
    );
    assert_eq!(
        words::endings_of(&["exp1_A01_s1-DAPI.tif", "exp1_A01_s1-Actin.tif"], &[]),
        ["-DAPI", "-Actin"]
    );
    assert_eq!(
        words::parse_endings(" -DAPI, -Actin ,, -dapi"),
        ["-DAPI", "-Actin"]
    );
    // Nothing joined, one channel a file: a way out.
    let mut lonely = imagexpress();
    for f in &mut lonely.fields {
        f.channels.truncate(1);
        f.planes.truncate(1);
    }
    assert!(words::joined(&lonely).is_empty());
    assert!(
        words::one_channel_line(&lonely)
            .unwrap()
            .starts_with("Each file holds one channel")
    );
    lonely.settings.channel_endings = vec!["-DAPI".into(), "-Actin".into()];
    assert_eq!(
        words::one_channel_line(&lonely).unwrap(),
        "No files were joined by the endings -DAPI, -Actin: each file is a field of its own."
    );
}

#[test]
fn joined_channel_files_show_their_endings_and_change_the_endings() {
    let i = imagexpress();
    let texts = draw(i.clone(), analysis(&i, false), GuidedStepId::Images);
    for want in [
        "Field",
        "Channel files",
        "Joined by",
        "_w1, _w2",
        "Change the Endings…",
        "mcf-z-stacks-03212011_a01_s1",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(
        texts
            .iter()
            .any(|t| t.ends_with("joined into 2 fields by their names’ endings (_w1, _w2).")),
        "{texts:?}"
    );
    // Change the Endings…, open; Use the Usual Endings only once the
    // person's own were saved.
    let texts = draw_with(i.clone(), analysis(&i, false), GuidedStepId::Images, |g| {
        g.endings = Some(signal("_w1, _w2".to_string()));
    });
    for want in [
        "Channel endings",
        words::ENDINGS_EXPLAINED,
        "Cancel",
        "Read Again with These Endings",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    assert!(!texts.iter().any(|t| t == "Use the Usual Endings"));
    let mut own = i.clone();
    own.settings.channel_endings = vec!["_w1".into(), "_w2".into()];
    let texts = draw_with(
        own.clone(),
        analysis(&own, false),
        GuidedStepId::Images,
        |g| {
            g.endings = Some(signal("_w1, _w2".to_string()));
        },
    );
    assert!(texts.iter().any(|t| t == "Use the Usual Endings"));
}

#[test]
fn display_pictures_alone_ask_for_the_microscope_files_or_go_on() {
    let mut i = imaging();
    for f in &mut i.fields {
        f.display_only = true;
        f.format = "png".into();
    }
    assert!(words::only_display(&i));
    // No original to compare: the display pictures' channels are.
    assert_eq!(
        words::same_channels(&i).as_deref(),
        Some("Every field has the same 3 channels in the same order.")
    );
    let texts = draw(i.clone(), analysis(&i, false), GuidedStepId::Images);
    for want in [
        "Choose the Microscope Files…",
        "Go On Without Brightness",
        words::DISPLAY_ONLY_NOTE,
        words::DISPLAY_CHOICE,
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    let said = |i: &GuidedImaging| words::display_only(i).unwrap();
    let merged = "(8-bit colour PNG, the channels merged)";
    assert!(said(&i).contains(merged), "{}", said(&i));
    let mut apart = i.clone();
    for f in &mut apart.fields {
        for (ix, plane) in f.planes.iter_mut().enumerate() {
            plane.file = format!("{ix}-{}", plane.file);
        }
    }
    let said = said(&apart);
    assert!(said.contains("(8-bit colour PNG), and"), "{said}");
    i.settings.without_brightness = true;
    let texts = draw(i.clone(), analysis(&i, true), GuidedStepId::Images);
    assert!(texts.iter().any(|t| t == words::WITHOUT_BRIGHTNESS));
    assert!(!texts.iter().any(|t| t == "Go On Without Brightness"));
    assert!(texts.iter().any(|t| t == "Choose the Microscope Files…"));
    // One original sample field is enough to go on as usual.
    i.fields[0].display_only = false;
    assert!(!words::only_display(&i));
}

#[test]
fn nothing_readable_offers_another_folder() {
    let mut i = imaging();
    i.fields.clear();
    let texts = draw(i.clone(), analysis(&i, false), GuidedStepId::Images);
    for want in [
        "Choose Another Folder…",
        "Read Again",
        words::UNREADABLE_NOTE,
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn factor_values_are_dropdowns_until_a_new_one_is_typed() {
    let mut i = imaging();
    i.samples = ImageSamples {
        unit: Some(sandhill_proto::ImageSampleUnit::Person),
        group_factor: Some("tissue".into()),
        batch_factor: None,
        rows: ["P01_N", "P01_T", "P02_N", "P02_T"]
            .iter()
            .map(|s| {
                let (person, tissue) = s.split_once('_').unwrap();
                ImageSample {
                    sample: s.to_string(),
                    fields: 2,
                    usable_fields: 2,
                    keep: true,
                    factors: BTreeMap::from([
                        ("tissue".to_string(), tissue.to_string()),
                        ("patient".to_string(), person.to_string()),
                    ]),
                }
            })
            .collect(),
        checks: Vec::new(),
        table: None,
    };
    let mut a = analysis(&i, true);
    a.steps[1].status = GuidedStatus::Done;
    let texts = draw(i.clone(), a.clone(), GuidedStepId::Samples);
    // The faces show each value as text.
    for want in ["N", "T", "P01", "P02"] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    // New Value…: that cell alone is typed into.
    let fields = |edit: fn(&mut ImagesGuide)| {
        look_on(
            i.clone(),
            a.clone(),
            GuidedStepId::Samples,
            edit,
            false,
            |app| {
                ["0-0", "0-1", "1-0"].map(|cell| {
                    app.screen()
                        .input_text(&format!("id:samples-value-{cell}"))
                        .is_ok_and(|text| text.is_some())
                })
            },
        )
    };
    assert_eq!(fields(|_| {}), [false; 3]);
    assert_eq!(
        fields(|g| {
            if let Some(d) = g.samples.as_mut() {
                d.typing = Some((0, 0));
            }
        }),
        [true, false, false]
    );
}

/// BBBC006's focus levels unzipped side by side: the same names in
/// `z_00` and `z_33`, two sites each.
fn two_focus_levels() -> GuidedImaging {
    let mut i = imagexpress();
    let one = i.fields.clone();
    i.fields = ["z_00", "z_33"]
        .iter()
        .flat_map(|z| {
            one.iter().map(move |f| {
                let mut f = f.clone();
                f.id = format!("{z}-{}", f.id);
                for p in &mut f.planes {
                    p.file = format!("data/BBBC006/{z}/{}", words::file_name(&p.file));
                }
                f
            })
        })
        .collect();
    i
}

#[test]
fn fields_in_a_folder_and_its_same_named_subfolder_have_distinct_names() {
    let mut i = imaging();
    i.fields.truncate(2);
    for (field, file) in i
        .fields
        .iter_mut()
        .zip(["data/z/s1.tif", "data/z/z/s1.tif"])
    {
        field.name = "s1".into();
        field.planes[0].file = file.into();
    }
    let names = words::names_in_folders(&i);
    assert_eq!(names[&i.fields[0].id], "s1 · z");
    assert_eq!(names[&i.fields[1].id], "s1 · z/z");
}

/// The shrunk input the property test found: two of three fields named `s2`
/// share a folder, so the folder alone named them alike.
#[test]
fn twins_sharing_a_folder_add_their_file_name() {
    let mut i = imaging();
    i.fields.truncate(3);
    for (field, file) in i
        .fields
        .iter_mut()
        .zip(["data/z/s2.tif", "data/s2.tif", "data/s2.czi"])
    {
        field.name = "s2".into();
        field.sample = "P01_T".into();
        field.planes[0].file = file.into();
    }
    let places: Vec<String> = i
        .fields
        .iter()
        .map(|f| words::field_place(&i, &f.id))
        .collect();
    assert_eq!(
        places,
        ["s2 · data/z", "s2 · data/s2.tif", "s2 · data/s2.czi"]
    );
}

#[test]
fn names_repeated_between_folders_say_which_folder() {
    let mut i = two_focus_levels();
    assert_eq!(
        words::field_place(&i, "z_00-f1"),
        "mcf-z-stacks-03212011_a01_s1 · z_00"
    );
    assert_eq!(
        words::field_place(&i, "z_33-f2"),
        "mcf-z-stacks-03212011_a01_s2 · z_33"
    );
    // Image quality's row names all four, never "and 1 more".
    let blurred: Vec<String> = ["z_00-f1", "z_00-f2", "z_33-f1", "z_33-f2"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        words::fields_named(&i, &blurred).unwrap(),
        "mcf-z-stacks-03212011_a01_s1 · z_00, mcf-z-stacks-03212011_a01_s2 · z_00, mcf-z-stacks-03212011_a01_s1 · z_33, mcf-z-stacks-03212011_a01_s2 · z_33"
    );
    // The image view's strip: its bar and tooltips say the folder too.
    let strip = crate::images::strip::Strip::from_imaging(&i);
    assert_eq!(
        strip
            .field("z_33-f1")
            .and_then(|f| f.named.clone())
            .as_deref(),
        Some("mcf-z-stacks-03212011_a01_s1 · z_33")
    );
    assert_eq!(words::names_in_folders(&i).len(), 4);
    // A name of its own, or twins in one folder, keep the usual words.
    assert_eq!(words::field_place(&imaging(), "f2"), "P01_N · field 2");
    assert!(words::names_in_folders(&imagexpress()).is_empty());
    for f in &mut i.fields {
        for p in &mut f.planes {
            p.file = format!("data/{}", words::file_name(&p.file));
        }
    }
    assert!(words::names_in_folders(&i).is_empty());

    // Drawn: Out of focus names the four sites with their folders.
    let mut i = two_focus_levels();
    let mut q = quality();
    q.fields_checked = 4;
    for check in &mut q.checks {
        check.fields = blurred.clone();
        for finding in &mut check.findings {
            finding.field = "z_33-f2".into();
            finding.example_field = Some("z_00-f1".into());
        }
    }
    i.quality = Some(q);
    let mut a = analysis(&i, true);
    for s in a.steps.iter_mut().take(3) {
        s.status = GuidedStatus::Done;
    }
    let texts = draw_with(i, a, GuidedStepId::ImageQuality, |g| {
        g.detail = Some(super::Detail::Focus);
    });
    for want in [
        "In mcf-z-stacks-03212011_a01_s1 · z_00, mcf-z-stacks-03212011_a01_s2 · z_00, mcf-z-stacks-03212011_a01_s1 · z_33, mcf-z-stacks-03212011_a01_s2 · z_33.",
        "Out of focus: mcf-z-stacks-03212011_a01_s2 · z_33, beside the sharpest field",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn two_samples_in_each_group_is_ticked_only_when_counted() {
    let row = |name: &str, group: &str| {
        let mut factors = BTreeMap::new();
        factors.insert("group".to_string(), group.to_string());
        (name.to_string(), factors)
    };
    // One sample and no group chosen: the record says nothing, so this
    // says it is short instead of ticking it.
    let (ok, short) = words::samples_ok(&[row("A", "")], None, &[1]);
    assert!(!ok.iter().any(|l| l.starts_with("At least 2")));
    assert_eq!(
        short,
        ["Only 1 sample: Compare groups needs at least 2 samples in each group."]
    );
    let (ok, short) = words::samples_ok(
        &[row("A", "N"), row("B", "N"), row("C", "T")],
        Some("group"),
        &[3, 3, 3],
    );
    assert!(!ok.iter().any(|l| l.starts_with("At least 2")));
    assert_eq!(
        short,
        ["T has only 1 sample: Compare groups needs at least 2 in each group."]
    );
    let four = [row("A", "N"), row("B", "N"), row("C", "T"), row("D", "T")];
    let (ok, short) = words::samples_ok(&four, Some("group"), &[3, 3, 3, 3]);
    assert!(short.is_empty());
    assert_eq!(ok[0], "At least 2 samples in each group.");
}

#[test]
fn the_bleed_through_card_draws_the_controls_pixels() {
    let mut i = imaging();
    i.quality = Some(quality());
    let mut a = analysis(&i, true);
    for s in a.steps.iter_mut().take(3) {
        s.status = GuidedStatus::Done;
    }
    let texts = draw_with(i, a, GuidedStepId::ImageQuality, |g| {
        g.areas.card = Some(super::areas::Correction::Bleed);
        g.areas.bleed_scatter = Some(super::area_facts::BleedScatter {
            channels: vec![1, 2],
            markers: vec!["CD31".into(), "aSMA".into()],
            fraction: Some(0.072),
            field: None,
            pixels: (0..400)
                .map(|k| {
                    let v = f64::from(k) * 10.0;
                    [v, v * 0.072]
                })
                .collect(),
        });
    });
    for want in [
        "7.2% of CD31’s light",
        "CD31 channel",
        "aSMA channel",
        "4,000",
        "Each pixel of the control’s tissue, its CD31 channel against its aSMA channel. The dashed line’s slope is the share of CD31’s light that reaches aSMA’s channel.",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

#[test]
fn positive_areas_first_page_shows_the_tissue_once_found() {
    let mut i = imaging();
    i.quality = Some(quality());
    let mut a = analysis(&i, true);
    for s in a.steps.iter_mut() {
        match s.id {
            GuidedStepId::Images
            | GuidedStepId::Channels
            | GuidedStepId::Samples
            | GuidedStepId::ImageQuality => s.status = GuidedStatus::Done,
            _ => {}
        }
        if s.id == GuidedStepId::Channels {
            s.facts = serde_json::json!({"area_markers": [{"channel": 1, "vessels": true, "coverage": 2}, {"channel": 2}]});
        }
        if s.id == GuidedStepId::PositiveAreas {
            // The tissue pass at this revision: four fields under half
            // tissue (of 1,048,576 pixels), and a 500 × 400 fold left out.
            let fields: serde_json::Map<String, serde_json::Value> = (1..=8)
                .map(|n| {
                    let pixels = if n <= 4 { 400_000.0 } else { 1_000_000.0 };
                    (
                        format!("f{n}"),
                        serde_json::json!({"folder": format!("areas/tissue-1/f{n}"),
                            "tissue_pixels": pixels, "tissue_um2": pixels * 0.31 * 0.31, "blocks": []}),
                    )
                })
                .collect();
            s.facts = serde_json::json!({
                "tissue_preview": {"revision": 3, "settings": null, "fields": fields},
                "regions": [{"id": "r1", "field": "f1", "name": "Fold", "exclude": true,
                    "polygons": [{"rings": [[[0.0, 0.0], [500.0, 0.0], [500.0, 400.0], [0.0, 400.0]]]}]}]
            });
        }
    }
    let texts = draw(i.clone(), a.clone(), GuidedStepId::PositiveAreas);
    for want in [
        "0.54 mm²",
        "tissue in 8 fields",
        "66.8%",
        "of the fields’ area",
        "0.02 mm²",
        "excluded",
        "4 fields are under half tissue. They count by their tissue only, so they weigh less in their sample.",
        "Show the Tissue on Every Field",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
    // The same pixel size typed, where the files have none.
    let mut typed = a.clone();
    let imaging = typed.imaging.as_mut().unwrap();
    imaging.settings.manual_pixel_um = Some([0.31, 0.31]);
    for f in &mut imaging.fields {
        (f.pixel_x_um, f.pixel_y_um) = (None, None);
    }
    use super::area_facts::tissue;
    let all = tissue(&a).unwrap();
    assert_eq!(tissue(&typed).unwrap(), all, "a typed size");
    // A later save: the pass is out of date, so no tiles.
    let (mut later, mut a) = (i, a);
    later.revision = 4;
    a.imaging = Some(Box::new(later.clone()));
    let texts = draw(later, a, GuidedStepId::PositiveAreas);
    assert!(
        !texts.iter().any(|t| t == "tissue in 8 fields"),
        "{texts:?}"
    );
}

/// Positive areas' lines page with both lines from the control.
fn area_lines(g: &mut ImagesGuide) {
    use super::area_facts::AreaLine;
    let line = |channel, label: &str| AreaLine {
        channel,
        label: label.into(),
        suggestion: Some(200.0),
        method: sandhill_proto::CellThresholdMethod::Control,
        ..AreaLine::default()
    };
    g.areas.lines = Some(Ok(vec![line(1, "CD31"), line(2, "aSMA")]));
}

/// Image quality checked, CD31 (with its vessels) and αSMA measured as
/// areas.
fn areas_ready() -> GuidedAnalysis {
    let i = imaging_quality();
    let mut a = analysis(&i, true);
    for s in a.steps.iter_mut() {
        if matches!(
            s.id,
            GuidedStepId::Images
                | GuidedStepId::Channels
                | GuidedStepId::Samples
                | GuidedStepId::ImageQuality
        ) {
            s.status = GuidedStatus::Done;
        }
        if s.id == GuidedStepId::Channels {
            s.facts = serde_json::json!({"area_markers": [{"channel": 1, "vessels": true}, {"channel": 2}]});
        }
    }
    a.imaging = Some(Box::new(i));
    a
}

/// Positive areas' marker pills, Set from, the group names switch and
/// every footer: what each says, and which buttons are there, take a
/// click and are picked (before the image steps share their controls,
/// `docs/design/less-code-plan.md`, phase 3).
#[test]
fn positive_areas_controls_and_footers_as_drawn() {
    use super::cells::LineDraft;
    use sandhill_proto::CellThresholdMethod;
    let ids = [
        "areas-marker-0",
        "areas-marker-1",
        "areas-from-control",
        "areas-from-otsu",
        "areas-by-eye",
        "areas-hide-groups",
        "areas-set-lines",
        "areas-change",
        "areas-cancel",
        "areas-next",
        "areas-save",
        "guided-continue",
    ];
    let unchecked = || {
        let mut a = areas_ready();
        for s in a.steps.iter_mut() {
            if s.id == GuidedStepId::ImageQuality {
                s.status = GuidedStatus::NotRun;
            }
        }
        a
    };
    let no_markers = || {
        let mut a = areas_ready();
        for s in a.steps.iter_mut() {
            if s.id == GuidedStepId::Channels {
                s.facts = serde_json::json!({"area_markers": []});
            }
        }
        a
    };
    let measured = || {
        let mut a = areas_ready();
        for s in a.steps.iter_mut() {
            if s.id == GuidedStepId::PositiveAreas {
                s.status = GuidedStatus::Done;
                s.facts = serde_json::json!({
                    "thresholds": [
                        {"channel": 1, "value": 200.0, "method": "control", "marker": "CD31"},
                        {"channel": 2, "value": 150.0, "method": "manual", "marker": "aSMA"},
                    ],
                    "areas_table": "results/tables/image-areas-1/areas.csv",
                });
            }
        }
        a
    };
    /// A case: its name, the record, the Guide's state, what the footer
    /// says, and what each id is.
    type Case = (
        &'static str,
        GuidedAnalysis,
        fn(&mut ImagesGuide),
        &'static str,
        [&'static str; 12],
    );
    let cases: Vec<Case> = vec![
        (
            "quality not checked",
            unchecked(),
            area_lines,
            "Run Image quality first.",
            [
                "areas-marker-0: absent",
                "areas-marker-1: absent",
                "areas-from-control: absent",
                "areas-from-otsu: absent",
                "areas-by-eye: absent",
                "areas-hide-groups: absent",
                "areas-set-lines: absent",
                "areas-change: absent",
                "areas-cancel: absent",
                "areas-next: absent",
                "areas-save: absent",
                "guided-continue: off picked",
            ],
        ),
        (
            "no marker",
            no_markers(),
            area_lines,
            "No marker is measured as an area.",
            [
                "areas-marker-0: absent",
                "areas-marker-1: absent",
                "areas-from-control: absent",
                "areas-from-otsu: absent",
                "areas-by-eye: absent",
                "areas-hide-groups: absent",
                "areas-set-lines: absent",
                "areas-change: absent",
                "areas-cancel: absent",
                "areas-next: absent",
                "areas-save: absent",
                "guided-continue: on picked",
            ],
        ),
        (
            "lines not read yet",
            areas_ready(),
            |_| {},
            "One line per marker comes next.",
            [
                "areas-marker-0: absent",
                "areas-marker-1: absent",
                "areas-from-control: absent",
                "areas-from-otsu: absent",
                "areas-by-eye: absent",
                "areas-hide-groups: absent",
                "areas-set-lines: on picked",
                "areas-change: absent",
                "areas-cancel: absent",
                "areas-next: absent",
                "areas-save: absent",
                "guided-continue: absent",
            ],
        ),
        (
            "lines being read",
            areas_ready(),
            |g| g.areas.loading = true,
            "Reading each marker’s tissue pixels",
            [
                "areas-marker-0: absent",
                "areas-marker-1: absent",
                "areas-from-control: absent",
                "areas-from-otsu: absent",
                "areas-by-eye: absent",
                "areas-hide-groups: absent",
                "areas-set-lines: absent",
                "areas-change: absent",
                "areas-cancel: absent",
                "areas-next: absent",
                "areas-save: off picked",
                "guided-continue: absent",
            ],
        ),
        (
            "the first line, from the control",
            areas_ready(),
            area_lines,
            "CD31: 200, from the control. aSMA is next.",
            [
                "areas-marker-0: on picked",
                "areas-marker-1: on",
                "areas-from-control: on picked",
                "areas-from-otsu: on",
                "areas-by-eye: on",
                "areas-hide-groups: on picked",
                "areas-set-lines: absent",
                "areas-change: absent",
                "areas-cancel: absent",
                "areas-next: on picked",
                "areas-save: on picked",
                "guided-continue: absent",
            ],
        ),
        (
            "the last line, group names hidden",
            areas_ready(),
            |g| {
                area_lines(g);
                g.areas.shown = 1;
                g.areas.groups_hidden = true;
            },
            "aSMA: 200, from the control.",
            [
                "areas-marker-0: on",
                "areas-marker-1: on picked",
                "areas-from-control: on picked",
                "areas-from-otsu: on",
                "areas-by-eye: on",
                "areas-hide-groups: on picked",
                "areas-set-lines: absent",
                "areas-change: absent",
                "areas-cancel: absent",
                "areas-next: absent",
                "areas-save: on picked",
                "guided-continue: absent",
            ],
        ),
        (
            "set by eye, while changing",
            areas_ready(),
            |g| {
                area_lines(g);
                g.areas.shown = 1;
                g.areas.editing = true;
                g.areas.drafts.insert(
                    2,
                    LineDraft {
                        value: 150.0,
                        method: CellThresholdMethod::Manual,
                    },
                );
            },
            "aSMA: 150, set by eye.",
            [
                "areas-marker-0: on",
                "areas-marker-1: on picked",
                "areas-from-control: on",
                "areas-from-otsu: on",
                "areas-by-eye: on picked",
                "areas-hide-groups: on picked",
                "areas-set-lines: absent",
                "areas-change: absent",
                "areas-cancel: on picked",
                "areas-next: absent",
                "areas-save: on picked",
                "guided-continue: absent",
            ],
        ),
        (
            "a line with nothing suggested",
            areas_ready(),
            |g| {
                area_lines(g);
                if let Some(Ok(lines)) = &mut g.areas.lines {
                    lines[0].suggestion = None;
                }
            },
            "Set CD31’s line: click the histogram or type a value.",
            [
                "areas-marker-0: on picked",
                "areas-marker-1: on",
                "areas-from-control: on",
                "areas-from-otsu: on",
                "areas-by-eye: on",
                "areas-hide-groups: on picked",
                "areas-set-lines: absent",
                "areas-change: absent",
                "areas-cancel: absent",
                "areas-next: on picked",
                "areas-save: off picked",
                "guided-continue: absent",
            ],
        ),
        (
            "lines saved",
            measured(),
            area_lines,
            "Both lines saved",
            [
                "areas-marker-0: absent",
                "areas-marker-1: absent",
                "areas-from-control: absent",
                "areas-from-otsu: absent",
                "areas-by-eye: absent",
                "areas-hide-groups: absent",
                "areas-set-lines: absent",
                "areas-change: on picked",
                "areas-cancel: absent",
                "areas-next: absent",
                "areas-save: absent",
                "guided-continue: on picked",
            ],
        ),
    ];
    for (case, a, edit, said, want) in cases {
        let (texts, states) = line_page(a, GuidedStepId::PositiveAreas, edit, &ids);
        assert!(texts.iter().any(|t| t == said), "{case}: {said}: {texts:?}");
        assert_eq!(states, want, "{case}");
    }
    // The controls' words, and the note beside the switch.
    let (texts, _) = line_page(areas_ready(), GuidedStepId::PositiveAreas, area_lines, &[]);
    for want in [
        "Marker",
        "Set from",
        "The control",
        "Otsu on the tissue",
        "By eye",
        "Group names hidden",
        "Samples show as letters while a line is set.",
        "Next Marker",
        "Save the Lines",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
    }
}

/// The same, while the record is read again after a save.
fn area_lines_reading(g: &mut ImagesGuide) {
    area_lines(g);
    g.reading = 1;
}

#[test]
fn a_run_right_after_a_save_waits_for_the_saved_revision() {
    // The handoff: a save on its way, its answer, then the record read
    // again. The revision it replaced is never offered to a run.
    let mut g = ImagesGuide {
        imaging: Some(imaging()),
        ..ImagesGuide::default()
    };
    assert_eq!(g.send_revision(), Some(3));
    g.sending = true;
    assert_eq!(g.send_revision(), None, "while the save is on its way");
    // The save answered: the read is counted before `sending` ends.
    g.reading += 1;
    g.sending = false;
    assert!(g.waiting());
    assert_eq!(g.send_revision(), None, "while the record is read again");
    // A job ended meanwhile: its own read is counted too.
    g.reading += 1;
    g.read_landed();
    assert_eq!(g.send_revision(), None, "until the last read lands");
    g.imaging.as_mut().unwrap().revision = 4;
    g.read_landed();
    assert_eq!(g.send_revision(), Some(4), "the save's revision");
    g.read_landed();
    assert_eq!(g.reading, 0, "a read dropped twice never goes below none");

    // Drawn: Save the Lines (Positive areas' Measure) waits for the read.
    let i = imaging();
    let mut a = analysis(&i, true);
    for s in a.steps.iter_mut() {
        if matches!(
            s.id,
            GuidedStepId::Images
                | GuidedStepId::Channels
                | GuidedStepId::Samples
                | GuidedStepId::ImageQuality
        ) {
            s.status = GuidedStatus::Done;
        }
        if s.id == GuidedStepId::Channels {
            s.facts = serde_json::json!({"area_markers": [{"channel": 1, "vessels": true}, {"channel": 2}]});
        }
    }
    let mut i = i;
    i.quality = Some(quality());
    a.imaging = Some(Box::new(i.clone()));
    let step = GuidedStepId::PositiveAreas;
    assert!(enabled(
        i.clone(),
        a.clone(),
        step,
        area_lines,
        "areas-save"
    ));
    assert!(!enabled(i, a, step, area_lines_reading, "areas-save"));
}

mod pixel_sizes {
    use super::*;
    use proptest::prelude::*;
    use sandhill_proto::{ImageSettings, PixelFrom};

    /// Your images says where the pixel size comes from, and a typed one
    /// can take its place (Juanjose, 2026-12-26, Q1848).
    #[test]
    fn your_images_says_where_the_pixel_size_comes_from_and_takes_another() {
        let of = |from: Option<PixelFrom>, um: Option<f64>, only_first: bool| {
            let mut i = imaging();
            let fields = i.fields.iter_mut().filter(|f| f.exclusion.is_none());
            for field in fields.take(if only_first { 1 } else { usize::MAX }) {
                (field.pixel_x_um, field.pixel_y_um) = (um, um);
                (field.pixel_from, field.format) = (from, "tiff".into());
            }
            i
        };
        let own = "The pixel size comes from ";
        let tags = "The pixel size comes from the TIFFs’ resolution. Compare it with the microscope’s software.";
        let imagej = "The pixel size comes from ImageJ’s calibration in the files.";
        for (what, i, line, asked) in [
            (
                "ImageJ",
                of(Some(PixelFrom::ImageJ), Some(12.0), false),
                imagej,
                false,
            ),
            (
                "tags",
                of(Some(PixelFrom::Resolution), Some(0.5), false),
                tags,
                false,
            ),
            ("none", of(None, None, false), words::NO_PIXEL, true),
            (
                "an older dpi",
                of(None, Some(84.67), false),
                words::NO_PIXEL,
                true,
            ),
        ] {
            let texts = draw(i.clone(), analysis(&i, true), GuidedStepId::Images);
            assert!(texts.iter().any(|t| t == line), "{what}: {texts:?}");
            assert_eq!(texts.iter().any(|t| t.starts_with(own)), !asked, "{what}");
            assert!(!texts.iter().any(|t| t == "84.67"), "{what}: {texts:?}");
        }
        let some = of(None, None, true);
        let texts = draw(some.clone(), analysis(&some, true), GuidedStepId::Images);
        let one = texts
            .iter()
            .any(|t| t.starts_with("1 image carries no pixel size."));
        assert!(one, "{texts:?}");
        let every = "For every image, also where a file has its own";
        assert!(texts.iter().any(|t| t == every), "{texts:?}");

        let i = of(Some(PixelFrom::Microscope), Some(0.5), false);
        let read = analysis(&i, true);
        look_on(
            i,
            read,
            GuidedStepId::Images,
            |_| {},
            false,
            |app| {
                assert!(!app.screen().matches("id:images-pixel").unwrap());
                app.press("id:images-pixel-another").unwrap();
                app.wait_for("id:images-pixel").unwrap();
                assert!(app.shows(words::PIXEL_FOR_ALL));
            },
        );
    }

    /// Continue saves the page first when the size that counts is another.
    #[test]
    fn a_size_typed_over_the_files_is_a_change_to_save() {
        let was = |um: Option<f64>, pixel_for_all| ImageSettings {
            manual_pixel_um: um.map(|um| [um, um]),
            pixel_for_all,
            ..Default::default()
        };
        for (was, typed, for_all, changed) in [
            (was(None, false), "", false, false),
            (was(None, false), "", true, false),
            (was(None, false), "0.5", true, true),
            (was(Some(0.5), true), "0.5", true, false),
            (was(Some(0.5), true), "0,65", true, true),
            (was(Some(0.5), true), "", true, true),
            (was(Some(0.5), false), "0.5", true, true),
            (was(Some(0.5), false), "0.5", false, false),
        ] {
            let is = super::super::run::pixel_changed(&was, typed, for_all);
            assert_eq!(is, changed, "{was:?} {typed:?} {for_all}");
        }
    }

    /// A pixel size as a file can give it: none, 0, below 0, not a number,
    /// or a real size.
    fn size() -> impl Strategy<Value = Option<f64>> {
        prop_oneof![
            Just(None),
            Just(Some(0.0)),
            Just(Some(-0.0)),
            (-5.0..0.0f64).prop_map(Some),
            Just(Some(f64::NAN)),
            (0.01..2.0f64).prop_map(Some),
        ]
    }

    fn real(size: Option<f64>) -> bool {
        size.is_some_and(|um| um > 0.0)
    }

    proptest! {
        /// A pixel size of 0 or less reads as unknown, never as a size
        /// (7806fa4e): Your images asks for one, and no field's words give
        /// it.
        #[test]
        fn a_pixel_size_of_zero_or_less_reads_as_unknown(
            sizes in prop::collection::vec((size(), size(), any::<bool>()), 9),
        ) {
            let mut i = imaging();
            for (field, (x, y, set_aside)) in i.fields.iter_mut().zip(&sizes) {
                field.pixel_x_um = *x;
                field.pixel_y_um = *y;
                field.exclusion = set_aside.then(|| "Out of focus.".into());
            }
            let missing = sizes.iter().any(|(x, y, aside)| !aside && !(real(*x) && real(*y)));
            prop_assert_eq!(words::needs_pixel(&i), missing);
            for field in &i.fields {
                let facts = crate::images::words::facts(field, None, true);
                prop_assert_eq!(facts.contains("µm per pixel"), real(field.pixel_x_um), "{}", facts);
                let lines = crate::images::words::this_field(field, "data/P01_T.czi", 0, 1);
                let unknown = lines.iter().any(|l| l.contains("pixel size unknown"));
                prop_assert_eq!(unknown, !real(field.pixel_x_um), "{:?}", lines);
            }
        }
    }
}

mod shown_names {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    /// A field's file, as `data/…/stem.ext`, and its sample: few folder
    /// names and stems, so the same names come up in different folders and
    /// in one folder with two kinds of file (`s1.tif` beside `s1.czi`). The
    /// field is named by the file's stem, as the background program names
    /// it.
    fn file() -> impl Strategy<Value = (Vec<&'static str>, &'static str, &'static str, &'static str)>
    {
        (
            prop::collection::vec(
                prop::sample::select(vec!["z", "z_00", "P01", "a", "data"]),
                0..4,
            ),
            prop::sample::select(vec!["s1", "s2", "P01_T_field01"]),
            prop::sample::select(vec!["tif", "czi", "ome.tif", "nd2"]),
            prop::sample::select(vec!["P01_T", "P02_T", "P01_N"]),
        )
    }

    proptest! {
        /// Every field in an analysis gets a shown name no other field has
        /// (acc5e071; phase 1 pinned one nested-folder case): the place
        /// Image quality and the checks name it by.
        #[test]
        fn every_field_gets_a_name_no_other_field_has(
            files in prop::collection::vec(file(), 2..9),
        ) {
            let mut seen = BTreeSet::new();
            let mut i = imaging();
            let template = i.fields[0].clone();
            i.fields.clear();
            for (n, (dirs, stem, ext, sample)) in files.iter().enumerate() {
                let folders: String = dirs.iter().map(|d| format!("{d}/")).collect();
                let path = format!("data/{folders}{stem}.{ext}");
                // One file per path; a Mac's disk doesn't tell case apart.
                if !seen.insert(path.to_lowercase()) {
                    continue;
                }
                let mut field = template.clone();
                field.id = format!("f{n}");
                field.name = (*stem).into();
                field.sample = (*sample).into();
                field.planes[0].file = path;
                i.fields.push(field);
            }
            let shown: Vec<String> = i.fields.iter().map(|f| words::field_place(&i, &f.id)).collect();
            let unique: BTreeSet<&String> = shown.iter().collect();
            let files: Vec<&str> = i.fields.iter().map(|f| f.planes[0].file.as_str()).collect();
            prop_assert_eq!(unique.len(), shown.len(), "{:?} from {:?}", shown, files);
        }
    }
}

/// Juanjose, 2026-12-16: the image Guide's tables copy with their column
/// names and a cell under each, also where a cell shows a control.
#[test]
fn the_tables_copy_a_cell_under_each_column_name() {
    let im = imaging();
    let copied = |imaging: GuidedImaging, analysis, step, edit, inside: &'static str| {
        look_on(imaging, analysis, step, edit, false, |app| {
            super::super::copying::whole_table(app, inside)
        })
    };
    let by_sample = copied(
        im.clone(),
        analysis(&im, false),
        GuidedStepId::Images,
        |_| {},
        "id:images-sample-0",
    );
    assert_eq!(
        by_sample[..2],
        [
            "Use | Sample | Role | Fields | Files | Slices | Size",
            "Yes | P01_N | Sample | 2 | P01_N_field01 and 02.czi | 8 | 180 MB"
        ]
    );
    let channels = copied(
        im.clone(),
        analysis(&im, true),
        GuidedStepId::Channels,
        |_| {},
        "id:channels-marker-0",
    );
    assert_eq!(
        channels[..3],
        [
            "# | In the files | Light (in / out) | Colour | Marker | Use | Measure",
            "1 | DAPI | 401 / 461 nm | From the Wavelength | DAPI | Nuclei | Finds the cells and the tissue",
            "2 | AF488 | 460 / 520 nm | From the Wavelength | AF488 | Marker | Cells"
        ]
    );
    let mut named = imaging();
    named.samples = ImageSamples {
        unit: Some(sandhill_proto::ImageSampleUnit::Person),
        group_factor: Some("tissue".into()),
        batch_factor: None,
        rows: ["P01_N", "P01_T"]
            .iter()
            .map(|s| {
                let (person, tissue) = s.split_once('_').unwrap();
                ImageSample {
                    sample: s.to_string(),
                    fields: 2,
                    usable_fields: 2,
                    keep: *s == "P01_N",
                    factors: BTreeMap::from([
                        ("tissue".to_string(), tissue.to_string()),
                        ("patient".to_string(), person.to_string()),
                    ]),
                }
            })
            .collect(),
        checks: Vec::new(),
        table: None,
    };
    let mut done = analysis(&named, true);
    done.steps[1].status = GuidedStatus::Done;
    assert_eq!(
        copied(named, done, GuidedStepId::Samples, |_| {}, "text:Fields"),
        [
            "Keep | Sample | Fields | tissue | patient",
            "Yes | P01_N | 2 | N | P01",
            "No | P01_T | 2 | T | P01"
        ]
    );
    let settings = copied(
        im.clone(),
        analysis(&im, true),
        GuidedStepId::Channels,
        |_| {},
        "text:From the files",
    );
    assert_eq!(settings[0], "From the files | DAPI | AF488 | AF647");
    assert_eq!(settings[2], "Detector gain | 640 V | 640 to 700 V | 680 V");
}
