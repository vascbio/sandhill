//! The Western blot pages without a window: the words and numbers they
//! make, the lane under a click on a leaning gel, and each page drawn from
//! a made-up record as the drawings show it (`blots`, `lanes`, `bands` in
//! `docs/design/ui/western-qpcr/`).

use nsh_core::prelude::*;
use sandhill_proto::*;

use super::pages::{self, Page};
use super::{AntibodyRow, BlotsGuide, LaneRow, SampleRow, answer, answer_pages, blot, run};
use crate::quick::guided::images::view::Do;
use crate::quick::guided::whole_tables;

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
            load_ug: None,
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
            joined_above: false,
            joined_below: false,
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
            whole: false,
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
/// The step's width, when a test asks for one; else the whole window's.
static ROOM: std::sync::Mutex<Option<f32>> = std::sync::Mutex::new(None);
/// With it, the table's words to measure, and Compare groups as it ran.
static WORDS: std::sync::Mutex<whole_tables::Words> = std::sync::Mutex::new(Vec::new());
static COMPARED: std::sync::Mutex<Option<GuidedStep>> = std::sync::Mutex::new(None);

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
                load_ug: l.load_ug,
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
    let room = *ROOM.lock().unwrap();
    let page = Page {
        blots: &blots,
        g: &g,
        wide: room.is_none_or(crate::quick::guided::view::notes_beside),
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
        GuidedStepId::Normalise => {
            let mut step = GuidedStep::new(GuidedStepId::Normalise);
            step.sentence =
                Some("Normalised to total protein. 1 warning says why not GAPDH.".into());
            (
                answer_pages::normalise_body(&page, &d, &step, None),
                answer_pages::normalise_footer(&page, &d, &step, None),
            )
        }
        GuidedStepId::CompareGroups => {
            let step = COMPARED.lock().unwrap().clone();
            let step = step.unwrap_or_else(compared_step);
            (
                answer_pages::compare_body(&page, &d, &step, Vec::new(), None),
                answer_pages::compare_footer(&page, &d, &step),
            )
        }
        _ => (blot::bands_body(&page, &d), blot::bands_footer(&page, &d)),
    };
    let shown = view().child(body).child(footer);
    match room {
        Some(room) => whole_tables::below(shown.w(px(room)), &WORDS.lock().unwrap()),
        None => shown,
    }
}

const HEADINGS: &str = "id:blots-normalised-headings";

/// Normalise's table: its headings, then every row's sample and group, each
/// with its row.
fn table_words(blots: &GuidedBlots) -> whole_tables::Words {
    let n = blots.normalise.as_ref().unwrap();
    let control = n.reference.clone().unwrap_or_default();
    let protein = &n.proteins[0];
    let headings = [
        "Lane".to_string(),
        "Sample".into(),
        "Group".into(),
        protein.clone(),
        "Total protein".into(),
        format!("{protein} ÷ total protein × 1,000"),
        format!("Fold of {control}"),
    ];
    let headings = headings.map(|word| (HEADINGS.to_string(), word));
    let rows = n.rows.iter().enumerate().flat_map(|(i, r)| {
        [&r.sample, &r.group].map(|word| (format!("id:blots-normalised-{i}"), word.clone()))
    });
    headings.into_iter().chain(rows).collect()
}

fn texts(
    blots: GuidedBlots,
    set: fn(&mut BlotsGuide),
    step: GuidedStepId,
    wait: &str,
) -> Vec<String> {
    texts_of(blots, set, step, None, wait)
}

/// [`texts`], with Compare groups as `compared` is.
fn texts_of(
    blots: GuidedBlots,
    set: fn(&mut BlotsGuide),
    step: GuidedStepId,
    compared: Option<GuidedStep>,
    wait: &str,
) -> Vec<String> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *COMPARED.lock().unwrap() = compared;
    *SHOW.lock().unwrap() = Some((blots, set, step));
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1500.), px(1200.));
    let mut app = crate::quick::guided::fading_tables::start(config);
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

/// Phase 5: lanes named from the loading order show their load, the
/// series as its own kind, and Use the Loading Order Again.
#[test]
fn lanes_from_the_loading_order_show_their_loads_and_the_order_again() {
    let mut blots = record();
    let m = &mut blots.membranes[0];
    for (i, lane) in m.lanes.iter_mut().enumerate() {
        lane.load_ug = match i {
            0 => None,
            10 | 11 => Some(if i == 10 { 40.0 } else { 20.0 }),
            _ => Some(20.0),
        };
        if i >= 10 {
            lane.holds = BlotLaneHolds::Series;
        }
    }
    blots.planned = m
        .lanes
        .iter()
        .enumerate()
        .map(|(i, l)| PlannedLane {
            gel: 1,
            lane: i as u32 + 1,
            holds: match l.holds {
                BlotLaneHolds::Marker => PlannedHolds::Marker,
                BlotLaneHolds::Series => PlannedHolds::Series,
                _ => PlannedHolds::Sample,
            },
            sample: l.sample.clone(),
            group: String::new(),
            experiment: None,
            load_ug: l.load_ug,
        })
        .collect();
    let texts = texts(blots, |_| {}, GuidedStepId::Lanes, "id:blots-plan-again");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("Load, µg") && has("40"), "{texts:?}");
    assert!(has("Series"));
    assert!(has("Use the Loading Order Again"));
    assert!(has(
        "From Experiment design, gel 1: puts back any name changed here."
    ));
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

