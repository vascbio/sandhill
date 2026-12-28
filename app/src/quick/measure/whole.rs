//! A table of two things varied copied whole, headings and all, for the
//! empty grid of that layout, which holds names of its own: which rows and
//! which column of a paste are its headings (Juanjose, 2026-12-27).
//!
//! Its first row names the groups, over each repeat or over the first of
//! them, as a merged cell is copied; the second the repeats, where it has
//! them; its first column the rows. Numbers are read as names (doses over
//! the columns) only where they can't be values.

use sandhill_daemon::quick::paste::{Cell, Kind, Reason};

use super::grid::clean;
use super::guess;

/// What the grid holds of such a table.
#[derive(Debug, PartialEq)]
pub(super) struct Whole {
    /// What the columns' and the rows' things are called, where it says.
    pub columns_head: String,
    pub rows_head: String,
    /// The group over each column, over every one of its repeats.
    pub groups: Vec<String>,
    pub repeats: Vec<String>,
    /// Each row's name, where the table has a column of them, and values.
    pub rows: Vec<(Option<String>, Vec<Cell>)>,
}

/// The pasted cells without the rows that hold nothing.
struct Table<'a> {
    rows: Vec<&'a [Cell]>,
    width: usize,
}

impl Table<'_> {
    fn kind(&self, r: usize, c: usize) -> &Kind {
        self.rows[r].get(c).map_or(&Kind::Empty, |cell| &cell.kind)
    }

    fn text(&self, r: usize, c: usize) -> String {
        self.rows[r]
            .get(c)
            .map_or(String::new(), |c| clean(&c.text))
    }

    fn empty(&self, r: usize, c: usize) -> bool {
        *self.kind(r, c) == Kind::Empty
    }

    fn number(&self, r: usize, c: usize) -> bool {
        matches!(self.kind(r, c), Kind::Number { .. })
    }

    /// Words, or the day of an experiment; not "n.d." or "<0.5".
    fn name(&self, r: usize, c: usize) -> bool {
        let kind = self.kind(r, c);
        matches!(
            kind,
            Kind::Text {
                reason: None | Some(Reason::Date { .. })
            }
        )
    }

    /// Whether the row holds names and no number after its first cell.
    fn words(&self, r: usize) -> bool {
        (1..self.width).all(|c| !self.number(r, c)) && (1..self.width).any(|c| self.name(r, c))
    }

    /// The first row's name over each column from `from`, one over only the
    /// first of its repeats carried on.
    fn over(&self, from: usize) -> Vec<String> {
        let mut last = String::new();
        let over = (from..self.width).map(|c| {
            let said = self.text(0, c);
            if !said.is_empty() {
                last = said;
            }
            last.clone()
        });
        over.collect()
    }
}

