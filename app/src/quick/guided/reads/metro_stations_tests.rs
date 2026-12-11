//! A metro map's stations on screen (`docs/design/metro-map-plan.md`,
//! phase 2): a press opens the station's popup with a row for each sample,
//! Log opens that step's log, the popup outlasts the map drawn again with a
//! new state, Escape closes it; Open the Map on the legend line and on the
//! narrow window's line.

use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    PipelineMap, PipelineStationDetail, PipelineStationRow, PipelineStationRowState as Row,
    PipelineStationState as State,
};

use super::super::tests::map;
use super::super::{MapRun, section};
use super::*;

const LIMIT: Duration = Duration::from_secs(10);

static LOGGED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Open the Map pressed on the legend line, and on the narrow window's
/// line: one counter each, as the two tests run at once.
static OPENED: AtomicU32 = AtomicU32::new(0);
static OPENED_NARROW: AtomicU32 = AtomicU32::new(0);

fn star_map() -> PipelineMap {
    map(&[
        ("fastq_in", State::Done, 8, 8),
        ("fastqc_raw", State::Done, 8, 8),
        ("trimgalore", State::Done, 8, 8),
        ("infer_strandedness", State::Done, 8, 8),
        ("star", State::Running, 5, 8),
    ])
}

fn row(sample: &str, state: Row, seconds: Option<u64>, log: Option<&str>) -> PipelineStationRow {
    PipelineStationRow {
        sample: sample.into(),
        state,
        seconds,
        log: log.map(str::to_owned),
    }
}

/// STAR's samples, as the background program sends them.
fn star_rows() -> PipelineStationDetail {
    PipelineStationDetail {
        id: "star".into(),
        rows: vec![
            row(
                "Control_1",
                Row::Done,
                Some(848),
                Some("/work/a1/.command.log"),
            ),
            row(
                "Control_2",
                Row::Done,
                Some(801),
                Some("/work/b2/.command.log"),
            ),
            row(
                "Control_3",
                Row::Done,
                Some(940),
                Some("/work/c3/.command.log"),
            ),
            row(
                "Control_4",
                Row::Done,
                Some(775),
                Some("/work/d4/.command.log"),
            ),
            row(
                "TGFb_1",
                Row::Done,
                Some(872),
                Some("/work/e5/.command.log"),
            ),
            row(
                "TGFb_2",
                Row::Running,
                Some(552),
                Some("/work/f6/.command.log"),
            ),
            row(
                "TGFb_3",
                Row::TryingAgain,
                Some(243),
                Some("/work/g7/.command.log"),
            ),
            row("TGFb_4", Row::Waiting, None, None),
        ],
        logs_gone: false,
    }
}

#[component]
fn PageMap() -> impl IntoElement {
    let ui = MapUi::new();
    let run = signal(MapRun::pipeline(&star_map(), true).expect("the map is drawn"));
    let acts = MapActs {
        ui,
        open: Some(Rc::new(|| {
            OPENED.fetch_add(1, Ordering::SeqCst);
        })),
        ask: Rc::new(move |id: String| {
            if id == "star" {
                ui.detail.set(Some(Ok(star_rows())));
            }
        }),
        log: Rc::new(move |path: String| {
            LOGGED.lock().unwrap().push(path);
            // The run moves on while the popup is open: the page's map is
            // drawn again with the new state.
            run.update(|r| {
                if let Some(star) = r.stations.iter_mut().find(|s| s.id == "star") {
                    star.done = 6;
                }
            });
        }),
    };
    let run_of: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || Some(run.get()));
    let page = acts.clone();
    view()
        .w(px(1100.0))
        .p(px(10.0))
        .test_id("page")
        .child(dynamic(move || {
            Some(section(run.get(), Some(page.clone())))
        }))
        .child(popup(run_of, acts, Where::Page))
}

