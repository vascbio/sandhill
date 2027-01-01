//! Which group is which while names change. What the person chose by a
//! group's name (the group compared with, the pairs, the colours, the
//! figure's names, the value that means the event happened) belongs to the
//! group itself, so it follows a new name; a name that is empty, or is
//! another group's for a moment, while one types; and undo and redo.
//!
//! What We know (and the request) hold the names as the table shows them.
//! Here each group is known by the cells that name it: the cell over its
//! column, the one before its row, or every cell of the column that says
//! each row's group. A group whose cells are gone from the table, or have
//! no name, keeps the last one it had, and the page says when a result
//! can't use what was chosen (`words::control_gone`, `words::pairs_gone`).

use std::collections::{BTreeMap, BTreeSet};

use sandhill_proto::{
    CountsFacts, CountsLayout, Known, MeasureFacts, OneRowIs, QuickFrom, SurvivalFacts,
    SurvivalLayout, SurvivalTest, TwoWay, XyFacts,
};

use super::grid::{Grid, Line, NAMES};
use super::spec::{self, Turn};
use super::{counts, guess, kept, several, survival, two_way, xy};

/// A cell that holds a name, by its row and its column themselves.
type Cell = (Line, Line);
/// The row of the names over the columns, in a [`Cell`].
const TOP: Line = 0;

/// Where the table's layout has its groups' names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Kind {
    #[default]
    None,
    /// Over the columns, each column a group.
    Columns,
    /// Before the rows, each row a group.
    Rows,
    /// Over the columns, one name for the repeats side by side under it.
    Levels,
    /// In the cells of this column, one row for each value or person.
    Cells(Line),
}

impl Kind {
    /// Each cell names a group of its own, whatever the others say.
    fn alone(self) -> bool {
        matches!(self, Kind::Columns | Kind::Rows)
    }
}

/// The cells that name the groups, with the names there are.
struct Naming {
    kind: Kind,
    /// Those with a name.
    cells: BTreeMap<Cell, String>,
    /// All of them.
    places: BTreeSet<Cell>,
}

impl Naming {
    fn new(kind: Kind, cells: impl Iterator<Item = (Cell, String)>) -> Self {
        let mut naming = Naming {
            kind,
            cells: BTreeMap::new(),
            places: BTreeSet::new(),
        };
        for (at, name) in cells {
            naming.places.insert(at);
            if !name.trim().is_empty() {
                naming.cells.insert(at, name.trim().to_string());
            }
        }
        naming
    }

    /// The cells that hold `name`.
    fn called(&self, name: &str) -> Vec<Cell> {
        let cells = self.cells.iter();
        cells
            .filter_map(|(at, n)| (n == name).then_some(*at))
            .collect()
    }

    /// Over the columns `cols` (from 0).
    fn over(kind: Kind, grid: &Grid, cols: impl Iterator<Item = usize>) -> Self {
        let cell = |c: usize| Some(((TOP, *grid.col_ids.get(c)?), grid.groups[c].clone()));
        Self::new(kind, cols.filter_map(cell))
    }

    /// In column `col` (0: the rows' names).
    fn down(grid: &Grid, col: usize) -> Self {
        let line = match col.checked_sub(1) {
            Some(c) => grid.col_ids[c],
            None => NAMES,
        };
        let rows = grid.row_ids.iter().enumerate();
        Self::new(
            Kind::Cells(line),
            rows.map(|(r, id)| ((*id, line), survival::text(grid, col, r))),
        )
    }

    /// One name over the repeats side by side: the columns that have one of
    /// their own (`two_way::columns` carries it on).
    fn levels(grid: &Grid, from: usize) -> Self {
        let mut any = false;
        let own = (from..grid.cols()).filter(|&c| {
            let name = grid.groups[c].trim();
            let own = !name.is_empty() && !(any && name == format!("Group {}", c + 1));
            any |= own;
            own
        });
        Self::over(Kind::Levels, grid, own)
    }

