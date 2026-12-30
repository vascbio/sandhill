//! What is left out, in every kind of table that Explore has: left out as
//! the button does it, asked of the engine, and opened again. The numbers
//! are R's to judge: `crates/daemon/tests/left_out_r.rs` runs the same
//! requests (`tests/fixtures/left-out.json`) beside plain R.

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{
    CompareSpec, CurveModel, GroupResult, GroupTest, Known, LeftOut, MeasureFacts,
    OKABE_ITO_GROUPS, OneRowIs, RepeatIs, XyFacts, XyRepeat,
};

use super::grid::{Grid, Pos};
use super::session::grid_of_cells;
use super::{colours, kept, made_up, spec, xy};

/// A table as it is typed, what the person says of it, and the cell that
/// is left out. Made-up numbers.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    table: &'static str,
    said: fn(&mut MeasureFacts),
    out: Pos,
    /// Read from a file as it is, not typed in Sandhill.
    linked: bool,
}

const PSA: &str = "\tVehicle\tR1881\nExp 1\t5.2\t39.0\nExp 2\t9.9\t17.8\nExp 3\t3.3\t30.3\nExp 4\t3.1\t22.9\nExp 5\t4.4\t30.2\n";
const NO_ROWS: &str = "Vehicle\tR1881\n5.2\t39.0\n9.9\t17.8\n3.3\t30.3\n3.1\t22.9\n4.4\t30.2\n";
const STANDARDS: &str = "pg/mL\tWell 1\tWell 2\tWell 3\n10\t0.11\t0.12\t0.10\n20\t0.21\t0.20\t0.22\n40\t0.41\t0.39\t0.42\n80\t0.80\t0.83\t0.79\n\t0.30\t0.70\t0.31\n\t0.51\t0.49\t0.50\n";
const STANDARDS_NAMED: &str = "\tpg/mL\tWell 1\tWell 2\tWell 3\nStandard 1\t10\t0.11\t0.12\t0.10\nStandard 2\t20\t0.21\t0.20\t0.22\nStandard 3\t40\t0.41\t0.39\t0.42\nStandard 4\t80\t0.80\t0.83\t0.79\nDonor 1\t\t0.30\t0.70\t0.31\nDonor 2\t\t0.51\t0.49\t0.50\n";
const WELLS: &str = "\tVehicle\tR1881\nExp 1\t5.2\t39.0\nExp 1\t9.9\t38.1\nExp 1\t5.0\t40.2\nExp 2\t2.3\t17.8\nExp 2\t2.6\t18.4\nExp 2\t2.1\t17.1\nExp 3\t3.3\t30.3\nExp 3\t3.1\t29.0\nExp 3\t3.6\t31.2\n";
const TWO: &str = "Treatment\tVehicle\tVehicle\tVehicle\tR1881\tR1881\tR1881\nCell line\tA\tB\tC\tA\tB\tC\nLNCaP\t1.0\t1.2\t9.9\t2.1\t2.4\t2.2\nPC-3\t1.1\t1.0\t1.3\t1.2\t1.1\t1.4\n";
const LINE: &str = "\tAge\tHbA1c\nPerson 1\t41\t5.1\nPerson 2\t52\t5.9\nPerson 3\t47\t9.9\nPerson 4\t63\t6.4\nPerson 5\t58\t6.0\nPerson 6\t35\t5.0\n";
const DOSE: &str = "Dose\tExp 1\tExp 2\tExp 3\n1\t99\t97\t98\n3\t88\t85\t90\n10\t64\t9\t66\n30\t38\t35\t41\n100\t17\t15\t20\n300\t8\t7\t10\n";
const SEVERAL: &str = "Experiment\tGroup\tIL-6\tTNF\nExp 1\tVehicle\t10.1\t4.0\nExp 1\tLPS\t25.2\t8.1\nExp 2\tVehicle\t99\t3.6\nExp 2\tLPS\t29.4\t9.0\nExp 3\tVehicle\t12.2\t4.4\nExp 3\tLPS\t24.0\t7.7\nExp 4\tVehicle\t11.0\t4.1\nExp 4\tLPS\t27.7\t8.8\n";
const PEOPLE: &str = "\tWeeks\tRelapsed\tTreatment\nPatient 1\t6\t1\t6-MP\nPatient 2\t60\t0\t6-MP\nPatient 3\t10\t1\t6-MP\nPatient 4\t22\t0\t6-MP\nPatient 5\t16\t1\t6-MP\nPatient 6\t1\t1\tPlacebo\nPatient 7\t5\t1\tPlacebo\nPatient 8\t8\t1\tPlacebo\nPatient 9\t12\t0\tPlacebo\nPatient 10\t4\t1\tPlacebo\n";
const NO_NAMES: &str = "Weeks\tRelapsed\tTreatment\n6\t1\t6-MP\n60\t0\t6-MP\n10\t1\t6-MP\n22\t0\t6-MP\n16\t1\t6-MP\n1\t1\tPlacebo\n5\t1\tPlacebo\n8\t1\tPlacebo\n12\t0\tPlacebo\n4\t1\tPlacebo\n";

fn relapsed(m: &mut MeasureFacts) {
    m.survival.as_mut().unwrap().event_value = Some(Known::told("1".into()));
}

