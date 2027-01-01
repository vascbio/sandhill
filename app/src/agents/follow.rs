//! The open conversation follows what the agent writes only while it is
//! at its end (Juanjose, 2026-12-15: "AI面板输出时会一直跳到最下面，滚动到上面的
//! 内容时，自动跳到最底部，没有办法一边看输出，一边让ai工作"). The reader's own
//! scrolling toward its top (the wheel or touchpad, the scroll bar
//! dragged, Page Up, Up or Home with the keyboard in it) keeps the place
//! read while the reply grows and shows Latest; Latest, End, scrolling
//! back down to the end, the user's own message and opening a
//! conversation follow the end again.
//!
//! A picture in an answer takes its place only once it is here (or drawn
//! again, `pictures`), and as a turn ends its steps fold, or the row of its
//! work goes: the end stays in view while it follows, and what is read stays
//! where it is while the reader reads back, or looks into what they opened at
//! the end (Juanjose, 2026-12-31).

use std::collections::HashMap;

use nsh_base::text_view::{TextViewImageBlock, TextViewImageBlocks};
use nsh_core::element::watch_measure;
use nsh_core::prelude::*;

/// The open conversation's scroll view and whether it follows its end.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Follow {
    /// The scroll view (`attach`).
    pub(crate) scroll: ElementRef,
    /// It follows what the agent writes: on at its end, off once the
    /// reader scrolls back toward its top; Latest shows while it is off.
    pub(crate) following: Signal<bool>,
    /// Where it was last scrolled to and how far it can go (its
    /// `on_scroll`), in points from its top; none for a view just made.
    pub(crate) scrolled_to: Signal<Option<(f32, f32)>>,
    /// The reader drags it (its scroll bar).
    dragging: Signal<bool>,
    /// A scroll to the end was sent and has not been reported yet.
    end_asked: Signal<bool>,
    /// The reader read back while it followed with a scroll to the end on
    /// its way (`end_asked`): when it lands it must not take them back
    /// down. Until then, or until they go toward the end themselves.
    held: Signal<bool>,
    /// The reader opened or closed something in it since it last went to its
    /// end: they look at that, and a picture that comes doesn't take them to
    /// the end, though it follows what the agent writes next.
    opened: Signal<bool>,
    /// Where it starts in the window, and how wide it is.
    view: Signal<Option<(f32, f32)>>,
    /// How much of its top is under what floats over it.
    covered: Signal<f32>,
    /// What keeps its place (`keep_place`), as it was last laid out: rows are
    /// made again as a turn runs.
    blocks: Signal<HashMap<String, Laid>>,
    /// How far it was moved to keep what is read in its place, each move
    /// until the view reports it.
    moves: Signal<Vec<f32>>,
    /// The window's owner, which the scroll to the end waits for its frame
    /// under (`scroll_to_end`).
    owner: Owner,
}

impl Default for Follow {
    fn default() -> Self {
        Self {
            scroll: element_ref(),
            following: signal(true),
            scrolled_to: signal(None),
            dragging: signal(false),
            end_asked: signal(false),
            held: signal(false),
            opened: signal(false),
            view: signal(None),
            covered: signal(0.0),
            blocks: signal(HashMap::new()),
            moves: signal(Vec::new()),
            // Made with the workbench, under the window's owner.
            owner: Owner::current(),
        }
    }
}

impl Follow {
    /// `s`, the open conversation's scroll view, made again: what moves
    /// it is heard here. A click in it gives it the keyboard (as the
    /// Console's output takes it), so its scrolling keys reach it. `over` is
    /// what floats over its top and its foot: a message box that grows over
    /// the end the reader is at takes the end up with it.
    pub(crate) fn attach(
        &self,
        s: Scroll,
        over: impl Fn() -> EdgeInsets + Copy + 'static,
    ) -> Scroll {
        self.scroll_view_made();
        let f = *self;
        let was = std::cell::Cell::new(None);
        effect(move || {
            let now = over();
            f.covered.set(now.top.0);
            let changed = was.replace(Some(now)).is_some_and(|was| was != now);
            if changed && !f.opened.get_untracked() {
                f.scroll_to_end();
            }
        });
        // Heard before the blocks in it are (`block_laid_out`).
        watch_measure(
            move || f.scroll.node(),
            move |m, _| f.view.set(Some((m.page.y.0, m.frame.size.width.0))),
        );
        s.element_ref(&self.scroll)
            .content_inset(over)
            .scrollbar_inset(over)
            .on_scroll(move |e: &ScrollEvent| {
                f.scrolled(e, untracked(over));
            })
            .on_wheel(move |e: &WheelEvent| f.wheeled(e))
            .on_scroll_drag_start(move |_: &Point<Points>| f.dragged(true))
            .on_scroll_drag_end(move |_: &Point<Points>| f.dragged(false))
            .focusable(true)
            .on_key_down(move |e: &KeyEvent| f.key_pressed(e))
    }

