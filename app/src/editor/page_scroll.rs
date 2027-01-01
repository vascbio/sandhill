//! How far the scroll view around a document's editors or its rendered
//! text is scrolled (a notebook's cells, a rendered Markdown page), so that
//! its tab comes back to the same place. A document has one of them at most;
//! an editor that scrolls by itself keeps its own (`Find::leave`).
//!
//! The project's pictures in its text are known here too (Juanjose,
//! 2026-12-31): which are in view, as only their files are followed
//! (`md_images`), and how tall each is. One drawn again in another size
//! doesn't move what is looked at: the cell that is typed in, else the line at
//! the top of the view.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_base::text_view::{TextViewImageBlock, TextViewImageBlocks};
use nsh_core::Measurement;
use nsh_core::element::{after_render, watch_measure, watch_scroll};
use nsh_core::prelude::*;

use crate::agents::follow::{Kept, Laid};
use crate::md_images::{CLEAR, Words};

/// A block with pictures: its text's place (a cell's, 0 in a file), then its
/// own in the text.
type Place = (usize, SharedString);

/// How a page's pictures were as another tab took its place.
pub type Pictures = HashMap<Place, Picture>;

#[derive(Clone, Default)]
pub struct PageScroll(Rc<Inner>);

#[derive(Default)]
struct Inner {
    /// 0 while there is none.
    at: Rc<Cell<f32>>,
    /// Where the scroll view about to be made was left, and its pictures.
    left: Cell<Option<f32>>,
    had: RefCell<Pictures>,
    /// The one that shows now.
    page: RefCell<Option<Rc<Page>>>,
}

impl PageScroll {
    /// How far it is scrolled, as another document takes its place.
    pub fn leave(&self) -> f32 {
        self.0.left.take().unwrap_or(self.0.at.get())
    }

    /// The scroll view made next was left at `y`.
    pub fn come_back(&self, y: f32) {
        self.0.left.set(Some(y));
    }

    /// How its pictures are, for a tab that shows the same text again later.
    pub fn leave_pictures(&self) -> Pictures {
        let had = self.0.had.take();
        let page = self.0.page.borrow();
        page.as_ref().map_or(had, |page| page.leave())
    }

    /// The scroll view made next had `pictures`: one that got another size in
    /// the meantime, in another tab, doesn't move what was read.
    pub fn had_pictures(&self, pictures: Pictures) {
        *self.0.had.borrow_mut() = pictures;
    }

    /// The document closed.
    pub fn clear(&self) {
        self.0.left.set(None);
        self.0.had.take();
    }

    /// `page`, followed as it scrolls, and put back where it was left. `over`
    /// is how much of its top something floats over, its content's inset: nsh
    /// counts offsets from under it, so its top is at less than nothing.
    pub fn follow(
        &self,
        page: Scroll,
        holder: ElementRef,
        over: impl Fn() -> f32 + Copy + 'static,
    ) -> Scroll {
        let shown = Rc::new(Page {
            holder,
            over: Box::new(over),
            at: self.0.at.clone(),
            coming: Cell::default(),
            told: Cell::default(),
            most: Cell::default(),
            view: Cell::default(),
            typed: Cell::default(),
            was_typed: Cell::default(),
            pictures: RefCell::new(self.0.had.take()),
            asks: Asks::new(Instant::now()),
            in_view: signal(Vec::new()),
        });
        *self.0.page.borrow_mut() = Some(shown.clone());
        let (gone, mine) = (self.0.clone(), shown.clone());
        cleanup(move || {
            gone.at.set(0.0);
            (gone.page.borrow_mut()).take_if(|page| Rc::ptr_eq(page, &mine));
        });
        // Asked, and told, before the pictures in it are.
        let (asked, laid) = (shown.clone(), shown.clone());
        let view = move || {
            asked.asks.round(Instant::now());
            holder.node()
        };
        watch_measure(view, move |m, _| laid.is_at(m));
        let sized = shown.clone();
        watch_scroll(move || holder.node(), move |e| sized.has_room(e));
        let (put, back) = (self.0.clone(), shown.clone());
        after_render(move || {
            if holder.node().is_some()
                && let Some(y) = put.left.take()
            {
                back.put(y);
            }
        });
        page.element_ref(&holder)
            .on_scroll(move |e: &ScrollEvent| shown.is_scrolled(e.offset.y.0))
    }