    /// None when the table isn't read as the layout now.
    fn groups(facts: &MeasureFacts, grid: &Grid) -> Option<Self> {
        if let Some(s) = &facts.survival {
            return Self::survival(grid, s.picked);
        }
        if let Some(c) = &facts.counts {
            let shape = counts::shape(grid, c.picked)?;
            return Some(match shape.layout {
                CountsLayout::People => Self::down(grid, shape.cols[0] + 1),
                CountsLayout::Counts => Self::before(grid, |r| grid.names[r].clone()),
            });
        }
        if let Some(x) = &facts.xy {
            let shape = xy::read(grid, x)?;
            return (shape.two_lines).then(|| Self::levels(grid, usize::from(!shape.x_in_names)));
        }
        if let Some(s) = &facts.several {
            return several::grid_col(grid, &s.group_column).map(|col| Self::down(grid, col));
        }
        if facts.two_way.is_some() {
            return Some(Self::levels(grid, 0));
        }
        match spec::turn(facts, grid) {
            Turn::Columns => Some(Self::over(Kind::Columns, grid, 0..grid.cols())),
            Turn::Times => Self::survival(grid, false),
            Turn::Rows => {
                let shape = spec::turned(facts, grid)?;
                Some(Self::before(grid, |r| xy::row_label(grid, &shape, r)))
            }
        }
    }

    /// Each row a group, called `name`.
    fn before(grid: &Grid, name: impl Fn(usize) -> String) -> Self {
        let rows = grid.row_ids.iter().enumerate();
        Self::new(Kind::Rows, rows.map(|(r, id)| ((*id, NAMES), name(r))))
    }

    fn survival(grid: &Grid, picked: bool) -> Option<Self> {
        let shape = survival::shape(grid, picked)?;
        match shape.layout {
            SurvivalLayout::Prism => {
                let cols = shape.groups.iter().filter_map(|c| c.checked_sub(1));
                Some(Self::over(Kind::Columns, grid, cols))
            }
            SurvivalLayout::Rows => shape.group.map(|col| Self::down(grid, col)),
        }
    }

    /// The outcomes in a table of counts, which its figure colours.
    fn outcomes(facts: &MeasureFacts, grid: &Grid) -> Option<Self> {
        let shape = counts::shape(grid, facts.counts.as_ref()?.picked)?;
        Some(match shape.layout {
            CountsLayout::People => Self::down(grid, shape.cols[1] + 1),
            CountsLayout::Counts => Self::over(Kind::Columns, grid, shape.cols.into_iter()),
        })
    }

    /// What the event's column says of each person.
    fn events(facts: &MeasureFacts, grid: &Grid) -> Option<Self> {
        let picked = facts.survival.as_ref()?.picked;
        Some(Self::down(grid, survival::shape(grid, picked)?.event?))
    }
}

/// A group, and the names it had.
#[derive(Debug, Clone, PartialEq, Default)]
struct Group {
    /// The one it has, or had last.
    name: String,
    /// The last one that no other had beside it: it goes by this once it is
    /// gone, so that another of that name isn't taken for it.
    own: String,
    /// Those that name it. None yet for one that What we know names and the
    /// table doesn't. More than one for a column or a row that was deleted
    /// and is in the table again: undo and redo have now one, now another.
    cells: Vec<Cell>,
    /// Whose numbers the table held then (`Grid::numbers`).
    numbers: Line,
    /// The names that no cell has any more, each with the cells that had it
    /// last: when one of those has it again (undone, or typed again), it is
    /// the group's again.
    past: Vec<(String, Vec<Cell>)>,
    /// The groups that its cells were of whenever it came into the table: it
    /// is one of those being given a new name, cell by cell.
    from: BTreeSet<usize>,
    /// The table has it now.
    here: bool,
}

/// The groups that a table has, and those it had.
#[derive(Debug, Clone, PartialEq, Default)]
struct Groups {
    kind: Kind,
    all: Vec<Group>,
    /// The groups that each cell named last, while it is empty too: two for
    /// one that was given another's name.
    of: BTreeMap<Cell, BTreeSet<usize>>,
}

impl Groups {
    /// The group called `name`, one in the table first.
    fn called(&mut self, name: &str) -> usize {
        let find = |here: bool| {
            let mut all = self.all.iter();
            all.position(|g| g.called() == name && (g.here || !here))
        };
        find(true).or_else(|| find(false)).unwrap_or_else(|| {
            self.all.push(Group {
                name: name.to_string(),
                own: name.to_string(),
                ..Group::default()
            });
            self.all.len() - 1
        })
    }

