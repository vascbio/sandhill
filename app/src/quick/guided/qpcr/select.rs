//! Selecting wells on the plate (Juanjose, 2026-12-14, Q1347;
//! `docs/decisions/devices.md`, RT-qPCR): a drag across the wells takes
//! the rectangle it spans in place of the selection, or adds it with ⌘; a
//! row letter, a column number or the corner above A1 adds that row,
//! column or the whole plate, and gives it back when all of it was
//! selected; a click on a well still puts it in or out. Only wells that
//! hold something (those the export lists) are ever selected, on 96- and
//! 384-well plates alike. These are the plain rules; `pages` draws them
//! and `run` keeps the selection.

/// A well's place on the plate: its row (0 for A) and column (1 for 1).
pub fn place(well: &str) -> Option<(u8, u32)> {
    let (letter, number) = well.split_at_checked(1)?;
    let row = letter.as_bytes().first()?.to_ascii_uppercase();
    if !row.is_ascii_uppercase() {
        return None;
    }
    let column: u32 = number.parse().ok().filter(|c| *c > 0)?;
    Some((row - b'A', column))
}

/// The well at a place: `B7` for row 1, column 7.
pub fn well_name(row: u8, column: u32) -> String {
    format!("{}{column}", (b'A' + row) as char)
}

/// Wells in plate order, along each row (A1 to A12, then B1), by place,
/// so A10 comes after A9; a name that is no place keeps its turn at the end.
pub fn in_plate_order(wells: &mut [String]) {
    wells.sort_by_key(|w| place(w).unwrap_or((u8::MAX, u32::MAX)));
}

/// A row letter, a column number, or the corner above A1 for the plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Row(u8),
    Column(u32),
    Plate,
}

impl Line {
    fn holds(self, (row, column): (u8, u32)) -> bool {
        match self {
            Line::Row(r) => row == r,
            Line::Column(c) => column == c,
            Line::Plate => true,
        }
    }

    /// What its header says to VoiceOver.
    pub fn label(self) -> String {
        match self {
            Line::Row(r) => format!("Select row {}", (b'A' + r) as char),
            Line::Column(c) => format!("Select column {c}"),
            Line::Plate => "Select the whole plate".into(),
        }
    }
}

/// The wells of `filled` (those that hold something) in the rectangle
/// whose corners are `from` and `to`, in plate order.
pub fn spanned(filled: &[String], from: (u8, u32), to: (u8, u32)) -> Vec<String> {
    let rows = from.0.min(to.0)..=from.0.max(to.0);
    let columns = from.1.min(to.1)..=from.1.max(to.1);
    let mut out: Vec<String> = filled
        .iter()
        .filter(|w| place(w).is_some_and(|(r, c)| rows.contains(&r) && columns.contains(&c)))
        .cloned()
        .collect();
    in_plate_order(&mut out);
    out
}