    /// Scrolls the open conversation to its end once laid out, while it
    /// follows its end. Before, every piece of a reply did, and a reader
    /// who had scrolled up was taken back down (Juanjose, 2026-12-15).
    ///
    /// The frame is waited for under the window's owner, not the caller's:
    /// nsh ends a task with the owner it was started under, and a History
    /// row that opens a conversation goes with History as it closes. Under
    /// the row the scroll never came, and the conversation opened at its
    /// first message (Juanjose, 2026-12-21: "打开之前关闭的对话先显示最近一条消息
    /// 的输出，目前是从第一条开始").
    pub(crate) fn scroll_to_end(&self) {
        let f = *self;
        self.owner.run(|| {
            request_animation_frame(move |_| {
                if f.following.get_untracked() {
                    f.to_end();
                }
            })
        });
    }

    fn to_end(self) {
        self.scroll.scroll_to_end(false);
        self.end_asked.set(true);
        self.opened.set(false);
    }

    /// The open conversation goes to its end and follows it again: Latest,
    /// the user's own message, opening a conversation.
    pub(crate) fn follow_end(&self) {
        self.held.set(false);
        self.moves.set(Vec::new());
        self.following.set(true);
        self.scroll_to_end();
    }

    /// For the text of the answer `key`: its pictures come, or change, with
    /// the end or what is read staying in view.
    pub(crate) fn pictures(&self, key: String) -> TextViewImageBlocks {
        let f = *self;
        TextViewImageBlocks::new(move |block| {
            let TextViewImageBlock {
                key: place,
                view,
                alone,
                ..
            } = block;
            f.keep_place(format!("{key} {place}"), view, Kept::Picture { alone });
        })
    }

    /// Keeps the end in view, or what is read in its place, as the height of
    /// `view` changes, which is made in this scope and stands for `key`.
    pub(crate) fn keep_place(&self, key: String, view: ElementRef, kept: Kept) {
        let (f, gone) = (*self, key.clone());
        cleanup(move || {
            f.blocks.update(|blocks| {
                if let Some(laid) = blocks.get_mut(&gone) {
                    laid.gone = true;
                }
            })
        });
        watch_measure(
            move || view.node(),
            move |m, _| f.block_laid_out(&key, m.page.y.0, m.frame.size.height.0, kept),
        );
    }

    /// The reader opens something in the open conversation, or closes it.
    /// What went before now, and wasn't made again, comes at a place that
    /// has nothing to do with where it was.
    pub(crate) fn reader_opens(&self) {
        self.opened.set(true);
        self.blocks
            .update(|blocks| blocks.retain(|_, laid| !laid.gone));
    }

    /// The row of a turn's work, which stands for `key`, goes, and with it the
    /// `gap` to the next row: a turn without steps has none once it ends. It
    /// may come back, to say that the turn was stopped.
    pub(crate) fn work_goes(&self, key: &str, gap: f32) {
        let row = self.blocks.with_untracked(|b| b.get(key).copied());
        if let Some(row) = row.filter(|row| row.kept == Kept::Work { ended: false }) {
            let no_row = Laid {
                kept: Kept::NoRow,
                height: -gap,
                gone: true,
                ..row
            };
            self.laid_out(key, no_row);
        }
    }

    /// What stands for `key` is `height` tall at `top` in the window
    /// (`keep_place`).
    fn block_laid_out(&self, key: &str, top: f32, height: f32, kept: Kept) {
        if let Some((_, width)) = self.view.get_untracked() {
            let laid = Laid {
                kept,
                top,
                height,
                width,
                gone: false,
            };
            self.laid_out(key, laid);
        }
    }

    fn laid_out(&self, key: &str, mut now: Laid) {
        let before = self.blocks.with_untracked(|b| b.get(key).copied());
        let by = before.and_then(|before| now.grown(&before));
        self.blocks.update(|blocks| {
            blocks.insert(key.to_string(), now);
        });
        let (Some(before), Some(by), Some((view, _))) = (before, by, self.view.get_untracked())
        else {
            return;
        };
        if self.following.get_untracked() && !self.opened.get_untracked() {
            self.to_end();
        } else if before.is_above(view + self.covered.get_untracked()) {
            self.moves.update(|moves| moves.push(by));
            self.scroll.scroll_by(point(px(0.0), px(by)));
        }
    }

    /// A wheel or touchpad turned over the open conversation: toward its
    /// top (mostly up, not a sideways swipe over a wide code block), with
    /// room to scroll, the reader reads back and it stops following at
    /// once, before the platform reports the new offset. A conversation
    /// that still fits the view goes on following.
    fn wheeled(&self, e: &WheelEvent) {
        let d = e.delta.points(px(1.0));
        if d.y.0 < 0.0 && d.y.0.abs() >= d.x.0.abs() {
            self.read_back();
        } else if d.y.0 > 0.0 {
            self.held.set(false);
        }
    }

    /// A key went down in the open conversation (the focus in it): one
    /// that scrolls toward its top reads back, as the wheel does; End and
    /// Command+Down go to the end and follow it again. Page Down or Down to
    /// the end follow again once the end is reported (Juanjose,
    /// 2026-12-15).
    fn key_pressed(&self, e: &KeyEvent) {
        if e.default_prevented {
            return;
        }
        match scroll_key(&e.key, e.modifiers) {
            Some(KeyScroll::Back) => self.read_back(),
            Some(KeyScroll::End) => self.follow_end(),
            None => self.held.set(false),
        }
    }

