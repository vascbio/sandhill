//! A table typed into on Explore a Table's own page, where a change draws
//! the page again: what is typed goes where the press or the key before it
//! went, and What we know follows.

use std::sync::Mutex;
use std::time::Duration;

use nsh_core::geometry::{point, px, size};
use nsh_core::prelude::*;
use nsh_core::{EventKind, MountItem, NodeId};
use nsh_testing::Headless;
use sandhill_proto::{CompareSpec, Known, MeasureFacts, OneRowIs, QuickFrom};

use super::grid::{Grid, Pos};
use super::{MeasureUi, Outcome, made_up, spec};
use crate::layout::Panel;
use crate::quick::Quick;
use crate::workbench::Workbench;

/// The grid, the box's text and What we know as they are now.
type Now = (Grid, String, MeasureFacts);

static START: Mutex<Option<(Grid, MeasureFacts)>> = Mutex::new(None);
static NOW: Mutex<Option<Now>> = Mutex::new(None);
/// The result there is when the page opens, and whether one is shown that
/// is older than what What we know says.
static RESULT: Mutex<Option<Outcome>> = Mutex::new(None);
static BEHIND: Mutex<bool> = Mutex::new(false);
/// The request a live result is worked out from now, with what is typed.
static ASKED: Mutex<Option<CompareSpec>> = Mutex::new(None);
/// The views that hear a press and a drag, the newest last: the table's
/// layer over its cells is one, which a press on the Mac lands on.
static LAYERS: Mutex<Vec<NodeId>> = Mutex::new(Vec::new());
/// What the box outside the table holds.
static ELSEWHERE: Mutex<String> = Mutex::new(String::new());
static TURN: Mutex<()> = Mutex::new(());

#[component]
fn ExploreScreen() -> impl IntoElement {
    let wb = Workbench::new("local".into());
    wb.layout.window.set((1500.0, 1100.0));
    wb.layout.filled.set(Some(Panel::Editor));
    let (grid, facts) = START.lock().unwrap().clone().unwrap();
    let ui = MeasureUi::new(grid);
    ui.outcome.set(RESULT.lock().unwrap().take());
    let name = "table_1".to_string();
    let mut q = Quick {
        card_read: true,
        shown: Some(name.clone()),
        inputs: Some(crate::quick::Inputs::new()),
        ..Quick::default()
    };
    let table = super::session::typed_table(name.clone(), "tables/table-1.tsv".into(), facts);
    q.card.tables.push(table);
    q.measure = Some((name, ui));
    wb.quick.set(Some(q));
    let seen = wb.clone();
    effect(move || {
        let facts = seen.with_quick(|q| q.card.tables[0].measure.clone());
        let mut facts = facts.flatten().unwrap();
        *NOW.lock().unwrap() = Some((ui.grid.get(), ui.typed.get(), facts.clone()));
        *BEHIND.lock().unwrap() = ui.live.with(|l| l.behind());
        let grid = ui.effective_with(&mut facts);
        *ASKED.lock().unwrap() = spec::compare_spec("table-1.tsv", &facts, &grid, "0");
    });
    view()
        .size_full()
        // Another place to type in, as the message box beside the page.
        .child(
            nsh_core::element::input()
                .on_change(|text: &str| *ELSEWHERE.lock().unwrap() = text.to_string())
                .h(px(24.0))
                .test_id("elsewhere"),
        )
        .child(crate::quick::view::explored_guide(&wb))
}

fn explored(grid: Grid, facts: MeasureFacts, look: impl FnOnce(&mut Headless)) {
    explored_with(grid, facts, None, look);
}