    /// For the page just made: `typed` gives the place and the editor of the
    /// cell that has the keyboard, if one has it.
    pub fn typed_in(&self, typed: impl Fn() -> Option<(usize, ElementRef)> + 'static) {
        let Some(page) = self.0.page.borrow().clone() else {
            return;
        };
        let (asked, cell) = (page.clone(), Rc::new(Cell::new(0)));
        let index = cell.clone();
        let editor = move || {
            // nsh comes to this before it tells of a picture, which was made
            // later: what it told last is how the cell was until now.
            asked.was_typed.set(asked.typed.get());
            let Some((place, view)) = typed() else {
                asked.typed.set(None);
                return None;
            };
            cell.set(place);
            view.node()
        };
        watch_measure(editor, move |m, _| {
            page.typed.set(Some(Typed {
                cell: index.get(),
                top: m.page.y.0,
                height: m.frame.size.height.0,
            }));
        });
    }

    /// The files of the pictures in view on the page just made.
    pub fn in_view(&self) -> Option<Signal<Vec<String>>> {
        self.0.page.borrow().as_ref().map(|page| page.in_view)
    }

    /// For the text at `place`, a cell's or 0 in a file, made again as `words`
    /// says: where its pictures are. `files` gives the project's files among
    /// the addresses they are drawn from.
    pub fn pictures(
        &self,
        place: usize,
        words: Words,
        files: impl Fn(&[SharedString]) -> Vec<String> + 'static,
    ) -> TextViewImageBlocks {
        let (this, asks) = (self.0.clone(), words.clone());
        let made = move |block: TextViewImageBlock| {
            let TextViewImageBlock {
                key,
                view,
                alone,
                sources,
                ..
            } = block;
            let files = files(&sources);
            let page = this.page.borrow().clone();
            let Some(page) = page.filter(|_| !files.is_empty()) else {
                return;
            };
            let place = (place, key);
            page.made(&place, sources, files, words.others());
            let (gone, at) = (page.clone(), place.clone());
            cleanup(move || gone.goes(&at));
            let (asked, last) = (page.clone(), Cell::new(None));
            watch_measure(
                move || asked.asks.now().then(|| view.node()).flatten(),
                move |m, _| {
                    // Asked again, it may be where it was.
                    if last.replace(Some(*m)) != Some(*m) {
                        page.laid_out(&place, alone, m);
                    }
                },
            );
        };
        TextViewImageBlocks::new(made).asks(move || asks.changed())
    }
}

/// A scroll view while it shows.
struct Page {
    holder: ElementRef,
    /// How much of its top something floats over.
    over: Box<dyn Fn() -> f32>,
    /// How far it is scrolled ([`Inner::at`]).
    at: Rc<Cell<f32>>,
    /// It is on its way there.
    coming: Cell<bool>,
    /// The offset by which nsh tells where things in it are, the last one it
    /// heard of: 0 until the page is scrolled, though its top is at less, and
    /// the same as before when what floats over it changes.
    told: Cell<f32>,
    /// The largest offset, once it is laid out.
    most: Cell<Option<f32>>,
    view: Cell<Option<View>>,
    /// The cell with the keyboard, as nsh told of it last, and before that:
    /// where it is, and where it was until what nsh tells of now.
    typed: Cell<Option<Typed>>,
    was_typed: Cell<Option<Typed>>,
    pictures: RefCell<Pictures>,
    asks: Asks,
    /// The files of those in view.
    in_view: Signal<Vec<String>>,
}

/// When a page's pictures are asked where they are. nsh asks it of what is
/// watched in every round of every commit, whatever the commit is for, and has
/// to walk up the tree for the answer: for 40 pictures that was 10 ms of each
/// second in a test window, which wakes 100 times a second (2026-12-31). So they
/// are left out, but for the rounds after something that may have moved them,
/// and once a second, as what leaves the text as tall as it was isn't told of.
struct Asks {
    /// For how many more rounds, and whether in this one.
    rounds: Cell<u8>,
    now: Cell<bool>,
    last: Cell<Instant>,
}

