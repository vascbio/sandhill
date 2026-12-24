//! The map's tab on a screen without a graphics card, with made-up human
//! blood cells and a session that does what each test says: picking a gene,
//! and what the map shows and says while its session is busy, slow, has
//! ended, or changed the object. The dots are checked as they are given to
//! the graphics card.

use std::{
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant},
};

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, TouchAction, TouchPointer};
use sandhill_proto::CellMapMatrix;

use super::{Source, checks, made_up::MadeUp, ui};
use crate::{panes::side::action, workbench::Workbench};

const CELLS: usize = 2_638;
const LIMIT: Duration = Duration::from_secs(20);

/// The map's pane, buttons that act for the session, and one line with
/// what the graphics card was given.
#[component]
fn Pane() -> impl IntoElement {
    let wb = Workbench::new("local".into());
    let made = Rc::new(MadeUp::new(CELLS));
    let maps = wb.side.data.maps.clone();
    maps.open(&wb, Source::MadeUp(made.clone()), vec!["pbmc".into()], None);
    let map = maps.active_map().expect("the map's tab");
    let act = |id: &str, act: Rc<dyn Fn(&MadeUp)>, run: bool| {
        let (wb, map, made) = (wb.clone(), map.clone(), made.clone());
        action("·").test_id(id).on_press(move || {
            act(&made);
            if run {
                map.look_again(&wb, false)
            }
        })
    };
    let set = |id: &str, to: fn(&MadeUp), run: bool| act(id, Rc::new(to), run);
    // The next code sent, or the last, ends as a run in the Console does.
    let ended = |id: &str, status: &'static str| {
        let (wb, made) = (wb.clone(), made.clone());
        action("·").test_id(id).on_press(move || {
            let sent = made.sent.borrow().len();
            for run in [sent, sent + 1] {
                (wb.side.data.maps).run_ended(&wb, &format!("run {run}"), status);
            }
        })
    };
    let (ends, counts) = (map.clone(), (wb.clone(), map.clone()));
    let other = (wb.clone(), map.clone());
    let closer = map.clone();
    let session = view()
        .flex_row()
        .flex_none()
        .child(set("busy", |m| m.busy.set(true), false))
        .child(set("free", |m| m.busy.set(false), true))
        .child(set(
            "slow",
            |m| m.takes.set(Duration::from_millis(900)),
            false,
        ))
        .child(set(
            "run-values",
            |m| {
                m.removed.set(false);
                m.values.set(m.values.get() + 1)
            },
            true,
        ))
        .child(set("run-removed", |m| m.removed.set(true), true))
        .child(set(
            "run-layout",
            |m| m.layout.set(m.layout.get() + 1),
            true,
        ))
        .child(set(
            "run-without",
            |m| *m.without.borrow_mut() = vec!["CD3E".into(), "cell_type".into()],
            true,
        ))
        .child(set("unheard-free", |m| m.busy.set(false), false))
        .child(
            action("·")
                .test_id("other-embedding")
                .on_press(move || other.1.set_embedding(&other.0, "X_pca".into(), [1, 2])),
        )
        .child(set("run-names", |m| m.names.set(m.names.get() + 1), true))
        // What a run does before the map hears that it finished.
        .child(set(
            "layout-unheard",
            |m| m.layout.set(m.layout.get() + 1),
            false,
        ))
        .child(set(
            "names-unheard",
            |m| m.names.set(m.names.get() + 1),
            false,
        ))
        .child(set("removed-unheard", |m| m.removed.set(true), false))
        .child(set(
            "values-unheard",
            |m| m.values.set(m.values.get() + 1),
            false,
        ))
        .child(set("bare", |m| m.bare.set(true), false))
        .child(ended("ran-ok", "ok"))
        .child(ended("ran-error", "error"))
        .child(set("shared", |m| m.shared.set(true), true))
        .child(set(
            "in-use",
            |m| m.variables.borrow_mut().push("mine".into()),
            false,
        ))
        .child(set(
            "a-file",
            |m| m.files.borrow_mut().push("Picked_Cells.txt".into()),
            false,
        ))
        .child(action("·").test_id("map-closer").on_press(move || {
            let (w, h) = closer.0.canvas.get_untracked();
            closer.zoom(4.0, (w / 2.0, h / 2.0))
        }))
        .child(
            action("·")
                .test_id("end")
                .on_press(move || ends.session_ended()),
        )
        .child(action("·").test_id("counts").on_press(move || {
            let name = "counts".into();
            counts
                .1
                .set_matrix(&counts.0, CellMapMatrix::Layer { name })
        }));
    let seen = map.clone();
    let state = map.clone();
    let (sent, sends) = (made.clone(), map.clone());
    let place = map.clone();
    view()
        .size_full()
        .child(session)
        .child(dynamic(move || {
            sends.0.picking.sending.get();
            sends.0.picking.figure.get();
            text(sent_said(&sent)).number_of_lines(1)
        }))
        .child(dynamic(move || {
            let (_, v) = place.fitted(true)?;
            let (w, h) = place.0.canvas.get();
            Some(text(format!("at {} {} {} {w} {h}", v.cx, v.cy, v.scale)))
        }))
        .child(dynamic(move || {
            seen.0.drawn.get();
            text(seen.0.scene.given())
        }))
        .child(dynamic(move || {
            state.0.drawn.get();
            state.0.written.get();
            state.0.genes.get();
            state.0.note.get();
            state.0.trouble.get();
            state.0.pending.get();
            state.0.view.get();
            state.0.canvas.get();
            state.0.hidden.get();
            state.0.picking.lasso.get();
            state.0.picking.pick.get();
            state.0.picking.said.get();
            text(checks::state(&state)).number_of_lines(1)
        }))
        .child(ui::pane(&wb, &map))
}

