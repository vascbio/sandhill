//! The bench Guides' tables, each column as wide as what it holds
//! (`look::columns`; Juanjose, 2026-12-26). A cell says how wide it is
//! whole beside what draws it, so that neither changes without the other.

use nsh_core::prelude::*;

use super::reads::view::{cell_text, long_cell, scrolling_table, table_row};
use crate::look::{
    self,
    columns::{self, cut_text},
};
use crate::quick::view::gp;

/// What a cell holds, and how wide that is whole.
pub struct Held {
    drawn: Vec<AnyElement>,
    width: f32,
    /// What its column gives it: less than the whole for a text that ends
    /// in "…" where the page has no room for it.
    needs: f32,
}

/// Words, a name or a number, always whole.
pub fn said(s: impl Into<String>) -> Held {
    let s = s.into();
    let width = columns::words().width(&s);
    Held::new(cell_text(s), width)
}

/// [`said`] in a colour.
pub fn tinted(s: impl Into<String>, colour: AdaptiveColor) -> Held {
    let s = s.into();
    let width = columns::words().width(&s);
    Held::new(cell_text(s).text_color(colour), width)
}

pub fn muted(s: impl Into<String>) -> Held {
    tinted(s, gp().muted)
}

/// [`said`], semibold.
pub fn strong(s: impl Into<String>) -> Held {
    let s = s.into();
    let width = columns::heading().width(&s);
    Held::new(cell_text(s).font_weight(FontWeight::SEMIBOLD), width)
}

/// What may be long without end, in a column that [`Column::grows`]: cut
/// where the page has no room for it, the whole under the pointer
/// ([`Held::at_least`]).
pub fn listed(s: impl Into<String>, colour: AdaptiveColor) -> Held {
    let s = s.into();
    let width = columns::words().width(&s);
    Held {
        needs: 0.0,
        ..Held::new(cut_text(s, |t| t.text_color(colour)), width)
    }
}

impl Held {
    /// A field, a button or a menu, `width` wide.
    pub fn new(view: impl IntoElement, width: f32) -> Held {
        Held {
            drawn: vec![view.into_element()],
            width,
            needs: width,
        }
    }

    pub fn nothing() -> Held {
        Held::new(view(), 0.0)
    }

    /// With something that takes no room: what a copy says of a control.
    pub fn and(mut self, view: impl IntoElement) -> Held {
        self.drawn.push(view.into_element());
        self
    }

    /// A [`listed`] text with room for all of it up to `width`.
    pub fn at_least(self, width: f32) -> Held {
        Held {
            needs: self.width.min(width),
            ..self
        }
    }

    /// A sentence that goes on over two lines, never more than two.
    pub fn wrapped(s: impl Into<String>) -> Held {
        let s = s.into();
        let face = columns::words();
        // A line ends before a word that has no room left.
        let word = face.widest(s.split(' '));
        let width = face.width(&s) / 2.0 + word;
        Held::new(super::images::view::muted(s), width)
    }

    /// One under another, [`look::GAP_4`] apart.
    pub fn under(parts: Vec<Held>, all: impl FnOnce(View) -> View) -> Held {
        let widest = |of: fn(&Held) -> f32| parts.iter().map(of).fold(0.0, f32::max);
        let (width, needs) = (widest(|part| part.width), widest(|part| part.needs));
        let column = view()
            .gap(px(look::GAP_4))
            .children(parts.into_iter().flat_map(|part| part.drawn));
        Held {
            needs,
            ..Held::new(all(column), width)
        }
    }

    /// Several on one line, [`look::GAP_4`] apart.
    pub fn line(parts: Vec<Held>) -> Held {
        Held::apart(look::GAP_4, parts)
    }

    /// Several on one line, `gap` apart.
    pub fn apart(gap: f32, parts: Vec<Held>) -> Held {
        let gaps = gap * parts.len().saturating_sub(1) as f32;
        let width = parts.iter().map(|part| part.width.ceil()).sum::<f32>() + gaps;
        let needs = parts.iter().map(|part| part.needs.ceil()).sum::<f32>() + gaps;
        let line = view()
            .flex_row()
            .items_center()
            .gap(px(gap))
            .children(parts.into_iter().flat_map(|part| part.drawn));
        Held {
            needs,
            ..Held::new(line, width)
        }
    }
}

/// The "Guess" tag of a bench Guide's page.
pub fn guess(tag: View) -> Held {
    self::tag("Guess", tag)
}

/// A tag (`tag`) with `words`.
pub fn tag(words: &str, tag: View) -> Held {
    let face = columns::Face::sized(look::caption()).weight(600);
    Held::new(tag, face.width(words).ceil() + 2.0 * look::GAP_4)
}

/// Your samples' columns in RT-qPCR and Western blot; `counted` heads what
/// each sample was measured in.
pub fn samples_columns(counted: &str, least: f32) -> Vec<Column> {
    vec![
        col("Keep", 60.0),
        col("Sample", 180.0),
        col(counted, least),
        col("Group", 180.0),
        col("Experiment", 170.0).grows(),
    ]
}

/// Pills beside each other ([`look::tab`]), each with its words.
pub fn pills<'a>(pills: impl IntoIterator<Item = (&'a str, View)>) -> Held {
    Held::apart(
        look::GAP_2,
        (pills.into_iter())
            .map(|(words, pill)| Held::new(pill, look::tab_width(words)))
            .collect(),
    )
}

