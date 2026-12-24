//! The lasso: a loop drawn by hand around cells, which of them are in it,
//! and what becomes of the cells picked when the map shows other positions
//! (`docs/design/done/cell-map-plan.md`, 5.5). Nothing here asks the session or
//! draws.
//!
//! A loop closes with a straight line back to its start. A cell is in it
//! when the loop goes around the cell's middle (a loop that crosses itself
//! holds all it goes around, as it is shaded), or when the middle is
//! exactly on the line.

use std::sync::Arc;

use sandhill_daemon::cellmap::pick::CellSet;
use sandhill_proto::CellMapPlace;

use super::cells::MapView;

/// Moves shorter than this, in points, add nothing to a loop.
const STEP: f64 = 2.0;

/// What a loop does with its cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// They are the cells picked from now on.
    New,
    Add,
    Take,
}

impl How {
    /// What a drag on the map does with these keys held when it begins:
    /// `None` moves the map. ⌥ alone draws only when there is something to
    /// take from, or the lasso's button is on.
    pub fn of(lasso: bool, picked: bool, shift: bool, option: bool) -> Option<How> {
        match (shift, option) {
            (_, true) if lasso || picked => Some(How::Take),
            (true, _) => Some(How::Add),
            _ => lasso.then_some(How::New),
        }
    }

    /// The cells picked once `new` are in a loop drawn this way, `None`
    /// for none.
    pub fn with(self, before: Option<&CellSet>, new: CellSet) -> Option<CellSet> {
        let after = match (self, before) {
            (How::New, _) | (How::Add, None) => new,
            (How::Add, Some(before)) => before.with(&new),
            (How::Take, Some(before)) => before.without(&new),
            (How::Take, None) => return None,
        };
        (!after.is_empty()).then_some(after)
    }
}

/// A loop being drawn, in the map's own units, so that it holds the same
/// cells whatever size the view has when it is let go.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub how: How,
    pub points: Vec<(f64, f64)>,
    /// Let go of: its cells are being found.
    pub closed: bool,
}

impl Loop {
    /// Begun at `at`, in points from the view's top left.
    pub fn new(how: How, at: (f64, f64), view: MapView, size: (f64, f64)) -> Self {
        let mut new = Loop {
            how,
            points: Vec::new(),
            closed: false,
        };
        new.to(at, view, size);
        new
    }

    /// The pointer moved to `at`, which past the map's edge is the edge.
    pub fn to(&mut self, at: (f64, f64), view: MapView, size: (f64, f64)) {
        let at = (at.0.clamp(0.0, size.0), at.1.clamp(0.0, size.1));
        let moved = self.points.last().is_none_or(|last| {
            let last = view.to_screen(*last, size);
            (last.0 - at.0).hypot(last.1 - at.1) >= STEP
        });
        if moved && !self.closed {
            self.points.push(view.to_map(at, size));
        }
    }
}

/// One side of a loop, its lower end first, so that the same side drawn
/// the other way finds the same cells.
#[derive(Clone, Copy, Debug)]
struct Side {
    low: (f64, f64),
    high: (f64, f64),
    /// 1 drawn upwards, -1 downwards.
    turn: i32,
}

/// A closed loop, its sides sorted into bands from bottom to top: a cell
/// is held against the few sides at its height, not against all.
pub struct Shape {
    sides: Vec<Side>,
    bands: Vec<Vec<u32>>,
    /// `[x0, y0, x1, y1]`
    bounds: [f64; 4],
}

impl Shape {
    pub fn new(points: &[(f64, f64)]) -> Self {
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for (x, y) in points {
            bounds = [
                bounds[0].min(*x),
                bounds[1].min(*y),
                bounds[2].max(*x),
                bounds[3].max(*y),
            ];
        }
        let ends = points.iter().zip(points.iter().cycle().skip(1));
        let sides: Vec<Side> = ends
            .map(|(&a, &b)| {
                let up = (a.1, a.0) <= (b.1, b.0);
                let (low, high) = if up { (a, b) } else { (b, a) };
                let turn = if up { 1 } else { -1 };
                Side { low, high, turn }
            })
            .collect();
        let mut shape = Shape {
            bands: vec![Vec::new(); sides.len().clamp(1, 1024)],
            sides,
            bounds,
        };
        for (i, side) in shape.sides.iter().enumerate() {
            for band in shape.band(side.low.1)..=shape.band(side.high.1) {
                shape.bands[band].push(i as u32);
            }
        }
        shape
    }

