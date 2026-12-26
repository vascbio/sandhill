//! For the Guides' page tests: a table wider than its page fades out where
//! more of it lies beyond an edge (Juanjose, 2026-12-23). A test starts its
//! page with [`start`], which fails when the page has a sideways scroller
//! that is not [`sideways`], the one every Guide's table scrolls in. The
//! tests of Welcome's GEO samples and Explore a Table's Samples use it too.
//!
//! [`sideways`]: crate::look::wide::sideways

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use nsh_core::prelude::*;
use nsh_core::{FadingEdge, MountBatch, MountItem, NodeId};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

/// The sideways scrollers that are no table: the steps' chips on a narrow
/// page, and a membrane's picture, whose own greys are the result.
const NO_TABLES: [&str; 2] = ["guide-step-chips", "blots-picture-across"];

#[derive(Default)]
struct Seen {
    across: HashSet<NodeId>,
    names: HashMap<NodeId, String>,
    fades: HashMap<NodeId, FadingEdge>,
}

thread_local! {
    static SEEN: RefCell<Arc<Mutex<Seen>>> = RefCell::default();
}

/// The page in a headless window, its sideways scrollers checked as they
/// come.
pub fn start(config: EngineConfig) -> Headless {
    let mut app = Headless::start(config).unwrap();
    let seen = Arc::<Mutex<Seen>>::default();
    SEEN.set(seen.clone());
    app.observe(move |_, batch| seen.lock().unwrap().take(batch));
    app
}

impl Seen {
    fn take(&mut self, batch: &MountBatch) {
        for item in &batch.items {
            match item {
                MountItem::ScrollConfig { id, horizontal, .. } if *horizontal => {
                    self.across.insert(*id);
                }
                MountItem::ScrollBehavior { id, behavior } => {
                    self.fades.insert(*id, behavior.fading_edge);
                }
                MountItem::ViewProps { id, props } => {
                    if let Some(name) = &props.test_id {
                        self.names.insert(*id, name.to_string());
                    }
                }
                _ => {}
            }
        }
        let whole = FadingEdge::both(px(crate::look::TABLE_FADE));
        for id in &self.across {
            let name = self.names.get(id).map_or("", String::as_str);
            assert!(
                NO_TABLES.contains(&name) || self.fades.get(id) == Some(&whole),
                "a sideways scroller of its own: {name:?}"
            );
        }
    }
}

/// How strongly the table around the view `inside` fades at its left and its
/// right edge: 0, not at all, to 1, by nsh's own rule.
pub fn edges(app: &Headless, inside: &str) -> (f32, f32) {
    let nodes = app.screen().layout_nodes();
    let mut id = app.screen().id(inside).unwrap();
    let mut content = id;
    loop {
        let node = nodes.iter().find(|node| node.id == id).expect("a view");
        if let Some(scroll) = node.scroll.as_ref().filter(|scroll| scroll.horizontal) {
            let start = nodes.iter().find(|node| node.id == content).unwrap();
            let fade = SEEN.with_borrow(|seen| seen.lock().unwrap().fades[&id]);
            let (left, right) = nsh_core::scroll::fading_edges(
                fade,
                node.bounds.size.width,
                scroll.content_size.unwrap().width,
                node.bounds.origin.x - start.bounds.origin.x,
            );
            return (left.strength, right.strength);
        }
        content = id;
        id = node.parent;
    }
}

/// Checks that `table`, too wide for its page, can be scrolled to its last
/// column, and fades where it goes on.
pub fn goes_on(app: &mut Headless, table: &str) {
    app.wait_for(table).unwrap();
    assert_eq!(edges(app, table), (0.0, 1.0), "{table}");
    app.scroll(table, px(5000.0)).unwrap();
    assert_eq!(edges(app, table), (1.0, 0.0), "{table}");
}

mod tests {
    use super::super::reads::view::{cell, cell_text, scrolling_table, table_box, table_row};
    use super::*;

