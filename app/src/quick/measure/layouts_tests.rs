//! Any layout can be picked and left again: a table picked back as it was
//! read has the answers, the choices and the request it had (Juanjose,
//! 2026-12-27).

use proptest::prelude::*;
use sandhill_proto::{
    CompareAs, CompareWith, CountIs, CurveModel, Known, MeasureFacts, OneRowIs, RepeatIs,
    SurvivalTest, XyRepeat,
};

use super::grid::{Grid, Pos};
use super::layouts::{self, Layout};
use super::made_up as m;
use super::named::Followed;
use super::{kept, spec};

const ALL: [Layout; 6] = [
    Layout::Groups,
    Layout::Several,
    Layout::TwoWay,
    Layout::Xy,
    Layout::Survival,
    Layout::Counts,
];

pub(super) const TABLES: [(&str, &str); 14] = [
    ("PSA", m::PSA),
    ("CYTOKINES", m::CYTOKINES),
    ("VIABLE", m::VIABLE),
    ("LUCIFERASE", m::LUCIFERASE),
    ("DOCETAXEL", m::DOCETAXEL),
    ("ENZA_DOSE", m::ENZA_DOSE),
    ("HBA1C", m::HBA1C),
    ("IL6_ELISA", m::IL6_ELISA),
    ("MYC_ACTD", m::MYC_ACTD),
    ("REMISSION", m::REMISSION),
    ("REMISSION_PAIRS", m::REMISSION_PAIRS),
    ("CETUXIMAB", m::CETUXIMAB),
    ("STAGES", m::STAGES),
    ("COLONIES", m::COLONIES),
];

/// A table on the page: its numbers, What we know, and what follows them.
struct Page {
    grid: Grid,
    facts: MeasureFacts,
    followed: Followed,
}

impl Page {
    fn new(text: &str, two_way: bool) -> Self {
        let mut grid = Grid::new(3, 5);
        let mut facts = MeasureFacts::new(Vec::new(), true, true);
        if two_way {
            // Picked in New Table… before the numbers were there.
            layouts::pick(&mut facts, &grid, Layout::TwoWay);
            grid = layouts::start(Layout::TwoWay);
            grid.go(Pos::new(0, 0));
        }
        let mut followed = Followed::new(grid.clone());
        grid.paste(text);
        followed.follow(&mut facts, &grid);
        Page {
            grid,
            facts,
            followed,
        }
    }

    /// As the session does it.
    fn pick(&mut self, layout: Layout) {
        layouts::pick(&mut self.facts, &self.grid, layout);
        self.followed.picks_layout();
        self.followed.follow(&mut self.facts, &self.grid);
    }

    /// Everything that a layout asks, answered otherwise than it guesses,
    /// and choices of Change… and Options…; `n` tells one visit from the
    /// next.
    fn answer(&mut self, n: usize) {
        let odd = n % 2 == 1;
        let f = &mut self.facts;
        f.numbers = f.numbers.take().map(|k| Known::told(k.value));
        if let Some(x) = f.xy.as_mut() {
            x.repeat_is = Some(Known::told(XyRepeat::Wells));
            x.fix_bottom = Some(n as f64);
            x.curve = odd
                .then(|| Known::told(CurveModel::Dose3))
                .or(x.curve.take());
        } else if let Some(s) = f.survival.as_mut() {
            s.event_value = Some(Known::told(if odd { "0" } else { "1" }.into()));
            s.test = SurvivalTest::Gehan;
        } else if let Some(c) = f.counts.as_mut() {
            c.each_is = Some(Known::told(CountIs::Person));
            c.ordered = odd;
        } else if let Some(t) = f.two_way.as_mut() {
            t.repeat_is = Some(Known::told(RepeatIs::Sample));
        }
        let survival = f.survival.is_some() || f.counts.is_some();
        if !survival {
            f.one_row_is = Some(Known::told(OneRowIs::Sample));
            f.compare_as = [CompareAs::Ratios, CompareAs::Differences][n % 2];
            f.compare = [CompareWith::EveryPair, CompareWith::Control][n % 2];
            f.control = f.groups.value.last().map(|g| Known::told(g.clone()));
        }
        f.options.text_size = 10.0 + n as f64;
        self.followed.follow(&mut self.facts, &self.grid);
    }

