//! The Western blot pages without a window: the words and numbers they
//! make, the lane under a click on a leaning gel, and each page drawn from
//! a made-up record as the drawings show it (`blots`, `lanes`, `bands` in
//! `docs/design/ui/western-qpcr/`).

use nsh_core::prelude::*;
use sandhill_proto::*;

use super::pages::{self, Page};
use super::{BlotsGuide, LaneRow, SampleRow, blot};
use crate::quick::guided::images::view::Do;

#[test]
fn numbers_read_in_thousands() {
    assert_eq!(super::thousands(65535), "65,535");
    assert_eq!(super::thousands(212), "212");
    assert_eq!(super::thousands(-1486), "−1,486");
    assert_eq!(super::in_thousands(1_486_402.0), "1,486");
    assert_eq!(super::in_thousands(38_497_600.0), "38,498");
    assert_eq!(super::in_thousands(499.0), "0");
}

#[test]
fn a_loading_order_is_one_name_a_lane() {
    assert_eq!(
        super::loading_order("Veh_1\tR1881_1\tEnza_1"),
        ["Veh_1", "R1881_1", "Enza_1"]
    );
    assert_eq!(
        super::loading_order("Veh_1\nR1881_1\n\nEnza_1\n"),
        ["Veh_1", "R1881_1", "", "Enza_1"]
    );
    assert_eq!(super::loading_order("Veh_1, R1881_1"), ["Veh_1", "R1881_1"]);
    assert_eq!(super::loading_order("Veh_1 R1881_1"), ["Veh_1", "R1881_1"]);
}

#[test]
fn marker_sizes_run_from_the_top() {
    assert_eq!(
        super::sizes("250, 150, 100 75 50kDa").unwrap(),
        [250.0, 150.0, 100.0, 75.0, 50.0]
    );
    assert!(
        super::sizes("50, 100")
            .unwrap_err()
            .contains("largest first")
    );
    assert!(super::sizes("250").unwrap_err().contains("at least two"));
    assert!(super::sizes("250, many").unwrap_err().contains("“many”"));
    assert_eq!(
        super::sizes_words(&[250.0, 150.0, 37.5, 15.0]),
        "250, 150, 37.5 and 15"
    );
}

#[test]
fn a_click_finds_the_lane_under_it_on_a_leaning_gel() {
    let lanes = [(100.0, 150.0), (170.0, 220.0), (240.0, 290.0)];
    // Upright: plain columns.
    assert_eq!(super::lane_at(&lanes, 0.0, 120.0, 10.0), Some(0));
    assert_eq!(super::lane_at(&lanes, 0.0, 280.0, 500.0), Some(2));
    // A gap between lanes: the nearest.
    assert_eq!(super::lane_at(&lanes, 0.0, 162.0, 10.0), Some(1));
    // Leaning 0.1 columns a row: at row 700 lane 1 runs from 170 to 220.
    assert_eq!(super::lane_at(&lanes, 0.1, 180.0, 700.0), Some(0));
    assert_eq!(super::edge_at(100.0, 0.1, 700.0), 170.0);
    assert_eq!(super::lane_at(&[], 0.0, 1.0, 1.0), None);
}

#[test]
fn the_view_fits_the_room_and_gives_each_lane_room_for_a_name() {
    // 1,440 × 1,080 in 1,000 points across, at most 420 tall, its lanes
    // 200 pixels apart: as wide as the room, squeezed down its length.
    let (x, y) = super::scale_for(1440, 1080, 1000.0, 420.0, 200.0, 64.0);
    assert!((x - 1000.0 / 1440.0).abs() < 1e-6);
    assert!((y - 420.0 / 1080.0).abs() < 1e-6);
    // Lanes close together: wider than the room, so the view scrolls
    // across, never past the picture's own pixels.
    let (x, _) = super::scale_for(2047, 2047, 600.0, 420.0, 60.0, 64.0);
    assert!((x - 1.0).abs() < 1e-6);
    let (x, y) = super::scale_for(4000, 1000, 600.0, 420.0, 200.0, 64.0);
    assert!((x - 0.32).abs() < 1e-6 && (y - 0.32).abs() < 1e-6);
    // A short picture is never stretched down.
    let (x, y) = super::scale_for(800, 200, 1000.0, 420.0, 100.0, 64.0);
    assert!((x - 1.0).abs() < 1e-6 && (y - 1.0).abs() < 1e-6);
    assert_eq!(
        super::pitch(&[(0.0, 50.0), (60.0, 110.0), (130.0, 180.0)]),
        60.0
    );
    assert_eq!(super::pitch(&[(10.0, 50.0)]), 40.0);
}