    /// Whether `gone` isn't in the table any more and its cells are all
    /// `now`'s.
    fn was(&self, gone: usize, now: usize) -> bool {
        let (gone, now) = (&self.all[gone], &self.all[now]);
        let its = |cell: &Cell| now.cells.contains(cell);
        !gone.here && !gone.cells.is_empty() && gone.cells.iter().all(its)
    }

    /// Repeats given a new name one by one were two groups for a while, and
    /// are one again once they have one name: the one that knows the names
    /// before.
    fn same(&self, id: usize) -> usize {
        let g = &self.all[id];
        if self.kind.alone() || !g.here {
            return id;
        }
        let same = |of: &&usize| self.all[**of].here && self.all[**of].name == g.name;
        g.from.iter().find(same).copied().unwrap_or(id)
    }

    /// Follows the names that the table has now; nothing when they are the
    /// ones it followed last.
    fn follow(&mut self, now: &Naming, numbers: Line) {
        let alone = now.kind.alone();
        let was: Vec<Group> = self.all.clone();
        for (i, g) in self.all.iter_mut().enumerate() {
            let others = was.iter().filter(|o| o.here && !o.from.contains(&i));
            let others: Vec<&String> = others.map(|o| &o.name).collect();
            g.follow(i, now, numbers, &others, &self.of);
        }
        for (cell, name) in &now.cells {
            let known = |g: &Group| match alone {
                true => g.cells.contains(cell),
                false => g.here && g.name == *name,
            };
            if self.all.iter().any(known) {
                continue;
            }
            // One that What we know names already, one whose column or row
            // was deleted, or a new one.
            let waits = |g: &Group| {
                let gone = alone && !g.cells.iter().any(|cell| now.places.contains(cell));
                g.called() == name && (gone || g.cells.is_empty())
            };
            let g = match self.all.iter().position(waits) {
                Some(i) => &mut self.all[i],
                None => {
                    self.all.push(Group::default());
                    self.all.last_mut().expect("just pushed")
                }
            };
            g.name.clone_from(name);
            match alone {
                true => g.cells.push(*cell),
                false => g.cells = now.called(name),
            }
            (g.here, g.numbers) = (true, numbers);
        }
        for (i, g) in self.all.iter_mut().enumerate() {
            if g.here && !was.get(i).is_some_and(|g| g.here) {
                let of = g.cells.iter().filter_map(|cell| self.of.get(cell));
                let of: BTreeSet<usize> = of.flatten().copied().collect();
                // Those of these too, when they came the same way.
                let theirs = of.iter().filter_map(|of| was.get(*of));
                let theirs: Vec<usize> = theirs.flat_map(|g| g.from.clone()).collect();
                g.from
                    .extend(of.into_iter().chain(theirs).filter(|of| *of != i));
            }
        }
        for i in 0..self.all.len() {
            let twin = |g: &Group| g.here && g.name == self.all[i].name;
            let one = !alone || self.all.iter().filter(|g| twin(g)).count() == 1;
            let g = &mut self.all[i];
            if g.here && one {
                g.own.clone_from(&g.name);
            }
        }
        self.of.retain(|cell, _| !now.cells.contains_key(cell));
        for (i, g) in self.all.iter().enumerate().filter(|(_, g)| g.here) {
            for cell in &g.cells {
                self.of.entry(*cell).or_default().insert(i);
            }
        }
    }
}

impl Group {
    fn called(&self) -> &str {
        if self.here { &self.name } else { &self.own }
    }