fn cases() -> Vec<Case> {
    let mut all = vec![
        Case {
            name: "groups side by side",
            table: PSA,
            said: |m| m.one_row_is = Some(Known::told(OneRowIs::Sample)),
            out: Pos::new(2, 1),
            linked: false,
        },
        Case {
            name: "rows without names",
            table: NO_ROWS,
            said: |m| m.one_row_is = Some(Known::told(OneRowIs::Sample)),
            out: Pos::new(2, 1),
            linked: false,
        },
        Case {
            name: "wells that share a name",
            table: WELLS,
            said: |m| m.one_row_is = Some(Known::told(OneRowIs::Well)),
            out: Pos::new(2, 1),
            linked: false,
        },
        Case {
            name: "two things varied",
            table: TWO,
            said: |m| {
                m.two_way.as_mut().unwrap().repeat_is = Some(Known::told(RepeatIs::Sample));
            },
            out: Pos::new(2, 3),
            linked: false,
        },
        Case {
            name: "two measures, a line",
            table: LINE,
            said: |m| m.one_row_is = Some(Known::told(OneRowIs::Sample)),
            out: Pos::new(3, 2),
            linked: false,
        },
        Case {
            name: "a standard curve",
            table: STANDARDS_NAMED,
            said: |m| {
                let x = m.xy.as_mut().unwrap();
                x.repeat_is = Some(Known::told(XyRepeat::Wells));
                x.curve = Some(Known::told(CurveModel::StandardLine));
            },
            out: Pos::new(5, 3),
            linked: false,
        },
        Case {
            name: "a curve, X in the first column",
            table: DOSE,
            said: |m| {
                let x = m.xy.as_mut().unwrap();
                x.repeat_is = Some(Known::told(XyRepeat::Experiment));
                x.curve = Some(Known::told(CurveModel::LineLog));
                x.combine = Some("one".into());
            },
            out: Pos::new(3, 3),
            linked: false,
        },
        Case {
            name: "rows of doses read as groups",
            table: DOSE,
            said: |m| {
                m.groups_picked = true;
                m.one_row_is = Some(Known::told(OneRowIs::Sample));
                m.control = Some(Known::told("1".into()));
            },
            out: Pos::new(3, 3),
            linked: false,
        },
        Case {
            name: "several measures",
            table: SEVERAL,
            said: |m| m.one_row_is = Some(Known::told(OneRowIs::Sample)),
            out: Pos::new(3, 2),
            linked: false,
        },
        Case {
            name: "time to an event",
            table: PEOPLE,
            said: relapsed,
            out: Pos::new(2, 1),
            linked: false,
        },
        Case {
            name: "time to an event, people without names",
            table: NO_NAMES,
            said: relapsed,
            out: Pos::new(2, 1),
            linked: false,
        },
        Case {
            name: "times read as groups",
            table: PEOPLE,
            said: |m| m.groups_picked = true,
            out: Pos::new(2, 1),
            linked: false,
        },
    ];
    // The same without the rows' names, in a file of the person's own.
    let own = [
        ("rows without names", NO_ROWS),
        ("a standard curve", STANDARDS),
        ("a curve, X in the first column", DOSE),
        ("rows of doses read as groups", DOSE),
        ("time to an event, people without names", NO_NAMES),
        ("times read as groups", NO_NAMES),
    ];
    for (name, table) in own {
        let case = *all.iter().find(|c| c.name == name).unwrap();
        let linked = OWN_FILES.iter().find(|n| n.starts_with(name)).unwrap();
        all.push(Case {
            name: linked,
            table,
            linked: true,
            ..case
        });
    }
    all
}

const OWN_FILES: [&str; 6] = [
    "rows without names, in a file of one's own",
    "a standard curve, in a file of one's own",
    "a curve, X in the first column, in a file of one's own",
    "rows of doses read as groups, in a file of one's own",
    "time to an event, people without names, in a file of one's own",
    "times read as groups, in a file of one's own",
];

/// The case's table typed in Sandhill, or read from its file, with what the
/// person said of it.
fn typed(case: &Case) -> (MeasureFacts, Grid) {
    let empty = Grid::new(3, 5);
    let mut grid = empty.clone();
    if case.linked {
        grid = grid_of_cells(&cells(case.table));
    } else {
        assert!(grid.paste(case.table), "{}", case.name);
    }
    let mut facts = MeasureFacts::new(Vec::new(), !case.linked, !case.linked);
    if case.name.starts_with("two measures") {
        facts.xy = Some(xy::picked());
    }
    spec::follow(&mut facts, &empty, &grid);
    (case.said)(&mut facts);
    let before = grid.clone();
    spec::follow(&mut facts, &before, &grid);
    (facts, grid)
}

/// The same, with the case's value left out by the button.
fn left_out(case: &Case) -> (MeasureFacts, Grid) {
    let (mut facts, mut grid) = typed(case);
    let before = grid.clone();
    let done = kept::leave_out(&mut facts, &mut grid, case.out, "a spill".into());
    assert!(done, "{}: the button leaves nothing out", case.name);
    spec::follow(&mut facts, &before, &grid);
    (facts, grid)
}

fn cells(table: &str) -> Vec<Vec<String>> {
    let line = |l: &str| l.split('\t').map(String::from).collect();
    table.lines().map(line).collect()
}

/// The table's file: Sandhill's own, or the person's as it was.
fn file(case: &Case, grid: &Grid) -> String {
    if case.linked {
        return case.table.to_string();
    }
    grid.tsv()
}

