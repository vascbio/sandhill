//! Your samples with many samples (Juanjose, 2026-12-14: "页面没有充分利用，
//! 当样品很多时还要滚动", and the table jumping back to its first row
//! when a level was picked on a lower row). Drawn without a window: the
//! whole Guide of a made-up bulk RNA-seq analysis of 18 samples, open on
//! Your samples, with the page's own scroll view.

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedKind, GuidedLanguage, GuidedStatus,
    GuidedStep, GuidedStepId, Known, QuickCard, QuickCardTable, QuickFactor, QuickTableKind,
    QuickValues,
};

use crate::layout::Panel;
use crate::look;
use crate::quick::{Edit, Quick};
use crate::workbench::Workbench;

const LIMIT: Duration = Duration::from_secs(10);
const COUNTS: &str = "data/counts.tsv";

/// Names that follow a pattern (made up), for Fill from Names….
static PATTERNED: Mutex<bool> = Mutex::new(false);

/// The samples, in the count table's order: S01 … S18, or for Fill from
/// Names… ctrl_A_1, dex_A_1, ctrl_B_1 … (two treatments, three donors,
/// three copies).
fn samples() -> Vec<String> {
    if *PATTERNED.lock().unwrap() {
        (1..=3)
            .flat_map(|copy| {
                ["A", "B", "C"]
                    .into_iter()
                    .flat_map(move |donor| ["ctrl", "dex"].map(|t| format!("{t}_{donor}_{copy}")))
            })
            .collect()
    } else {
        (1..=18).map(|n| format!("S{n:02}")).collect()
    }
}

fn factor(name: &str, levels: &[&str], level_of: impl Fn(usize) -> Option<usize>) -> QuickFactor {
    let mut factor = QuickFactor::from_pairs(
        name.into(),
        samples()
            .into_iter()
            .enumerate()
            .filter_map(|(ix, s)| level_of(ix).map(|l| (s, levels[l].to_string())))
            .collect(),
    );
    factor.levels = levels.iter().map(|l| l.to_string()).collect();
    factor
}

fn analysis() -> GuidedAnalysis {
    let kind = GuidedKind::BulkRnaseq;
    GuidedAnalysis {
        figure_colours: None,
        reads: None,
        language: GuidedLanguage::R,
        version: 1,
        kind,
        name: "Airway smooth muscle, dexamethasone".into(),
        inputs: vec![GuidedInput {
            role: GuidedInputRole::Counts,
            file: COUNTS.into(),
            sha256: String::new(),
            source: COUNTS.into(),
            bytes: None,
            downloaded: None,
            sample: None,
        }],
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: kind
            .steps_in(GuidedLanguage::R)
            .iter()
            .map(|id| GuidedStep {
                status: if *id == GuidedStepId::Design {
                    GuidedStatus::Done
                } else {
                    GuidedStatus::NotRun
                },
                ..GuidedStep::new(*id)
            })
            .collect(),
        report_file: None,
        report_sha256: None,
        design: None,
    }
}

fn counts() -> QuickCardTable {
    QuickCardTable {
        name: "counts".into(),
        file: COUNTS.into(),
        sheet: None,
        kind: Known::found(QuickTableKind::Counts),
        measure: None,
        gene: None,
        gene_ids: None,
        fc: None,
        padj: None,
        mean: None,
        mean_log: false,
        samples: Some(Known::found(samples())),
        values: Some(Known::found(QuickValues::Counts)),
        term: None,
        count: None,
        ratio: None,
        labels: None,
        differential: None,
        dates: 0,
        question: None,
    }
}

/// Two factors: the groups, and a treatment the lower rows don't have yet.
fn session() -> Quick {
    let treatment = factor("treatment", &["M0", "M1", "M2"], |ix| {
        (ix < 12).then_some(ix / 6)
    });
    with_treatment(treatment)
}

/// A treatment just added, its levels made with Levels… and no sample
/// given one yet (Juanjose's steps).
fn fresh() -> Quick {
    with_treatment(factor("treatment", &["M0", "M1", "M2"], |_| None))
}

/// Four factors, wider together than a narrow window's step.
pub(super) fn wide() -> Quick {
    let mut q = fresh();
    if let Some(known) = q.card.factors.as_mut() {
        for name in ["donor", "batch"] {
            known
                .value
                .push(factor(name, &["A long level name", "B"], |ix| Some(ix % 2)));
        }
    }
    q
}