/// [`explored`] with a result shown from the start.
fn explored_with(
    grid: Grid,
    facts: MeasureFacts,
    result: Option<Outcome>,
    look: impl FnOnce(&mut Headless),
) {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    *RESULT.lock().unwrap() = result;
    *START.lock().unwrap() = Some((grid, facts));
    LAYERS.lock().unwrap().clear();
    let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<ExploreScreen>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    // A Mac's press takes the keyboard from the box it is outside of.
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    config.viewport = size(px(1500.0), px(1100.0));
    let mut app = Headless::start(config).unwrap();
    app.observe(|_, batch| {
        for item in &batch.items {
            if let MountItem::Events { id, events } = item
                && events.contains(EventKind::Press)
                && events.contains(EventKind::Touch)
            {
                LAYERS.lock().unwrap().push(*id);
            }
        }
    });
    app.wait_for_within("id:measure-grid", Duration::from_secs(5))
        .unwrap();
    look(&mut app);
}

fn now() -> Now {
    NOW.lock().unwrap().clone().expect("the page is drawn")
}

fn cell(pos: Pos) -> String {
    format!("id:measure-cell-{}-{}", pos.row, pos.col)
}

/// Presses a cell as the mouse does: on the layer over the cells, held for
/// half a second, and released on it. A page drawn again meanwhile has
/// another layer, and the release finds none.
fn press(app: &mut Headless, pos: Pos) {
    let at = app.screen().layout(&cell(pos)).unwrap().unwrap().bounds;
    let (layer, on) = layer_at(app, at.center());
    app.long_press_at(&layer, on).unwrap();
    app.press_at(&layer, on)
        .unwrap_or_else(|e| panic!("released on {pos:?}: {e}"));
}

/// The layer over the cells there, and where on it that is.
fn layer_at(app: &Headless, at: Point<Points>) -> (String, Point<Points>) {
    let layers = LAYERS.lock().unwrap().clone();
    let (layer, on) = layers
        .iter()
        .rev()
        .find_map(|id| {
            let layer = format!("view:{id}");
            let bounds = app.screen().layout(&layer).ok()??.bounds;
            bounds.contains(&at).then(|| (layer, at - bounds.origin))
        })
        .expect("the layer over the cells");
    (layer, point(on.x, on.y))
}

fn keys(app: &mut Headless, keys: &str) {
    for key in keys.chars() {
        app.press_key(&key.to_string()).unwrap();
    }
}

fn empty() -> (Grid, MeasureFacts) {
    (Grid::new(3, 5), MeasureFacts::new(Vec::new(), true, true))
}

/// The first number makes New table into Your numbers, and a name or a
/// number in a new group changes What we know: each draws the page again.
/// Kept as the button went down, they took the cell from under the press.
#[test]
fn a_press_right_after_typing_picks_the_cell_pressed() {
    let (grid, facts) = empty();
    explored(grid, facts, |app| {
        for (pos, typed) in [
            (Pos::new(1, 1), "12"),
            (Pos::new(1, 2), "34"),
            (Pos::new(2, 2), "56"),
            (Pos::new(1, 3), "78"),
        ] {
            press(app, pos);
            keys(app, typed);
            assert_eq!((now().0.active, now().1), (pos, typed.into()));
        }
        // A group's name, then a number under another; a row's name, then
        // a group's.
        for (pos, typed) in [
            (Pos::new(0, 1), "abc"),
            (Pos::new(3, 1), "91"),
            (Pos::new(2, 0), "xy"),
            (Pos::new(0, 2), "de"),
            (Pos::new(4, 2), "6"),
        ] {
            press(app, pos);
            keys(app, typed);
            assert_eq!((now().0.active, now().1), (pos, typed.into()));
        }
        let (grid, _, facts) = now();
        assert_eq!(grid.groups, ["abc", "de", "Group 3"]);
        assert_eq!(grid.text(Pos::new(2, 0)), "xy");
        assert_eq!(grid.text(Pos::new(1, 1)), "12");
        assert_eq!(grid.text(Pos::new(3, 1)), "91");
        assert_eq!(facts.groups.value, ["abc", "de", "Group 3"]);
    });
}

