//! What the person chose by a group's name stays that group's, whatever is
//! typed, pasted, undone and done again: in every kind of table that Explore
//! has, one example of what was wrong before, then any order of such edits.
//!
//! [`Table`] keeps one [`Followed`] from change to change, as the window
//! does. `spec::follow` begins anew each time and hides what it forgets.

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{
    CompareSpec, CompareWith, CountIs, Known, MeasureFacts, OKABE_ITO_GROUPS, OneRowIs, RepeatIs,
    SurvivalTest,
};

use super::grid::{Grid, Pos};
use super::named::Followed;
use super::spec::{self, Waiting};
use super::{colours, kept, survival};

struct Table {
    grid: Grid,
    facts: MeasureFacts,
    followed: Followed,
}

impl Table {
    fn pasted(table: &str) -> Self {
        let grid = Grid::new(3, 5);
        let mut table_ = Table {
            followed: Followed::new(grid.clone()),
            facts: MeasureFacts::new(Vec::new(), true, true),
            grid,
        };
        table_.paste(table);
        table_
    }

    fn follow(&mut self) {
        self.followed.follow(&mut self.facts, &self.grid);
    }

    /// The whole table pasted over itself.
    fn paste(&mut self, table: &str) {
        self.grid.go(Pos::new(0, 0));
        self.grid.paste(table);
        self.follow();
    }

    fn type_in(&mut self, row: usize, col: usize, text: &str) {
        self.grid.set(Pos::new(row, col), text);
        self.follow();
    }

    /// `text` in each of the cells, one after another, each emptied first.
    fn retype(&mut self, cells: &[(usize, usize)], text: &str) {
        for (row, col) in cells {
            self.type_in(*row, *col, "");
            self.type_in(*row, *col, text);
        }
    }

    fn undo(&mut self) {
        assert!(self.grid.undo());
        self.follow();
    }

    fn redo(&mut self) {
        assert!(self.grid.redo());
        self.follow();
    }

    fn say(&mut self, said: impl FnOnce(&mut MeasureFacts)) {
        said(&mut self.facts);
        self.follow();
    }

    /// Leave Out….
    fn leave_out(&mut self, row: usize, col: usize) {
        let at = Pos::new(row, col);
        assert!(kept::leave_out(
            &mut self.facts,
            &mut self.grid,
            at,
            "a spill".into()
        ));
        self.follow();
    }

    /// The card's Compare with.
    fn compare_with(&mut self, group: &str) {
        self.followed.picks_control();
        self.say(|m| {
            let control = match &mut m.counts {
                Some(c) => &mut c.control,
                None => &mut m.control,
            };
            *control = Some(Known::told(group.into()));
        });
    }

    fn asked(&self) -> CompareSpec {
        spec::compare_spec("tables/table-1.tsv", &self.facts, &self.grid, "0.1.0")
            .unwrap_or_else(|| panic!("waits for {:?}", spec::waiting(&self.facts, &self.grid)))
    }

    /// The group that the result compares the others with.
    fn control(&self) -> String {
        let asked = self.asked();
        let counts = asked.counts.and_then(|c| c.control);
        asked.control.or(counts).expect("a control")
    }

    /// The control that the person said and the table has no more.
    fn gone(&self) -> Option<(String, String)> {
        spec::control_gone(&self.facts, &self.facts.groups.value)
    }
}

const PSA: &str = "\tVehicle\tR1881\tEnza\nExp 1\t5.2\t39.0\t12.4\nExp 2\t9.9\t17.8\t5.9\nExp 3\t3.3\t30.3\t8.1\nExp 4\t3.1\t22.9\t10.0\n";
/// The same without R1881.
const WITHOUT: &str = "\tVehicle\tEnza\t\nExp 1\t5.2\t12.4\t\nExp 2\t9.9\t5.9\t\nExp 3\t3.3\t8.1\t\nExp 4\t3.1\t10.0\t\n";
const TWO: &str = "Treatment\tVehicle\tVehicle\tVehicle\tR1881\tR1881\tR1881\nCell line\tA\tB\tC\tA\tB\tC\nLNCaP\t1.0\t1.2\t9.9\t2.1\t2.4\t2.2\nPC-3\t1.1\t1.3\t1.4\t1.5\t1.6\t1.7\n";
const SEVERAL: &str = "Experiment\tGroup\tIL-6\tTNF\nExp 1\tVehicle\t10.1\t4.0\nExp 1\tLPS\t25.2\t8.1\nExp 2\tVehicle\t99\t3.6\nExp 2\tLPS\t29.4\t9.0\nExp 3\tVehicle\t12.2\t4.4\nExp 3\tLPS\t24.0\t7.7\n";
const COUNTS: &str = "\tResponded\tDid not respond\nKRAS wild-type\t11\t5\nKRAS mutant\t2\t12\n";
const PEOPLE: &str = "\tWeeks\tRelapsed\tTreatment\tPair\nPatient 1\t6\tyes\t6-MP\tA\nPatient 2\t60\tno\t6-MP\tB\nPatient 3\t10\tyes\t6-MP\tC\nPatient 4\t1\tyes\tPlacebo\tA\nPatient 5\t5\tyes\tPlacebo\tB\nPatient 6\t12\tno\tPlacebo\tC\n";

fn groups() -> Table {
    let mut t = Table::pasted(PSA);
    t.say(|m| m.one_row_is = Some(Known::told(OneRowIs::Sample)));
    t
}

fn two() -> Table {
    let mut t = Table::pasted(TWO);
    t.say(|m| m.two_way.as_mut().unwrap().repeat_is = Some(Known::told(RepeatIs::Sample)));
    t
}

