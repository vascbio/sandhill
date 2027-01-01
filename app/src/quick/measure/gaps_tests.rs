//! Tables with a cell or two empty: the layout that was read or picked
//! stays, and what is missing is said (Juanjose, 2026-12-27).

use proptest::prelude::*;
use proptest::sample::subsequence;
use sandhill_proto::{Known, MeasureFacts, OneRowIs, XyKind};

use super::grid::{Grid, Pos};
use super::made_up::{
    CETUXIMAB, COLONIES, CRP, CYTOKINES, DOCETAXEL, ENZA_DOSE, HBA1C, IL6_ELISA, LUCIFERASE,
    MYC_ACTD, PSA, REMISSION, REMISSION_PAIRS, STAGES, VIABILITY4, VIABLE,
};
use super::{layouts, spec, survival, words, xy};

/// The layout a table is read as, in a few words.
fn layout(f: &MeasureFacts) -> String {
    if let Some(s) = &f.survival {
        return format!(
            "survival {:?}, time {}, event {}, by {:?}",
            s.layout, s.time_column, s.event_column, s.group_column
        );
    }
    if let Some(x) = &f.xy {
        let place = if x.x_in_names { "names" } else { "column 1" };
        return format!("x and y {:?}, X in the {place}", x.kind);
    }
    if f.counts.is_some() {
        return "counts".into();
    }
    if f.several.is_some() {
        return "several measures".into();
    }
    if f.two_way.is_some() {
        return "two things varied".into();
    }
    format!("groups {:?}", f.groups.value)
}

/// The table pasted, X and Y picked for it first or not.
fn pasted(text: &str, picked: bool) -> (Grid, MeasureFacts) {
    let mut g = Grid::new(3, 5);
    g.paste(text);
    let mut f = MeasureFacts::new(Vec::new(), true, true);
    f.xy = picked.then(xy::picked);
    spec::follow(&mut f, &Grid::new(3, 5), &g);
    (g, f)
}