/// Pressed elsewhere before an input method has ended, what it composed is
/// kept in its own cell, and the cell pressed is picked.
#[test]
fn a_press_while_composing_keeps_what_was_composed() {
    let (grid, facts) = empty();
    explored(grid, facts, |app| {
        let (name, pos) = (Pos::new(0, 2), Pos::new(1, 1));
        press(app, name);
        app.compose("id:measure-cell-box", "安").unwrap();
        assert_eq!(now().1, "");
        press(app, pos);
        keys(app, "12");
        let (grid, typed, _) = now();
        assert_eq!((grid.active, typed.as_str()), (pos, "12"));
        assert_eq!(grid.groups, ["Group 1", "安", "Group 3"]);
        press(app, Pos::new(2, 1));
        assert_eq!(now().0.text(pos), "12");
    });
}

/// A group's new name and a number typed right after it are two changes:
/// what is compared follows the name at once, and each is undone alone.
#[test]
fn a_name_and_the_number_after_it_are_undone_one_by_one() {
    let mut grid = Grid::new(2, 5);
    let before = grid.clone();
    grid.paste("\tVehicle\tR1881\r\nExp 1\t5.2\t39.0\r\nExp 2\t2.3\t17.8\r\nExp 3\t3.3\t30.3\r\n");
    let mut facts = MeasureFacts::new(Vec::new(), true, true);
    spec::follow(&mut facts, &before, &grid);
    let why = "below what the kit measures".to_string();
    super::kept::leave_out(&mut facts, &mut grid, Pos::new(2, 1), why);
    spec::follow(&mut facts, &before, &grid);
    facts.one_row_is = Some(Known {
        value: OneRowIs::Experiment,
        from: QuickFrom::Told,
    });
    facts.control = Some(Known {
        value: "R1881".into(),
        from: QuickFrom::Told,
    });
    explored(grid, facts, |app| {
        let as_shown = |group: &str, value: &str| {
            let (grid, typed, facts) = now();
            assert_eq!(typed, "");
            assert_eq!(grid.groups, [group, "R1881"]);
            assert_eq!(grid.text(Pos::new(4, 1)), value);
            assert_eq!(facts.groups.value, [group, "R1881"]);
            assert_eq!(facts.control.unwrap().value, "R1881");
            assert_eq!(facts.left_out[0].group, group);
        };
        as_shown("Vehicle", "");
        press(app, Pos::new(0, 1));
        keys(app, "dmso");
        // A result worked out before the name is kept has it all too.
        let asked = ASKED.lock().unwrap().clone().unwrap();
        assert_eq!(asked.groups, ["dmso", "R1881"]);
        assert_eq!(asked.control.as_deref(), Some("R1881"));
        assert_eq!(asked.left_out[0].group, "dmso");
        press(app, Pos::new(4, 1));
        as_shown("dmso", "");
        keys(app, "3.1");
        press(app, Pos::new(4, 2));
        as_shown("dmso", "3.1");
        app.press_key("mod+z").unwrap();
        as_shown("dmso", "");
        app.press_key("mod+z").unwrap();
        as_shown("Vehicle", "");
        app.press_key("shift+mod+z").unwrap();
        as_shown("dmso", "");
    });
}

/// Two clicks on the cell being typed in open what is typed, to change part
/// of it: the arrows move in it, and Escape puts back what was there.
#[test]
fn two_clicks_on_the_cell_being_typed_in_open_its_text() {
    let (grid, facts) = empty();
    explored(grid, facts, |app| {
        let pos = Pos::new(1, 2);
        press(app, pos);
        keys(app, "12");
        app.wait(Duration::from_millis(700)).unwrap();
        app.press(&cell(pos)).unwrap();
        app.press(&cell(pos)).unwrap();
        app.press_key("left").unwrap();
        assert_eq!((now().0.active, now().1), (pos, "12".into()));
        app.press_key("3").unwrap();
        app.press_key("escape").unwrap();
        assert_eq!((now().0.text(pos), now().1.as_str()), ("", ""));
    });
}