/// "Remove lane 3?" asked, then another membrane shown.
#[component]
fn AnotherMembrane() -> impl IntoElement {
    let wb = crate::workbench::Workbench::new("local".into());
    wb.guide.blots.set(BlotsGuide {
        blots: Some(record()),
        membrane: 1,
        removing: Some(2),
        ..BlotsGuide::default()
    });
    wb.blots_show_membrane(2);
    let asked = wb.guide.blots.with_untracked(|g| (g.membrane, g.removing));
    text(format!("{asked:?}"))
}

/// The question is about the membrane it was asked on: its yes took the
/// same lane of the next one shown.
#[test]
fn another_membrane_shown_takes_the_lanes_question_away() {
    let config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AnotherMembrane>());
    let mut app = nsh_testing::Headless::start(config).unwrap();
    app.settle();
    assert_eq!(app.screen().texts(), ["(2, None)"]);
}

#[test]
fn bands_shows_the_numbers_in_thousands_and_the_profile() {
    let texts = texts(
        record(),
        psa_profile,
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
    // Q1141: the box's choice beside the profile's title, as drawn.
    assert!(has("PSA’s box, in every lane") && has("From dip to dip"));
}

/// PSA's picture shown, with lane 6's profile: one band at row 720.
fn psa_profile(g: &mut BlotsGuide) {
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
}

/// Q1141 (approved as drawn, Q1155): The whole band chosen for PSA shows in
/// its menu and under Fixed by hand, with Undo; the card says what it does.
#[test]
fn the_whole_band_shows_beside_the_profile_and_under_fixed_by_hand() {
    let mut blots = record();
    blots.asks[0].whole = true;
    let texts = texts(blots, psa_profile, GuidedStepId::Bands, "id:blots-profile");
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("PSA’s box, in every lane") && has("The whole band"));
    assert!(has("PSA: the whole band, in every lane."));
    assert!(has("Undo"));
    assert!(!has("Nothing yet. Drag a box’s edges on the profile"));
    assert!(has(
        "or, with The whole band, out to where the band falls back to its background"
    ));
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
fn every_step_opens_and_normalise_follows_bands() {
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
    // Phase 4: every step opens; with Bands done the Guide opens on
    // Normalise, and the Report opens when asked for.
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
        Some(GuidedStepId::Normalise)
    );
    assert_eq!(
        crate::quick::guided::open_step(&analysis, Some(GuidedStepId::Report)),
        Some(GuidedStepId::Report)
    );
    assert_eq!(pages::summary_rail(&record()), "1 membrane, 4 pictures");
    assert_eq!(
        pages::step_line(&record()),
        "4 pictures of 1 membrane, 16-bit"
    );
}

/// The record with Normalise worked out as the drawing `normalise` shows
/// it: total protein, GAPDH out of range in lanes 5 to 7, Vehicle's
/// samples averaging 1.
fn normalised() -> GuidedBlots {
    let mut blots = record();
    let totals = [
        38498.0, 37587.0, 39212.0, 46692.0, 47209.0, 46892.0, 38581.0, 41530.0, 40424.0,
    ];
    let psa = [
        183.0, 1350.0, 498.0, 219.0, 1486.0, 538.0, 164.0, 1345.0, 554.0,
    ];
    let rows: Vec<BlotNormalised> = NAMES
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let group = match n.split_once('_').unwrap().0 {
                "Veh" => "Vehicle",
                g => g,
            };
            let ratio = psa[i] / totals[i];
            BlotNormalised {
                membrane: 1,
                lane: i as u32 + 1,
                sample: (*n).into(),
                group: group.into(),
                protein: "PSA".into(),
                picture: "data/blot1_PSA.tif".into(),
                band: 0,
                volume: psa[i] * 1000.0,
                divided_by: "total protein".into(),
                loading: Some(totals[i] * 1000.0),
                ratio: Some(ratio),
                fold: Some(ratio / (4.6 / 1000.0)),
                saturated: false,
                faint: false,
            }
        })
        .collect();
    blots.normalise = Some(BlotNormalise {
        divide_on: Vec::new(),
        divide: BlotDivide::Total,
        suggested: BlotDivide::Total,
        why: "Suggested: GAPDH ran out of range in 3 lanes.".into(),
        show: BlotShow::FoldOfReference,
        offered: vec![BlotDivide::Total, BlotDivide::Protein("GAPDH".into())],
        reference: Some("Vehicle".into()),
        samples: Vec::new(),
        proteins: vec!["PSA".into(), "AR".into()],
        rows,
        lanes: Vec::new(),
        blocks: Some("experiment".into()),
        several: false,
        linear: Vec::new(),
        checks: vec![
            GuidedCheck {
                outcome: GuidedOutcome::Warning,
                text: "GAPDH holds pixels at the camera's top value in lanes 5 to 7 (open circles): it stops rising where total protein still does, so dividing by it would make those lanes look higher than they are.".into(),
            },
            GuidedCheck {
                outcome: GuidedOutcome::Pass,
                text: "Total protein differs by 23% at most between lanes: that is the unevenness dividing by it takes out.".into(),
            },
        ],
    });
    blots
}

