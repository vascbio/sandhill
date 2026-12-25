//! Which web pages of a Quarto page are alive: a web page or an HTML widget
//! under its chunk runs in a WebKit process of its own, which holds what
//! the reader turned, zoomed or filtered in it and tens of megabytes. One
//! starts once it has been in view for a moment. Once it has loaded and
//! settled there ([`SETTLE`]) it stays, also while it is out of view, in a fold or under a
//! folded result (its block is kept made:
//! [`nsh_base::EditorBlock::keep`]). Past [`MOST`] of them one out of view
//! is let go, the longest unseen first, and those the reader pressed in only
//! once no other is left. One let go starts again when it comes back into
//! view (`docs/design/done/quarto-page-plan.md`, phase 4).

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

/// How many web pages are alive at once, as long as no more are in view.
pub const MOST: usize = 6;

/// How long a page's block is in view before its page starts, so that
/// scrolling past many starts none.
pub(super) const REST: Duration = Duration::from_millis(150);

/// How long a page is in view, since it last loaded, before it is kept out
/// of view. One that has not loaded is never kept: it would load where nobody
/// sees it, in a place that one the reader looked at may need. In one trial three pages left within 0.4
/// seconds of loading never drew again (2026-12-25; it could not be brought
/// about again, and why is not known). One left sooner than this starts
/// afresh: the reader has done nothing in it.
pub(super) const SETTLE: Duration = Duration::from_secs(1);

/// How far a page has come. In the order they are let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// Not loaded yet, or just now: not kept out of view.
    New,
    Settled,
    /// The reader pressed in it: it may have been turned or filtered.
    Used,
}

/// A web page that is alive.
#[derive(Clone, Debug, PartialEq)]
struct Alive {
    /// The block it is in.
    block: SharedString,
    /// Names it among all there were: a chunk run again has another page in
    /// the same block.
    uid: u64,
    stage: Stage,
    /// How often it has loaded.
    loads: u32,
}

/// The pages of `alive`, the longest unseen first, to let go: never one in
/// view; else those that are new, and as many more as leave `most`, those
/// used last.
fn to_let_go(alive: &[Alive], in_view: &HashSet<SharedString>, most: usize) -> Vec<u64> {
    let away = |stage: Stage| {
        let away = alive.iter().filter(|page| !in_view.contains(&page.block));
        away.filter(move |page| page.stage == stage)
            .map(|page| page.uid)
    };
    let mut gone: Vec<u64> = away(Stage::New).collect();
    let over = alive.len().saturating_sub(most + gone.len());
    gone.extend(away(Stage::Settled).chain(away(Stage::Used)).take(over));
    gone
}

/// The web pages of a Quarto page, kept with the page.
#[derive(Clone)]
pub struct Live {
    /// Those alive, the longest unseen first.
    alive: Signal<Vec<Alive>>,
    /// The blocks they are in.
    blocks: Memo<HashSet<SharedString>>,
    /// The blocks on screen.
    in_view: Signal<HashSet<SharedString>>,
    next: Rc<Cell<u64>>,
}

impl Live {
    pub(super) fn new() -> Live {
        let alive = signal(Vec::new());
        Live {
            alive,
            blocks: computed(move || {
                alive.with(|alive: &Vec<Alive>| alive.iter().map(|p| p.block.clone()).collect())
            }),
            in_view: signal(HashSet::new()),
            next: Rc::default(),
        }
    }

    /// The blocks whose page is alive, tracked: they stay made.
    pub(super) fn blocks(&self) -> HashSet<SharedString> {
        self.blocks.get()
    }

    /// Whether the page `uid` is alive, tracked.
    pub(super) fn has(&self, uid: u64) -> bool {
        self.alive.with(|alive| alive.iter().any(|p| p.uid == uid))
    }

    /// Whether `block` is on screen, tracked.
    pub(super) fn is_in_view(&self, block: &SharedString) -> bool {
        self.in_view.with(|blocks| blocks.contains(block))
    }

    /// The page in `block` starts; its name among all there were.
    pub(super) fn starts(&self, block: SharedString) -> u64 {
        let uid = self.next.get();
        self.next.set(uid + 1);
        let page = Alive {
            block,
            uid,
            stage: Stage::New,
            loads: 0,
        };
        self.change(|alive| alive.push(page));
        uid
    }

    /// The page `uid` is gone: its chunk ran again or was deleted, or it
    /// could not be shown.
    pub(super) fn ended(&self, uid: u64) {
        self.change(|alive| alive.retain(|page| page.uid != uid));
    }

    /// How often the page `uid` has loaded, tracked.
    pub(super) fn loads(&self, uid: u64) -> u32 {
        let of = |alive: &Vec<Alive>| alive.iter().find(|p| p.uid == uid).map(|p| p.loads);
        self.alive.with(of).unwrap_or_default()
    }

    /// The page `uid` loaded: it has to settle (again).
    pub(super) fn loaded(&self, uid: u64) {
        self.comes(uid, |page| {
            page.loads += 1;
            if page.stage == Stage::Settled {
                page.stage = Stage::New;
            }
        });
    }