fn picture(protein: &str, role: BlotRole, saturated: u64, brightest: f64) -> BlotPicture {
    BlotPicture {
        id: format!("data/blot1_{protein}.tif"),
        file: format!("data/blot1_{protein}.tif"),
        page: 0,
        sha256: "0".repeat(64),
        width: 1440,
        height: 1080,
        stored_bits: 16,
        real_bits: Some(16),
        float: false,
        colour: "grey".into(),
        alpha: false,
        compression: "NONE".into(),
        software: String::new(),
        brightest,
        top: Some(65535.0),
        saturated,
        dark_bands: false,
        display_copy: None,
        exposure: None,
        protein: Some(if role == BlotRole::LoadingTotal {
            "Total protein".into()
        } else {
            protein.into()
        }),
        guessed: true,
        role,
        membrane: 1,
        display: None,
        display_saved: None,
        display_scale: 1.0,
    }
}

const NAMES: [&str; 9] = [
    "Veh_1", "R1881_1", "Enza_1", "Veh_2", "R1881_2", "Enza_2", "Veh_3", "R1881_3", "Enza_3",
];

/// The drawings' blot: four pictures of one membrane, GAPDH saturated in
/// lanes 5 to 7, a figure's JPEG set aside; twelve lanes, a marker, nine
/// samples and two empty; PSA and total protein measured.
fn record() -> GuidedBlots {
    let mut lanes = Vec::new();
    for i in 0..12 {
        let left = 30.0 + 110.0 * f64::from(i);
        lanes.push(BlotLane {
            left,
            right: left + 90.0,
            holds: match i {
                0 => BlotLaneHolds::Marker,
                10 | 11 => BlotLaneHolds::Empty,
                _ => BlotLaneHolds::Sample,
            },
            sample: if (1..10).contains(&i) {
                NAMES[i as usize - 1].into()
            } else {
                String::new()
            },
        });
    }
    let samples = ImageSamples {
        unit: Some(ImageSampleUnit::IndependentExperiment),
        group_factor: Some("group".into()),
        batch_factor: Some("experiment".into()),
        rows: NAMES
            .iter()
            .map(|n| {
                let (g, e) = n.split_once('_').unwrap();
                let g = if g == "Veh" { "Vehicle" } else { g };
                ImageSample {
                    sample: (*n).into(),
                    fields: 1,
                    usable_fields: 1,
                    keep: true,
                    factors: [
                        ("group".to_string(), g.to_string()),
                        ("experiment".to_string(), e.to_string()),
                    ]
                    .into_iter()
                    .collect(),
                }
            })
            .collect(),
        checks: Vec::new(),
        table: None,
    };
    let psa = [183, 1350, 498, 219, 1486, 538, 164, 1345, 554];
    let bands = psa
        .iter()
        .enumerate()
        .map(|(i, v)| BlotBand {
            picture: "data/blot1_PSA.tif".into(),
            band: 0,
            lane: i as u32 + 1,
            top: 700.0,
            bottom: 740.0,
            peak: 720.0,
            volume: f64::from(*v) * 1000.0 + 120.0,
            raw: f64::from(*v) * 1075.0,
            background: f64::from(*v) * 75.0,
            pixels: 3600,
            saturated: 0,
            kda: Some(33.0),
            faint: false,
            below_noise: false,
            below_tenth: false,
            fixed: false,
        })
        .collect();
    let totals = (1..10)
        .map(|lane| BlotTotal {
            picture: "data/blot1_StainFree.tif".into(),
            lane,
            volume: 38_498_000.0 + f64::from(lane) * 1000.0,
        })
        .collect();
    GuidedBlots {
        revision: 4,
        sources: ["PSA", "AR", "GAPDH", "StainFree"]
            .iter()
            .map(|p| BlotCandidate {
                source: format!("/Volumes/Lab/Blots/2026-11-20 LNCaP R1881/blot1_{p}.tif"),
                relative: format!("blot1_{p}.tif"),
                bytes: 3_100_000,
            })
            .collect(),
        aside: vec![BlotAside {
            file: "Fig2_PSA_final.jpg".into(),
            reason: "Saved for a figure (a JPEG, saved for a figure): the brightness was changed when it was saved, so it can't be measured.".into(),
            display_copy: true,
        }],
        pictures: vec![
            picture("PSA", BlotRole::Interest, 0, 41260.0),
            picture("AR", BlotRole::Interest, 0, 52804.0),
            picture("GAPDH", BlotRole::LoadingProtein, 212, 65535.0),
            picture("StainFree", BlotRole::LoadingTotal, 0, 38112.0),
        ],
        picture_checks: vec![
            GuidedCheck {
                outcome: GuidedOutcome::Warning,
                text: "GAPDH: 212 pixels sit on the top value (65,535). Those bands were brighter than the camera could record, so their numbers come out too low. A shorter exposure of the same blot would fix it.".into(),
            },
            GuidedCheck {
                outcome: GuidedOutcome::Pass,
                text: "All 4 pictures are the imager's own: 16-bit, one colour, not compressed.".into(),
            },
        ],
        membranes: vec![BlotMembrane {
            membrane: 1,
            found_on: vec!["data/blot1_StainFree.tif".into()],
            lanes,
            slant: 0.0,
            turn: 0.0,
            found: 12,
            by_hand: false,
            marker_rows: vec![80.0, 200.0, 320.0, 420.0, 560.0, 660.0, 800.0, 880.0, 1000.0],
            marker_sizes: vec![250.0, 150.0, 100.0, 75.0, 50.0, 37.0, 25.0, 20.0, 15.0],
            confirmed: false,
        }],
        lane_checks: vec![GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "The groups and experiments are guesses from the sample names. Check them, then Confirm.".into(),
        }],
        samples,
        asks: vec![BlotAsk {
            picture: "data/blot1_PSA.tif".into(),
            band: 0,
            lane: 5,
            row: 720.0,
        }],
        bands,
        totals,
        radius: Some(80.0),
        band_checks: vec![GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: "Every band stands at least 3 times above its background.".into(),
        }],
        ..GuidedBlots::default()
    }
}

