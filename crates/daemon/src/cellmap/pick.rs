//! Cells picked on a map: which they are, and the code that sends them to
//! the session. The map shows this code before it runs, so it is written
//! to be read and kept in a notebook.
//!
//! Code goes by the cells' names, which still find them once the object is
//! in another order. When names can't tell the object's cells apart it goes
//! by the cells' numbers, and checks first that the cells there are the
//! ones picked.

use std::collections::HashSet;

use base64::Engine as _;
use sandhill_proto::{CellMapInSession, CellMapObject, CellMapPickLines};

use crate::variables::literal;

/// Which of an object's cells are picked, by their number from 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellSet {
    words: Vec<u64>,
    cells: usize,
    count: u64,
}

impl CellSet {
    /// Those of `cells` cells that `picked` says yes to.
    pub fn of(cells: usize, picked: impl Fn(usize) -> bool) -> Self {
        let mut words = vec![0_u64; cells.div_ceil(64)];
        for (w, word) in words.iter_mut().enumerate() {
            for bit in 0..64.min(cells - w * 64) {
                *word |= u64::from(picked(w * 64 + bit)) << bit;
            }
        }
        CellSet::from_words(words, cells)
    }

    fn from_words(words: Vec<u64>, cells: usize) -> Self {
        let count = words.iter().map(|w| u64::from(w.count_ones())).sum();
        CellSet {
            words,
            cells,
            count,
        }
    }

    /// How many are picked.
    pub fn len(&self) -> u64 {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// How many cells it says yes or no to.
    pub fn cells(&self) -> usize {
        self.cells
    }

    pub fn has(&self, cell: usize) -> bool {
        self.words
            .get(cell / 64)
            .is_some_and(|w| w >> (cell % 64) & 1 == 1)
    }

    /// The picked cells' numbers, in the object's order.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(w, &word)| {
            std::iter::successors((word != 0).then_some(word), |rest| {
                let rest = rest & (rest - 1);
                (rest != 0).then_some(rest)
            })
            .map(move |rest| w * 64 + rest.trailing_zeros() as usize)
        })
    }

    /// These and `other`'s, of the same cells.
    pub fn with(&self, other: &CellSet) -> CellSet {
        self.joined(other, |a, b| a | b)
    }

    /// These but `other`'s, of the same cells.
    pub fn without(&self, other: &CellSet) -> CellSet {
        self.joined(other, |a, b| a & !b)
    }

    fn joined(&self, other: &CellSet, how: fn(u64, u64) -> u64) -> CellSet {
        assert_eq!(self.cells, other.cells, "two objects' cells");
        let words = self.words.iter().zip(&other.words);
        CellSet::from_words(words.map(|(a, b)| how(*a, *b)).collect(), self.cells)
    }

    /// One bit a cell, the lowest of each byte first, in base64.
    pub fn to_base64(&self) -> String {
        let bytes: Vec<u8> = self.words.iter().flat_map(|w| w.to_le_bytes()).collect();
        base64::engine::general_purpose::STANDARD.encode(&bytes[..self.cells.div_ceil(8)])
    }

    /// What [`Self::to_base64`] wrote for `cells` cells; none when it is of
    /// another number of cells.
    pub fn from_base64(text: &str, cells: usize) -> Option<Self> {
        let mut bytes = sandhill_proto::decode_base64(text).ok()?;
        if bytes.len() != cells.div_ceil(8) {
            return None;
        }
        bytes.resize(cells.div_ceil(64) * 8, 0);
        let words: Vec<u64> = bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| u64::from_le_bytes(*b))
            .collect();
        let past = |w: &u64| !cells.is_multiple_of(64) && w >> (cells % 64) != 0;
        (!words.last().is_some_and(past)).then(|| CellSet::from_words(words, cells))
    }
}

/// Code lists at most this many cells itself; more go into a file.
pub const FEW: u64 = 50;

/// How code says which cells it means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Name,
    Number(Why),
}

/// Why names can't say which cells are meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Some of the object's cells share a name.
    Shared,
    /// Some of the picked cells have none.
    Missing,
    /// Some have line breaks or other signs that a list can't hold.
    Unwritable,
}