/// How wide a file's name shows whole at the usual text size; longer ones
/// end in "…" where the page has no room.
const FILE: f32 = 280.0;

/// A file, by its name.
pub fn file(name: impl Into<String>) -> Held {
    file_in(name, gp().text)
}

/// [`file`] in a colour.
pub fn file_in(name: impl Into<String>, colour: AdaptiveColor) -> Held {
    listed(name, colour).at_least(columns::letters(FILE))
}

/// A column: its heading, and the least it is wide.
pub struct Column {
    heading: Held,
    least: f32,
    number: bool,
    grows: bool,
}

pub fn col(heading: &str, least: f32) -> Column {
    headed(strong(heading), least)
}

/// A column whose heading is more than words.
pub fn headed(heading: Held, least: f32) -> Column {
    Column {
        heading,
        least,
        number: false,
        grows: false,
    }
}

impl Column {
    /// Numbers, on the right.
    pub fn number(self) -> Column {
        Column {
            number: true,
            ..self
        }
    }

    /// Takes the room that the page has more.
    pub fn grows(self) -> Column {
        Column {
            grows: true,
            ..self
        }
    }

    fn gap(&self) -> f32 {
        if self.number {
            look::GAP_8
        } else {
            look::GAP_6
        }
    }
}

enum Row {
    Cells(View, Vec<Held>),
    /// The first column's, then one across the others.
    Across(View, Held, Held),
    Whole(View),
}

/// The table while its rows are gathered.
pub struct Fitted {
    columns: Vec<Column>,
    rows: Vec<Row>,
}

impl Fitted {
    pub fn new(columns: Vec<Column>) -> Fitted {
        Fitted {
            columns,
            rows: Vec::new(),
        }
    }

    /// A row's cells, one for each column, in `row` (`table_row`).
    pub fn row(&mut self, row: View, cells: Vec<Held>) {
        debug_assert_eq!(cells.len(), self.columns.len());
        self.rows.push(Row::Cells(row, cells));
    }

    /// A row with one thing across all its columns but the first.
    pub fn across(&mut self, row: View, first: Held, rest: Held) {
        self.rows.push(Row::Across(row, first, rest));
    }

    /// A row that is one thing across the table.
    pub fn whole(&mut self, row: View) {
        self.rows.push(Row::Whole(row));
    }

    /// In `boxed` (`table_box`), scrolling sideways where the page is
    /// narrower than what must be whole. One with a column that grows is as
    /// wide as the page has room for, up to `at_most` or its longest text.
    pub fn draw(self, boxed: View, at_most: f32) -> View {
        let n = self.columns.len();
        // What each column needs, and what would show its longest text too.
        let (mut needs, mut whole) = (vec![0.0_f32; n], vec![0.0_f32; n]);
        let mut hold = |i: usize, held: &Held, gap: f32| {
            whole[i] = whole[i].max(held.width.ceil() + gap);
            needs[i] = needs[i].max(held.needs.ceil() + gap);
        };
        for (i, column) in self.columns.iter().enumerate() {
            hold(i, &column.heading, column.gap());
        }
        for row in &self.rows {
            match row {
                Row::Cells(_, cells) => {
                    for (i, held) in cells.iter().enumerate() {
                        hold(i, held, self.columns[i].gap());
                    }
                }
                Row::Across(_, first, _) => hold(0, first, look::GAP_6),
                Row::Whole(_) => {}
            }
        }
        for (i, column) in self.columns.iter().enumerate() {
            needs[i] = needs[i].max(column.least);
        }
        // What goes across widens the last column where the others are
        // narrower together.
        for row in &self.rows {
            if let Row::Across(_, _, rest) = row {
                let others = needs[1..].iter().sum::<f32>();
                needs[n - 1] += (rest.needs.ceil() + look::GAP_6 - others).max(0.0);
            }
        }
        for (whole, needs) in whole.iter_mut().zip(&needs) {
            *whole = whole.max(*needs);
        }
        let grows = self.columns.iter().any(|c| c.grows);
        let kinds: Vec<(bool, bool)> = (self.columns.iter()).map(|c| (c.number, c.grows)).collect();
        let cell = |i: usize, held: Held| {
            let (number, grows) = kinds[i];
            let content = view().min_w(px(0.0)).children(held.drawn);
            let cell = if grows {
                long_cell(needs[i], content)
            } else {
                super::reads::view::cell(needs[i]).child(content)
            };
            if number {
                cell.pr(px(look::GAP_8)).items_end()
            } else {
                cell
            }
        };
        let mut header = table_row(true, false);
        for (i, column) in self.columns.into_iter().enumerate() {
            header = header.child(cell(i, column.heading));
        }
        let mut table = boxed.child(header);
        for row in self.rows {
            table = table.child(match row {
                Row::Cells(row, cells) => (cells.into_iter().enumerate())
                    .fold(row, |row, (i, held)| row.child(cell(i, held))),
                Row::Across(row, first, rest) => {
                    let across = needs[1..].iter().sum();
                    let content = view().min_w(px(0.0)).children(rest.drawn);
                    row.child(cell(0, first)).child(if grows {
                        long_cell(across, content)
                    } else {
                        super::reads::view::cell(across).child(content)
                    })
                }
                Row::Whole(row) => row,
            });
        }
        if grows {
            let widest = columns::with_insets(whole.iter().sum()).max(at_most);
            table = table.w_full().max_w(px(widest));
        }
        scrolling_table(table, needs.iter().sum())
    }
}