impl Asks {
    /// As many as nsh goes through for one commit.
    const ROUNDS: u8 = 8;
    const EVERY: Duration = Duration::from_secs(1);

    fn new(at: Instant) -> Self {
        Asks {
            rounds: Cell::new(Self::ROUNDS),
            now: Cell::new(true),
            last: Cell::new(at),
        }
    }

    /// Something in the page may have moved.
    fn moved(&self) {
        self.rounds.set(Self::ROUNDS);
        self.now.set(true);
    }

    /// nsh begins a round, `at` that time.
    fn round(&self, at: Instant) {
        let left = self.rounds.get();
        self.rounds.set(left.saturating_sub(1));
        let now = left > 0 || at.duration_since(self.last.get()) >= Self::EVERY;
        if now {
            self.last.set(at);
        }
        self.now.set(now);
    }

    fn now(&self) -> bool {
        self.now.get()
    }
}

/// Where a scroll view is in its window.
#[derive(Clone, Copy, Debug)]
struct View {
    top: f32,
    bottom: f32,
    width: f32,
}

/// Where the cell with the keyboard is in the window.
#[derive(Clone, Copy, Debug)]
struct Typed {
    cell: usize,
    top: f32,
    height: f32,
}

/// A block with pictures of the project's files.
#[derive(Clone, Default)]
pub struct Picture {
    /// The addresses its pictures are drawn from, and the files they are.
    sources: Vec<SharedString>,
    files: Vec<String>,
    /// How it was laid out last.
    laid: Option<Laid>,
    /// It holds another picture than it did then.
    redrawn: bool,
    in_view: bool,
}

impl Picture {
    /// It is made again, for `others`, other words than before, or with one
    /// of its pictures drawn from another address. A picture that comes for
    /// the first time had its room before, or its size wasn't known: that
    /// moves nothing, as the page may be on its way back to where it was left.
    fn made(&mut self, sources: Vec<SharedString>, files: Vec<String>, others: bool) {
        if others {
            // It may be another block, now at the same place.
            (self.laid, self.redrawn) = (None, false);
        } else if self.sources != sources && !self.sources.iter().any(|from| from == CLEAR) {
            self.redrawn = true;
        }
        (self.sources, self.files) = (sources, files);
    }

    /// How it was, and by how much it is taller now that it is `laid` out so,
    /// if that is because it was drawn again.
    fn laid_out(&mut self, mut laid: Laid) -> Option<(Laid, f32)> {
        let redrawn = std::mem::take(&mut self.redrawn);
        let was = self.laid.and_then(|was| Some((was, laid.grown(&was)?)));
        self.laid = Some(laid);
        was.filter(|_| redrawn)
    }
}

impl View {
    /// Whether some of what is `height` tall at `top` is in it.
    fn holds(&self, top: f32, height: f32) -> bool {
        top < self.bottom && top + height > self.top
    }

    /// Whether what is looked at is under a block of the text at `place`, laid
    /// out as `was` until now: the cell `typed` in while it is in view, else
    /// what the view starts with.
    fn is_under(&self, typed: Option<Typed>, place: usize, was: &Laid) -> bool {
        match typed.filter(|cell| self.holds(cell.top, cell.height)) {
            Some(typed) => place < typed.cell,
            None => was.is_above(self.top),
        }
    }
}

impl Page {
    /// Its pictures as they are told of in the page that is made next, until
    /// that one is scrolled.
    fn leave(&self) -> Pictures {
        let mut left = self.pictures.borrow().clone();
        left.retain(|_, picture| picture.laid.is_some_and(|laid| !laid.gone));
        for picture in left.values_mut() {
            picture.in_view = false;
            if let Some(laid) = &mut picture.laid {
                laid.gone = true;
                laid.top += self.told.get();
            }
        }
        left
    }

    /// How much of its top something floats over now.
    fn over(&self) -> f32 {
        untracked(|| (self.over)())
    }

    /// Scrolls it to `y`, where it was left.
    fn put(&self, y: f32) {
        self.at.set(y);
        self.coming.set(y > 0.0);
        let offset = point(px(0.0), px(y - self.over()));
        self.holder.scroll_to(offset, false);
    }