    /// Closed and opened again, from its file and What we know's.
    fn open_again(&mut self) {
        let card = serde_json::to_string(&self.facts).unwrap();
        self.facts = serde_json::from_str(&card).unwrap();
        self.grid = Grid::from_tsv(&self.grid.tsv());
        kept::open(&mut self.facts, &mut self.grid);
        self.followed = Followed::new(self.grid.clone());
    }

    /// What is kept but for the other layouts, what waits, and the request.
    fn seen(&self) -> (MeasureFacts, String) {
        let mut facts = self.facts.clone();
        facts.layouts.clear();
        // Where each value left out is in this layout is worked out anew.
        let asked = spec::compare_spec("tables/t.tsv", &facts, &self.grid, "0.1.0");
        let waits = spec::waiting(&facts, &self.grid);
        (facts, format!("{waits:?} {asked:?}"))
    }
}

#[test]
fn every_layout_picked_back_is_as_it_was() {
    let two_way = ("DOCETAXEL, two things varied", m::DOCETAXEL);
    for (i, (name, text)) in TABLES.into_iter().chain([two_way]).enumerate() {
        for answered in [false, true] {
            let start = || {
                let mut page = Page::new(text, i == TABLES.len());
                if answered {
                    page.answer(3);
                }
                page
            };
            let (from, was) = (layouts::of(&start().facts), start().seen());
            assert!(!was.1.contains("Empty"), "{name}: {}", was.1);
            assert_eq!(from == Layout::TwoWay, [2, 14].contains(&i), "{name}");
            for to in ALL.into_iter().filter(|to| *to != from) {
                let mut page = start();
                let by_shape = [Layout::TwoWay, Layout::Several].contains(&to);
                if by_shape && !layouts::fits(&page.facts, &page.grid, to) {
                    continue;
                }
                page.pick(to);
                assert_eq!(layouts::of(&page.facts), to, "{name} to {to:?}");
                // What we know offers the way back, with a result too.
                let offered = layouts::offered(&page.facts, &page.grid);
                assert!(offered.contains(&from), "{name} to {to:?}");
                page.answer(4);
                let there = page.seen();
                page.pick(from);
                let offered = layouts::offered(&page.facts, &page.grid);
                assert!(offered.contains(&to), "{name} to {to:?} and back");
                let mut want = was.clone();
                // A guess that waits is answered by the pick (Q1212).
                let asked = |f: &MeasureFacts| spec::numbers_asked(f, &page.grid);
                if asked(&want.0) {
                    assert!(!asked(&page.facts), "{name} to {to:?}");
                    let k = want.0.numbers.as_ref().unwrap().value;
                    want.0.numbers = Some(Known::told(k));
                    want.1 = page.seen().1;
                }
                assert_eq!(page.seen(), want, "{name} to {to:?} and back");
                // So it is with the table closed in between.
                let was = page.seen();
                page.open_again();
                assert_eq!(page.seen(), was, "{name} from {to:?}, opened again");
                page.pick(to);
                assert_eq!(page.seen(), there, "{name} to {to:?} again");
            }
        }
    }
}

/// A group renamed while the table is read another way is the same group
/// when it is read by its groups again; a value typed is there.
#[test]
fn what_changes_in_another_layout_is_there_in_the_one_before() {
    let mut page = Page::new(m::PSA, false);
    page.facts.control = Some(Known::told("R1881".into()));
    page.followed.follow(&mut page.facts, &page.grid);
    page.pick(Layout::Xy);
    page.grid.set(Pos::new(0, 2), "DHT");
    page.followed.follow(&mut page.facts, &page.grid);
    page.grid.set(Pos::new(1, 1), "6.6");
    page.followed.follow(&mut page.facts, &page.grid);
    page.pick(Layout::Groups);
    assert_eq!(page.facts.groups.value[1], "DHT");
    assert_eq!(page.facts.control, Some(Known::told("DHT".into())));
    // Another table in its place is read as itself, or as it is picked.
    page.pick(Layout::Xy);
    let empty = Grid::new(3, 5);
    page.followed.follow(&mut page.facts, &empty);
    page.grid = empty;
    page.grid.paste(m::ENZA_DOSE);
    page.pick(Layout::Groups);
    assert_eq!(layouts::of(&page.facts), Layout::Groups);
    assert!(page.facts.groups_picked);
}