#[component]
fn NarrowMap() -> impl IntoElement {
    let acts = MapActs {
        ui: MapUi::new(),
        open: Some(Rc::new(|| {
            OPENED_NARROW.fetch_add(1, Ordering::SeqCst);
        })),
        ask: Rc::new(|_| {}),
        log: Rc::new(|_| {}),
    };
    let run = MapRun::pipeline(&star_map(), false).expect("the map is drawn");
    view()
        .w(px(500.0))
        .test_id("narrow")
        .child(section(run, Some(acts)))
}

fn headless<C: Component>(width: f32, height: f32) -> Headless
where
    C::Props: Default,
{
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<C>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(width), px(height));
    Headless::start(config).unwrap()
}

fn has(app: &Headless, query: &str) -> bool {
    app.screen().matches(query).unwrap()
}

#[test]
fn a_station_pressed_opens_its_popup_with_each_samples_row_and_log() {
    let mut app = headless::<PageMap>(1120.0, 1000.0);
    app.wait_for_within("id:page >> id:station-star", LIMIT)
        .unwrap();
    // The pointer resting on it gives its name and count.
    app.hover("id:station-star").unwrap();
    app.wait_for_within("text:STAR · 5 of 8 done · 1 running", LIMIT)
        .unwrap();
    app.press("id:station-star").unwrap();
    app.wait_for_within("id:station-popup", LIMIT).unwrap();
    // At the station: just under it, starting where it starts.
    let at = |s: &nsh_testing::Screen, q: &str| s.layout(q).ok().flatten().map(|l| l.bounds);
    app.wait_until("the popup under STAR", LIMIT, |s| {
        let (Some(star), Some(card)) = (at(s, "id:station-star"), at(s, "id:station-popup")) else {
            return false;
        };
        let below = star.origin.y.0 + star.size.height.0;
        (card.origin.x.0 - star.origin.x.0).abs() < 2.0
            && card.origin.y.0 >= below
            && card.origin.y.0 <= below + 12.0
    })
    .unwrap();
    // Its name, what it does and its count.
    assert!(has(&app, "id:station-popup >> text:STAR"));
    assert!(has(
        &app,
        "id:station-popup >> text:Aligns each sample's reads to the genome. 5 of 8 samples done, 1 running."
    ));
    // A row for each sample: its state and time, and Log while it has one.
    for (ix, sample, state, time) in [
        (0, "Control_1", "Done", "14m 08s"),
        (1, "Control_2", "Done", "13m 21s"),
        (5, "TGFb_2", "Running", "9m 12s"),
        (6, "TGFb_3", "Trying again with more memory", "4m 03s"),
        (7, "TGFb_4", "Waiting", ""),
    ] {
        let at = format!("id:station-row-{ix}");
        assert!(has(&app, &format!("{at} >> text:{sample}")), "{sample}");
        assert!(
            has(&app, &format!("{at} >> text:{state}")),
            "{sample}: {state}"
        );
        if !time.is_empty() {
            assert!(
                has(&app, &format!("{at} >> text:{time}")),
                "{sample}: {time}"
            );
        }
    }
    assert!(has(&app, "id:station-log-0"));
    assert!(
        !has(&app, "id:station-log-7"),
        "a waiting sample has no Log"
    );
    // Log opens that step's own log.
    app.press("id:station-log-0").unwrap();
    app.wait_until("the log asked for", LIMIT, |_| {
        LOGGED.lock().unwrap().as_slice() == ["/work/a1/.command.log"]
    })
    .unwrap();
    // The map drawn again with the new state keeps the popup and its rows.
    app.wait_for_within(
        "id:station-popup >> text:Aligns each sample's reads to the genome. 6 of 8 samples done, 1 running.",
        LIMIT,
    )
    .unwrap();
    assert!(has(&app, "id:station-row-0 >> text:Control_1"));
    // Escape closes it.
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:station-popup", LIMIT).unwrap();
    // A step these settings skip says so, with no rows.
    app.press("id:station-bbsplit").unwrap();
    app.wait_for_within(
        "id:station-popup >> text:Not in this run: its settings skip this step.",
        LIMIT,
    )
    .unwrap();
    assert!(!has(&app, "id:station-row-0"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:station-popup", LIMIT).unwrap();
    // Open the Map on the legend line.
    let before = OPENED.load(Ordering::SeqCst);
    app.press("id:metro-legend >> id:open-the-map").unwrap();
    app.wait_until("the tab asked for", LIMIT, |_| {
        OPENED.load(Ordering::SeqCst) == before + 1
    })
    .unwrap();
}

#[test]
fn the_narrow_windows_line_has_open_the_map() {
    let mut app = headless::<NarrowMap>(520.0, 400.0);
    app.wait_for_within("id:pipeline-map-narrow >> id:open-the-map", LIMIT)
        .unwrap();
    assert!(has(
        &app,
        "id:pipeline-map-narrow >> text:The map needs a wider window to be read here."
    ));
    let before = OPENED_NARROW.load(Ordering::SeqCst);
    app.press("id:pipeline-map-narrow >> id:open-the-map")
        .unwrap();
    app.wait_until("the tab asked for", LIMIT, |_| {
        OPENED_NARROW.load(Ordering::SeqCst) == before + 1
    })
    .unwrap();
}

#[test]
fn the_hover_box_says_a_stations_name_and_count() {
    let run = MapRun::pipeline(&star_map(), true).expect("the map is drawn");
    assert_eq!(hover_words(&run, "star"), "STAR · 5 of 8 done · 1 running");
    assert_eq!(
        hover_words(&run, "trimgalore"),
        "Trim Galore! · 8 of 8 done"
    );
    assert_eq!(hover_words(&run, "salmon_quant"), "Salmon · waiting");
    assert_eq!(hover_words(&run, "bbsplit"), "BBSplit · not in this run");
    assert_eq!(
        hover_words(&run, "hisat2_align"),
        "HISAT2 · not in this run"
    );
    let failed = MapRun::pipeline(&map(&[("star", State::Failed, 3, 8)]), false).unwrap();
    assert_eq!(hover_words(&failed, "star"), "STAR · failed for A");
    let mut retry = star_map();
    retry
        .stations
        .iter_mut()
        .find(|s| s.id == "star")
        .unwrap()
        .retrying = true;
    let retry = MapRun::pipeline(&retry, true).unwrap();
    assert_eq!(
        hover_words(&retry, "star"),
        "STAR · 5 of 8 done · 1 running · trying again with more memory"
    );
}

#[test]
fn every_station_has_a_name_and_what_it_does() {
    for data in [
        &*super::super::RNASEQ,
        &*super::super::QUICK,
        &*super::super::ATACSEQ,
        &*super::super::CHIPSEQ,
    ] {
        for st in &data.stations {
            let (name, does) = words_in(data, &st.id);
            assert_ne!(name, "This step", "{} has no name", st.id);
            assert!(does.ends_with('.'), "{}: {does:?}", st.id);
        }
    }
}

#[test]
fn every_row_state_has_words() {
    for state in [
        Row::Waiting,
        Row::Running,
        Row::TryingAgain,
        Row::Done,
        Row::Reused,
        Row::Failed,
        Row::Stopped,
    ] {
        assert!(!row_words(state).is_empty());
    }
}

/// The ATAC map's popup: the groups after the samples, and at a station of
/// the whole study the samples' row and the groups'.
#[component]
fn AtacPage() -> impl IntoElement {
    let ui = MapUi::new();
    let map = super::super::tests::atac_map(&[
        ("macs3", State::Running, 4, 6),
        ("consensus", State::PartDone, 1, 2),
    ]);
    let run = MapRun::pipeline(&map, true).expect("the ATAC map is drawn");
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(move |id: String| {
            let rows = match id.as_str() {
                "consensus" => vec![
                    row("", Row::Done, Some(41), None),
                    row("The groups", Row::Waiting, None, None),
                ],
                _ => vec![
                    row("K562_1", Row::Done, Some(64), None),
                    row("K562_2", Row::Done, Some(61), None),
                    row("HepG2_1", Row::Done, Some(70), None),
                    row("HepG2_2", Row::Done, Some(66), None),
                    row("K562", Row::Running, Some(12), None),
                    row("HepG2", Row::Waiting, None, None),
                ],
            };
            ui.detail.set(Some(Ok(PipelineStationDetail {
                id,
                rows,
                logs_gone: false,
            })));
        }),
        log: Rc::new(|_| {}),
    };
    let shown = run.clone();
    let run_of: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || Some(shown.clone()));
    view()
        .w(px(1100.0))
        .p(px(10.0))
        .test_id("atac-page")
        .child(section(run, Some(acts.clone())))
        .child(popup(run_of, acts, Where::Page))
}

