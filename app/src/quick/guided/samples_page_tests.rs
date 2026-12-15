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

/// The samples, in the count table's order.
fn samples() -> Vec<String> {
    (1..=18).map(|n| format!("S{n:02}")).collect()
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
fn wide() -> Quick {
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
    if *ECHO.lock().unwrap() {
        let echo = wb.clone();
        effect(move || {
            echo.quick
                .with(|q| q.as_ref().map(|q| q.card.factors.clone()));
            untracked(|| echo.guide.links.update(|_| {}));
        });
    }
    let mut bar = view().flex_row().flex_none().h(px(24.0));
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
    view()
        .size_full()
        .child(bar)
        .child(super::view::guided(&wb))
}

fn draw(
    window: (f32, f32),
    case: fn() -> Quick,
    echo: bool,
) -> (Headless, MutexGuard<'static, ()>) {
    let turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    *WINDOW.lock().unwrap() = window;
    *CASE.lock().unwrap() = case;
    *ECHO.lock().unwrap() = echo;
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Page>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(window.0), px(window.1 + 24.0));
    let mut app = Headless::start(config).unwrap();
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
            assert!((x - hx).abs() < 0.5, "{factor}: {sample}'s level at {x}, its name at {hx}");
        }
    }
}