type Shows = (GuidedBlots, fn(&mut BlotsGuide), GuidedStepId);
static SHOW: std::sync::Mutex<Option<Shows>> = std::sync::Mutex::new(None);
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[component]
fn Shown() -> impl IntoElement {
    let (blots, set, step) = SHOW.lock().unwrap().clone().unwrap();
    let m = &blots.membranes[0];
    let mut g = BlotsGuide {
        blots: Some(blots.clone()),
        proteins: blots
            .pictures
            .iter()
            .map(|p| (p.id.clone(), signal(p.protein.clone().unwrap_or_default())))
            .collect(),
        membrane: 1,
        picture: Some("data/blot1_StainFree.tif".into()),
        lanes: m
            .lanes
            .iter()
            .map(|l| LaneRow {
                left: l.left,
                right: l.right,
                holds: l.holds,
                sample: signal(l.sample.clone()),
            })
            .collect(),
        unit: blots.samples.unit,
        samples: blots
            .samples
            .rows
            .iter()
            .map(|r| SampleRow {
                sample: r.sample.clone(),
                keep: r.keep,
                group: signal(r.factors["group"].clone()),
                experiment: signal(r.factors["experiment"].clone()),
            })
            .collect(),
        asks: blots.asks.clone(),
        width: 1040.0,
        ..BlotsGuide::default()
    };
    set(&mut g);
    let page = Page {
        blots: &blots,
        g: &g,
        wide: true,
        device: "This Mac".into(),
    };
    let d = Do(None);
    let (body, footer) = match step {
        GuidedStepId::Blots => (pages::blots_body(&page, &d), pages::blots_footer(&page, &d)),
        GuidedStepId::Lanes => (blot::lanes_body(&page, &d), blot::lanes_footer(&page, &d)),
        GuidedStepId::Samples => (
            pages::samples_body(&page, &d),
            pages::samples_footer(&page, &d),
        ),
        _ => (blot::bands_body(&page, &d), blot::bands_footer(&page, &d)),
    };
    view().child(body).child(footer)
}