/// A drag from `from` to `to`: the wells it spans that hold something, in
/// place of `before`, or added to it when ⌘ was down (`add`).
pub fn dragged(
    filled: &[String],
    before: &[String],
    from: (u8, u32),
    to: (u8, u32),
    add: bool,
) -> Vec<String> {
    let mut out: Vec<String> = if add { before.to_vec() } else { Vec::new() };
    for w in spanned(filled, from, to) {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    in_plate_order(&mut out);
    out
}

/// The wells of `line` that hold something, in plate order.
pub fn line_wells(filled: &[String], line: Line) -> Vec<String> {
    let mut out: Vec<String> = filled
        .iter()
        .filter(|w| place(w).is_some_and(|p| line.holds(p)))
        .cloned()
        .collect();
    in_plate_order(&mut out);
    out
}

/// A header pressed: the wells of its line that hold something join the
/// selection, or leave it when every one of them was in it already; the
/// rest of the selection stays, as a click on one well leaves the others.
pub fn header_pressed(filled: &[String], before: &[String], line: Line) -> Vec<String> {
    let wells = line_wells(filled, line);
    let mut out: Vec<String> = before.to_vec();
    if wells.is_empty() {
        return out;
    }
    if wells.iter().all(|w| before.contains(w)) {
        out.retain(|w| !wells.contains(w));
    } else {
        for w in wells {
            if !out.contains(&w) {
                out.push(w);
            }
        }
    }
    in_plate_order(&mut out);
    out
}

/// A well pressed: in the selection, or out of it if it was in.
pub fn toggled(before: &[String], well: &str) -> Vec<String> {
    let mut out: Vec<String> = before.to_vec();
    match out.iter().position(|w| w == well) {
        Some(at) => {
            out.remove(at);
        }
        None => out.push(well.to_string()),
    }
    in_plate_order(&mut out);
    out
}

/// The corners of the rectangle `wells` fill, when they are every well in
/// it that holds something (a dragged block, a whole row, column or
/// plate): what the selection's line names instead of each well.
pub fn block(wells: &[String], filled: &[String]) -> Option<(String, String)> {
    let places: Vec<(u8, u32)> = wells.iter().map(|w| place(w)).collect::<Option<_>>()?;
    let top = places.iter().map(|p| p.0).min()?;
    let bottom = places.iter().map(|p| p.0).max()?;
    let left = places.iter().map(|p| p.1).min()?;
    let right = places.iter().map(|p| p.1).max()?;
    let inside = spanned(filled, (top, left), (bottom, right));
    let same = inside.len() == wells.len() && inside.iter().all(|w| wells.contains(w));
    same.then(|| (well_name(top, left), well_name(bottom, right)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate's wells, every one holding something but `empty`.
    fn plate(rows: u8, columns: u32, empty: &[&str]) -> Vec<String> {
        let mut out = Vec::new();
        for r in 0..rows {
            for c in 1..=columns {
                let name = well_name(r, c);
                if !empty.contains(&name.as_str()) {
                    out.push(name);
                }
            }
        }
        out
    }

    fn names(wells: &[&str]) -> Vec<String> {
        wells.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn places_read_both_ways_and_sort_by_number() {
        assert_eq!(place("A1"), Some((0, 1)));
        assert_eq!(place("P24"), Some((15, 24)));
        assert_eq!(place("h12"), Some((7, 12)));
        assert_eq!(place("A0"), None);
        assert_eq!(place("12"), None);
        assert_eq!(place(""), None);
        assert_eq!(well_name(15, 24), "P24");
        let mut wells = names(&["A10", "B1", "A2", "A9"]);
        in_plate_order(&mut wells);
        assert_eq!(wells, names(&["A2", "A9", "A10", "B1"]));
    }

    #[test]
    fn a_drag_takes_the_rectangle_in_place_of_the_selection() {
        let filled = plate(8, 12, &[]);
        let before = names(&["H12"]);
        // Dragged up and to the left, from D5 to B3.
        let got = dragged(&filled, &before, (3, 5), (1, 3), false);
        assert_eq!(
            got,
            names(&["B3", "B4", "B5", "C3", "C4", "C5", "D3", "D4", "D5"])
        );
    }

    #[test]
    fn a_command_drag_adds_the_rectangle_to_the_selection() {
        let filled = plate(8, 12, &[]);
        let before = names(&["H12", "B3"]);
        let got = dragged(&filled, &before, (1, 3), (2, 4), true);
        assert_eq!(got, names(&["B3", "B4", "C3", "C4", "H12"]));
    }

    #[test]
    fn empty_wells_are_never_selected() {
        let filled = plate(8, 12, &["B4", "C3", "A3"]);
        let got = dragged(&filled, &[], (1, 3), (2, 4), false);
        assert_eq!(got, names(&["B3", "C4"]));
        assert_eq!(line_wells(&filled, Line::Column(3)).len(), 6);
        assert!(!header_pressed(&filled, &[], Line::Row(0)).contains(&"A3".to_string()));
        // A column with nothing in it changes nothing.
        let half = plate(8, 6, &[]);
        assert_eq!(
            header_pressed(&half, &names(&["A1"]), Line::Column(9)),
            names(&["A1"])
        );
    }

    #[test]
    fn a_column_or_a_row_joins_the_selection_and_leaves_it_when_all_in() {
        let filled = plate(8, 12, &[]);
        let before = names(&["A1"]);
        let column = header_pressed(&filled, &before, Line::Column(3));
        assert_eq!(column.len(), 9);
        assert!(column.contains(&"A1".to_string()) && column.contains(&"H3".to_string()));
        // Pressed again with all of it selected: it leaves, A1 stays.
        assert_eq!(
            header_pressed(&filled, &column, Line::Column(3)),
            names(&["A1"])
        );
        let row = header_pressed(&filled, &names(&["B2"]), Line::Row(1));
        assert_eq!(row, line_wells(&filled, Line::Row(1)));
        assert_eq!(row.len(), 12);
        assert!(header_pressed(&filled, &row, Line::Row(1)).is_empty());
        // Part of a row selected: the press fills it in.
        let part = names(&["C1", "C2"]);
        assert_eq!(header_pressed(&filled, &part, Line::Row(2)).len(), 12);
    }

    #[test]
    fn the_corner_takes_the_whole_plate_and_gives_it_back() {
        let filled = plate(8, 12, &["H11", "H12"]);
        let all = header_pressed(&filled, &names(&["A1"]), Line::Plate);
        assert_eq!(all.len(), 94);
        assert!(header_pressed(&filled, &all, Line::Plate).is_empty());
    }

    #[test]
    fn a_384_well_plate_works_the_same() {
        let filled = plate(16, 24, &[]);
        assert_eq!(line_wells(&filled, Line::Column(24)).len(), 16);
        assert_eq!(line_wells(&filled, Line::Row(15)).len(), 24);
        assert_eq!(header_pressed(&filled, &[], Line::Plate).len(), 384);
        let got = dragged(&filled, &[], (14, 22), (15, 24), false);
        assert_eq!(got, names(&["O22", "O23", "O24", "P22", "P23", "P24"]));
        assert_eq!(
            block(&got, &filled),
            Some(("O22".to_string(), "P24".to_string()))
        );
    }

    #[test]
    fn a_click_still_puts_one_well_in_or_out() {
        let once = toggled(&names(&["B2"]), "A5");
        assert_eq!(once, names(&["A5", "B2"]));
        assert_eq!(toggled(&once, "A5"), names(&["B2"]));
    }

    #[test]
    fn a_block_is_named_by_its_corners_only_when_it_is_whole() {
        let filled = plate(8, 12, &["C3"]);
        let got = dragged(&filled, &[], (1, 2), (3, 4), false);
        assert_eq!(block(&got, &filled), Some(("B2".into(), "D4".into())));
        // A well missing from it: no block.
        let mut short = got.clone();
        short.retain(|w| w != "B3");
        assert_eq!(block(&short, &filled), None);
        assert_eq!(block(&names(&["A1", "B5"]), &filled), None);
    }
}