fn with_treatment(treatment: QuickFactor) -> Quick {
    let group = factor("group", &["untreated", "dexamethasone"], |ix| Some(ix % 2));
    Quick {
        analysis: Some(analysis()),
        loaded_in: Some("guide-r".into()),
        step_open: Some(GuidedStepId::Samples),
        card: QuickCard {
            tables: vec![counts()],
            factors: Some(Known::told(vec![group, treatment])),
            ..QuickCard::default()
        },
        ..Quick::default()
    }
}

/// The edits the test makes through the Workbench, as buttons above the
/// Guide (the page's scroll view is below them).
/// A button's test id and the edit it makes.
type EditButton = (&'static str, fn() -> Edit);

fn edits() -> Vec<EditButton> {
    vec![
        ("edit-add-level", || {
            Edit::AddLevel("treatment".into(), "M3".into())
        }),
        ("edit-add-factor", || {
            Edit::AddFactor(factor("batch", &["day 1", "day 2"], |ix| Some(ix / 9)))
        }),
        ("edit-rename", || {
            Edit::RenameFactor("treatment".into(), "dose".into())
        }),
    ]
}

static SERIAL: Mutex<()> = Mutex::new(());
/// The Guide also changes a second time in the turn the card changes, as
/// in the app, where sending the samples to R does (the test has no R).
static ECHO: Mutex<bool> = Mutex::new(false);
static WINDOW: Mutex<(f32, f32)> = Mutex::new((1400.0, 900.0));
static CASE: Mutex<fn() -> Quick> = Mutex::new(session);

#[component]
fn Page() -> impl IntoElement {
    let window = *WINDOW.lock().unwrap();
    let wb = Workbench::new("local".into());
    wb.layout.window.set(window);
    wb.layout.filled.set(Some(Panel::Editor));
    wb.quick.set(Some((*CASE.lock().unwrap())()));
    let held = wb.clone();
    effect(move || {
        let now = held.with_quick(|q| {
            let levels = crate::quick::factors(&q.card)
                .get(1)
                .map(|f| f.levels.clone())
                .unwrap_or_default();
            let steps = q
                .analysis
                .as_ref()
                .map(|a| a.steps.iter().map(|s| (s.id, s.status)).collect())
                .unwrap_or_default();
            (levels, steps)
        });
        *HELD.lock().unwrap() = now;
    });
    wb.quick.update(|q| {
        if let Some(q) = q {
            q.inputs = Some(crate::quick::Inputs::new());
        }
    });
    if *ECHO.lock().unwrap() {
        let echo = wb.clone();
        effect(move || {
            echo.quick
                .with(|q| q.as_ref().map(|q| q.card.factors.clone()));
            untracked(|| echo.guide.links.update(|_| {}));
        });
    }
    let mut bar = view().flex_row().flex_none().h(px(24.0)).child(
        view()
            .w(px(40.0))
            .h_full()
            .test_id("elsewhere")
            .on_press(|| {}),
    );
    let quality = wb.clone();
    bar = bar.child(
        view()
            .w(px(40.0))
            .h_full()
            .test_id("open-quality")
            .on_press(move || quality.guided_open(GuidedStepId::Quality)),
    );
    let levels = wb.clone();
    bar = bar.child(
        view()
            .w(px(40.0))
            .h_full()
            .test_id("edit-levels")
            .on_press(move || {
                crate::quick::samples::view::show_edit(
                    &levels,
                    crate::quick::samples::SampleEdit::Levels("treatment".into()),
                )
            }),
    );
    for (id, edit) in edits() {
        let wb = wb.clone();
        bar = bar.child(
            view()
                .w(px(40.0))
                .h_full()
                .test_id(id)
                .on_press(move || wb.quick_edit(edit())),
        );
    }
    // Presses in the window, as its root hears them (`shell.rs`).
    let pressed = wb.clone();
    view()
        .size_full()
        .on_touch(move |touch: &nsh_core::TouchEvent| {
            crate::quick::samples::view::pressed(&pressed, touch)
        })
        .child(bar)
        .child(super::view::guided(&wb))
}

fn draw(
    window: (f32, f32),
    case: fn() -> Quick,
    echo: bool,
) -> (Headless, MutexGuard<'static, ()>) {
    draw_named(window, case, echo, false)
}

/// The page of one case; `SERIAL` is held.
fn config(window: (f32, f32), case: fn() -> Quick, echo: bool, patterned: bool) -> EngineConfig {
    *WINDOW.lock().unwrap() = window;
    *CASE.lock().unwrap() = case;
    *ECHO.lock().unwrap() = echo;
    *PATTERNED.lock().unwrap() = patterned;
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Page>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(window.0), px(window.1 + 24.0));
    config
}

