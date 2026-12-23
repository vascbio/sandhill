//! The Signal tab's changed regions (phase 2 of
//! `docs/design/done/genome-browser-plan.md`, section 5): the list under the
//! tracks, biggest change first (Juanjose, Q943) or most certain first,
//! all, opened or closed; the region chosen in it, which the view goes to
//! and marks with a band; ↑ and ↓; the Changed regions row; and the
//! Guide's short table of the most changed regions.
//!
//! The daemon reads Find changed regions' table beside it and answers in
//! pages (`signal_changed`, `signal_changed_in`); the Mac keeps one block
//! of rows around those in sight, as the data explorer does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedStepId, SIGNAL_MAX_ROWS, SignalChange, SignalChangeFilter, SignalChangeOrder,
    SignalChangedPage, SignalChangedRegions,
};

use super::place::{self, Window};
use super::{Answered, SignalTab};
use crate::workbench::Workbench;

/// Rows asked for beyond those in sight, each way.
const PAD: u32 = 120;
/// The rows of the Guide's short table.
pub const TOP_ROWS: u32 = 5;
/// The list's height at first, and its least.
pub const LIST_HEIGHT: f64 = 240.0;
pub const LIST_LEAST: f64 = 120.0;

/// What the list knows of the step's table.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Listed {
    #[default]
    Idle,
    Reading,
    /// Find changed regions hasn't run.
    NotRun,
    Ready(Rc<Head>),
    Failed(String),
}

/// The comparison, its counts and the rows in the filter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub higher: String,
    pub lower: String,
    pub opened: u32,
    pub closed: u32,
    pub total: u32,
    /// The table's size and date: a change means the step ran again.
    pub stamp: (u64, i64),
    /// Opened and closed, or ChIP-seq's gained and lost.
    pub words: sandhill_proto::RegionWords,
}

impl Head {
    fn of(page: &SignalChangedPage) -> Head {
        Head {
            higher: page.higher.clone(),
            lower: page.lower.clone(),
            opened: page.opened,
            closed: page.closed,
            total: page.total,
            stamp: (page.size, page.mtime_ms),
            words: sandhill_proto::RegionWords { chip: page.chip },
        }
    }

    /// "R1881 against Vehicle · 18,904 opened · 5,412 closed", or for
    /// ChIP-seq "· 9,412 gained · 388 lost".
    pub fn said(&self) -> String {
        format!(
            "{} against {} · {} {} · {} {}",
            self.higher,
            self.lower,
            place::grouped(u64::from(self.opened)),
            self.words.up(),
            place::grouped(u64::from(self.closed)),
            self.words.down()
        )
    }
}

/// The rows kept: `rows[0]` is row `offset` of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub generation: u64,
    pub offset: u32,
    pub rows: Rc<Vec<SignalChange>>,
}

/// The region chosen, marked down every track.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub chromosome: String,
    pub start: u32,
    pub end: u32,
}

/// The Guide's short table: the project and the step's run it is of.
#[derive(Clone, Debug, PartialEq)]
pub struct Top {
    pub key: String,
    pub head: Head,
    pub rows: Rc<Vec<SignalChange>>,
}

/// The list's state, one per Signal tab.
pub struct Changes {
    pub listed: Signal<Listed>,
    pub filter: Signal<SignalChangeFilter>,
    pub order: Signal<SignalChangeOrder>,
    /// The row chosen, in the list as filtered and ordered now.
    pub picked: Signal<Option<u32>>,
    pub band: Signal<Option<Band>>,
    pub block: Signal<Option<Block>>,
    /// Bumped when the filter, the order or the table changes: answers
    /// for an earlier list are dropped.
    generation: Cell<u64>,
    asked: RefCell<Option<(u64, u32, u32)>>,
    /// A row to go to once the block holding it comes.
    go_after: Cell<Option<(u64, u32)>>,
    /// A region the Guide asked for before the list or tracks were ready.
    find: RefCell<Option<String>>,
    pub bars: Signal<Option<Answered<SignalChangedRegions>>>,
    bars_asked: RefCell<Option<(String, f64, f64, f64)>>,
    /// The list's height, dragged at its top edge.
    pub height: Signal<f64>,
    /// The list's table has the keyboard (a press on a row gives it), and
    /// the focus is in the table's box: the window's focus doesn't tell the
    /// table when an input takes the keyboard after a press on a row.
    pub table_keys: Signal<bool>,
    pub in_table: Signal<bool>,
    pub grid: ComponentRef<nsh_base::DataTable>,
    /// The Guide's short table, and the step's run last seen.
    pub top: Signal<Option<Top>>,
    top_asked: RefCell<Option<String>>,
    step_key: RefCell<Option<String>>,
}

