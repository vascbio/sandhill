//! Save as Figure… (`docs/design/done/cell-map-plan.md`, 5.6): R or Python draws
//! what the map shows, by code that a popup shows before it runs. The
//! figure shows in the Console as any run's plot does, and opens in the
//! plot window, which saves it.
//!
//! What to draw is taken from the map as it is while the popup is open. The
//! daemon looks once more right before the code runs that the object still
//! has the positions, the cells and the values the map shows.

use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use sandhill_daemon::cellmap::{
    figure::{self, Colour, Figure, Picked},
    pick::{self, Listed},
};
use sandhill_proto::{
    CellMapInSession, CellMapObject, CellMapPickFile, CellMapSend, CellMapValuesSeen,
};

use super::{
    Map, Source,
    cells::{self, Ends, MapView, Numbers, Values},
    colour,
    fetch::{Failure, Seen},
    lasso::Pick,
    picking::{Kind, language, session_words},
    reads::Colouring,
};
use crate::workbench::Workbench;

/// The size of the names in a figure, in points.
const NAMES: f64 = 10.0;
/// The room R and Python leave around the outermost cells, on each side.
const AROUND: f64 = 0.05;
/// The smallest dot a figure has, in points: a pixel at 300 dots an inch.
const SMALLEST: f64 = 0.24;

#[derive(Default)]
pub struct Saving {
    /// The runs that draw a figure, until they end.
    runs: RefCell<Vec<String>>,
    /// While the session is sent one: the runs that ended meanwhile, which
    /// can be heard of before the answer that says which it is.
    ended: RefCell<Option<Vec<(String, String)>>>,
}

/// What the popup shows and runs.
pub struct Popup {
    pub kind: CellMapObject,
    /// What the session had when it was asked last.
    session: Signal<Rc<InSession>>,
    pub running: Signal<bool>,
    pub error: Signal<Option<String>>,
}

struct InSession {
    object: CellMapInSession,
    /// The hash of the cells' names.
    names: String,
    /// The cells picked.
    picked: Option<Listed>,
    /// The files in the session's folder.
    files: Vec<String>,
}

/// Told apart by which one they are.
impl PartialEq for Popup {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl PartialEq for InSession {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

/// The figure of what the map shows now.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub code: String,
    /// The new file the picked cells go into.
    pub file: Option<String>,
    pub folder: String,
    /// Cells are picked, so the others fade.
    pub fades: bool,
    /// Why it can't be drawn.
    pub lacks: Option<String>,
    /// The colourings it draws, which the object must still have.
    values: Vec<CellMapValuesSeen>,
    /// The name of the function that draws it, in Python.
    name: String,
}

impl Popup {
    pub fn language(&self) -> &'static str {
        language(self.kind)
    }
}

impl Map {
    /// Save as Figure…: looks at the session, then opens the popup.
    pub(super) fn open_figure(&self, wb: &Workbench) {
        let (map, wb) = (self.clone(), wb.clone());
        wb.clone().task(async move { map.ask_figure(&wb).await });
    }

    pub(super) async fn ask_figure(&self, wb: &Workbench) {
        let s = &self.0;
        let p = &s.picking;
        let kind = s.description.with_untracked(|d| d.as_ref().map(|d| d.kind));
        let Some(kind) = kind.filter(|_| s.points.with_untracked(Option::is_some)) else {
            return;
        };
        let asked = p.ask();
        p.sending.set(None);
        p.said.set(None);
        self.say_later(asked, "Looking at the session…".into());
        let Some(now) = self.for_figure(wb, asked).await else {
            return;
        };
        p.finish();
        let popup = wb.in_window(|| Popup {
            kind,
            session: signal(Rc::new(now)),
            running: signal(false),
            error: signal(None),
        });
        p.figure.set(Some(Rc::new(popup)));
    }