/// Compare groups as the drawing `western-figure` shows it.
fn compared_step() -> GuidedStep {
    let mut step = GuidedStep::new(GuidedStepId::CompareGroups);
    step.status = GuidedStatus::Done;
    step.requests = vec![QuickRequest::Load {
        file: BLOTS_SAMPLES.into(),
        sheet: None,
        name: "blot_samples".into(),
    }];
    step.sentence = Some("PSA is 7.3 times Vehicle with R1881 (95% interval 6.3 to 8.4, p < 0.0001). 3 experiments in each group; each group against Vehicle, on log2 values.".into());
    step.facts = serde_json::json!({
        "levels": ["Vehicle", "R1881", "Enza"],
        "rows": [
            {"target": "PSA", "comparison": "R1881 against Vehicle", "doublings": 2.87, "fold_change": 7.3,
             "fold_low": 6.3, "fold_high": 8.4, "p": 0.00001, "p_adjusted": 0.00004},
            {"target": "PSA", "comparison": "Enza against Vehicle", "doublings": 1.49, "fold_change": 2.8,
             "fold_low": 2.4, "fold_high": 3.2, "p": 0.00002, "p_adjusted": 0.00006}
        ]
    });
    step.checks = vec![GuidedCheck {
        outcome: GuidedOutcome::Pass,
        text: "Each group has 3 experiments; the tests use 3 values a group, not 9 lanes.".into(),
    }];
    step
}

#[test]
fn normalise_reads_as_drawn() {
    let texts = texts(
        normalised(),
        |_| {},
        GuidedStepId::Normalise,
        "id:blots-divide",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("Normalise"));
    assert!(has("Divide each band by its lane’s"));
    for pill in [
        "Total protein",
        "GAPDH",
        "Nothing",
        "Fold of Vehicle",
        "As measured",
    ] {
        assert!(has(pill), "{pill}");
    }
    assert!(has("Suggested: GAPDH ran out of range in 3 lanes."));
    assert!(has(
        "Vehicle’s samples average 1; each keeps its own value."
    ));
    // The table of PSA, the drawing's columns.
    assert!(has("PSA ÷ total protein × 1,000"));
    assert!(has("Fold of Vehicle"));
    assert!(has("38,498"));
    assert!(has("4.8"));
    assert!(has("Table of"));
    assert!(has("Why total protein"));
    assert!(has(
        "Normalised to total protein. 1 warning says why not GAPDH."
    ));
    assert!(has("Change…") && has("Continue"));
}

#[test]
fn compare_groups_reads_as_drawn() {
    let texts = texts(
        normalised(),
        |_| {},
        GuidedStepId::CompareGroups,
        "id:blots-figure",
    );
    let has = |s: &str| texts.iter().any(|t| t.contains(s));
    assert!(has("Compare groups"));
    assert!(has(
        "PSA is 7.3 times Vehicle with R1881 (95% interval 6.3 to 8.4, p < 0.0001)"
    ));
    assert!(has("The blot for a figure"));
    for heading in ["Protein", "Comparison", "Fold", "95% interval"] {
        assert!(has(heading), "{heading}");
    }
    assert!(has("R1881 against Vehicle") && has("6.3 to 8.4") && has("< 0.0001"));
    assert!(has("What the figure never does"));
    assert!(has("1 protein compared across 3 groups."));
}

/// Compare groups as it ran against Enza, with a pair against it and one
/// without it; then Enza's samples, and `also`, are in the group `now`.
fn enza_then(now: &str, also: &str) -> (GuidedBlots, GuidedStep) {
    let mut blots = normalised();
    let then = blots.bench_samples();
    blots.compared = then.clone();
    let normalise = blots.normalise.as_mut().unwrap();
    normalise.reference = Some("Enza".into());
    normalise.samples = then;
    let picked = ImageComparison {
        reference: Some("Enza".into()),
        pairs: vec![
            ["Enza".into(), "R1881".into()],
            ["R1881".into(), "Vehicle".into()],
        ],
        ..ImageComparison::default()
    };
    let mut step = GuidedStep::new(GuidedStepId::CompareGroups);
    step.requests = answer::compare_requests(&analysis_of(&blots, None), picked);
    step.status = GuidedStatus::OutOfDate;
    for row in &mut blots.samples.rows {
        let group = row.factors.get_mut("group").unwrap();
        if group == "Enza" || group == also {
            *group = now.into();
        }
    }
    (blots, step)
}

fn analysis_of(blots: &GuidedBlots, compared: Option<&GuidedStep>) -> GuidedAnalysis {
    let step = |id: &GuidedStepId| {
        let kept = compared.filter(|step| step.id == *id).cloned();
        kept.unwrap_or_else(|| GuidedStep::new(*id))
    };
    GuidedAnalysis {
        version: 1,
        kind: GuidedKind::WesternBlot,
        language: GuidedLanguage::R,
        name: "LNCaP R1881 blots".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: None,
        blots: Some(Box::new(blots.clone())),
        geo_symbol_package: None,
        steps: GuidedKind::WesternBlot.steps().iter().map(step).collect(),
        report_file: None,
        report_sha256: None,
        design: None,
        figure_colours: None,
    }
}

/// Normalise's control group and the pairs picked follow another name of
/// their group, also before Normalise is worked out again; a control that is
/// gone takes its pairs with it (Juanjose, 2026-12-26).
#[test]
fn a_blots_control_and_pairs_follow_another_name_of_their_group() {
    let (blots, step) = enza_then("MDV3100", "");
    let now = answer::comparison(&analysis_of(&blots, Some(&step)));
    assert_eq!(now.reference.as_deref(), Some("MDV3100"));
    assert_eq!(now.pairs, [["MDV3100", "R1881"], ["R1881", "Vehicle"]]);

    // Joined with R1881, Enza is gone: Normalise takes Vehicle.
    let (mut blots, step) = enza_then("R1881", "");
    blots.normalise.as_mut().unwrap().reference = Some("Vehicle".into());
    let now = answer::comparison(&analysis_of(&blots, Some(&step)));
    assert_eq!(now.reference.as_deref(), Some("Vehicle"));
    assert!(now.pairs.is_empty());
}