impl Default for Changes {
    fn default() -> Self {
        Changes {
            listed: signal(Listed::Idle),
            filter: signal(SignalChangeFilter::All),
            order: signal(SignalChangeOrder::Biggest),
            picked: signal(None),
            band: signal(None),
            block: signal(None),
            generation: Cell::new(0),
            asked: RefCell::default(),
            go_after: Cell::new(None),
            find: RefCell::default(),
            bars: signal(None),
            bars_asked: RefCell::default(),
            height: signal(LIST_HEIGHT),
            table_keys: signal(false),
            in_table: signal(false),
            grid: component_ref(),
            top: signal(None),
            top_asked: RefCell::default(),
            step_key: RefCell::default(),
        }
    }
}

impl Changes {
    /// Forgets the list of another project (the Guide's table is keyed by
    /// project and stays).
    pub(super) fn reset(&self) {
        self.generation.set(self.generation.get() + 1);
        batch(|| {
            self.listed.set(Listed::Idle);
            self.picked.set(None);
            self.band.set(None);
            self.block.set(None);
            self.bars.set(None);
        });
        *self.asked.borrow_mut() = None;
        *self.bars_asked.borrow_mut() = None;
        *self.find.borrow_mut() = None;
        self.go_after.set(None);
    }

    /// A region asked for from the Guide is being looked for.
    pub fn finding(&self) -> bool {
        self.find.borrow().is_some()
    }

    /// The list's head, once read (tracked).
    pub fn head(&self) -> Option<Rc<Head>> {
        match self.listed.get() {
            Listed::Ready(head) => Some(head),
            _ => None,
        }
    }

    fn head_untracked(&self) -> Option<Rc<Head>> {
        match self.listed.get_untracked() {
            Listed::Ready(head) => Some(head),
            _ => None,
        }
    }

    /// Row `at` of the list, when kept.
    pub fn row(&self, at: u32) -> Option<SignalChange> {
        self.block.with_untracked(|block| {
            let block = block.as_ref()?;
            (block.generation == self.generation.get())
                .then(|| at.checked_sub(block.offset))
                .flatten()
                .and_then(|i| block.rows.get(i as usize).cloned())
        })
    }
}

/// The row ↑ (`by` −1) or ↓ (+1) goes to from `picked` in a list of
/// `total`: the first when none is chosen, none past either end.
pub fn next_row(picked: Option<u32>, by: i64, total: u32) -> Option<u32> {
    if total == 0 {
        return None;
    }
    let next = match picked {
        None => 0,
        Some(at) => (i64::from(at) + by).clamp(0, i64::from(total) - 1) as u32,
    };
    (picked != Some(next)).then_some(next)
}

/// A key for Find changed regions' last run in the analysis in front:
/// changes when the step runs again (tracked).
pub fn step_key(wb: &Workbench) -> Option<String> {
    wb.with_quick(|q| {
        let analysis = q.analysis.as_ref()?;
        if !crate::quick::guided::atac_steps::is_atac(analysis) {
            return None;
        }
        let step = analysis
            .steps
            .iter()
            .find(|s| s.id == GuidedStepId::Changed)?;
        Some(format!(
            "{:?}|{:?}|{:?}|{}",
            step.status, step.outputs, step.last_run_ms, step.facts["comparisons"]
        ))
    })
    .flatten()
}

impl SignalTab {
    fn changes(&self) -> &Changes {
        &self.0.changes
    }

    fn project_untracked(&self) -> Option<String> {
        self.0.project.borrow().clone()
    }