/// [`draw`], the samples named by a pattern when `patterned`.
fn draw_named(
    window: (f32, f32),
    case: fn() -> Quick,
    echo: bool,
    patterned: bool,
) -> (Headless, MutexGuard<'static, ()>) {
    let turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = crate::quick::guided::fading_tables::start(config(window, case, echo, patterned));
    app.wait_for_within("id:guide-samples-table", LIMIT)
        .unwrap();
    (app, turn)
}

/// Where a view is (its left and top), and whether a scroll view or a
/// clip around it cuts it.
fn place(app: &Headless, selector: &str) -> (f32, f32, bool) {
    let layout = app
        .screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not on screen"));
    (
        layout.bounds.origin.x.0,
        layout.bounds.origin.y.0,
        layout.clipped,
    )
}

/// How far the page around Your samples is scrolled: the scroll view
/// around it that scrolls up and down, and where its content starts.
fn page_offset(app: &Headless) -> f32 {
    let nodes = app.screen().layout_nodes();
    let mut id = app.screen().id("id:your-samples").unwrap();
    let mut inner = id;
    loop {
        let node = nodes.iter().find(|n| n.id == id).expect("a view");
        if node.scroll.as_ref().is_some_and(|s| !s.horizontal) {
            let content = nodes.iter().find(|n| n.id == inner).expect("its content");
            return node.bounds.origin.y.0 - content.bounds.origin.y.0;
        }
        inner = id;
        id = node.parent;
    }
}

/// Turns the wheel over the samples' table until `row` shows whole.
fn bring_into_view(app: &mut Headless, row: &str) {
    for _ in 0..40 {
        if !place(app, row).2 {
            return;
        }
        app.wheel("id:guide-samples-table", point(px(0.0), px(60.0)))
            .unwrap();
    }
    panic!("{row} never came into view");
}

/// The row of S16 is in view and the page is where it was.
fn kept(app: &Headless, after: &str, offset: f32) {
    let (_, _, cut) = place(app, "id:quick-factor-1-S16");
    let now = page_offset(app);
    assert!(
        !cut && (now - offset).abs() < 0.5,
        "{after}: S16's row is cut ({cut}) or the page moved from {offset} to {now}"
    );
}

fn pick(app: &mut Headless, sample: &str, level: &str) {
    app.press(&format!("id:quick-factor-1-{sample}")).unwrap();
    app.choose_menu_item(level).unwrap();
}

/// Juanjose, 2026-12-14: with the table scrolled down, a level picked on
/// a lower row sent it back to its first row. The rows now grow with the
/// page; picking levels on lower rows (Levels… open, the treatment just
/// added), adding a level or a factor, a new name and Keep taken off
/// keep the page where it was and the row in view.
#[test]
fn a_lower_row_stays_in_view_while_its_samples_are_changed() {
    let (mut app, _turn) = draw((1400.0, 900.0), fresh, false);
    bring_into_view(&mut app, "id:quick-factor-1-S16");
    app.press("id:edit-levels").unwrap();
    let offset = page_offset(&app);
    pick(&mut app, "S16", "M0");
    kept(&app, "picking M0", offset);
    pick(&mut app, "S15", "M1");
    kept(&app, "picking M1 on S15", offset);
    for id in ["edit-add-level", "edit-add-factor", "edit-rename"] {
        app.press(&format!("id:{id}")).unwrap();
        kept(&app, id, offset);
    }
    app.press("id:quick-keep-S16").unwrap();
    kept(&app, "taking off Keep", offset);
}

/// In the app the pick also changes the Guide a second time in its turn
/// (sending the samples to R does): the Guide was drawn anew and its page
/// went back to the top. Its scroll view is now made once, outside what
/// is drawn again.
#[test]
fn a_level_picked_as_the_guide_changes_again_keeps_the_page() {
    let (mut app, _turn) = draw((1400.0, 900.0), fresh, true);
    bring_into_view(&mut app, "id:quick-factor-1-S16");
    let offset = page_offset(&app);
    pick(&mut app, "S16", "M0");
    kept(&app, "picking M0", offset);
}

/// Four factors in a narrow window: the table scrolls sideways, and a
/// level picked there keeps the table where it was scrolled.
#[test]
fn a_table_scrolled_sideways_stays_there_while_a_level_is_picked() {
    let (mut app, _turn) = draw((700.0, 700.0), wide, true);
    let column = "id:quick-factor-3-S03";
    let (x, _, _) = place(&app, column);
    app.scroll("id:quick-factor-3-S03", px(200.0)).unwrap();
    let (scrolled, _, _) = place(&app, column);
    assert!(
        scrolled < x - 100.0,
        "the table didn't scroll: {x} to {scrolled}"
    );
    app.press(column).unwrap();
    app.choose_menu_item("B").unwrap();
    let (now, _, _) = place(&app, column);
    assert!(
        (now - scrolled).abs() < 0.5,
        "picking B moved the column from {scrolled} to {now}"
    );
}