fn read(case: &Case, file: &str) -> Grid {
    if case.linked {
        return grid_of_cells(&cells(file));
    }
    Grid::from_tsv(file)
}

fn request(name: &str, facts: &MeasureFacts, grid: &Grid) -> CompareSpec {
    spec::compare_spec("tables/table-1.tsv", facts, grid, "0.1.0")
        .unwrap_or_else(|| panic!("{name}: waits for {:?}", spec::waiting(facts, grid)))
}

/// The table as the session keeps it, closed and opened again.
fn opened_again(case: &Case, facts: &MeasureFacts, grid: &Grid) -> (MeasureFacts, Grid) {
    let card = serde_json::to_string(facts).unwrap();
    let mut facts = serde_json::from_str(&card).unwrap();
    let mut grid = read(case, &file(case, grid));
    kept::open(&mut facts, &mut grid);
    (facts, grid)
}

/// The requests that R is asked in the daemon's test are those that the
/// table's page sends, for every kind of table; and opened again, the
/// table sends the same.
#[test]
fn what_is_left_out_is_asked_by_its_place_and_kept_when_opened_again() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tests/fixtures/left-out.json"
    );
    let fixture: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(fixture).unwrap()).unwrap();
    let mut wrong = Vec::new();
    for case in cases() {
        let (facts, grid) = left_out(&case);
        let asked = request(case.name, &facts, &grid);
        let said = serde_json::json!({
            "name": case.name,
            "table": file(&case, &grid),
            "spec": asked,
        });
        let kept = fixture.iter().find(|f| f["name"] == case.name);
        let same = |k: &str| kept.is_some_and(|f| f[k] == said[k]);
        if !same("table") || !same("spec") {
            wrong.push(said);
        }
        let (facts, grid) = opened_again(&case, &facts, &grid);
        let again = request(case.name, &facts, &grid);
        assert_eq!(again, asked, "{}: opened again", case.name);
        assert!(kept::unsettled(&facts).is_empty() && facts.outdated.is_none());
    }
    assert!(
        wrong.is_empty(),
        "not what tests/fixtures/left-out.json has:\n{}",
        serde_json::to_string(&wrong).unwrap()
    );
}

/// What an older Sandhill kept of a table: names alone, as the button gave
/// them whatever the table was, and nothing of the rows without a name.
fn by_names(case: &Case) -> (MeasureFacts, String) {
    let (mut facts, grid) = typed(case);
    facts.unnamed = None;
    let row = grid.row_name(case.out.row - 1);
    facts.left_out = vec![LeftOut {
        row: match () {
            () if facts.several.is_some() => case.out.row.to_string(),
            () if facts.survival.is_some() && grid.names[1].is_empty() => "Row 2".into(),
            () => row,
        },
        group: match () {
            () if facts.several.is_some() => "Vehicle".into(),
            () if facts.survival.is_some() => String::new(),
            () => grid.groups[case.out.col - 1].clone(),
        },
        reason: "a spill".into(),
        measure: facts.several.is_some().then(|| "IL-6".into()),
        ..LeftOut::default()
    }];
    (facts, file(case, &grid))
}

/// The same with the result that the older Sandhill had made of it, as it
/// was typed or once it was `opened` again: a row without a name had its
/// number for a name then.
fn drawn_by_names(case: &Case, opened: bool) -> (MeasureFacts, String) {
    let (mut facts, file) = by_names(case);
    let (mut now, mut grid) = typed(case);
    if opened {
        grid = read(case, &file);
        spec::follow(&mut now, &Grid::new(0, 0), &grid);
    }
    if spec::waiting(&now, &grid).is_some() {
        now = facts.clone();
        now.left_out.clear();
    }
    let mut drawn = request(case.name, &now, &grid);
    drawn.left_out = facts.left_out.clone();
    if case.linked {
        // It counted a file's columns as if the first held the rows' names.
        if let Some(x) = &mut drawn.xy {
            x.x_column += 1;
        }
        if let Some(s) = &mut drawn.survival {
            s.time_column += 1;
        }
    }
    facts.drawn = Some(Box::new(drawn));
    (facts, file)
}

/// An older result that used other values than those left out says so, and
/// one that used the same says nothing.
#[test]
fn an_older_result_that_used_other_values_is_out_of_date() {
    let counted = |name: &str| {
        Some(format!(
            "The result made before counted {name}, which is left out."
        ))
    };
    for (case, opened) in cases().into_iter().flat_map(|c| [(c, false), (c, true)]) {
        let (mut facts, file) = drawn_by_names(&case, opened);
        let mut grid = read(&case, &file);
        kept::open(&mut facts, &mut grid);
        let expected = match (case.name, opened) {
            ("wells that share a name", _) => Some(
                "The result made before left out Exp 1, Vehicle (3 values), \
                 which are not left out here."
                    .to_string(),
            ),
            ("two measures, a line", _) => counted("Person 3, Y · HbA1c"),
            ("a curve, X in the first column", false) => counted("10, Y · Exp 2"),
            ("a curve, X in the first column", true) => {
                Some("The result made before took the rows’ numbers as X.".to_string())
            }
            ("time to an event, people without names", true) => counted("Row 2"),
            ("rows of doses read as groups", _) => counted("Exp 2, 10"),
            ("times read as groups", _) => counted("Patient 2"),
            ("a standard curve", _) => counted("Donor 1, Y · Well 2"),
            (name, _) if case.linked && name.starts_with("times read") => counted("Row 2"),
            (name, _) if case.linked && name.starts_with("rows of doses") => counted("Exp 2, 10"),
            (name, _) if case.linked && !name.starts_with("rows without") => {
                Some("The result made before read the wrong columns of the file.".to_string())
            }
            _ => None,
        };
        assert_eq!(facts.outdated, expected, "{}, opened: {opened}", case.name);
    }
}