/// A name is kept as the keyboard goes elsewhere, and the page drawn again
/// by it leaves the keyboard there. Back on a cell, typing replaces.
#[test]
fn the_keyboard_stays_where_it_went() {
    let (grid, facts) = empty();
    explored(grid, facts, |app| {
        let pos = Pos::new(1, 1);
        press(app, pos);
        keys(app, "12");
        app.type_text("id:elsewhere", "").unwrap();
        keys(app, "a");
        press(app, pos);
        keys(app, "34");
        assert_eq!(now().1, "34");
        press(app, Pos::new(0, 1));
        keys(app, "dm");
        app.type_text("id:elsewhere", "").unwrap();
        keys(app, "bc");
        let (grid, typed, facts) = now();
        assert_eq!((grid.text(pos), typed.as_str()), ("34", ""));
        assert_eq!(facts.groups.value, ["dm"]);
        assert_eq!(*ELSEWHERE.lock().unwrap(), "abc");
    });
}

/// A column widens as a long text is typed in it, not at the press that
/// keeps it: no cell moves from under the pointer, and the second of two
/// clicks finds the cell where the first did.
#[test]
fn a_column_widens_as_it_is_typed_in_and_a_press_moves_nothing() {
    let (mut grid, facts) = empty();
    grid.paste("\tA\tB\tC\nExp 1\t1.5\t2.5\t3.5\n");
    explored(grid, facts, |app| {
        let pos = Pos::new(1, 2);
        let place = |app: &Headless| {
            let at = app.screen().layout(&cell(pos)).unwrap().unwrap().bounds;
            (at.origin.x.0, at.center())
        };
        let (mut before, _) = place(app);
        for (at, long) in [
            (Pos::new(0, 1), "knockdownwithr1881foraday"),
            (Pos::new(1, 1), "1234567890.123456789012345678901"),
        ] {
            press(app, at);
            // Each key goes to the box as its column widens.
            keys(app, long);
            assert_eq!((now().0.active, now().1.as_str()), (at, long));
            let (wide, _) = place(app);
            assert!(wide > before + 20.0, "{long}: from {before} to {wide}");
            press(app, pos);
            assert_eq!(place(app).0, wide, "{long}: at the press");
            assert_eq!((now().0.active, now().0.text(at)), (pos, long));
            before = wide;
        }
        // Shorter again, and opened by two clicks.
        press(app, Pos::new(1, 1));
        keys(app, "7");
        app.wait(Duration::from_millis(700)).unwrap();
        let (narrow, there) = place(app);
        assert!(narrow < before, "from {before} to {narrow}");
        for _ in 0..2 {
            let (layer, on) = layer_at(app, there);
            app.press_at(&layer, on).unwrap();
        }
        assert_eq!(place(app).0, narrow);
        assert_eq!((now().0.active, now().1), (pos, "2.5".into()));
        // An input method goes on in a column that has just widened.
        let name = Pos::new(0, 3);
        press(app, name);
        app.type_text("id:measure-cell-box", "安慰剂对照组处理二十四小时")
            .unwrap();
        app.compose("id:measure-cell-box", "后").unwrap();
        press(app, pos);
        assert_eq!(now().0.text(name), "安慰剂对照组处理二十四小时后");
    });
}

const TWO_FACTORS: &str = "Treatment\tVehicle\tVehicle\tVehicle\tR1881\tR1881\tR1881\nCell line\tA\tB\tC\tA\tB\tC\nLNCaP\t1.0\t1.2\tn.d.\t2.1\t2.4\t2.2\nPC-3\t1.1\t1.0\t1.3\t1.2\t1.1\t1.4\n";