/// Compare groups, before it runs again, says what its last control is
/// called now, and only another control as another.
#[test]
fn a_blots_page_says_its_controls_new_name() {
    let told = |now: &str, reference: &str, wait: &str| {
        let (mut blots, step) = enza_then(now, "");
        blots.normalise.as_mut().unwrap().reference = Some(reference.into());
        let page = GuidedStepId::CompareGroups;
        let texts = texts_of(blots, |_| {}, page, Some(step), wait);
        texts.join("\n")
    };
    let said = told(
        "MDV3100",
        "MDV3100",
        "text:Enza, the control group, is called MDV3100 now.",
    );
    assert!(
        said.contains("Each group is compared with MDV3100"),
        "{said}"
    );
    assert!(!said.contains("The last comparison was with"), "{said}");
    let other =
        "The last comparison was with Enza. Compare the groups again to see them against Vehicle.";
    let said = told("R1881", "Vehicle", &format!("text:{other}"));
    assert!(!said.contains("is called"), "{said}");
}

#[test]
fn compare_groups_runs_rt_qpcrs_tests_in_a_blots_words() {
    let mut analysis = GuidedAnalysis {
        version: 1,
        kind: GuidedKind::WesternBlot,
        language: GuidedLanguage::R,
        name: "LNCaP R1881 blots".into(),
        inputs: Vec::new(),
        reads: None,
        imaging: None,
        qpcr: None,
        blots: Some(Box::new(normalised())),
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
    // One blot: independent samples; several: each blot a block.
    let c = answer::comparison(&analysis);
    assert_eq!(c.test, ImageGroupTest::Automatic);
    assert_eq!(c.reference.as_deref(), Some("Vehicle"));
    let requests = answer::compare_requests(&analysis, c);
    let QuickRequest::QpcrCompare { table, settings } = &requests[1] else {
        panic!("{requests:?}")
    };
    assert_eq!(table, answer::SAMPLES);
    assert!(settings.blots);
    assert_eq!(settings.group_levels, ["Vehicle", "R1881", "Enza"]);
    let QuickRequest::Plot { plot, settings, .. } = &requests[2] else {
        panic!("{requests:?}")
    };
    assert_eq!(*plot, QuickPlot::QpcrByGroup);
    let qpcr = settings.qpcr.as_deref().unwrap();
    assert_eq!(qpcr.measure.as_deref(), Some("Band ÷ total protein"));
    assert_eq!(qpcr.tests.as_deref(), Some(answer::COMPARE));
    assert!(!qpcr.fixed);
    analysis
        .blots
        .as_mut()
        .unwrap()
        .normalise
        .as_mut()
        .unwrap()
        .several = true;
    assert_eq!(answer::comparison(&analysis).test, ImageGroupTest::Blocked);
    let fixed = answer::compare_requests(
        &analysis,
        ImageComparison {
            test: ImageGroupTest::Fixed,
            ..ImageComparison::default()
        },
    );
    let QuickRequest::Plot { settings, .. } = &fixed[2] else {
        panic!()
    };
    assert!(settings.qpcr.as_deref().unwrap().fixed);
    // Normalise draws nothing without a loading control (phase 5's real
    // run: a series alone), and its housekeeping figure only with both.
    assert!(answer::normalise_requests(&analysis).is_empty());
    analysis
        .blots
        .as_mut()
        .unwrap()
        .normalise
        .as_mut()
        .unwrap()
        .lanes = vec![BlotLaneLoading {
        total: Some(40.0),
        ..BlotLaneLoading::default()
    }];
    assert_eq!(answer::normalise_requests(&analysis).len(), 2);
    // A dilution series adds its linear range, drawn whatever came before.
    analysis
        .blots
        .as_mut()
        .unwrap()
        .normalise
        .as_mut()
        .unwrap()
        .linear = vec![BlotLinear::default()];
    let requests = answer::normalise_requests(&analysis);
    assert!(matches!(
        requests.last(),
        Some(QuickRequest::Plot {
            plot: QuickPlot::BlotLinear,
            ..
        })
    ));
    analysis
        .blots
        .as_mut()
        .unwrap()
        .normalise
        .as_mut()
        .unwrap()
        .linear = Vec::new();
    analysis
        .blots
        .as_mut()
        .unwrap()
        .normalise
        .as_mut()
        .unwrap()
        .lanes = vec![BlotLaneLoading {
        total: Some(40.0),
        housekeeping: Some(4.0),
        ..BlotLaneLoading::default()
    }];
    let requests = answer::normalise_requests(&analysis);
    assert_eq!(requests.len(), 3);
    assert!(matches!(
        requests[2],
        QuickRequest::Plot {
            plot: QuickPlot::BlotHousekeeping,
            ..
        }
    ));
}

#[test]
fn a_ratio_is_shown_in_tens_to_hundreds_and_the_figure_read_again_when_cut_again() {
    assert_eq!(answer_pages::scale_for(&[0.0048, 0.0359, 0.0127]), 1000);
    assert_eq!(answer_pages::scale_for(&[3.0, 12.0]), 1);
    assert_eq!(answer_pages::ratio(4.75), "4.8");
    assert_eq!(answer_pages::ratio(0.523), "0.52");
    let mut figure = BlotFigure {
        png: "results/figures/blot/blot-figure.png".into(),
        strips: vec![BlotStrip {
            protein: "PSA".into(),
            low: 1.0,
            high: 2.0,
            ..BlotStrip::default()
        }],
        ..BlotFigure::default()
    };
    let first = super::figure_key(&figure);
    assert!(first.starts_with("results/figures/blot/blot-figure.png?"));
    figure.splits = vec![2];
    assert_ne!(super::figure_key(&figure), first);
}

/// Phase 5's real run: Starost's 13 lanes sit in the middle of a
/// 2750-pixel ChemiDoc scan, drawn at full size for their names, and the
/// view opened on the empty left edge. It now starts at the first lane.
#[test]
fn a_wide_blot_starts_at_its_first_lane() {
    let lanes: Vec<(f64, f64)> = (0..13)
        .map(|i| (811.0 + 70.0 * f64::from(i), 881.0 + 70.0 * f64::from(i)))
        .collect();
    let x = blot::start_at(&lanes, 0.0, 2200.0, 1.0, 2750.0, 855.0).unwrap();
    assert!(x > 811.0 && x < 96.0 + 811.0, "{x}");
    // A picture that fits needs no start; lanes from its left edge start there.
    assert_eq!(
        blot::start_at(&lanes, 0.0, 2200.0, 0.25, 687.5, 855.0),
        None
    );
    assert_eq!(
        blot::start_at(&[(10.0, 80.0)], 0.0, 2200.0, 1.0, 2750.0, 855.0),
        Some(0.0)
    );
}

/// Phase 5's real run: a dilution series alone was told to look at a
/// left figure that wasn't drawn.
#[test]
fn normalise_says_what_to_look_at_in_the_figures_drawn() {
    let mut n = BlotNormalise {
        linear: vec![BlotLinear::default()],
        ..BlotNormalise::default()
    };
    let alone = answer_pages::normalise_look(&n);
    assert!(
        alone.starts_with("in the figure against the amount loaded"),
        "{alone}"
    );
    assert!(!alone.contains("left figure"));
    n.lanes = vec![BlotLaneLoading {
        total: Some(40.0),
        ..BlotLaneLoading::default()
    }];
    let both = answer_pages::normalise_look(&n);
    assert!(
        both.starts_with(answer_pages::NORMALISE_LOOK) && both.ends_with("should fall among them."),
        "{both}"
    );
    n.linear.clear();
    assert_eq!(
        answer_pages::normalise_look(&n),
        answer_pages::NORMALISE_LOOK
    );
}

/// Use the Loading Order Again leaves the plan's marker out only when no
/// placed lane holds one (phase 5's real run, and its review).
#[test]
fn the_plans_marker_is_left_out_only_when_no_lane_holds_one() {
    let lane = |holds| PlannedLane {
        gel: 1,
        lane: 0,
        holds,
        sample: String::new(),
        group: String::new(),
        experiment: None,
        load_ug: None,
    };
    let planned = vec![
        lane(PlannedHolds::Marker),
        lane(PlannedHolds::Sample),
        lane(PlannedHolds::Sample),
    ];
    let placed = |holds: &[BlotLaneHolds]| -> Vec<BlotLane> {
        holds
            .iter()
            .map(|&holds| BlotLane {
                holds,
                ..BlotLane::default()
            })
            .collect()
    };
    let samples = placed(&[BlotLaneHolds::Sample, BlotLaneHolds::Sample]);
    assert_eq!(run::planned_for(planned.clone(), &samples).len(), 2);
    let marker_seen = placed(&[BlotLaneHolds::Marker, BlotLaneHolds::Sample]);
    assert_eq!(run::planned_for(planned.clone(), &marker_seen).len(), 3);
    let all = placed(&[
        BlotLaneHolds::Marker,
        BlotLaneHolds::Sample,
        BlotLaneHolds::Sample,
    ]);
    assert_eq!(run::planned_for(planned, &all).len(), 3);
}

/// Phase 5's real run: under a low-resolution scan's narrow lanes every
/// Holds menu showed "…". The word shows, alone when its arrow doesn't
/// fit, and a short form only when the word itself doesn't; the words are
/// measured (a guess cut "Empty" short), here as the Mac's 12-point text
/// measured them in the test window.
#[test]
fn a_holds_menu_shows_its_word_under_a_narrow_lane() {
    let measured = |word: &str| -> f32 {
        match word {
            "Sample" => 40.9,
            "Marker" => 38.7,
            "Series" => 33.5,
            "Empty" => 35.7,
            "Not used" => 46.0,
            short => short.chars().count() as f32 * 7.0,
        }
    };
    let word = |holds, width| blot::holds_word(holds, width, 10.0, measured);
    assert_eq!(word(BlotLaneHolds::Series, 120.0), ("Series", false));
    // Pillai-Kastoori's lanes, 40 points: 35 for the word, as drawn there
    // ("Empty" came out "Emp…").
    assert_eq!(word(BlotLaneHolds::Series, 40.0), ("Series", true));
    assert_eq!(word(BlotLaneHolds::Empty, 40.0), ("Emp.", true));
    assert_eq!(word(BlotLaneHolds::Marker, 40.0), ("Mark.", true));
    assert_eq!(word(BlotLaneHolds::Sample, 40.0), ("Samp.", true));
    assert_eq!(word(BlotLaneHolds::NotUsed, 40.0), ("Off", true));
    // A little wider: the words.
    assert_eq!(word(BlotLaneHolds::Empty, 44.0), ("Empty", true));
    assert_eq!(word(BlotLaneHolds::Marker, 46.0), ("Marker", true));
}

// ---- The blot figure's Options… dialog (Q1378) ------------------------------

static DIALOG: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A tiny picture for the blot for a figure.
const PICTURE: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn figure() -> BlotFigure {
    BlotFigure {
        proteins_on: Vec::new(),
        options: BlotFigureOptions::default(),
        membrane: 1,
        png: "results/figures/blot/blot-figure.png".into(),
        pdf: "results/figures/blot/blot-figure.pdf".into(),
        tiff: "results/figures/blot/blot-figure.tif".into(),
        strips: vec![BlotStrip {
            protein: "PSA".into(),
            picture: "data/blot1_PSA.tif".into(),
            top: 100.0,
            bottom: 140.0,
            low: 0.0,
            high: 1.0,
        }],
        splits: Vec::new(),
        uncropped: "results/figures/blot/uncropped-blots.pdf".into(),
        originals: "results/figures/blot/originals.txt".into(),
    }
}

/// A Western blot analysis open at Compare groups, its blot for a figure
/// cut, in a window short enough that the page scrolls.
#[component]
fn AtCompareGroups() -> impl IntoElement {
    use crate::quick::guided::view::guided;
    let mut blots = normalised();
    blots.figure = Some(figure());
    let kind = GuidedKind::WesternBlot;
    let steps = kind
        .steps_in(GuidedLanguage::R)
        .iter()
        .map(|id| match id {
            GuidedStepId::CompareGroups => compared_step(),
            GuidedStepId::Report => GuidedStep::new(*id),
            _ => GuidedStep {
                status: GuidedStatus::Done,
                ..GuidedStep::new(*id)
            },
        })
        .collect();
    let analysis = GuidedAnalysis {
        figure_colours: None,
        reads: None,
        language: GuidedLanguage::R,
        version: 1,
        kind,
        name: "LNCaP, R1881 and enzalutamide".into(),
        inputs: Vec::new(),
        imaging: None,
        qpcr: None,
        blots: Some(Box::new(blots.clone())),
        geo_symbol_package: None,
        steps,
        report_file: None,
        report_sha256: None,
        design: None,
    };
    let wb = crate::workbench::Workbench::new("local".into());
    wb.layout.window.set((1400.0, 600.0));
    wb.layout.filled.set(Some(crate::layout::Panel::Editor));
    let key = super::figure_key(blots.figure.as_ref().unwrap());
    wb.guide.blots.set(BlotsGuide {
        blots: Some(blots),
        width: 1040.0,
        shown: [(key, Some(PICTURE.to_string()))].into(),
        ..BlotsGuide::default()
    });
    wb.quick.set(Some(crate::quick::Quick {
        analysis: Some(analysis),
        step_open: Some(GuidedStepId::CompareGroups),
        inputs: Some(crate::quick::Inputs::new()),
        ..crate::quick::Quick::default()
    }));
    view()
        .size_full()
        .child(guided(&wb))
        .child(answer_pages::dialog(&wb))
}

fn top(app: &nsh_testing::Headless, selector: &str) -> f32 {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is laid out"))
        .bounds
        .origin
        .y
        .0
}

#[test]
fn the_blot_figures_options_is_a_dialog_that_draws_nothing_until_preview() {
    let _turn = DIALOG.lock().unwrap_or_else(|e| e.into_inner());
    let wait = std::time::Duration::from_secs(5);
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<AtCompareGroups>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1400.), px(600.));
    let mut app = crate::quick::guided::fading_tables::start(config);
    let open = "id:blots-figure-options";
    app.wait_for_within(open, wait).unwrap();
    app.scroll("id:guide-page", px(260.0))
        .unwrap_or_else(|e| panic!("the page scrolls: {e}"));
    let before = top(&app, open);

    // The dialog over the page, the figure as kept on its left.
    app.press(open).unwrap();
    app.wait_for_within("id:blots-options-dialog", wait)
        .unwrap();
    assert!(app.screen().shows("The blot for a figure"));
    assert!(app.screen().matches("id:blots-figure-picture").unwrap());
    // A lane left out draws nothing: the head says what Preview does.
    app.press("label:3 R1881_1").unwrap();
    app.wait_for_within(
        &format!("text:{}", crate::quick::view::options_dialog::CHANGED),
        wait,
    )
    .unwrap();
    assert!(!app.screen().shows("Drawing…"));
    assert!((top(&app, open) - before).abs() < 1.0, "the page stays");
    // Cancel: nothing kept, the page where it was.
    app.press("id:blots-figure-cancel").unwrap();
    app.wait_for_gone("id:blots-options-dialog", wait).unwrap();
    assert!(
        (top(&app, open) - before).abs() < 1.0,
        "Cancel keeps the page"
    );
    // Escape is Cancel too.
    app.press(open).unwrap();
    app.wait_for_within("id:blots-options-dialog", wait)
        .unwrap();
    app.press_keys(&["escape"]).unwrap();
    app.wait_for_gone("id:blots-options-dialog", wait).unwrap();
}

