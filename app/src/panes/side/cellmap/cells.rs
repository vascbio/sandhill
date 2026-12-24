//! The cell map's data on the Mac (`docs/design/done/cell-map-plan.md`, 5.2 to
//! 5.4): the positions read once, the values of the colouring, the order the
//! dots are drawn in, the grid that finds the cell under the pointer, and
//! where the map looks. Nothing here asks the session or draws.

use std::collections::BTreeSet;

use sandhill_daemon::cellmap::figure;
use sandhill_daemon::cellmap::pick::CellSet;
use sandhill_proto::CellMapColumnKind;

/// The keys a number colouring takes: its scale cut into this many steps,
/// then one more for a missing value.
pub const STEPS: u32 = 256;

/// Every cell's position in one embedding and two of its components.
pub struct Points {
    /// One pair a cell, in the object's cell order; two NaNs for a cell
    /// without a position.
    pub xy: Vec<[f32; 2]>,
    /// The cells without a position (not drawn, counted in the footer).
    pub missing: u64,
    /// The smallest and largest x and y of the cells drawn: `[x0, y0, x1, y1]`.
    pub bounds: [f32; 4],
    /// The cells drawn, in a fixed mixed order that a saved figure's code
    /// writes too, so that no category covers another.
    pub shuffled: Vec<u32>,
    /// Finds the cell under the pointer.
    pub grid: Grid,
    /// A fingerprint of every position, kept with a map's saved view:
    /// see [`fingerprint`].
    pub fingerprint: u64,
}

/// A fingerprint of every position in order, the cells without one
/// included: equal for the same positions, and different, all but
/// certainly, once any cell moves or the cells change. It is saved with a
/// map's view, so it stays the same from one run of Sandhill to the next.
pub fn fingerprint(xy: &[[f32; 2]]) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = 0x5A4D_4849_4C4C ^ xy.len() as u64;
    for &[x, y] in xy {
        let word = u64::from(x.to_bits()) | (u64::from(y.to_bits()) << 32);
        h = (h ^ word).wrapping_mul(K).rotate_left(31);
    }
    h
}

/// Positions are told apart by which read they came from, not compared
/// cell by cell (a map's signal holds them).
impl PartialEq for Points {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// Whether a cell has a position.
fn placed([x, y]: [f32; 2]) -> bool {
    x.is_finite() && y.is_finite()
}

impl Points {
    /// The positions of `xy` (NaN pairs for the cells without one).
    pub fn new(xy: Vec<[f32; 2]>) -> Self {
        let mut bounds = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        let mut drawn = 0;
        for &p in &xy {
            if placed(p) {
                bounds = [
                    bounds[0].min(p[0]),
                    bounds[1].min(p[1]),
                    bounds[2].max(p[0]),
                    bounds[3].max(p[1]),
                ];
                drawn += 1;
            }
        }
        if drawn == 0 {
            bounds = [0.0, 0.0, 1.0, 1.0];
        }
        let missing = (xy.len() - drawn) as u64;
        // The same order for the same cells, so a map read again looks the same.
        let mut shuffled = figure::mixed(xy.len());
        shuffled.retain(|&i| placed(xy[i as usize]));
        let grid = Grid::new(&xy, bounds);
        let fingerprint = fingerprint(&xy);
        Points {
            xy,
            missing,
            bounds,
            shuffled,
            grid,
            fingerprint,
        }
    }

    /// The positions sent by `cellmap_points`: little-endian f32 pairs, 8
    /// bytes a cell, for `cells` cells.
    pub fn decode(bytes: &[u8], cells: u64) -> Result<Self, String> {
        let want = cells.checked_mul(8).ok_or("too many cells")?;
        if bytes.len() as u64 != want {
            return Err(format!(
                "the positions came as {} bytes, not {want} for {cells} cells",
                bytes.len()
            ));
        }
        let xy = bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| {
                let x = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                let y = f32::from_le_bytes([c[4], c[5], c[6], c[7]]);
                if x.is_finite() && y.is_finite() {
                    [x, y]
                } else {
                    [f32::NAN, f32::NAN]
                }
            })
            .collect();
        Ok(Points::new(xy))
    }

    /// How many cells there are, drawn or not.
    pub fn len(&self) -> usize {
        self.xy.len()
    }

    /// How many are drawn.
    pub fn drawn(&self) -> usize {
        self.shuffled.len()
    }
}

/// A colouring's values, one a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    Category(Category),
    Number(Numbers),
}

/// A category column: each cell's code into `labels` (-1 when missing).
#[derive(Clone, Debug, PartialEq)]
pub struct Category {
    pub codes: Vec<i32>,
    pub labels: Vec<String>,
    /// The cells of each label.
    pub counts: Vec<u64>,
    pub missing: u64,
}

/// A number column or a gene, with the ends of its scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbers {
    pub values: Vec<f64>,
    pub low: f64,
    pub high: f64,
    pub ends: Ends,
    pub missing: u64,
    /// The cells with more than zero.
    pub above: u64,
    /// Some cells have less than `low`, and some more than `high`.
    pub beyond: [bool; 2],
}

/// What a number scale's ends are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// The 1st and 99th percentiles, so that one extreme cell doesn't wash
    /// out the rest.
    Percentiles,
    /// The lowest and the highest value, where those percentiles are one
    /// number: a gene that fewer than one cell in a hundred has.
    Extremes,
    /// Every cell has the same number.
    Same,
}

impl Values {
    /// About how much memory they take.
    pub fn bytes(&self) -> usize {
        match self {
            Values::Number(n) => n.values.len() * 8,
            Values::Category(c) => c.codes.len() * 4 + c.labels.len() * 64,
        }
    }