/// Picked cells as code can list them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub by: By,
    pub picked: u64,
    /// How many of the picked cells share their name with another cell of
    /// the object.
    pub shared: u64,
    /// The cells' numbers from 0 and names, when they are [`FEW`].
    few: Option<Vec<(usize, String)>>,
}

impl Listed {
    /// The cells `picked` of an object whose cells are named `names`.
    pub fn new(names: &[Option<String>], picked: &CellSet) -> Self {
        let mut seen = HashSet::with_capacity(names.len());
        let mut twice = HashSet::new();
        for name in names.iter().flatten() {
            if !seen.insert(name.as_str()) {
                twice.insert(name.as_str());
            }
        }
        drop(seen);
        let of = |i: usize| names.get(i).and_then(Option::as_deref);
        let shared = picked
            .iter()
            .filter(|i| of(*i).is_some_and(|n| twice.contains(n)))
            .count() as u64;
        let by = if picked.iter().any(|i| of(i).is_none()) {
            By::Number(Why::Missing)
        } else if picked.iter().filter_map(of).any(unwritable) {
            By::Number(Why::Unwritable)
        } else if !twice.is_empty() {
            By::Number(Why::Shared)
        } else {
            By::Name
        };
        let few = (picked.len() <= FEW).then(|| {
            picked
                .iter()
                .map(|i| (i, of(i).unwrap_or_default().to_string()))
                .collect()
        });
        Listed {
            by,
            picked: picked.len(),
            shared,
            few,
        }
    }

    /// Whether the code reads the cells from a file.
    pub fn needs_file(&self) -> bool {
        self.few.is_none()
    }

    /// What a line of that file has.
    pub fn lines(&self) -> CellMapPickLines {
        match self.by {
            By::Name => CellMapPickLines::Names,
            By::Number(Why::Shared) => CellMapPickLines::NumbersAndNames,
            By::Number(_) => CellMapPickLines::Numbers,
        }
    }
}

/// Whether a list with one name a line can't hold `name`.
fn unwritable(name: &str) -> bool {
    name.chars().any(breaks_line)
}

/// What Python or R may take for the end of a line, or another control
/// character.
pub(super) fn breaks_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// The number of an object's first cell in its language.
fn first(kind: CellMapObject) -> usize {
    usize::from(kind != CellMapObject::AnnData)
}

/// The file that [`code`] reads: one picked cell a line.
pub fn file_text(
    names: &[Option<String>],
    picked: &CellSet,
    lines: CellMapPickLines,
    kind: CellMapObject,
) -> String {
    use std::fmt::Write as _;
    let mut text = String::new();
    for i in picked.iter() {
        let name = names.get(i).and_then(Option::as_deref).unwrap_or_default();
        let number = i + first(kind);
        let _ = match lines {
            CellMapPickLines::Names => writeln!(text, "{name}"),
            CellMapPickLines::NumbersAndNames => writeln!(text, "{number}\t{name}"),
            CellMapPickLines::Numbers => writeln!(text, "{number}"),
        };
    }
    text
}

/// What the picked cells are sent as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum What {
    /// Their names, or their numbers, in a list.
    #[default]
    List,
    /// A column of the object that says yes or no.
    Column,
    /// A new object with only these cells.
    Object,
}

/// What is asked for of an object's picked cells.
pub struct Asked<'a> {
    pub kind: CellMapObject,
    pub object: &'a CellMapInSession,
    /// How many cells the object has.
    pub cells: u64,
    /// Where they were picked, as people say it: "UMAP".
    pub on: &'a str,
    pub what: What,
    /// The variable or the column to make.
    pub name: &'a str,
    /// The file with the cells, as the code names it.
    pub file: &'a str,
}

/// The code that sends the cells `listed` as `asked`.
pub fn code(listed: &Listed, asked: &Asked<'_>) -> String {
    let mut code = format!(
        "# {} of {}'s {} cells, picked on its {}\n",
        grouped(listed.picked),
        asked.object.code,
        grouped(asked.cells),
        asked.on
    );
    let which = which(
        listed,
        asked.kind,
        &asked.object.code,
        asked.cells,
        asked.file,
    );
    for line in &which.checks {
        code.push_str(line);
        code.push('\n');
    }
    code.push_str(&if asked.kind == CellMapObject::AnnData {
        python(asked, &which)
    } else {
        r(asked, &which)
    });
    code
}