fn several() -> Table {
    let mut t = Table::pasted(SEVERAL);
    t.say(|m| m.one_row_is = Some(Known::told(OneRowIs::Sample)));
    t
}

fn counts() -> Table {
    let mut t = Table::pasted(COUNTS);
    t.say(|m| m.numbers = Some(Known::told(sandhill_proto::NumbersAre::Counts)));
    t.say(|m| m.counts.as_mut().unwrap().each_is = Some(Known::told(CountIs::Person)));
    t
}

#[test]
fn a_group_emptied_doubled_and_named_anew_is_still_the_one_chosen() {
    let mut t = groups();
    t.compare_with("R1881");
    t.say(|m| {
        m.compare = CompareWith::Pairs;
        m.pairs = vec![["R1881".into(), "Enza".into()]];
        m.options.colours = [("Vehicle", "#111111"), ("R1881", "#222222")]
            .map(|(g, c)| (g.to_string(), c.to_string()))
            .into();
        m.options.names = [("R1881".to_string(), "Androgen".to_string())].into();
    });
    t.type_in(0, 2, "");
    assert_eq!(spec::waiting(&t.facts, &t.grid), Some(Waiting::Unnamed(2)));
    t.type_in(0, 2, "Vehicle");
    let twice = Some(Waiting::SameName("Vehicle".into()));
    assert_eq!(spec::waiting(&t.facts, &t.grid), twice);
    t.type_in(0, 2, "DHT");
    let asked = t.asked();
    assert_eq!(asked.pairs, [["DHT".to_string(), "Enza".to_string()]]);
    assert_eq!(t.facts.control, Some(Known::told("DHT".into())));
    // The one that had none of its own has Sandhill's.
    let colours = [
        ("DHT", "#222222"),
        ("Enza", "#E64B35"),
        ("Vehicle", "#111111"),
    ];
    let colours = colours.map(|(g, c)| (g.to_string(), c.to_string()));
    assert_eq!(asked.options.colours, BTreeMap::from(colours));
    assert_eq!(asked.options.names["DHT"], "Androgen");
}

#[test]
fn a_group_added_after_the_colours_were_picked_takes_the_next_of_them() {
    let mut t = groups();
    let names = colours::names(&t.facts, &t.grid);
    let safe = colours::in_order(&names, &OKABE_ITO_GROUPS);
    t.say(|m| m.options.colours = safe);
    t.paste("\tDMSO\tVehicle\tR1881\tEnza\nExp 1\t5.1\t5.2\t39.0\t12.4\nExp 2\t9.8\t9.9\t17.8\t5.9\nExp 3\t3.2\t3.3\t30.3\t8.1\nExp 4\t3.0\t3.1\t22.9\t10.0\n");
    let options = t.asked().options;
    for (i, name) in ["Vehicle", "R1881", "Enza", "DMSO"].iter().enumerate() {
        assert_eq!(options.colours[*name], OKABE_ITO_GROUPS[i], "{name}");
    }
    let names = colours::names(&t.facts, &t.grid);
    let scheme = colours::scheme(&t.facts, &options, &names);
    assert_eq!(scheme, "Colour-blind safe");
}

#[test]
fn sandhills_colours_are_those_that_each_figure_has_by_itself() {
    let mut line = Table::pasted("");
    line.facts.xy = Some(super::xy::picked());
    line.paste("\tAge\tHbA1c\nPerson 1\t41\t5.1\nPerson 2\t52\t5.9\nPerson 3\t47\t9.9\nPerson 4\t63\t6.4\n");
    for (table, first) in [
        (groups(), "#E64B35"),
        (counts(), "#4DBBD5"),
        (line, "#4DBBD5"),
    ] {
        let names = colours::names(&table.facts, &table.grid);
        let ours = colours::in_order(&names, colours::sandhill(&table.facts));
        assert_eq!(ours[&names[0]], first, "{names:?}");
        let mut options = table.facts.options.clone();
        for colours in [BTreeMap::new(), ours] {
            options.colours = colours;
            assert_eq!(
                colours::scheme(&table.facts, &options, &names),
                "Sandhill’s"
            );
        }
    }
}

#[test]
fn the_colour_picked_last_for_the_same_columns_is_the_one_kept() {
    let mut t = two();
    let pick = |t: &mut Table, group: &str, colour: &str| {
        t.say(|m| {
            m.options.colours.insert(group.into(), colour.into());
        });
    };
    let name = |t: &mut Table, cols: std::ops::RangeInclusive<usize>, name: &str| {
        cols.for_each(|col| t.type_in(0, col, name));
    };
    pick(&mut t, "R1881", "#000001");
    // Its columns become Vehicle's, and are the only ones of that name.
    name(&mut t, 4..=6, "Vehicle");
    name(&mut t, 1..=3, "DHT");
    pick(&mut t, "Vehicle", "#000002");
    name(&mut t, 4..=6, "R1881");
    let colours = colours::shown(&t.facts, &t.grid);
    assert_eq!(colours["R1881"], "#000002");
}

#[test]
fn a_deleted_group_keeps_its_colour_when_another_of_its_name_gets_one() {
    let mut t = groups();
    let pick = |t: &mut Table, group: &str, colour: &str| {
        t.say(|m| {
            m.options.colours.insert(group.into(), colour.into());
        });
    };
    pick(&mut t, "R1881", "#000001");
    t.paste(WITHOUT);
    t.type_in(0, 2, "R1881");
    pick(&mut t, "R1881", "#000002");
    assert_eq!(colours::shown(&t.facts, &t.grid)["R1881"], "#000002");
    t.undo();
    t.undo();
    let colours = colours::shown(&t.facts, &t.grid);
    assert_eq!(
        (&*colours["R1881"], &*colours["Enza"]),
        ("#000001", "#000002")
    );
}