    /// Reads the list from its start in the filter and order chosen,
    /// dropping the rows kept for another.
    pub fn load_list(&self, wb: &Workbench) {
        let c = self.changes();
        let (Some(daemon), Some(project)) = (wb.daemon(), self.project_untracked()) else {
            return;
        };
        let generation = c.generation.get() + 1;
        c.generation.set(generation);
        *c.asked.borrow_mut() = Some((generation, 0, PAD * 2));
        if !matches!(c.listed.get_untracked(), Listed::Ready(_)) {
            c.listed.set(Listed::Reading);
        }
        let find = c.find.borrow().clone();
        let call = daemon.call::<SignalChangedPage>(Call::SignalChanged {
            project,
            filter: c.filter.get_untracked(),
            order: c.order.get_untracked(),
            offset: 0,
            limit: PAD * 2,
            find: find.clone(),
        });
        let (tab, wb) = (self.clone(), wb.clone());
        wb.clone().task(async move {
            let answer = call.await;
            let c = tab.changes();
            if c.generation.get() != generation {
                return;
            }
            match answer {
                Ok(page) if !page.ran => {
                    batch(|| {
                        c.listed.set(Listed::NotRun);
                        c.block.set(None);
                    });
                }
                Ok(page) => {
                    let head = Head::of(&page);
                    // Another run of the step: what was chosen is gone.
                    let before = c.head_untracked();
                    if before.is_some_and(|b| b.stamp != head.stamp) {
                        c.picked.set(None);
                        c.band.set(None);
                    }
                    batch(|| {
                        c.listed.set(Listed::Ready(Rc::new(head)));
                        c.block.set(Some(Block {
                            generation,
                            offset: page.offset,
                            rows: Rc::new(page.rows),
                        }));
                    });
                    if find.is_some() {
                        tab.found(&wb, find, page.found);
                    }
                }
                Err(error) => c.listed.set(Listed::Failed(format!("{error:#}"))),
            }
        });
    }

    /// The rows `start..end` are in sight: asks for a block around them
    /// unless the one kept holds them.
    pub fn want_rows(&self, wb: &Workbench, start: u32, end: u32) {
        let c = self.changes();
        let Some(head) = c.head_untracked() else {
            return;
        };
        let generation = c.generation.get();
        let end = end.min(head.total);
        let covered = c.block.with_untracked(|block| {
            block.as_ref().is_some_and(|b| {
                b.generation == generation
                    && b.offset <= start
                    && b.offset as usize + b.rows.len() >= end as usize
            })
        });
        let asked = c
            .asked
            .borrow()
            .is_some_and(|(g, s, e)| g == generation && s <= start && e >= end);
        if covered || asked || start >= head.total {
            return;
        }
        self.ask_block(wb, start.saturating_sub(PAD), end + PAD);
    }

    fn ask_block(&self, wb: &Workbench, from: u32, to: u32) {
        let c = self.changes();
        let (Some(daemon), Some(project)) = (wb.daemon(), self.project_untracked()) else {
            return;
        };
        let generation = c.generation.get();
        let limit = (to - from).min(SIGNAL_MAX_ROWS);
        *c.asked.borrow_mut() = Some((generation, from, from + limit));
        let call = daemon.call::<SignalChangedPage>(Call::SignalChanged {
            project,
            filter: c.filter.get_untracked(),
            order: c.order.get_untracked(),
            offset: from,
            limit,
            find: None,
        });
        let (tab, wb) = (self.clone(), wb.clone());
        wb.clone().task(async move {
            let answer = call.await;
            let c = tab.changes();
            if c.generation.get() != generation {
                return;
            }
            let Ok(page) = answer else {
                *c.asked.borrow_mut() = None;
                return;
            };
            // The step ran again since the list was read: read it afresh.
            if c.head_untracked()
                .is_some_and(|h| h.stamp != (page.size, page.mtime_ms))
            {
                tab.load_list(&wb);
                return;
            }
            c.block.set(Some(Block {
                generation,
                offset: page.offset,
                rows: Rc::new(page.rows),
            }));
            if let Some((g, at)) = c.go_after.get()
                && g == generation
                && let Some(row) = c.row(at)
            {
                c.go_after.set(None);
                tab.go_to_change(&row);
            }
        });
    }

    /// Chooses row `at`: the view goes to its region, with the band on
    /// it, and the list shows the row, staying where it is if it does.
    pub fn pick(&self, wb: &Workbench, at: u32) {
        let c = self.changes();
        let Some(head) = c.head_untracked() else {
            return;
        };
        if at >= head.total {
            return;
        }
        c.picked.set(Some(at));
        if let Some(api) = c.grid.api::<nsh_base::DataTableApi>() {
            api.reveal_row(at);
        }
        match c.row(at) {
            Some(row) => self.go_to_change(&row),
            None => {
                c.go_after.set(Some((c.generation.get(), at)));
                self.ask_block(wb, at.saturating_sub(PAD), at + PAD);
            }
        }
    }