fn two_factors(table: &str) -> (Grid, MeasureFacts) {
    let (mut grid, mut facts) = empty();
    let before = grid.clone();
    grid.paste(table);
    spec::follow(&mut facts, &before, &grid);
    facts.two_way.as_mut().unwrap().repeat_is = Some(Known::told(sandhill_proto::RepeatIs::Sample));
    (grid, facts)
}

/// What we know's Table leads from two things varied to X and Y and back as
/// often as one likes: with a result there are no cards to pick from.
#[test]
fn two_things_varied_can_be_left_and_picked_again_in_what_we_know() {
    use super::layouts::{self, Layout};
    let (grid, mut facts) = empty();
    layouts::pick(&mut facts, &grid, Layout::TwoWay);
    let before = layouts::start(Layout::TwoWay);
    let mut grid = before.clone();
    grid.go(Pos::new(0, 0));
    grid.paste(made_up::DOCETAXEL);
    spec::follow(&mut facts, &before, &grid);
    facts.two_way.as_mut().unwrap().repeat_is = Some(Known::told(sandhill_proto::RepeatIs::Sample));
    explored(grid, facts, |app| {
        let asked = || ASKED.lock().unwrap().clone();
        let two_way = asked();
        assert!(two_way.is_some(), "{:?}", spec::waiting(&now().2, &now().0));
        app.press("text:Table").unwrap();
        // It was Groups side by side when it was new; the others it is not.
        for id in ["several", "survival", "counts"] {
            let id = format!("id:fact-layout-{id}");
            assert!(app.press(&id).is_err(), "{id} is offered");
        }
        app.press("id:fact-layout-xy").unwrap();
        assert_eq!(layouts::of(&now().2), Layout::Xy);
        app.press("id:fact-layout-two-way").unwrap();
        assert_eq!(asked(), two_way);
        app.press("id:fact-layout-xy").unwrap();
        assert_eq!(layouts::of(&now().2), Layout::Xy);
    });
}

/// Leave Out… on a table of two things varied leaves out that repeat, and
/// the test no longer waits for it.
#[test]
fn leave_out_leaves_out_the_repeat_that_is_picked() {
    let (grid, facts) = two_factors(TWO_FACTORS);
    explored(grid, facts, |app| {
        assert_eq!(*ASKED.lock().unwrap(), None);
        press(app, Pos::new(2, 3));
        app.press("id:measure-leave-ask").unwrap();
        app.wait_for_within("id:measure-leave-reason", Duration::from_secs(5))
            .unwrap();
        keys(app, "spill");
        app.press("id:measure-leave-out").unwrap();
        let asked = ASKED.lock().unwrap().clone().unwrap();
        assert_eq!(asked.left_out.len(), 1);
        let left = &asked.left_out[0];
        assert_eq!(left.group, "Vehicle · C");
        assert_eq!(left.reason, "spill");
        assert_eq!(
            left.at.as_ref().map(|at| (at.line, at.column)),
            Some((2, 3))
        );
    });
}

/// What an older Sandhill left out by names that three values share: the
/// page says that they are counted, and the person picks the one again.
#[test]
fn what_was_left_out_by_a_shared_name_is_asked_and_left_out_again() {
    let (mut grid, mut facts) = two_factors(&TWO_FACTORS.replace("n.d.", "9.9"));
    facts.unnamed = None;
    facts.left_out = vec![sandhill_proto::LeftOut {
        row: "LNCaP".into(),
        group: "Vehicle".into(),
        reason: "a spill".into(),
        ..Default::default()
    }];
    super::kept::open(&mut facts, &mut grid);
    explored(grid, facts, |app| {
        let left_out = || ASKED.lock().unwrap().clone().unwrap().left_out;
        assert!(left_out().is_empty());
        let said = app.screen().texts().join("\n");
        let counted = "3 values have that name: a result counts them all until you answer.";
        assert!(said.contains(counted), "{said}");
        press(app, Pos::new(2, 3));
        app.press("id:measure-settle-out").unwrap();
        let left = left_out();
        assert_eq!(left.len(), 1);
        assert_eq!(
            (left[0].row.as_str(), left[0].reason.as_str()),
            ("LNCaP", "a spill")
        );
        assert_eq!(left[0].at.as_ref().unwrap().text, "9.9");
        assert!(!app.screen().texts().join("\n").contains(counted));
    });
}