#[test]
fn the_atac_maps_popup_names_the_groups() {
    let mut app = headless::<AtacPage>(1120.0, 1000.0);
    app.wait_for_within("id:atac-page >> id:station-macs3", LIMIT)
        .unwrap();
    app.hover("id:station-macs3").unwrap();
    app.wait_for_within("text:MACS3 · 4 of 6 done · 1 running", LIMIT)
        .unwrap();
    app.press("id:station-macs3").unwrap();
    app.wait_for_within(
        "id:station-popup >> text:Finds the open regions (the peaks) of each sample and each group. 4 of 6 done, 1 running.",
        LIMIT,
    )
    .unwrap();
    assert!(has(&app, "id:station-row-4 >> text:K562"));
    assert!(has(&app, "id:station-row-5 >> text:HepG2"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:station-popup", LIMIT).unwrap();
    app.press("id:station-consensus").unwrap();
    app.wait_for_within("id:station-row-0 >> text:The samples", LIMIT)
        .unwrap();
    assert!(has(&app, "id:station-row-1 >> text:The groups"));
    assert!(has(&app, "id:station-popup >> text:Shared regions"));
}

/// The ChIP-seq map's popup (phase 4): the samples and their controls where
/// both lines stop, the samples alone at MACS3, and the study's row at the
/// antibody's shared regions; the legend line names the controls' line.
#[component]
fn ChipPage() -> impl IntoElement {
    let ui = MapUi::new();
    let map = super::super::tests::chip_map(&[
        ("crosscorrelation", State::Running, 5, 6),
        ("macs3", State::Running, 2, 4),
    ]);
    let run = MapRun::pipeline(&map, true).expect("the ChIP-seq map is drawn");
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(move |id: String| {
            let rows = match id.as_str() {
                "crosscorrelation" => vec![
                    row("K562_CTCF_rep1", Row::Done, Some(48), None),
                    row("K562_CTCF_rep2", Row::Done, Some(51), None),
                    row("GM12878_CTCF_rep1", Row::Done, Some(45), None),
                    row("GM12878_CTCF_rep2", Row::Done, Some(50), None),
                    row("K562_input", Row::Done, Some(62), None),
                    row("GM12878_input", Row::Running, Some(20), None),
                ],
                "consensus" => vec![row("", Row::Waiting, None, None)],
                _ => vec![
                    row("K562_CTCF_rep1", Row::Done, Some(301), None),
                    row("K562_CTCF_rep2", Row::Done, Some(288), None),
                    row("GM12878_CTCF_rep1", Row::Running, Some(40), None),
                    row("GM12878_CTCF_rep2", Row::Waiting, None, None),
                ],
            };
            ui.detail.set(Some(Ok(PipelineStationDetail {
                id,
                rows,
                logs_gone: false,
            })));
        }),
        log: Rc::new(|_| {}),
    };
    let shown = run.clone();
    let run_of: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || Some(shown.clone()));
    view()
        .w(px(1100.0))
        .p(px(10.0))
        .test_id("chip-page")
        .child(section(run, Some(acts.clone())))
        .child(popup(run_of, acts, Where::Page))
}