    /// The reader scrolls toward the top: with room to scroll, it stops
    /// following at once, before the platform reports the new offset. A
    /// conversation that still fits the view goes on following. Also a
    /// switch to another version of a message, which keeps the place read.
    pub(crate) fn read_back(&self) {
        let room = self
            .scrolled_to
            .get_untracked()
            .is_some_and(|(_, end)| end > AT_END);
        if room {
            if self.following.get_untracked() && self.end_asked.get_untracked() {
                self.held.set(true);
            }
            self.following.set(false);
        }
    }

    /// The open conversation moved (its `on_scroll`), with `over` floating
    /// over its top and its foot: it scrolls that much further, and nsh
    /// counts from under what floats over its top.
    fn scrolled(&self, e: &ScrollEvent, over: EdgeInsets) {
        let (top, foot) = (over.top.0, over.bottom.0);
        let (y, end) = (
            e.offset.y.0 + top,
            (e.content_size.height.0 + top + foot - e.size.height.0).max(0.0),
        );
        let mut last = self.scrolled_to.get_untracked().map(|(y, _)| y);
        if let Some(last) = &mut last {
            self.moves.update(|moves| *last = moved(*last, y, moves));
        }
        self.scrolled_to.set(Some((y, end)));
        let dragged = self.dragging.get_untracked();
        let was = self.following.get_untracked();
        let held = self.held.get_untracked();
        // A scroll to the end asked for while it followed, landing after
        // the reader read back (a piece of the reply came just before
        // their key or wheel): they keep reading back, and the view goes
        // back to where they were (Juanjose, 2026-12-15: "滚动到上面的内容时，
        // 自动跳到最底部").
        let late = landed_late(held, was, last, y, end);
        if end - y <= AT_END {
            self.end_asked.set(false);
            self.opened.set(false);
        }
        if let (true, Some(last)) = (late, last) {
            self.held.set(false);
            self.following.set(false);
            if y > last + 0.5 {
                self.scroll
                    .scroll_to(point(e.offset.x, px(last - top)), false);
            }
            return;
        }
        let follow = follows(was, last, y, end, dragged);
        self.following.set(follow);
        if held && (follow || last.is_some_and(|last| y > last + 0.5)) {
            self.held.set(false);
        }
        // Taken up by what went from under it, while following: back to
        // the end.
        if follow && end - y > AT_END && last.is_some_and(|last| y < last - 0.5) {
            self.scroll_to_end();
        }
    }

    /// The reader started or stopped dragging the open conversation.
    /// Not a way toward the end that lets go of `held`: a trackpad's
    /// gesture starts as a drag after its first turn has read back.
    fn dragged(&self, dragging: bool) {
        self.dragging.set(dragging);
    }

    /// The open conversation's scroll view was made again (at its top).
    fn scroll_view_made(&self) {
        self.scrolled_to.set(None);
        self.dragging.set(false);
        self.end_asked.set(false);
        self.held.set(false);
        self.opened.set(false);
        self.view.set(None);
        self.blocks.set(HashMap::new());
        self.moves.set(Vec::new());
    }
}

/// What changes its height in the open conversation (`Follow::keep_place`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kept {
    /// A block with a picture, `alone` if it is that and nothing else.
    Picture { alone: bool },
    /// A turn's work: only its end counts, when the steps fold. A picture
    /// among them is a block of its own.
    Work { ended: bool },
    /// Where the work of a turn without steps had its row (`work_goes`).
    NoRow,
}

/// Where what keeps its place was in the window, how tall, and how wide the
/// conversation was: at another width all of it is laid out anew. A document's
/// pictures keep what is read in place by it too (`editor::page_scroll`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Laid {
    pub(crate) kept: Kept,
    pub(crate) top: f32,
    pub(crate) height: f32,
    pub(crate) width: f32,
    /// It went, to be made again at once or not at all.
    pub(crate) gone: bool,
}

impl Laid {
    /// How much taller it is than `before`, or less tall. A point is only its
    /// edges, rounded anew as what is above it moves: it counts as tall as
    /// before, or each of an answer's pictures took what is read a point along.
    pub(crate) fn grown(&mut self, before: &Self) -> Option<f32> {
        let by = self.height - before.height;
        let counts = match (before.kept, self.kept) {
            (Kept::Work { ended: before }, Kept::Work { ended }) => ended && !before,
            _ => true,
        };
        if !counts || self.width != before.width {
            None
        } else if by.abs() > 1.0 {
            Some(by)
        } else {
            self.height = before.height;
            None
        }
    }

    /// Whether what is read is under it: it was above the view, which
    /// starts at `view`, or it is a picture alone that the view's edge cuts.
    /// With words around the picture, which of its lines is read isn't
    /// known: they stay as they are.
    pub(crate) fn is_above(&self, view: f32) -> bool {
        let alone = self.kept == Kept::Picture { alone: true };
        self.top + self.height <= view || alone && self.top < view
    }
}

/// Where the open conversation was before it got to `y`: `last`, moved by
/// those of its own `moves` that `y` has in it, from the first as many as
/// bring it nearest. They are done with; the view may tell of what it holds
/// before it tells of the move.
fn moved(last: f32, y: f32, moves: &mut Vec<f32>) -> f32 {
    let (mut at, mut nearest, mut done) = (last, last, 0);
    for (n, by) in moves.iter().enumerate() {
        at += by;
        if (y - at).abs() < (y - nearest).abs() {
            (nearest, done) = (at, n + 1);
        }
    }
    moves.drain(..done);
    nearest
}