/// What the session was sent.
fn sent_said(made: &MadeUp) -> String {
    let sent = made.sent.borrow();
    let last = sent.last().map(|s| {
        let file = s.file.as_ref().map(|f| (&f.path, f.lines));
        format!("{} {} {file:?} {}", s.name, s.replace, s.code)
    });
    format!("sent {} {}", sent.len(), last.unwrap_or_default())
}

fn start() -> Headless {
    static RUNTIME: std::sync::Once = std::sync::Once::new();
    RUNTIME.call_once(|| crate::daemon::init_runtime().unwrap());
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Pane>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    config.viewport = nsh_core::geometry::size(px(1000.0), px(900.0));
    let mut app = Headless::start(config).unwrap();
    until(&mut app, "the first picture", |said| {
        said.contains("Coloured by cell_type · 2,638 cells · UMAP 1 and 2")
    });
    until(&mut app, "the genes", |said| {
        said.contains("Genes from raw") && said.contains("genes 12")
    });
    app
}

fn texts(app: &Headless) -> String {
    app.screen().texts().join("|")
}

/// Waits until the screen's words satisfy `done`, and gives them.
#[track_caller]
fn until(app: &mut Headless, what: &str, done: impl Fn(&str) -> bool) -> String {
    let started = Instant::now();
    loop {
        let said = texts(app);
        if done(&said) {
            return said;
        }
        assert!(started.elapsed() < LIMIT, "no {what}: {said}");
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

fn has(app: &Headless, id: &str) -> bool {
    app.screen().matches(&format!("id:{id}")).unwrap()
}

/// Waits until the screen has what the id names.
#[track_caller]
fn appears(app: &mut Headless, id: &str) {
    let started = Instant::now();
    while !has(app, id) {
        assert!(started.elapsed() < LIMIT, "no {id}: {}", texts(app));
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

/// What the graphics card was given: the dots, and those past the low end
/// of their scale.
fn given(app: &Headless) -> String {
    let all = texts(app);
    let from = all.find("given ").expect("the dots");
    all[from..].split('|').next().unwrap().to_string()
}

/// The place on the map's view of each made-up cell, found without the
/// map's own arithmetic from the middle and the scale it says.
fn places(app: &Headless) -> Vec<Option<(f64, f64)>> {
    let all = texts(app);
    let from = all.find("|at ").expect("where the map is") + 4;
    let said = all[from..].split('|').next().unwrap();
    let n: Vec<f64> = said.split(' ').map(|n| n.parse().unwrap()).collect();
    let bytes = MadeUp::new(CELLS).now().points("X_umap", [1, 2]);
    let numbers: Vec<f64> = (bytes.as_chunks::<4>().0.iter())
        .map(|b| f64::from(f32::from_le_bytes(*b)))
        .collect();
    (numbers.as_chunks::<2>().0.iter())
        .map(|[x, y]| {
            (x.is_finite() && y.is_finite()).then(|| {
                (
                    n[3] / 2.0 + (x - n[0]) * n[2],
                    n[4] / 2.0 - (y - n[1]) * n[2],
                )
            })
        })
        .collect()
}

/// The cells whose middles are in a box of the view.
fn in_box(places: &[Option<(f64, f64)>], [x0, y0, x1, y1]: [f64; 4]) -> BTreeSet<usize> {
    let inside = |p: &Option<(f64, f64)>| {
        p.is_some_and(|(x, y)| (x0..=x1).contains(&x) && (y0..=y1).contains(&y))
    };
    (0..places.len()).filter(|i| inside(&places[*i])).collect()
}

/// Drags the pointer over the map along `corners`, a few points at a time,
/// with `keys` held.
fn drag(app: &mut Headless, corners: &[(f64, f64)], keys: &str) {
    let at = |(x, y): (f64, f64)| point(px(x as f32), px(y as f32));
    let mut actions = vec![TouchAction::Down {
        target: "id:cell-map-view".into(),
        position: Some(at(corners[0])),
    }];
    for pair in corners.windows(2) {
        for k in 1..=12 {
            let share = f64::from(k) / 12.0;
            let along = |a: f64, b: f64| a + (b - a) * share;
            let position = at((along(pair[0].0, pair[1].0), along(pair[0].1, pair[1].1)));
            actions.push(TouchAction::Move { position });
        }
    }
    actions.push(TouchAction::Up);
    if !keys.is_empty() {
        app.hold_keys(keys, true).unwrap();
    }
    app.touch(&[TouchPointer::new(1, actions)]).unwrap();
    if !keys.is_empty() {
        app.hold_keys(keys, false).unwrap();
    }
}

fn drag_box(app: &mut Headless, [x0, y0, x1, y1]: [f64; 4], keys: &str) {
    drag(
        app,
        &[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)],
        keys,
    );
}

/// Waits until the footer says that `cells` are picked, and the others are
/// drawn dimmed.
#[track_caller]
fn picked(app: &mut Headless, cells: usize) -> String {
    let words = format!("{} of 2,638 cells picked", grouped(cells));
    let dimmed = format!(", {} dimmed|", 2_633 - cells);
    until(app, &words, |s| {
        s.contains(&words) && (s.contains(&dimmed) || (cells == 2_633 && !s.contains("dimmed")))
    })
}

fn grouped(n: usize) -> String {
    crate::images::mix::grouped(n as u64)
}

#[track_caller]
fn none_picked(app: &mut Headless) -> String {
    until(app, "no pick", |s| {
        !s.contains("cells picked") && s.contains("picked 0;") && !s.contains("dimmed")
    })
}

/// The names of cells, as Copy Names should give them.
fn names_of(cells: &BTreeSet<usize>, made: &MadeUp) -> String {
    let names: Vec<String> = serde_json::from_slice(&made.now().names()).unwrap();
    cells.iter().map(|c| names[*c].clone() + "\n").collect()
}

fn find(app: &mut Headless, letters: &str) {
    app.clear("id:cell-map-find").unwrap();
    app.type_text("id:cell-map-find", letters).unwrap();
}

/// Types a gene's name and presses Enter.
fn colour_by(app: &mut Headless, gene: &str) {
    find(app, gene);
    app.submit("id:cell-map-find").unwrap();
}

/// How many of the made-up cells have any of a gene, counted from its
/// values without the map.
fn with_any(gene: &str) -> u64 {
    let colouring = super::Colouring::Gene {
        name: gene.into(),
        nth: None,
        matrix: CellMapMatrix::Raw,
    };
    let (_, bytes) = MadeUp::new(CELLS).now().values(&colouring).unwrap();
    let numbers = bytes.as_chunks::<8>().0;
    let above = numbers.iter().filter(|n| f64::from_le_bytes(**n) > 0.0);
    above.count() as u64
}

#[test]
fn a_gene_typed_into_the_panel_colours_only_the_cells_that_have_it() {
    let mut app = start();
    // Its letters list it, in any case; Enter colours by it.
    find(&mut app, "ppb");
    assert!(has(&app, "cell-map-gene-PPBP") && !has(&app, "cell-map-gene-CD3E"));
    assert!(!has(&app, "cell-map-column-cell_type"));
    app.submit("id:cell-map-find").unwrap();
    let said = until(&mut app, "PPBP", |said| {
        said.contains("Coloured by PPBP in raw · 2,638 cells")
    });
    // The platelets alone (five cells have no position), on the panel and on the map: with so few of
    // them both percentiles are 0.
    let platelets = with_any("PPBP");
    assert!((1..26).contains(&platelets));
    assert!(
        said.contains(&format!("In {platelets} of 2,638 cells")),
        "{said}"
    );
    assert!(
        said.contains("Lowest to highest") && said.contains("From raw"),
        "{said}"
    );
    assert_eq!(
        given(&app),
        format!("given 2633 dots, {platelets} past the low end, 0 missing")
    );
    // The field is free for the next; the gene stays listed.
    assert!(has(&app, "cell-map-gene-PPBP") && has(&app, "cell-map-column-cell_type"));
    colour_by(&mut app, "lyz");
    let said = until(&mut app, "LYZ", |s| s.contains("Coloured by LYZ in raw"));
    assert!(said.contains("1st to 99th percentile"), "{said}");
    // A gene that no cell has: every cell faint, and said.
    colour_by(&mut app, "OR4F5");
    let said = until(&mut app, "OR4F5", |s| {
        s.contains("Coloured by OR4F5 in raw")
    });
    assert!(said.contains("0 in every cell") && said.contains("In 0 of 2,638 cells"));
    assert_eq!(
        given(&app),
        "given 2633 dots, 0 past the low end, 0 missing"
    );
    // Two genes share this name: each is its own row, neither is picked
    // for the other.
    find(&mut app, "tbce");
    until(&mut app, "both", |s| {
        s.contains("1 of 2") && s.contains("2 of 2")
    });
    colour_by(&mut app, "nothing like it");
    let said = until(&mut app, "the words", |s| s.contains("nothing like it"));
    assert!(said.contains("No column or gene in raw has nothing like it in its name"));
    assert!(
        said.contains("Coloured by OR4F5 in raw"),
        "nothing was picked: {said}"
    );
}

#[test]
fn a_gene_waits_for_a_busy_session_and_the_map_keeps_its_colours() {
    let mut app = start();
    colour_by(&mut app, "LYZ");
    until(&mut app, "LYZ", |s| s.contains("Coloured by LYZ in raw"));
    colour_by(&mut app, "CD3E");
    until(&mut app, "CD3E", |s| s.contains("Coloured by CD3E in raw"));
    let cd3e = given(&app);
    app.press("id:busy").unwrap();
    // Read since the last run: at once, whatever the session does.
    app.press("id:cell-map-gene-LYZ >> text:LYZ").unwrap();
    until(&mut app, "LYZ again", |s| {
        s.contains("Coloured by LYZ in raw")
    });
    app.press("id:cell-map-gene-CD3E >> text:CD3E").unwrap();
    until(&mut app, "CD3E again", |s| {
        s.contains("Coloured by CD3E in raw")
    });
    assert_eq!(given(&app), cd3e);
    // Not read yet: said, and the map stays what it says it is.
    colour_by(&mut app, "MS4A1");
    let waiting = "Waiting for the session to read MS4A1";
    let said = until(&mut app, "the wait", |s| s.contains(waiting));
    assert!(said.contains("Coloured by CD3E in raw"), "{said}");
    assert_eq!(given(&app), cd3e);
    // Taken back.
    app.press("id:cell-map-give-up").unwrap();
    until(&mut app, "no wait", |s| !s.contains(waiting));
    // Asked again, it comes when the run ends.
    colour_by(&mut app, "MS4A1");
    until(&mut app, "the wait", |s| s.contains(waiting));
    app.press("id:free").unwrap();
    let said = until(&mut app, "MS4A1", |s| {
        s.contains("Coloured by MS4A1 in raw")
    });
    assert!(!said.contains(waiting), "{said}");
    assert_ne!(given(&app), cd3e);
}

#[test]
fn colours_from_before_a_run_are_never_shown_as_new() {
    let mut app = start();
    colour_by(&mut app, "MS4A1");
    until(&mut app, "MS4A1", |s| {
        s.contains("Coloured by MS4A1 in raw")
    });
    // The run changed the values; reading them takes the session a while.
    app.press("id:slow").unwrap();
    let high = |said: &str| {
        let ends = said.split("1st to 99th percentile").next().unwrap();
        ends.rsplit('|').nth(1).unwrap().to_string()
    };
    let before = high(&texts(&app));
    app.press("id:run-values").unwrap();
    let old = "From before the last run. Reading it again…";
    let said = until(&mut app, "the note", |s| s.contains(old));
    assert_eq!(high(&said), before);
    let said = until(&mut app, "the new values", |s| !s.contains(old));
    let (before, now): (f64, f64) = (before.parse().unwrap(), high(&said).parse().unwrap());
    assert!((now - before / 2.0).abs() < 0.02, "{before} then {now}");
    // A run while the session is still at it, then its end: said both times.
    app.press("id:busy").unwrap();
    app.press("id:run-values").unwrap();
    until(&mut app, "the wait", |s| {
        s.contains("From before the last run. Waiting for the session")
    });
    app.press("id:end").unwrap();
    until(&mut app, "the end", |s| {
        s.contains("The session has ended. This is from before its last run")
    });
}

#[test]
fn after_the_session_ends_the_map_stays_as_it_is() {
    let mut app = start();
    colour_by(&mut app, "CD3E");
    until(&mut app, "CD3E", |s| s.contains("Coloured by CD3E in raw"));
    app.press("id:end").unwrap();
    until(&mut app, "the end", |s| s.contains("The session has ended"));
    let cd3e = given(&app);
    colour_by(&mut app, "MS4A1");
    let refused = "The session has ended, so MS4A1 can't be read";
    let said = until(&mut app, "the refusal", |s| s.contains(refused));
    assert!(said.contains("Coloured by CD3E in raw"), "{said}");
    assert_eq!(given(&app), cd3e);
    app.press("id:cell-map-give-up").unwrap();
    until(&mut app, "no refusal", |s| !s.contains(refused));
    // What was read before can still be looked at.
    app.press("id:cell-map-column-cell_type >> text:cell_type")
        .unwrap();
    until(&mut app, "cell_type", |s| {
        s.contains("Coloured by cell_type")
    });
}

#[test]
fn a_map_of_a_removed_object_says_so() {
    let mut app = start();
    colour_by(&mut app, "CD3E");
    until(&mut app, "CD3E", |s| s.contains("Coloured by CD3E in raw"));
    let cd3e = given(&app);
    app.press("id:run-removed").unwrap();
    let said = until(&mut app, "the note", |s| {
        s.contains("is no longer in the session. This is from before the last run")
            && s.contains("trouble true")
    });
    assert!(said.contains("Coloured by CD3E in raw"), "{said}");
    colour_by(&mut app, "MS4A1");
    let said = until(&mut app, "the refusal", |s| {
        s.contains("is no longer in the session, so MS4A1 can't be read")
    });
    assert!(said.contains("Coloured by CD3E in raw"), "{said}");
    assert_eq!(given(&app), cd3e);
    // Made again by a run, it is read again.
    app.press("id:run-values").unwrap();
    let said = until(&mut app, "MS4A1", |s| {
        s.contains("Coloured by MS4A1 in raw")
    });
    assert!(!said.contains("no longer"), "{said}");
    assert!(said.contains("trouble false"), "{said}");
}

#[test]
fn what_a_run_took_out_of_the_object_goes_from_the_map() {
    let mut app = start();
    colour_by(&mut app, "CD3E");
    until(&mut app, "CD3E", |s| s.contains("Coloured by CD3E in raw"));
    app.press("id:run-without").unwrap();
    let said = until(&mut app, "the words", |s| s.contains("CD3E is not in raw"));
    assert!(!said.contains("Coloured by"), "{said}");
    assert_eq!(
        given(&app),
        "given 2633 dots, 0 past the low end, 0 missing"
    );
    // Another gene is there as before.
    colour_by(&mut app, "LYZ");
    let said = until(&mut app, "LYZ", |s| s.contains("Coloured by LYZ in raw"));
    assert!(!said.contains("CD3E is not"), "{said}");
}

#[test]
fn another_matrix_colours_by_the_same_gene_from_there() {
    let mut app = start();
    colour_by(&mut app, "LYZ");
    until(&mut app, "LYZ", |s| s.contains("Coloured by LYZ in raw"));
    app.press("id:counts").unwrap();
    let said = until(&mut app, "its counts", |s| {
        s.contains("Coloured by LYZ in counts")
    });
    assert!(said.contains("Genes from counts") && said.contains("From counts"));
}

#[test]
fn names_are_written_on_the_map_and_stay_while_a_gene_colours_it() {
    let mut app = start();
    assert!(!has(&app, "cell-map-name-NK cells"));
    app.press("id:cell-map-labels").unwrap();
    until(&mut app, "8 names", |s| s.contains("labels 8"));
    let at = |app: &Headless, name: &str| {
        let id = format!("id:cell-map-name-{name}");
        app.screen().layout(&id).unwrap().unwrap().bounds.origin
    };
    let nk = at(&app, "NK cells");
    colour_by(&mut app, "NKG7");
    until(&mut app, "NKG7", |s| s.contains("Coloured by NKG7 in raw"));
    assert_eq!(at(&app, "NK cells"), nk);
    // The cells moved in a run: the names go with them.
    app.press("id:run-layout").unwrap();
    let started = Instant::now();
    while !has(&app, "cell-map-name-NK cells") || at(&app, "NK cells") == nk {
        assert!(started.elapsed() < LIMIT, "{}", texts(&app));
        app.wait(Duration::from_millis(20)).unwrap();
    }
    // A hidden value's name goes with its cells.
    app.press("id:cell-map-column-cell_type >> text:cell_type")
        .unwrap();
    until(&mut app, "cell_type", |s| {
        s.contains("Coloured by cell_type")
    });
    let legend = "id:cell-map-legend >> text:NK cells";
    app.press(legend).unwrap();
    app.wait_for_gone("id:cell-map-name-NK cells", LIMIT)
        .unwrap();
    app.press("id:cell-map-labels").unwrap();
    until(&mut app, "no names", |s| s.contains("labels 0"));
}

/// Two boxes on the map, the second over part of the first.
const LEFT: [f64; 4] = [60.0, 60.0, 260.0, 420.0];
const RIGHT: [f64; 4] = [200.0, 120.0, 420.0, 380.0];

#[test]
fn a_loop_picks_the_cells_in_it_and_shift_and_option_change_the_pick() {
    let mut app = start();
    let places = places(&app);
    let (left, right) = (in_box(&places, LEFT), in_box(&places, RIGHT));
    let both: BTreeSet<usize> = left.union(&right).copied().collect();
    assert!(left.len() > 100 && both.len() > left.len() + 100);
    assert!(both.len() < left.len() + right.len(), "they share cells");

    // Without the lasso or a key a drag moves the map.
    let before = texts(&app);
    drag(&mut app, &[(200.0, 200.0), (260.0, 240.0)], "");
    until(&mut app, "the map moved", |s| {
        let at = |s: &str| s.split("|at ").nth(1).map(|s| s[..40].to_string());
        at(s) != at(&before)
    });
    none_picked(&mut app);
    app.press("id:cell-map-fit").unwrap();
    until(&mut app, "the whole map", |s| s.contains("zoom 1.00"));

    app.press("id:cell-map-lasso").unwrap();
    until(&mut app, "the lasso", |s| s.contains("lasso true"));
    drag_box(&mut app, LEFT, "");
    picked(&mut app, left.len());
    // The lasso stays on: another loop picks anew, with ⇧ it adds, with ⌥
    // it takes away.
    drag_box(&mut app, RIGHT, "");
    picked(&mut app, right.len());
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, both.len());
    drag_box(&mut app, RIGHT, "alt");
    let only_left: BTreeSet<usize> = left.difference(&right).copied().collect();
    picked(&mut app, only_left.len());

    // Escape lets go of the pick, then puts the lasso away.
    app.press_key("Escape").unwrap();
    let said = none_picked(&mut app);
    assert!(said.contains("lasso true"), "{said}");
    app.press_key("Escape").unwrap();
    until(&mut app, "no lasso", |s| s.contains("lasso false"));

    // ⇧ held draws without the button.
    drag_box(&mut app, RIGHT, "shift");
    picked(&mut app, right.len());
    // Taking all away leaves none; a click is no loop and changes nothing.
    drag_box(&mut app, [10.0, 10.0, 15.0, 15.0], "shift");
    picked(&mut app, right.len());
    drag_box(&mut app, [20.0, 20.0, 560.0, 600.0], "alt");
    none_picked(&mut app);
}

#[test]
fn the_loop_passes_over_hidden_cells_and_the_footer_counts_them() {
    let mut app = start();
    let hidden = "id:cell-map-legend >> text:NK cells";
    let places = places(&app);
    let made = MadeUp::new(CELLS);
    let (kind, bytes) = made
        .now()
        .values(&super::Colouring::column("cell_type"))
        .unwrap();
    let types = super::cells::Values::decode(&bytes, CELLS as u64, kind).unwrap();
    let nk: BTreeSet<usize> = (0..CELLS)
        .filter(|i| types.said(*i).as_deref() == Some("NK cells"))
        .collect();
    let all = in_box(&places, [0.0, 0.0, 2_000.0, 2_000.0]);
    let whole = {
        let xs = places.iter().flatten().map(|p| p.0);
        let ys = places.iter().flatten().map(|p| p.1);
        [
            xs.clone().fold(f64::MAX, f64::min) - 3.0,
            ys.clone().fold(f64::MAX, f64::min) - 3.0,
            xs.fold(0.0, f64::max) + 3.0,
            ys.fold(0.0, f64::max) + 3.0,
        ]
    };
    app.press(hidden).unwrap();
    until(&mut app, "NK cells hidden", |s| {
        s.contains(r#"hidden {"NK cells"}"#)
    });
    drag_box(&mut app, whole, "shift");
    let shown = all.difference(&nk).count();
    let said = picked(&mut app, shown);
    assert!(
        shown < all.len() && !said.contains("of them hidden"),
        "{said}"
    );
    // Shown again, they are cells that aren't picked; picked and then
    // hidden, the footer counts them.
    app.press(hidden).unwrap();
    until(&mut app, "none hidden", |s| s.contains("hidden {}"));
    drag_box(&mut app, whole, "shift");
    picked(&mut app, all.len());
    app.press(hidden).unwrap();
    let words = format!(
        "cells picked, {} of them hidden",
        nk.intersection(&all).count()
    );
    until(&mut app, &words, |s| s.contains(&words));
}

#[test]
fn copy_names_copies_the_picked_cells_and_never_others() {
    let mut app = start();
    app.set_clipboard(None);
    let made = MadeUp::new(CELLS);
    let left = in_box(&places(&app), LEFT);
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, left.len());
    app.press("id:cell-map-copy-names").unwrap();
    let words = format!("Copied {} names, one a line", grouped(left.len()));
    until(&mut app, &words, |s| s.contains(&words));
    let names = names_of(&left, &made);
    assert_eq!(app.screen().clipboard(), Some(names.as_str()));

    // A busy session: said, and nothing is copied.
    app.set_clipboard(None);
    app.press("id:busy").unwrap();
    app.press("id:cell-map-copy-names").unwrap();
    let busy = "The session is running code. Nothing was copied; try again when it is done";
    until(&mut app, "the words", |s| s.contains(busy));
    assert_eq!(app.screen().clipboard(), None);
    app.press("id:free").unwrap();
    // Cells that a run moved, which the map hasn't heard of.
    app.press("id:layout-unheard").unwrap();
    app.press("id:cell-map-copy-names").unwrap();
    let changed = "The cells of pbmc (made up) changed since they were picked. Nothing was copied";
    until(&mut app, "the words", |s| s.contains(changed));
    none_picked(&mut app);
    assert_eq!(app.screen().clipboard(), None);
    // The same places, but other cells.
    app.press("id:cell-map-refresh").unwrap();
    until(&mut app, "the new places", |s| {
        s.contains("round 2") && !s.contains("before the last")
    });
    drag_box(&mut app, LEFT, "shift");
    until(&mut app, "a pick", |s| s.contains("cells picked"));
    app.press("id:names-unheard").unwrap();
    app.press("id:cell-map-copy-names").unwrap();
    until(&mut app, "the words", |s| s.contains(changed));
    none_picked(&mut app);
    assert_eq!(app.screen().clipboard(), None);
    // Gone from the session, or the session itself is.
    app.press("id:run-names").unwrap();
    drag_box(&mut app, LEFT, "shift");
    until(&mut app, "a pick", |s| s.contains("cells picked"));
    app.press("id:removed-unheard").unwrap();
    app.press("id:cell-map-copy-names").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("pbmc (made up) is no longer in the session. Nothing was copied")
    });
    app.press("id:end").unwrap();
    app.press("id:cell-map-copy-names").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("The session has ended, so the cells can't be checked. Nothing was copied")
    });
    assert_eq!(app.screen().clipboard(), None);
}