    /// What the session has now, if the object still has the cells that the
    /// map shows; else says why not.
    async fn for_figure(&self, wb: &Workbench, asked: u64) -> Option<InSession> {
        const DONE: &str = "drawn";
        let s = &self.0;
        let pick = s.picking.pick.get_untracked();
        let seen = match &pick {
            Some(pick) => self.still(wb, pick, asked, DONE).await?,
            None => {
                let picture = s.reads.borrow().painted().cloned()?;
                match self.look_at(wb, &picture.place, asked, DONE).await? {
                    Ok(seen) if seen.positions.as_ref() == Some(&picture.hash) => seen,
                    Ok(_) | Err(Failure::Changed) => {
                        self.say(Kind::Trouble, self.cells_changed());
                        self.look_again(wb, true);
                        return None;
                    }
                    Err(failure) => {
                        self.say(Kind::Trouble, session_words(&failure, &self.name(), DONE)?);
                        return None;
                    }
                }
            }
        };
        let Seen { names, object, .. } = seen;
        let reader = self.reader(wb.daemon(), |_| true);
        let files = reader.files(&object.folder).await;
        let hash = names.hash;
        let picked = match pick {
            None => None,
            Some(Pick { cells, .. }) => Some(
                crate::daemon::runtime()
                    .spawn_blocking(move || Listed::new(&names.data, &cells))
                    .await
                    .ok()?,
            ),
        };
        (s.picking.asked() == asked && !s.closed.get()).then_some(InSession {
            object,
            names: hash,
            picked,
            files,
        })
    }

    fn cells_changed(&self) -> String {
        format!(
            "The cells of {} changed since the map read them. Nothing was drawn, and the map \
             reads them again",
            self.name()
        )
    }

