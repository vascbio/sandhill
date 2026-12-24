//! The map's tab on a screen without a graphics card, with made-up human
//! blood cells and a session that does what each test says: picking a gene,
//! and what the map shows and says while its session is busy, slow, has
//! ended, or changed the object. The dots are checked as they are given to
//! the graphics card.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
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
    let (ends, counts) = (map.clone(), (wb.clone(), map.clone()));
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
    view()
        .size_full()
        .child(session)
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
            text(checks::state(&state)).number_of_lines(1)
        }))
        .child(ui::pane(&wb, &map))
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

/// What the graphics card was given: the dots, and those past the low end
/// of their scale.
fn given(app: &Headless) -> String {
    let all = texts(app);
    let from = all.find("given ").expect("the dots");
    all[from..].split('|').next().unwrap().to_string()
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