    /// `others`: the names of the groups there were beside it; `of`: the
    /// groups that each cell named.
    fn follow(
        &mut self,
        id: usize,
        now: &Naming,
        numbers: Line,
        others: &[&String],
        of: &BTreeMap<Cell, BTreeSet<usize>>,
    ) {
        let was_here = std::mem::take(&mut self.here);
        if now.kind.alone() {
            let home = self.cells.iter().find(|cell| now.places.contains(cell));
            if let Some(name) = home.and_then(|cell| now.cells.get(cell)) {
                self.name.clone_from(name);
                self.here = true;
            }
            return;
        }
        let same_numbers = self.numbers == numbers;
        // Another group's since, or its own still, empty or not.
        let its = |cell: &&Cell| of.get(*cell).is_some_and(|of| of.contains(&id));
        let back = self.past.iter().rposition(|(old, cells)| {
            let mut its = cells.iter().filter(its);
            same_numbers && its.any(|cell| now.cells.get(cell) == Some(old))
        });
        if let Some(i) = back {
            self.name = self.past[i].0.clone();
            self.past.truncate(i);
        }
        let mut cells = now.called(&self.name);
        // It is back with one of its cells, or in rows or columns that are
        // new; another group that is named as it was is another.
        let back = |cell: &Cell| self.cells.contains(cell) || !of.contains_key(cell);
        if !was_here && !cells.iter().any(back) {
            cells.clear();
        }
        if cells.is_empty() && same_numbers {
            // No cell has its name: the one that most of its cells have,
            // unless they went to another group and it has none any more.
            let mut names: BTreeMap<&String, usize> = BTreeMap::new();
            let named = self.cells.iter().filter(its);
            for name in named.filter_map(|cell| now.cells.get(cell)) {
                *names.entry(name).or_default() += 1;
            }
            let most = names.into_iter().rev().max_by_key(|(_, n)| *n);
            let Some((name, _)) = most.filter(|(name, _)| !others.contains(name)) else {
                return;
            };
            cells = now.called(name);
            let was = std::mem::replace(&mut self.name, name.clone());
            self.past.push((was, std::mem::take(&mut self.cells)));
        }
        if !cells.is_empty() {
            self.cells = cells;
            self.numbers = numbers;
            self.here = true;
        }
    }
}

/// What goes by a group's name: by the name itself in What we know, by the
/// group here.
#[derive(Debug, Clone, PartialEq, Default)]
struct Chosen<T: Ord> {
    /// The group that the others are compared with; or the value that means
    /// the event happened, as the person said.
    one: Option<T>,
    pairs: Vec<[T; 2]>,
    colours: BTreeMap<T, String>,
    labels: BTreeMap<T, String>,
}

impl Chosen<String> {
    fn groups(facts: &MeasureFacts) -> Self {
        let control = match &facts.counts {
            Some(c) => &c.control,
            None => &facts.control,
        };
        Chosen {
            one: control.as_ref().map(|c| c.value.clone()),
            pairs: facts.pairs.clone(),
            colours: match facts.counts {
                Some(_) => BTreeMap::new(),
                None => facts.options.colours.clone(),
            },
            labels: facts.options.names.clone(),
        }
    }

    fn outcomes(facts: &MeasureFacts) -> Self {
        Chosen {
            colours: facts.options.colours.clone(),
            ..Chosen::default()
        }
    }

    fn event(facts: &MeasureFacts) -> Self {
        let event = facts.survival.as_ref().and_then(|s| s.event_value.as_ref());
        Chosen {
            one: event
                .filter(|k| k.from == QuickFrom::Told)
                .map(|k| k.value.clone()),
            ..Chosen::default()
        }
    }
}

/// The names that one layout reads, and what the person chose by them.
#[derive(Debug, Clone, PartialEq, Default)]
struct Names {
    groups: Groups,
    chosen: Chosen<usize>,
    /// The names in What we know as they were left: another there now is
    /// the person's.
    said: Chosen<String>,
}

impl Chosen<usize> {
    /// Another group in the place of each.
    fn each(&mut self, group: impl Fn(usize) -> usize) {
        self.one = self.one.map(&group);
        for pair in &mut self.pairs {
            *pair = pair.map(&group);
        }
        for chosen in [&mut self.colours, &mut self.labels] {
            // Of two, the one chosen for the later name.
            let all = std::mem::take(chosen).into_iter();
            *chosen = all.map(|(id, value)| (group(id), value)).collect();
        }
    }
}

impl Names {
    fn name(&self, group: usize) -> String {
        self.groups.all[group].called().to_string()
    }

    /// What goes by a name that the table never had, as in an analysis made
    /// before, is that of the group that has got the name since.
    fn adopt(&mut self) {
        let groups = &self.groups;
        self.chosen.each(|id| {
            let mut all = groups.all.iter();
            let has = |g: &Group| g.here && g.name == groups.all[id].name;
            match groups.all[id].cells.is_empty() {
                true => all.position(has).unwrap_or(id),
                false => id,
            }
        });
    }