/// Whether the open conversation is at its end (`y` of `end`, from
/// `last`) by a scroll to the end asked for before the reader read back:
/// `held` while that scroll is on its way and they have gone nowhere toward
/// the end since, not following now (`was`), and at the end without coming
/// up (down to it in one go, or staying there when the line it was asked
/// for was not laid out yet). The reader's own ways toward the end let go
/// of `held` first: the wheel or trackpad down, a key other than those
/// toward the top, End, Command+Down, Latest, and a move down short of the
/// end (the scroll bar dragged).
fn landed_late(held: bool, was: bool, last: Option<f32>, y: f32, end: f32) -> bool {
    held && !was && end - y <= AT_END && last.is_some_and(|last| y >= last - MOVED)
}

/// Within this many points of its end, the open conversation is at its
/// end: what the agent writes next keeps it there.
const AT_END: f32 = 2.0;

/// Less than this many points is rounding, not a move. A notch of the wheel
/// glides (2026-12-30), and a slow one is a point long: its first frame goes
/// about a hundredth of one.
const MOVED: f32 = 0.005;

/// Scrolled down to within this many points of its end (about three
/// lines), the reader is back at the end: while the agent writes, the end
/// moves on as a key's page or a wheel's glide gets there (64 points
/// behind, measured).
const NEAR_END: f32 = 96.0;

/// What a key does to the open conversation's following.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyScroll {
    /// It scrolls toward the top: reading back.
    Back,
    /// It goes to the end: following again.
    End,
}

/// The keys macOS scrolls a scroll view by (`nsh-platform-macos`'s
/// `input::key`): Page Up, Home, Up (Option+Up a page, Command+Up the
/// top) and Shift+Space toward the top; End and Command+Down to the end.
/// `key` is the DOM's name. Down, Page Down and Space move toward the end
/// without reaching it: nothing changes until the end is reported.
fn scroll_key(key: &str, m: nsh_core::keymap::Modifiers) -> Option<KeyScroll> {
    let plain = !m.ctrl && !m.alt && !m.cmd;
    match key {
        "PageUp" | "Home" if plain => Some(KeyScroll::Back),
        "ArrowUp" if !m.ctrl && !(m.alt && m.cmd) => Some(KeyScroll::Back),
        " " if plain && m.shift => Some(KeyScroll::Back),
        "End" if plain => Some(KeyScroll::End),
        "ArrowDown" if m.cmd && !m.ctrl && !m.alt => Some(KeyScroll::End),
        _ => None,
    }
}

/// Whether the open conversation follows its end after it moved to `y` of
/// `end` (points from its top; `last` where it was; `dragged` while the
/// reader drags it): at its end it does, dragged back toward its top it
/// stops, and anything else leaves `was` (Juanjose, 2026-12-15:
/// "滚动到上面的内容时，自动跳到最底部"). The reply growing under a reader
/// who stays put changes nothing, and neither does the view going up as
/// what was under the reader's place goes (a turn's working row when it
/// ends): only the reader's own scrolling reads back.
///
/// A notch of the wheel toward the top glides, and its first steps are too
/// short to leave the end: they don't undo the reading back it began, or the
/// next step would be taken back down (2026-12-30).
fn follows(was: bool, last: Option<f32>, y: f32, end: f32, dragged: bool) -> bool {
    let leaving = last.is_some_and(|last| y < last) && end - y > MOVED;
    if end - y <= AT_END && (dragged || !leaving) {
        true
    } else if dragged && last.is_some_and(|last| y < last - 0.5) {
        false
    } else if last.is_some_and(|last| y > last + MOVED) && end - y <= NEAR_END {
        // Scrolled down near the end the reply keeps moving on.
        true
    } else {
        was
    }
}

#[cfg(test)]
mod follow_tests {
    use super::{Kept, KeyScroll, Laid, follows, landed_late, moved, scroll_key};
    use nsh_core::keymap::Modifiers;
    use proptest::prelude::*;

    proptest! {
        /// Whoever reads back goes on reading back while they go up, however
        /// little each step takes them from the end, and none of the steps is
        /// taken for the scroll to the end asked for before.
        #[test]
        fn going_up_never_follows_again(
            steps in prop::collection::vec(0.01f32..60.0, 1..60),
            held: bool,
        ) {
            let mut last = 900.0;
            for step in steps {
                let y = last - step;
                if y < 0.0 {
                    break;
                }
                prop_assert!(!follows(false, Some(last), y, 900.0, false), "{y} from {last}");
                prop_assert!(!landed_late(held, false, Some(last), y, 900.0), "{y} from {last}");
                last = y;
            }
        }

        /// A block that stays as tall as it is moves nothing, wherever its
        /// edges are and whichever whole points they are rounded to.
        #[test]
        fn a_block_that_only_moves_is_as_tall_as_it_was(
            height in 1.0f64..900.0,
            tops in prop::collection::vec(-9000.0f64..900.0, 2..40),
        ) {
            let mut before = None;
            for top in tops {
                let (from, to) = (top.round(), (top + height).round());
                let mut now = laid(from as f32, (to - from) as f32);
                if let Some(before) = &before {
                    prop_assert_eq!(now.grown(before), None, "at {}", top);
                }
                before = Some(now);
            }
        }
    }