    /// The figure of what the map shows, as the session's code.
    pub(super) fn draft(&self, popup: &Popup) -> Option<Draft> {
        let s = &self.0;
        let session = popup.session.get();
        let object = &session.object;
        let points = s.points.get()?;
        let values = s.values.get();
        let shade = s.coloured.get();
        let hidden = s.hidden.get();
        let (fit, view) = self.fitted(true)?;
        let canvas = s.canvas.get();
        let look = self.look()?;

        // The part on the screen, unless that is every cell: a figure's own
        // edges are as near them as the map's.
        let part = (s.view.get().is_some() || !hidden.is_empty()).then(|| {
            let (left, top) = view.to_map((0.0, 0.0), canvas);
            let (right, bottom) = view.to_map(canvas, canvas);
            [left, right, bottom, top]
        });
        let size = match part {
            Some(_) => (canvas.0 / view.scale, canvas.1 / view.scale),
            None => {
                let [x0, y0, x1, y1] = points.bounds.map(f64::from);
                let wide = |from: f64, to: f64| (to - from).max(1e-6) * (1.0 + 2.0 * AROUND);
                (wide(x0, x1), wide(y0, y1))
            }
        };
        let scale = (figure::ROOM.0 / size.0).min(figure::ROOM.1 / size.1);
        let on_paper = MapView {
            scale,
            ..if part.is_some() { view } else { fit }
        };
        let paper = (size.0 * scale, size.1 * scale);
        let dot = (look.dot * scale / view.scale).max(SMALLEST);

        let written = s.written.get().filter(|_| s.labels.get());
        let names = self.names_at(on_paper, paper, dot, |name| {
            (super::ui::letters(name) * NAMES + 4.0, NAMES * 1.6)
        });
        let names: Vec<(String, [f64; 2])> = (names.into_iter())
            .map(|n| {
                let middle = (n.at.0 + n.size.0 / 2.0, n.at.1 + n.size.1 / 2.0);
                let (x, y) = on_paper.to_map(middle, paper);
                (n.name, [x, y])
            })
            .collect();

        let mut seen = Vec::new();
        let source = shade.as_ref().map(|c| c.colouring.source());
        if let (Some(shade), Some(source)) = (&shade, &source) {
            let held = s.values_held.borrow();
            let held = held.as_ref().filter(|(c, _)| *c == shade.colouring)?;
            seen.push(CellMapValuesSeen {
                source: source.clone(),
                hash: held.1.hash.clone(),
            });
        }
        // Names of another column are where that column's cells are.
        if let Some(written) = written.filter(|_| !names.is_empty()) {
            let column = Colouring::column(&written.column);
            if shade.as_ref().is_none_or(|c| c.colouring != column) {
                seen.push(CellMapValuesSeen {
                    source: column.source(),
                    hash: written.hash,
                });
            }
        }

        let given = shade.as_ref().and_then(|c| c.colours.as_deref());
        let title = shade.as_ref().map_or("", |c| &c.said);
        let colour = match (values.as_deref(), &source) {
            (Some(Values::Category(c)), Some(source)) => {
                let mut colours = colour::categories(c.labels.len(), given, false);
                let missing = colours.pop().filter(|_| c.missing > 0);
                let of = c.labels.iter().zip(&c.counts).zip(colours);
                let of = of.filter(|((_, count), _)| **count > 0);
                let groups: Vec<(&str, String)> = of
                    .clone()
                    .filter(|((label, _), _)| !hidden.contains(*label))
                    .map(|((label, _), c)| (label.as_str(), colour::on_paper(c)))
                    .collect();
                Colour::Groups {
                    source,
                    title,
                    hidden: groups.len() < of.count(),
                    groups,
                    missing: missing.map(colour::on_paper),
                }
            }
            (Some(Values::Number(n)), Some(source)) => numbers(n, source, title),
            _ => Colour::One(colour::on_paper(colour::categories(1, None, false)[0])),
        };
        let nothing = matches!(
            &colour,
            Colour::Groups { groups, missing: None, .. } if groups.is_empty()
        );

        let file = {
            let has = |name: &str| {
                let file = format!("{name}.txt");
                session.files.iter().any(|f| f.eq_ignore_ascii_case(&file))
            };
            format!("{}.txt", pick::free_name("cell_map_cells", has))
        };
        let lists = [&object.variables, &object.reserved];
        let used = |name: &str| lists.iter().any(|l| l.iter().any(|n| n == name));
        let function = pick::free_name("cell_map", used);
        let place = sandhill_proto::CellMapPlace {
            embedding: s.embedding.get()?,
            components: s.components.get(),
        };
        let cells = points.len() as u64;
        let code = figure::code(&Figure {
            kind: popup.kind,
            object,
            cells,
            place: &place,
            on: &cells::embedding_said(&place.embedding),
            unplaced: points.missing > 0,
            colour,
            part,
            shape: size.1 / size.0,
            dot,
            alpha: look.alpha,
            names: names
                .iter()
                .map(|(name, at)| (name.as_str(), *at))
                .collect(),
            picked: session
                .picked
                .as_ref()
                .map(|cells| Picked { cells, file: &file }),
            function: &function,
        });
        let lacks = if nothing {
            Some("Every cell is hidden, so there is nothing to draw".into())
        } else {
            figure::lacks(popup.kind, object, cells)
        };
        Some(Draft {
            code,
            file: (session.picked.as_ref())
                .is_some_and(Listed::needs_file)
                .then_some(file),
            folder: object.folder.clone(),
            fades: session.picked.is_some(),
            lacks,
            values: seen,
            name: if popup.kind == CellMapObject::AnnData {
                function
            } else {
                String::new()
            },
        })
    }

    /// Closes the popup, and gives the keyboard back to the map.
    pub(super) fn close_figure(&self) {
        self.0.picking.ask();
        self.0.picking.figure.set(None);
        self.focus();
    }

    /// Draw, in the popup: runs the code it shows, and nothing else.
    pub(super) fn draw_figure(&self, wb: &Workbench) {
        let (map, wb) = (self.clone(), wb.clone());
        wb.clone().task(async move { map.draw_now(&wb).await });
    }