/// Which cells code means: a list of their names or numbers, and the lines
/// that go before it.
pub(super) struct Which {
    /// Why they go by number, and the check that these are still the cells.
    pub checks: Vec<String>,
    cells: String,
    by: By,
}

impl Which {
    /// Yes or no for every cell of `object`.
    pub fn python(&self, object: &str) -> String {
        let cells = &self.cells;
        match self.by {
            By::Name => format!("{object}.obs_names.isin({cells})"),
            By::Number(_) => format!("np.isin(np.arange({object}.n_obs), {cells})"),
        }
    }

    /// The same for an object in R.
    pub fn r(&self, object: &str) -> String {
        format!("{} %in% {}", r_cells(object, self.by), self.cells)
    }
}

/// What every cell of an object in R goes by.
fn r_cells(object: &str, by: By) -> String {
    match by {
        By::Name => format!("colnames({object})"),
        By::Number(_) => format!("seq_len(ncol({object}))"),
    }
}

/// The cells `listed` of the `object` with `cells` cells, read from `file`
/// when they are many.
pub(super) fn which(
    listed: &Listed,
    kind: CellMapObject,
    object: &str,
    cells: u64,
    file: &str,
) -> Which {
    if kind == CellMapObject::AnnData {
        python_which(listed, object, cells, file)
    } else {
        r_which(listed, object, cells, file)
    }
}

fn python_which(listed: &Listed, object: &str, all: u64, file: &str) -> Which {
    let open = format!("open({}, encoding=\"utf-8\")", literal(file));
    let cells = match (&listed.few, listed.by) {
        (Some(few), By::Name) => list("[", few.iter().map(|(_, n)| literal(n)), "]"),
        (Some(few), By::Number(_)) => list("[", few.iter().map(|(i, _)| i.to_string()), "]"),
        (None, By::Name) => format!("{open}.read().splitlines()"),
        (None, By::Number(_)) => format!("[int(line.split(\"\\t\")[0]) for line in {open}]"),
    };
    let mut checks = Vec::new();
    if let By::Number(why) = listed.by {
        checks.push(format!(
            "# {}, so these go by number, from 0",
            because(why, object)
        ));
        let same = match (&listed.few, why) {
            (Some(few), Why::Shared) => format!(
                "{object}.obs_names[{cells}].tolist() == {}",
                list("[", few.iter().map(|(_, n)| literal(n)), "]")
            ),
            (None, Why::Shared) => format!(
                "all(\n    {object}.obs_names[int(number)] == name\n    for number, name in \
                 (line.rstrip(\"\\n\").split(\"\\t\") for line in {open})\n)"
            ),
            _ => format!("{object}.n_obs == {all}"),
        };
        let changed = literal(&format!(
            "{object}'s cells have changed since these were picked"
        ));
        checks.push(format!("assert {same}, {changed}"));
    }
    Which {
        checks,
        cells,
        by: listed.by,
    }
}

fn r_which(listed: &Listed, object: &str, all: u64, file: &str) -> Which {
    let file = literal(file);
    let table = format!(
        "read.delim({file}, header = FALSE, quote = \"\", na.strings = character(), \
         colClasses = c(\"integer\", \"character\"), encoding = \"UTF-8\")"
    );
    let cells = match (&listed.few, listed.by) {
        (Some(few), By::Name) => list("c(", few.iter().map(|(_, n)| literal(n)), ")"),
        (Some(few), By::Number(_)) => list("c(", few.iter().map(|(i, _)| (i + 1).to_string()), ")"),
        (None, By::Name) => format!("readLines({file}, encoding = \"UTF-8\")"),
        (None, By::Number(Why::Shared)) => format!("{table}$V1"),
        (None, By::Number(_)) => format!("as.integer(readLines({file}))"),
    };
    let mut checks = Vec::new();
    if let By::Number(why) = listed.by {
        checks.push(format!("# {}, so these go by number", because(why, object)));
        let same = match (&listed.few, why) {
            (Some(few), Why::Shared) => format!(
                "identical(colnames({object})[{cells}], {})",
                list("c(", few.iter().map(|(_, n)| literal(n)), ")")
            ),
            (None, Why::Shared) => {
                format!("with({table}, identical(colnames({object})[V1], V2))")
            }
            _ => format!("ncol({object}) == {all}"),
        };
        checks.push(format!("stopifnot({same})"));
    }
    Which {
        checks,
        cells,
        by: listed.by,
    }
}