    /// Every page in view that has not loaded has now: for the check aid, as
    /// a test's driver runs no WebKit to say so.
    pub(super) fn all_loaded(&self) {
        let alive = self.alive.get_untracked();
        let waits = |page: &&Alive| {
            page.loads == 0 && self.in_view.with_untracked(|v| v.contains(&page.block))
        };
        for page in alive.iter().filter(waits) {
            self.loaded(page.uid);
        }
    }

    /// How many are alive and have not settled: for the check aid.
    pub(super) fn unsettled(&self) -> usize {
        let new = |alive: &Vec<Alive>| alive.iter().filter(|p| p.stage == Stage::New).count();
        self.alive.with_untracked(new)
    }

    /// The page `uid` was in view for [`SETTLE`] after it loaded.
    pub(super) fn settled(&self, uid: u64) {
        self.comes(uid, |page| page.stage = page.stage.max(Stage::Settled));
    }

    /// The reader pressed in the page `uid`.
    pub(super) fn used(&self, uid: u64) {
        self.comes(uid, |page| page.stage = Stage::Used);
    }

    fn comes(&self, uid: u64, change: impl Fn(&mut Alive)) {
        self.change(|alive| {
            if let Some(page) = alive.iter_mut().find(|page| page.uid == uid) {
                change(page);
            }
        });
    }

    /// The blocks on screen are `blocks` now.
    pub(super) fn sees(&self, blocks: Vec<SharedString>) {
        batch(|| {
            self.in_view.set(blocks.into_iter().collect());
            self.change(|_| ());
        });
    }

    /// Changes which are alive, puts those in view last, and lets go of
    /// those that are new and out of view or past [`MOST`].
    fn change(&self, change: impl FnOnce(&mut Vec<Alive>)) {
        let before = self.alive.get_untracked();
        let mut alive = before.clone();
        change(&mut alive);
        self.in_view.with_untracked(|in_view| {
            alive.sort_by_key(|page| in_view.contains(&page.block));
            let gone = to_let_go(&alive, in_view, MOST);
            alive.retain(|page| !gone.contains(&page.uid));
        });
        if alive != before {
            self.alive.set(alive);
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    use Stage::{New, Settled, Used};

    fn page(uid: u64, stage: Stage) -> Alive {
        let block = format!("{uid}/out/0").into();
        Alive {
            block,
            uid,
            stage,
            loads: 1,
        }
    }

    #[test]
    fn the_longest_unseen_goes_first_and_a_used_one_last() {
        let alive = [
            page(1, Used),
            page(2, Settled),
            page(3, Settled),
            page(4, Settled),
        ];
        let in_view = HashSet::from([alive[1].block.clone()]);
        assert!(to_let_go(&alive, &in_view, 4).is_empty());
        assert_eq!(to_let_go(&alive, &in_view, 3), [3]);
        assert_eq!(to_let_go(&alive, &in_view, 1), [3, 4, 1]);
        // One in view stays, however many there are.
        assert_eq!(to_let_go(&alive, &in_view, 0), [3, 4, 1]);
    }

    #[test]
    fn a_new_page_out_of_view_goes_at_once() {
        let mut alive = vec![page(1, Settled), page(2, New), page(3, New)];
        let in_view = HashSet::from([alive[1].block.clone()]);
        assert_eq!(to_let_go(&alive, &in_view, 6), [3]);
        // It makes room for another.
        assert_eq!(to_let_go(&alive, &in_view, 2), [3]);
        assert_eq!(to_let_go(&alive, &in_view, 1), [3, 1]);
        alive[2].stage = Used;
        assert!(to_let_go(&alive, &in_view, 6).is_empty());
    }

    proptest! {
        /// Whatever is alive, seen and used: one in view is never let go;
        /// every new one out of view is; of the rest no more are left than
        /// `most`, or than are in view, and none goes needlessly; and one
        /// goes before another only if it is at an earlier stage, or longer
        /// unseen at the same.
        #[test]
        fn pages_are_let_go_by_the_rule(
            pages in proptest::collection::vec(
                (prop_oneof![Just(New), Just(Settled), Just(Used)], any::<bool>()),
                0..20,
            ),
            most in 0usize..12,
        ) {
            let alive: Vec<Alive> = pages
                .iter()
                .enumerate()
                .map(|(n, (stage, _))| page(n as u64, *stage))
                .collect();
            let in_view: HashSet<SharedString> = pages
                .iter()
                .zip(&alive)
                .filter(|((_, seen), _)| *seen)
                .map(|(_, page)| page.block.clone())
                .collect();
            let gone = to_let_go(&alive, &in_view, most);
            let left = alive.len() - gone.len();
            prop_assert!(gone.iter().all(|uid| !pages[*uid as usize].1));
            let new = pages.iter().filter(|page| **page == (New, false)).count();
            prop_assert_eq!(left, (alive.len() - new).min(most.max(in_view.len())));
            let rank = |uid: &u64| (pages[*uid as usize].0, *uid);
            prop_assert!(gone.is_sorted_by_key(rank));
            let last = gone.last().map(rank);
            let stays = alive.iter().filter(|p| !gone.contains(&p.uid) && !pages[p.uid as usize].1);
            for page in stays {
                prop_assert!(page.stage != New);
                prop_assert!(last.is_none_or(|last| last < rank(&page.uid)));
            }
        }
    }
}