    pub(super) async fn draw_now(&self, wb: &Workbench) {
        let s = &self.0;
        let p = &s.picking;
        let Some(popup) = p.figure.get_untracked() else {
            return;
        };
        if !wb.trusted() && matches!(s.source, Source::Session(_)) {
            let words = crate::window::restricted_text("run code");
            popup.error.set(Some(words));
            return;
        }
        let picture = s.reads.borrow().painted().cloned();
        let draft = untracked(|| self.draft(&popup)).filter(|d| d.lacks.is_none());
        let (Some(picture), Some(draft)) = (picture, draft) else {
            return;
        };
        if popup.running.get_untracked() {
            return;
        }
        batch(|| {
            popup.running.set(true);
            popup.error.set(None);
        });
        let asked = p.ask();
        let session = popup.session.get_untracked();
        let pick = p.pick.get_untracked();
        let folder = draft.folder.trim_end_matches('/');
        let send = CellMapSend {
            code: draft.code,
            name: draft.name,
            column: false,
            replace: false,
            file: (draft.file.zip(pick).zip(session.picked.as_ref())).map(
                |((file, pick), listed)| CellMapPickFile {
                    path: format!("{folder}/{file}"),
                    cells: pick.cells.to_base64(),
                    lines: listed.lines(),
                },
            ),
            values: draft.values,
        };
        let reader = self.reader(wb.daemon(), |_| true);
        *s.saving.ended.borrow_mut() = Some(Vec::new());
        let seen = (picture.hash.as_str(), session.names.as_str());
        let sent = reader.send(&picture.place, seen, send).await;
        let ended = s.saving.ended.take().unwrap_or_default();
        popup.running.set(false);
        let open = p
            .figure
            .with_untracked(|f| f.as_ref().is_some_and(|f| Rc::ptr_eq(f, &popup)));
        let why = match sent {
            Ok(run) => {
                if open {
                    p.figure.set(None);
                }
                self.show_run(wb);
                self.say(
                    Kind::Running,
                    format!("{} is drawing the figure", popup.language()),
                );
                let over = ended.into_iter().find(|(id, _)| *id == run);
                s.saving.runs.borrow_mut().push(run.clone());
                if let Some((_, status)) = over {
                    self.figure_ended(wb, &run, &status);
                }
                return;
            }
            Err(_) if !open => return,
            Err(Failure::Changed) if p.pick.with_untracked(Option::is_some) => {
                self.changed("drawn").await;
                return;
            }
            // The popup is of cells that are gone.
            Err(Failure::Changed) => {
                p.figure.set(None);
                self.say(Kind::Trouble, self.cells_changed());
                self.look_again(wb, true);
                return;
            }
            Err(Failure::Recoloured) => {
                self.look_again(wb, true);
                format!(
                    "The values of {} changed since the map read them. Nothing was drawn. The \
                     map reads them again; look at it before you draw",
                    self.name()
                )
            }
            Err(Failure::Used) => "A name the code uses is in use by now. Draw again".into(),
            Err(failure) => match session_words(&failure, &self.name(), "drawn") {
                Some(why) => why,
                None => return,
            },
        };
        // The names in use, and the cells' own, may be others by now.
        if let Some(now) = self.for_figure(wb, asked).await {
            popup.session.set(Rc::new(now));
        }
        if p.figure.with_untracked(Option::is_some) {
            p.said.set(None);
            popup.error.set(Some(why));
        }
    }

    /// `run` ended: when it was drawing this map's figure, opens the figure
    /// in the plot window, or says why there is none.
    pub(super) fn figure_ended(&self, wb: &Workbench, run: &str, status: &str) {
        let s = &self.0;
        if let Some(ended) = &mut *s.saving.ended.borrow_mut() {
            ended.push((run.into(), status.into()));
        }
        let mut runs = s.saving.runs.borrow_mut();
        let Some(at) = runs.iter().position(|r| r == run) else {
            return;
        };
        runs.remove(at);
        drop(runs);
        let said = s.picking.said;
        let running =
            |s: &Option<super::picking::Said>| s.as_ref().is_some_and(|s| s.kind == Kind::Running);
        if status == "ok" {
            if said.with_untracked(running) {
                said.set(None);
            }
            if let Source::Session(session) = &s.source {
                wb.plot_window.open_run_of(wb, session, run);
            }
            return;
        }
        self.say(
            Kind::Trouble,
            "The figure was not drawn. The Console says why",
        );
    }