#[test]
fn cells_a_run_changed_are_picked_no_more() {
    let mut app = start();
    let left = in_box(&places(&app), LEFT);
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, left.len());
    // A run that changed nothing of the cells, and one that changed genes.
    app.press("id:free").unwrap();
    app.press("id:run-values").unwrap();
    until(&mut app, "both runs", |s| s.contains("round 2;"));
    picked(&mut app, left.len());
    // Another embedding shows the same cells.
    app.press("id:other-embedding").unwrap();
    until(&mut app, "the PCA", |s| {
        s.contains("pbmc (made up) · PCA\"")
    });
    picked(&mut app, left.len());
    // Moved, and then named otherwise.
    let gone = "The cells of pbmc (made up) changed, so none are picked now";
    app.press("id:run-layout").unwrap();
    until(&mut app, "the words", |s| s.contains(gone));
    none_picked(&mut app);
    app.press("id:cell-map-hush").unwrap();
    until(&mut app, "no words", |s| !s.contains(gone));
    drag_box(&mut app, LEFT, "shift");
    until(&mut app, "a pick", |s| s.contains("cells picked"));
    app.press("id:run-names").unwrap();
    until(&mut app, "the words", |s| s.contains(gone));
    none_picked(&mut app);
}

#[test]
fn code_is_shown_first_and_runs_only_when_send_is_pressed() {
    let mut app = start();
    let left = in_box(&places(&app), LEFT);
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, left.len());
    app.press("id:a-file").unwrap();
    app.press("id:cell-map-send").unwrap();
    appears(&mut app, "cell-map-send-popup");
    let title = format!("Send {} Cells to Python", grouped(left.len()));
    // The file's name is one no file has, in either case.
    let said = until(&mut app, "the popup", |s| s.contains(&title));
    assert!(
        said.contains("into a new file, picked_cells_2.txt, in /made-up"),
        "{said}"
    );
    let code = |app: &Headless| {
        let all = app.screen().texts();
        let code = all
            .iter()
            .find(|t| t.starts_with("# ") && !t.starts_with("# sent"));
        code.expect("the code").to_string()
    };
    let list = code(&app);
    assert!(list.contains("picked_cells_2 = ") && list.contains("\"picked_cells_2.txt\""));
    app.press("id:cell-map-send-as-1").unwrap();
    until(&mut app, "a column", |s| {
        s.contains(r#"pbmc.obs["picked_cells_2"]"#)
    });
    app.press("id:cell-map-send-as-2").unwrap();
    until(&mut app, "an object", |s| {
        s.contains("picked_cells_2 = pbmc[")
    });

    // A name in use is replaced only when that is ticked, and another
    // name's tick doesn't stay.
    app.press("id:cell-map-send-cancel").unwrap();
    app.wait_for_gone("id:cell-map-send-popup", LIMIT).unwrap();
    app.press("id:in-use").unwrap();
    app.press("id:cell-map-send").unwrap();
    appears(&mut app, "cell-map-send-popup");
    let name = |app: &mut Headless, name: &str| {
        app.clear("id:cell-map-send-name").unwrap();
        app.type_text("id:cell-map-send-name", name).unwrap();
    };
    name(&mut app, "mine");
    until(&mut app, "the warning", |s| {
        s.contains("There is a variable named mine. Replace it")
    });
    app.press("id:cell-map-send-run").unwrap();
    app.press("id:cell-map-send-replace").unwrap();
    name(&mut app, "mine too");
    until(&mut app, "the refusal", |s| {
        s.contains("Python can't use that as a name")
    });
    app.press("id:cell-map-send-run").unwrap();
    name(&mut app, "pbmc");
    until(&mut app, "the refusal", |s| {
        s.contains("pbmc is taken by something else")
    });
    app.press("id:cell-map-send-run").unwrap();
    name(&mut app, "mine");
    appears(&mut app, "cell-map-send-replace");
    app.press("id:cell-map-send-run").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let said = texts(&app);
    assert!(said.contains("|sent 0 |"), "nothing ran yet: {said}");
    app.press("id:cell-map-send-replace").unwrap();
    let shown = code(&app);
    app.press("id:cell-map-send-run").unwrap();
    // What ran is what was shown.
    let said = until(&mut app, "the run", |s| s.contains("|sent 1 mine true "));
    assert!(said.contains(&shown), "{shown}\n{said}");
    assert!(!has(&app, "cell-map-send-popup"));
    picked(&mut app, left.len());
}