fn bounds(app: &Headless, selector: &str) -> (f32, f32, f32, f32) {
    let b = app
        .screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not on screen"))
        .bounds;
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
}

/// Juanjose, 2026-12-14 ("宽度是否也会充分利用"): the table fills the
/// step's middle column, its factor columns sharing the room, and the
/// cards are the right column of 30% from the title down (Q919); in a
/// step narrower than 760 points they go under the table.
#[test]
fn the_table_fills_the_middle_column_and_the_cards_take_the_right() {
    let (app, _turn) = draw((1800.0, 900.0), session, false);
    let step = super::view::step_width(1800.0);
    let (tx, ty, tw, _) = bounds(&app, "id:guide-samples-table");
    let (cx, cy, cw, _) = bounds(&app, "id:your-samples-group");
    assert!(
        (cw - step * super::view::GUIDE_NOTES_SHARE).abs() < 1.0,
        "the cards are {cw} wide in a step of {step}"
    );
    assert!(
        (cx - (tx + tw) - look::GAP_12).abs() < 1.5,
        "the table ends at {} and the cards start at {cx}",
        tx + tw
    );
    assert!(
        cy < ty,
        "the cards start at {cy}, under the table's top {ty}"
    );
    // Both factors share the room past the columns' own widths.
    let (gx, _, gw, _) = bounds(&app, "id:quick-factor-menu-group");
    let (mx, _, mw, _) = bounds(&app, "id:quick-factor-menu-treatment");
    let (_, _, sw, _) = bounds(&app, "id:quick-factor-0-S01");
    assert!(mx - gx > 300.0, "the group column is {} wide", mx - gx);
    assert!(
        gw < 200.0 && mw < 200.0 && sw < 200.0,
        "a level's button grew: {gw} {mw} {sw}"
    );

    drop(app);
    drop(_turn);
    let (app, _turn) = draw((900.0, 900.0), session, false);
    let (_, ty, _, th) = bounds(&app, "id:guide-samples-table");
    let (_, cy, _, _) = bounds(&app, "id:your-samples-group");
    assert!(
        cy > ty + th,
        "in a narrow step the cards start at {cy}, beside the table"
    );
}

/// Each factor's levels start under its name, however the room is shared.
#[test]
fn the_levels_stay_under_their_factor() {
    let (app, _turn) = draw((1800.0, 900.0), session, false);
    for (column, factor) in [(0, "group"), (1, "treatment")] {
        let (hx, _, _, _) = bounds(&app, &format!("id:quick-factor-menu-{factor}"));
        for sample in ["S01", "S18"] {
            let (x, _, _, _) = bounds(&app, &format!("id:quick-factor-{column}-{sample}"));
            assert!(
                (x - hx).abs() < 0.5,
                "{factor}: {sample}'s level at {x}, its name at {hx}"
            );
        }
    }
}

/// The level shown on `sample`'s row for factor `column`.
fn level_of(app: &Headless, column: usize, sample: &str) -> String {
    app.screen()
        .accessibility(Some(&format!("id:quick-factor-{column}-{sample}")))
        .ok()
        .flatten()
        .map(|n| n.name.clone())
        .unwrap_or_default()
}

fn picked(app: &Headless, samples: &[&str]) -> Vec<String> {
    samples
        .iter()
        .filter(|s| {
            app.screen()
                .selected(&format!("id:quick-sample-row-{s}"))
                .unwrap_or(false)
        })
        .map(|s| s.to_string())
        .collect()
}