#[test]
fn a_table_of_counts_keeps_the_colours_of_its_outcomes() {
    let mut t = counts();
    let names = colours::names(&t.facts, &t.grid);
    assert_eq!(names, ["Responded", "Did not respond"]);
    // Before 26 December 2026 they were kept by the rows' names, which the
    // figure doesn't colour.
    let rows = t.facts.groups.value.clone();
    t.say(|m| m.options.colours = colours::in_order(&rows, &OKABE_ITO_GROUPS));
    t.type_in(0, 1, "Remission");
    let options = t.asked().options;
    assert_eq!(options.colours["Remission"], OKABE_ITO_GROUPS[0]);
    assert_eq!(options.colours["Did not respond"], OKABE_ITO_GROUPS[1]);
    // One's own follows its column through an empty name, and undo.
    t.say(|m| {
        m.options
            .colours
            .insert("Remission".into(), "#222222".into());
    });
    t.type_in(0, 1, "");
    t.type_in(0, 1, "Response");
    assert_eq!(t.asked().options.colours["Response"], "#222222");
    t.undo();
    t.undo();
    assert_eq!(t.asked().options.colours["Remission"], "#222222");
}

#[test]
fn two_groups_that_swap_their_names_swap_what_was_chosen_by_them() {
    let mut t = groups();
    t.compare_with("R1881");
    t.paste(&PSA.replacen("Vehicle\tR1881", "R1881\tVehicle", 1));
    // The same numbers under one another's names.
    assert_eq!(t.control(), "Vehicle");
    t.undo();
    assert_eq!(t.control(), "R1881");
    // Typed one after the other, the names did.
    t.type_in(0, 2, "Vehicle");
    t.type_in(0, 1, "R1881");
    assert_eq!(t.control(), "Vehicle");
    t.undo();
    t.undo();
    assert_eq!(t.control(), "R1881");
    t.redo();
    t.redo();
    assert_eq!(t.control(), "Vehicle");
}

#[test]
fn a_control_only_found_stays_the_group_it_was_once_a_result_compared_with_it() {
    let mut t = Table::pasted(&PSA.replacen("Vehicle", "Dose 0", 1));
    t.say(|m| m.one_row_is = Some(Known::told(OneRowIs::Sample)));
    assert_eq!(t.control(), "Dose 0");
    t.facts.drawn = Some(Box::new(t.asked()));
    // A column more before it: it isn't the first any more.
    t.paste("\tDose 9\tDose 0\tR1881\tEnza\nExp 1\t7.1\t5.2\t39.0\t12.4\nExp 2\t7.2\t9.9\t17.8\t5.9\nExp 3\t7.3\t3.3\t30.3\t8.1\nExp 4\t7.4\t3.1\t22.9\t10.0\n");
    assert_eq!(t.control(), "Dose 0");
    t.type_in(0, 2, "Nothing");
    assert_eq!(t.control(), "Nothing");
    // Confirmed on the card, then named anew.
    t.compare_with("Nothing");
    t.type_in(0, 2, "Saline 0.9%");
    assert_eq!(t.control(), "Saline 0.9%");
}

#[test]
fn a_value_left_out_goes_with_its_group_and_is_asked_for_only_when_it_may_be_there() {
    let left_out = || {
        let mut t = groups();
        t.leave_out(2, 2);
        assert_eq!(t.asked().left_out.len(), 1);
        t
    };
    let asks = |t: &Table| kept::unsettled(&t.facts).len();
    // Its column is gone, and nothing in the table is new.
    let mut t = left_out();
    t.paste(WITHOUT);
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 0));
    // Kept so when the table is opened again.
    let card = serde_json::to_string(&t.facts).unwrap();
    let (mut facts, mut grid) = (
        serde_json::from_str(&card).unwrap(),
        Grid::from_tsv(&t.grid.tsv()),
    );
    kept::open(&mut facts, &mut grid);
    assert_eq!(facts.left_out, t.facts.left_out);
    assert!(kept::unsettled(&facts).is_empty());
    // Undone, it is left out again; pasted back, the page asks.
    t.undo();
    assert_eq!((t.asked().left_out.len(), asks(&t)), (1, 0));
    t.redo();
    t.paste(PSA);
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 1));
    // Until it is answered, whatever becomes of its name and its number.
    t.type_in(0, 2, "DHT");
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 1));
    t.type_in(2, 2, "17.9");
    t.type_in(0, 2, "Saline");
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 1));
    // Pasted back under another name; and undone and done again on the way.
    let mut t = left_out();
    t.paste(WITHOUT);
    t.type_in(1, 1, "5.3");
    t.undo();
    t.undo();
    assert_eq!((t.asked().left_out.len(), asks(&t)), (1, 0));
    t.redo();
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 0));
    t.paste(&PSA.replace("R1881", "DHT"));
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 1));
    // Left out once it is pasted back, and undone until the table is empty:
    // done again, it is the one in its first place.
    let mut t = groups();
    t.paste(WITHOUT);
    t.paste(PSA);
    t.leave_out(2, 2);
    (0..3).for_each(|_| t.undo());
    t.redo();
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 1));
    // Emptied and typed again, with another name on the way.
    t.type_in(2, 2, "");
    t.type_in(0, 2, "DHT");
    assert_eq!(asks(&t), 0);
    t.type_in(2, 2, "17.8");
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 1));
    // Two wells, or two columns, with the same names are two.
    let mut t = left_out();
    t.paste(WITHOUT);
    t.paste(PSA);
    t.type_in(0, 2, "Vehicle");
    t.leave_out(2, 1);
    t.type_in(0, 2, "R1881");
    assert_eq!((t.asked().left_out.len(), asks(&t)), (1, 1));
    // Into the table undone until it was empty: nothing else is struck out.
    let mut t = left_out();
    t.undo();
    t.paste("\tMock\tLPS\nDay 1\t1.5\t2.5\nDay 2\t3.5\t4.5\nDay 3\t1.7\t2.7\n");
    t.say(|m| m.one_row_is = Some(Known::told(OneRowIs::Sample)));
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 0));
    // Its row alone.
    let mut t = left_out();
    t.paste("\tVehicle\tR1881\tEnza\nExp 1\t5.2\t39.0\t12.4\nExp 3\t3.3\t30.3\t8.1\nExp 4\t3.1\t22.9\t10.0\n\t\t\t\n");
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 0));
    // One of the wells of an experiment: the others were there before.
    let wells = "\tVehicle\tR1881\nExp 1\t5.2\t39.0\nExp 1\t9.9\t38.1\nExp 1\t5.0\t40.2\nExp 2\t2.3\t17.8\nExp 2\t2.6\t18.4\n";
    let mut t = Table::pasted(wells);
    t.say(|m| m.one_row_is = Some(Known::told(OneRowIs::Well)));
    t.leave_out(2, 1);
    t.paste(&(wells.replace("Exp 1\t9.9\t38.1\n", "") + "\t\t\n"));
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 0));
    t.type_in(4, 2, "18.5");
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 0));
    // A column with another name and other numbers may be it.
    let mut t = left_out();
    t.paste(
        &PSA.replace("R1881", "DHT")
            .replace("39.0", "3.90")
            .replace("17.8", "1.78"),
    );
    assert_eq!((t.asked().left_out.len(), asks(&t)), (0, 1));
}