fn python(asked: &Asked<'_>, which: &Which) -> String {
    let (object, name, cells) = (&asked.object.code, asked.name, &which.cells);
    let column = literal(name);
    match asked.what {
        What::List => format!("{name} = {cells}"),
        What::Column => {
            let which = match which.by {
                By::Name => format!("loc[{cells}, {column}]"),
                By::Number(_) => {
                    format!("iloc[{cells}, {object}.obs.columns.get_loc({column})]")
                }
            };
            format!(
                "{object}.obs[{column}] = \"no\"\n{object}.obs.{which} = \"yes\"\n\
                 {object}.obs[{column}] = {object}.obs[{column}].astype(\"category\")"
            )
        }
        What::Object => {
            // An AnnData kept on disk has no copy of its own in memory.
            let copy = if asked.object.on_disk {
                "to_memory"
            } else {
                "copy"
            };
            format!("{name} = {object}[{cells}].{copy}()")
        }
    }
}

fn r(asked: &Asked<'_>, which: &Which) -> String {
    let (object, name, cells) = (&asked.object.code, asked.name, &which.cells);
    match asked.what {
        What::List => format!("{name} <- {cells}"),
        What::Column => {
            let picked = which.r(object);
            format!("{object}${name} <- ifelse({picked}, \"yes\", \"no\")")
        }
        What::Object => match (asked.kind, which.by) {
            (CellMapObject::Seurat, By::Name) => {
                format!("{name} <- subset({object}, cells = {cells})")
            }
            (CellMapObject::Seurat, By::Number(_)) => {
                format!("{name} <- subset({object}, cells = colnames({object})[{cells}])")
            }
            _ => format!("{name} <- {object}[, {cells}]"),
        },
    }
}

fn because(why: Why, object: &str) -> String {
    match why {
        Why::Shared => format!("Some of {object}'s cells share a name"),
        Why::Missing => "Some of these cells have no name".into(),
        Why::Unwritable => "Some of these cells' names can't go into a list".into(),
    }
}

/// `items` between `open` and `close`: on one line when they are few, else
/// as many to a line as the app's popup shows without breaking it.
fn list(open: &str, items: impl Iterator<Item = String>, close: &str) -> String {
    const LINE: usize = 46;
    let items: Vec<String> = items.collect();
    let one = items.join(", ");
    if one.chars().count() <= LINE {
        return format!("{open}{one}{close}");
    }
    let mut text = format!("{open}\n   ");
    let mut line = 3;
    for (i, item) in items.iter().enumerate() {
        let wide = item.chars().count() + 2;
        if line > 3 && line + wide > LINE {
            text.push_str("\n   ");
            line = 3;
        }
        text.push(' ');
        text.push_str(item);
        if i + 1 < items.len() {
            text.push(',');
        }
        line += wide;
    }
    format!("{text}\n{close}")
}

pub(super) fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut said = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            said.push(',');
        }
        said.push(d);
    }
    said
}