fn texts(
    blots: GuidedBlots,
    set: fn(&mut BlotsGuide),
    step: GuidedStepId,
    wait: &str,
) -> Vec<String> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SHOW.lock().unwrap() = Some((blots, set, step));
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1500.), px(1200.));
    let mut app = nsh_testing::Headless::start(config).unwrap();
    app.wait_for_within(wait, std::time::Duration::from_secs(5))
        .unwrap();
    app.screen().texts().iter().map(|t| t.to_string()).collect()
}

#[test]
fn your_blots_reads_as_drawn() {
    let texts = texts(record(), |_| {}, GuidedStepId::Blots, "id:blots-role-0");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("Your blots"));
    assert!(has(
        "The numbers come from the imager’s own 16-bit pictures"
    ));
    assert!(has(
        "4 pictures of 1 membrane, 16-bit, 12.4 MB, in /Volumes/Lab/Blots/2026-11-20 LNCaP R1881"
    ));
    for heading in [
        "Picture",
        "Shows",
        "It is",
        "Membrane",
        "Pixels",
        "Depth",
        "Brightest pixel",
    ] {
        assert!(has(heading), "{heading}");
    }
    assert!(has("blot1_GAPDH.tif") && has("Loading control, one protein"));
    assert!(has("1,440 × 1,080"));
    assert!(has("65,535 · 212 pixels"));
    assert!(has("41,260"));
    assert!(has("Guess"));
    // The figure's copy, set aside with why.
    assert!(has("Set aside") && has("Fig2_PSA_final.jpg") && has("a JPEG, saved for a figure"));
    assert!(has("Dark on light") && has("As the imager saved them"));
    assert!(has(
        "Total protein and GAPDH are both here. Normalise will suggest total protein"
    ));
    assert!(has("Add the Antibodies…"));
    assert!(has("1 warning: look at it, then continue."));
    assert!(has("Add Pictures…") && has("Continue"));
}

#[test]
fn lanes_reads_as_drawn_with_the_marker_and_the_samples() {
    let texts = texts(record(), |_| {}, GuidedStepId::Lanes, "id:blots-lanes");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has(
        "Sandhill found the lanes on the total-protein picture."
    ));
    assert!(has("12 lanes, found on Total protein"));
    assert!(has("Add a Lane") && has("Find the Lanes Again"));
    for name in [
        "Holds",
        "Sample",
        "Group",
        "Experiment",
        "Marker",
        "Empty",
        "Vehicle",
        "R1881",
    ] {
        assert!(has(name), "{name}");
    }
    assert!(has(
        "Lane 1, from the top: 250, 150, 100, 75, 50, 37, 25, 20 and 15 kDa."
    ));
    assert!(has(
        "Vehicle, R1881 and Enza: 3 lanes each, one from each of 3 experiments."
    ));
    assert!(has("Confirm the Lanes and Samples"));
    assert!(has("Paste the Loading Order…") && has("Straighten…") && has("How Many Lanes?…"));
    assert!(has("Confirm the lanes and samples to continue."));
    // The kDa scale beside the picture.
    assert!(has("250 -") && has("kDa"));
}

#[test]
fn removing_a_lane_is_asked_in_its_row() {
    let texts = texts(
        record(),
        |g| g.removing = Some(2),
        GuidedStepId::Lanes,
        "id:blots-remove-ask",
    );
    let at = |s: &str| texts.iter().position(|t| t == s);
    assert!(at("Remove lane 3?").is_some());
    let (cancel, remove) = (at("Cancel").unwrap(), at("Remove").unwrap());
    assert!(cancel < remove, "Cancel comes before the red verb");
}