/// The step drawn, then the table around `inside` copied whole.
fn copied_table(blots: GuidedBlots, step: GuidedStepId, inside: &str) -> Vec<String> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SHOW.lock().unwrap() = Some((blots, |_| {}, step));
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1500.), px(1200.));
    let mut app = crate::quick::guided::fading_tables::start(config);
    app.wait_for_within(inside, std::time::Duration::from_secs(5))
        .unwrap();
    crate::quick::guided::copying::whole_table(&mut app, inside)
}

/// Juanjose, 2026-12-16: a step's table copies with its column names (a
/// lane's row under the picture with its own name first) and a cell under
/// each, also where a cell shows a menu, a field or a tick.
#[test]
fn the_tables_copy_a_cell_under_each_column_name() {
    let pictures = copied_table(record(), GuidedStepId::Blots, "text:Brightest pixel");
    assert_eq!(
        pictures[..2],
        [
            "Picture | Shows | It is | Membrane | Pixels | Depth | Brightest pixel",
            "blot1_PSA.tif | PSA | Protein of interest | 1 | 1,440 × 1,080 | 16-bit | 41,260",
        ]
    );
    let lanes = copied_table(record(), GuidedStepId::Lanes, "text:Experiment");
    assert_eq!(
        lanes[..2],
        [
            "Holds | Marker | Sample | Sample | Sample | Sample | Sample | Sample | Sample | Sample | Sample | Empty | Empty",
            "Sample |  | Veh_1 | R1881_1 | Enza_1 | Veh_2 | R1881_2 | Enza_2 | Veh_3 | R1881_3 | Enza_3 |  | ",
        ]
    );
    let samples = copied_table(record(), GuidedStepId::Samples, "id:blots-group-0");
    assert_eq!(
        samples[..2],
        [
            "Keep | Sample | Lanes | Group | Experiment",
            "Yes | Veh_1 | 1 | Vehicle | 1",
        ]
    );
    let bands = copied_table(
        record(),
        GuidedStepId::Bands,
        "id:blots-bands >> text:Sample",
    );
    assert_eq!(
        bands[1],
        "PSA |  | 183 | 1,350 | 498 | 219 | 1,486 | 538 | 164 | 1,345 | 554 |  | "
    );
    let normalised_rows = copied_table(
        normalised(),
        GuidedStepId::Normalise,
        "id:blots-normalised-0",
    );
    assert_eq!(
        normalised_rows[..2],
        [
            "Lane | Sample | Group | PSA | Total protein | PSA ÷ total protein × 1,000 | Fold of Vehicle",
            "2 | Veh_1 | Vehicle | 183 | 38,498 | 4.8 | 1.03",
        ]
    );
    let folds = copied_table(normalised(), GuidedStepId::CompareGroups, "id:blots-fold-0");
    assert_eq!(
        folds[..2],
        [
            "Protein | Comparison | Fold | 95% interval | p",
            "PSA | R1881 against Vehicle | 7.3 | 6.3 to 8.4 | < 0.0001",
        ]
    );
}