#[test]
fn nothing_is_sent_to_a_busy_session_or_about_other_cells() {
    let mut app = start();
    let left = in_box(&places(&app), LEFT);
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, left.len());
    app.press("id:busy").unwrap();
    app.press("id:cell-map-send").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("The session is running code. Nothing was sent; try again when it is done")
    });
    assert!(!has(&app, "cell-map-send-popup"));
    app.press("id:free").unwrap();
    app.press("id:cell-map-send").unwrap();
    appears(&mut app, "cell-map-send-popup");
    // Busy by the time Send is pressed: said there, and it can be pressed
    // again.
    app.press("id:busy").unwrap();
    app.press("id:cell-map-send-run").unwrap();
    appears(&mut app, "cell-map-send-error");
    let said = texts(&app);
    assert!(
        said.contains("Nothing was sent; send again when it is done"),
        "{said}"
    );
    app.press("id:unheard-free").unwrap();
    // Other cells by then: the popup and the pick go.
    app.press("id:names-unheard").unwrap();
    app.press("id:cell-map-send-run").unwrap();
    let said = until(&mut app, "the words", |s| {
        s.contains("The cells of pbmc (made up) changed since they were picked. Nothing was sent")
    });
    assert!(said.contains("|sent 0 |"), "{said}");
    none_picked(&mut app);
    assert!(!has(&app, "cell-map-send-popup"));
}