/// `text` with the first cell of the rows `gone` (from 1, under the
/// heading) emptied, or its second when the rows are named.
fn without(text: &str, gone: &[usize], col: usize) -> String {
    text.lines()
        .enumerate()
        .map(|(r, line)| {
            let mut cells: Vec<&str> = line.split('\t').collect();
            if gone.contains(&r) {
                cells[col] = "";
            }
            cells.join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every drawing's table as it is read, so that a rule loosened for a gap
/// takes none of them from its layout.
#[test]
fn every_drawings_table_keeps_its_layout() {
    for (name, text, read) in [
        ("PSA", PSA, r#"groups ["Vehicle", "R1881", "R1881 + Enza"]"#),
        ("CYTOKINES", CYTOKINES, "several measures"),
        ("VIABLE", VIABLE, "two things varied"),
        (
            "LUCIFERASE",
            LUCIFERASE,
            r#"groups ["Vehicle", "R1881", "R1881 + Enza"]"#,
        ),
        ("CRP", CRP, r#"groups ["Before", "Day 2", "Day 7"]"#),
        ("DOCETAXEL", DOCETAXEL, "x and y Curve, X in the column 1"),
        ("ENZA_DOSE", ENZA_DOSE, "x and y Curve, X in the column 1"),
        (
            "HBA1C",
            HBA1C,
            r#"groups ["Mean glucose (mmol/L)", "HbA1c (%)"]"#,
        ),
        (
            "IL6_ELISA",
            IL6_ELISA,
            "x and y Standard, X in the column 1",
        ),
        ("MYC_ACTD", MYC_ACTD, "x and y Curve, X in the column 1"),
        (
            "REMISSION",
            REMISSION,
            "survival Rows, time 1, event 2, by Some(3)",
        ),
        (
            "REMISSION_PAIRS",
            REMISSION_PAIRS,
            "survival Rows, time 2, event 3, by Some(4)",
        ),
        ("CETUXIMAB", CETUXIMAB, "counts"),
        ("STAGES", STAGES, "counts"),
        (
            "COLONIES",
            COLONIES,
            r#"groups ["siCtrl", "siKRAS", "siKRAS + Cetuximab"]"#,
        ),
        ("VIABILITY4", VIABILITY4, "x and y Curve, X in the column 1"),
    ] {
        let (_, f) = pasted(text, false);
        assert_eq!(layout(&f), read, "{name}");
    }
    assert_eq!(
        layout(&pasted(HBA1C, true).1),
        "x and y Line, X in the column 1"
    );
}

/// A file with an empty X, opened as it is.
#[test]
fn an_empty_x_is_missing_and_not_a_sample() {
    // Two measures of the same people, X and Y picked: any one X empty.
    for person in 1..=24 {
        let (g, f) = pasted(&without(HBA1C, &[person], 1), true);
        assert_eq!(
            layout(&f),
            "x and y Line, X in the column 1",
            "person {person}"
        );
        assert_eq!(missing(&g, &f), 1, "person {person}");
        assert_eq!(xy::values(&g, &f).len(), 23, "person {person}");
        // Nobody picked it: groups side by side, as with every number.
        let (_, f) = pasted(&without(HBA1C, &[person], 1), false);
        assert!(f.xy.is_none(), "person {person}: {}", layout(&f));
    }
    // Found by the rule under this: weights going up, the last one empty.
    let up = "\tWeight\tHbA1c\nPerson 1\t30.1\t0.1\nPerson 2\t43.2\t0.1\nPerson 3\t59.2\t0.1\nPerson 4\t82.6\t0.1\nPerson 5\t\t0.1";
    let (_, f) = pasted(up, true);
    assert_eq!(layout(&f), "x and y Line, X in the column 1");
    // Doses, and two series of them; times. The first row of DOCETAXEL
    // names the repeats.
    for (text, rows) in [
        (ENZA_DOSE, 1..=9),
        (VIABILITY4, 1..=4),
        (MYC_ACTD, 1..=7),
        (DOCETAXEL, 2..=9),
    ] {
        for row in rows {
            let (g, f) = pasted(&without(text, &[row], 0), false);
            assert_eq!(
                layout(&f),
                "x and y Curve, X in the column 1",
                "row {row} of {text}"
            );
            assert_eq!(missing(&g, &f), 1, "row {row} of {text}");
        }
    }
    // Groups side by side with fewer values in the first one.
    let (_, f) = pasted(
        "\tVehicle\tR1881\nRow 1\t9.1\t20.5\nRow 2\t7.4\t31.2\nRow 3\t8.8\t27.7\nRow 4\t10.2\t25.1\nRow 5\t\t29.9\nRow 6\t\t30.3",
        false,
    );
    assert_eq!(layout(&f), r#"groups ["Vehicle", "R1881"]"#);
    let (_, f) = pasted(
        "Vehicle\tR1881\n7.4\t20.5\n8.8\t31.2\n9.1\t27.7\n10.2\t25.1\n\t29.9\n\t30.3",
        false,
    );
    assert_eq!(layout(&f), r#"groups ["Vehicle", "R1881"]"#);
}

fn said(g: &Grid, f: &MeasureFacts) -> Option<String> {
    let x = f.xy.as_ref().expect("X and Y");
    xy::no_x(g, &xy::read(g, x).expect("its layout"))
}

fn missing(g: &Grid, f: &MeasureFacts) -> usize {
    let x = f.xy.as_ref().expect("X and Y");
    xy::missing(g, &xy::read(g, x).expect("its layout"))
}

/// A standard curve is one still: its samples have no X, by the
/// standards' names or by their steps.
#[test]
fn a_standard_curves_samples_have_no_x() {
    let standard = "x and y Standard, X in the column 1";
    // The rows' names say it, whatever the concentrations are.
    let odd = "Sample\tProtein (mg/mL)\tWell 1\nBlank\t0\t0.05\nStandard 1\t0.13\t0.11\nStandard 2\t0.27\t0.2\nStandard 3\t0.55\t0.41\nStandard 4\t1.4\t0.9\nLysate 1\t\t0.35\nLysate 2\t\t0.5";
    // Or their steps: a BCA's, a Bradford's, threefold with rounding; the
    // samples under the standards, or over them.
    let bca = "\tBSA (µg/mL)\tWell 1\tWell 2\nA\t2000\t2.1\t2.2\nB\t1500\t1.7\t1.6\nC\t1000\t1.2\t1.2\nD\t750\t1.0\t0.9\nE\t500\t0.7\t0.7\nF\t250\t0.4\t0.4\nG\t125\t0.3\t0.3\nH\t25\t0.1\t0.1\nI\t0\t0.1\t0.1\nLysate 1\t\t0.8\t0.8";
    let bradford = "\tBSA (mg/mL)\tA595\nLysate 1\t\t0.41\nLysate 2\t\t0.52\nS1\t0\t0.05\nS2\t0.125\t0.1\nS3\t0.25\t0.2\nS4\t0.5\t0.35\nS5\t0.75\t0.5\nS6\t1\t0.62\nS7\t1.5\t0.8\nS8\t2\t0.95";
    let threefold = "\tIL-6 (pg/mL)\tOD\nA1\t1000\t2.2\nA2\t333\t1.6\nA3\t111\t0.9\nA4\t37\t0.4\nA5\t12.3\t0.2\nA6\t4.1\t0.1\nP1\t\t0.6";
    let unnamed = "IL-6 (pg/mL)\tWell 1\tWell 2\n400\t2.169\t2.140\n200\t1.527\t1.629\n100\t1.049\t1.051\n50\t0.623\t0.651\n25\t0.4\t0.4\n\t0.8\t0.8\n\t1.2\t1.3";
    for text in [IL6_ELISA, odd, bca, bradford, threefold, unnamed] {
        let (g, f) = pasted(text, false);
        assert_eq!(layout(&f), standard, "{text}");
        assert_eq!(missing(&g, &f), 0, "{text}");
        assert_eq!(layout(&pasted(text, true).1), standard, "{text}, picked");
    }
    // Typed row by row, X and Y picked first: a line until a sample is
    // there, then a standard curve.
    let mut g = Grid::new(4, 6);
    let mut f = MeasureFacts::new(Vec::new(), true, true);
    f.xy = Some(xy::picked());
    let lines: Vec<Vec<&str>> = IL6_ELISA.lines().map(|l| l.split('\t').collect()).collect();
    for (r, line) in lines.iter().enumerate() {
        for (c, text) in line.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
            let was = g.clone();
            g.set(Pos::new(r, c), text);
            spec::follow(&mut f, &was, &g);
        }
    }
    assert_eq!(layout(&f), standard);
}

/// An X emptied in the page: what the table was read as, it still is.
fn empty_x(g: &mut Grid, f: &mut MeasureFacts, rows: &[usize]) {
    let was = g.clone();
    let x = f.xy.as_ref().expect("X and Y");
    let col = usize::from(!x.x_in_names);
    let first = xy::data_rows(g)[0];
    for r in rows {
        g.set(Pos::new(first + r + 1, col), "");
    }
    spec::follow(f, &was, g);
}

#[test]
fn a_page_says_which_rows_have_no_x() {
    let (mut g, mut f) = pasted(HBA1C, true);
    f.one_row_is = Some(Known::told(OneRowIs::Sample));
    empty_x(&mut g, &mut f, &[4]);
    assert_eq!(layout(&f), "x and y Line, X in the column 1");
    assert_eq!(spec::waiting(&f, &g), None);
    assert_eq!(
        said(&g, &f).as_deref(),
        Some("Person 5 has no X: its values are not used.")
    );
    // Typed again, or undone: as it was.
    assert!(g.undo());
    let was = g.clone();
    spec::follow(&mut f, &was, &g);
    assert!(!f.xy.as_ref().unwrap().stays);
    assert_eq!(said(&g, &f), None);
}

/// `text` with the X of row `row` (from 1, under the headings) as `x`.
fn with_x(text: &str, row: usize, col: usize, x: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut cells: Vec<&str> = lines[row].split('\t').collect();
    cells[col] = x;
    lines[row] = cells.join("\t");
    lines.join("\n")
}

/// What the page says of the rows whose X is no number.
fn not_a_number(g: &Grid, f: &MeasureFacts) -> Option<String> {
    let x = f.xy.as_ref().expect("X and Y");
    xy::not_x(g, &xy::read(g, x).expect("its layout"))
}

/// One X that is no number, mistyped or a name, changes no other row
/// (Juanjose, 2026-12-27, Q1665): the table is read by its other X's, and
/// that row is not used and said. It had made the table groups side by
/// side, the doses one of them.
#[test]
fn one_x_in_words_keeps_the_layout_and_its_row_is_not_used() {
    let curve = "x and y Curve, X in the column 1";
    let numbered = "Dose\tA\tB\n1\t9\t8\n2\t7\t7\n3\t5\t6\n4\t4\t3\n5\t2\t2";
    let vehicle =
        "Docetaxel (nM)\tExp 1\tExp 2\n0\t100\t98\n0.1\t99\t97\n1\t80\t84\n10\t41\t38\n100\t9\t12";
    for (text, rows, typed, read) in [
        (ENZA_DOSE, 1..=9, "1o", curve),
        (VIABILITY4, 1..=4, "l0", curve),
        (MYC_ACTD, 1..=7, "3O", curve),
        (DOCETAXEL, 2..=9, "0.o1", curve),
        (numbered, 1..=5, "4b", curve),
        (vehicle, 1..=1, "Vehicle", curve),
        (
            IL6_ELISA,
            1..=7,
            "1oo",
            "x and y Standard, X in the column 1",
        ),
    ] {
        let col = usize::from(text == IL6_ELISA);
        for row in rows {
            let one = with_x(text, row, col, typed);
            for picked in [false, true] {
                let (g, f) = pasted(&one, picked);
                assert_eq!(layout(&f), read, "row {row} of {text}");
                let said = not_a_number(&g, &f).expect("said");
                assert!(said.contains(&format!("“{typed}” for X")), "{said}");
                assert_eq!(super::spec::open_marks(&f, &g), 0, "row {row} of {text}");
                let (all, whole) = pasted(text, picked);
                let used = xy::values(&g, &f).len();
                let per_row = xy::values(&all, &whole).len() - used;
                let cells = text.lines().nth(row).unwrap().split('\t');
                let ys = cells.skip(col + 1).filter(|c| !c.is_empty()).count();
                assert_eq!(per_row, ys, "row {row} of {text}");
            }
        }
    }
    let said = |text: &str, picked: bool| {
        let (g, f) = pasted(text, picked);
        not_a_number(&g, &f)
    };
    assert_eq!(
        said(&with_x(numbered, 4, 0, "4b"), false).as_deref(),
        Some("Row 4 has “4b” for X, which is not a number: its values are not used.")
    );
    assert_eq!(
        said(&with_x(IL6_ELISA, 3, 1, "1oo"), false).as_deref(),
        Some(
            "Standard 3 has “1oo” for X, which is not a number: its values are not used. A sample has no X at all."
        )
    );
    // Found by the property test below: with an X empty too, four X's in
    // even steps, or in no order but picked, are still read by the others.
    for (text, row, picked) in [
        (
            "Glucose (mM)\tExp 1\n0\t1\n1\t5.43\n2\t9.86\n3\t14.29\n4\t18.71\n\t23.14",
            1,
            false,
        ),
        (
            "\tGlucose (mM)\tExp 1\nS 1\t0\t1\nS 2\t1\t5.43\nS 3\t2\t9.86\nS 4\t3\t14.29\nS 5\t\t18.71",
            2,
            true,
        ),
        (
            "\tGlucose (mM)\tExp 1\nS 1\t373.9\t1\nS 2\t0.1\t5.43\nS 3\t151.6\t9.86\nS 4\t88.5\t14.29\nS 5\t\t18.71",
            2,
            true,
        ),
    ] {
        let col = usize::from(text.starts_with('\t'));
        let read = layout(&pasted(text, picked).1);
        assert!(read.starts_with("x and y"), "{read}: {text}");
        let one = with_x(text, row, col, "o");
        assert_eq!(layout(&pasted(&one, picked).1), read, "{text}");
    }
    // Two are names, or a table that was picked as X and Y.
    let two = with_x(&with_x(numbered, 4, 0, "4b"), 2, 0, "2a");
    assert_eq!(
        layout(&pasted(&two, false).1),
        r#"groups ["Dose", "A", "B"]"#
    );
    assert_eq!(
        said(&two, true).as_deref(),
        Some(
            "Row 2 (“2a”) and Row 4 (“4b”) have an X that is not a number: their values are not used."
        )
    );
    // A value of the first group that could not be measured is none.
    let groups = "Vehicle\tR1881\n7.4\t20.5\nn/a\t31.2\n9.1\t27.7\n10.2\t25.1";
    assert_eq!(
        layout(&pasted(groups, false).1),
        r#"groups ["Vehicle", "R1881"]"#
    );
}

/// Two measures of six people, the first one's glucose mistyped and the last
/// one's missing: the four others go down 1.6 times each, as standards may,
/// and the table was read as a standard curve (found by the property test
/// under this, 2027-01-01). By their steps alone a number gone wrong makes
/// none, and its cell is named; the rows' names, or a pick, still do.
#[test]
fn a_number_gone_wrong_makes_no_standard_curve() {
    let people = "\tGlucose (mM)\tWell 1\nPerson 1\to66.5\t1.00\nPerson 2\t186.1\t5.43\nPerson 3\t114.4\t9.86\nPerson 4\t70.9\t14.29\nPerson 5\t42.2\t18.71\nPerson 6\t\t23.14";
    // As Excel sorts them: text after the numbers, empty cells last.
    let scores =
        "\tScore\tHbA1c (%)\nA\t1\t5.1\nB\t2\t5.3\nC\t4\t5.9\nD\t8\t6.4\nE\t1o\t6.6\nF\t\t6.9";
    let wells = "\tIL-6 (pg/mL)\tWell 1\nS1\t400\t2.1\nS2\t2oo\t1.5\nS3\t100\t1.0\nS4\t50\t0.6\nS5\t25\t0.4\nP1\t\t0.8";
    for (text, cell, said) in [
        (people, "Person 1 has “o66.5”", "o66.5"),
        (scores, "E has “1o”", "1o"),
        (wells, "S2 has “2oo”", "2oo"),
    ] {
        let (g, f) = pasted(text, true);
        assert_eq!(layout(&f), "x and y Line, X in the column 1", "{text}");
        assert_eq!(
            not_a_number(&g, &f),
            Some(format!(
                "{cell} for X, which is not a number: its values are not used."
            ))
        );
        // Nothing picked: groups, which wait for that cell.
        let (g, f) = pasted(text, false);
        assert!(layout(&f).starts_with("groups"), "{}", layout(&f));
        assert_eq!(g.marks().len(), 1);
        assert_eq!(g.marks()[0].1, said);
        assert_eq!(spec::waiting(&f, &g), Some(spec::Waiting::Marks(1)));
    }
    // The cell corrected, a standard curve's standards are its again.
    let (mut g, mut f) = pasted(wells, true);
    let was = g.clone();
    g.set(Pos::new(2, 1), "200");
    spec::follow(&mut f, &was, &g);
    assert_eq!(layout(&f), "x and y Standard, X in the column 1");
}

/// A standard curve's amounts as people write them, the rows named S1, S2…
/// or not at all, so that only their steps tell it. None of these is a
/// number gone wrong.
#[test]
fn a_standard_curve_is_one_however_it_is_written() {
    let twofold = ["400", "200", "100", "50", "25", "12.5"];
    let half_log = ["1000", "300", "100", "30", "10", "3"];
    let bca = ["2000", "1500", "1000", "750", "500", "250", "125", "25"];
    let well = |i: usize| format!("{:.3}", 2.2 / 1.6f64.powi(i as i32));
    // The standards, the blank if there is one, and the samples' X's.
    let table = |xs: &[String], blank: Option<&str>, samples: &[&str], up: bool, named: bool| {
        let mut rows: Vec<(String, String, String)> = xs
            .iter()
            .enumerate()
            .map(|(i, x)| (format!("S{}", i + 1), x.clone(), well(i)))
            .collect();
        rows.extend(blank.map(|b| ("S0".into(), b.to_string(), "0.05".into())));
        if up {
            rows.reverse();
        }
        for (i, x) in samples.iter().enumerate() {
            rows.push((format!("P{}", i + 1), x.to_string(), well(i + 1)));
        }
        let head = (
            "Sample".to_string(),
            "IL-6 (pg/mL)".to_string(),
            "Well 1".to_string(),
        );
        let line = |(name, x, y): (String, String, String)| match named {
            true => format!("{name}\t{x}\t{y}"),
            false => format!("{x}\t{y}"),
        };
        std::iter::once(head)
            .chain(rows)
            .map(line)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let plain = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let one = |xs: &[&str], at: usize, x: &str| {
        let mut xs = plain(xs);
        xs[at] = x.to_string();
        xs
    };
    let none = ["", "", ""];
    let mut ways = vec![
        (table(&plain(&twofold), None, &none, false, true), "none"),
        (
            table(&plain(&bca), Some("0"), &none, false, true),
            "a BCA's",
        ),
        (
            table(
                &plain(&twofold),
                Some("0"),
                &["Patient 1", "", ""],
                false,
                true,
            ),
            "a sample's name",
        ),
        (
            table(&one(&twofold, 0, "400 pg/mL"), None, &none, false, true),
            "a unit at the top",
        ),
        (
            table(&one(&twofold, 3, "50pg/ml"), Some("0"), &none, false, false),
            "a unit between",
        ),
        (
            table(&one(&bca, 7, "25 μg/mL"), Some("0"), &none, true, true),
            "another unit than the heading's",
        ),
        (
            table(&one(&half_log, 0, "1000 pg/mL"), None, &none, false, true),
            "half-log and a unit",
        ),
        (
            table(&one(&twofold, 0, ">400"), None, &none, false, true),
            "a sign",
        ),
    ];
    for blank in [
        "0",
        "Blank",
        "blank",
        "0 (blank)",
        "Std 0",
        "Zero",
        "NC",
        "-",
        "n/a",
    ] {
        for (up, named) in [(false, true), (true, true), (false, false), (true, false)] {
            ways.push((
                table(&plain(&twofold), Some(blank), &none, up, named),
                blank,
            ));
        }
    }
    // A sample's name or dilution where its X belongs, beside two without.
    for name in [
        "P1", "A549", "K562", "U87", "22Rv1", "786-O", "293T", "1A", "Ivo", "Oil", "1:10", "1/10",
        "n/a", "?",
    ] {
        for up in [false, true] {
            let text = table(&plain(&twofold), None, &[name, "", ""], up, true);
            ways.push((text, name));
        }
    }
    for (text, way) in ways {
        for picked in [false, true] {
            assert_eq!(
                layout(&pasted(&text, picked).1),
                "x and y Standard, X in the column 1",
                "{way}, picked {picked}: {text}"
            );
        }
    }
    // In that place these are numbers gone wrong: the last standard's, maybe.
    for wrong in [
        "6.2S",
        "6.25?",
        "6.25..",
        "6b",
        "1o",
        "lOO",
        "1OO pg/mL",
        "x",
    ] {
        let text = table(&plain(&twofold), None, &[wrong, "", ""], false, true);
        assert!(
            layout(&pasted(&text, false).1).starts_with("groups"),
            "{text}"
        );
    }
    // A word at the top, or among the standards, is none of these.
    for at in [0, 2] {
        let text = table(&one(&twofold, at, "n/a"), None, &none, false, true);
        assert!(
            layout(&pasted(&text, false).1).starts_with("groups"),
            "{text}"
        );
    }
}

/// What the table can't show, the person says in Change…: a line for a
/// standard curve, a standard curve for a line. It stays said.
#[test]
fn a_row_without_x_is_a_sample_or_not_as_the_person_says() {
    use sandhill_proto::CurveModel;
    let steps = "\tScore\tHbA1c (%)\nA\t1\t5.1\nB\t2\t5.3\nC\t3\t5.9\nD\t4\t6.4\nE\t\t6.6";
    let uneven =
        "\tProtein\tA595\nA\t1.3\t0.1\nB\t3.1\t0.3\nC\t4.7\t0.5\nD\t9.2\t0.9\nLysate\t\t0.6";
    for (text, read, curve, said) in [
        (steps, XyKind::Standard, CurveModel::Line, XyKind::Line),
        (
            uneven,
            XyKind::Line,
            CurveModel::StandardLine,
            XyKind::Standard,
        ),
    ] {
        let (mut g, mut f) = pasted(text, true);
        assert_eq!(f.xy.as_ref().unwrap().kind, read, "{text}");
        xy::picks_curve(f.xy.as_mut().unwrap(), curve);
        spec::follow(&mut f, &g.clone(), &g);
        let was = g.clone();
        g.set(Pos::new(2, 2), "5.5");
        spec::follow(&mut f, &was, &g);
        let x = f.xy.as_ref().unwrap();
        assert_eq!(x.kind, said, "{text}");
        assert_eq!(x.curve, Some(Known::told(curve)), "{text}");
    }
    // A standard curve picked where it was read as one: a number gone wrong,
    // typed after it for a row without an X, leaves it one, and is said.
    for picks in [true, false] {
        let (mut g, mut f) = pasted(&format!("{steps}\nF\t\t6.9"), true);
        assert_eq!(f.xy.as_ref().unwrap().kind, XyKind::Standard);
        if picks {
            xy::picks_curve(f.xy.as_mut().unwrap(), CurveModel::StandardLine);
            spec::follow(&mut f, &g.clone(), &g);
        }
        let was = g.clone();
        g.set(Pos::new(5, 1), "1o");
        spec::follow(&mut f, &was, &g);
        let kind = [XyKind::Line, XyKind::Standard][usize::from(picks)];
        assert_eq!(f.xy.as_ref().unwrap().kind, kind);
        let said = not_a_number(&g, &f).expect("said");
        assert!(said.starts_with("E has “1o” for X"), "{said}");
    }
    // Typed before the pick: a line, until the person says what it is.
    let (mut g, mut f) = pasted(&format!("{}\nF\t\t6.9", with_x(steps, 5, 1, "1o")), true);
    assert_eq!(f.xy.as_ref().unwrap().kind, XyKind::Line);
    xy::picks_curve(f.xy.as_mut().unwrap(), CurveModel::Standard4);
    spec::follow(&mut f, &g.clone(), &g);
    for opened in [false, true] {
        if opened {
            super::kept::open(&mut f, &mut g);
        }
        let x = f.xy.as_ref().unwrap();
        assert_eq!(x.kind, XyKind::Standard, "opened {opened}");
        assert_eq!(x.curve, Some(Known::told(CurveModel::Standard4)));
        assert!(not_a_number(&g, &f).is_some(), "opened {opened}");
    }
}

/// Until 27 December 2026 a row with no number in its first column made any
/// table a standard curve, two groups of different sizes too. Opened again,
/// it is read as it is, and its result said to be out of date.
#[test]
fn an_older_table_taken_for_a_standard_curve_is_read_again() {
    let (_, elisa) = pasted(IL6_ELISA, false);
    let (_, drawn) = super::made_up::answered(DOCETAXEL, "table-1");
    let groups =
        "\tVehicle\tR1881\nA\t9.1\t20.5\nB\t7.4\t31.2\nC\t8.8\t27.7\nD\t10.2\t25.1\nE\t\t29.9";
    let one_less = without(HBA1C, &[4], 1);
    for (text, picked, kept, read) in [
        (groups, false, false, r#"groups ["Vehicle", "R1881"]"#),
        (&*one_less, true, false, "x and y Line, X in the column 1"),
        (
            IL6_ELISA,
            false,
            true,
            "x and y Standard, X in the column 1",
        ),
    ] {
        let (mut g, mut f) = pasted(text, picked);
        // As an older Sandhill left it.
        f.xy = elisa.xy.clone();
        f.xy.as_mut().unwrap().picked = picked;
        f.typed = true;
        (f.averaged, f.adjusted) = (true, true);
        f.drawn = drawn.drawn.clone();
        super::kept::open(&mut f, &mut g);
        assert_eq!(layout(&f), read);
        let out = (!kept).then_some(super::words::NO_SAMPLES);
        assert_eq!(f.outdated.as_deref(), out, "{text}");
    }
}

/// Until 1 January 2027 the steps of the other X's made a table with one
/// gone wrong a standard curve. A result made so, or a standard curve picked,
/// stays when it is opened again; without either the table is read anew.
#[test]
fn an_older_standard_curve_with_a_number_gone_wrong_stays() {
    use sandhill_proto::CurveModel;
    let (_, elisa) = pasted(IL6_ELISA, false);
    let (_, drawn) = super::made_up::answered(IL6_ELISA, "table-1");
    let wrong = with_x(&IL6_ELISA.replace("Standard ", "S"), 2, 1, "2oo");
    let standard = "x and y Standard, X in the column 1";
    for (picked, result, told, read) in [
        (false, true, false, standard),
        (true, true, false, standard),
        (false, false, true, standard),
        (true, false, false, "x and y Line, X in the column 1"),
    ] {
        let (mut g, mut f) = pasted(&wrong, picked);
        // As an older Sandhill left it.
        f.xy = elisa.xy.clone();
        let x = f.xy.as_mut().unwrap();
        x.picked = picked;
        if told {
            x.curve = Some(Known::told(CurveModel::Standard4));
        }
        f.typed = true;
        (f.averaged, f.adjusted, f.judged) = (true, true, true);
        f.drawn = drawn.drawn.clone().filter(|_| result);
        super::kept::open(&mut f, &mut g);
        assert_eq!(layout(&f), read, "{picked} {result} {told}");
        assert_eq!(f.outdated, None, "{picked} {result} {told}");
        assert!(
            not_a_number(&g, &f)
                .expect("said")
                .starts_with("S2 has “2oo”")
        );
        // And once more, as it was saved.
        super::kept::open(&mut f, &mut g);
        assert_eq!(layout(&f), read, "{picked} {result} {told}, again");
    }
}

/// An older result that the steps made a standard curve is one while its
/// number is wrong; put right, the table is read as one typed today is. What
/// the person said it is stays.
#[test]
fn an_older_standard_curve_is_read_again_once_its_number_is_right() {
    use sandhill_proto::CurveModel;
    let (_, elisa) = pasted(IL6_ELISA, false);
    let (_, drawn) = super::made_up::answered(IL6_ELISA, "table-1");
    let people = "\tGlucose (mM)\tWell 1\nPerson 1\t266.5\t1.00\nPerson 2\t186.1\t5.43\nPerson 3\t114.4\t9.86\nPerson 4\t70.9\t14.29\nPerson 5\t42.2\t18.71\nPerson 6\t\t23.14";
    let curve = IL6_ELISA.replace("Standard ", "S");
    for (right, row, x, typed) in [(people, 1, "266.5", "o66.5"), (&curve, 2, "200", "2oo")] {
        for (picked, told) in [(false, false), (true, false), (true, true)] {
            let (mut g, mut f) = pasted(&with_x(right, row, 1, typed), picked);
            f.xy = elisa.xy.clone();
            f.xy.as_mut().unwrap().picked = picked;
            if told {
                f.xy.as_mut().unwrap().curve = Some(Known::told(CurveModel::Standard4));
            }
            (f.averaged, f.adjusted, f.judged) = (true, true, true);
            f.drawn = drawn.drawn.clone();
            super::kept::open(&mut f, &mut g);
            let standard = "x and y Standard, X in the column 1";
            assert_eq!(layout(&f), standard, "{typed} {picked} {told}");
            // Another cell changes nothing.
            let was = g.clone();
            g.set(Pos::new(4, 2), "9.5");
            spec::follow(&mut f, &was, &g);
            assert_eq!(layout(&f), standard, "{typed} {picked} {told}");
            let was = g.clone();
            g.set(Pos::new(row, 1), x);
            spec::follow(&mut f, &was, &g);
            let today = layout(&pasted(right, picked).1);
            let read = if told { standard.into() } else { today };
            assert_eq!(layout(&f), read, "{typed} {picked} {told}");
        }
    }
}

/// Groups side by side picked on a standard curve's table make each row a
/// group, and a number in X that goes wrong after that changes nothing: a
/// result made so is opened as it was drawn. Picked while the number is
/// wrong, the columns are the groups, and wait for it.
#[test]
fn rows_that_are_groups_stay_so_while_a_number_in_x_is_wrong() {
    use sandhill_proto::AsGroups;
    let named = IL6_ELISA.replace("Standard ", "S");
    let bare = "IL-6 (pg/mL)\tWell 1\tWell 2\n400\t2.10\t2.04\n200\t1.52\t1.47\n100\t0.98\t1.01\n50\t0.61\t0.58\n25\t0.35\t0.37\n\t0.80\t0.83";
    for (text, col) in [(&*named, 1), (bare, 0)] {
        let groups = |text: &str| {
            let (g, mut f) = pasted(text, false);
            f.groups_picked = true;
            spec::follow(&mut f, &g.clone(), &g);
            f.one_row_is = Some(Known::told(OneRowIs::Experiment));
            (g, f)
        };
        let drawn = |f: &MeasureFacts, g: &Grid| {
            spec::compare_spec("tables/table-1.tsv", f, g, "0.1.0").expect("drawn")
        };
        let (mut g, mut f) = groups(text);
        assert_eq!(spec::turn(&f, &g), spec::Turn::Rows);
        let right = f.groups.value.clone();
        let wrong = || right.iter().map(|x| if x == "200" { "2oo" } else { x });
        let wrong: Vec<String> = wrong().map(str::to_string).collect();
        let was = g.clone();
        g.set(Pos::new(2, 1), "2oo");
        spec::follow(&mut f, &was, &g);
        for opened in [false, true] {
            f.drawn = opened.then(|| Box::new(drawn(&f, &g)));
            super::kept::open(&mut f, &mut g);
            assert_eq!(spec::turn(&f, &g), spec::Turn::Rows, "{text}");
            assert_eq!(f.groups.value, wrong, "{text}");
            assert_eq!(drawn(&f, &g).as_groups, Some(AsGroups::Rows), "{text}");
            assert_eq!(f.outdated, None, "{text}");
        }
        let (mut g, mut f) = groups(&with_x(text, 2, col, "2oo"));
        assert_eq!(spec::turn(&f, &g), spec::Turn::Columns, "{text}");
        assert_eq!(spec::waiting(&f, &g), Some(spec::Waiting::Marks(1)));
        let was = g.clone();
        g.set(Pos::new(2, 1), "200");
        spec::follow(&mut f, &was, &g);
        assert_eq!(f.groups.value, right, "{text}");
    }
}

/// Until 27 December 2026 one X that was no number made all of them a group.
/// Opened again, such a table is read by its other X's, and its result said
/// to be out of date; groups that were picked stay.
#[test]
fn an_older_table_with_an_x_in_words_is_read_again() {
    let (_, drawn) = super::made_up::answered(PSA, "table-1");
    let wrong = with_x(ENZA_DOSE, 4, 0, "1o");
    for (text, picked, result, read, out) in [
        (
            &*wrong,
            false,
            true,
            "x and y",
            Some(super::words::X_A_GROUP),
        ),
        (&*wrong, false, false, "x and y", None),
        (&*wrong, true, true, "groups", None),
        (PSA, false, true, "groups", None),
    ] {
        let (mut g, mut f) = pasted(text, false);
        // As an older Sandhill left it.
        f.xy = None;
        f.groups = Known::found(g.groups.clone());
        f.groups_picked = picked;
        f.typed = true;
        (f.averaged, f.adjusted) = (true, true);
        f.drawn = drawn.drawn.clone().filter(|_| result);
        super::kept::open(&mut f, &mut g);
        assert!(layout(&f).starts_with(read), "{}", layout(&f));
        assert_eq!(f.outdated.as_deref(), out, "{text}");
    }
    // The cell left out with a reason is a value of that group, as the
    // person said, and their result stands.
    let mut g = Grid::from_tsv(&pasted(&wrong, false).0.tsv());
    let mut f = MeasureFacts::new(Vec::new(), true, true);
    (f.averaged, f.adjusted) = (true, true);
    f.unnamed = Some((1..=9).collect());
    f.drawn = drawn.drawn.clone();
    f.groups = Known::found(g.groups.clone());
    f.left_out = vec![
        serde_json::from_value(serde_json::json!({
            "row": "4", "group": "Enzalutamide (nM)", "reason": "typo",
            "at": { "line": 4, "column": 1, "text": "1o" }
        }))
        .unwrap(),
    ];
    super::kept::open(&mut f, &mut g);
    assert!(layout(&f).starts_with("groups"), "{}", layout(&f));
    assert_eq!(f.outdated, None);
    assert!(super::kept::unsettled(&f).is_empty());
    assert_eq!(super::spec::open_marks(&f, &g), 0);
    // X and Y picked for it: the doses again, and that row not used.
    layouts::pick(&mut f, &g, layouts::Layout::Xy);
    spec::follow(&mut f, &g.clone(), &g);
    assert_eq!(layout(&f), "x and y Curve, X in the column 1");
    assert_eq!(
        not_a_number(&g, &f).as_deref(),
        Some("Row 4 has “1o” for X, which is not a number: its values are not used.")
    );
    assert_eq!(super::kept::not_applied(&f, &g), vec![]);
    // The doses as the rows' names: the result was of the repeats as groups.
    let mut g = Grid::from_tsv(&wrong);
    let mut f = MeasureFacts::new(Vec::new(), true, true);
    (f.averaged, f.adjusted, f.unnamed) = (true, true, Some(Vec::new()));
    f.groups = Known::found(g.groups.clone());
    f.drawn = drawn.drawn.clone();
    super::kept::open(&mut f, &mut g);
    assert!(layout(&f).starts_with("x and y"), "{}", layout(&f));
    assert_eq!(f.outdated.as_deref(), Some(super::words::X_A_GROUP));
}

const DAYS: &str = "\tDays\tDied\tArm\tAge\nPatient 1\t310\t1\tA\t61\nPatient 2\t95\t1\tA\t58\nPatient 3\t420\t0\tB\t70\nPatient 4\t211\t1\tB\t49\nPatient 5\t388\t0\tB\t66\nPatient 6\t150\t1\tA\t73";
const PRISM: &str = "Weeks\t6-MP\tPlacebo\n6\t1\t\n7\t1\t\n10\t0\t\n13\t1\t\n16\t1\t\n1\t\t1\n2\t\t1\n3\t\t1\n4\t\t0\n8\t\t1";

/// A time below 0 made the ages the times, with nothing said; a time or a
/// mark missing in Prism's layout made it another one.
#[test]
fn a_person_who_lacks_something_is_named_and_the_layout_stays() {
    let prism = "survival Prism, time 1, event 0, by None";
    let days = "survival Rows, time 1, event 2, by Some(3)";
    for (text, from, to, read, wait) in [
        (DAYS, "2\t95", "2\t95", days, None),
        (DAYS, "2\t95", "2\t0", days, None),
        (
            DAYS,
            "2\t95",
            "2\t-95",
            days,
            Some("Patient 2 has a time below 0. Correct it, or leave the row out."),
        ),
        (
            DAYS,
            "2\t95",
            "2\t",
            days,
            Some("Patient 2 has a value under Died but no time. Type it, or leave the row out."),
        ),
        (
            DAYS,
            "95\t1",
            "95\t",
            days,
            Some("Patient 2 has a time but nothing under Died. Type it, or leave the row out."),
        ),
        (
            DAYS,
            "0\tB\t66",
            "2\tB\t66",
            days,
            Some(
                "Died holds more than two values: it must say only whether the event happened (1 and 0, or two words).",
            ),
        ),
        (PRISM, "13", "13", prism, None),
        (
            PRISM,
            "\n13\t",
            "\n\t",
            prism,
            Some("Row 4 has a 1 or 0 but no time. Type it, or leave the row out."),
        ),
        (
            PRISM,
            "\n13\t1",
            "\n13\t",
            prism,
            Some("Row 4 has a time but no 1 or 0. Type it, or leave the row out."),
        ),
        (
            PRISM,
            "\n13\t",
            "\n-13\t",
            prism,
            Some("Row 4 has a time below 0. Correct it, or leave the row out."),
        ),
    ] {
        assert!(text.contains(from), "{from:?}");
        let (mut g, mut f) = pasted(&text.replacen(from, to, 1), false);
        assert_eq!(layout(&f), read, "{to:?}");
        f.survival.as_mut().unwrap().event_value = Some(Known::told("1".into()));
        let waits =
            |g: &Grid, f: &MeasureFacts| spec::waiting(f, g).map(|w| words::waiting_footer(&w));
        assert_eq!(waits(&g, &f).as_deref(), wait, "{to:?}");
        // The bar over the page counts everyone but those left out.
        let whole = super::survival::counts(&pasted(text, false).0, &f).unwrap();
        let now = |g: &Grid| super::survival::counts(g, &f).unwrap().people;
        assert_eq!(now(&g), whole.people, "{to:?}");
        // The way out that the page names: the row is left out, the request
        // says so, and the table still does when it is opened again.
        let lacking = matches!(spec::waiting(&f, &g), Some(spec::Waiting::Lacks(_)));
        let cell = super::survival::open_time_cell(&g, &f);
        assert_eq!(cell.is_some(), lacking);
        if let Some(cell) = cell {
            assert!(super::kept::leave_out(
                &mut f,
                &mut g,
                cell,
                "unknown".into()
            ));
            super::kept::follow(&mut f, &g.clone(), &g);
            // Now, and opened again from its file.
            for again in [false, true] {
                if again {
                    g = pasted(&text.replacen(from, to, 1), false).0;
                    super::kept::open(&mut f, &mut g);
                }
                assert_eq!(waits(&g, &f), None, "{to:?}");
                let people = super::survival::counts(&g, &f).unwrap().people;
                assert_eq!(people, whole.people - 1, "{to:?}");
                let left = spec::compare_spec("t.tsv", &f, &g, "").unwrap().left_out;
                assert_eq!((left.len(), &*left[0].reason), (1, "unknown"), "{to:?}");
            }
        }
    }
    // Every one is named, the first few at the foot of the page.
    let rows: Vec<String> = (1..=14).map(|i| format!("Row {i}")).collect();
    assert_eq!(
        words::rows_named(&rows, 4),
        "Row 1, Row 2, Row 3 and 11 more"
    );
    assert_eq!(
        words::rows_named(&rows[..4], 4),
        "Row 1, Row 2, Row 3 and Row 4"
    );
}

/// A result of the ages, made before 27 December 2026.
#[test]
fn an_older_table_read_by_the_wrong_column_is_read_again() {
    for (time, out) in [(4, Some(words::OTHER_COLUMNS)), (1, None)] {
        let (mut g, mut f) = pasted(&DAYS.replace("2\t95", "2\t-95"), false);
        f.survival.as_mut().unwrap().time_column = time;
        f.drawn = super::made_up::answered(REMISSION, "t").1.drawn;
        f.typed = true;
        super::kept::open(&mut f, &mut g);
        assert_eq!(layout(&f), "survival Rows, time 1, event 2, by Some(3)");
        assert_eq!(f.outdated.as_deref(), out);
    }
}

/// A table read as X and Y, for the rules: the text, and whether it was
/// picked.
#[derive(Debug, Clone)]
struct Made {
    text: String,
    /// The rows with an X, and all under the headings.
    rows: usize,
    lines: usize,
    picked: bool,
}

/// Any X: a dilution's steps, times, whole numbers in a row, measures.
fn any_x() -> impl Strategy<Value = Vec<String>> {
    let steps = (4..10usize, 2..=10u32, any::<bool>()).prop_map(|(n, by, down)| {
        let mut out: Vec<String> = (0..n)
            .map(|i| format!("{}", f64::from(by).powi(i as i32) / 100.0))
            .collect();
        if down {
            out.reverse();
        }
        out
    });
    let even = (4..12usize, 0..3u32, 1..20u32).prop_map(|(n, from, by)| {
        (0..n as u32)
            .map(|i| (from + i * by).to_string())
            .collect::<Vec<_>>()
    });
    let measures = prop::collection::vec(1..5000u32, 4..16).prop_map(|v| {
        v.iter()
            .map(|x| format!("{}", f64::from(*x) / 10.0))
            .collect::<Vec<_>>()
    });
    prop_oneof![steps, even, measures]
}

/// How a number goes wrong: a letter for a digit, one too many, or a name.
#[derive(Debug, Clone)]
enum Slip {
    Letter(usize, char),
    More(&'static str),
    Name(&'static str),
}

impl Slip {
    fn of(&self, x: &str) -> String {
        match self {
            Slip::Letter(at, letter) => {
                let at = at % x.len();
                let letters = x.chars().enumerate();
                letters
                    .map(|(i, c)| if i == at { *letter } else { c })
                    .collect()
            }
            Slip::More(more) => format!("{x}{more}"),
            Slip::Name(name) => name.to_string(),
        }
    }
}

fn slip() -> impl Strategy<Value = Slip> {
    prop_oneof![
        (
            0..8usize,
            prop::sample::select(vec!['o', 'O', 'l', 'I', 'b'])
        )
            .prop_map(|(at, letter)| Slip::Letter(at, letter)),
        prop::sample::select(vec!["b", "?", " nM", ".."]).prop_map(Slip::More),
        prop::sample::select(vec!["Vehicle", "DMSO", "K562", "n/a", "x"]).prop_map(Slip::Name),
    ]
}

fn made() -> impl Strategy<Value = Made> {
    (
        any_x(),
        1..4usize,
        prop_oneof![Just("Person"), Just("Standard"), Just("S"), Just("")],
        any::<bool>(),
        0..4usize,
        any::<bool>(),
        1..900u32,
    )
        .prop_map(|(xs, reps, named, two, samples, picked, seed)| {
            let y =
                |r: usize, c: usize| f64::from((seed * 7 + (r * 31 + c * 17) as u32) % 997) / 7.0;
            let mut lines = Vec::new();
            let name = |r: usize| {
                if named.is_empty() {
                    None
                } else {
                    Some(format!("{named} {}", r + 1))
                }
            };
            let columns = if two { reps * 2 } else { reps };
            let mut head: Vec<String> = Vec::new();
            head.extend((!named.is_empty()).then(String::new));
            // The series over their repeats, or the repeats alone.
            if two && named.is_empty() {
                let mut over = vec!["Cell line".to_string()];
                over.extend((0..columns).map(|c| ["LNCaP", "PC-3"][c / reps].to_string()));
                lines.push(over.join("\t"));
            }
            head.push("Glucose (mM)".into());
            head.extend(
                (0..columns).map(|c| format!("Exp {}", if two { c % reps + 1 } else { c + 1 })),
            );
            lines.push(head.join("\t"));
            let samples = if two { 0 } else { samples };
            for r in 0..xs.len() + samples {
                let mut line: Vec<String> = name(r).into_iter().collect();
                line.push(xs.get(r).cloned().unwrap_or_default());
                line.extend((0..columns).map(|c| format!("{:.2}", y(r, c))));
                lines.push(line.join("\t"));
            }
            Made {
                text: lines.join("\n"),
                rows: xs.len(),
                lines: xs.len() + samples,
                picked,
            }
        })
}

/// What a person lacks, for the rule.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lack {
    Nothing,
    Time,
    Event,
    Below,
    Both,
}

proptest! {
    /// Any people who lack a time, an event or both, or whose time is below
    /// 0, no more than there are without: the same columns, in either
    /// layout, and the page names those people and no other.
    #[test]
    fn a_table_of_times_stays_one_and_names_who_lacks_what(
        people in prop::collection::vec(
            (1..400u32, any::<bool>(), any::<bool>(), 20..90u32, prop_oneof![
                5 => Just(Lack::Nothing), 1 => Just(Lack::Time), 1 => Just(Lack::Event),
                1 => Just(Lack::Below), 1 => Just(Lack::Both),
            ]),
            6..24,
        ),
        prism in any::<bool>(),
    ) {
        // Enough of each to read the table by: three times apart, and both
        // values of the event.
        let mut people = people;
        for (i, p) in people.iter_mut().enumerate().take(4) {
            *p = (10 + i as u32, i % 2 == 0, i < 2, 50, Lack::Nothing);
        }
        let lack = |i: usize| people[i].4;
        let whole = people.iter().filter(|p| p.4 == Lack::Nothing).count();
        prop_assume!(2 * whole >= people.len());
        let line = |i: usize| {
            let (time, event, arm, age, lack) = people[i];
            let time = match lack {
                Lack::Time | Lack::Both => String::new(),
                Lack::Below => format!("-{time}"),
                _ => time.to_string(),
            };
            let event = match lack {
                Lack::Event | Lack::Both => "",
                _ if event => "1",
                _ => "0",
            };
            match (prism, arm) {
                (true, true) => format!("{time}\t{event}\t"),
                (true, false) => format!("{time}\t\t{event}"),
                (false, _) => format!("Patient {}\t{time}\t{event}\t{}\t{age}", i + 1, if arm { "A" } else { "B" }),
            }
        };
        let head = if prism { "Weeks\tA\tB" } else { "\tWeeks\tRelapsed\tArm\tAge" };
        // A row with nothing in it is no row.
        let rows: Vec<usize> = (0..people.len()).filter(|&i| !prism || lack(i) != Lack::Both).collect();
        let text = std::iter::once(head.to_string()).chain(rows.iter().map(|&i| line(i))).collect::<Vec<_>>().join("\n");
        let (g, f) = pasted(&text, false);
        let read = if prism { "survival Prism, time 1, event 0, by None" } else { "survival Rows, time 1, event 2, by Some(3)" };
        prop_assert_eq!(layout(&f), read);
        let shape = survival::shape(&g, false).unwrap();
        let named = |of: Lack| -> Vec<String> {
            let rows = rows.iter().enumerate().filter(|(_, i)| lack(**i) == of);
            rows.map(|(r, i)| if prism { format!("Row {}", r + 1) } else { format!("Patient {}", i + 1) }).collect()
        };
        let lacks = survival::lacks(&g, &shape).unwrap_or_default();
        prop_assert_eq!(lacks.time, named(Lack::Time));
        prop_assert_eq!(lacks.event, named(Lack::Event));
        prop_assert_eq!(lacks.below, named(Lack::Below));
        prop_assert_eq!(lacks.group, Vec::<String>::new());
        prop_assert_eq!(survival::uncounted(&g, &shape), named(Lack::Both));
    }

    /// Any X's but one emptied in the page, of any table read or picked as
    /// X and Y: the same kind, the same series and columns, and each one emptied
    /// is counted as missing.
    #[test]
    fn an_x_emptied_never_changes_the_layout(
        made in made(),
        // With none left the numbers are read afresh: always one fewer.
        pick in subsequence((0..15usize).collect::<Vec<_>>(), 1..6),
        kept in 0..16usize,
        one_by_one in any::<bool>(),
    ) {
        let (mut g, mut f) = pasted(&made.text, made.picked);
        if f.xy.is_none() {
            (g, f) = pasted(&made.text, true);
        }
        let kept = kept % made.rows;
        let gone: Vec<usize> = pick.into_iter().map(|r| (kept + 1 + r % (made.rows - 1)) % made.rows).collect();
        let gone: std::collections::BTreeSet<usize> = gone.into_iter().collect();
        let gone: Vec<usize> = gone.into_iter().collect();
        let before = xy::read(&g, f.xy.as_ref().expect("read or picked"));
        prop_assert!(before.is_some());
        let (read, lacked) = (layout(&f), missing(&g, &f));
        if one_by_one {
            for r in &gone {
                empty_x(&mut g, &mut f, &[*r]);
            }
        } else {
            empty_x(&mut g, &mut f, &gone);
        }
        prop_assert_eq!(layout(&f), read.clone());
        prop_assert_eq!(xy::read(&g, f.xy.as_ref().unwrap()), before.clone());
        prop_assert_eq!(missing(&g, &f), lacked + gone.len());
        // Undone, one after another: as it was.
        while missing(&g, &f) > lacked {
            let was = g.clone();
            prop_assert!(g.undo());
            spec::follow(&mut f, &was, &g);
            prop_assert_eq!(layout(&f), read.clone());
        }
    }

    /// Any one X mistyped or a name, in a table read or picked as X and Y,
    /// pasted so, opened from a file with the X's as its rows' names, or
    /// typed in the page: the same kind, series and columns, every other
    /// row's values as they were, and that row not used and said.
    #[test]
    fn an_x_in_words_never_changes_the_layout(
        made in made(),
        row in 0..16usize,
        slip in slip(),
        heading in prop::sample::select(vec!["Glucose (mM)", "Docetaxel (nM)", "Time (h)", "Dose"]),
        repeats in prop::sample::select(vec!["Exp", "Well", "Rep"]),
        whole in any::<bool>(),
        how in 0..3usize,
    ) {
        let text = made.text.replace("Glucose (mM)", heading).replace("Exp ", &format!("{repeats} "));
        let named = text.lines().last().unwrap().starts_with(|c: char| c.is_alphabetic());
        let first = text.lines().count() - made.lines;
        // Y in whole numbers too: such a table could be counts.
        let cut = |(r, line): (usize, &str)| {
            let cells = line.split('\t').enumerate().map(|(c, t)| match c > usize::from(named) && r >= first && whole {
                true => t.split('.').next().unwrap(),
                false => t,
            });
            cells.collect::<Vec<_>>().join("\t")
        };
        let text = text.lines().enumerate().map(cut).collect::<Vec<_>>().join("\n");
        let row = first + row % made.rows;
        let was = text.lines().nth(row).unwrap().split('\t').nth(usize::from(named)).unwrap().to_string();
        let slipped = slip.of(&was);
        prop_assume!(slipped.parse::<f64>().is_err());
        let wrong = with_x(&text, row, usize::from(named), &slipped);
        // A file's first column is the rows' names.
        let in_names = how == 1 && !named;
        let read = |text: &str, picked: bool| {
            if !in_names {
                return pasted(text, picked);
            }
            let g = Grid::from_tsv(text);
            let mut f = MeasureFacts::new(Vec::new(), true, true);
            f.xy = picked.then(xy::picked);
            spec::follow(&mut f, &Grid::new(3, 5), &g);
            (g, f)
        };
        let mut picked = made.picked;
        let (mut g, mut f) = read(&text, picked);
        if f.xy.is_none() {
            picked = true;
            (g, f) = read(&text, picked);
        }
        let (kind, before) = (layout(&f), xy::read(&g, f.xy.as_ref().unwrap()));
        // By the steps of the others alone, a number gone wrong is no
        // standard curve, of this table or another. A name, past the lowest
        // or by the samples, reads as if its row were not there. A unit
        // hides no number, but four are needed beside it.
        let hidden = made.rows == 4 || !matches!(slip, Slip::More(" nM"));
        if how != 2 && !text.contains("Standard ") && hidden {
            let now = layout(&read(&wrong, picked).1);
            if now.contains("Standard") {
                let lines = wrong.lines().enumerate().filter(|(r, _)| *r != row);
                let without = lines.map(|(_, line)| line).collect::<Vec<_>>().join("\n");
                // "b86.1" reads as "P1" does.
                let name = matches!(slip, Slip::Name(name) if name != "x") || slipped.starts_with('b');
                prop_assert!(name, "{slipped}");
                prop_assert_eq!(&now, &layout(&read(&without, picked).1));
            }
            if now.contains("Standard") || kind.contains("Standard") {
                return Ok(());
            }
        }
        let (all, lacked, said_before) = (xy::values(&g, &f), missing(&g, &f), said(&g, &f));
        if how == 2 {
            let was = g.clone();
            g.set(Pos::new(row, 1), &slipped);
            spec::follow(&mut f, &was, &g);
        } else {
            (g, f) = read(&wrong, picked);
        }
        prop_assert_eq!(layout(&f), kind);
        prop_assert_eq!(xy::read(&g, f.xy.as_ref().unwrap()), before.clone());
        prop_assert_eq!(missing(&g, &f), lacked);
        prop_assert_eq!(said(&g, &f), said_before);
        prop_assert_eq!(spec::open_marks(&f, &g), 0);
        let told = not_a_number(&g, &f).unwrap_or_default();
        let place = if named { text.lines().nth(row).unwrap().split('\t').next().unwrap().to_string() } else { format!("Row {}", row) };
        prop_assert!(told.starts_with(&format!("{place} has “{slipped}” for X")), "{told}");
        // The others' values, in their order: that row's are gone.
        let x = was.parse::<f64>().ok();
        let mut left = all.clone();
        let ys = before.unwrap().series.iter().map(|s| s.cols.len()).sum::<usize>();
        let from = (row - first) * ys;
        prop_assert!(left.drain(from..from + ys).all(|v| v.1 == x));
        prop_assert_eq!(xy::values(&g, &f), left);
        // Left out with a reason, as a group's value, before X and Y was
        // picked: read the same, and nothing says that it counts.
        if !in_names {
            let (mut g, f) = pasted(&wrong, true);
            let kept = (layout(&f), xy::values(&g, &f), not_a_number(&g, &f));
            prop_assert!(g.leave_out(Pos::new(row, 1), "typo".into()));
            let mut f = MeasureFacts::new(Vec::new(), true, true);
            f.xy = Some(xy::picked());
            spec::follow(&mut f, &Grid::new(3, 5), &g);
            prop_assert_eq!((layout(&f), xy::values(&g, &f), not_a_number(&g, &f)), kept);
            prop_assert_eq!(super::kept::not_applied(&f, &g), vec![]);
        }
    }

    /// Two groups side by side with a value in the first that could not be
    /// measured are groups still, in any order.
    #[test]
    fn a_marked_value_of_a_group_is_no_x(
        values in prop::collection::vec((500..1000u32, 500..5000u32), 4..12),
        at in 0..12usize,
        mark in prop::sample::select(vec!["n/a", "<5", "ND", "7.o1", "undetermined"]),
        heads in prop::sample::select(vec!["Vehicle\tR1881", "Before\tDay 7", "siCtrl\tsiKRAS", "Before (ng/mL)\tAfter (ng/mL)"]),
    ) {
        let at = at % values.len();
        let there: Vec<(usize, u32)> = values.iter().map(|v| v.0).enumerate().filter(|(i, _)| *i != at).collect();
        // By as much from each to the next, it could be X.
        let step = |a: (usize, u32), b: (usize, u32)| (f64::from(b.1) - f64::from(a.1)) / (b.0 - a.0) as f64;
        prop_assume!(there.windows(3).any(|w| (step(w[0], w[1]) - step(w[1], w[2])).abs() > 1e-6));
        let line = |(i, (a, b)): (usize, &(u32, u32))| {
            let a = if i == at { mark.to_string() } else { format!("{:.2}", f64::from(*a) / 100.0) };
            format!("{a}\t{:.2}", f64::from(*b) / 100.0)
        };
        let text = std::iter::once(heads.to_string()).chain(values.iter().enumerate().map(line)).collect::<Vec<_>>().join("\n");
        let (g, f) = pasted(&text, false);
        prop_assert!(layout(&f).starts_with("groups"), "{}", layout(&f));
        prop_assert_eq!(spec::open_marks(&f, &g), 1);
    }

    /// Measures of the same rows in any order but a standard curve's (one
    /// way, those without an X all at one end), any of them empty in the
    /// file: picked as X and Y they are a line, and not picked never X and
    /// Y.
    #[test]
    fn a_file_of_two_measures_is_never_a_standard_curve(
        rows in prop::collection::vec((300..999u32, 1..900u32, prop::bool::weighted(0.2)), 5..30),
    ) {
        let there = rows.iter().filter(|r| !r.2).count();
        prop_assume!(there >= 3);
        let xs: Vec<u32> = rows.iter().filter(|r| !r.2).map(|r| r.0).collect();
        let one_way = xs.is_sorted() || xs.iter().rev().is_sorted();
        let ends = rows.iter().skip_while(|r| r.2).skip_while(|r| !r.2).all(|r| r.2);
        prop_assume!(!(one_way && (ends || rows[0].2)));
        let text = std::iter::once("\tGlucose\tHbA1c".to_string())
            .chain(rows.iter().enumerate().map(|(i, (x, y, gone))| {
                let x = if *gone { String::new() } else { format!("{:.1}", f64::from(*x) / 10.0) };
                format!("Person {}\t{x}\t{:.1}", i + 1, f64::from(*y) / 10.0)
            }))
            .collect::<Vec<_>>()
            .join("\n");
        let (g, f) = pasted(&text, true);
        let x = f.xy.as_ref().unwrap();
        prop_assert_eq!(x.kind, XyKind::Line);
        prop_assert_eq!(missing(&g, &f), rows.len() - there);
        let (_, f) = pasted(&text, false);
        prop_assert!(f.xy.is_none(), "{}", layout(&f));
    }
}