    /// The values sent by `cellmap_values` for `cells` cells: f64 numbers,
    /// or i32 codes followed by a JSON list of labels.
    pub fn decode(bytes: &[u8], cells: u64, kind: CellMapColumnKind) -> Result<Self, String> {
        let n = usize::try_from(cells).map_err(|_| "too many cells")?;
        match kind {
            CellMapColumnKind::Number => {
                if bytes.len() != n * 8 {
                    return Err(format!(
                        "the numbers came as {} bytes, not {} for {n} cells",
                        bytes.len(),
                        n * 8
                    ));
                }
                let values = bytes
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|c| f64::from_le_bytes(*c))
                    .map(|v| if v.is_finite() { v } else { f64::NAN })
                    .collect();
                Ok(Values::Number(Numbers::new(values)))
            }
            CellMapColumnKind::Category => {
                if bytes.len() < n * 4 {
                    return Err(format!(
                        "the categories came as {} bytes, under {} for {n} cells",
                        bytes.len(),
                        n * 4
                    ));
                }
                let (codes, labels) = bytes.split_at(n * 4);
                let labels: Vec<String> = serde_json::from_slice(labels)
                    .map_err(|e| format!("the category labels didn't read: {e}"))?;
                let codes = codes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| i32::from_le_bytes(*c))
                    .map(|c| {
                        if c >= 0 && (c as usize) < labels.len() {
                            c
                        } else {
                            -1
                        }
                    })
                    .collect();
                Ok(Values::Category(Category::new(codes, labels)))
            }
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Values::Category(c) => c.codes.len(),
            Values::Number(n) => n.values.len(),
        }
    }

    #[cfg(test)]
    pub fn missing(&self) -> u64 {
        match self {
            Values::Category(c) => c.missing,
            Values::Number(n) => n.missing,
        }
    }

    /// Cell `i`'s value as the tooltip says it.
    pub fn said(&self, i: usize) -> Option<String> {
        match self {
            Values::Category(c) => {
                let code = *c.codes.get(i)?;
                (code >= 0).then(|| c.labels[code as usize].clone())
            }
            Values::Number(n) => {
                let v = *n.values.get(i)?;
                (!v.is_nan()).then(|| number_said(v))
            }
        }
    }

    /// The key cell `i` takes in the palette: its category's code (the
    /// labels' count when missing), or its step on the number scale
    /// ([`STEPS`] when missing).
    pub fn key(&self, i: usize) -> u32 {
        match self {
            Values::Category(c) => match c.codes.get(i) {
                Some(&code) if code >= 0 => code as u32,
                _ => c.labels.len() as u32,
            },
            Values::Number(n) => n.step(n.values.get(i).copied().unwrap_or(f64::NAN)),
        }
    }
}

impl Category {
    pub fn new(codes: Vec<i32>, labels: Vec<String>) -> Self {
        let mut counts = vec![0_u64; labels.len()];
        let mut missing = 0;
        for &code in &codes {
            match counts.get_mut(code.max(0) as usize) {
                Some(n) if code >= 0 => *n += 1,
                _ => missing += 1,
            }
        }
        Category {
            codes,
            labels,
            counts,
            missing,
        }
    }
}

impl Numbers {
    pub fn new(values: Vec<f64>) -> Self {
        let mut finite: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
        let missing = (values.len() - finite.len()) as u64;
        let above = finite.iter().filter(|v| **v > 0.0).count() as u64;
        let mut ends = Ends::Percentiles;
        let (mut low, mut high) = (0.0, 0.0);
        if !finite.is_empty() {
            let at = |q: f64, sorted: &mut Vec<f64>| {
                let i = ((sorted.len() - 1) as f64 * q).round() as usize;
                *sorted.select_nth_unstable_by(i, f64::total_cmp).1
            };
            (low, high) = (at(0.01, &mut finite), at(0.99, &mut finite));
            if low >= high {
                ends = Ends::Extremes;
                low = finite.iter().copied().fold(f64::INFINITY, f64::min);
                high = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            }
        }
        if low >= high {
            ends = Ends::Same;
        }
        let beyond = [
            finite.iter().any(|v| *v < low),
            finite.iter().any(|v| *v > high),
        ];
        Numbers {
            values,
            low,
            high,
            ends,
            missing,
            above,
            beyond,
        }
    }

    /// Where `v` sits on the scale, from 0 at its low end to 1 at its high
    /// end; `None` when missing. A number that every cell shares sits at the
    /// high end, unless there is none of it: zero is always the low end.
    pub fn share(&self, v: f64) -> Option<f64> {
        if v.is_nan() {
            return None;
        }
        let span = self.high - self.low;
        Some(if span > 0.0 {
            ((v - self.low) / span).clamp(0.0, 1.0)
        } else if v > 0.0 {
            1.0
        } else {
            0.0
        })
    }

    fn step(&self, v: f64) -> u32 {
        match self.share(v) {
            Some(t) => (t * f64::from(STEPS - 1)).round() as u32,
            None => STEPS,
        }
    }
}

/// A number as the tooltip and the colour bar say it: four significant
/// digits, thousands grouped when large.
pub fn number_said(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let size = v.abs();
    if (1e-3..1e6).contains(&size) {
        let decimals = (3 - size.log10().floor() as i32).clamp(0, 6) as usize;
        let text = format!("{v:.decimals$}");
        let text = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            text
        };
        if size >= 10_000.0 {
            let whole = v.round() as i64;
            let sign = if whole < 0 { "-" } else { "" };
            return format!(
                "{sign}{}",
                crate::images::mix::grouped(whole.unsigned_abs())
            );
        }
        text
    } else {
        format!("{v:.3e}")
    }
}

/// The order the dots are drawn in, as cell numbers: for a number the cells
/// with more last, so a few high cells aren't buried (missing ones first);
/// otherwise the mixed order.
pub fn draw_order(points: &Points, values: Option<&Values>) -> Vec<u32> {
    match values {
        Some(Values::Number(n)) if n.values.len() == points.len() => {
            let mut order = points.shuffled.clone();
            order.sort_by(|&a, &b| {
                let (a, b) = (n.values[a as usize], n.values[b as usize]);
                match (a.is_nan(), b.is_nan()) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    // R and numpy sort -0 as 0 too.
                    (false, false) => a.partial_cmp(&b).expect("two numbers"),
                }
            });
            order
        }
        _ => points.shuffled.clone(),
    }
}

/// A key with this bit is drawn dimmed: a cell that isn't among those
/// picked.
pub const DIMMED: u32 = 1 << 31;

/// Positions and palette keys as the graphics card takes them, in drawing
/// order.
pub type Given = (Vec<[f32; 2]>, Vec<u32>);

/// The cells drawn, in drawing order, each with its palette key.
pub struct Dots {
    order: Vec<u32>,
    keys: Vec<u32>,
}

impl Dots {
    pub fn new(points: &Points, values: Option<&Values>) -> Self {
        let values = values.filter(|v| v.len() == points.len());
        let order = draw_order(points, values);
        let key = |&i: &u32| values.map_or(0, |v| v.key(i as usize));
        let keys = order.iter().map(key).collect();
        Dots { order, keys }
    }