#[test]
fn a_control_that_is_deleted_gives_way_and_the_page_says_so() {
    let mut t = groups();
    t.compare_with("R1881");
    t.paste(WITHOUT);
    assert_eq!(t.control(), "Vehicle");
    assert_eq!(t.gone(), Some(("R1881".into(), "Vehicle".into())));
    t.undo();
    assert_eq!((t.control(), t.gone()), ("R1881".into(), None));
    // Pasted back, it is that group again: named anew too.
    t.redo();
    t.paste(PSA);
    assert_eq!((t.control(), t.gone()), ("R1881".into(), None));
    t.type_in(0, 2, "DHT");
    assert_eq!((t.control(), t.gone()), ("DHT".into(), None));
    // So do the pairs chosen.
    let pair = |a: &str, b: &str| [a.to_string(), b.to_string()];
    t.say(|m| {
        m.compare = CompareWith::Pairs;
        m.pairs = vec![pair("Vehicle", "DHT"), pair("Vehicle", "Enza")];
    });
    t.paste(WITHOUT);
    assert_eq!(t.asked().pairs, [pair("Vehicle", "Enza")]);
    let gone = |t: &Table| spec::pairs_gone(&t.facts, &t.facts.groups.value);
    assert_eq!(gone(&t), [pair("Vehicle", "DHT")]);
    t.type_in(0, 2, "MDV3100");
    t.say(|m| m.pairs.truncate(1));
    let waits = spec::waiting(&t.facts, &t.grid);
    assert_eq!(waits, Some(Waiting::NoPairs));
    t.undo();
    t.undo();
    assert_eq!(t.asked().pairs, [pair("Vehicle", "DHT")]);
}

#[test]
fn the_repeats_of_a_group_named_anew_one_by_one_keep_what_was_chosen() {
    let mut t = two();
    t.compare_with("R1881");
    t.say(|m| m.options.colours = [("R1881".to_string(), "#222222".to_string())].into());
    t.retype(&[(0, 4), (0, 5), (0, 6)], "DHT");
    assert_eq!((t.control(), t.gone()), ("DHT".into(), None));
    assert_eq!(t.asked().options.colours["DHT"], "#222222");
    for _ in 0..6 {
        t.undo();
    }
    assert_eq!(t.control(), "R1881");
    // The last first, and without emptying them.
    for col in [6, 4, 5] {
        t.type_in(0, col, "Androgen");
    }
    assert_eq!((t.control(), t.gone()), ("Androgen".into(), None));
}

#[test]
fn a_group_in_a_column_of_several_measures_named_anew_keeps_what_was_chosen() {
    let mut t = several();
    t.compare_with("LPS");
    t.retype(&[(2, 1), (4, 1), (6, 1)], "Endotoxin");
    assert_eq!((t.control(), t.gone()), ("Endotoxin".into(), None));
    // Its samples given to the other group one by one: it is gone with the
    // last.
    for row in [2, 4] {
        t.type_in(row, 1, "Vehicle");
        assert_eq!(t.gone(), None);
    }
    t.type_in(6, 1, "Vehicle");
    assert_eq!(t.gone().unwrap().0, "Endotoxin");
    t.undo();
    assert_eq!(t.gone(), None);
}

#[test]
fn a_row_of_counts_chosen_is_the_one_that_r_compares_with() {
    let mut t = counts();
    assert_eq!(t.control(), "KRAS wild-type");
    t.compare_with("KRAS mutant");
    assert_eq!(t.control(), "KRAS mutant");
    t.type_in(2, 0, "");
    t.type_in(2, 0, "KRAS G12D");
    assert_eq!((t.control(), t.gone()), ("KRAS G12D".into(), None));
    t.undo();
    t.undo();
    assert_eq!(t.control(), "KRAS mutant");
}