/// A step of a blots page `room` wide, with `words` to measure, read with
/// `look`.
fn look_in(
    room: f32,
    blots: GuidedBlots,
    step: GuidedStep,
    words: whole_tables::Words,
    look: impl FnOnce(&mut nsh_testing::Headless),
) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    *SHOW.lock().unwrap() = Some((blots, |_| {}, step.id));
    *ROOM.lock().unwrap() = Some(room);
    *WORDS.lock().unwrap() = words;
    *COMPARED.lock().unwrap() = (step.id == GuidedStepId::CompareGroups).then_some(step);
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1650.), px(2000.));
    let mut app = crate::quick::guided::fading_tables::start(config);
    let ready = app.wait_for_within("id:guide-step-middle", std::time::Duration::from_secs(5));
    *ROOM.lock().unwrap() = None;
    *COMPARED.lock().unwrap() = None;
    ready.unwrap();
    look(&mut app);
}

/// Normalise with the long names a lab gives, the longest of them the
/// control.
fn long_names() -> GuidedBlots {
    let mut record = serde_json::to_string(&normalised()).unwrap();
    let mut rename = |from: &str, to: &str| {
        record = record.replace(&format!("\"{from}\""), &format!("\"{to}\""));
    };
    rename("Vehicle", "Vehicle (0.1% ethanol)");
    rename("R1881", "R1881 1 nM");
    rename("Enza", "R1881 1 nM + enzalutamide 10 µM");
    rename("PSA", "phospho-AR (Ser81)");
    for name in NAMES {
        rename(name, &format!("LNCaP_{name}_2026-11-20"));
    }
    let mut blots: GuidedBlots = serde_json::from_str(&record).unwrap();
    let n = blots.normalise.as_mut().unwrap();
    n.reference = Some("R1881 1 nM + enzalutamide 10 µM".into());
    blots
}