    /// ↑ (−1) and ↓ (+1): the row before or after the one chosen; the
    /// first when none is.
    pub fn step(&self, wb: &Workbench, by: i64) {
        let c = self.changes();
        let Some(head) = c.head_untracked() else {
            return;
        };
        if let Some(next) = next_row(c.picked.get_untracked(), by, head.total) {
            self.pick(wb, next);
        }
    }

    /// Shows a changed region in the middle with room on both sides, and
    /// marks it.
    pub fn go_to_change(&self, row: &SignalChange) {
        let Some(length) = self.length_of(&row.chromosome) else {
            return;
        };
        self.changes().band.set(Some(Band {
            chromosome: row.chromosome.clone(),
            start: row.start,
            end: row.end,
        }));
        self.go(place::around_region(
            &row.chromosome,
            row.start,
            row.end,
            length,
        ));
    }

    /// All, Opened or Closed: the list from its start; the band stays.
    pub fn set_filter(&self, wb: &Workbench, filter: SignalChangeFilter) {
        let c = self.changes();
        if c.filter.get_untracked() == filter {
            return;
        }
        batch(|| {
            c.filter.set(filter);
            c.picked.set(None);
        });
        self.load_list(wb);
    }

    /// Biggest change first, or most certain first.
    pub fn set_order(&self, wb: &Workbench, order: SignalChangeOrder) {
        let c = self.changes();
        if c.order.get_untracked() == order {
            return;
        }
        batch(|| {
            c.order.set(order);
            c.picked.set(None);
        });
        self.load_list(wb);
    }

    /// Shows the region whose id is `id` (a row of the Guide's table):
    /// found in the list as filtered now, or in All when the filter hides
    /// it.
    pub fn find_region(&self, wb: &Workbench, id: String) {
        let c = self.changes();
        *c.find.borrow_mut() = Some(id);
        if self.description_untracked().is_some() {
            self.load_list(wb);
        }
        // Otherwise the list is read once the tracks are described.
    }

    /// The answer to a region asked for: chosen when in the list, else
    /// looked for again in All.
    fn found(&self, wb: &Workbench, find: Option<String>, at: Option<u32>) {
        let c = self.changes();
        match at {
            Some(at) => {
                *c.find.borrow_mut() = None;
                self.pick(wb, at);
            }
            None if c.filter.get_untracked() != SignalChangeFilter::All => {
                *c.find.borrow_mut() = find;
                c.filter.set(SignalChangeFilter::All);
                c.picked.set(None);
                self.load_list(wb);
            }
            None => {
                *c.find.borrow_mut() = None;
                // Not in the table: the usual first place.
                if self.0.window.get_untracked().is_none() {
                    self.first_place(wb);
                }
            }
        }
    }