    fn laid(top: f32, height: f32) -> Laid {
        Laid {
            kept: Kept::Picture { alone: false },
            top,
            height,
            width: 400.0,
            gone: false,
        }
    }

    #[test]
    fn a_block_grows_by_what_its_picture_takes() {
        let (mut at, mut read) = (laid(0.0, 20.0), 0.0);
        // Its picture comes, and is drawn again smaller; little by little, it
        // is as much in the end.
        for (height, sum) in [(340.0, 320.0), (90.0, 70.0), (91.0, 70.0), (92.0, 72.0)] {
            let mut now = laid(0.0, height);
            read += now.grown(&at).unwrap_or(0.0);
            assert_eq!(read, sum, "{height}");
            at = now;
        }
        // The column is another width: all of it is laid out anew.
        let mut narrower = laid(0.0, 500.0);
        narrower.width = 300.0;
        assert_eq!(narrower.grown(&at), None);
    }

    #[test]
    fn a_turns_work_counts_only_as_it_ends() {
        let work = |ended, height| Laid {
            kept: Kept::Work { ended },
            ..laid(0.0, height)
        };
        let no_row = Laid {
            kept: Kept::NoRow,
            ..laid(0.0, -8.0)
        };
        for (before, mut now, by) in [
            // Its next step, or a picture among them, which counts by itself.
            (work(false, 100.0), work(false, 400.0), None),
            (work(false, 400.0), work(true, 24.0), Some(-376.0)),
            // The reader opens its steps, and a picture among them comes.
            (work(true, 24.0), work(true, 400.0), None),
            (work(true, 400.0), work(true, 700.0), None),
            // Its row goes with a gap of 8, and comes back: the turn was
            // stopped, or goes on after all.
            (work(false, 24.0), no_row, Some(-32.0)),
            (no_row, work(true, 24.0), Some(32.0)),
            (no_row, work(false, 24.0), Some(32.0)),
        ] {
            assert_eq!(now.grown(&before), by, "{before:?} to {now:?}");
        }
    }

    #[test]
    fn a_scroll_to_the_end_landing_after_reading_back_is_not_the_reader() {
        // A line came and the scroll to its end was asked for; the reader's
        // Command+Up came before it landed (GitHub's run 50669858789).
        assert!(landed_late(true, false, Some(740.0), 760.0, 760.0));
        // Or it landed before its line was laid out, where the reader was.
        assert!(landed_late(true, false, Some(700.0), 700.0, 700.0));
        // The reader's own way down to the end follows again: nothing held
        // (they scrolled toward the end), or following already.
        assert!(!landed_late(false, false, Some(740.0), 760.0, 760.0));
        assert!(!landed_late(true, true, Some(740.0), 760.0, 760.0));
        // Not at the end, or come up to it (what was under the reader
        // went), or a view just made: not a scroll to the end.
        assert!(!landed_late(true, false, Some(740.0), 700.0, 760.0));
        assert!(!landed_late(true, false, Some(780.0), 760.0, 760.0));
        assert!(!landed_late(true, false, None, 760.0, 760.0));
        // The first step of the notch that read back, before it lands.
        assert!(!landed_late(true, false, Some(760.0), 759.86, 760.0));
    }

    #[test]
    fn what_is_read_is_under_a_picture_above_it() {
        // The view starts at 100: above it, up to its edge, cut by it, in it.
        for (block, words, alone) in [
            (laid(-300.0, 200.0), true, true),
            (laid(80.0, 20.0), true, true),
            (laid(80.0, 21.0), false, true),
            (laid(100.0, 20.0), false, false),
            (laid(300.0, 20.0), false, false),
        ] {
            assert_eq!(block.is_above(100.0), words, "{block:?}");
            let picture = Laid {
                kept: Kept::Picture { alone: true },
                ..block
            };
            assert_eq!(picture.is_above(100.0), alone, "{picture:?}");
        }
    }

    #[test]
    fn the_views_own_moves_are_not_the_readers() {
        // (at, moves on their way, reported, from, moves still on their way)
        for (last, moves, y, from, left) in [
            // A picture of 200 came above: told at once.
            (700.0, vec![200.0], 900.0, 900.0, vec![]),
            // What the view holds is told first, then the move.
            (700.0, vec![200.0], 700.0, 700.0, vec![200.0]),
            // Two pictures told as one, or one after the other.
            (700.0, vec![200.0, 50.0], 950.0, 950.0, vec![]),
            (700.0, vec![200.0, 50.0], 900.0, 900.0, vec![50.0]),
            // One that got smaller.
            (700.0, vec![-150.0], 550.0, 550.0, vec![]),
            // The reader went up 12 as it came, or before it is told.
            (700.0, vec![200.0], 888.0, 900.0, vec![]),
            (700.0, vec![200.0], 688.0, 700.0, vec![200.0]),
            // The reader's own moves.
            (700.0, vec![], 740.0, 700.0, vec![]),
        ] {
            let mut on = moves.clone();
            assert_eq!(moved(last, y, &mut on), from, "{moves:?} to {y}");
            assert_eq!(on, left, "{moves:?} to {y}");
        }
        // Near the end, such a move down doesn't follow the end again: the
        // reader's own does.
        assert!(!follows(false, Some(900.0), 900.0, 950.0, false));
        assert!(follows(false, Some(700.0), 900.0, 950.0, false));
    }