    /// The dots to draw: their positions and keys. With cells `picked`, the
    /// others are dimmed and come first, so that they cover none of these.
    pub fn given(&self, points: &Points, picked: Option<&CellSet>) -> Given {
        let place = |i: u32| points.xy[i as usize];
        let Some(picked) = picked else {
            let xy = self.order.iter().map(|&i| place(i)).collect();
            return (xy, self.keys.clone());
        };
        let mut xy = Vec::with_capacity(self.order.len());
        let mut keys = Vec::with_capacity(self.order.len());
        for (on, dim) in [(false, DIMMED), (true, 0)] {
            for (&i, &key) in self.order.iter().zip(&self.keys) {
                if picked.has(i as usize) == on {
                    xy.push(place(i));
                    keys.push(key | dim);
                }
            }
        }
        (xy, keys)
    }
}

/// Whether a cell is on the map: not one of a category's `hidden` values,
/// whose dots aren't drawn.
pub fn on_map<'a>(
    values: Option<&'a Values>,
    hidden: &BTreeSet<String>,
) -> impl Fn(u32) -> bool + use<'a> {
    let codes = match values {
        Some(Values::Category(c)) if !hidden.is_empty() => {
            let shown = c.labels.iter().map(|l| !hidden.contains(l));
            Some((&c.codes, shown.collect::<Vec<_>>()))
        }
        _ => None,
    };
    move |cell| {
        codes.as_ref().is_none_or(|(codes, shown)| {
            let code = codes.get(cell as usize).copied().unwrap_or(-1);
            code < 0 || shown[code as usize]
        })
    }
}

/// Where a label's cells are: the one in their middle, and how far from it
/// four in five of them reach, to the sides and up and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Middle {
    pub at: [f32; 2],
    pub reach: [f32; 2],
}

/// The middle of each label's cells, where its name is written: the cell
/// of the label nearest their median, so that the name of a cluster bent
/// like a horseshoe is on the cluster and not in its hollow. `None` for a
/// label without a cell that has a position.
pub fn middles(points: &Points, category: &Category) -> Vec<Option<Middle>> {
    if category.codes.len() != points.len() {
        return vec![None; category.labels.len()];
    }
    let mut cells: Vec<Vec<[f32; 2]>> = category
        .counts
        .iter()
        .map(|n| Vec::with_capacity(*n as usize))
        .collect();
    for (&code, &at) in category.codes.iter().zip(&points.xy) {
        if code >= 0 && placed(at) {
            cells[code as usize].push(at);
        }
    }
    cells
        .into_iter()
        .map(|mut cells| {
            let half = cells.len().checked_sub(1)? / 2;
            let mut median = |k: usize| {
                cells
                    .select_nth_unstable_by(half, |a, b| a[k].total_cmp(&b[k]))
                    .1[k]
            };
            let (x, y) = (f64::from(median(0)), f64::from(median(1)));
            let away = |c: &[f32; 2]| (f64::from(c[0]) - x).powi(2) + (f64::from(c[1]) - y).powi(2);
            let at = cells.iter().copied().min_by(|a, b| {
                away(a)
                    .total_cmp(&away(b))
                    // The same cell whatever order they came in.
                    .then(a[0].total_cmp(&b[0]))
                    .then(a[1].total_cmp(&b[1]))
            })?;
            let most = (cells.len() - 1) * 4 / 5;
            let reach = [0, 1].map(|k| {
                let mut far: Vec<f32> = cells.iter().map(|c| (c[k] - at[k]).abs()).collect();
                *far.select_nth_unstable_by(most, f32::total_cmp).1
            });
            Some(Middle { at, reach })
        })
        .collect()
}

/// A name to write on the map: its label, where its middle is in the view
/// (points), its size, how many cells it is for, and how far above its
/// middle it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Name {
    pub label: usize,
    pub at: (f64, f64),
    pub size: (f64, f64),
    pub cells: u64,
    pub above: f64,
}

/// How far above the middle of its cells a name of `size` goes when they
/// reach `reach` points from there: on the middle, unless it would hide most
/// of them (a few platelets), when it stands above them.
pub fn name_above(size: (f64, f64), reach: (f64, f64), dot: f64) -> f64 {
    if 2.0 * reach.0 < size.0 && 2.0 * reach.1 < 1.5 * size.1 {
        reach.1 + dot / 2.0 + size.1 / 2.0 + 2.0
    } else {
        0.0
    }
}

/// Where names go so that none covers another: the label and its top left
/// corner. The names of more cells go first, at their middle; one
/// in the way moves up or down by up to two lines, and is left out when
/// there is no room for it (the legend has every name, and zooming in makes
/// room). A name whose middle is out of the view isn't written.
pub fn write_names(mut names: Vec<Name>, view: (f64, f64)) -> Vec<(usize, (f64, f64))> {
    names.retain(|n| {
        (0.0..=view.0).contains(&n.at.0) && (0.0..=view.1).contains(&n.at.1) && n.cells > 0
    });
    names.sort_by_key(|n| (std::cmp::Reverse(n.cells), n.label));
    let mut taken: Vec<((f64, f64), (f64, f64))> = Vec::new();
    let mut written = Vec::new();
    for n in names {
        let (w, h) = n.size;
        let x = (n.at.0 - w / 2.0).clamp(0.0, (view.0 - w).max(0.0));
        let free = [0.0, -1.0, 1.0, -2.0, 2.0].into_iter().find_map(|lines| {
            let y = n.at.1 - n.above - h / 2.0 + lines * h;
            let inside = y >= 0.0 && y + h <= view.1;
            let clear = taken.iter().all(|((tx, ty), (tw, th))| {
                x + w <= *tx || tx + tw <= x || y + h <= *ty || ty + th <= y
            });
            (inside && clear).then_some((x, y))
        });
        if let Some(at) = free {
            taken.push((at, n.size));
            written.push((n.label, at));
        }
    }
    written
}

/// Buckets over the map's area, each listing the cells in it: the cell
/// under the pointer is looked for in the few buckets near it, on the Mac's
/// processor, not the graphics card.
pub struct Grid {
    origin: [f64; 2],
    /// A bucket's side in the embedding's units.
    side: f64,
    columns: usize,
    rows: usize,
    /// Where each bucket's cells start in `cells` (one more than buckets).
    start: Vec<u32>,
    cells: Vec<u32>,
}