    /// What is `said` now and wasn't is what the person chose.
    fn choose(&mut self, said: Chosen<String>) {
        let was = std::mem::replace(&mut self.said, said.clone());
        let (groups, chosen) = (&mut self.groups, &mut self.chosen);
        if said.one != was.one {
            chosen.one = said.one.map(|name| groups.called(&name));
        }
        if said.pairs != was.pairs {
            let kept = std::mem::take(&mut chosen.pairs);
            for pair in &said.pairs {
                let known = was.pairs.iter().position(|p| p == pair);
                chosen.pairs.push(match known.and_then(|i| kept.get(i)) {
                    Some(pair) => *pair,
                    None => [groups.called(&pair[0]), groups.called(&pair[1])],
                });
            }
        }
        for (chosen, said, was) in [
            (&mut chosen.colours, &said.colours, &was.colours),
            (&mut chosen.labels, &said.labels, &was.labels),
        ] {
            for name in was.keys().chain(said.keys()) {
                if was.get(name) == said.get(name) {
                    continue;
                }
                let Some(value) = said.get(name) else {
                    chosen.retain(|id, _| groups.all[*id].called() != name);
                    continue;
                };
                // In place of what was chosen for one that is gone and that
                // these cells named before; not of what another of this name
                // had, which may come back.
                let group = groups.called(name);
                chosen.retain(|id, _| {
                    let g = &groups.all[*id];
                    !(g.here && g.name == *name || groups.was(*id, group))
                });
                chosen.insert(group, value.clone());
            }
        }
    }

    /// The names that its groups have now, in What we know.
    fn say(&mut self, facts: &mut MeasureFacts) {
        let groups = &self.groups;
        self.chosen.each(|id| groups.same(id));
        let control = match &mut facts.counts {
            Some(c) => &mut c.control,
            None => &mut facts.control,
        };
        if let (Some(group), Some(control)) = (self.chosen.one, control) {
            control.value = self.name(group);
        }
        let pairs = self.chosen.pairs.iter();
        facts.pairs = pairs.map(|pair| pair.map(|g| self.name(g))).collect();
        facts.options.names = self.named(&self.chosen.labels);
        if facts.counts.is_none() {
            facts.options.colours = self.named(&self.chosen.colours);
        }
        self.said = Chosen::groups(facts);
    }

    /// The same of a table of counts' outcomes: their colours.
    fn say_outcomes(&mut self, facts: &mut MeasureFacts) {
        let groups = &self.groups;
        self.chosen.each(|id| groups.same(id));
        facts.options.colours = self.named(&self.chosen.colours);
        self.said = Chosen::outcomes(facts);
    }

    /// `chosen` by the groups' names now.
    fn named(&self, chosen: &BTreeMap<usize, String>) -> BTreeMap<String, String> {
        // Where two have one name, the one that the table has.
        let here = |(group, _): &(&usize, &String)| self.groups.all[**group].here;
        let (here, gone): (Vec<_>, Vec<_>) = chosen.iter().partition(here);
        let all = gone.into_iter().chain(here);
        all.map(|(g, v)| (self.name(*g), v.clone())).collect()
    }
}

/// The names as the table's layout reads them now, and as those it was
/// read as before did: a cell emptied for a moment can make it another.
#[derive(Debug, Clone, PartialEq, Default)]
struct Read {
    now: Names,
    before: Vec<Names>,
}

impl Read {
    /// Another layout has its names elsewhere: its groups are found by the
    /// names in What we know (`said`).
    fn follow(&mut self, naming: Option<Naming>, numbers: Line, said: Chosen<String>) {
        let Some(naming) = naming else {
            return;
        };
        let other = naming.kind != self.now.groups.kind;
        if other {
            let same = |names: &Names| names.groups.kind == naming.kind;
            let names = match self.before.iter().position(same) {
                Some(i) => self.before.swap_remove(i),
                None => {
                    let mut names = Names::default();
                    names.groups.kind = naming.kind;
                    names
                }
            };
            self.before.push(std::mem::replace(&mut self.now, names));
        }
        self.now.groups.follow(&naming, numbers);
        if other {
            self.now.choose(said);
        }
    }
}

/// The column that people are matched by, as the person said, and the test:
/// these go by the column, whatever its name.
type Strata = Option<(Option<Line>, SurvivalTest)>;

fn strata(facts: &MeasureFacts, grid: &Grid) -> Strata {
    let s = facts.survival.as_ref().filter(|s| s.strata_told)?;
    let line = |c: usize| match c.checked_sub(1) {
        Some(c) => grid.col_ids.get(c).copied(),
        None => Some(NAMES),
    };
    Some((s.strata_column.and_then(line), s.test))
}