/// An older Sandhill counted each value of an experiment in one place on its
/// own in a table of two things varied or of several measures, so its p can
/// be too small (Q1849): opened again, the result says so and is never
/// exchanged by itself. One with nothing to average, one made since and one
/// of another answer stay, and a table that could not be tested has none.
#[test]
fn an_older_result_that_counted_each_well_is_out_of_date() {
    use crate::quick::measure::words::{counted_each, counted_unnamed};
    type Change = fn(&mut MeasureFacts);
    let experiment: Change = |f| said(f, RepeatIs::Experiment);
    let subject: Change = |f| said(f, RepeatIs::Subject);
    let sample: Change = |f| said(f, RepeatIs::Sample);
    let rows: Change = |_| {};
    let anova: Change = |f| f.test = Some(GroupTest::Anova);
    let samples: Change = |f| f.one_row_is = Some(Known::told(OneRowIs::Sample));
    let wells = made_up::VIABLE.replace("Exp 3", "Exp 2");
    let lines = made_up::CYTOKINES.replace("Exp 4", "Exp 3");
    let (no_wells, no_lines) = (wells.replace("Exp 2", ""), lines.replace("Exp 3", ""));
    let each = |one| Some(counted_each(one));
    let unnamed = |one| Some(counted_unnamed(one));
    for (name, table, was, now, expected) in [
        (
            "experiments",
            &*wells,
            experiment,
            experiment,
            each("experiment"),
        ),
        ("subjects", &wells, subject, subject, each("subject")),
        ("cultures", &wells, sample, sample, None),
        ("cultures before", &wells, sample, experiment, None),
        (
            "one value each",
            made_up::VIABLE,
            experiment,
            experiment,
            None,
        ),
        (
            "no names",
            &no_wells,
            experiment,
            experiment,
            unnamed("experiment"),
        ),
        (
            "subjects, no names",
            &no_wells,
            subject,
            subject,
            unnamed("subject"),
        ),
        ("measures", &lines, rows, rows, each("experiment")),
        (
            "measures, no names",
            &no_lines,
            rows,
            rows,
            unnamed("experiment"),
        ),
        (
            "measures, one value each",
            made_up::CYTOKINES,
            rows,
            rows,
            None,
        ),
        ("measures, the one-way ANOVA", &lines, anova, anova, None),
        ("measures, samples", &lines, samples, samples, None),
    ] {
        let opened = |averaged: bool, made: bool| {
            // Asked for with these names, which the request doesn't say.
            let named = if table.contains("LNCaP") {
                made_up::VIABLE
            } else {
                made_up::CYTOKINES
            };
            let (whole, mut before) = made_up::answered(named, "table-1");
            was(&mut before);
            let (mut grid, mut facts) = made_up::answered(table, "table-1");
            now(&mut facts);
            facts.drawn = made.then(|| Box::new(request(name, &before, &whole)));
            facts.recorded = true;
            facts.averaged = averaged;
            kept::open(&mut facts, &mut grid);
            facts.outdated
        };
        assert_eq!(opened(false, true), expected, "{name}");
        assert_eq!(opened(true, true), None, "{name}, made since");
        assert_eq!(opened(false, false), None, "{name}, not tested");
    }
}

/// An older Sandhill gave a standard curve's amounts without asking how well
/// the standards tell them: opened again, such a result says so,
/// on a line as on four numbers. Other results, and one made since, stay.
#[test]
fn an_older_standard_curve_is_out_of_date() {
    for (name, table, standard) in [
        ("four numbers", made_up::IL6_ELISA, true),
        ("a line", made_up::FLAT_BCA, true),
        ("a dose", made_up::DOCETAXEL, false),
        ("two measures", made_up::HBA1C, false),
    ] {
        let (grid, mut facts) = made_up::answered(table, "table-1");
        facts.one_row_is = Some(Known::told(OneRowIs::Sample));
        let drawn = request(name, &facts, &grid);
        facts.recorded = true;
        (facts.adjusted, facts.averaged) = (true, true);
        let opened = |judged: bool, made: bool| {
            let (mut grid, mut facts) = (grid.clone(), facts.clone());
            facts.drawn = made.then(|| Box::new(drawn.clone()));
            facts.judged = judged;
            kept::open(&mut facts, &mut grid);
            facts.outdated
        };
        let said = standard.then(|| crate::quick::measure::words::NOT_JUDGED.to_string());
        assert_eq!(opened(false, true), said, "{name}");
        assert_eq!(opened(true, true), None, "{name}, made since");
        assert_eq!(opened(false, false), None, "{name}, not made");
    }
}