impl Grid {
    /// About four cells a bucket.
    fn new(xy: &[[f32; 2]], bounds: [f32; 4]) -> Self {
        let [x0, y0, x1, y1] = bounds.map(f64::from);
        let placed_count = xy.iter().filter(|p| placed(**p)).count().max(1);
        let (w, h) = ((x1 - x0).max(1e-9), (y1 - y0).max(1e-9));
        let buckets = (placed_count as f64 / 4.0).clamp(1.0, 4_000_000.0);
        let side = ((w * h) / buckets).sqrt().max(1e-9);
        let columns = ((w / side).ceil() as usize).clamp(1, 4096);
        let rows = ((h / side).ceil() as usize).clamp(1, 4096);
        let side = (w / columns as f64).max(h / rows as f64).max(1e-9);
        let mut grid = Grid {
            origin: [x0, y0],
            side,
            columns,
            rows,
            start: vec![0; columns * rows + 1],
            cells: Vec::new(),
        };
        let bucket_of: Vec<Option<usize>> = xy
            .iter()
            .map(|&p| placed(p).then(|| grid.bucket(f64::from(p[0]), f64::from(p[1]))))
            .collect();
        for b in bucket_of.iter().flatten() {
            grid.start[b + 1] += 1;
        }
        for i in 1..grid.start.len() {
            grid.start[i] += grid.start[i - 1];
        }
        let mut next = grid.start.clone();
        grid.cells = vec![0; placed_count.min(xy.len())];
        for (cell, b) in bucket_of.iter().enumerate() {
            if let Some(b) = b {
                grid.cells[next[*b] as usize] = cell as u32;
                next[*b] += 1;
            }
        }
        grid
    }

    fn column_row(&self, x: f64, y: f64) -> (usize, usize) {
        let c = ((x - self.origin[0]) / self.side).floor();
        let r = ((y - self.origin[1]) / self.side).floor();
        (
            c.clamp(0.0, (self.columns - 1) as f64) as usize,
            r.clamp(0.0, (self.rows - 1) as f64) as usize,
        )
    }

    fn bucket(&self, x: f64, y: f64) -> usize {
        let (c, r) = self.column_row(x, y);
        r * self.columns + c
    }

    /// The cell nearest `at` (embedding units) within `radius`, among those
    /// `shown` lets through.
    pub fn nearest(
        &self,
        xy: &[[f32; 2]],
        at: (f64, f64),
        radius: f64,
        shown: impl Fn(u32) -> bool,
    ) -> Option<u32> {
        if radius.is_nan() || radius <= 0.0 || xy.is_empty() {
            return None;
        }
        let (c0, r0) = self.column_row(at.0 - radius, at.1 - radius);
        let (c1, r1) = self.column_row(at.0 + radius, at.1 + radius);
        // Far outside the map: nothing within reach.
        let outside = at.0 + radius < self.origin[0]
            || at.1 + radius < self.origin[1]
            || at.0 - radius > self.origin[0] + self.side * self.columns as f64
            || at.1 - radius > self.origin[1] + self.side * self.rows as f64;
        if outside {
            return None;
        }
        let mut best: Option<(f64, u32)> = None;
        for r in r0..=r1 {
            for c in c0..=c1 {
                let b = r * self.columns + c;
                for &cell in &self.cells[self.start[b] as usize..self.start[b + 1] as usize] {
                    let [x, y] = xy[cell as usize];
                    let d = (f64::from(x) - at.0).powi(2) + (f64::from(y) - at.1).powi(2);
                    if d <= radius * radius
                        && best.is_none_or(|(bd, bc)| d < bd || (d == bd && cell > bc))
                        && shown(cell)
                    {
                        best = Some((d, cell));
                    }
                }
            }
        }
        best.map(|(_, cell)| cell)
    }
}

/// Where a map looks: the embedding's point at the middle of the view and
/// how many points of the screen one unit of the embedding takes. Its y
/// goes up, as a plot's does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapView {
    pub cx: f64,
    pub cy: f64,
    pub scale: f64,
}

/// The most and least a map zooms, against the view that fits every cell.
pub const ZOOM_IN: f64 = 2_000.0;
pub const ZOOM_OUT: f64 = 0.5;

impl MapView {
    /// Every cell of `bounds` in a view of `size` points, with a margin.
    pub fn fit(bounds: [f32; 4], size: (f64, f64)) -> Self {
        let [x0, y0, x1, y1] = bounds.map(f64::from);
        let span = ((x1 - x0).max(1e-6), (y1 - y0).max(1e-6));
        let (w, h) = (size.0.max(1.0), size.1.max(1.0));
        MapView {
            cx: (x0 + x1) / 2.0,
            cy: (y0 + y1) / 2.0,
            scale: (0.92 * (w / span.0).min(h / span.1)).max(1e-9),
        }
    }

    /// The point of the view, in points from its top left, that shows the
    /// embedding's `(x, y)`.
    pub fn to_screen(self, (x, y): (f64, f64), size: (f64, f64)) -> (f64, f64) {
        (
            size.0 / 2.0 + (x - self.cx) * self.scale,
            size.1 / 2.0 - (y - self.cy) * self.scale,
        )
    }

    /// The embedding's point under `(sx, sy)` of the view.
    pub fn to_map(self, (sx, sy): (f64, f64), size: (f64, f64)) -> (f64, f64) {
        (
            self.cx + (sx - size.0 / 2.0) / self.scale,
            self.cy - (sy - size.1 / 2.0) / self.scale,
        )
    }

    /// Zoomed by `factor` about `at` (points from the view's top left): the
    /// cell under it stays put. `fit` is the scale that shows every cell.
    pub fn zoom_about(self, factor: f64, at: (f64, f64), size: (f64, f64), fit: f64) -> Self {
        let scale = (self.scale * factor).clamp(fit * ZOOM_OUT, fit * ZOOM_IN);
        let (x, y) = self.to_map(at, size);
        MapView {
            cx: x - (at.0 - size.0 / 2.0) / scale,
            cy: y + (at.1 - size.1 / 2.0) / scale,
            scale,
        }
    }

    /// Moved so the map follows the fingers by `dx`, `dy` points.
    pub fn pan(self, dx: f64, dy: f64) -> Self {
        MapView {
            cx: self.cx - dx / self.scale,
            cy: self.cy + dy / self.scale,
            ..self
        }
    }

