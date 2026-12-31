//! The open conversation follows what the agent writes only while it is
//! at its end (Juanjose, 2026-12-15: "AI面板输出时会一直跳到最下面，滚动到上面的
//! 内容时，自动跳到最底部，没有办法一边看输出，一边让ai工作"). The reader's own
//! scrolling toward its top (the wheel or touchpad, the scroll bar
//! dragged, Page Up, Up or Home with the keyboard in it) keeps the place
//! read while the reply grows and shows Latest; Latest, End, scrolling
//! back down to the end, the user's own message and opening a
//! conversation follow the end again.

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
            if was.replace(Some(now)).is_some_and(|was| was != now) {
                f.scroll_to_end();
            }
        });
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
        let (scroll, following, asked) = (self.scroll, self.following, self.end_asked);
        self.owner.run(|| {
            request_animation_frame(move |_| {
                if following.get_untracked() {
                    scroll.scroll_to_end(false);
                    asked.set(true);
                }
            })
        });
    }

    /// The open conversation goes to its end and follows it again: Latest,
    /// the user's own message, opening a conversation.
    pub(crate) fn follow_end(&self) {
        self.held.set(false);
        self.following.set(true);
        self.scroll_to_end();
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
        let last = self.scrolled_to.get_untracked().map(|(y, _)| y);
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
    }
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
    use super::{KeyScroll, follows, landed_late, scroll_key};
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

    use super::Follow;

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