/// Q1360 A: a click picks a row, Shift-click the rows between, ⌘-click
/// takes one out; a level chosen on a picked row sets them all, not the
/// others; Escape lets them go, and Clear Selection in a factor's menu.
#[test]
fn picked_rows_take_a_level_together() {
    let (mut app, _turn) = draw((1800.0, 1300.0), fresh, false);
    let all = ["S02", "S03", "S04", "S05", "S06", "S07"];
    app.press("id:quick-sample-row-S03").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:quick-sample-row-S06").unwrap();
    app.hold_keys("shift", false).unwrap();
    assert_eq!(picked(&app, &all), ["S03", "S04", "S05", "S06"]);
    app.hold_keys("meta", true).unwrap();
    app.press("id:quick-sample-row-S05").unwrap();
    app.hold_keys("meta", false).unwrap();
    assert_eq!(picked(&app, &all), ["S03", "S04", "S06"]);
    assert!(app.screen().shows(
        "3 samples selected: a level chosen on one of them sets all 3. Escape clears the selection."
    ));
    pick(&mut app, "S04", "M2");
    for (sample, level) in [
        ("S02", "Unassigned"),
        ("S03", "M2"),
        ("S04", "M2"),
        ("S05", "Unassigned"),
        ("S06", "M2"),
        ("S07", "Unassigned"),
    ] {
        assert_eq!(level_of(&app, 1, sample), level, "{sample}");
    }
    // A row that isn't picked: that row alone, the picked ones kept.
    pick(&mut app, "S07", "M1");
    assert_eq!(level_of(&app, 1, "S07"), "M1");
    assert_eq!(level_of(&app, 1, "S03"), "M2");
    app.press_key("escape").unwrap();
    assert!(picked(&app, &all).is_empty());
    app.press("id:quick-sample-row-S02").unwrap();
    app.press("id:quick-factor-menu-treatment").unwrap();
    app.choose_menu_item("Clear Selection").unwrap();
    assert!(picked(&app, &all).is_empty());
}

/// Q1360 B: Fill from Names… proposes the part of the names that differs,
/// with each row's count; a renamed level, a dropped row and an edited
/// text change nothing before Apply; Apply fills what the rows match and
/// the samples nothing matched stay as they were.
#[test]
fn fill_from_names_proposes_and_fills_on_apply() {
    let (mut app, _turn) = draw_named((1800.0, 1300.0), fresh, false, true);
    app.press("id:quick-factor-1-dex_C_3").unwrap();
    app.choose_menu_item("M0").unwrap();
    app.press("id:quick-factor-menu-treatment").unwrap();
    app.choose_menu_item("Fill from Names…").unwrap();
    let field = |app: &Headless, id: &str| {
        app.screen()
            .input_text(&format!("id:{id}"))
            .unwrap()
            .unwrap_or_default()
            .to_string()
    };
    assert_eq!(field(&app, "quick-fill-text-0"), "ctrl");
    assert_eq!(field(&app, "quick-fill-level-1"), "dex");
    assert!(app.screen().shows("9 samples"));
    // The donors' part, then back to the treatments'.
    app.press("id:quick-fill-part-1").unwrap();
    assert_eq!(field(&app, "quick-fill-level-2"), "C");
    app.press("id:quick-fill-part-0").unwrap();
    app.clear("id:quick-fill-level-0").unwrap();
    app.type_text("id:quick-fill-level-0", "control").unwrap();
    app.clear("id:quick-fill-text-1").unwrap();
    app.type_text("id:quick-fill-text-1", "dex_A").unwrap();
    assert!(app.screen().shows("3 samples"));
    assert!(
        app.screen()
            .shows("6 samples matched nothing and stay as they are.")
    );
    // Nothing changed yet.
    assert_eq!(level_of(&app, 1, "ctrl_A_1"), "Unassigned");
    app.press("id:quick-fill-drop-1").unwrap();
    assert!(
        app.screen()
            .shows("9 samples matched nothing and stay as they are.")
    );
    app.press("id:quick-fill-apply").unwrap();
    assert!(!app.screen().matches("id:quick-fill").unwrap());
    assert_eq!(level_of(&app, 1, "ctrl_B_2"), "control");
    // The dex samples matched nothing: as they were.
    assert_eq!(level_of(&app, 1, "dex_A_1"), "Unassigned");
    assert_eq!(level_of(&app, 1, "dex_C_3"), "M0");
}

/// Names with no part that makes groups: said plainly, nothing offered.
#[test]
fn fill_from_names_says_when_it_finds_nothing() {
    let (mut app, _turn) = draw((1800.0, 1300.0), fresh, false);
    app.press("id:quick-factor-menu-treatment").unwrap();
    app.choose_menu_item("Fill from Names…").unwrap();
    assert!(app.screen().matches("id:quick-fill-nothing").unwrap());
    assert!(!app.screen().matches("id:quick-fill-apply").unwrap());
}

/// The treatment's levels with some steps run after Your samples.
fn ran() -> Quick {
    let mut q = session();
    if let Some(analysis) = q.analysis.as_mut() {
        for step in &mut analysis.steps {
            if step.id != GuidedStepId::Design {
                step.status = GuidedStatus::Done;
            }
        }
    }
    q
}

/// The treatment's levels and each step's state, as the test app last
/// held them.
type Held = (Vec<String>, Vec<(GuidedStepId, GuidedStatus)>);
static HELD: Mutex<Option<Held>> = Mutex::new(None);