    /// nsh tells that it is at `offset`.
    fn is_scrolled(&self, offset: f32) {
        self.asks.moved();
        let ahead = self.ahead();
        self.at.set(offset + self.over());
        self.told.set(offset);
        self.coming.set(false);
        if ahead != 0.0 {
            self.look();
        }
    }

    /// Its text or the window got another size.
    fn has_room(&self, e: &ScrollEvent) {
        self.asks.moved();
        self.most
            .set(Some(e.content_size.height.0 - e.size.height.0));
        if self.coming.get() {
            self.look();
        }
    }

    /// How far it is scrolled, or is about to be: on its way it stops where its
    /// text ends by now.
    fn goes_to(&self) -> f32 {
        let at = self.at.get();
        match self.most.get().filter(|_| self.coming.get()) {
            Some(most) => at.min((most + self.over()).max(0.0)),
            None => at,
        }
    }

    /// How far that is from where nsh tells that it is.
    fn ahead(&self) -> f32 {
        self.goes_to() - self.over() - self.told.get()
    }

    /// Keeps what is read in its place, as what is above it grew `by`.
    fn moves(&self, by: f32) {
        match self.coming.get() {
            // As one move: the first may end where the text does by now.
            true => self.put((self.goes_to() + by).max(0.0)),
            false => self.holder.scroll_by(point(px(0.0), px(by))),
        }
    }

    /// What is in view there, as nsh tells of places now.
    fn seen(&self) -> Option<View> {
        let (view, ahead) = (self.view.get()?, self.ahead());
        Some(View {
            top: view.top + ahead,
            bottom: view.bottom + ahead,
            ..view
        })
    }

    /// Which of its pictures are in view.
    fn look(&self) {
        let Some(seen) = self.seen() else {
            return;
        };
        for picture in self.pictures.borrow_mut().values_mut() {
            let laid = picture.laid.filter(|laid| !laid.gone);
            picture.in_view = laid.is_some_and(|laid| seen.holds(laid.top, laid.height));
        }
        self.tell();
    }

    /// The scroll view is laid out, or the window around it another size.
    fn is_at(&self, m: &Measurement) {
        self.asks.moved();
        let (top, size) = (m.page.y.0, m.frame.size);
        self.view.set(Some(View {
            top,
            bottom: top + size.height.0,
            width: size.width.0,
        }));
        self.look();
    }

    fn made(&self, place: &Place, sources: Vec<SharedString>, files: Vec<String>, others: bool) {
        self.asks.moved();
        let mut pictures = self.pictures.borrow_mut();
        let picture = pictures.entry(place.clone()).or_default();
        picture.made(sources, files, others);
    }

    /// The block at `place` went, to be made again at once or not at all.
    fn goes(&self, place: &Place) {
        if let Some(picture) = self.pictures.borrow_mut().get_mut(place) {
            picture.in_view = false;
            if let Some(laid) = &mut picture.laid {
                laid.gone = true;
            }
        }
        self.tell();
    }

    fn laid_out(&self, place: &Place, alone: bool, m: &Measurement) {
        let seen = self.seen();
        let laid = Laid {
            kept: Kept::Picture { alone },
            top: m.page.y.0,
            height: m.frame.size.height.0,
            width: seen.map_or(0.0, |view| view.width),
            gone: false,
        };
        let in_view = seen.is_some_and(|view| view.holds(laid.top, laid.height));
        let (came, grown) = match self.pictures.borrow_mut().get_mut(place) {
            Some(picture) => {
                let was = std::mem::replace(&mut picture.in_view, in_view);
                (was != in_view, picture.laid_out(laid))
            }
            None => return,
        };
        if came {
            self.tell();
        }
        if let (Some(seen), Some((was, by))) = (seen, grown) {
            let read = View {
                top: seen.top + self.over(),
                ..seen
            };
            if read.is_under(self.was_typed.get(), place.0, &was) {
                self.moves(by);
            }
        }
    }