    #[test]
    fn keys_toward_the_top_read_back_and_end_follows() {
        let plain = Modifiers::default();
        let with = |f: fn(&mut Modifiers)| {
            let mut m = Modifiers::default();
            f(&mut m);
            m
        };
        for key in ["PageUp", "Home", "ArrowUp"] {
            assert_eq!(scroll_key(key, plain), Some(KeyScroll::Back), "{key}");
        }
        assert_eq!(
            scroll_key("ArrowUp", with(|m| m.alt = true)),
            Some(KeyScroll::Back)
        );
        assert_eq!(
            scroll_key("ArrowUp", with(|m| m.cmd = true)),
            Some(KeyScroll::Back)
        );
        assert_eq!(
            scroll_key(" ", with(|m| m.shift = true)),
            Some(KeyScroll::Back)
        );
        assert_eq!(scroll_key("End", plain), Some(KeyScroll::End));
        assert_eq!(
            scroll_key("ArrowDown", with(|m| m.cmd = true)),
            Some(KeyScroll::End)
        );
        // Toward the end short of it, a shortcut, or typing: nothing.
        for key in ["PageDown", "ArrowDown", " ", "a", "Enter"] {
            assert_eq!(scroll_key(key, plain), None, "{key}");
        }
        assert_eq!(scroll_key("PageUp", with(|m| m.cmd = true)), None);
        assert_eq!(scroll_key("ArrowUp", with(|m| m.ctrl = true)), None);
    }

    #[test]
    fn the_end_follows_and_dragging_back_stops() {
        // At the end, or within two points of it, however it got there.
        assert!(follows(false, Some(100.0), 900.0, 900.0, true));
        assert!(follows(false, Some(100.0), 898.5, 900.0, false));
        // Shorter than the view: nothing to scroll, always at the end.
        assert!(follows(false, None, 0.0, 0.0, false));
        // Dragged back toward the top.
        assert!(!follows(true, Some(900.0), 880.0, 900.0, true));
        assert!(!follows(true, Some(900.0), 0.0, 900.0, true));
    }

    #[test]
    fn the_reply_growing_changes_nothing() {
        // The reply grew by 300 under a reader at 900: still following
        // until the scroll to the end, or still reading back.
        assert!(follows(true, Some(900.0), 900.0, 1200.0, false));
        assert!(!follows(false, Some(400.0), 400.0, 1200.0, false));
        // A view just made, at its top: as it was.
        assert!(follows(true, None, 0.0, 1200.0, false));
        assert!(!follows(false, None, 0.0, 1200.0, false));
    }

    #[test]
    fn the_view_going_up_on_its_own_keeps_following() {
        // A turn's working row went from under the end (40 points), and
        // a row of its buttons came: the view went up by itself.
        assert!(follows(true, Some(13302.0), 13262.0, 13302.0, false));
    }

    #[test]
    fn a_notch_gliding_up_from_the_end_reads_back() {
        // A line's glide, 10 points in 0.2 s, frame by frame at 60 Hz: the
        // wheel turned the following off as it began (`wheeled`). A slow
        // notch is a tenth of a line.
        for length in [1.0, 0.1] {
            let mut last = 900.0;
            for up in [0.14, 0.55, 1.25, 2.25, 3.55, 5.0, 6.45, 7.75, 9.45, 10.0] {
                let y = 900.0 - up * length;
                assert!(!follows(false, Some(last), y, 900.0, false), "to {y}");
                last = y;
            }
        }
        // What was under a reader near the end goes: they are at the end.
        assert!(follows(false, Some(900.0), 890.0, 890.0, false));
    }

    #[test]
    fn scrolling_down_short_of_the_end_still_reads_back() {
        assert!(!follows(false, Some(400.0), 700.0, 1200.0, true));
        assert!(!follows(false, Some(400.0), 1100.0, 1200.0, false));
    }

    #[test]
    fn scrolling_down_near_the_end_follows_again() {
        // Page Down got to where the end was; the reply had grown two
        // lines meanwhile (measured: 6506 of 6570).
        assert!(follows(false, Some(5800.0), 6506.0, 6570.0, false));
        // As a slow notch glides there too.
        assert!(follows(false, Some(6506.0), 6506.1, 6570.0, false));
        // Near the end without moving down (the reply grew under a reader
        // there), or moving up: as it was.
        assert!(!follows(false, Some(6506.0), 6506.0, 6570.0, false));
        assert!(!follows(true, Some(6540.0), 6506.0, 6570.0, true));
    }
}

/// The keys in a conversation stand-in, a scroll view wired as the AI
/// pane's, with a line arriving every 250 ms as a reply's pieces do (more
/// often, the driver's steps never see the window quiet).
#[cfg(test)]
mod screen_tests {
    use std::time::Duration;

    use nsh_core::geometry::size;
    use nsh_core::prelude::*;
    use nsh_engine::EngineConfig;
    use nsh_testing::{Headless, Screen};

    use super::{Follow, Kept};