/// Q1361: Rename… on a level edits it in its row: an empty name or
/// another level's is refused with the reason in the row; Escape cancels;
/// a new name takes its samples with it, the reference and the order
/// stay, and the steps that ran are marked to run again.
#[test]
fn a_level_renamed_in_its_row_takes_its_samples_with_it() {
    let (mut app, _turn) = draw((1800.0, 1300.0), ran, false);
    app.press("id:edit-levels").unwrap();
    app.press("id:quick-rename-level-1").unwrap();
    assert!(app.screen().matches("id:quick-level-renaming").unwrap());
    app.press_key("escape").unwrap();
    assert!(!app.screen().matches("id:quick-level-renaming").unwrap());
    app.press("id:quick-rename-level-1").unwrap();
    app.clear("id:quick-level-name-field").unwrap();
    assert!(app.screen().shows("A level needs a name."));
    assert!(!app.screen().enabled("id:quick-save-level-name").unwrap());
    app.type_text("id:quick-level-name-field", "M2").unwrap();
    assert!(
        app.screen()
            .shows("treatment already has a level called M2.")
    );
    app.clear("id:quick-level-name-field").unwrap();
    app.type_text("id:quick-level-name-field", "dose 1")
        .unwrap();
    app.press("id:quick-save-level-name").unwrap();
    assert!(!app.screen().matches("id:quick-level-renaming").unwrap());
    // S07 … S12 had M1; the others keep theirs.
    assert_eq!(level_of(&app, 1, "S07"), "dose 1");
    assert_eq!(level_of(&app, 1, "S12"), "dose 1");
    assert_eq!(level_of(&app, 1, "S01"), "M0");
    let (levels, statuses) = HELD.lock().unwrap().clone().expect("the session");
    assert_eq!(
        levels,
        ["M0", "dose 1", "M2"],
        "the reference and the order stay"
    );
    for (id, status) in statuses {
        let expected = match id {
            GuidedStepId::Design | GuidedStepId::Samples => GuidedStatus::Done,
            _ => GuidedStatus::OutOfDate,
        };
        assert_eq!(status, expected, "{id:?}");
    }
}

/// Four factors, with the steps after Your samples run.
fn wide_ran() -> Quick {
    let mut q = wide();
    if let Some(analysis) = q.analysis.as_mut() {
        for step in &mut analysis.steps {
            step.status = GuidedStatus::Done;
        }
    }
    q
}

fn held_steps() -> Vec<(GuidedStepId, GuidedStatus)> {
    HELD.lock().unwrap().clone().expect("the session").1
}

fn column_x(app: &Headless, factor: &str) -> f32 {
    place(app, &format!("id:quick-factor-menu-{factor}")).0
}

/// Q1362: Move Left puts treatment first: it groups the samples, the
/// page says so, and the steps that ran are marked to run again.
#[test]
fn a_factor_moved_first_groups_the_samples() {
    let (mut app, _turn) = draw((1800.0, 1300.0), ran, false);
    assert!(
        app.screen()
            .shows("Grouped by group, the first column: move another factor first to group by it.")
    );
    app.press("id:quick-factor-menu-group").unwrap();
    assert_eq!(
        app.menu()
            .unwrap()
            .iter()
            .find(|e| e.label == "Move Left")
            .map(|e| e.disabled),
        Some(true)
    );
    app.close_menu().unwrap();
    app.press("id:quick-factor-menu-treatment").unwrap();
    app.choose_menu_item("Move Left").unwrap();
    assert!(column_x(&app, "treatment") < column_x(&app, "group"));
    assert!(app.screen().shows(
        "Grouped by treatment, the first column: move another factor first to group by it."
    ));
    for (id, status) in held_steps() {
        let expected = match id {
            GuidedStepId::Design | GuidedStepId::Samples => GuidedStatus::Done,
            _ => GuidedStatus::OutOfDate,
        };
        assert_eq!(status, expected, "{id:?}");
    }
    // Move Right puts it back.
    app.press("id:quick-factor-menu-treatment").unwrap();
    app.choose_menu_item("Move Right").unwrap();
    assert!(column_x(&app, "group") < column_x(&app, "treatment"));
}

/// Moving the factors after the first changes no grouping and marks
/// nothing.
#[test]
fn moving_the_other_factors_marks_nothing() {
    let (mut app, _turn) = draw((2400.0, 1300.0), wide_ran, false);
    app.press("id:quick-factor-menu-batch").unwrap();
    app.choose_menu_item("Move Left").unwrap();
    assert!(column_x(&app, "batch") < column_x(&app, "donor"));
    app.press("id:quick-factor-menu-batch").unwrap();
    app.choose_menu_item("Move Left").unwrap();
    assert!(column_x(&app, "batch") < column_x(&app, "treatment"));
    assert!(column_x(&app, "group") < column_x(&app, "batch"));
    assert!(held_steps().iter().all(|(_, s)| *s == GuidedStatus::Done));
}