/// Answers to a layout that the table isn't read as for now: a cell or a
/// name was emptied, to type another. They are back when it is again.
#[derive(Debug, Clone, PartialEq, Default)]
struct Answers {
    one_row_is: Option<Known<OneRowIs>>,
    two_way: Option<TwoWay>,
    xy: Option<XyFacts>,
    survival: Option<SurvivalFacts>,
    counts: Option<CountsFacts>,
}

/// A table as What we know last followed it, with what is remembered from
/// one change to the next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Followed {
    grid: Grid,
    groups: Read,
    outcomes: Read,
    events: Read,
    /// As the person said, and as What we know had it last.
    strata: Strata,
    strata_said: Strata,
    answers: Answers,
}

impl Followed {
    pub fn new(grid: Grid) -> Self {
        Followed {
            grid,
            ..Followed::default()
        }
    }

    /// Keeps What we know in step with the table after a change: what goes
    /// by a group's name follows the group, the groups are the table's,
    /// and what was only guessed is guessed again. True when What we know
    /// changed.
    pub fn follow(&mut self, facts: &mut MeasureFacts, grid: &Grid) -> bool {
        let start = facts.clone();
        xy::stay(facts, &self.grid, grid);
        self.learn(facts, grid);
        self.rename(facts, grid);
        self.match_by(facts, grid);
        let read = facts.clone();
        spec::follow_layout(facts, grid);
        self.answers.follow(&read, facts, grid);
        self.layout(facts, grid);
        self.rename(facts, grid);
        control(facts);
        // One that was only found is the group's too from here on.
        self.groups.now.choose(Chosen::groups(facts));
        if facts.counts.is_some() {
            self.outcomes.now.choose(Chosen::outcomes(facts));
        }
        self.events.now.said = Chosen::event(facts);
        self.strata_said = strata(facts, grid);
        kept::follow(facts, &self.grid, grid);
        self.grid = grid.clone();
        *facts != start
    }

    /// The person picks the control, or the pairs: of the groups there are,
    /// though What we know may have had the same names of others before.
    pub fn picks_control(&mut self) {
        self.groups.now.said.one = None;
    }

    pub fn picks_pairs(&mut self) {
        self.groups.now.said.pairs.clear();
    }

    /// Another layout is picked: what was answered in the one that is left
    /// stays with it (`layouts::pick`), and none of it goes to this one.
    pub fn picks_layout(&mut self) {
        self.answers = Answers::default();
    }

    /// A name half typed: what goes by it follows it already. Nothing is
    /// guessed from the text as far as it goes: the first digits of a
    /// number could make the table one of another kind.
    pub fn follow_names(mut self, facts: &mut MeasureFacts, grid: &Grid) {
        xy::stay(facts, &self.grid, grid);
        self.learn(facts, grid);
        self.rename(facts, grid);
        kept::follow(facts, &self.grid, grid);
    }

    /// The groups of the table as it was, and what the person chose since;
    /// `now` is the table after the change.
    fn learn(&mut self, facts: &MeasureFacts, now: &Grid) {
        let grid = std::mem::take(&mut self.grid);
        self.layout(facts, &grid);
        self.groups.now.choose(Chosen::groups(facts));
        if facts.counts.is_some() {
            self.outcomes.now.choose(Chosen::outcomes(facts));
        }
        // A name undone was the group's for a while only.
        if !now.can_redo() {
            self.groups.now.adopt();
            self.outcomes.now.adopt();
        }
        self.events.now.choose(Chosen::event(facts));
        let said = strata(facts, &grid);
        if said != self.strata_said {
            self.strata = said;
        }
        self.grid = grid;
    }

    /// The groups as the table's layout has them.
    fn layout(&mut self, facts: &MeasureFacts, grid: &Grid) {
        let groups = Naming::groups(facts, grid);
        self.groups
            .follow(groups, grid.numbers, Chosen::groups(facts));
        let outcomes = Naming::outcomes(facts, grid);
        self.outcomes
            .follow(outcomes, grid.numbers, Chosen::outcomes(facts));
        let events = Naming::events(facts, grid);
        self.events
            .follow(events, grid.numbers, Chosen::event(facts));
    }