#[test]
fn what_means_the_event_and_the_pairs_column_follow_the_table() {
    let mut t = Table::pasted(PEOPLE);
    t.say(|m| m.survival.as_mut().unwrap().event_value = Some(Known::told("no".into())));
    let event = |t: &Table| survival::event_value(&t.facts);
    assert_eq!(event(&t).as_deref(), Some("no"));
    t.retype(&[(2, 2), (6, 2)], "0");
    assert_eq!(event(&t).as_deref(), Some("0"));
    // Matched by no column, as the person said, though Pair is there.
    t.say(|m| {
        let s = m.survival.as_mut().unwrap();
        (s.strata_column, s.strata_told, s.test) = (Some(4), true, SurvivalTest::Stratified);
    });
    let more = PEOPLE.lines().enumerate().map(|(i, line)| {
        let (name, rest) = line.split_once('\t').unwrap();
        let ward = if i == 0 {
            "Ward".into()
        } else {
            format!("W{i}")
        };
        format!("{name}\t{ward}\t{rest}\n")
    });
    t.paste(&more.collect::<String>());
    let s = t.facts.survival.clone().unwrap();
    assert_eq!((s.strata_column, s.strata_told), (Some(5), true));
}

/// Any order of edits, in every kind of table: the control, the pair and the
/// colours are those of the groups they were chosen for, and what is left
/// out is what the person left out, whatever the names are meanwhile. Each
/// number is there once, so the numbers tell which groups and which values a
/// request means.
mod any_order {
    use proptest::prelude::*;
    use proptest::test_runner::TestCaseResult;

    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Shape {
        Groups,
        Two,
        Several,
        Counts,
        /// The same with each outcome a group: these have colours only.
        Outcomes,
    }

    /// One thing that the person does. A group is the nth there is, a value
    /// the nth of its values.
    #[derive(Debug, Clone)]
    enum Edit {
        /// A name typed in each cell that has the group's, emptied first or
        /// not.
        Name(usize, usize, bool),
        Empty(usize),
        Number(usize, usize),
        /// The whole table pasted with a new group before this one, without
        /// this one, or with this one first.
        Insert(usize),
        Delete(usize),
        First(usize),
        Undo(usize),
        Redo(usize),
        LeaveOut(usize, usize),
        PutBack(usize),
        /// A deleted group pasted back, under a new name or its own; and the
        /// page's question about a value of it answered: leave it out.
        Again(usize, Option<usize>),
        Answer,
        Control(usize),
        Pair(usize, usize),
        Colour(usize),
    }

    const NEW_NAMES: [&str; 6] = ["Vehicle", "R1881", "DHT", "LPS", "Control", "Mutant"];

    fn edit() -> impl Strategy<Value = Edit> {
        let n = || 0..12usize;
        prop_oneof![
            4 => (n(), 0..NEW_NAMES.len(), any::<bool>())
                .prop_map(|(g, name, empty)| Edit::Name(g, name, empty)),
            1 => n().prop_map(Edit::Empty),
            1 => (n(), n()).prop_map(|(g, v)| Edit::Number(g, v)),
            1 => n().prop_map(Edit::Insert),
            1 => n().prop_map(Edit::Delete),
            1 => n().prop_map(Edit::First),
            3 => (1..9usize).prop_map(Edit::Undo),
            2 => (1..9usize).prop_map(Edit::Redo),
            2 => (n(), n()).prop_map(|(g, v)| Edit::LeaveOut(g, v)),
            1 => n().prop_map(Edit::PutBack),
            2 => (n(), prop::option::of(0..NEW_NAMES.len()))
                .prop_map(|(g, name)| Edit::Again(g, name)),
            1 => Just(Edit::Answer),
            2 => n().prop_map(Edit::Control),
            1 => (n(), n()).prop_map(|(a, b)| Edit::Pair(a, b)),
            1 => n().prop_map(Edit::Colour),
        ]
    }

    /// A group now: its lines (columns, or rows) and its values' cells.
    struct Place {
        id: usize,
        lines: Vec<usize>,
        values: Vec<Pos>,
    }

    struct Any {
        t: Table,
        shape: Shape,
        /// The group and the value that each number was typed for: another
        /// typed over it is the same value.
        of: BTreeMap<String, (usize, usize)>,
        fresh: usize,
        control: Option<usize>,
        pair: Option<[usize; 2]>,
        colours: BTreeMap<usize, String>,
        /// Left out now, and ever.
        out: BTreeSet<usize>,
        ever: BTreeSet<usize>,
        /// The groups deleted, as they were.
        deleted: Vec<(usize, Vec<Vec<String>>)>,
        /// Whether one of them was pasted back.
        again: bool,
    }

    impl Any {
        fn new(shape: Shape) -> Self {
            let t = match shape {
                Shape::Groups => groups(),
                Shape::Two => two(),
                Shape::Several => several(),
                Shape::Counts | Shape::Outcomes => {
                    let mut t = Table::pasted("");
                    t.facts.numbers = Some(Known::told(sandhill_proto::NumbersAre::Counts));
                    t.facts.counts = Some(super::super::counts::picked());
                    t.paste(COUNTS);
                    t.say(|m| {
                        let each = &mut m.counts.as_mut().unwrap().each_is;
                        *each = Some(Known::told(CountIs::Person));
                    });
                    t
                }
            };
            let mut any = Any {
                t,
                shape,
                of: BTreeMap::new(),
                fresh: 0,
                control: None,
                pair: None,
                colours: BTreeMap::new(),
                out: BTreeSet::new(),
                ever: BTreeSet::new(),
                deleted: Vec::new(),
                again: false,
            };
            for pos in any.values() {
                let name = any.t.grid.text(any.name_cell(any.line(pos))).to_string();
                let first = |p: &Pos| any.t.grid.text(any.name_cell(any.line(*p))) == name;
                let first = any.values().into_iter().find(first).unwrap();
                let id = any.line(first);
                let text = any.t.grid.text(pos).to_string();
                any.of.insert(text, (id, any.of.len()));
            }
            any
        }