/// A factor's column dragged by its name: while it is held a line shows
/// where it lands; let go, it moves there.
#[test]
fn a_factor_column_dragged_shows_where_it_lands() {
    let (mut app, _turn) = draw((2400.0, 1300.0), wide_ran, false);
    let lit = |app: &Headless, id: &str| {
        app.screen()
            .view_style(&format!("id:{id}"))
            .unwrap()
            .and_then(|s| s.background_color)
            .is_some()
    };
    assert!(!lit(&app, "quick-factor-landing-0-left"));
    // Held by its name, as the page says.
    let (from, _, _) = place(&app, "id:quick-factor-menu-batch");
    let (to, _, _) = place(&app, "id:quick-factor-column-1");
    app.drag_and_hold(
        "id:quick-factor-menu-batch",
        point(px(to - from + 10.0), px(0.0)),
        Default::default(),
    )
    .unwrap();
    assert!(
        lit(&app, "quick-factor-landing-1-left"),
        "no line where batch lands"
    );
    assert!(!lit(&app, "quick-factor-landing-0-left"));
    app.drop_held().unwrap();
    assert!(app.menu().is_none(), "letting go opened batch's menu");
    assert!(!lit(&app, "quick-factor-landing-1-left"));
    assert!(column_x(&app, "group") < column_x(&app, "batch"));
    assert!(column_x(&app, "batch") < column_x(&app, "treatment"));
    assert!(held_steps().iter().all(|(_, s)| *s == GuidedStatus::Done));
}

/// The page's scroll view stays from one drawing to the next, so another
/// step opened starts at its top.
#[test]
fn another_step_opens_at_its_top() {
    // A short window, so Quality check scrolls too and an offset kept
    // from Your samples would show.
    let (mut app, _turn) = draw((1400.0, 240.0), session, false);
    app.scroll("id:guide-page", px(400.0)).unwrap();
    assert!(page_offset(&app) > 100.0, "the page didn't scroll");
    app.press("id:open-quality").unwrap();
    app.wait_for_gone("id:your-samples", LIMIT).ok();
    let nodes = app.screen().layout_nodes();
    let page = nodes
        .iter()
        .find(|n| n.test_id.as_deref() == Some("guide-page"))
        .expect("the page");
    let content = nodes
        .iter()
        .find(|n| n.parent == page.id)
        .expect("its content");
    assert!(
        (page.bounds.origin.y.0 - content.bounds.origin.y.0).abs() < 0.5,
        "Quality check opened {} points down",
        page.bounds.origin.y.0 - content.bounds.origin.y.0
    );
}

/// Juanjose, 2026-12-16: a click picks rows as before (Q1360), ⌘C copies
/// the picked rows, right-click ▸ Copy Whole Table every row under the
/// column names; a press elsewhere gives ⌘C back.
#[test]
fn picked_rows_and_the_whole_table_copy() {
    let (mut app, _turn) = draw((1800.0, 1300.0), session, false);
    let clipboard = |app: &Headless| app.screen().clipboard().map(str::to_string);
    app.press("id:quick-sample-row-S03").unwrap();
    app.press_key("meta+c").unwrap();
    assert_eq!(clipboard(&app).as_deref(), Some("Yes\tS03\tuntreated\tM0"));
    app.hold_keys("shift", true).unwrap();
    app.press("id:quick-sample-row-S05").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.press_key("meta+c").unwrap();
    let three = "Yes\tS03\tuntreated\tM0\nYes\tS04\tdexamethasone\tM0\nYes\tS05\tuntreated\tM0";
    assert_eq!(clipboard(&app).as_deref(), Some(three));
    app.right_click("id:quick-sample-row-S04").unwrap();
    app.choose_menu_item("Copy Whole Table").unwrap();
    let whole = clipboard(&app).unwrap();
    let rows: Vec<&str> = whole.split('\n').collect();
    assert_eq!(rows.len(), 1 + 18);
    assert_eq!(rows[0], "Keep\tSample\tgroup\ttreatment");
    assert_eq!(rows[1], "Yes\tS01\tuntreated\tM0");
    // An unassigned level is an empty cell.
    assert_eq!(rows[18], "Yes\tS18\tdexamethasone\t");
    // On a picked row, the picked rows; on another, that row alone, and
    // the picks stay.
    app.right_click("id:quick-sample-row-S04").unwrap();
    app.choose_menu_item("Copy").unwrap();
    assert_eq!(clipboard(&app).as_deref(), Some(three));
    app.right_click("id:quick-sample-row-S09").unwrap();
    app.choose_menu_item("Copy").unwrap();
    assert_eq!(clipboard(&app).as_deref(), Some("Yes\tS09\tuntreated\tM1"));
    assert_eq!(
        picked(&app, &["S03", "S04", "S05", "S09"]),
        ["S03", "S04", "S05"]
    );
    // A press elsewhere gives ⌘C back: it copies no rows then.
    app.press("id:elsewhere").unwrap();
    app.set_clipboard(None);
    let _ = app.press_key("meta+c");
    assert_eq!(clipboard(&app), None);
    app.press("id:quick-sample-row-S02").unwrap();
    app.press_key("meta+c").unwrap();
    assert_eq!(
        clipboard(&app).as_deref(),
        Some("Yes\tS02\tdexamethasone\tM0")
    );
}