    /// Says which files are in view, if they are other ones.
    fn tell(&self) {
        let pictures = self.pictures.borrow();
        let seen = pictures.values().filter(|picture| picture.in_view);
        let files: BTreeSet<String> = seen.flat_map(|picture| picture.files.clone()).collect();
        drop(pictures);
        // Not once the page went with its signal.
        self.in_view.try_set(files.into_iter().collect());
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use nsh_core::prelude::*;

    use super::{Asks, CLEAR, Kept, Laid, Picture, Typed, View};

    fn laid(top: f32, height: f32, alone: bool) -> Laid {
        Laid {
            kept: Kept::Picture { alone },
            top,
            height,
            width: 700.0,
            gone: false,
        }
    }

    #[test]
    fn the_cell_typed_in_stays_else_the_line_at_the_top() {
        // The view goes from 100 to 900.
        let view = View {
            top: 100.0,
            bottom: 900.0,
            width: 700.0,
        };
        let cell = |cell, top| {
            Some(Typed {
                cell,
                top,
                height: 40.0,
            })
        };
        let (above, cut, seen) = (
            laid(-300.0, 200.0, true),
            laid(-50.0, 300.0, true),
            laid(300.0, 200.0, true),
        );
        let words = laid(-50.0, 300.0, false);
        // (picture of the text at 2, what is typed in, whether that is under it)
        for (picture, typed, under) in [
            // Nothing is typed in: the view's edge says, and of words beside a
            // picture that the edge cuts nothing is known.
            (above, None, true),
            (cut, None, true),
            (words, None, false),
            (seen, None, false),
            // In the cell under it, wherever the picture is, and in one above.
            (above, cell(3, 600.0), true),
            (words, cell(3, 600.0), true),
            (seen, cell(3, 600.0), true),
            (seen, cell(1, 200.0), false),
            // The reader scrolled away from the cell typed in, down or up.
            (above, cell(1, 20.0), true),
            (seen, cell(3, 900.0), false),
            (seen, cell(3, 60.0), false),
        ] {
            assert_eq!(
                view.is_under(typed, 2, &picture),
                under,
                "{picture:?}, {typed:?}"
            );
        }
    }

    #[test]
    fn pictures_are_asked_after_a_move_and_once_a_second() {
        let start = Instant::now();
        let asks = Asks::new(start);
        // (when, whether something moved by then, in how many of 20 rounds)
        for (at, moved, asked) in [
            (0, false, 8),
            (10, false, 0),
            (900, true, 8),
            (1850, false, 0),
            (1900, false, 1),
            (2899, false, 0),
            (2900, false, 1),
        ] {
            if moved {
                asks.moved();
                assert!(asks.now(), "at once, at {at}");
            }
            let rounds = (0..20).filter(|_| {
                asks.round(start + Duration::from_millis(at));
                asks.now()
            });
            assert_eq!(rounds.count(), asked, "at {at}");
        }
    }

    #[test]
    fn only_a_picture_drawn_again_moves_the_page() {
        let from = |address: &str| vec![SharedString::from(address.to_string())];
        let (a, b) = ("/tmp/copy-1", "/tmp/copy-2");
        // (drawn from until now, from now on, for other words, whether it counts)
        for (was, now, others, counts) in [
            (a, b, false, true),
            // Its name stood there until it was made.
            ("cid:0", a, false, true),
            // It comes for the first time; or, as it was, on a page made again.
            (CLEAR, CLEAR, false, false),
            (CLEAR, a, false, false),
            (a, a, false, false),
            // The text is another one: it may be another picture's place.
            (a, b, true, false),
        ] {
            let mut picture = Picture::default();
            picture.made(from(was), vec!["/p/a.png".into()], false);
            assert!(picture.laid_out(laid(0.0, 200.0, true)).is_none());
            picture.made(from(now), vec!["/p/a.png".into()], others);
            let grown = picture.laid_out(laid(0.0, 320.0, true));
            let grown = grown.map(|(was, by)| (was.height, by));
            let what = format!("{was} to {now}, others: {others}");
            assert_eq!(grown, counts.then_some((200.0, 120.0)), "{what}");
        }
        // Drawn again as large as it was, and laid out anew for something else.
        let mut picture = Picture::default();
        for (address, height) in [(a, 200.0), (b, 200.0), (b, 90.0)] {
            picture.made(from(address), vec!["/p/a.png".into()], false);
            let grown = picture.laid_out(laid(0.0, height, true));
            assert!(grown.is_none(), "{address}, {height}");
        }
    }
}