    #[component]
    fn Lines() -> impl IntoElement {
        let follow = Follow::default();
        let count = signal(40usize);
        let _arriving = set_interval(Duration::from_millis(250), move || {
            count.update(|n| *n += 1);
            follow.scroll_to_end();
        });
        view()
            .size_full()
            .child(dynamic(move || {
                text(if follow.following.get() {
                    "following"
                } else {
                    "reading back"
                })
            }))
            .child(
                follow
                    .attach(scroll(), EdgeInsets::default)
                    .h(px(300.0))
                    .test_id("lines")
                    .child(view().test_id("items").child(each(
                        move || (0..count.get()).collect::<Vec<_>>(),
                        |n: &usize| *n,
                        |n, _| {
                            text(format!("Line {}", n.get_untracked()))
                                .h(px(20.0))
                                .into_element()
                        },
                    ))),
            )
    }

    /// A conversation whose last turn's steps hold a picture: 20 points of
    /// its name until it comes, each `comes` in another size. The turn `ends`
    /// and its steps fold; the reader opens them with `fold`.
    #[component]
    fn Steps() -> impl IntoElement {
        let follow = Follow::default();
        let (ended, open, tall) = (signal(false), signal(false), signal(20.0f32));
        let button = |id: &'static str| text(id).h(px(20.0)).test_id(id);
        let work = move || {
            let (ended, place) = (ended.get(), element_ref());
            follow.keep_place("work".into(), place, Kept::Work { ended });
            view()
                .element_ref(&place)
                .child(button("fold").on_press(move || {
                    follow.reader_opens();
                    open.update(|o| *o = !*o);
                }))
                .child(when(
                    move || !ended || open.get(),
                    move || {
                        let block = element_ref();
                        let kept = Kept::Picture { alone: true };
                        follow.keep_place("picture".into(), block, kept);
                        view().element_ref(&block).h(move || px(tall.get()))
                    },
                ))
        };
        follow.scroll_to_end();
        view()
            .size_full()
            .child(button("comes").on_press(move || tall.update(|t| *t += 100.0)))
            .child(button("ends").on_press(move || ended.set(true)))
            .child(button("latest").on_press(move || follow.follow_end()))
            .child(
                follow
                    .attach(scroll(), EdgeInsets::default)
                    .h(px(300.0))
                    .test_id("lines")
                    .child(
                        view()
                            .test_id("items")
                            .child(view().h(px(800.0)))
                            .child(dynamic(work))
                            .child(text("Done").h(px(20.0))),
                    ),
            )
    }