    /// The view `t` of the way from `self` to `to` (0 to 1), the zoom
    /// moving evenly on a log scale, as Fit moves.
    pub fn toward(self, to: MapView, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        // The ends exactly, so a finished move stops where it was sent.
        if t >= 1.0 {
            return to;
        }
        if t <= 0.0 {
            return self;
        }
        MapView {
            cx: self.cx + (to.cx - self.cx) * t,
            cy: self.cy + (to.cy - self.cy) * t,
            scale: (self.scale.ln() + (to.scale.ln() - self.scale.ln()) * t).exp(),
        }
    }
}

/// The dots' size in points and their opacity, for `n` cells drawn at
/// `zoom` times the scale that fits them all: clear dots for a few thousand
/// cells, a fine texture for millions, growing as the map zooms in.
pub fn dots(n: usize, zoom: f64) -> (f64, f64) {
    let n = n.max(1) as f64;
    let base = (2.4 * (100_000.0 / n).powf(0.25)).clamp(1.0, 6.0);
    let size = (base * zoom.max(1.0).powf(0.4)).min(12.0);
    let alpha = if n > 200_000.0 { 0.7 } else { 0.9 };
    (size, alpha)
}

/// An embedding's name as people say it: `X_umap` and `umap` are UMAP,
/// `X_tsne` t-SNE, `X_pca` PCA; others keep their name without `X_`.
pub fn embedding_said(name: &str) -> String {
    let bare = name.strip_prefix("X_").unwrap_or(name);
    match bare.to_ascii_lowercase().as_str() {
        "umap" => "UMAP".into(),
        "tsne" | "t-sne" | "t_sne" => "t-SNE".into(),
        "pca" => "PCA".into(),
        "diffmap" => "Diffusion map".into(),
        "draw_graph_fa" | "draw_graph_fr" => "Force-directed".into(),
        _ => bare.to_string(),
    }
}

/// The embedding a map opens on: UMAP when there is one, then t-SNE, then
/// the first other.
pub fn default_embedding<'a>(names: impl IntoIterator<Item = &'a str> + Clone) -> Option<&'a str> {
    let lower = |n: &str| n.strip_prefix("X_").unwrap_or(n).to_ascii_lowercase();
    let find = |test: &dyn Fn(&str) -> bool| names.clone().into_iter().find(|n| test(&lower(n)));
    find(&|n| n == "umap")
        .or_else(|| find(&|n| n.contains("umap")))
        .or_else(|| find(&|n| n == "tsne" || n == "t-sne" || n.contains("tsne")))
        .or_else(|| names.clone().into_iter().next())
}

/// The column a map is coloured by at first: a cluster or cell type column
/// when there is one, else the first category, else none.
pub fn default_colour<'a>(
    columns: impl IntoIterator<Item = (&'a str, CellMapColumnKind)> + Clone,
) -> Option<&'a str> {
    let categories = || {
        columns
            .clone()
            .into_iter()
            .filter(|(_, kind)| *kind == CellMapColumnKind::Category)
            .map(|(name, _)| name)
    };
    const LIKELY: [&str; 9] = [
        "cell_type",
        "celltype",
        "leiden",
        "louvain",
        "seurat_clusters",
        "clusters",
        "cluster",
        "label",
        "ident",
    ];
    LIKELY
        .iter()
        .find_map(|want| categories().find(|n| n.eq_ignore_ascii_case(want)))
        .or_else(|| categories().next())
}

/// A small, fast random number source (SplitMix64).
pub struct SplitMix(pub u64);

impl SplitMix {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 up to 1.
    pub fn next(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }

    #[cfg(test)]
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }

    /// Two numbers from a normal distribution (Box and Muller).
    pub fn normal_pair(&mut self) -> (f64, f64) {
        let u = self.next().max(f64::MIN_POSITIVE);
        let v = self.next();
        let r = (-2.0 * u.ln()).sqrt();
        let (sin, cos) = (2.0 * std::f64::consts::PI * v).sin_cos();
        (r * cos, r * sin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_of(xy: &[[f32; 2]]) -> Vec<u8> {
        xy.iter()
            .flat_map(|[x, y]| x.to_le_bytes().into_iter().chain(y.to_le_bytes()))
            .collect()
    }

    #[test]
    fn positions_read_from_bytes_and_cells_without_one_are_counted() {
        let xy = [[0.0, 0.0], [f32::NAN, f32::NAN], [2.0, -1.0], [1.0, 3.0]];
        let points = Points::decode(&bytes_of(&xy), 4).unwrap();
        assert_eq!(points.len(), 4);
        assert_eq!(points.missing, 1);
        assert_eq!(points.drawn(), 3);
        assert_eq!(points.bounds, [0.0, -1.0, 2.0, 3.0]);
        assert!(
            !points.shuffled.contains(&1),
            "no dot for the cell without a position"
        );
        assert!(
            Points::decode(&bytes_of(&xy), 5).is_err(),
            "a short answer is an error"
        );
    }

    #[test]
    fn categories_and_numbers_read_from_bytes() {
        let mut bytes: Vec<u8> = [0_i32, 2, -1, 1, 0]
            .iter()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        bytes.extend_from_slice(br#"["B cells","NK cells","CD14 monocytes"]"#);
        let Values::Category(c) = Values::decode(&bytes, 5, CellMapColumnKind::Category).unwrap()
        else {
            panic!("a category");
        };
        assert_eq!(c.labels, ["B cells", "NK cells", "CD14 monocytes"]);
        assert_eq!(c.counts, [2, 1, 1]);
        assert_eq!(c.missing, 1);

        let numbers: Vec<u8> = [1.5_f64, f64::NAN, 3.0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let values = Values::decode(&numbers, 3, CellMapColumnKind::Number).unwrap();
        assert_eq!(values.missing(), 1);
        assert_eq!(values.said(0).as_deref(), Some("1.5"));
        assert_eq!(values.said(1), None);
        assert_eq!(values.key(1), STEPS, "a missing number takes the last key");
    }

    /// The scale's ends are the 1st and 99th percentiles: one extreme cell
    /// doesn't wash out the rest.
    #[test]
    fn a_number_scale_runs_between_the_1st_and_99th_percentiles() {
        let mut values: Vec<f64> = (0..1000).map(f64::from).collect();
        values.push(1_000_000.0);
        let n = Numbers::new(values);
        assert!((n.low - 10.0).abs() < 1.5, "low {}", n.low);
        assert!((n.high - 990.0).abs() < 1.5, "high {}", n.high);
        assert_eq!(n.share(1_000_000.0), Some(1.0));
        assert_eq!(n.share(-5.0), Some(0.0));
        assert_eq!(n.ends, Ends::Percentiles);
        let all_same = Numbers::new(vec![2.0; 10]);
        assert_eq!(
            (all_same.share(2.0), all_same.ends),
            (Some(1.0), Ends::Same)
        );
    }

    #[test]
    fn a_name_stands_above_a_group_it_would_hide() {
        // PBMC3k's 14 platelets are a few points wide; its T cells are not.
        let name = (60.0, 18.0);
        assert_eq!(name_above(name, (5.0, 4.0), 6.0), 18.0);
        assert_eq!(name_above(name, (70.0, 60.0), 6.0), 0.0);
        // Long and thin: it reaches out from under its name.
        assert_eq!(name_above(name, (5.0, 40.0), 6.0), 0.0);
    }

    /// PPBP is in 13 of PBMC3k's 2,638 cells, the platelets: both
    /// percentiles are 0, and the other cells must not look like platelets.
    #[test]
    fn a_rare_gene_shows_only_in_the_cells_that_have_it() {
        let mut values = vec![0.0; 2_638];
        for (k, v) in values.iter_mut().step_by(203).enumerate() {
            *v = 1.0 + k as f64;
        }
        let ppbp = Numbers::new(values);
        assert_eq!((ppbp.low, ppbp.high), (0.0, 13.0));
        assert_eq!((ppbp.ends, ppbp.above), (Ends::Extremes, 13));
        let values = Values::Number(ppbp);
        assert_eq!(values.key(1), 0, "a cell without it is the faint grey");
        assert_eq!(values.key(12 * 203), STEPS - 1);
        assert!(values.key(0) > 0 && values.key(0) < values.key(203));
        // A gene in no cell, and one without a value anywhere.
        let none = Numbers::new(vec![0.0; 50]);
        assert_eq!(
            (none.share(0.0), none.ends, none.above),
            (Some(0.0), Ends::Same, 0)
        );
        let nothing = Numbers::new(vec![f64::NAN; 5]);
        assert_eq!((nothing.missing, nothing.share(f64::NAN)), (5, None));
    }

    #[test]
    fn cells_with_more_are_drawn_last() {
        let points = Points::new(vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0]]);
        let values = Values::Number(Numbers::new(vec![5.0, f64::NAN, 1.0, 9.0]));
        assert_eq!(draw_order(&points, Some(&values)), [1, 2, 0, 3]);
        let (xy, keys) = Dots::new(&points, Some(&values)).given(&points, None);
        assert_eq!(xy[3], [3.0, 0.0]);
        assert_eq!(keys[0], STEPS);
        assert_eq!(keys[3], STEPS - 1);
        // Equal numbers stay in the mixed order, and -0 is 0.
        let points = Points::new(vec![[1.0, 1.0]; 6]);
        let zeros = Values::Number(Numbers::new(vec![0.0, -0.0, 0.0, -0.0, 0.0, -0.0]));
        assert_eq!(draw_order(&points, Some(&zeros)), figure::mixed(6));
    }

    #[test]
    fn the_nearest_cell_within_reach_is_found() {
        let mut rng = SplitMix(3);
        let xy: Vec<[f32; 2]> = (0..20_000)
            .map(|_| {
                [
                    rng.between(-10.0, 10.0) as f32,
                    rng.between(-5.0, 5.0) as f32,
                ]
            })
            .collect();
        let points = Points::new(xy.clone());
        for _ in 0..200 {
            let at = (rng.between(-11.0, 11.0), rng.between(-6.0, 6.0));
            let radius = rng.between(0.01, 0.3);
            let brute = xy
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let d = (f64::from(p[0]) - at.0).powi(2) + (f64::from(p[1]) - at.1).powi(2);
                    (d, i as u32)
                })
                .filter(|(d, _)| *d <= radius * radius)
                .min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
            assert_eq!(
                points.grid.nearest(&points.xy, at, radius, |_| true),
                brute.map(|(_, i)| i)
            );
        }
        // Hidden cells are passed over.
        let at = (f64::from(xy[7][0]), f64::from(xy[7][1]));
        assert_eq!(points.grid.nearest(&points.xy, at, 1e-6, |_| true), Some(7));
        assert_ne!(
            points.grid.nearest(&points.xy, at, 0.5, |c| c != 7),
            Some(7)
        );
        assert_eq!(
            points
                .grid
                .nearest(&points.xy, (100.0, 100.0), 1.0, |_| true),
            None
        );
    }

    #[test]
    fn a_view_zooms_about_the_point_under_the_pointer() {
        let size = (400.0, 200.0);
        let fit = MapView::fit([0.0, 0.0, 10.0, 5.0], size);
        let at = (300.0, 50.0);
        let zoomed = fit.zoom_about(3.0, at, size, fit.scale);
        let (a, b) = (fit.to_map(at, size), zoomed.to_map(at, size));
        assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
        assert!((zoomed.scale - 3.0 * fit.scale).abs() < 1e-9);
        // Never past the limits.
        let far = fit.zoom_about(1e9, at, size, fit.scale);
        assert!((far.scale - fit.scale * ZOOM_IN).abs() < 1e-6);
        // A point goes to the screen and back.
        let p = zoomed.to_screen((2.0, 4.0), size);
        let back = zoomed.to_map(p, size);
        assert!((back.0 - 2.0).abs() < 1e-9 && (back.1 - 4.0).abs() < 1e-9);
        // A pan moves the map with the fingers: y down on the screen is
        // y down on the map.
        let panned = fit.pan(10.0, 20.0);
        let moved = panned.to_screen((fit.cx, fit.cy), size);
        assert!((moved.0 - 210.0).abs() < 1e-9 && (moved.1 - 120.0).abs() < 1e-9);
    }

    #[test]
    fn fit_shows_every_cell_and_moves_there_evenly() {
        let size = (300.0, 300.0);
        let bounds = [-4.0, -2.0, 6.0, 8.0];
        let fit = MapView::fit(bounds, size);
        for corner in [(-4.0, -2.0), (6.0, 8.0)] {
            let (sx, sy) = fit.to_screen(corner, size);
            assert!((0.0..=300.0).contains(&sx) && (0.0..=300.0).contains(&sy));
        }
        let away = MapView {
            cx: 100.0,
            cy: 0.0,
            scale: fit.scale * 16.0,
        };
        assert_eq!(away.toward(fit, 1.0), fit);
        assert_eq!(away.toward(fit, 0.0), away);
        let half = away.toward(fit, 0.5);
        assert!(
            (half.scale - fit.scale * 4.0).abs() < 1e-6,
            "the zoom moves on a log scale"
        );
    }

    #[test]
    fn dots_are_clear_for_few_cells_and_fine_for_many() {
        let (few, few_alpha) = dots(2_700, 1.0);
        let (many, many_alpha) = dots(2_000_000, 1.0);
        assert!(few > 4.0 && many < 2.0, "{few} {many}");
        assert!(few_alpha > many_alpha);
        assert!(
            dots(2_000_000, 50.0).0 > many,
            "dots grow as the map zooms in"
        );
    }

    #[test]
    fn embeddings_and_colourings_open_on_the_likely_one() {
        assert_eq!(default_embedding(["X_pca", "X_umap"]), Some("X_umap"));
        assert_eq!(default_embedding(["pca", "tsne"]), Some("tsne"));
        assert_eq!(default_embedding(["PCA", "UMAP"]), Some("UMAP"));
        assert_eq!(default_embedding(["X_harmony"]), Some("X_harmony"));
        assert_eq!(embedding_said("X_umap"), "UMAP");
        assert_eq!(embedding_said("TSNE"), "t-SNE");
        assert_eq!(embedding_said("harmony"), "harmony");
        use CellMapColumnKind::{Category, Number};
        assert_eq!(
            default_colour([
                ("n_genes", Number),
                ("sample", Category),
                ("leiden", Category)
            ]),
            Some("leiden")
        );
        assert_eq!(
            default_colour([("n_genes", Number), ("sample", Category)]),
            Some("sample")
        );
        assert_eq!(default_colour([("n_genes", Number)]), None);
    }

    #[test]
    fn numbers_are_said_briefly() {
        assert_eq!(number_said(0.0), "0");
        assert_eq!(number_said(2.71872), "2.719");
        assert_eq!(number_said(2_638.0), "2638");
        assert_eq!(number_said(24_679.0), "24,679");
        assert_eq!(number_said(0.25), "0.25");
        assert_eq!(number_said(1.0e-7), "1.000e-7");
    }

    mod map_rules {
        //! The cell map's rules (`docs/design/property-tests-plan.md`,
        //! section 3.6) not already tried by the fit's tests in `mod.rs`.
        use super::*;
        use proptest::prelude::*;

        fn view() -> impl Strategy<Value = MapView> {
            (-1e4..1e4f64, -1e4..1e4f64, 1e-3..1e4f64).prop_map(|(cx, cy, scale)| MapView {
                cx,
                cy,
                scale,
            })
        }

        fn size() -> impl Strategy<Value = (f64, f64)> {
            (1.0..4000.0f64, 1.0..4000.0f64)
        }

        /// Positions, some cells without one, often several on one spot.
        fn positions() -> impl Strategy<Value = Vec<[f32; 2]>> {
            prop::collection::vec(
                prop_oneof![
                    6 => (-50.0..50.0f32, -50.0..50.0f32).prop_map(|(x, y)| [x, y]),
                    2 => (-3i8..3, -3i8..3).prop_map(|(x, y)| [f32::from(x), f32::from(y)]),
                    1 => Just([f32::NAN, f32::NAN]),
                ],
                0..60,
            )
        }

        fn close(a: (f64, f64), b: (f64, f64), size: f64) -> bool {
            let tolerance = 1e-9 * (1.0 + a.0.abs().max(a.1.abs()) + size);
            (a.0 - b.0).abs() <= tolerance && (a.1 - b.1).abs() <= tolerance
        }

        proptest! {
            /// Turning a screen point into a map point and back gives the
            /// same point.
            #[test]
            fn screen_and_map_points_turn_into_each_other(
                view in view(),
                size in size(),
                at in (-5000.0..5000.0f64, -5000.0..5000.0f64),
            ) {
                let back = view.to_screen(view.to_map(at, size), size);
                prop_assert!(close(back, at, size.0.max(size.1)), "{at:?} came back as {back:?}");
            }

            /// Zooming keeps the cell under the pointer in place, within the
            /// zoom's limits.
            #[test]
            fn zooming_keeps_the_cell_under_the_pointer(
                view in view(),
                size in size(),
                factor in prop_oneof![0.01..1.0f64, 1.0..100.0f64],
                pointer in (0.0..1.0f64, 0.0..1.0f64),
            ) {
                let at = (pointer.0 * size.0, pointer.1 * size.1);
                let fit = view.scale;
                let zoomed = view.zoom_about(factor, at, size, fit);
                let under = view.to_map(at, size);
                let span = size.0.max(size.1) / view.scale.min(zoomed.scale);
                prop_assert!(close(zoomed.to_map(at, size), under, span));
                prop_assert!(zoomed.scale >= fit * ZOOM_OUT && zoomed.scale <= fit * ZOOM_IN);
            }

            /// The nearest-cell search finds what checking every cell finds:
            /// the closest shown cell within reach, the later one on a tie.
            #[test]
            fn the_nearest_cell_is_the_one_checking_every_cell_finds(
                xy in positions(),
                at in (-60.0..60.0f64, -60.0..60.0f64),
                radius in prop_oneof![0.0..5.0f64, 5.0..200.0f64],
                hidden in any::<u8>(),
            ) {
                let points = Points::new(xy.clone());
                let shown = |cell: u32| (cell % 7) as u8 != hidden % 7;
                let found = points.grid.nearest(&points.xy, at, radius, shown);
                let mut best: Option<(f64, u32)> = None;
                for (cell, &[x, y]) in xy.iter().enumerate() {
                    let cell = cell as u32;
                    if !(x.is_finite() && y.is_finite()) || !shown(cell) {
                        continue;
                    }
                    let d = (f64::from(x) - at.0).powi(2) + (f64::from(y) - at.1).powi(2);
                    if radius > 0.0 && d <= radius * radius && best.is_none_or(|(bd, bc)| d < bd || (d == bd && cell > bc)) {
                        best = Some((d, cell));
                    }
                }
                prop_assert_eq!(found, best.map(|(_, cell)| cell));
            }

            /// A number scale never turns two cells round: more is never
            /// paler. A cell with nothing of a gene is never the colour of
            /// one that has it, however few have it; and the cell with the
            /// most has the full colour.
            #[test]
            fn more_of_a_gene_is_never_paler(
                few in prop::collection::vec(0.0..9.0f64, 0..12),
                zeros in 0usize..3000,
                missing in 0usize..5,
                shift in prop_oneof![3 => Just(0.0), 1 => -5.0..5.0f64],
            ) {
                let mut values: Vec<f64> = few.iter().map(|v| v + shift).collect();
                values.extend(std::iter::repeat_n(shift, zeros));
                values.extend(std::iter::repeat_n(f64::NAN, missing));
                let n = Numbers::new(values.clone());
                let mut placed: Vec<f64> = values.iter().copied().filter(|v| !v.is_nan()).collect();
                placed.sort_by(f64::total_cmp);
                let shares: Vec<f64> = placed.iter().map(|v| n.share(*v).unwrap()).collect();
                prop_assert!(shares.windows(2).all(|w| w[0] <= w[1]), "{shares:?}");
                if let (Some(least), Some(most)) = (placed.first(), placed.last())
                    && least < most
                {
                    prop_assert_eq!(n.share(*least), Some(0.0));
                    prop_assert_eq!(n.share(*most), Some(1.0));
                }
                if placed.iter().all(|v| *v == 0.0) {
                    prop_assert!(shares.iter().all(|s| *s == 0.0));
                }
                prop_assert_eq!(n.missing as usize, missing);
            }

            /// Each label's name is on one of its own cells, the same one in
            /// whatever order the cells come; a label without a cell on the
            /// map has none.
            #[test]
            fn a_name_is_on_a_cell_of_its_own(
                xy in positions(),
                codes in prop::collection::vec(-1i32..5, 60),
                turn in 0usize..60,
            ) {
                let labels: Vec<String> = (0..5).map(|i| format!("cluster {i}")).collect();
                let codes = &codes[..xy.len()];
                let of = |xy: Vec<[f32; 2]>, codes: Vec<i32>| {
                    middles(&Points::new(xy), &Category::new(codes, labels.clone()))
                };
                let found = of(xy.clone(), codes.to_vec());
                for (label, middle) in found.iter().enumerate() {
                    let own: Vec<[f32; 2]> = xy
                        .iter()
                        .zip(codes)
                        .filter(|(p, c)| **c == label as i32 && placed(**p))
                        .map(|(p, _)| *p)
                        .collect();
                    let Some(Middle { at, reach }) = middle else {
                        prop_assert!(own.is_empty());
                        continue;
                    };
                    prop_assert!(own.contains(at));
                    // Its reach takes in most of them each way.
                    for k in 0..2 {
                        let near = own.iter().filter(|c| (c[k] - at[k]).abs() <= reach[k]);
                        prop_assert!(near.count() * 5 >= (own.len() - 1) * 4);
                    }
                }
                let turn = turn % xy.len().max(1);
                let (mut other, mut other_codes) = (xy.clone(), codes.to_vec());
                other.rotate_left(turn);
                other_codes.rotate_left(turn);
                prop_assert_eq!(of(other, other_codes), found);
            }

            /// Names never cover each other or leave the view, and the label
            /// with the most cells in view is always written when it fits.
            #[test]
            fn names_never_cover_each_other(
                names in prop::collection::vec(
                    (
                        (-50.0..650.0f64, -50.0..450.0f64),
                        10.0..120.0f64,
                        0u64..500,
                        prop_oneof![3 => Just(0.0), 1 => 0.0..60.0f64],
                    ),
                    0..40,
                ),
            ) {
                let (view, h) = ((600.0, 400.0), 18.0);
                let names: Vec<Name> = names
                    .into_iter()
                    .enumerate()
                    .map(|(label, (at, w, cells, above))| Name {
                        label,
                        at,
                        size: (w, h),
                        cells,
                        above,
                    })
                    .collect();
                let written = write_names(names.clone(), view);
                let boxes: Vec<_> = written
                    .iter()
                    .map(|(label, (x, y))| (*x, *y, x + names[*label].size.0, y + h))
                    .collect();
                for (i, a) in boxes.iter().enumerate() {
                    prop_assert!(a.0 >= 0.0 && a.1 >= 0.0 && a.2 <= view.0 && a.3 <= view.1);
                    for b in &boxes[i + 1..] {
                        prop_assert!(a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1);
                    }
                }
                let largest = names
                    .iter()
                    .filter(|n| {
                        n.cells > 0
                            && (0.0..=600.0).contains(&n.at.0)
                            && (0.0..=400.0).contains(&n.at.1)
                    })
                    .max_by_key(|n| (n.cells, std::cmp::Reverse(n.label)));
                // Above its cells at the view's very top there may be no
                // room; else the largest is always written.
                if largest.is_none_or(|n| n.above == 0.0) {
                    prop_assert_eq!(largest.map(|n| n.label), written.first().map(|w| w.0));
                }
            }

            /// The drawing order holds every cell with a position once, and
            /// none without; with numbers, the cells with more come last and
            /// missing values first.
            #[test]
            fn the_drawing_order_holds_every_placed_cell_once(
                xy in positions(),
                numbers in prop::option::of(prop::collection::vec(
                    prop_oneof![4 => -10.0..10.0f64, 1 => Just(f64::NAN)],
                    60,
                )),
            ) {
                let points = Points::new(xy.clone());
                let values = numbers.map(|n| Values::Number(Numbers::new(n[..xy.len()].to_vec())));
                let order = draw_order(&points, values.as_ref());
                let mut sorted = order.clone();
                sorted.sort_unstable();
                let placed: Vec<u32> = xy
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p[0].is_finite() && p[1].is_finite())
                    .map(|(i, _)| i as u32)
                    .collect();
                prop_assert_eq!(sorted, placed);
                if let Some(Values::Number(n)) = &values {
                    let shown: Vec<f64> = order.iter().map(|&i| n.values[i as usize]).collect();
                    let missing = shown.iter().take_while(|v| v.is_nan()).count();
                    prop_assert!(shown[missing..].iter().all(|v| !v.is_nan()));
                    prop_assert!(shown[missing..].windows(2).all(|w| w[0] <= w[1]));
                }
                let (drawn_xy, keys) = Dots::new(&points, values.as_ref()).given(&points, None);
                prop_assert_eq!(drawn_xy.len(), order.len());
                prop_assert_eq!(keys.len(), order.len());
            }
        }
    }
}