/// One that went with its column and was pasted back, under another name:
/// the button is for that value, whichever cell is picked.
#[test]
fn a_value_left_out_that_is_back_is_asked_about_by_its_cell() {
    let (mut grid, mut facts) = empty();
    let change = |grid: &mut Grid, facts: &mut MeasureFacts, table: &str| {
        let before = grid.clone();
        grid.go(Pos::new(0, 0));
        grid.paste(table);
        spec::follow(facts, &before, grid);
    };
    let psa = "\tVehicle\tR1881\nExp 1\t5.2\t39.0\nExp 2\t9.9\t17.8\nExp 3\t3.3\t30.3\n";
    change(&mut grid, &mut facts, psa);
    facts.one_row_is = Some(Known::told(sandhill_proto::OneRowIs::Sample));
    let spill = "a spill".to_string();
    assert!(super::kept::leave_out(
        &mut facts,
        &mut grid,
        Pos::new(2, 1),
        spill
    ));
    let before = grid.clone();
    spec::follow(&mut facts, &before, &grid);
    let without = "\tR1881\t\nExp 1\t39.0\t\nExp 2\t17.8\t\nExp 3\t30.3\t\n";
    change(&mut grid, &mut facts, without);
    change(&mut grid, &mut facts, &psa.replace("Vehicle", "Saline"));
    explored(grid, facts, |app| {
        let left_out = || ASKED.lock().unwrap().clone().unwrap().left_out;
        assert!(left_out().is_empty());
        let asks = "9.9 (Exp 2, Saline) may be a value that was left out (a spill) and is back in the table: a result counts it until you answer. Leave it out again, or count it.";
        assert!(app.shows(asks), "{:?}", app.screen().texts());
        press(app, Pos::new(1, 2));
        assert!(app.shows("Leave Out 9.9 (Exp 2, Saline)"));
        app.press("id:measure-settle-out").unwrap();
        let left = left_out();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].at.as_ref().unwrap().text, "9.9");
        assert!(!app.shows(asks));
    });
}

/// A control that the table has no more: the page says which group takes its
/// place. Once a group has its name it is the control, and stays it while
/// another name is typed over that.
#[test]
fn a_control_that_is_gone_is_said_and_one_named_anew_is_followed() {
    let (mut grid, mut facts) = empty();
    let before = grid.clone();
    grid.paste("\tVehicle\tR1881\tEnza\nExp 1\t5.2\t39.0\t12.4\nExp 2\t9.9\t17.8\t5.9\n");
    spec::follow(&mut facts, &before, &grid);
    facts.one_row_is = Some(Known::told(sandhill_proto::OneRowIs::Sample));
    facts.control = Some(Known::told("dht".into()));
    explored(grid, facts, |app| {
        let gone = "dht is not in the table any more: the others are compared with Vehicle until you choose another in What we know.";
        let control = || ASKED.lock().unwrap().clone().unwrap().control.unwrap();
        let said = app.screen().texts().join("\n");
        assert!(said.contains(gone), "{said}");
        assert_eq!(control(), "Vehicle");
        press(app, Pos::new(0, 2));
        keys(app, "dht");
        app.press_key("enter").unwrap();
        assert_eq!(control(), "dht");
        assert!(!app.screen().texts().join("\n").contains(gone));
        press(app, Pos::new(0, 2));
        keys(app, "dhea");
        assert_eq!(control(), "dhea");
        app.press_key("enter").unwrap();
        assert_eq!(now().2.control, Some(Known::told("dhea".into())));
    });
}