        /// Whether a group is rows, not columns.
        fn rows(&self) -> bool {
            matches!(self.shape, Shape::Several | Shape::Counts)
        }

        fn line(&self, pos: Pos) -> usize {
            if self.rows() { pos.row } else { pos.col }
        }

        fn name_cell(&self, line: usize) -> Pos {
            match self.shape {
                Shape::Groups | Shape::Two | Shape::Outcomes => Pos::new(0, line),
                Shape::Several => Pos::new(line, 1),
                Shape::Counts => Pos::new(line, 0),
            }
        }

        fn values(&self) -> Vec<Pos> {
            let grid = &self.t.grid;
            let cells =
                (1..=grid.rows()).flat_map(|r| (1..=grid.cols()).map(move |c| Pos::new(r, c)));
            let number = |p: &Pos| grid.cell(*p).is_some_and(|c| c.number().is_some());
            cells.filter(number).collect()
        }

        fn places(&self) -> Vec<Place> {
            let mut all: Vec<Place> = Vec::new();
            for pos in self.values() {
                let (id, _) = self.of[self.t.grid.text(pos)];
                let line = self.line(pos);
                let i = all.iter().position(|p| p.id == id).unwrap_or_else(|| {
                    let (lines, values) = (Vec::new(), Vec::new());
                    all.push(Place { id, lines, values });
                    all.len() - 1
                });
                all[i].values.push(pos);
                if !all[i].lines.contains(&line) {
                    all[i].lines.push(line);
                }
            }
            all.sort_by_key(|p| p.lines[0]);
            all
        }

        fn nth(&self, n: usize) -> Option<Place> {
            let mut all = self.places();
            (!all.is_empty()).then(|| all.swap_remove(n % all.len()))
        }

        /// The name of each group, when each has one of its own.
        fn names(&self) -> Option<BTreeMap<usize, String>> {
            let mut names = BTreeMap::new();
            let all = self.places();
            for place in &all {
                let mut its = place
                    .lines
                    .iter()
                    .map(|l| self.t.grid.text(self.name_cell(*l)));
                let name = its.next()?.to_string();
                if name.is_empty() || !its.all(|n| n == name) {
                    return None;
                }
                names.insert(place.id, name);
            }
            let own: BTreeSet<&String> = names.values().collect();
            (own.len() == names.len() && names.len() > 1).then_some(names)
        }

        /// The value there.
        fn value(&self, pos: Pos) -> usize {
            self.of[self.t.grid.text(pos)].1
        }

        fn number(&mut self, group: usize, value: Option<usize>) -> String {
            self.fresh += 1;
            let text = match self.shape {
                Shape::Counts | Shape::Outcomes => format!("{}", 20 + self.fresh),
                _ => format!("{}.5", 100 + self.fresh),
            };
            self.of
                .insert(text.clone(), (group, value.unwrap_or(self.of.len())));
            text
        }

        /// The table pasted over itself with its groups' lines changed.
        fn paste(&mut self, change: impl FnOnce(&mut Self, &mut Vec<Vec<String>>)) {
            let grid = &self.t.grid;
            let (rows, cols) = (grid.rows() + 1, grid.cols() + 1);
            let rows_are_lines = self.rows();
            let turn = |t: &Vec<Vec<String>>| -> Vec<Vec<String>> {
                let across = t.iter().map(Vec::len).max().unwrap_or(0);
                let cell = |l: &Vec<String>, i: usize| l.get(i).cloned().unwrap_or_default();
                (0..across)
                    .map(|i| t.iter().map(|l| cell(l, i)).collect())
                    .collect()
            };
            let text = |r| {
                (0..cols)
                    .map(|c| grid.text(Pos::new(r, c)).to_string())
                    .collect()
            };
            let mut lines: Vec<Vec<String>> = (0..rows).map(text).collect();
            lines[0][0].clone_from(&grid.names_head);
            if !rows_are_lines {
                lines = turn(&lines);
            }
            let (count, width) = (lines.len(), lines[0].len());
            change(self, &mut lines);
            // What was there and isn't any more is emptied.
            while lines.len() < count {
                lines.push(vec![String::new(); width]);
            }
            if !rows_are_lines {
                lines = turn(&lines);
            }
            let text: Vec<String> = lines.iter().map(|l| l.join("\t") + "\n").collect();
            self.t.paste(&text.concat());
            self.forget();
        }

        fn undo(&mut self, times: usize, redo: bool) {
            for _ in 0..times {
                let done = if redo {
                    self.t.grid.redo()
                } else {
                    self.t.grid.undo()
                };
                if done {
                    self.t.follow();
                    self.forget();
                }
            }
        }