/// Every column of Normalise's table can be scrolled to, and every heading,
/// sample and group is whole on one line (Juanjose, 2026-12-23): the last
/// column was cut off, and long names ended in "…".
#[test]
fn normalises_table_shows_every_column_and_every_name_whole() {
    for blots in [normalised(), long_names()] {
        let words = table_words(&blots);
        let room = crate::quick::guided::view::step_beside_ai(1650.0);
        let step = GuidedStep::new(GuidedStepId::Normalise);
        look_in(room, blots, step, words.clone(), |app| {
            whole_tables::check(app, &words);
        });
    }
}

/// So it is in Compare groups' table, whose long comparisons ended in "…".
#[test]
fn compare_groups_table_shows_every_column_and_every_name_whole() {
    let mut long = compared_step();
    long.facts["rows"][0]["target"] = "phospho-AR (Ser81), 110 kDa".into();
    long.facts["rows"][0]["comparison"] =
        "R1881 1 nM + enzalutamide 10 µM against Vehicle (0.1% ethanol)".into();
    long.facts["rows"][1]["comparison"] = "R1881 1 nM against Vehicle (0.1% ethanol)".into();
    let headings = "Protein | Comparison | Fold | 95% interval | p";
    // Names a little longer than their column: the others make room, and the
    // p-values are on screen without scrolling.
    let mut fits = compared_step();
    fits.facts["rows"][0]["target"] = "PTEN".into();
    fits.facts["rows"][0]["comparison"] = "siPTEN + siPTENP1 against siLuc".into();
    let lines = [
        headings,
        "PTEN | siPTEN + siPTENP1 against siLuc | 7.3 | 6.3 to 8.4 | < 0.0001",
    ];
    let words = whole_tables::of_comparisons("blots-fold", &lines);
    let room = crate::quick::guided::view::step_beside_ai(1650.0);
    look_in(room, normalised(), fits, words.clone(), |app| {
        assert!(!whole_tables::check(app, &words), "the table scrolls");
    });
    for (step, lines) in [
        (
            compared_step(),
            [
                headings,
                "PSA | R1881 against Vehicle | 7.3 | 6.3 to 8.4 | < 0.0001",
                "PSA | Enza against Vehicle | 2.8 | 2.4 to 3.2 | < 0.0001",
            ],
        ),
        (
            long,
            [
                headings,
                "phospho-AR (Ser81), 110 kDa | R1881 1 nM + enzalutamide 10 µM against Vehicle (0.1% ethanol) | 7.3 | 6.3 to 8.4 | < 0.0001",
                "PSA | R1881 1 nM against Vehicle (0.1% ethanol) | 2.8 | 2.4 to 3.2 | < 0.0001",
            ],
        ),
    ] {
        let words = whole_tables::of_comparisons("blots-fold", &lines);
        for room in [crate::quick::guided::view::step_beside_ai(1650.0), 760.0] {
            look_in(room, normalised(), step.clone(), words.clone(), |app| {
                whole_tables::check(app, &words);
            });
        }
    }
}