#[test]
fn bands_shows_the_numbers_in_thousands_and_the_profile() {
    let texts = texts(
        record(),
        |g| {
            g.picture = Some("data/blot1_PSA.tif".into());
            g.lane = Some(5);
            let mut profile = vec![1000.0; 540];
            for (i, v) in profile.iter_mut().enumerate().skip(350).take(20) {
                *v = 1000.0 + 8000.0 * (1.0 - ((i as f64 - 360.0) / 10.0).powi(2)).max(0.0);
            }
            g.profile = Some((
                "data/blot1_PSA.tif".into(),
                5,
                BlotProfile {
                    profile,
                    background: vec![1000.0; 540],
                    step: 2,
                    radius: 80.0,
                },
            ));
        },
        GuidedStepId::Bands,
        "id:blots-profile",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has(
        "Click the band to measure in one lane; Sandhill finds it in the others."
    ));
    assert!(has("1,486") && has("183") && has("1,345"));
    assert!(has("Total") && has("38,499"));
    assert!(has("Under the lane’s profile"));
    assert!(has("Add a Band") && has("Find the Bands Again"));
    assert!(has("Lane 6 · R1881_2"));
    assert!(has("from the top of the picture to the bottom"));
    assert!(has(
        "PSA 1,486 · background 7% of the band · no pixel at the top value"
    ));
    assert!(has("How a band is measured"));
    assert!(has("Nothing yet. Drag a box’s edges on the profile"));
    assert!(has(
        "Every band stands at least 3 times above its background."
    ));
    assert!(has("The bands are measured. Continue to keep them."));
}

#[test]
fn your_samples_saves_once_one_sample_is_said() {
    let texts = texts(
        record(),
        |g| g.unit = None,
        GuidedStepId::Samples,
        "id:blots-group-0",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("An independent experiment") && has("Lanes"));
    assert!(has("Say what one sample is to continue."));
}

#[test]
fn a_figures_copy_alone_asks_for_the_tick() {
    let mut b = record();
    b.pictures.truncate(1);
    b.pictures[0].display_copy = Some("a JPEG, saved for a figure".into());
    b.aside.clear();
    let texts = texts(b, |_| {}, GuidedStepId::Blots, "id:blots-role-0");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("This is the only picture I have"));
    assert!(has(
        "Say what a picture shows, or tick “This is the only picture I have”."
    ));
}

#[test]
fn later_steps_stay_faint_and_bands_is_where_it_opens() {
    let mut analysis = GuidedAnalysis {
        version: 1,
        kind: GuidedKind::WesternBlot,
        language: GuidedLanguage::R,
        name: "LNCaP R1881 blots".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: None,
        blots: Some(Box::new(record())),
        geo_symbol_package: None,
        steps: GuidedKind::WesternBlot
            .steps()
            .iter()
            .map(|id| GuidedStep::new(*id))
            .collect(),
        report_file: None,
        report_sha256: None,
        design: None,
        figure_colours: None,
    };
    for id in [
        GuidedStepId::Normalise,
        GuidedStepId::CompareGroups,
        GuidedStepId::Report,
    ] {
        assert!(super::later(&analysis, id));
    }
    assert!(!super::later(&analysis, GuidedStepId::Bands));
    assert_eq!(
        crate::quick::guided::open_step(&analysis, None),
        Some(GuidedStepId::Blots)
    );
    for step in &mut analysis.steps {
        step.status = GuidedStatus::Done;
    }
    for step in analysis.steps.iter_mut().skip(4) {
        step.status = GuidedStatus::NotRun;
    }
    assert_eq!(
        crate::quick::guided::open_step(&analysis, None),
        Some(GuidedStepId::Bands)
    );
    assert_eq!(
        crate::quick::guided::open_step(&analysis, Some(GuidedStepId::Report)),
        Some(GuidedStepId::Bands)
    );
    assert_eq!(pages::summary_rail(&record()), "1 membrane, 4 pictures");
    assert_eq!(
        pages::step_line(&record()),
        "4 pictures of 1 membrane, 16-bit"
    );
}