/// Nothing is still needed in What we know of a table that can be worked
/// out, whatever its layout: not a name for its values, nor what the repeats
/// of single values are.
#[test]
fn nothing_is_still_needed_once_a_result_can_be_worked_out() {
    let once = "Dose\tViability\n0.1\t98\n1\t90\n3\t71\n10\t42\n30\t18\n100\t9\n";
    let tables = super::layouts_tests::TABLES.into_iter();
    for (name, table) in tables.chain([("ONE VALUE EACH", once)]) {
        let (_, mut facts) = empty();
        let mut grid = Grid::new(3, 5);
        grid.paste(table);
        spec::follow(&mut facts, &Grid::new(3, 5), &grid);
        // What it asks, answered.
        facts.numbers = facts.numbers.map(|k| Known::told(k.value));
        facts.one_row_is = facts.one_row_is.map(|k| Known::told(k.value));
        if let Some(x) = facts.xy.as_mut() {
            x.repeat_is = x.repeat_is.take().map(|k| Known::told(k.value));
        }
        if let Some(t) = facts.two_way.as_mut() {
            t.repeat_is = t.repeat_is.take().map(|k| Known::told(k.value));
        }
        if let Some(s) = facts.survival.as_mut() {
            s.event_value = Some(Known::told("1".into()));
        }
        if let Some(c) = facts.counts.as_mut() {
            c.each_is = Some(Known::told(sandhill_proto::CountIs::Person));
        }
        let waits = spec::waiting(&facts, &grid);
        assert_eq!(waits, None, "{name}");
        let named = facts.survival.is_some() || facts.counts.is_some();
        explored(grid, facts, |app| {
            let screen = app.screen();
            let shown = screen.texts();
            assert!(!shown.contains(&"Still needed"), "{name}: {shown:?}");
            assert_eq!(shown.contains(&"Not named"), !named, "{name}: {shown:?}");
        });
    }
    // What the table does wait for is still said.
    let (mut grid, mut facts) = empty();
    grid.paste("\tA\n\t5\n\t6\n");
    spec::follow(&mut facts, &Grid::new(3, 5), &grid);
    facts.one_row_is = None;
    explored(grid, facts, |app| {
        assert!(app.screen().texts().contains(&"Still needed"));
    });
    // So are the rows' names of two things varied with nothing typed, which
    // read "Rows: " and nothing after it.
    let layout = super::layouts::Layout::TwoWay;
    let (grid, mut facts) = (super::layouts::start(layout), empty().1);
    super::layouts::pick(&mut facts, &grid, layout);
    spec::follow(&mut facts, &Grid::new(3, 5), &grid);
    explored(grid, facts, |app| {
        let screen = app.screen();
        let shown = screen.texts();
        let rows = shown.iter().position(|t| *t == "Rows").unwrap();
        assert_eq!(shown[rows + 1], "Still needed", "{shown:?}");
        assert!(shown.contains(&"Columns: Group A, Group B"), "{shown:?}");
    });
}