/// Standards that an older Sandhill read samples off, and this one doesn't: the
/// new result says so, until one of them is read off again. One that withheld
/// them already, and one made since, have nothing to say.
#[test]
fn a_result_that_withholds_what_an_older_one_gave_says_so() {
    let (grid, facts) = made_up::answered(made_up::FLAT_ELISA, "table-1");
    let drawn = request("a step", &facts, &grid);
    let result = |withheld: &str| {
        let withheld = withheld.to_string();
        let xy = sandhill_proto::XyResult {
            withheld,
            ..Default::default()
        };
        GroupResult {
            xy: Some(xy),
            ..Default::default()
        }
    };
    for (name, [judged, since, lines], withheld, said) in [
        ("a step", [true, false, false], "many curves", true),
        ("up and down", [true, false, false], "no order", true),
        ("a flat line", [true, true, false], "little change", true),
        (
            "an older flat line",
            [true, false, false],
            "little change",
            true,
        ),
        (
            "not to 20%, as before",
            [true, false, false],
            "too loose",
            false,
        ),
        ("read off", [true, false, false], "", false),
        ("a step, since", [true, true, false], "many curves", false),
        ("a flat line, since", [true; 3], "little change", false),
        ("the first", [false; 3], "many curves", false),
        ("the first flat line", [false; 3], "little change", false),
    ] {
        let mut facts = facts.clone();
        (facts.judged, facts.top_is_highest) = (judged, since);
        facts.lines_judged = lines;
        kept::made(&mut facts, drawn.clone(), &result(withheld));
        assert_eq!(facts.gave_amounts, said, "{name}");
        let now = facts.judged && facts.top_is_highest && facts.lines_judged;
        assert!(now, "{name}");
        kept::made(&mut facts, drawn.clone(), &result(withheld));
        assert_eq!(facts.gave_amounts, said, "{name}, once more");
        kept::made(&mut facts, drawn.clone(), &result(""));
        assert!(!facts.gave_amounts, "{name}, read off again");
    }
}

/// The same for a curve: an IC50, a half-life or, judged since later that day, a
/// half-maximal X that an older Sandhill gave and this one doesn't. Standards that gave amounts don't make a curve's box, nor
/// does a table that had another kind of result before.
#[test]
fn a_curve_without_the_ic50_that_an_older_one_gave_says_so() {
    let of = |table: &str| {
        let (grid, facts) = made_up::answered(table, "table-1");
        (request("the one before", &facts, &grid), facts)
    };
    let (curve, facts) = of(made_up::DOCETAXEL);
    let (standards, _) = of(made_up::FLAT_ELISA);
    let result = |silent: &[&str], withheld: &str| {
        let none = |series: &&str| sandhill_proto::XyNoResponse {
            series: series.to_string(),
            why: "little change".into(),
        };
        let xy = sandhill_proto::XyResult {
            no_response: silent.iter().map(none).collect(),
            withheld: withheld.into(),
            ..Default::default()
        };
        GroupResult {
            xy: Some(xy),
            ..Default::default()
        }
    };
    for (name, before, judged, gave, silent, said) in [
        ("older", Some(&curve), false, false, &["PC-3"][..], true),
        ("older, all given", Some(&curve), false, false, &[], false),
        ("made since", Some(&curve), true, false, &["PC-3"], false),
        ("still none", Some(&curve), true, true, &["PC-3"], true),
        ("given again", Some(&curve), true, true, &[], false),
        ("the first", None, false, false, &["PC-3"], false),
        (
            "standards before",
            Some(&standards),
            false,
            true,
            &["PC-3"],
            false,
        ),
    ] {
        let mut facts = facts.clone();
        facts.drawn = before.map(|d| Box::new(d.clone()));
        (facts.responses_judged, facts.gave_amounts) = (judged, gave);
        kept::made(&mut facts, curve.clone(), &result(silent, ""));
        assert_eq!(facts.gave_amounts, said, "{name}");
        assert!(facts.responses_judged, "{name}");
        kept::made(&mut facts, standards.clone(), &result(&[], "little change"));
        assert!(!facts.gave_amounts, "{name}, then standards");
    }
    let mut filled = curve.clone();
    filled.xy.as_mut().unwrap().model = Some(sandhill_proto::CurveModel::Saturating);
    let none = result(&["PC-3"], "");
    // What stood before, whether each was judged by then, the curve now.
    for (name, before, curves, saturating, now, said) in [
        ("a plateau given", &filled, true, false, &filled, true),
        ("long before", &filled, false, false, &filled, true),
        ("judged since", &filled, true, true, &filled, false),
        ("an IC50, judged", &curve, true, false, &curve, false),
        ("another curve now", &curve, true, false, &filled, false),
        ("a dose curve now", &filled, true, false, &curve, false),
    ] {
        let mut facts = facts.clone();
        facts.drawn = Some(Box::new(before.clone()));
        (facts.responses_judged, facts.saturating_judged) = (curves, saturating);
        kept::made(&mut facts, now.clone(), &none);
        assert_eq!(facts.gave_amounts, said, "{name}");
        assert!(facts.saturating_judged, "{name}");
        kept::made(&mut facts, now.clone(), &none);
        assert_eq!(facts.gave_amounts, said, "{name}, once more");
    }
    let mut decay = curve.clone();
    decay.xy.as_mut().unwrap().model = Some(sandhill_proto::CurveModel::Decay);
    // Whether each was judged by then, and why there is none now.
    for (name, curves, directions, why, said) in [
        ("one goes up", true, false, "one wrong way", true),
        (
            "one goes up, long before",
            false,
            false,
            "one wrong way",
            true,
        ),
        (
            "one goes up, judged since",
            true,
            true,
            "one wrong way",
            false,
        ),
        ("all go up, judged", true, false, "wrong way", false),
        ("all go up, long before", false, false, "wrong way", true),
    ] {
        let mut none = none.clone();
        none.xy.as_mut().unwrap().no_response[0].why = why.into();
        let mut facts = facts.clone();
        facts.drawn = Some(Box::new(decay.clone()));
        (facts.responses_judged, facts.directions_judged) = (curves, directions);
        kept::made(&mut facts, decay.clone(), &none);
        assert_eq!(facts.gave_amounts, said, "{name}");
        assert!(facts.directions_judged, "{name}");
        kept::made(&mut facts, decay.clone(), &none);
        assert_eq!(facts.gave_amounts, said, "{name}, once more");
    }
}