/// `base`, or the first of `base_2`, `base_3`… that `used` says no to.
pub fn free_name(base: &str, used: impl Fn(&str) -> bool) -> String {
    let next = (2_u64..).map(|k| format!("{base}_{k}"));
    std::iter::once(base.to_string())
        .chain(next)
        .find(|name| !used(name))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use proptest::prelude::*;

    use super::*;

    fn named(names: &[&str]) -> Vec<Option<String>> {
        names.iter().map(|n| Some(n.to_string())).collect()
    }

    fn picked(cells: usize, which: &[usize]) -> CellSet {
        CellSet::of(cells, |i| which.contains(&i))
    }

    fn written(
        kind: CellMapObject,
        names: &[Option<String>],
        which: &[usize],
        what: What,
    ) -> String {
        let object = CellMapInSession {
            code: "pbmc".into(),
            ..CellMapInSession::default()
        };
        let asked = Asked {
            kind,
            object: &object,
            cells: names.len() as u64,
            on: "UMAP",
            what,
            name: "picked_cells",
            file: "picked_cells.txt",
        };
        code(&Listed::new(names, &picked(names.len(), which)), &asked)
    }

    #[test]
    fn a_few_cells_are_written_into_the_code() {
        let names = named(&["A-1", "B-1", "C\"-1"]);
        let of = |kind, what| written(kind, &names, &[0, 2], what);
        let about = "# 2 of pbmc's 3 cells, picked on its UMAP\n";
        use CellMapObject::{AnnData, Seurat, SingleCellExperiment};
        assert_eq!(
            of(AnnData, What::List),
            format!("{about}picked_cells = [\"A-1\", \"C\\\"-1\"]")
        );
        assert_eq!(
            of(AnnData, What::Column),
            format!(
                "{about}pbmc.obs[\"picked_cells\"] = \"no\"\n\
                 pbmc.obs.loc[[\"A-1\", \"C\\\"-1\"], \"picked_cells\"] = \"yes\"\n\
                 pbmc.obs[\"picked_cells\"] = pbmc.obs[\"picked_cells\"].astype(\"category\")"
            )
        );
        assert_eq!(
            of(AnnData, What::Object),
            format!("{about}picked_cells = pbmc[[\"A-1\", \"C\\\"-1\"]].copy()")
        );
        assert_eq!(
            of(Seurat, What::Column),
            format!(
                "{about}pbmc$picked_cells <- ifelse(colnames(pbmc) %in% \
                 c(\"A-1\", \"C\\\"-1\"), \"yes\", \"no\")"
            )
        );
        assert_eq!(
            of(Seurat, What::Object),
            format!("{about}picked_cells <- subset(pbmc, cells = c(\"A-1\", \"C\\\"-1\"))")
        );
        assert_eq!(
            of(SingleCellExperiment, What::Object),
            format!("{about}picked_cells <- pbmc[, c(\"A-1\", \"C\\\"-1\")]")
        );
    }

    #[test]
    fn cells_that_share_a_name_go_by_number_and_are_checked() {
        let names = named(&["A", "B", "A"]);
        let python = written(CellMapObject::AnnData, &names, &[1, 2], What::List);
        assert!(python.contains("share a name, so these go by number, from 0\n"));
        assert!(python.contains("assert pbmc.obs_names[[1, 2]].tolist() == [\"B\", \"A\"], "));
        assert!(python.ends_with("\npicked_cells = [1, 2]"));
        let r = written(
            CellMapObject::SingleCellExperiment,
            &names,
            &[1, 2],
            What::List,
        );
        assert!(r.contains("stopifnot(identical(colnames(pbmc)[c(2, 3)], c(\"B\", \"A\")))\n"));
        assert!(r.ends_with("\npicked_cells <- c(2, 3)"));
        // Only one of the two is picked: its name would find both.
        let listed = Listed::new(&names, &picked(3, &[0, 1]));
        assert_eq!((listed.by, listed.shared), (By::Number(Why::Shared), 1));
        // Cells without names, or with names a list can't hold.
        let none = vec![None, Some("B".to_string())];
        let of =
            |names: &[Option<String>], which| Listed::new(names, &picked(names.len(), which)).by;
        assert_eq!(of(&none, &[0, 1]), By::Number(Why::Missing));
        assert_eq!(of(&none, &[1]), By::Name);
        let broken = named(&["A\u{85}B", "C"]);
        assert_eq!(of(&broken, &[0]), By::Number(Why::Unwritable));
        assert_eq!(of(&broken, &[1]), By::Name);
    }

    #[test]
    fn many_cells_go_through_a_file() {
        let names: Vec<Option<String>> = (0..60).map(|i| Some(format!("C{i}"))).collect();
        let fifty = Listed::new(&names, &CellSet::of(60, |i| i < 50));
        let more = Listed::new(&names, &CellSet::of(60, |i| i < 51));
        assert!(!fifty.needs_file() && more.needs_file());
        let code = written(
            CellMapObject::AnnData,
            &names,
            &(0..51).collect::<Vec<_>>(),
            What::List,
        );
        assert!(code.ends_with(
            "\npicked_cells = open(\"picked_cells.txt\", encoding=\"utf-8\").read().splitlines()"
        ));
        let two = picked(60, &[0, 7]);
        let file = |lines, kind| file_text(&names, &two, lines, kind);
        use CellMapPickLines::{Names, Numbers, NumbersAndNames};
        assert_eq!(file(Names, CellMapObject::Seurat), "C0\nC7\n");
        assert_eq!(file(Numbers, CellMapObject::AnnData), "0\n7\n");
        assert_eq!(
            file(NumbersAndNames, CellMapObject::SingleCellExperiment),
            "1\tC0\n8\tC7\n"
        );
    }

    #[test]
    fn a_long_list_takes_several_lines() {
        let names: Vec<Option<String>> = (0..50)
            .map(|i| Some(format!("AAACCCAAGAAACACT-{i}")))
            .collect();
        let all: Vec<usize> = (0..50).collect();
        let code = written(CellMapObject::Seurat, &names, &all, What::List);
        assert!(code.lines().all(|l| l.chars().count() <= 46), "{code}");
        assert_eq!(code.matches('"').count(), 100);
        assert!(code.ends_with("\"\n)") && !code.contains(",\n)"));
    }

    #[test]
    fn a_free_name_is_the_first_not_used() {
        let used = |taken: &'static [&str]| move |n: &str| taken.contains(&n);
        assert_eq!(free_name("picked_cells", used(&[])), "picked_cells");
        assert_eq!(
            free_name("picked_cells", used(&["picked_cells", "picked_cells_2"])),
            "picked_cells_3"
        );
    }

    proptest! {
        #[test]
        fn a_set_of_cells_is_the_cells_put_in_it(
            cells in 0_usize..200,
            a in prop::collection::btree_set(0_usize..200, 0..80),
            b in prop::collection::btree_set(0_usize..200, 0..80),
        ) {
            let keep = |s: BTreeSet<usize>| -> BTreeSet<usize> {
                s.into_iter().filter(|i| *i < cells).collect()
            };
            let (a, b) = (keep(a), keep(b));
            let (x, y) = (
                CellSet::of(cells, |i| a.contains(&i)),
                CellSet::of(cells, |i| b.contains(&i)),
            );
            let all = |s: &CellSet| s.iter().collect::<BTreeSet<_>>();
            prop_assert_eq!(all(&x), a.clone());
            prop_assert_eq!(x.len(), a.len() as u64);
            prop_assert!(x.iter().is_sorted());
            prop_assert_eq!(all(&x.with(&y)), &a | &b);
            prop_assert_eq!(all(&x.without(&y)), &a - &b);
            prop_assert!((0..210).all(|i| x.has(i) == a.contains(&i)));
            prop_assert_eq!(CellSet::from_base64(&x.to_base64(), cells), Some(x.clone()));
            // Another object's cells are never taken for these.
            prop_assert!(CellSet::from_base64(&x.to_base64(), cells + 8).is_none());
        }

        /// Names are used only when they find the picked cells and no others.
        #[test]
        fn names_are_used_only_when_they_find_the_same_cells(
            names in prop::collection::vec(prop::option::weighted(0.9, "[a-c]{1,2}|[a-z]{6}|x\n"), 0..12),
            which in prop::collection::btree_set(0_usize..12, 0..12),
        ) {
            let set = CellSet::of(names.len(), |i| which.contains(&i));
            let listed = Listed::new(&names, &set);
            let file = file_text(&names, &set, listed.lines(), CellMapObject::AnnData);
            let lines: Vec<&str> = file.lines().collect();
            prop_assert_eq!(lines.len() as u64, set.len());
            let found: Vec<usize> = match listed.by {
                By::Name => (0..names.len())
                    .filter(|i| names[*i].as_deref().is_some_and(|n| lines.contains(&n)))
                    .collect(),
                By::Number(_) => lines
                    .iter()
                    .map(|l| l.split('\t').next().unwrap().parse().unwrap())
                    .collect(),
            };
            prop_assert_eq!(found, set.iter().collect::<Vec<_>>());
        }
    }
}