    /// Asks for the changed regions of the view and a screen on each
    /// side, unless the last answer covers it.
    pub(super) fn want_bars(&self, wb: &Workbench, w: &Window, from: f64, to: f64) {
        let c = self.changes();
        if !matches!(c.listed.get_untracked(), Listed::Ready(_)) {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), self.project_untracked()) else {
            return;
        };
        let covered = c
            .bars
            .with_untracked(|b| b.as_ref().is_some_and(|b| b.covers(w, true)));
        let same_ask = c
            .bars_asked
            .borrow()
            .clone()
            .is_some_and(|(ch, s, e, width)| {
                ch == w.chromosome
                    && s <= w.start
                    && e >= w.end()
                    && (w.width / width).log2().abs() < 1.0
            });
        if covered || same_ask {
            return;
        }
        *c.bars_asked.borrow_mut() = Some((w.chromosome.clone(), from, to, w.width));
        let points = self.0.area.get_untracked().0.max(100.0);
        let columns = ((to - from) / w.width * points).clamp(1.0, 30_000.0) as u32;
        let call = daemon.call::<SignalChangedRegions>(Call::SignalChangedIn {
            project,
            chromosome: w.chromosome.clone(),
            start: from as u32,
            end: to as u32,
            columns,
        });
        let (tab, chromosome, width) = (self.clone(), w.chromosome.clone(), w.width);
        wb.task(async move {
            let c = tab.changes();
            match call.await {
                Ok(found) => c.bars.set(Some(Answered {
                    chromosome,
                    start: from,
                    end: to,
                    width,
                    value: Rc::new(found),
                })),
                Err(_) => *c.bars_asked.borrow_mut() = None,
            }
        });
    }

    /// The changed regions in view to draw (tracked).
    pub fn bars_in_view(&self, w: &Window) -> Vec<sandhill_proto::SignalChangedBar> {
        self.changes().bars.with(|b| {
            b.as_ref()
                .filter(|b| b.chromosome == w.chromosome)
                .map(|b| {
                    b.value
                        .regions
                        .iter()
                        .filter(|r| f64::from(r.end) > w.start && f64::from(r.start) < w.end())
                        .copied()
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    /// Find changed regions ran again (or for the first time): the list
    /// and the Changed regions row follow, if the tab has read them.
    pub(super) fn step_ran(&self, wb: &Workbench, key: Option<String>) {
        let c = self.changes();
        let before = c.step_key.replace(key.clone());
        if before == key || before.is_none() {
            return;
        }
        *c.bars_asked.borrow_mut() = None;
        c.bars.set(None);
        if !matches!(c.listed.get_untracked(), Listed::Idle) {
            self.load_list(wb);
        }
    }

    /// Reads the Guide's short table for the analysis in front, once per
    /// run of the step.
    pub(super) fn want_top(&self, wb: &Workbench, project: Option<String>, key: Option<String>) {
        let c = self.changes();
        let (Some(project), Some(key)) = (project, key) else {
            return;
        };
        let key = format!("{project}|{key}");
        if c.top_asked.borrow().as_deref() == Some(key.as_str()) {
            return;
        }
        let Some(daemon) = wb.daemon() else {
            return;
        };
        *c.top_asked.borrow_mut() = Some(key.clone());
        let call = daemon.call::<SignalChangedPage>(Call::SignalChanged {
            project,
            filter: SignalChangeFilter::All,
            order: SignalChangeOrder::Biggest,
            offset: 0,
            limit: TOP_ROWS,
            find: None,
        });
        let tab = self.clone();
        wb.task(async move {
            let c = tab.changes();
            match call.await {
                Ok(page) if page.ran => c.top.set(Some(Top {
                    key,
                    head: Head::of(&page),
                    rows: Rc::new(page.rows),
                })),
                Ok(_) => c.top.set(None),
                Err(_) => *c.top_asked.borrow_mut() = None,
            }
        });
    }
}

impl Workbench {
    /// The Guide's short table for the analysis in front, when read
    /// (tracked).
    pub fn signal_top(&self) -> Option<Top> {
        let project = self.project_path()?;
        let key = step_key(self)?;
        let wanted = format!("{project}|{key}");
        self.signal
            .0
            .changes
            .top
            .get()
            .filter(|top| top.key == wanted)
    }

    /// Opens the Signal at a changed region (a row of the Guide's short
    /// table) and chooses it in the list.
    pub fn show_signal_region(&self, id: String) {
        self.show_signal(None);
        self.signal.find_region(self, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_step_one_row_and_stop_at_the_ends() {
        assert_eq!(next_row(None, 1, 62_309), Some(0));
        assert_eq!(next_row(None, -1, 62_309), Some(0));
        assert_eq!(next_row(Some(4), 1, 62_309), Some(5));
        assert_eq!(next_row(Some(4), -1, 62_309), Some(3));
        assert_eq!(next_row(Some(0), -1, 62_309), None);
        assert_eq!(next_row(Some(62_308), 1, 62_309), None);
        assert_eq!(next_row(None, 1, 0), None);
    }

    #[test]
    fn the_footer_says_the_comparison_and_its_counts() {
        let head = Head {
            higher: "R1881".into(),
            lower: "Vehicle".into(),
            opened: 55_400,
            closed: 6_909,
            total: 62_309,
            stamp: (0, 0),
            words: sandhill_proto::RegionWords::default(),
        };
        assert_eq!(
            head.said(),
            "R1881 against Vehicle · 55,400 opened · 6,909 closed"
        );
        // ChIP-seq's peaks, as the drawing `signal` says them.
        let chip = Head {
            opened: 9_412,
            closed: 388,
            words: sandhill_proto::RegionWords { chip: true },
            ..head
        };
        assert_eq!(
            chip.said(),
            "R1881 against Vehicle · 9,412 gained · 388 lost"
        );
    }
}