/// An older Sandhill could have a dose curve that rises upside down: opened
/// again, its result says so, of four numbers and three. One that falls, five
/// numbers and one made since stay.
#[test]
fn an_older_dose_curve_that_rises_is_out_of_date() {
    use CurveModel::{Dose3, Dose4, Dose5};
    for (name, table, model, upside_down) in [
        ("four that rise", made_up::DOCETAXEL_KILLED, Dose4, true),
        ("three that rise", made_up::DOCETAXEL_KILLED, Dose3, true),
        ("five that rise", made_up::DOCETAXEL_KILLED, Dose5, false),
        ("four that fall", made_up::DOCETAXEL, Dose4, false),
    ] {
        let (grid, mut facts) = made_up::answered(table, "table-1");
        facts.xy.as_mut().unwrap().curve = Some(Known::told(model));
        facts.drawn = Some(Box::new(request(name, &facts, &grid)));
        facts.recorded = true;
        (facts.adjusted, facts.averaged, facts.judged) = (true, true, true);
        let opened = |since: bool| {
            let (mut grid, mut facts) = (grid.clone(), facts.clone());
            facts.top_is_highest = since;
            kept::open(&mut facts, &mut grid);
            facts.outdated
        };
        let said = upside_down.then(|| crate::quick::measure::words::UPSIDE_DOWN.to_string());
        assert_eq!(opened(false), said, "{name}");
        assert_eq!(opened(true), None, "{name}, made since");
    }
}

/// A standard curve of fluorescence from before its wells could be weighted
/// (Juanjose, 2026-12-29: “打开旧结果仍是旧数”): opened again it is asked for as
/// it was made, and says so, until the person picks. Absorbance, a line, a
/// table without a result and a curve made since have nothing to keep.
#[test]
fn an_older_fluorescence_curve_stays_as_it_was_made() {
    use sandhill_proto::CurveWeights;
    let opened = |table: &str, model: Option<CurveModel>, made: Option<bool>| {
        let (mut grid, mut facts) = made_up::answered(table, "table-1");
        if let Some(model) = model {
            facts.xy.as_mut().unwrap().curve = Some(Known::told(model));
        }
        let mut drawn = request("made", &facts, &grid);
        if made == Some(false) {
            drawn.xy.as_mut().unwrap().weights = None;
        }
        facts.recorded = true;
        (facts.adjusted, facts.averaged) = (true, true);
        facts.judged = made == Some(true);
        facts.drawn = made.map(|_| Box::new(drawn));
        kept::open(&mut facts, &mut grid);
        let asked = request("asked", &facts, &grid).xy.unwrap().weights;
        let as_before = xy::weighs_as_before(facts.xy.as_ref().unwrap());
        (asked, as_before, facts, grid)
    };
    let thousandths = made_up::IL6_ELISA.replace("\t2.169\t2.140", "\t2169\t2140");
    let (equal, auto) = (Some(CurveWeights::Equal), Some(CurveWeights::Auto));
    let (beads, before) = (made_up::IL6_BEADS, Some(false));
    let line = Some(CurveModel::StandardLine);
    for (what, table, model, made, asked, as_before) in [
        ("before", beads, None, before, equal, true),
        ("a high standard", &*thousandths, None, before, equal, true),
        ("since", beads, None, Some(true), auto, false),
        ("no result", beads, None, None, auto, false),
        ("absorbance", made_up::IL6_ELISA, None, before, auto, false),
        ("a line", beads, line, before, None, false),
    ] {
        let got = opened(table, model, made);
        assert_eq!((got.0, got.1), (asked, as_before), "{what}");
        // Its own box says what to look at.
        let said = (made == Some(false) && !as_before)
            .then(|| crate::quick::measure::words::NOT_JUDGED.to_string());
        assert_eq!(got.2.outdated, said, "{what}");
    }

    // Answered, it is as picked, also when opened once more.
    let (_, _, facts, grid) = opened(beads, None, before);
    for picked in [None, Some(Known::told(CurveWeights::Equal))] {
        let (mut facts, mut grid) = (facts.clone(), grid.clone());
        facts.xy.as_mut().unwrap().weights = picked.clone();
        facts.drawn = Some(Box::new(request("again", &facts, &grid)));
        facts.judged = true;
        kept::open(&mut facts, &mut grid);
        let x = facts.xy.as_ref().unwrap();
        assert!(
            x.weights == picked && !xy::weighs_as_before(x),
            "{picked:?}"
        );
    }
}