    /// The session ended: what was drawing in it won't end well.
    pub(super) fn figures_lost(&self) {
        if !self.0.saving.runs.take().is_empty() {
            self.say(
                Kind::Trouble,
                "The session ended before the figure was drawn",
            );
        }
    }

    /// The × beside "R is drawing the figure": the figure stays in the
    /// Console, and no window opens with it.
    pub(super) fn leave_figures(&self) {
        self.0.saving.runs.take();
    }
}

/// A number's colours as a figure draws them.
fn numbers<'a>(
    n: &Numbers,
    source: &'a sandhill_proto::CellMapSource,
    title: &'a str,
) -> Colour<'a> {
    let missing = colour::on_paper(*colour::scale(2, false).last().expect("a missing value's"));
    if n.missing == n.values.len() as u64 {
        return Colour::One(missing);
    }
    // One number in every cell is at the end the map puts it at: zero is
    // always the low one.
    let (low, high) = match n.ends {
        Ends::Same if n.low == 0.0 => (0.0, 1.0),
        Ends::Same => (n.low.min(0.0), n.low.max(0.0)),
        Ends::Percentiles | Ends::Extremes => (n.low, n.high),
    };
    Colour::Numbers {
        source,
        title,
        scale: colour::steps(),
        low,
        high,
        below: n.beyond[0],
        above: n.beyond[1],
        said: [low, high].map(cells::number_said),
        missing: (n.missing > 0).then_some(missing),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::CellMapSource;

    use super::*;

    fn source() -> CellMapSource {
        CellMapSource::Column { name: "n".into() }
    }

    fn drawn(values: &[f64]) -> Option<(f64, f64, [String; 2], bool)> {
        match numbers(&Numbers::new(values.to_vec()), &source(), "n") {
            Colour::Numbers {
                low,
                high,
                said,
                missing,
                ..
            } => Some((low, high, said, missing.is_some())),
            _ => None,
        }
    }

    #[test]
    fn a_number_that_every_cell_shares_keeps_the_colour_it_has_on_the_map() {
        let said = |a: &str, b: &str| [a.to_string(), b.to_string()];
        assert_eq!(drawn(&[0.0, 0.0]), Some((0.0, 1.0, said("0", "1"), false)));
        assert_eq!(
            drawn(&[2.0, f64::NAN]),
            Some((0.0, 2.0, said("0", "2"), true))
        );
        assert_eq!(drawn(&[-2.0]), Some((-2.0, 0.0, said("-2", "0"), false)));
        assert_eq!(drawn(&[f64::NAN, f64::NAN]), None);
    }

    proptest! {
        /// A figure's scale puts each value where the map's does, and says
        /// that there are values past an end only when there are.
        #[test]
        fn a_value_has_the_same_place_on_the_figures_scale(
            values in proptest::collection::vec(
                prop_oneof![Just(f64::NAN), Just(0.0), -9.0..9.0f64, 0.0..1e-6f64],
                1..300,
            ),
        ) {
            let map = Numbers::new(values.clone());
            match numbers(&map, &source(), "n") {
                Colour::Numbers { low, high, below, above, missing, .. } => {
                    prop_assert!(low < high);
                    for v in &values {
                        let on = map.share(*v);
                        prop_assert_eq!(on.is_none(), v.is_nan());
                        let share = ((v - low) / (high - low)).clamp(0.0, 1.0);
                        prop_assert!(on.is_none_or(|on| (on - share).abs() < 1e-9));
                    }
                    prop_assert_eq!(below, values.iter().any(|v| *v < low));
                    prop_assert_eq!(above, values.iter().any(|v| *v > high));
                    prop_assert_eq!(missing.is_some(), values.iter().any(|v| v.is_nan()));
                }
                _ => prop_assert!(values.iter().all(|v| v.is_nan())),
            }
        }
    }
}