        fn edit(&mut self, edit: &Edit) {
            match *edit {
                Edit::Control(_) | Edit::Pair(..) if self.shape == Shape::Outcomes => {}
                Edit::Colour(_) if self.shape == Shape::Counts => {}
                Edit::Name(g, name, empty) => {
                    let Some(place) = self.nth(g) else { return };
                    for line in place.lines {
                        let at = self.name_cell(line);
                        if empty {
                            self.t.type_in(at.row, at.col, "");
                        }
                        self.t.type_in(at.row, at.col, NEW_NAMES[name]);
                        self.forget();
                    }
                }
                Edit::Empty(g) => {
                    let Some(place) = self.nth(g) else { return };
                    let at = self.name_cell(place.lines[0]);
                    self.t.type_in(at.row, at.col, "");
                    self.forget();
                }
                Edit::Number(g, v) => {
                    let Some(place) = self.nth(g) else { return };
                    let at = place.values[v % place.values.len()];
                    let text = self.number(place.id, Some(self.value(at)));
                    self.t.type_in(at.row, at.col, &text);
                }
                Edit::Insert(g) => {
                    let Some(place) = self.nth(g) else { return };
                    let name = self.name_cell(0);
                    self.paste(|any, lines| {
                        any.fresh += 1;
                        let id = 1000 + any.fresh;
                        let name_at = if any.rows() { name.col } else { name.row };
                        let mut new = Vec::new();
                        for line in &place.lines {
                            let mut line = lines[*line].clone();
                            for (i, cell) in line.iter_mut().enumerate() {
                                if any.of.contains_key(cell) {
                                    *cell = any.number(id, None);
                                } else if i == name_at {
                                    *cell = format!("New {id}x");
                                }
                            }
                            new.push(line);
                        }
                        let at = place.lines[0];
                        lines.splice(at..at, new);
                    });
                }
                Edit::Delete(g) => {
                    let Some(place) = self.nth(g) else { return };
                    if self.places().len() < 3 {
                        return;
                    }
                    self.paste(|any, lines| {
                        let its = place.lines.iter().map(|l| lines[*l].clone());
                        any.deleted.push((place.id, its.collect()));
                        let mut i = 0;
                        lines.retain(|_| {
                            i += 1;
                            !place.lines.contains(&(i - 1))
                        });
                    });
                }
                Edit::Again(n, name) => {
                    if self.deleted.is_empty() {
                        return;
                    }
                    let (id, mut its) = self.deleted[n % self.deleted.len()].clone();
                    let places = self.places();
                    // In an empty table its rows have no names either: with
                    // another one of its own, nobody can tell what it is.
                    if places.is_empty() || places.iter().any(|p| p.id == id) {
                        return;
                    }
                    let cell = self.name_cell(0);
                    let name_at = if self.rows() { cell.col } else { cell.row };
                    if let Some(name) = name {
                        let named = its.iter_mut().filter(|line| !line[name_at].is_empty());
                        named.for_each(|line| line[name_at] = NEW_NAMES[name].into());
                    }
                    let last = places.iter().flat_map(|p| p.lines.clone()).max();
                    let at = last.map_or(1, |l| l + 1);
                    self.again = true;
                    self.paste(|_, lines| drop(lines.splice(at..at, its)));
                }
                Edit::Answer => {
                    let asks = kept::unsettled(&self.t.facts);
                    let Some(l) = asks.first().map(|(_, l)| (*l).clone()) else {
                        return;
                    };
                    let (facts, grid) = (&mut self.t.facts, &mut self.t.grid);
                    let at = l.at.as_ref().and_then(|at| grid.at_place(at)).unwrap();
                    if kept::leave_out(facts, grid, at, l.reason.clone()) {
                        facts.left_out.retain(|o| *o != l);
                    }
                    self.t.follow();
                }
                Edit::First(g) => {
                    let Some(place) = self.nth(g) else { return };
                    let first = self.places()[0].lines[0];
                    self.paste(|_, lines| {
                        let its: Vec<_> = place.lines.iter().map(|l| lines[*l].clone()).collect();
                        let mut i = 0;
                        lines.retain(|_| {
                            i += 1;
                            !place.lines.contains(&(i - 1))
                        });
                        lines.splice(first..first, its);
                    });
                }
                Edit::Undo(n) => self.undo(n, false),
                Edit::Redo(n) => self.undo(n, true),
                Edit::LeaveOut(g, v) => {
                    let Some(place) = self.nth(g) else { return };
                    let at = place.values[v % place.values.len()];
                    let value = self.value(at);
                    let (facts, grid) = (&mut self.t.facts, &mut self.t.grid);
                    if kept::leave_out(facts, grid, at, "a spill".into()) {
                        self.out.insert(value);
                        self.ever.insert(value);
                    }
                    self.t.follow();
                }
                Edit::PutBack(n) => {
                    let there: Vec<Pos> = self
                        .values()
                        .into_iter()
                        .filter(|p| self.t.grid.left_out(*p).is_some())
                        .collect();
                    if there.is_empty() {
                        return;
                    }
                    let at = there[n % there.len()];
                    self.out.remove(&self.value(at));
                    kept::put_back(&self.t.facts, &mut self.t.grid, at);
                    self.t.follow();
                }
                Edit::Control(g) => {
                    let (Some(names), Some(place)) = (self.names(), self.nth(g)) else {
                        return;
                    };
                    self.t.compare_with(&names[&place.id]);
                    self.control = Some(place.id);
                }
                Edit::Pair(a, b) => {
                    let (Some(names), Some(a), Some(b)) = (self.names(), self.nth(a), self.nth(b))
                    else {
                        return;
                    };
                    if a.id == b.id {
                        return;
                    }
                    let pair = [names[&a.id].clone(), names[&b.id].clone()];
                    self.t.followed.picks_pairs();
                    self.t.say(|m| m.pairs = vec![pair]);
                    self.pair = Some([a.id, b.id]);
                }
                Edit::Colour(g) => {
                    let (Some(names), Some(place)) = (self.names(), self.nth(g)) else {
                        return;
                    };
                    self.fresh += 1;
                    let colour = format!("#{:06}", self.fresh);
                    let name = names[&place.id].clone();
                    self.t.say(|m| {
                        m.options.colours.insert(name, colour.clone());
                    });
                    self.colours.insert(place.id, colour);
                }
            }
        }