    /// The band `y` is in. It never goes down as `y` goes up, so a side is
    /// in the band of every height it reaches.
    fn band(&self, y: f64) -> usize {
        let share = (y - self.bounds[1]) / (self.bounds[3] - self.bounds[1]);
        // No height at all is not a number: the one band.
        ((share * self.bands.len() as f64) as usize).min(self.bands.len() - 1)
    }

    /// Whether the loop goes around `(x, y)`, or through it.
    pub fn has(&self, (x, y): (f64, f64)) -> bool {
        let [x0, y0, x1, y1] = self.bounds;
        // Written so that a cell without a position is outside.
        if !(x >= x0 && x <= x1 && y >= y0 && y <= y1) {
            return false;
        }
        let mut around = 0;
        for &i in &self.bands[self.band(y)] {
            let Side { low, high, turn } = self.sides[i as usize];
            if y < low.1 || y > high.1 {
                continue;
            }
            // Above zero to the left of the side going up, zero on it.
            let left = (high.0 - low.0) * (y - low.1) - (x - low.0) * (high.1 - low.1);
            if left == 0.0 && x >= low.0.min(high.0) && x <= low.0.max(high.0) {
                return true;
            }
            if left > 0.0 && y < high.1 {
                around += turn;
            }
        }
        around != 0
    }

    /// The cells at `xy` that are in the loop, among those `shown`.
    pub fn cells(&self, xy: &[[f32; 2]], shown: impl Fn(u32) -> bool) -> CellSet {
        CellSet::of(xy.len(), |i| {
            let [x, y] = xy[i].map(f64::from);
            self.has((x, y)) && shown(i as u32)
        })
    }
}

/// Cells picked on a map. They are known by their number in the object, so
/// they stay picked only while the object's cells are known to be the same
/// in the same order: by the positions they were picked on.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub cells: Arc<CellSet>,
    pub place: CellMapPlace,
    /// The hash of those positions.
    pub hash: String,
    /// The hash of the cells' names, once the map read them.
    pub names: Option<String>,
}

/// Positions known, by one read, to be of the same cells in the same order.
#[derive(Clone, Debug, PartialEq)]
pub struct Same {
    pub from: (CellMapPlace, String),
    pub to: (CellMapPlace, String),
}

impl Pick {
    /// The pick on a map that shows `place` with the positions `hash`:
    /// itself on its own positions, or on others that `same` says are of
    /// the same cells; `None` when that isn't known.
    pub fn on(&self, place: &CellMapPlace, hash: &str, same: Option<&Same>) -> Option<Pick> {
        if self.place == *place {
            return (self.hash == hash).then(|| self.clone());
        }
        let same = same.filter(|s| {
            s.from.0 == self.place && s.from.1 == self.hash && s.to.0 == *place && s.to.1 == hash
        })?;
        Some(Pick {
            place: same.to.0.clone(),
            hash: same.to.1.clone(),
            ..self.clone()
        })
    }