/// Reads `pasted` as a whole table. `groups` and `repeats` are the grid's
/// own names, for a table that doesn't say them. None for a paste without
/// headings.
pub(super) fn whole(pasted: &[Vec<Cell>], groups: &[String], repeats: &[String]) -> Option<Whole> {
    let rows: Vec<&[Cell]> = (pasted.iter().map(Vec::as_slice))
        .filter(|row| row.iter().any(|c| c.kind != Kind::Empty))
        .collect();
    // Empty cells at the end too: they can be a merged cell's.
    let width = rows.iter().map(|row| row.len()).max()?;
    let t = Table { rows, width };
    let tall = t.rows.len();
    if tall < 2 || width < 2 {
        return None;
    }
    let over = &t.over(0)[1..];
    let lengths: Vec<usize> = over.chunk_by(|a, b| a == b).map(<[_]>::len).collect();
    let again = (1..over.len()).any(|c| over[..c].contains(&over[c]));
    let numbers = (1..width).any(|c| t.number(0, c));

    // The repeats' names: in words, or numbered, where the row's own name
    // says so or it has none and counts them under each group (1, 2, 1, 2).
    let named_repeats = {
        let mut count = lengths.iter().flat_map(|n| 1..=*n);
        let counts = t.empty(1, 0)
            && again
            && (1..width).all(|c| {
                let n = count.next().unwrap_or_default();
                t.empty(1, c) || t.text(1, c) == n.to_string()
            });
        let whole_number = |c: usize| t.text(1, c).bytes().all(|b| b.is_ascii_digit());
        let numbered = guess::says_repeats(&t.text(1, 0)) && (1..width).all(whole_number);
        let said = (1..width).any(|c| !t.empty(1, c));
        let differ = (2..width).any(|c| !t.empty(1, c) && t.text(1, c) != t.text(1, 1));
        tall > 2 && said && (t.words(1) || counts || numbered) && (!numbers || again && differ)
    };
    let first = 1 + usize::from(named_repeats);
    if !(first..tall).any(|r| (0..width).any(|c| t.number(r, c))) {
        return None;
    }

    // The groups' names: in words, over the repeats' names, or numbers
    // that each stand over several columns: written over every one of them,
    // or in the only row without a name, as a merged cell's blanks can be
    // values that are missing.
    let several = |lengths: &[usize]| lengths.len() > 1 && lengths.iter().all(|&n| n > 1);
    let written: Vec<String> = (1..width)
        .filter(|&c| (0..tall).any(|r| !t.empty(r, c)))
        .map(|c| t.text(0, c))
        .collect();
    let written: Vec<&[String]> = written.chunk_by(|a, b| a == b).collect();
    let over_each = t.name(0, 0)
        && written.iter().all(|run| !run[0].is_empty())
        && several(&written.iter().map(|run| run.len()).collect::<Vec<_>>());
    let only_unnamed = t.empty(0, 0) && (first..tall).all(|r| !t.empty(r, 0));
    let some_words = (1..width).any(|c| t.name(0, c));
    let unnamed = only_unnamed && (several(&lengths) || some_words);
    if !(t.words(0) || named_repeats || over_each || unnamed) {
        return None;
    }

    // The rows' names, unless the first column is a group's.
    let numbers_first = (first..tall).any(|r| t.number(r, 0));
    let rows_named = t.empty(0, 0)
        || named_repeats && t.empty(1, 0)
        || !numbers_first && (first..tall).any(|r| t.name(r, 0))
        || again && !over.contains(&t.text(0, 0));

    // An empty column between two groups is left behind; one with more of
    // its group after it is a repeat that nothing was measured in.
    let filled = |c: usize| (0..tall).any(|r| !t.empty(r, c));
    let more = |c: &usize| (*c + 1..width).take_while(|&n| t.empty(0, n)).any(filled);
    let cols: Vec<usize> = (usize::from(rows_named)..width)
        .filter(|c| filled(*c) || more(c))
        .collect();
    let own = |names: &[String], n: usize, word: &str| {
        let own = names.get(n).cloned();
        own.unwrap_or_else(|| format!("{word} {}", n + 1))
    };
    let group = |n: usize| own(groups, n, "Group");

    // Only the repeats' names, the same ones for each group (Exp 1, Exp 2,
    // Exp 1, Exp 2): the groups keep the grid's.
    let names: Vec<String> = cols.iter().map(|&c| t.text(0, c)).collect();
    let only_repeats = !named_repeats
        && names.iter().all(|name| guess::one_repeat(name))
        && names.windows(2).all(|two| two[0] != two[1])
        && (1..names.len()).any(|n| names[..n].contains(&names[n]));
    let mut whole = Whole {
        columns_head: String::new(),
        rows_head: String::new(),
        groups: Vec::new(),
        repeats: Vec::new(),
        rows: Vec::new(),
    };
    if only_repeats {
        let (mut nth, mut from) = (0, 0);
        for name in names {
            if whole.repeats[from..].contains(&name) {
                (nth, from) = (nth + 1, whole.repeats.len());
            }
            whole.groups.push(group(nth));
            whole.repeats.push(name);
        }
    } else {
        let from = usize::from(rows_named);
        let over = t.over(from);
        // Columns before the first name get one that isn't used.
        let unused = (0..).map(group).find(|name| !over.contains(name))?;
        for &c in &cols {
            let over = &over[c - from];
            let name = if over.is_empty() { &unused } else { over };
            let nth = whole.groups.iter().filter(|g| *g == name).count();
            whole.groups.push(name.clone());
            whole.repeats.push(if named_repeats {
                t.text(1, c)
            } else {
                own(repeats, nth, "Exp")
            });
        }
    }

    if rows_named {
        let upper = t.text(0, 0);
        let lower = if named_repeats {
            t.text(1, 0)
        } else {
            String::new()
        };
        // One name alone over the rows' names is theirs, and so is the one
        // over "Repeat".
        let counted = (first..tall).all(|r| t.number(r, 0));
        let of_repeats = !upper.is_empty() && !counted && guess::says_repeats(&lower);
        if lower.is_empty() || of_repeats {
            whole.rows_head = upper;
        } else {
            (whole.columns_head, whole.rows_head) = (upper, lower);
        }
    }
    let blank = || Cell {
        text: String::new(),
        kind: Kind::Empty,
    };
    whole.rows = (first..tall)
        .map(|r| {
            let name = rows_named.then(|| t.text(r, 0));
            let cells = cols.iter().map(|&c| t.rows[r].get(c).cloned());
            (name, cells.map(|c| c.unwrap_or_else(blank)).collect())
        })
        .collect();
    Some(whole)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::MeasureFacts;

    use super::super::grid::{Grid, Pos};
    use super::super::layouts::{self, Layout};
    use super::super::made_up::DOCETAXEL;
    use super::super::two_way;

    /// The empty grid of two things varied, as New Table… lays it out.
    fn empty() -> (MeasureFacts, Grid) {
        let mut facts = MeasureFacts::new(Vec::new(), true, true);
        facts.two_way = Some(Default::default());
        (facts, layouts::start(Layout::TwoWay))
    }

    fn pasted(text: &str) -> Grid {
        let (facts, mut grid) = empty();
        assert!(layouts::paste(&facts, &mut grid, text), "{text:?}");
        grid
    }

    /// What a grid says: the things' names, then each value with its row,
    /// group and repeat.
    fn said(grid: &Grid) -> (String, String, Vec<String>) {
        let values = two_way::values(grid).into_iter();
        (
            grid.names_head.clone(),
            grid.names[0].clone(),
            values
                .map(|(row, group, repeat, v)| format!("{row}, {group}, {repeat}: {v}"))
                .collect(),
        )
    }

    /// All that is written in a grid.
    fn held(grid: &Grid) -> impl PartialEq + std::fmt::Debug + use<> {
        let g = grid.clone();
        (g.names_head, g.groups, g.names, g.cells)
    }

    #[test]
    fn a_table_pasted_with_its_headings_is_named_by_them() {
        let grid = pasted(DOCETAXEL);
        assert_eq!(two_way::groups(&grid), ["PC-3", "DU145"]);
        assert_eq!(two_way::repeats(&grid), ["Exp 1", "Exp 2", "Exp 3"]);
        let (columns, rows, values) = said(&grid);
        assert_eq!((&*columns, &*rows), ("Cell line", "Docetaxel (nM)"));
        assert_eq!(values.len(), 48);
        assert_eq!(values[0], "0.1, PC-3, Exp 1: 97.5");
        assert_eq!(values[47], "300, DU145, Exp 3: 22.1");

        // Ways to head the same table, and what they leave to the layout.
        let own = ["LNCaP, Vehicle, Exp 1: 5.2", "LNCaP, Vehicle, Exp 2: 4.8"];
        let own = [
            own[0],
            own[1],
            "LNCaP, R1881, Exp 1: 39",
            "LNCaP, R1881, Exp 2: 41.5",
        ];
        for (what, text, columns, rows) in [
            (
                "one heading row",
                "\tVehicle\tVehicle\tR1881\tR1881\n",
                "Columns",
                "Rows",
            ),
            ("merged cells", "\tVehicle\t\tR1881\t\n", "Columns", "Rows"),
            (
                "a corner",
                "Cell line\tVehicle\t\tR1881\t\n",
                "Columns",
                "Cell line",
            ),
            (
                "the repeats' names",
                "Drug\tVehicle\t\tR1881\t\nCell line\tExp 1\tExp 2\tExp 1\tExp 2\n",
                "Drug",
                "Cell line",
            ),
            (
                "a corner over a blank",
                "Cell line\tVehicle\t\tR1881\t\n\tExp 1\tExp 2\tExp 1\tExp 2\n",
                "Columns",
                "Cell line",
            ),
            (
                "Excel's empty row above",
                "\t\t\t\t\r\n\tVehicle\tVehicle\tR1881\tR1881\r\n",
                "Columns",
                "Rows",
            ),
        ] {
            let grid = pasted(&format!(
                "{text}LNCaP\t5.2\t4.8\t39\t41.5\nVCaP\t2.3\t2.9\t17.8\t19\n"
            ));
            let was = said(&grid);
            assert_eq!((&*was.0, &*was.1), (columns, rows), "{what}");
            assert_eq!(was.2[..4], own, "{what}");
            assert_eq!(was.2.len(), 8, "{what}");
        }

        // A repeat without a value anywhere, under a merged cell: those
        // after it stay the experiments they are (found by the test below).
        let grid =
            pasted("\t10 nM\t\t\t\tEnza\t\t\t\nLNCaP\t\t0\t\t\t\t\t\t0\nDU145\t\t\t\t\t\t0\t\t\n");
        assert_eq!(
            said(&grid).2,
            [
                "LNCaP, 10 nM, Exp 2: 0",
                "LNCaP, Enza, Exp 4: 0",
                "DU145, Enza, Exp 2: 0"
            ]
        );
        // Doses over merged cells, the last repeat without a value.
        let grid = pasted("\t0.1\t\t1\t\n22Rv1\t7.5\t\t\t\nDU145\t\t\t3\t\n");
        assert_eq!(
            said(&grid).2,
            ["22Rv1, 0.1, Exp 1: 7.5", "DU145, 1, Exp 1: 3"]
        );
        // An empty column between the groups is none's.
        let grid = pasted("\tVehicle\t\t\tR1881\t\nLNCaP\t5.2\t4.8\t\t39\t41.5\n");
        assert_eq!((grid.cols(), said(&grid).2.len()), (4, 4));

        // Repeats that go by numbers, and doses over them.
        let grid = pasted(
            "Dose\t0\t0\t10\t10\nRepeat\t1\t2\t1\t2\nLNCaP\t5.2\t4.8\t39\t41.5\nVCaP\t2.3\t2.9\t17.8\t19\n",
        );
        assert_eq!(two_way::groups(&grid), ["0", "10"]);
        assert_eq!(two_way::repeats(&grid), ["1", "2"]);
        assert_eq!(two_way::rows(&grid), ["LNCaP", "VCaP"]);

        // Doses written over each of their columns, beside what they are.
        let grid = pasted("Dose\t0\t0\t10\t10\nLNCaP\t5.2\t4.8\t39\t41.5\n");
        assert_eq!(two_way::groups(&grid), ["0", "10"]);
        assert_eq!(two_way::rows(&grid), ["LNCaP"]);

        // Without a column of rows' names, those that are typed stay.
        let (facts, mut grid) = empty();
        grid.set(Pos::new(2, 0), "LNCaP");
        grid.set(Pos::new(3, 0), "VCaP");
        let text = "Vehicle\tVehicle\tR1881\tR1881\n5.2\t4.8\t39\t41.5\n2.3\t2.9\t17.8\t19\n";
        assert!(layouts::paste(&facts, &mut grid, text));
        assert_eq!(said(&grid).2[..2], own[..2]);
        assert_eq!(said(&grid).2[7], "VCaP, R1881, Exp 2: 19");

        // Only the repeats' names: the groups keep the layout's.
        for text in [
            "\tExp 1\tExp 2\tExp 1\tExp 2\nLNCaP\t5.2\t4.8\t39\t41.5\n",
            "\tExp 1\tExp 2\t\tExp 1\tExp 2\nLNCaP\t5.2\t4.8\t\t39\t41.5\n",
        ] {
            let grid = pasted(text);
            assert_eq!(two_way::groups(&grid), ["Group A", "Group B"]);
            assert_eq!(said(&grid).2[3], "LNCaP, Group B, Exp 2: 41.5");
        }
    }

    /// A table: its groups' names, how many repeats each has, the rows'
    /// names, a value or none in each place.
    #[derive(Debug, Clone)]
    struct Made {
        groups: Vec<String>,
        repeats: usize,
        rows: Vec<String>,
        values: Vec<Option<f64>>,
        columns_head: &'static str,
        rows_head: &'static str,
        merged: bool,
        repeat_names: Option<&'static str>,
    }

    impl Made {
        fn value(&self, r: usize, c: usize) -> Option<f64> {
            let v = self.values[(r * self.groups.len() * self.repeats + c) % self.values.len()];
            // The first place always has one: a table without any is none.
            if (r, c) == (0, 0) { v.or(Some(7.5)) } else { v }
        }

        /// The rows of values as they are copied.
        fn body(&self) -> Vec<String> {
            let wide = self.groups.len() * self.repeats;
            let cell = |r, c| self.value(r, c).map_or(String::new(), |v| v.to_string());
            (self.rows.iter().enumerate())
                .map(|(r, name)| {
                    let cells = (0..wide).map(|c| cell(r, c));
                    std::iter::once(name.clone())
                        .chain(cells)
                        .collect::<Vec<_>>()
                        .join("\t")
                })
                .collect()
        }

        fn headings(&self) -> Vec<String> {
            let over = self.groups.iter().flat_map(|g| {
                let shown = |n| if self.merged && n > 0 { "" } else { g.as_str() };
                (0..self.repeats).map(shown).collect::<Vec<_>>()
            });
            let corner = if self.repeat_names.is_some() {
                self.columns_head
            } else {
                self.rows_head
            };
            let mut out = vec![
                std::iter::once(corner)
                    .chain(over)
                    .collect::<Vec<_>>()
                    .join("\t"),
            ];
            if let Some(word) = self.repeat_names {
                let names = (0..self.groups.len()).flat_map(|_| 1..=self.repeats);
                let names = names.map(|n| format!("{word}{n}"));
                let row = std::iter::once(self.rows_head.to_string()).chain(names);
                out.push(row.collect::<Vec<_>>().join("\t"));
            }
            out
        }

        fn expected(&self) -> Vec<String> {
            let word = self.repeat_names.unwrap_or("Exp ");
            let mut out = Vec::new();
            for (r, row) in self.rows.iter().enumerate() {
                for (g, group) in self.groups.iter().enumerate() {
                    for n in 0..self.repeats {
                        if let Some(v) = self.value(r, g * self.repeats + n) {
                            out.push(format!("{row}, {group}, {word}{}: {v}", n + 1));
                        }
                    }
                }
            }
            out
        }
    }

    fn made() -> impl Strategy<Value = Made> {
        let words = [
            "Vehicle",
            "R1881",
            "siAR",
            "10 nM",
            "Enza + R1881",
            "WT",
            "Day 3",
        ];
        let doses = ["0", "0.1", "1", "3", "10", "30"];
        let lines = ["LNCaP", "VCaP", "PC-3", "22Rv1", "DU145"];
        let some = |of: &'static [&'static str], n: std::ops::Range<usize>| {
            let picked = proptest::sample::subsequence(of, n).prop_shuffle();
            picked.prop_map(|p| p.into_iter().map(String::from).collect::<Vec<_>>())
        };
        let words = some(Box::leak(Box::new(words)), 2..5);
        let numbers = some(Box::leak(Box::new(doses)), 2..5);
        let rows = prop_oneof![
            some(Box::leak(Box::new(lines)), 2..6),
            some(Box::leak(Box::new(doses)), 2..6)
        ];
        let value = proptest::option::weighted(0.9, (0..2000i32).prop_map(|v| f64::from(v) / 10.0));
        let heads = proptest::sample::select(vec![("", ""), ("Drug", "Cell line"), ("", "Line")]);
        let names = proptest::sample::select(vec![None, Some("Exp "), Some("Donor "), Some("")]);
        (
            prop_oneof![3 => words, 1 => numbers],
            2..5usize,
            rows,
            proptest::collection::vec(value, 1..60),
            heads,
            any::<bool>(),
            names,
        )
            .prop_map(
                |(groups, repeats, rows, values, heads, merged, repeat_names)| Made {
                    groups,
                    repeats,
                    rows,
                    values,
                    columns_head: heads.0,
                    rows_head: heads.1,
                    merged,
                    repeat_names,
                },
            )
    }

    proptest! {
        /// A table copied with its headings is read with each value under
        /// its own row, group and repeat, whatever cell is picked, and one
        /// undo gives the empty grid back.
        #[test]
        fn any_table_pasted_with_its_headings_keeps_its_names(
            mut made in made(),
            at in (0..5usize, 0..8usize),
            ends in proptest::sample::select(vec!["\n", "\r\n"]),
        ) {
            // Repeats that go by bare numbers say so, or stand under a blank.
            if made.repeat_names == Some("") {
                made.rows_head = if made.rows_head.is_empty() { "" } else { "Repeat" };
            }
            // Doses in merged cells are names under a blank corner alone.
            let doses = made.groups[0].parse::<f64>().is_ok();
            if made.repeat_names.is_none() && made.merged && doses {
                made.rows_head = "";
            }
            let lines = [made.headings(), made.body()].concat();
            let (facts, mut grid) = empty();
            grid.go(Pos::new(at.0, at.1));
            let start = grid.clone();
            prop_assert!(layouts::paste(&facts, &mut grid, &lines.join(ends)));
            prop_assert_eq!(two_way::groups(&grid), made.groups.clone());
            prop_assert_eq!(two_way::rows(&grid), made.rows.clone());
            prop_assert_eq!(said(&grid).2, made.expected());
            prop_assert!(grid.undo());
            prop_assert_eq!(held(&grid), held(&start));
        }

        /// One without headings goes where it always did, with its rows'
        /// names or numbers alone.
        #[test]
        fn any_table_pasted_without_headings_lands_as_before(
            made in made(),
            at in (0..5usize, 0..8usize),
            names in any::<bool>(),
        ) {
            // The same number again in every neighbour is a heading's.
            let row: Vec<_> = (0..made.groups.len() * made.repeats).map(|c| made.value(0, c)).collect();
            let runs: Vec<_> = row[usize::from(!names)..].chunk_by(|a, b| a == b || b.is_none()).collect();
            prop_assume!(runs.len() == 1 || runs.iter().any(|run| run.len() == 1));
            let (facts, mut grid) = empty();
            grid.go(Pos::new(at.0, at.1));
            let mut before = grid.clone();
            let mut lines = made.body();
            if !names {
                for line in &mut lines {
                    *line = line.split_once('\t').unwrap().1.to_string();
                }
            }
            let text = lines.join("\n");
            prop_assert_eq!(layouts::paste(&facts, &mut grid, &text), before.paste(&text));
            prop_assert_eq!(held(&grid), held(&before));
            prop_assert_eq!(grid.active, before.active);
        }
    }
}