/// The lines beside Save the Blot Figure… and Show the Uncropped Blots wrap
/// inside their column (Juanjose, 2026-12-23), as Explore This Table's.
#[test]
fn the_lines_beside_the_blot_figures_buttons_stay_in_their_column() {
    let mut blots = normalised();
    blots.figure = Some(figure());
    for room in [crate::quick::guided::view::step_beside_ai(1650.0), 760.0] {
        look_in(room, blots.clone(), compared_step(), Vec::new(), |app| {
            let place = |selector: &str| {
                let bounds = app.screen().layout(selector).unwrap().unwrap().bounds;
                (bounds.origin.x.0, bounds.origin.x.0 + bounds.size.width.0)
            };
            let (_, column) = place("id:guide-step-middle");
            for (button, line) in [
                ("id:blots-save-figure", answer_pages::FIGURE_SAVE),
                ("id:blots-uncropped", answer_pages::UNCROPPED),
            ] {
                let (_, button) = place(button);
                let (left, right) = place(&format!("text:{line}"));
                assert!(
                    left >= button && right <= column + 0.5,
                    "{line}: {right} past {column}"
                );
            }
        });
    }
}

/// At the window's first size the samples' and the antibodies' tables are
/// wider than their page, and scroll to their last column (Juanjose,
/// 2026-12-23): the experiment and the dilution were past the edge.
#[test]
fn the_samples_and_the_antibodies_scroll_to_their_last_column() {
    let antibodies: fn(&mut BlotsGuide) = |g| {
        g.antibodies = Some(vec![AntibodyRow {
            protein: "PSA".into(),
            maker: signal(String::new()),
            catalogue: signal(String::new()),
            lot: signal(String::new()),
            rrid: signal(String::new()),
            dilution: signal(String::new()),
        }]);
    };
    let nothing: fn(&mut BlotsGuide) = |_| {};
    for (set, step, table) in [
        (nothing, GuidedStepId::Samples, "id:blots-samples"),
        (antibodies, GuidedStepId::Blots, "id:blots-antibodies-table"),
    ] {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        *SHOW.lock().unwrap() = Some((record(), set, step));
        *ROOM.lock().unwrap() = Some(crate::quick::guided::view::step_beside_ai(
            crate::quick::guided::view::NOTES_BESIDE_AI,
        ));
        let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1470.), px(2000.));
        let mut app = crate::quick::guided::fading_tables::start(config);
        let ready = app.wait_for_within(table, std::time::Duration::from_secs(5));
        *ROOM.lock().unwrap() = None;
        ready.unwrap();
        crate::quick::guided::fading_tables::goes_on(&mut app, table);
    }
}

/// Every step's table, whole at every Interface size with long names
/// (Juanjose, 2026-12-26).
#[test]
fn every_steps_table_cuts_nothing_at_any_size() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut long = long_names();
    for picture in &mut long.pictures {
        picture.file = "data/2026-11-20_LNCaP_R1881_blot1_60s.tif".into();
        (picture.width, picture.height) = (12_288, 10_240);
    }
    let table: fn(&mut BlotsGuide) = |g| {
        g.antibodies = Some(vec![AntibodyRow {
            protein: "phospho-AR (Ser81)".into(),
            maker: signal("Cell Signaling Technology".into()),
            catalogue: signal("07-1375-EMD-100UL".into()),
            lot: signal("GR3275890-12".into()),
            rrid: signal("AB_10695057".into()),
            dilution: signal("1:1000 in 5% BSA".into()),
        }]);
    };
    for (step, tables) in [
        (
            GuidedStepId::Blots,
            vec!["id:blots-pictures", "id:blots-antibodies-table"],
        ),
        (GuidedStepId::Samples, vec!["id:blots-samples"]),
        (GuidedStepId::Normalise, vec!["id:blots-normalised"]),
    ] {
        whole_tables::nothing_cut(&tables, || {
            *SHOW.lock().unwrap() = Some((long.clone(), table, step));
            let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
            config.environment.os = nsh_core::platform::Os::MacOs;
            config.viewport = nsh_core::geometry::size(px(1200.), px(2000.));
            config
        });
    }
}