/// What we know names a control only where the others are compared with it:
/// else it says what is compared, and its row offers no group to pick.
#[test]
fn no_group_is_named_the_control_where_none_is() {
    use sandhill_proto::{CompareWith, Inside};
    let choose = "Choose what is compared in Change…, beside the test.";
    for (table, compare, inside, what) in [
        (made_up::PSA, CompareWith::Control, Inside::Rows, "Vehicle"),
        (
            made_up::PSA,
            CompareWith::EveryPair,
            Inside::Rows,
            "Every pair of groups",
        ),
        (
            made_up::PSA,
            CompareWith::Pairs,
            Inside::Rows,
            "R1881 + Enza with R1881",
        ),
        (
            made_up::VIABLE,
            CompareWith::Control,
            Inside::Main,
            "Vehicle",
        ),
        (
            made_up::VIABLE,
            CompareWith::EveryPair,
            Inside::Rows,
            "Every pair of treatments",
        ),
        (
            made_up::VIABLE,
            CompareWith::EveryPair,
            Inside::Cells,
            "Every place with every other",
        ),
        (
            made_up::VIABLE,
            CompareWith::Pairs,
            Inside::Rows,
            "R1881 + Enza with R1881",
        ),
        (
            made_up::CYTOKINES,
            CompareWith::Control,
            Inside::Rows,
            "Vehicle",
        ),
        (
            made_up::CYTOKINES,
            CompareWith::EveryPair,
            Inside::Rows,
            "Every pair of groups",
        ),
        (
            made_up::CYTOKINES,
            CompareWith::Pairs,
            Inside::Rows,
            "LPS + Dex with LPS",
        ),
    ] {
        let (grid, mut facts) = made_up::answered(table, "table");
        let groups = &facts.groups.value;
        facts.pairs = vec![[groups[1].clone(), groups[2].clone()]];
        facts.compare = compare;
        if let Some(two) = facts.two_way.as_mut() {
            two.inside = inside;
        }
        let vehicle = groups[0].clone();
        explored(grid, facts, |app| {
            let control = compare == CompareWith::Control;
            let label = if control { "Compare with" } else { "Compare" };
            let count = |app: &Headless, text: &str| {
                let said = app.screen().texts();
                said.iter().filter(|t| **t == text).count()
            };
            assert_eq!(count(app, "Compare with"), usize::from(control), "{what}");
            assert!(count(app, what) > 0, "{what}: {:?}", app.screen().texts());
            let named = count(app, &vehicle);
            app.press(&format!("text:{label}")).unwrap();
            assert_eq!(count(app, choose), usize::from(!control), "{what}");
            assert_eq!(count(app, &vehicle) > named, control, "{what}");
        });
    }
}

/// Counts of more than two rows and two columns have no control either: each
/// pair of three rows is compared, and two rows by the one test.
#[test]
fn larger_counts_name_no_row_the_control() {
    let wide = "\tGrew\tStable\tShrank\nVehicle\t9\t5\t2\nEnza\t3\t6\t7\n";
    for (table, three, what) in [
        (made_up::STAGES, None, Some("Every pair of stages")),
        (
            made_up::STAGES,
            Some("all"),
            Some("The 3 stages together, by one test"),
        ),
        (wide, None, None),
    ] {
        let (grid, mut facts) = made_up::answered(table, "stages");
        facts.counts.as_mut().unwrap().three = three.map(String::from);
        explored(grid, facts, |app| {
            let shows = |app: &Headless, text: &str| app.screen().texts().contains(&text);
            assert!(!shows(app, "Compare with"), "{what:?}");
            assert_eq!(shows(app, "Compare"), what.is_some(), "{what:?}");
            let Some(what) = what else { return };
            assert!(shows(app, what), "{what}: {:?}", app.screen().texts());
            app.press("text:Compare").unwrap();
            assert!(shows(
                app,
                "Choose what is compared in Change…, beside the test."
            ));
        });
    }
}

/// Another control picked in What we know of a table of counts is the row
/// that R compares with, and the result shown is worked out again.
#[test]
fn another_control_of_counts_is_compared_with() {
    let (grid, facts) = made_up::answered(made_up::CETUXIMAB, "cetuximab");
    let spec = *facts.drawn.clone().unwrap();
    let made = Outcome::from_reply(
        spec,
        (facts.clone(), grid.clone()),
        0,
        &made_up::cetuximab_reply(),
    )
    .unwrap();
    explored_with(grid, facts, Some(made), |app| {
        assert!(!*BEHIND.lock().unwrap());
        app.press("text:Compare with").unwrap();
        app.press("text:KRAS mutant >> nth=0").unwrap();
        let counts = ASKED.lock().unwrap().clone().unwrap().counts.unwrap();
        assert_eq!(counts.control.as_deref(), Some("KRAS mutant"));
        assert!(*BEHIND.lock().unwrap());
    });
}