#[test]
fn names_that_two_cells_share_are_said_and_sent_by_number() {
    let mut app = start();
    app.set_clipboard(None);
    app.press("id:shared").unwrap();
    until(&mut app, "the run", |s| s.contains("round 1;"));
    let left = in_box(&places(&app), LEFT);
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, left.len());
    app.press("id:cell-map-copy-names").unwrap();
    // Each name is two cells'.
    let words = format!("{} of them are other cells' names too", grouped(left.len()));
    until(&mut app, &words, |s| s.contains(&words));
    let made = MadeUp::new(CELLS);
    made.shared.set(true);
    let names = names_of(&left, &made);
    assert_eq!(app.screen().clipboard(), Some(names.as_str()));
    app.press("id:cell-map-send").unwrap();
    appears(&mut app, "cell-map-send-popup");
    until(&mut app, "numbers", |s| {
        s.contains("Cell numbers as a list")
    });
}

#[test]
fn escape_closes_the_popup_before_it_lets_go_of_the_pick() {
    let mut app = start();
    let left = in_box(&places(&app), LEFT);
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, left.len());
    app.press("id:cell-map-send").unwrap();
    appears(&mut app, "cell-map-send-popup");
    app.press_key("Escape").unwrap();
    app.wait_for_gone("id:cell-map-send-popup", LIMIT).unwrap();
    picked(&mut app, left.len());
    // Another loop closes it too: it was about other cells.
    app.press("id:cell-map-send").unwrap();
    appears(&mut app, "cell-map-send-popup");
    drag_box(&mut app, [420.0, 60.0, 500.0, 120.0], "shift");
    app.wait_for_gone("id:cell-map-send-popup", LIMIT).unwrap();
}