/// An older Sandhill gave the p of several curves' comparisons without the
/// adjustment that its methods named: opened again, such a result says so.
/// One comparison, curves without a test and a result made since stay.
#[test]
fn an_older_result_of_several_curves_is_out_of_date() {
    type Change = fn(&mut XyFacts);
    let as_is: Change = |_| {};
    let every: Change = |x| x.compare = Some("all".into());
    let three = made_up::three_lines();
    let one_short = three.replacen("Exp 1\tExp 2\tExp 3\n", "Exp 1\tExp 1\tExp 1\n", 1);
    for (name, table, change, tests) in [
        ("two", made_up::DOCETAXEL, as_is, 1),
        ("three", &three, as_is, 2),
        ("two, every number", made_up::DOCETAXEL, every, 4),
        ("three, every number", &three, every, 8),
        (
            "two, the bottom fixed",
            made_up::DOCETAXEL,
            |x| {
                x.compare = Some("all".into());
                x.fix_bottom = Some(0.0);
            },
            3,
        ),
        (
            "two, three numbers",
            made_up::DOCETAXEL,
            |x| {
                x.compare = Some("all".into());
                x.curve = Some(Known::told(CurveModel::Dose3));
            },
            3,
        ),
        ("one of one experiment", &one_short, as_is, 1),
        ("nothing", &three, |x| x.compare = Some("none".into()), 0),
        (
            "one curve each",
            &three,
            |x| x.combine = Some("one".into()),
            0,
        ),
        (
            "wells",
            &three,
            |x| x.repeat_is = Some(Known::told(XyRepeat::Wells)),
            0,
        ),
        ("one series", made_up::ENZA_DOSE, every, 0),
        ("a decay", made_up::MYC_ACTD, every, 0),
    ] {
        let (grid, mut facts) = made_up::answered(table, "table-1");
        change(facts.xy.as_mut().unwrap());
        let drawn = request(name, &facts, &grid);
        assert_eq!(
            super::xy::tests_made(drawn.xy.as_ref().unwrap()),
            tests,
            "{name}"
        );
        facts.recorded = true;
        let opened = |adjusted: bool, made: bool| {
            let (mut grid, mut facts) = (grid.clone(), facts.clone());
            facts.drawn = made.then(|| Box::new(drawn.clone()));
            facts.adjusted = adjusted;
            kept::open(&mut facts, &mut grid);
            facts.outdated
        };
        let said = (tests > 1).then(|| crate::quick::measure::words::NOT_ADJUSTED.to_string());
        assert_eq!(opened(false, true), said, "{name}");
        assert_eq!(opened(true, true), None, "{name}, made since");
        assert_eq!(opened(false, false), None, "{name}, not tested");
    }
}

/// What each repeat is, answered.
fn said(facts: &mut MeasureFacts, each: RepeatIs) {
    facts.two_way.as_mut().unwrap().repeat_is = Some(Known::told(each));
}

/// Another control picked in an older table: that of counts was kept where R
/// never had it, and either result could stay the one against the old
/// control. The pick is used, and the older result says so.
#[test]
fn a_control_picked_in_an_older_table_is_used_and_its_result_out_of_date() {
    let line = "The result made before compared with";
    let older = |table: &str, picked: &str| {
        let (mut grid, mut facts) = made_up::answered(table, "table-1");
        facts.unnamed = None;
        facts.typed = true;
        facts.control = Some(Known::told(picked.into()));
        kept::open(&mut facts, &mut grid);
        (facts, grid)
    };
    let (facts, grid) = older(made_up::CETUXIMAB, "KRAS mutant");
    let said = format!("{line} KRAS wild-type, not KRAS mutant.");
    assert_eq!(facts.outdated.as_deref(), Some(&*said));
    let asked = request("counts", &facts, &grid).counts.unwrap();
    assert_eq!(asked.control.as_deref(), Some("KRAS mutant"));

    let (facts, grid) = older(made_up::PSA, "R1881");
    let said = format!("{line} Vehicle, not R1881.");
    assert_eq!(facts.outdated.as_deref(), Some(&*said));
    let asked = request("groups", &facts, &grid);
    assert_eq!(asked.control.as_deref(), Some("R1881"));

    // The one that the result was against; a column's name, picked while the
    // numbers were read as measurements; and one that is no row any more.
    for (table, picked) in [
        (made_up::CETUXIMAB, "KRAS wild-type"),
        (made_up::PSA, "Vehicle"),
        (made_up::CETUXIMAB, "Responded"),
    ] {
        let (facts, grid) = older(table, picked);
        let groups = spec::group_names(&facts, &grid);
        assert_eq!(facts.outdated, None, "{picked}");
        assert_eq!(spec::control_gone(&facts, &groups), None, "{picked}");
    }
    let (facts, grid) = older(made_up::CETUXIMAB, "KRAS G12D");
    let groups = spec::group_names(&facts, &grid);
    let gone = ("KRAS G12D".into(), "KRAS wild-type".into());
    assert_eq!(spec::control_gone(&facts, &groups), Some(gone));
    assert_eq!(facts.outdated, None);
    // Each pair of three rows is compared: no pick changes that.
    for picked in ["Stage III", "Stage I"] {
        let (facts, grid) = older(made_up::STAGES, picked);
        let groups = spec::group_names(&facts, &grid);
        assert_eq!(groups.len(), 3);
        assert_eq!(facts.outdated, None, "{picked}");
        assert_eq!(spec::control_gone(&facts, &groups), None, "{picked}");
    }
}