/// A table read as several measures can be groups side by side, each column
/// one, and several measures again.
#[test]
fn several_measures_can_be_groups_side_by_side_and_back() {
    let text = "Cells\tVehicle\tR1881\nLNCaP\t7.4\t20.5\nLNCaP\t9.1\t31.2\nC4-2\t8.8\t27.7\nC4-2\t10.2\t25.1";
    let mut page = Page::new(text, false);
    assert_eq!(layouts::of(&page.facts), Layout::Several);
    let was = page.seen();
    page.pick(Layout::Groups);
    assert_eq!(layouts::of(&page.facts), Layout::Groups);
    assert!(
        page.facts
            .groups
            .value
            .ends_with(&["Vehicle".into(), "R1881".into()])
    );
    page.pick(Layout::Several);
    assert_eq!(page.seen(), was);
}

/// An empty table: each card lays it out, and Groups side by side is the
/// table that New Table… began with.
#[test]
fn an_empty_tables_layouts_are_there_to_type_into() {
    let mut facts = MeasureFacts::new(Vec::new(), true, true);
    // Several measures are found in a table's shape, never picked for none.
    let empty = |l: &Layout| *l != Layout::Several;
    for layout in ALL.into_iter().rev().chain(ALL).filter(empty) {
        let grid = layouts::start(layout);
        layouts::pick(&mut facts, &grid, layout);
        assert!(layouts::untyped(&facts, &grid), "{layout:?}");
        Followed::new(Grid::new(3, 5)).follow(&mut facts, &grid);
        assert_eq!(layouts::of(&facts), layout);
        assert!(!facts.groups_picked);
    }
    // Doses typed into it are read as what they are.
    layouts::pick(&mut facts, &layouts::start(Layout::Groups), Layout::Groups);
    let mut grid = layouts::start(Layout::Groups);
    let before = grid.clone();
    grid.paste(m::ENZA_DOSE);
    Followed::new(before).follow(&mut facts, &grid);
    assert_eq!(layouts::of(&facts), Layout::Xy);
}

proptest! {
    /// From any table, with values left out, through any layouts in any
    /// order, answered at each: every one picked again is as it was left.
    #[test]
    fn any_way_through_the_layouts_leads_back(
        table in 0..TABLES.len() + 1,
        way in prop::collection::vec((0..ALL.len(), any::<bool>()), 2..9),
        out in prop::collection::vec((1..9usize, 1..7usize), 0..3),
    ) {
        let text = TABLES.get(table).map_or(m::DOCETAXEL, |t| t.1);
        let mut page = Page::new(text, table == TABLES.len());
        for (row, col) in out {
            let at = Pos::new(row, col);
            let there = row <= page.grid.rows() && col <= page.grid.cols();
            if there && kept::can_leave_out(&page.facts, &page.grid, at) {
                kept::leave_out(&mut page.facts, &mut page.grid, at, "spilled".into());
                page.followed.follow(&mut page.facts, &page.grid);
            }
        }
        let mut left: Vec<(Layout, (MeasureFacts, String))> = Vec::new();
        for (n, (to, answer)) in way.into_iter().enumerate() {
            let (to, from) = (ALL[to], layouts::of(&page.facts));
            if answer {
                page.answer(n);
            }
            let by_shape = [Layout::TwoWay, Layout::Several].contains(&to);
            if to == from || by_shape && !layouts::fits(&page.facts, &page.grid, to) {
                continue;
            }
            left.retain(|(l, _)| *l != from);
            left.push((from, page.seen()));
            page.pick(to);
            prop_assert_eq!(layouts::of(&page.facts), to);
            let offered = layouts::offered(&page.facts, &page.grid);
            prop_assert!(left.iter().all(|(l, _)| offered.contains(l)), "{to:?}");
            if let Some((_, was)) = left.iter().find(|(l, _)| *l == to) {
                let mut was = was.clone();
                if spec::numbers_asked(&was.0, &page.grid) {
                    was.0.numbers = page.facts.numbers.clone();
                    was.1 = page.seen().1;
                }
                prop_assert_eq!(page.seen(), was, "{:?} to {:?}", from, to);
            }
        }
    }
}