    /// The names that the table has now, in What we know, while it is still
    /// read as it was.
    fn rename(&mut self, facts: &mut MeasureFacts, grid: &Grid) {
        for (read, now) in [
            (&mut self.groups, Naming::groups(facts, grid)),
            (&mut self.outcomes, Naming::outcomes(facts, grid)),
            (&mut self.events, Naming::events(facts, grid)),
        ] {
            let names = &mut read.now.groups;
            if let Some(now) = now.filter(|now| now.kind == names.kind) {
                names.follow(&now, grid.numbers);
            }
        }
        self.groups.now.say(facts);
        if facts.counts.is_some() {
            self.outcomes.now.say_outcomes(facts);
        }
        let events = &self.events.now;
        let event = events.chosen.one.map(|value| &events.groups.all[value]);
        if let (Some(event), Some(s)) = (event.filter(|e| e.here), facts.survival.as_mut()) {
            s.event_value = Some(Known::told(event.name.clone()));
        }
    }

    /// The column that people are matched by, where it is now.
    fn match_by(&self, facts: &mut MeasureFacts, grid: &Grid) {
        let (Some(s), Some((line, test))) = (facts.survival.as_mut(), self.strata) else {
            return;
        };
        let at = |line: Line| match line {
            NAMES => Some(0),
            _ => Some(grid.col_ids.iter().position(|id| *id == line)? + 1),
        };
        let column = line.and_then(at);
        if line.is_some() && column.is_none() {
            return;
        }
        s.strata_column = column;
        // Another test picked while the column was away stays.
        if s.strata_told || s.test == SurvivalTest::Logrank {
            s.test = test;
        }
        s.strata_told = true;
    }
}

/// The group that the others are compared with: the one that the person
/// said, whatever becomes of it; else one whose name says so; else, once a
/// result compared with it, the one it was; else the first.
fn control(facts: &mut MeasureFacts) {
    if facts.xy.is_some() || facts.survival.is_some() {
        return;
    }
    let groups = &facts.groups.value;
    let (control, found) = match &mut facts.counts {
        Some(c) => (
            &mut c.control,
            counts::guess_control(groups).map(|g| (counts::says_control(&g), g)),
        ),
        None => (
            &mut facts.control,
            guess::control(groups).map(|(g, _)| (guess::says_control(&g), g)),
        ),
    };
    if control.as_ref().is_some_and(|c| c.from == QuickFrom::Told) {
        return;
    }
    let was = control.take();
    let was = was.filter(|c| facts.drawn.is_some() && groups.contains(&c.value));
    *control = match found {
        Some((false, first)) => was.or(Some(Known::found(first))),
        Some((true, named)) => Some(Known::found(named)),
        None => None,
    };
}

impl Answers {
    /// `facts` as `read` before the table changed.
    fn follow(&mut self, read: &MeasureFacts, facts: &mut MeasureFacts, grid: &Grid) {
        /// Whether what is remembered is an answer again.
        fn back<T: Clone>(kept: &mut Option<T>, read: &Option<T>, now: &mut Option<T>) -> bool {
            match (read, &now) {
                (Some(read), None) => *kept = Some(read.clone()),
                (None, Some(_)) if kept.is_some() => {
                    *now = kept.take();
                    return true;
                }
                _ => {}
            }
            false
        }
        if back(&mut self.xy, &read.xy, &mut facts.xy) {
            xy::follow(facts, grid);
        }
        if back(&mut self.survival, &read.survival, &mut facts.survival) {
            survival::follow(facts, grid);
        }
        if back(&mut self.counts, &read.counts, &mut facts.counts) {
            counts::follow(facts, grid);
        }
        if back(&mut self.two_way, &read.two_way, &mut facts.two_way) {
            two_way::follow(facts, grid);
        }
        let told =
            |k: &Option<Known<OneRowIs>>| k.as_ref().is_some_and(|k| k.from == QuickFrom::Told);
        if told(&facts.one_row_is) {
            self.one_row_is = None;
        } else if told(&read.one_row_is) {
            self.one_row_is.clone_from(&read.one_row_is);
        }
        // Time to an event and counts have their own: a row is a person.
        let asks = facts.survival.is_none()
            && facts.counts.is_none()
            && spec::turn(facts, grid) != Turn::Times;
        if asks && self.one_row_is.is_some() {
            facts.one_row_is = self.one_row_is.take();
        }
    }
}