    /// Whether these are the cells' names and positions read just now.
    pub fn is_of(&self, positions: Option<&str>, names: &str) -> bool {
        positions == Some(&self.hash) && self.names.as_deref().is_none_or(|n| n == names)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const SIZE: (f64, f64) = (400.0, 300.0);
    const PLAIN: MapView = MapView {
        cx: 200.0,
        cy: 150.0,
        scale: 1.0,
    };

    #[test]
    fn the_keys_held_say_what_a_drag_does() {
        let of = How::of;
        // Without the button a drag moves the map; ⇧ draws, ⌥ once there
        // is a pick.
        assert_eq!(of(false, false, false, false), None);
        assert_eq!(of(false, true, false, false), None);
        assert_eq!(of(false, false, true, false), Some(How::Add));
        assert_eq!(of(false, false, false, true), None);
        assert_eq!(of(false, true, false, true), Some(How::Take));
        assert_eq!(of(true, true, false, false), Some(How::New));
        assert_eq!(of(true, true, true, false), Some(How::Add));
        assert_eq!(of(true, false, false, true), Some(How::Take));
        // Both: taking away never picks a cell by mistake.
        assert_eq!(of(true, true, true, true), Some(How::Take));
        assert_eq!(of(false, false, true, true), Some(How::Add));
    }

    #[test]
    fn a_loop_keeps_to_the_map_and_skips_the_smallest_moves() {
        let mut drawn = Loop::new(How::New, (10.0, 10.0), PLAIN, SIZE);
        drawn.to((11.0, 10.5), PLAIN, SIZE);
        drawn.to((100.0, 10.0), PLAIN, SIZE);
        drawn.to((900.0, -50.0), PLAIN, SIZE);
        // The view's y goes down, the map's up.
        assert_eq!(
            drawn.points,
            [(10.0, 290.0), (100.0, 290.0), (400.0, 300.0)]
        );
        drawn.closed = true;
        drawn.to((200.0, 200.0), PLAIN, SIZE);
        assert_eq!(drawn.points.len(), 3);
    }

    #[test]
    fn a_loop_holds_what_it_goes_around() {
        let square = Shape::new(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        assert!(square.has((2.0, 2.0)));
        // Exactly on a side and on a corner.
        assert!(square.has((4.0, 1.0)) && square.has((1.0, 0.0)) && square.has((0.0, 4.0)));
        assert!(!square.has((4.000_001, 1.0)) && !square.has((f64::NAN, 1.0)));
        // A five-pointed star drawn in one go: its middle is gone around
        // twice, and is in it.
        let star: Vec<(f64, f64)> = (0..5)
            .map(|k| (f64::from(k) * 0.8 * std::f64::consts::PI).sin_cos())
            .collect();
        assert!(Shape::new(&star).has((0.0, 0.0)));
        // A figure of eight: both its halves, though they turn against
        // each other.
        let eight = Shape::new(&[(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 4.0)]);
        assert!(eight.has((0.5, 2.0)) == eight.has((3.5, 2.0)));
        assert!(eight.has((2.0, 2.0)) && !eight.has((2.0, 3.0)));
        // Less than a loop holds only what it touches.
        assert!(!Shape::new(&[]).has((0.0, 0.0)));
        let line = Shape::new(&[(0.0, 0.0), (2.0, 0.0)]);
        assert!(line.has((1.0, 0.0)) && !line.has((1.0, 0.1)));
    }

    #[test]
    fn hidden_cells_and_cells_without_a_position_are_passed_over() {
        let xy = [[1.0, 1.0], [f32::NAN, f32::NAN], [2.0, 2.0], [9.0, 1.0]];
        let square = Shape::new(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        let of = |hidden: u32| {
            let cells = square.cells(&xy, |c| c != hidden);
            cells.iter().collect::<Vec<_>>()
        };
        assert_eq!(of(9), [0, 2]);
        assert_eq!(of(2), [0]);
    }

    /// Whether the loop goes around or through `(px, py)`, worked out in
    /// whole numbers and the other way about: along the line straight up
    /// from the point, not the one to its right.
    fn by_hand(corners: &[(i64, i64)], (px, py): (i64, i64)) -> bool {
        let mut around = 0;
        for (i, a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let cross = (b.0 - a.0) * (py - a.1) - (b.1 - a.1) * (px - a.0);
            let between = |p: i64, a: i64, b: i64| a.min(b) <= p && p <= a.max(b);
            if cross == 0 && between(px, a.0, b.0) && between(py, a.1, b.1) {
                return true;
            }
            if a.0 <= px && px < b.0 && cross < 0 {
                around += 1;
            } else if b.0 <= px && px < a.0 && cross > 0 {
                around -= 1;
            }
        }
        around != 0
    }

    proptest! {
        /// On a small grid cells often sit on a side, a corner or where
        /// two sides cross.
        #[test]
        fn the_cells_in_a_loop_are_those_counted_by_hand(
            corners in prop::collection::vec((0_i64..9, 0_i64..9), 0..14),
        ) {
            let points: Vec<_> = corners.iter().map(|c| (c.0 as f64, c.1 as f64)).collect();
            let shape = Shape::new(&points);
            for x in -1..10 {
                for y in -1..10 {
                    prop_assert_eq!(
                        shape.has((x as f64, y as f64)),
                        by_hand(&corners, (x, y)),
                        "({}, {})", x, y
                    );
                }
            }
        }

        /// Where a loop begins and which way it is drawn changes nothing.
        #[test]
        fn a_loop_holds_the_same_cells_however_it_is_drawn(
            points in prop::collection::vec((-9.0_f64..9.0, -9.0_f64..9.0), 1..60),
            begin in 0_usize..60,
            back in any::<bool>(),
            cells in prop::collection::vec((-9.0_f32..9.0, -9.0_f32..9.0), 0..60),
        ) {
            let mut other = points.clone();
            let begin = begin % points.len();
            other.rotate_left(begin);
            if back {
                other.reverse();
            }
            // Some cells right on the corners.
            let mut xy: Vec<[f32; 2]> = cells.iter().map(|c| [c.0, c.1]).collect();
            let corner = |p: &(f64, f64)| [p.0 as f32, p.1 as f32];
            xy.extend(points.iter().map(corner));
            let one: Vec<(f64, f64)> = xy[cells.len()..]
                .iter()
                .map(|p| (f64::from(p[0]), f64::from(p[1])))
                .collect();
            let mut two = one.clone();
            two.rotate_left(begin);
            if back {
                two.reverse();
            }
            let all = |_| true;
            prop_assert_eq!(
                Shape::new(&points).cells(&xy, all),
                Shape::new(&other).cells(&xy, all)
            );
            let on_corners = Shape::new(&one).cells(&xy, all);
            prop_assert!((cells.len()..xy.len()).all(|i| on_corners.has(i)));
            prop_assert_eq!(on_corners, Shape::new(&two).cells(&xy, all));
        }

        /// The object changes between the map's reads, in any order: cells
        /// stay picked only while they are the object's same cells.
        #[test]
        fn a_pick_never_moves_to_other_cells(
            steps in prop::collection::vec((0_u8..5, 0_u8..3), 1..40),
        ) {
            // The object: the order of its cells and where each of its
            // three embeddings has them.
            let mut order = 0;
            let mut layout = [0; 3];
            let place = |k: usize| CellMapPlace {
                embedding: format!("e{k}"),
                components: [1, 2],
            };
            let hash = |k: usize, order: i32, layout: &[i32; 3]| {
                format!("{k} {order} {}", layout[k])
            };
            // What the map read and hasn't painted, what it painted, and
            // the pick with the order it was made in.
            let mut read: Option<(usize, String, Option<Same>)> = None;
            let mut painted = (0_usize, hash(0, 0, &layout));
            let mut painted_order = 0;
            let mut read_order = 0;
            let mut pick: Option<(Pick, i32)> = None;
            for (step, k) in steps {
                let k = usize::from(k);
                match step {
                    0 => order += 1,
                    1 => layout[k] += 1,
                    2 => {
                        let beside = hash(painted.0, order, &layout);
                        let new = hash(k, order, &layout);
                        let same = Same {
                            from: (place(painted.0), beside),
                            to: (place(k), new.clone()),
                        };
                        read = Some((k, new, (painted.0 != k).then_some(same)));
                        read_order = order;
                    }
                    3 => if let Some((k, hash, same)) = read.take() {
                        pick = pick.and_then(|(p, o)| {
                            Some((p.on(&place(k), &hash, same.as_ref())?, o))
                        });
                        painted = (k, hash);
                        painted_order = read_order;
                    },
                    _ => pick = Some((
                        Pick {
                            cells: Arc::new(CellSet::of(3, |i| i == 1)),
                            place: place(painted.0),
                            hash: painted.1.clone(),
                            names: None,
                        },
                        painted_order,
                    )),
                }
                if let Some((p, of)) = &pick {
                    prop_assert_eq!(&p.place, &place(painted.0));
                    prop_assert_eq!(&p.hash, &painted.1);
                    prop_assert_eq!(*of, painted_order);
                    // And what is read right before copying or sending says
                    // whether the object still has them.
                    let now = hash(painted.0, order, &layout);
                    prop_assert!(!p.is_of(Some(&now), "") || *of == order);
                }
            }
        }
    }
}