static EXPLORED_WIDTH: Mutex<f32> = Mutex::new(0.0);

/// The samples of a table opened with Explore a Table, four factors each,
/// as wide as the test asks.
#[component]
fn Explored() -> impl IntoElement {
    let wb = Workbench::new("local".into());
    let mut q = wide();
    q.analysis = None;
    q.inputs = Some(crate::quick::Inputs::new());
    wb.quick.set(Some(q));
    let table = wb.with_quick(|q| crate::quick::samples::view::sample_factors(&wb, q, &counts()));
    view()
        .w(px(*EXPLORED_WIDTH.lock().unwrap()))
        .children(table)
}

/// Explore a Table's samples fade as a Guide's do (Juanjose, 2026-12-23).
#[test]
fn an_explored_tables_samples_fade_where_they_go_on() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for (width, wide) in [(420.0, true), (1500.0, false)] {
        *EXPLORED_WIDTH.lock().unwrap() = width;
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Explored>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1600.0), px(900.0));
        let mut app = crate::quick::guided::fading_tables::start(config);
        let name = "id:quick-factor-menu-group";
        app.wait_for_within(name, LIMIT).unwrap();
        if wide {
            crate::quick::guided::fading_tables::goes_on(&mut app, name);
        } else {
            let edges = crate::quick::guided::fading_tables::edges(&app, name);
            assert_eq!(edges, (0.0, 0.0));
        }
    }
}

/// Explore a Table's page, on What we know's Sample factors.
#[component]
fn ExploredPage() -> impl IntoElement {
    let wb = Workbench::new("local".into());
    wb.layout.window.set((1300.0, 1400.0));
    wb.layout.filled.set(Some(Panel::Editor));
    let mut q = wide();
    q.analysis = None;
    q.card_read = true;
    q.shown = Some("counts".into());
    q.open = Some(crate::quick::Item::Groups);
    q.inputs = Some(crate::quick::Inputs::new());
    wb.quick.set(Some(q));
    view()
        .size_full()
        .child(crate::quick::view::explored_guide(&wb))
}

/// A level set on a lower row, with the table scrolled down and sideways,
/// leaves it where it is (Juanjose, 2026-12-23).
#[test]
fn an_explored_tables_samples_stay_where_they_are_as_a_level_is_set() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<ExploredPage>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1300.0), px(1400.0));
    let mut app = crate::quick::guided::fading_tables::start(config);
    app.wait_for_within("id:guide-samples-table", LIMIT)
        .unwrap();
    let before = place(&app, "id:quick-factor-1-S16");
    for by in [point(px(0.0), px(100.0)), point(px(30.0), px(0.0))] {
        app.wheel("id:quick-factor-0-S08", by).unwrap();
    }
    let scrolled = place(&app, "id:quick-factor-1-S16");
    assert!(
        scrolled.0 < before.0 && scrolled.1 < before.1,
        "scrolled both ways: {before:?} to {scrolled:?}"
    );
    for level in ["M1", "M2"] {
        pick(&mut app, "S16", level);
        app.wait(Duration::from_millis(200)).unwrap();
        assert_eq!(place(&app, "id:quick-factor-1-S16"), scrolled, "{level}");
    }
}

/// Your samples with factors wider together than the page, at every size.
#[test]
fn the_samples_table_cuts_nothing_at_any_size() {
    let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    crate::quick::guided::whole_tables::nothing_cut(&["id:guide-samples-table"], || {
        config((1400.0, 900.0), wide, false, false)
    });
}