        /// After each change, what can't be told any more: which of two groups was chosen, once
        /// their repeats had one name; and one that was deleted, once
        /// another is named as it was.
        fn forget(&mut self) {
            let all = self.places();
            let shown = |p: &Place| -> BTreeSet<String> {
                let name = |l: &usize| self.t.grid.text(self.name_cell(*l)).to_string();
                p.lines.iter().map(name).filter(|n| !n.is_empty()).collect()
            };
            let shown: Vec<BTreeSet<String>> = all.iter().map(shown).collect();
            let two = |i: usize| shown[..i].iter().any(|o| !o.is_disjoint(&shown[i]));
            if matches!(self.shape, Shape::Two | Shape::Several) && (0..all.len()).any(two) {
                (self.control, self.pair) = (None, None);
                self.colours.clear();
            }
            let facts = &self.t.facts;
            let taken = |id: usize, name: &str| {
                all.iter().all(|p| p.id != id) && shown.iter().any(|s| s.contains(name))
            };
            let control = facts.counts.as_ref().map_or(&facts.control, |c| &c.control);
            if self
                .control
                .is_some_and(|id| taken(id, &control.as_ref().unwrap().value))
            {
                self.control = None;
            }
            if self
                .pair
                .is_some_and(|[a, b]| taken(a, &facts.pairs[0][0]) || taken(b, &facts.pairs[0][1]))
            {
                self.pair = None;
            }
        }

        fn check(&self) -> TestCaseResult {
            let t = &self.t;
            // What is left out needs no names.
            let there: BTreeSet<usize> = self.values().iter().map(|p| self.value(*p)).collect();
            let out: BTreeSet<usize> = self.out.intersection(&there).copied().collect();
            let left = t.grid.left_cells().into_iter().map(|(p, _)| p);
            let left = left.filter(|p| !t.grid.text(*p).is_empty());
            let left: BTreeSet<usize> = left.map(|p| self.value(p)).collect();
            let at = |l: &sandhill_proto::LeftOut| {
                self.value(t.grid.at_place(l.at.as_ref().unwrap()).unwrap())
            };
            // One that went with its group and came back with it is asked for
            // until it is answered; without that, none is.
            let waiting = kept::unsettled(&t.facts);
            let waiting: BTreeSet<usize> = waiting.into_iter().map(|(_, l)| at(l)).collect();
            if self.again {
                let said: BTreeSet<usize> = left.union(&waiting).copied().collect();
                prop_assert!(
                    out.is_subset(&said),
                    "counted: {:?}",
                    (&out, &left, &waiting)
                );
                prop_assert!(left.is_subset(&self.ever), "{:?}", (&left, &self.ever));
            } else {
                prop_assert_eq!(&left, &out);
                prop_assert_eq!(waiting.len(), 0);
            }
            let asked = kept::asked(&t.facts, &t.grid);
            let Some(names) = self.names() else {
                return Ok(());
            };
            prop_assert_eq!(asked.iter().map(at).collect::<BTreeSet<_>>(), left);
            let waits = spec::waiting(&t.facts, &t.grid);
            prop_assert!(
                matches!(waits, None | Some(Waiting::Few(_) | Waiting::NoValue(_))),
                "waits: {:?}",
                waits
            );
            let all = match self.shape {
                Shape::Outcomes => colours::names(&t.facts, &t.grid),
                _ => t.facts.groups.value.clone(),
            };
            let theirs: BTreeSet<&String> = names.values().collect();
            prop_assert_eq!(&all.iter().collect::<BTreeSet<_>>(), &theirs);
            // A group pasted back under a new name is another one to the page.
            if self.again {
                return Ok(());
            }
            if let Some(id) = self.control {
                let gone = spec::control_gone(&t.facts, &all);
                match names.get(&id) {
                    Some(name) => {
                        prop_assert_eq!(gone, None);
                        prop_assert_eq!(&spec::control(&t.facts, &all).unwrap(), name);
                    }
                    None => prop_assert!(gone.is_some()),
                }
            }
            if let Some([a, b]) = self.pair {
                let pair = names.get(&a).zip(names.get(&b));
                let pair = pair.map(|(a, b)| [a.clone(), b.clone()]);
                prop_assert_eq!(spec::pairs(&t.facts, &all), Vec::from_iter(pair));
            }
            let colours = colours::shown(&t.facts, &t.grid);
            for (id, colour) in &self.colours {
                if let Some(name) = names.get(id) {
                    prop_assert_eq!(colours.get(name), Some(colour));
                }
            }
            // The figure is asked for with a colour for each, once one was picked.
            if self.shape != Shape::Counts && !t.facts.options.colours.is_empty() {
                let coloured: BTreeSet<&String> = colours.keys().collect();
                prop_assert_eq!(coloured, names.values().collect::<BTreeSet<_>>());
            }
            Ok(())
        }
    }

    proptest! {
        #[test]
        fn what_was_chosen_and_left_out_stays_the_groups_own(
            shape in prop_oneof![
                Just(Shape::Groups), Just(Shape::Two), Just(Shape::Several), Just(Shape::Counts),
                Just(Shape::Outcomes)
            ],
            edits in prop::collection::vec(edit(), 1..14),
        ) {
            let mut any = Any::new(shape);
            any.check()?;
            for edit in &edits {
                any.edit(edit);
                any.check()?;
            }
        }
    }
}