    /// A turn without steps: the row of its work, which goes as it ends, and
    /// comes back with the `next` press to say that it was stopped.
    #[component]
    fn NoSteps() -> impl IntoElement {
        const GAP: f32 = 8.0;
        let follow = Follow::default();
        let now = signal(0);
        let rows = move || match now.get() {
            0 => vec!["asked", "work", "answer"],
            1 => vec!["asked", "answer", "footer"],
            _ => vec!["asked", "work", "answer", "footer"],
        };
        let row = move |name: ReadSignal<&'static str>, _| {
            let name = name.get_untracked();
            let place = element_ref();
            if name == "work" {
                let ended = now.get_untracked() > 0;
                cleanup(move || follow.work_goes(name, GAP));
                follow.keep_place(name.into(), place, Kept::Work { ended });
            }
            let height = if name == "answer" { 900.0 } else { 28.0 };
            view().element_ref(&place).test_id(name).h(px(height))
        };
        follow.scroll_to_end();
        let next = move || now.update(|n| *n += 1);
        view()
            .size_full()
            .child(text("next").h(px(20.0)).test_id("next").on_press(next))
            .child(
                follow
                    .attach(scroll(), EdgeInsets::default)
                    .h(px(300.0))
                    .test_id("lines")
                    .child(view().test_id("items").gap(px(GAP)).child(each(
                        rows,
                        |name: &&str| *name,
                        row,
                    ))),
            )
    }

    /// A picture of 40 points above the text that is read, and 60 points of
    /// bars over the top of the view, as on Liquid Glass.
    #[component]
    fn UnderBars() -> impl IntoElement {
        let follow = Follow::default();
        let tall = signal(40.0f32);
        let bars = || EdgeInsets {
            top: px(60.0),
            ..EdgeInsets::default()
        };
        let picture = move || {
            let block = element_ref();
            let kept = Kept::Picture { alone: false };
            follow.keep_place("picture".into(), block, kept);
            view().element_ref(&block).h(move || px(tall.get()))
        };
        let come = move || tall.update(|t| *t += 100.0);
        view()
            .size_full()
            .child(text("comes").h(px(20.0)).test_id("comes").on_press(come))
            .child(
                follow
                    .attach(scroll(), bars)
                    .h(px(300.0))
                    .test_id("lines")
                    .child(
                        view()
                            .test_id("items")
                            .child(dynamic(picture))
                            .child(view().h(px(900.0)).test_id("read")),
                    ),
            )
    }

    /// What is read begins under the bars: a picture that is wholly behind
    /// them, though the view reaches there, is above it.
    #[test]
    fn what_is_read_stays_as_a_picture_behind_the_bars_comes() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<UnderBars>());
        config.viewport = size(px(400.0), px(500.0));
        let mut app = Headless::start(config).unwrap();
        let wait = Duration::from_secs(10);
        app.wait_for_within("id:read", wait).unwrap();
        // Down and back up a little: the reader reads back there.
        app.scroll("id:lines", px(90.0)).unwrap();
        app.scroll("id:lines", px(-40.0)).unwrap();
        let of = |app: &Headless, id: &str| {
            let laid = app.screen().layout(id).unwrap().unwrap();
            laid.bounds.origin.y.0
        };
        // The text begins under the bars, and the picture behind them.
        let (view, read) = (of(&app, "id:lines"), of(&app, "id:read"));
        assert!(read > view && read <= view + 60.0, "{read} in {view}");
        app.press("id:comes").unwrap();
        assert_eq!(of(&app, "id:read"), read, "as the picture comes");
    }

    /// Until 2026-12-31 what was read went up by the row and its gap.
    #[test]
    fn what_is_read_stays_as_the_row_of_the_work_goes_and_comes_back() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<NoSteps>());
        config.viewport = size(px(400.0), px(500.0));
        let mut app = Headless::start(config).unwrap();
        let wait = Duration::from_secs(10);
        app.wait_for_within("id:answer", wait).unwrap();
        app.wait_until("the end", wait, at_end).unwrap();
        app.scroll("id:lines", px(-200.0)).unwrap();
        let read = |app: &Headless| bottom(app.screen(), "id:answer");
        let at = read(&app);
        for (what, stands) in [("goes", false), ("comes back", true)] {
            app.press("id:next").unwrap();
            assert_eq!(app.screen().matches("id:work").unwrap(), stands, "{what}");
            assert_eq!(read(&app), at, "as the row {what}");
        }
    }

    /// What the reader opens stays under their pointer: a picture in it that
    /// comes later took the conversation to its end (2026-12-31). Until then,
    /// and after Latest, the end stays in view.
    #[test]
    fn what_the_reader_opens_stays_in_its_place_as_its_picture_comes() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Steps>());
        config.viewport = size(px(400.0), px(500.0));
        let mut app = Headless::start(config).unwrap();
        let wait = Duration::from_secs(10);
        app.wait_for_within("text:Done", wait).unwrap();
        // The turn runs, and its picture is taller than the view when it ends.
        for press in ["comes", "comes", "comes", "ends"] {
            app.press(&format!("id:{press}")).unwrap();
            app.wait_until(&format!("the end: {press}"), wait, at_end)
                .unwrap();
        }
        // Its file is drawn again in another size: where it was says nothing
        // any more.
        app.press("id:comes").unwrap();
        let fold = |app: &Headless| bottom(app.screen(), "id:fold");
        let at = fold(&app);
        app.press("id:fold").unwrap();
        assert_eq!(fold(&app), at, "as it opens, taller than it was");
        app.press("id:comes").unwrap();
        assert_eq!(fold(&app), at, "as its picture comes");
        for press in ["latest", "comes"] {
            app.press(&format!("id:{press}")).unwrap();
            app.wait_until(&format!("the end: {press}"), wait, at_end)
                .unwrap();
        }
    }

    fn bottom(s: &Screen, id: &str) -> f32 {
        let b = s.layout(id).unwrap().unwrap().bounds;
        b.origin.y.0 + b.size.height.0
    }

    fn at_end(s: &Screen) -> bool {
        (bottom(s, "id:items") - bottom(s, "id:lines")).abs() < 1.0
    }

    fn top(app: &Headless) -> f32 {
        app.screen()
            .layout("id:items")
            .unwrap()
            .unwrap()
            .bounds
            .origin
            .y
            .0
    }

    #[test]
    fn keys_toward_the_top_read_back_and_end_follows_again() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Lines>());
        // The headless screen hands a focused view its own key downs only
        // as Linux's does; the Mac's do it too (its `KeyDown`).
        config.environment.os = nsh_core::platform::Os::Linux;
        config.viewport = size(px(400.0), px(500.0));
        let mut app = Headless::start(config).unwrap();
        let wait = Duration::from_secs(10);
        app.wait_for_within("text:following", wait).unwrap();
        app.wait_until("the end", wait, at_end).unwrap();
        // Tab gives the conversation the keyboard: it is a stop.
        app.press_key("tab").unwrap();
        // Each key's own rule is `scroll_key`'s test; here, that the keys
        // reach the conversation and what it does with them.
        for (key, back) in [("pageup", "end"), ("cmd+up", "cmd+down")] {
            app.press_key(key).unwrap();
            app.wait_for_within("text:reading back", wait)
                .unwrap_or_else(|err| panic!("{key}: {err}"));
            // Lines go on arriving: what is read stays. A scroll to the end
            // asked for as a line came just before the key can land after
            // it and is put back, before the line after next.
            let more = |app: &mut Headless, what: &str| {
                let lines = bottom(app.screen(), "id:items");
                app.wait_until(&format!("{key}: {what}"), wait, |s| {
                    bottom(s, "id:items") > lines
                })
                .unwrap();
            };
            more(&mut app, "a line more");
            more(&mut app, "another line");
            let at = top(&app);
            more(&mut app, "a third line");
            assert_eq!(top(&app), at, "{key}: the lines moved");
            assert!(app.screen().shows("reading back"), "{key}");
            app.press_key(back).unwrap();
            app.wait_for_within("text:following", wait)
                .unwrap_or_else(|err| panic!("{back} after {key}: {err}"));
            app.wait_until(&format!("{back} after {key}: the end"), wait, at_end)
                .unwrap();
        }
        // Toward the end short of it, or typing: following as it was.
        for key in ["pagedown", "a"] {
            app.press_key(key).unwrap();
            assert!(app.screen().shows("following"), "{key}");
        }
    }
}