/// An older table whose rows had no names, opened and changed again there:
/// it may have taken the rows' numbers as X. Nobody can tell from the
/// file, so the page asks.
#[test]
fn an_older_table_whose_x_became_the_rows_numbers_is_asked_about() {
    let asked = [
        ("rows without names", kept::OrElse::NoX),
        (
            "a curve, X in the first column",
            kept::OrElse::FirstColumn("Dose".into()),
        ),
    ];
    for (name, or_else) in asked {
        let case = cases().into_iter().find(|c| c.name == name).unwrap();
        let (mut facts, file) = by_names(&case);
        facts.left_out.clear();
        // As the older Sandhill opened it again: the numbers are the names.
        let grid = Grid::from_tsv(&file);
        facts.unnamed = Some(Vec::new());
        spec::follow(&mut facts, &Grid::new(0, 0), &grid);
        let x = facts.xy.as_mut().unwrap();
        assert!(x.x_in_names, "{name}");
        x.repeat_is = Some(Known::told(XyRepeat::Experiment));
        x.curve = Some(Known::told(CurveModel::LineLog));
        facts.drawn = Some(Box::new(request(name, &facts, &grid)));
        facts.unnamed = None;
        for names_are_x in [true, false] {
            let (mut facts, mut grid) = (facts.clone(), grid.clone());
            kept::open(&mut facts, &mut grid);
            let waits = Some(spec::Waiting::WhichX(or_else.clone()));
            assert_eq!(spec::waiting(&facts, &grid), waits);
            let before = grid.clone();
            kept::answer_x(&mut facts, &mut grid, names_are_x);
            spec::follow(&mut facts, &before, &grid);
            // Said once, and kept.
            let (again, opened) = opened_again(&case, &facts, &grid);
            for (facts, grid) in [(&facts, &grid), (&again, &opened)] {
                assert_eq!(kept::which_x(facts, grid), None);
                let x = facts.xy.as_ref().map(|x| x.x_in_names);
                let expected = match (names_are_x, &or_else) {
                    (true, _) => Some(true),
                    (false, kept::OrElse::FirstColumn(_)) => Some(false),
                    (false, kept::OrElse::NoX) => None,
                };
                assert_eq!(x, expected, "{name}");
                assert_eq!(facts.outdated.is_some(), !names_are_x);
            }
        }
    }
}

#[test]
fn an_older_table_leaves_out_what_its_names_fit_and_says_what_they_do_not() {
    for case in cases() {
        let (mut facts, file) = by_names(&case);
        let mut grid = read(&case, &file);
        kept::open(&mut facts, &mut grid);
        let waiting: Vec<LeftOut> = kept::unsettled(&facts)
            .into_iter()
            .map(|(_, l)| l.clone())
            .collect();
        // Three wells, or three repeats, have the names that it kept.
        let several = [("wells that share a name", 3), ("two things varied", 3)];
        match several.iter().find(|(name, _)| *name == case.name) {
            Some((_, fitting)) => {
                assert_eq!(waiting.len(), 1, "{}", case.name);
                assert_eq!(kept::fitting(&waiting[0], &facts, &grid), *fitting);
                assert!(kept::asked(&facts, &grid).is_empty(), "{}", case.name);
            }
            None => {
                assert_eq!(waiting, [], "{}", case.name);
                let (new, _) = left_out(&case);
                assert_eq!(facts.left_out, new.left_out, "{}", case.name);
                assert_eq!(kept::asked(&facts, &grid).len(), 1, "{}", case.name);
            }
        }
    }
}

/// The colours picked in Options… go to R by the names that its figure has,
/// in every kind of table.
#[test]
fn every_kind_of_figure_is_asked_for_in_the_colours_picked() {
    for case in cases() {
        let (mut facts, grid) = typed(&case);
        let names = colours::names(&facts, &grid);
        facts.options.colours = colours::in_order(&names, &OKABE_ITO_GROUPS);
        let asked = request(case.name, &facts, &grid);
        let of_xy =
            |xy: &sandhill_proto::XySpec| xy.series.iter().map(|s| s.name.clone()).collect();
        let drawn = match (&asked.xy, &asked.survival) {
            (Some(xy), _) => of_xy(xy),
            (_, Some(survival)) => survival.groups.clone(),
            _ => asked.groups.clone(),
        };
        let picked: Vec<String> = asked.options.colours.into_keys().collect();
        assert_eq!(
            BTreeSet::from_iter(picked),
            BTreeSet::from_iter(drawn),
            "{}",
            case.name
        );
        let scheme = colours::scheme(&facts, &facts.options, &names);
        assert_eq!(scheme, "Colour-blind safe", "{}", case.name);
        // Until 26 December 2026 an unnamed curve's was kept by no name.
        if facts.xy.is_some() && names.len() == 1 {
            let old = BTreeMap::from([(String::new(), "#222222".to_string())]);
            facts.options.colours = old;
            let asked = request(case.name, &facts, &grid).options.colours;
            assert_eq!(asked[&names[0]], "#222222", "{}", case.name);
        }
    }
}

/// A file with no names over its columns: R would take its first row for
/// them, so the table waits and says so.
#[test]
fn a_file_without_headings_waits_for_names() {
    let mut facts = MeasureFacts::new(Vec::new(), true, false);
    let rows = DOSE.split_once('\n').unwrap().1;
    let grid = grid_of_cells(&cells(rows));
    spec::follow(&mut facts, &Grid::new(0, 0), &grid);
    assert_eq!(
        spec::waiting(&facts, &grid),
        Some(spec::Waiting::NoHeadings)
    );
}