/// The code in Save as Figure's popup.
fn figure_code(app: &Headless) -> String {
    let all = app.screen().texts();
    let code = all.iter().find(|t| t.starts_with("# pbmc's "));
    code.expect("the figure's code").to_string()
}

fn open_figure(app: &mut Headless) -> String {
    app.press("id:cell-map-figure").unwrap();
    appears(app, "cell-map-figure-popup");
    figure_code(app)
}

/// Waits until the figure's code satisfies `done`.
#[track_caller]
fn code_with(app: &mut Headless, what: &str, done: impl Fn(&str) -> bool) -> String {
    let started = Instant::now();
    loop {
        let code = figure_code(app);
        if done(&code) {
            return code;
        }
        assert!(started.elapsed() < LIMIT, "no {what}: {code}");
        app.wait(Duration::from_millis(20)).unwrap();
    }
}

#[test]
fn a_figures_code_is_what_the_map_shows_and_runs_only_when_draw_is_pressed() {
    let mut app = start();
    let code = open_figure(&mut app);
    // The object's own colours, moved for the white they are on; every
    // group, and the whole map at the figure's own ends.
    assert!(code.starts_with("# pbmc's UMAP by cell_type, as its cell map shows it"));
    for line in [
        r##""B cells": "#1F77B4","##,
        r##""CD4 T cells": "#279E68","##,
        r##""NK cells": "#DA6FBA","##,
        r##"pbmc.obsm["X_umap"])[:, [0, 1]]"##,
        "alpha=0.9",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
    assert!(!code.contains("set_xlim") && !code.contains("ax.text"));
    assert!(!code.contains("picked"), "{code}");

    // The popup goes on saying what the map shows: a hidden group, names,
    // a closer look and a gene.
    app.press("id:cell-map-legend >> text:NK cells").unwrap();
    let code = code_with(&mut app, "NK cells left out", |c| !c.contains("NK cells"));
    assert!(code.contains("order = order[number[order] >= 0]"));
    assert!(code.contains("ax.set_xlim("), "the map's own edges: {code}");
    app.press("id:cell-map-labels").unwrap();
    code_with(&mut app, "names", |c| {
        c.contains("for name, at, up in [") && c.contains(r#"("B cells", "#)
    });
    let wide = |c: &str| -> f64 {
        let from = c.find("ax.set_xlim(").unwrap() + 12;
        let ends = c[from..].split(')').next().unwrap();
        let ends: Vec<f64> = ends.split(", ").map(|n| n.parse().unwrap()).collect();
        ends[1] - ends[0]
    };
    let whole = wide(&figure_code(&app));
    app.press("id:map-closer").unwrap();
    let code = code_with(&mut app, "a closer look", |c| wide(c) < whole / 2.0);
    assert!((wide(&code) * 4.0 / whole - 1.0).abs() < 0.01);
    colour_by(&mut app, "PPBP");
    let code = code_with(&mut app, "the gene", |c| c.contains("PPBP"));
    assert!(code.contains(r#"value = pbmc.raw.obs_vector("PPBP").astype(float)"#));
    assert!(code.contains("Cells with more on top"), "{code}");

    // Nothing ran yet; Draw runs what is shown.
    assert!(texts(&app).contains("|sent 0 |"));
    app.press("id:cell-map-figure-draw").unwrap();
    let said = until(&mut app, "the run", |s| {
        s.contains("|sent 1 cell_map false None ")
    });
    assert!(said.contains(&code), "{code}\n{said}");
    until(&mut app, "the words", |s| {
        s.contains("Python is drawing the figure")
    });
    assert!(!has(&app, "cell-map-figure-popup"));
    app.press("id:ran-ok").unwrap();
    until(&mut app, "the end", |s| !s.contains("is drawing"));
    // One that ends badly has no figure to open.
    open_figure(&mut app);
    app.press("id:cell-map-figure-draw").unwrap();
    until(&mut app, "the words", |s| s.contains("is drawing"));
    app.press("id:ran-error").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("The figure was not drawn. The Console says why")
    });
    // The run can end before the answer that says which it is.
    open_figure(&mut app);
    app.press("id:slow").unwrap();
    app.press("id:cell-map-figure-draw").unwrap();
    app.press("id:ran-error").unwrap();
    until(&mut app, "the third run", |s| s.contains("|sent 3 "));
    let said = until(&mut app, "its end", |s| s.contains("The Console says why"));
    assert!(!said.contains("is drawing"), "{said}");
}

#[test]
fn a_figure_fades_the_cells_that_are_not_picked() {
    let mut app = start();
    let left = in_box(&places(&app), LEFT);
    drag_box(&mut app, LEFT, "shift");
    picked(&mut app, left.len());
    let code = open_figure(&mut app);
    let said = texts(&app);
    assert!(said.contains("Cells you did not pick are faded in it, as on the map"));
    assert!(said.contains("into a new file, cell_map_cells.txt, in /made-up"));
    assert!(code.contains("colour[~picked, :3] = 0.8 + 0.2 * colour[~picked, :3]"));
    // Escape closes the popup first, then lets go of the pick.
    app.press_key("Escape").unwrap();
    app.wait_for_gone("id:cell-map-figure-popup", LIMIT)
        .unwrap();
    picked(&mut app, left.len());
    // One popup at a time, and another loop closes it.
    open_figure(&mut app);
    app.press("id:cell-map-send").unwrap();
    appears(&mut app, "cell-map-send-popup");
    assert!(!has(&app, "cell-map-figure-popup"));
    open_figure(&mut app);
    assert!(!has(&app, "cell-map-send-popup"));
    let code = figure_code(&app);
    app.press("id:cell-map-figure-draw").unwrap();
    let said = until(&mut app, "the run", |s| s.contains("|sent 1 "));
    assert!(said.contains(r#"Some(("/made-up/cell_map_cells.txt", Names))"#));
    assert!(said.contains(&code));
    picked(&mut app, left.len());
    app.press("id:cell-map-hush").unwrap();
    until(&mut app, "no words", |s| !s.contains("is drawing"));
    // The × left it: how it ends says nothing here.
    app.press("id:ran-error").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert!(!texts(&app).contains("The Console says why"));
    open_figure(&mut app);
    drag_box(&mut app, [420.0, 520.0, 500.0, 600.0], "shift");
    app.wait_for_gone("id:cell-map-figure-popup", LIMIT)
        .unwrap();
}

#[test]
fn no_figure_is_drawn_of_what_the_map_does_not_show() {
    let mut app = start();
    // A busy session, before the popup and under it.
    app.press("id:busy").unwrap();
    app.press("id:cell-map-figure").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("The session is running code. Nothing was drawn; try again when it is done")
    });
    assert!(!has(&app, "cell-map-figure-popup"));
    app.press("id:free").unwrap();
    colour_by(&mut app, "CD3E");
    until(&mut app, "the gene", |s| s.contains("Coloured by CD3E"));
    open_figure(&mut app);
    app.press("id:busy").unwrap();
    app.press("id:cell-map-figure-draw").unwrap();
    until(&mut app, "the words", |s| s.contains("Nothing was drawn"));
    app.press("id:unheard-free").unwrap();
    // Values that a run changed, which the map hasn't heard of: it reads
    // them again, and then they are drawn.
    let ends = |app: &Headless| {
        let all = texts(app);
        let from = all.find("(numbers ").expect("the scale's ends");
        all[from..].split(')').next().unwrap().to_string()
    };
    let before = ends(&app);
    app.press("id:values-unheard").unwrap();
    app.press("id:cell-map-figure-draw").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("The values of pbmc (made up) changed since the map read them")
    });
    let started = Instant::now();
    while ends(&app) == before {
        assert!(started.elapsed() < LIMIT, "{}", texts(&app));
        app.wait(Duration::from_millis(20)).unwrap();
    }
    assert!(texts(&app).contains("|sent 0 |"));
    app.press("id:cell-map-figure-draw").unwrap();
    until(&mut app, "the run", |s| s.contains("|sent 1 "));
    app.press("id:ran-ok").unwrap();
    // Cells that moved.
    app.press("id:layout-unheard").unwrap();
    app.press("id:cell-map-figure").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("The cells of pbmc (made up) changed since the map read them. Nothing was drawn")
    });
    assert!(!has(&app, "cell-map-figure-popup"));
    until(&mut app, "the cells' new places", |s| {
        s.contains("|at -0.405")
    });
    // Cells that moved, or others in their places, under the popup.
    for (change, at) in [
        ("layout-unheard", "|at 0.405"),
        ("names-unheard", "|at 0.405"),
    ] {
        open_figure(&mut app);
        app.press(&format!("id:{change}")).unwrap();
        app.press("id:cell-map-figure-draw").unwrap();
        app.wait_for_gone("id:cell-map-figure-popup", LIMIT)
            .unwrap();
        until(&mut app, "the words", |s| {
            s.contains("changed since the map read them. Nothing was drawn, and the map")
        });
        until(&mut app, "the map read again", |s| {
            s.contains(at) && !s.contains("Waiting")
        });
    }
    assert!(texts(&app).contains("|sent 1 "));
    // Without matplotlib: said, and Draw does nothing.
    app.press("id:bare").unwrap();
    open_figure(&mut app);
    until(&mut app, "the words", |s| {
        s.contains("This Python doesn't have matplotlib, which draws the figure")
    });
    app.press("id:cell-map-figure-draw").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(texts(&app).contains("|sent 1 "));
    app.press("id:cell-map-figure-cancel").unwrap();
    app.press("id:end").unwrap();
    app.press("id:cell-map-figure").unwrap();
    until(&mut app, "the words", |s| {
        s.contains("The session has ended, so the cells can't be checked. Nothing was drawn")
    });
}