#[test]
fn the_chip_maps_popup_lists_the_controls_where_their_line_stops() {
    let mut app = headless::<ChipPage>(1120.0, 1000.0);
    app.wait_for_within("id:chip-page >> id:station-crosscorrelation", LIMIT)
        .unwrap();
    assert!(has(
        &app,
        "text:nf-core/chipseq 2.2.0dev · BWA and MACS3 · controls in blue"
    ));
    app.hover("id:station-macs3").unwrap();
    app.wait_for_within("text:MACS3 · 2 of 4 done · 1 running", LIMIT)
        .unwrap();
    app.press("id:station-crosscorrelation").unwrap();
    app.wait_for_within(
        "id:station-popup >> text:Measures the strand cross-correlation (NSC and RSC) of each sample and each control. 5 of 6 done, 1 running.",
        LIMIT,
    )
    .unwrap();
    assert!(has(&app, "id:station-row-4 >> text:K562_input"));
    assert!(has(&app, "id:station-row-5 >> text:GM12878_input"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:station-popup", LIMIT).unwrap();
    app.press("id:station-macs3").unwrap();
    app.wait_for_within(
        "id:station-popup >> text:Finds each sample's peaks against its control. 2 of 4 done, 1 running.",
        LIMIT,
    )
    .unwrap();
    assert!(has(&app, "id:station-row-3 >> text:GM12878_CTCF_rep2"));
    assert!(!has(&app, "id:station-row-4"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:station-popup", LIMIT).unwrap();
    app.press("id:station-consensus").unwrap();
    app.wait_for_within("id:station-row-0 >> text:The study", LIMIT)
        .unwrap();
    assert!(has(&app, "id:station-popup >> text:Shared regions"));
}

/// The CUT&RUN and CUT&Tag map's popup (phase 5): the controls alone where
/// their duplicates are removed, the samples alone at SEACR, every library
/// at the spike-in; the legend line names the method and the controls.
#[component]
fn CutPage() -> impl IntoElement {
    let ui = MapUi::new();
    let map = super::super::tests::cut_map(&[
        ("dedup", State::Running, 1, 2),
        ("seacr", State::Running, 1, 2),
        ("spikein", State::Done, 4, 4),
    ]);
    let run = MapRun::pipeline(&map, true).expect("the CUT&Tag map is drawn");
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(move |id: String| {
            let rows = match id.as_str() {
                "dedup" => vec![
                    row("K562_IgG_rep1", Row::Done, Some(41), None),
                    row("K562_IgG_rep2", Row::Running, Some(12), None),
                ],
                _ => vec![
                    row("K562_K27me3_rep1", Row::Done, Some(14), None),
                    row("K562_K27me3_rep2", Row::Running, Some(6), None),
                ],
            };
            ui.detail.set(Some(Ok(PipelineStationDetail {
                id,
                rows,
                logs_gone: false,
            })));
        }),
        log: Rc::new(|_| {}),
    };
    let shown = run.clone();
    let run_of: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || Some(shown.clone()));
    view()
        .w(px(1100.0))
        .p(px(10.0))
        .test_id("cut-page")
        .child(section(run, Some(acts.clone())))
        .child(popup(run_of, acts, Where::Page))
}

#[test]
fn the_cut_maps_popup_lists_the_controls_where_their_duplicates_go() {
    let mut app = headless::<CutPage>(1120.0, 1000.0);
    app.wait_for_within("id:cut-page >> id:station-dedup", LIMIT)
        .unwrap();
    assert!(has(
        &app,
        "text:nf-core/cutandrun 3.3.0dev · CUT&Tag · Bowtie2 and SEACR · IgG in blue"
    ));
    app.hover("id:station-seacr").unwrap();
    app.wait_for_within("text:SEACR · 1 of 2 done · 1 running", LIMIT)
        .unwrap();
    app.press("id:station-dedup").unwrap();
    app.wait_for_within(
        "id:station-popup >> text:Removes the copies from each control. The samples keep theirs, as nf-core advises for these methods. 1 of 2 done, 1 running.",
        LIMIT,
    )
    .unwrap();
    assert!(has(&app, "id:station-row-0 >> text:K562_IgG_rep1"));
    assert!(has(&app, "id:station-row-1 >> text:K562_IgG_rep2"));
    assert!(!has(&app, "id:station-row-2"));
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:station-popup", LIMIT).unwrap();
    app.press("id:station-seacr").unwrap();
    app.wait_for_within(
        "id:station-popup >> text:Finds each sample's peaks against its control, or its strongest regions without one. 1 of 2 done, 1 running.",
        LIMIT,
    )
    .unwrap();
    assert!(has(&app, "id:station-row-1 >> text:K562_K27me3_rep2"));
}

/// The quick count's small map gets the popup too (Juanjose, 2026-12-09,
/// Q1181): each sample's fastp and Salmon, with its time and Log.
#[component]
fn QuickPage() -> impl IntoElement {
    use sandhill_proto::{ReadsRunState, ReadsSampleProgress, ReadsSampleStage, ReadsStage};
    let sample = |name: &str, stage| ReadsSampleProgress {
        name: name.into(),
        stage,
        reads: None,
        percent_counted: None,
        library_type: None,
        message: None,
        cells: None,
    };
    let state = ReadsRunState {
        stage: ReadsStage::CountingSamples,
        samples: vec![
            sample("Control_1", ReadsSampleStage::Done),
            sample("Control_2", ReadsSampleStage::Counting),
            sample("TGFb_1", ReadsSampleStage::Waiting),
        ],
        ..Default::default()
    };
    let ui = MapUi::new();
    let acts = MapActs {
        ui,
        open: None,
        ask: Rc::new(move |id: String| {
            if id == "salmon" {
                ui.detail.set(Some(Ok(PipelineStationDetail {
                    id,
                    rows: vec![
                        row(
                            "Control_1",
                            Row::Done,
                            Some(122),
                            Some("/r/logs/Control_1.salmon.log"),
                        ),
                        row(
                            "Control_2",
                            Row::Running,
                            Some(47),
                            Some("/r/logs/Control_2.salmon.log"),
                        ),
                        row("TGFb_1", Row::Waiting, None, None),
                    ],
                    logs_gone: false,
                })));
            }
        }),
        log: Rc::new(|path: String| QUICK_LOGGED.lock().unwrap().push(path)),
    };
    let run = super::super::quick(&state);
    let shown = run.clone();
    let run_of: Rc<dyn Fn() -> Option<MapRun>> = Rc::new(move || Some(shown.clone()));
    view()
        .w(px(700.0))
        .p(px(10.0))
        .test_id("quick-page")
        .child(section(run, Some(acts.clone())))
        .child(popup(run_of, acts, Where::Quick))
}

static QUICK_LOGGED: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[test]
fn the_quick_counts_small_map_opens_a_popup_too() {
    let mut app = headless::<QuickPage>(720.0, 700.0);
    app.wait_for_within("id:quick-page >> id:station-salmon", LIMIT)
        .unwrap();
    app.press("id:station-salmon").unwrap();
    app.wait_for_within(
        "id:station-popup >> text:Counts each sample's reads for each transcript. 1 of 3 samples done, 1 running.",
        LIMIT,
    )
    .unwrap();
    for (ix, sample, state, time) in [
        (0, "Control_1", "Done", "2m 02s"),
        (1, "Control_2", "Running", "47s"),
        (2, "TGFb_1", "Waiting", ""),
    ] {
        let at = format!("id:station-row-{ix}");
        assert!(has(&app, &format!("{at} >> text:{sample}")), "{sample}");
        assert!(has(&app, &format!("{at} >> text:{state}")), "{sample}");
        if !time.is_empty() {
            assert!(
                has(&app, &format!("{at} >> text:{time}")),
                "{sample}: {time}"
            );
        }
    }
    assert!(!has(&app, "id:station-log-2"));
    app.press("id:station-log-1").unwrap();
    app.wait_until("the log asked for", LIMIT, |_| {
        QUICK_LOGGED.lock().unwrap().as_slice() == ["/r/logs/Control_2.salmon.log"]
    })
    .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:station-popup", LIMIT).unwrap();
}