    const COLUMN: f32 = 120.0;

    /// Six columns, 720 wide with every cell a button, on a page 640 wide and
    /// on one 900 wide.
    #[component]
    fn Tables() -> impl IntoElement {
        let table = |id: &str| {
            let mut table = table_box().test_id(id);
            for row in 0..3 {
                let mut line = table_row(row == 0, row == 2).test_id(&format!("{id}-{row}"));
                for column in 0..6 {
                    let pressed = signal(false);
                    let word = move || if pressed.get() { "pressed" } else { "cell" };
                    line = line.child(
                        cell(COLUMN)
                            .test_id(&format!("{id}-{row}-{column}"))
                            .on_press(move || pressed.set(true))
                            .child(cell_text("").child(text(word))),
                    );
                }
                table = table.child(line);
            }
            scrolling_table(table, 6.0 * COLUMN)
        };
        // A Guide makes its page again at each change, twice in one turn at
        // some.
        let remake = signal(0);
        view()
            .child(view().size(px(20.0)).test_id("remake").on_press(move || {
                remake.update(|n| *n += 1);
                remake.update(|n| *n += 1);
            }))
            .child(dynamic(move || {
                remake.get();
                untracked(|| view().w(px(640.0)).child(table("wide")))
            }))
            .child(view().w(px(900.0)).child(table("fits")))
    }

    #[test]
    fn a_wide_table_fades_where_more_of_it_lies_beyond() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Tables>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1000.0), px(600.0));
        let mut app = start(config);
        app.wait_for("id:fits-2").unwrap();
        // The header, a plain row and a tinted one are in the same scroller.
        let of = |app: &Headless| {
            let all = [0, 1, 2].map(|row| edges(app, &format!("id:wide-{row}")));
            assert_eq!(all, [all[0]; 3]);
            all[0]
        };
        assert_eq!(edges(&app, "id:fits-0"), (0.0, 0.0));
        // More to the right alone, then on both sides, then to the left.
        assert_eq!(of(&app), (0.0, 1.0));
        app.scroll("id:wide", px(40.0)).unwrap();
        assert_eq!(of(&app), (1.0, 1.0));
        app.scroll("id:wide", px(400.0)).unwrap();
        assert_eq!(of(&app), (1.0, 0.0));
        // And back again; the wheel moves it over the faded edge as well.
        app.scroll("id:wide", px(-400.0)).unwrap();
        assert_eq!(of(&app), (0.0, 1.0));
        // The column under the faded edge starts at 600 of 640.
        app.press_at("id:wide-1-5", point(px(20.0), px(8.0)))
            .unwrap();
        app.wait_for("id:wide-1-5 >> text:pressed").unwrap();
    }

    /// Its place is the scroll view's own, which nsh keeps: seen with the
    /// next frame held back.
    #[test]
    fn a_wide_table_stays_where_it_is_as_its_page_is_made_again() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Tables>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(1000.0), px(600.0));
        config.clock = nsh_core::time::Clock::manual(std::time::SystemTime::UNIX_EPOCH);
        let mut app = start(config);
        app.wait_for("id:wide-1-5").unwrap();
        app.scroll("id:wide", px(40.0)).unwrap();
        let left = |app: &Headless| {
            let layout = app.screen().layout("id:wide-1-0").unwrap().unwrap();
            layout.bounds.origin.x
        };
        let was = left(&app);
        assert!(was < px(0.0), "{was:?}");
        app.press("id:wide-1-5").unwrap();
        app.wait_for("id:wide-1-5 >> text:pressed").unwrap();
        app.pause_clock().unwrap();
        app.press("id:remake").unwrap();
        // Made again: the cell pressed before is a new one.
        assert!(!app.screen().matches("id:wide-1-5 >> text:pressed").unwrap());
        assert_eq!(left(&app), was);
    }
}
