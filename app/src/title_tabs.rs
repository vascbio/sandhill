//! The project in front's tabs in the title bar, kept inside the middle
//! column (Juanjose, 2026-12-16: "中间栏的标题栏如果打开胶囊过多不能超过
//! 中间栏和右边栏的分界线，所有胶囊保持在中间栏内").
//!
//! The capsules' room ends at the line between the middle and right
//! columns (`window::title_bar`). The project's tabs (the Guide, the
//! Signal, the Pipeline map, the open files and a Git diff) show at their
//! own width while they all fit there; when they don't, they fold into one
//! tab that names the one in front, with a chevron, whose list has every
//! tab with its ×. They come back as soon as they fit with room left over
//! (Q1547, `folds`): where the folded tab is the wider, a few points
//! later than the open tabs alone would need. This is the
//! Terminal's rule (Juanjose, 2026-12-14, Q1356,
//! `docs/design/terminal-redesign-plan.md`): names don't shorten step by
//! step, and a name is at most [`look::TITLE_TAB_MAX`] wide. Short of room
//! even then, the other projects' names give way first, then the folded
//! tab's and the project's own; the `+` and Restricted never do.

use nsh_core::geometry::Points;
use nsh_core::prelude::*;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::workbench::Workbench;

/// The title bar's tabs of one project: what they need, what room they
/// have, and whether they are folded.
#[derive(Clone, Copy)]
pub struct TitleTabs {
    /// The width the folding tab or the tabs take, as laid out.
    width: Signal<f32>,
    /// The room left over after the `+` (`shell::project_capsules`).
    pub(crate) free: Signal<f32>,
    /// Folded into one tab.
    pub(crate) folded: Signal<bool>,
    /// The folded tab's list, open.
    pub(crate) list: Signal<bool>,
}

impl TitleTabs {
    pub fn new() -> Self {
        Self {
            width: signal(0.0),
            free: signal(0.0),
            folded: signal(false),
            list: signal(false),
        }
    }

    /// The check aid's line: folded or not, the points the tabs need at
    /// their own width and the room they have.
    pub fn check(&self, wb: &Workbench) -> String {
        let need = untracked(|| need(&entries(wb)));
        format!(
            "title tabs: {} · need {need:.1} · room {:.1}",
            if self.folded.get_untracked() {
                "folded"
            } else {
                "tabs"
            },
            self.width.get_untracked() + self.free.get_untracked()
        )
    }
}

impl Default for TitleTabs {
    fn default() -> Self {
        Self::new()
    }
}

/// How far the tabs give way when the bar is short of room: before
/// anything else, so they fold rather than push the `+` and the other
/// projects past the line.
const GIVE_WAY_FIRST: f32 = 1_000_000.0;
/// The other projects' capsules give way next (`shell::project_capsule`).
pub const OTHERS_GIVE_WAY: f32 = 1_000.0;

/// One of the project's tabs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Kind {
    Guide,
    Signal,
    Map,
    File(String),
    Diff,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    kind: Kind,
    label: String,
    /// A file's picture (`icons::file_icon`), else an icon's name.
    picture: Option<String>,
    icon: &'static str,
    /// In front (the editor shows it).
    front: bool,
    /// Unsaved changes.
    dirty: bool,
    /// Its × follows its name in the bar.
    trailing: bool,
    /// It can be closed.
    closable: bool,
}

impl Entry {
    /// A short name for test ids: `guide`, `signal`, `pipeline-map`,
    /// `diff`, or `file-` and the file's path in the project.
    fn key(&self) -> String {
        match &self.kind {
            Kind::Guide => "guide".into(),
            Kind::Signal => "signal".into(),
            Kind::Map => "pipeline-map".into(),
            Kind::File(rel) => format!("file-{rel}"),
            Kind::Diff => "diff".into(),
        }
    }
}

/// The project's tabs in the bar's order (tracked): the Guide, the Signal,
/// the Pipeline map, the open files, a Git diff (`window::tabs_row`).
pub(crate) fn entries(wb: &Workbench) -> Vec<Entry> {
    let mut out = Vec::new();
    if wb.guide_tab_visible() {
        out.push(Entry {
            kind: Kind::Guide,
            label: "Guide".into(),
            picture: None,
            icon: "skill",
            front: wb.guide_active(),
            dirty: false,
            trailing: false,
            closable: false,
        });
    }
    let signal = wb.signal.inner();
    if signal.open.get() {
        out.push(Entry {
            kind: Kind::Signal,
            label: "Signal".into(),
            picture: None,
            icon: "signal",
            front: signal.shown.get(),
            dirty: false,
            trailing: true,
            closable: true,
        });
    }
    let map = wb.pipeline_map;
    if map.open.get() {
        out.push(Entry {
            kind: Kind::Map,
            label: "Pipeline map".into(),
            picture: None,
            icon: "pipeline.map",
            front: map.shown.get(),
            dirty: false,
            trailing: true,
            closable: true,
        });
    }
    let diff_shown = wb.git.diff_shown.get();
    let others = diff_shown || wb.guide.selected.get() || signal.shown.get() || map.shown.get();
    let shown = wb.open_file.get();
    for rel in wb.tabs.get() {
        let is_shown = shown.as_deref() == Some(rel.as_str());
        let dirty = if is_shown {
            wb.dirty.get()
        } else {
            wb.parked_dirty.with(|d| d.contains(&rel))
        };
        let front = is_shown && !others;
        let mut label = crate::window::file_tab_label(wb, &rel);
        if crate::quick::guided::ai_work::notebook_stale(wb, &rel) {
            label.push_str(" · Out of date");
        }
        out.push(Entry {
            label,
            picture: Some(crate::icons::file_icon(&rel)),
            icon: "",
            front,
            dirty,
            trailing: front || dirty,
            closable: true,
            kind: Kind::File(rel),
        });
    }
    if let Some(title) = crate::panes::git::diff::tab_title(wb) {
        out.push(Entry {
            kind: Kind::Diff,
            label: title,
            picture: None,
            icon: "git",
            front: diff_shown,
            dirty: false,
            trailing: true,
            closable: true,
        });
    }
    out
}

/// The points `entries` need side by side at their own width, as
/// `look::tab_with_icon` lays them out in the bar: each its padding, its
/// icon and the icon gap, its name, then its padding or its close button
/// (16 points, the gap before it and 3 after); a tab at most
/// [`look::TITLE_TAB_MAX`]; 2 points between tabs.
fn need(entries: &[Entry]) -> f32 {
    let font = format!("{}px {}", look::label(), look::UI_FONT);
    let widths: Vec<f32> = entries
        .iter()
        .map(|e| {
            tab_width(
                // A name takes whole points, as the layout gives it.
                nsh_core::element::measure_text(&font, &e.label).0.ceil(),
                e.trailing,
            )
        })
        .collect();
    row_width(&widths)
}

/// The close button's circle in a tab and the room after it.
const CLOSE: f32 = 16.0;
const AFTER_CLOSE: f32 = 3.0;

/// A tab's width for a name `text` points wide.
fn tab_width(text: f32, trailing: bool) -> f32 {
    let end = if trailing {
        look::icon_gap() + CLOSE + AFTER_CLOSE
    } else {
        look::TAB_PAD
    };
    (look::TAB_PAD + look::icon() + look::icon_gap() + text + end).min(look::TITLE_TAB_MAX)
}

/// Tabs of `widths` side by side, 2 points apart.
fn row_width(widths: &[f32]) -> f32 {
    let gaps = widths.len().saturating_sub(1) as f32 * look::GAP_2;
    widths.iter().sum::<f32>() + gaps
}

/// Half a point given either way, so a rounding in the layout changes
/// nothing.
const SLACK: f32 = 0.5;

/// Whether tabs that need `need` points are folded, being `folded` now,
/// where they take `width` and `free` is left over after the `+`.
///
/// Open, the tabs give way before anything else, so what they take and
/// what is left over is all the room they have. Folded, the tab gives way
/// after the other projects' names: with nothing left over, what it takes
/// may be room their names gave up, which the open tabs would not get, and
/// the folded tab can be wider than one open tab (its chevron against a
/// ×). Counted as room, it opened the tabs where they did not fit, and
/// they folded again, every frame (2026-12-21, Q1547: a 1650-point window
/// at text size 18, one file open, another project, the right column
/// dragged to 910 points). So folded, the tabs come back only with room
/// left over, where nothing has given way.
fn folds(folded: bool, need: f32, width: f32, free: f32) -> bool {
    if need <= 0.0 {
        // No tab left: nothing to fold.
        false
    } else if folded {
        free < SLACK || need > width + free - SLACK
    } else {
        need > width + free + SLACK
    }
}

/// The folded tab at its narrowest: its padding, the icon of the tab in
/// front, the chevron and the gaps between them, with no name.
fn folded_least() -> f32 {
    2.0 * look::TAB_PAD + look::icon() + 2.0 * look::icon_gap() + look::icon_small()
}

/// The project in front's tabs in the title bar, after its capsule: at
/// their own width while they fit, else one tab naming the one in front,
/// whose list has them all (the module's rule).
pub fn strip(wb: &Workbench) -> AnyElement {
    let t = wb.title_tabs;
    let need_wb = wb.clone();
    let wanted = computed(move || need(&entries(&need_wb)));
    effect(move || {
        let now = t.folded.get_untracked();
        let next = folds(now, wanted.get(), t.width.get(), t.free.get());
        if next != now {
            t.folded.set(next);
        }
    });
    effect(move || {
        if !t.folded.get() {
            t.list.set(false);
        }
    });
    let anchor = element_ref();
    let (tabs_wb, capsule_wb, list_wb) = (wb.clone(), wb.clone(), wb.clone());
    view()
        .flex_row()
        .items_center()
        // Folded, it gives way after the other projects' names; open, first
        // of all, and folds.
        .style_with(move |s| {
            if t.folded.get() {
                s.flex_shrink(1.0).min_w(px(folded_least()))
            } else {
                s.flex_shrink(GIVE_WAY_FIRST).min_w(px(0.0))
            }
        })
        .on_layout(move |b: &Bounds<Points>| {
            if t.width.get_untracked() != b.size.width.0 {
                t.width.set(b.size.width.0);
            }
        })
        .child(when(
            move || !t.folded.get(),
            move || crate::window::tabs_row(&tabs_wb, true),
        ))
        .child(when(
            move || t.folded.get(),
            move || folded_tab(&capsule_wb, anchor),
        ))
        .child(when(
            move || t.folded.get() && t.list.get(),
            move || tab_list(&list_wb, anchor),
        ))
        .into_element()
}

/// The folded tabs: one tab naming the one in front, raised as the picked
/// tab is, with a dot while it has unsaved changes and a chevron. A press
/// lists them all.
fn folded_tab(wb: &Workbench, anchor: ElementRef) -> AnyElement {
    let wb = wb.clone();
    let list = wb.title_tabs.list;
    dynamic(move || {
        let p = palette();
        let all = entries(&wb);
        let count = all.len();
        let shown = all
            .iter()
            .find(|e| e.front)
            .or_else(|| all.first())
            .cloned()?;
        let front = shown.front;
        let lead = lead(&shown, front);
        let tab = look::tab_with_icon(&shown.label, front, Some(lead))
            .h(move || px(look::title_tab_h()))
            .max_w(px(look::TITLE_TAB_MAX))
            .flex_shrink(1.0)
            .min_w(px(folded_least()))
            .element_ref(&anchor)
            .test_id("title-tabs-folded")
            .tooltip(look::tip(&format!("{count} tabs")))
            .label(format!("{}, {count} tabs", shown.label))
            .style_when(
                move || list.get() && !front,
                move |s| s.bg(p.ink(look::ON_TINT)),
            )
            .on_press(move || list.set(!list.get_untracked()))
            .child(
                shown
                    .dirty
                    .then(|| look::dot(p.muted).size(px(6.0)).flex_none()),
            )
            .child(icon("chevron.down", look::icon_small, p.muted).flex_shrink_0());
        Some(tab)
    })
    .into_element()
}

/// A tab's icon: a file's picture, else its icon, in the text colour while
/// in front.
fn lead(entry: &Entry, on: bool) -> AnyElement {
    let p = palette();
    match &entry.picture {
        Some(key) => picture(key, look::icon).into_element(),
        None => icon(entry.icon, look::icon, if on { p.text } else { p.muted }).into_element(),
    }
}

/// The folded tab's list, a menu under it: every tab in the bar's order,
/// the one in front tinted with its check, each that closes with its ×, a
/// dot after an unsaved file's name. A row brings its tab in front; a
/// press outside or Escape closes the list.
fn tab_list(wb: &Workbench, anchor: ElementRef) -> impl IntoElement + use<> {
    let list = wb.title_tabs.list;
    look::on_escape(move || list.set(false));
    let rows_wb = wb.clone();
    overlay()
        .anchor(&anchor)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(look::GAP_4))
        .on_press_outside(move |_: &Point<Points>| list.set(false))
        .child(
            look::menu()
                .w(px(look::TITLE_TABS_LIST_WIDTH))
                .test_id("title-tabs-menu")
                .child(
                    scroll()
                        .max_h(px(look::TITLE_TABS_LIST_HEIGHT))
                        .child(dynamic(move || {
                            let mut rows = view().gap(px(look::GAP_2));
                            for entry in entries(&rows_wb) {
                                rows = rows.child(list_row(&rows_wb, &entry));
                            }
                            rows
                        })),
                ),
        )
}

/// A tab's row in the list: its check while in front, its icon, its name,
/// a dot while unsaved, and its × at the right.
fn list_row(wb: &Workbench, entry: &Entry) -> View {
    let p = palette();
    let list = wb.title_tabs.list;
    let key = entry.key();
    let (pick, close) = (wb.clone(), wb.clone());
    let (pick_kind, close_kind) = (entry.kind.clone(), entry.kind.clone());
    let row = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .pl(px(look::GAP_6))
        .pr(px(look::GAP_2))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .min_h(move || px(look::menu_row_h()))
                .gap(move || px(look::icon_gap()))
                .role(AccessibilityRole::Menuitem)
                .label(entry.label.clone())
                .test_id(&format!("title-tabs-row-{key}"))
                .tooltip(look::tip(&match &entry.kind {
                    Kind::File(rel) => rel.clone(),
                    _ => entry.label.clone(),
                }))
                .on_press(move || {
                    list.set(false);
                    bring_in_front(&pick, &pick_kind);
                })
                .child(
                    view()
                        .w(move || px(look::icon()))
                        .flex_none()
                        .child(entry.front.then(|| icon("check", look::icon, p.text))),
                )
                .child(
                    view()
                        .size(move || px(look::icon()))
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .child(lead(entry, true)),
                )
                .child(
                    text(entry.label.clone())
                        .flex_shrink(1.0)
                        .min_w(px(0.0))
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                )
                .child(
                    entry
                        .dirty
                        .then(|| look::dot(p.muted).size(px(6.0)).flex_none()),
                ),
        )
        .child(entry.closable.then(|| {
            look::close_button()
                .tooltip(look::tip("Close"))
                .test_id(&format!("title-tabs-close-{key}"))
                .on_press(move || close_tab(&close, &close_kind))
        }));
    if entry.front {
        row.bg(p.ink(look::MENU_TINT))
    } else {
        row
    }
}

/// Brings a tab in front, as pressing it in the bar does.
fn bring_in_front(wb: &Workbench, kind: &Kind) {
    match kind {
        Kind::Guide => wb.select_guide(),
        Kind::Signal => wb.show_signal(None),
        Kind::Map => wb.show_pipeline_map(),
        Kind::File(rel) => crate::window::show_file(wb, rel.clone()),
        Kind::Diff => crate::panes::git::diff::show(wb),
    }
}

/// Closes a tab, as its × in the bar does (a file with unsaved changes
/// asks first, as there).
fn close_tab(wb: &Workbench, kind: &Kind) {
    match kind {
        Kind::Guide => {}
        Kind::Signal => wb.close_signal(),
        Kind::Map => wb.close_pipeline_map(),
        Kind::File(rel) => wb.close_tab(rel.clone()),
        Kind::Diff => crate::panes::git::diff::close(wb),
    }
}

#[cfg(test)]
mod tests {
    use super::{SLACK, folds, row_width, tab_width};
    use crate::look;

    /// The tabs fold as soon as they don't all fit and come back as soon
    /// as they do (Q1356's rule), folded only with room left over; a
    /// rounding of the layout changes nothing either way.
    #[test]
    fn tabs_fold_when_they_do_not_fit_and_come_back_when_they_do() {
        assert!(!folds(false, 400.0, 400.0, 0.0));
        assert!(!folds(false, 400.4, 400.0, 0.0));
        assert!(!folds(false, 400.0, 300.0, 100.0));
        assert!(folds(false, 401.0, 400.0, 0.0));
        // Folded, they stay so until there is room for them all.
        assert!(folds(true, 400.0, 300.0, 99.0));
        assert!(!folds(true, 400.0, 300.0, 100.6));
        assert!(!folds(true, 0.0, 0.0, 0.0));
        // Nothing to show never folds.
        assert!(!folds(false, 0.0, 0.0, 0.0));
    }

    /// Q1547's measure, on a 1650-point window at text size 18 with one
    /// file open, another project and the right column at 910 points: the
    /// open tab got 160 of the 161 points it needs and folded; the folded
    /// tab, 165.5 wide, took 5.5 from the other project's name, nothing
    /// left over, and opened the tab again, every frame. It stays folded;
    /// with the right column at 895, 9.5 left over, it comes back.
    #[test]
    fn a_folded_tab_never_counts_room_the_other_names_gave_up() {
        assert!(folds(false, 161.0, 160.0, 0.0));
        assert!(folds(true, 161.0, 165.5, 0.0));
        assert!(!folds(true, 161.0, 165.5, 9.5));
        // The property's counterexample on the old rule, shrunk: no room at
        // all, the folded tab at its least still 264.5 wide, past the bar,
        // and the open tabs needing 30.9 (proptest-regressions).
        assert!(folds(false, 30.896_01, 0.0, 0.0));
        assert!(folds(true, 30.896_01, 264.509_03, 0.0));
    }

    /// The bar as its flex layout gives it, for the property below: the
    /// strip's width and what is left over after the `+`, `folded` or
    /// open, where the other projects' capsules and the strip have `room`
    /// together. The other capsules take `others`, `others_least` at the
    /// least; the open tabs `need`, giving way first, to nothing; the
    /// folded tab `tab`, giving way after the other names, to `tab_least`.
    fn laid_out(
        folded: bool,
        room: f32,
        (others, others_least): (f32, f32),
        need: f32,
        (tab, tab_least): (f32, f32),
    ) -> (f32, f32) {
        if !folded {
            (
                need.min((room - others).max(0.0)),
                (room - others - need).max(0.0),
            )
        } else if others + tab <= room {
            (tab, room - others - tab)
        } else if others_least + tab <= room {
            (tab, 0.0)
        } else {
            (tab_least.max(room - others_least), 0.0)
        }
    }

    mod properties {
        use super::{SLACK, folds, laid_out};
        use proptest::prelude::*;

        proptest! {
            /// For any room and widths, the tabs decided once stay as
            /// decided: folding or opening never undoes itself on the
            /// next layout (Q1547). They are open wherever the tabs and
            /// the folded tab fit with room left over, and folded wherever
            /// the open tabs don't fit: Q1356's rule.
            #[test]
            fn decided_once_the_tabs_stay_as_decided(
                room in 0.0f32..2_000.0,
                others in 0.0f32..1_000.0,
                others_give in 0.0f32..=1.0,
                need in prop_oneof![Just(0.0f32), 0.0f32..2_000.0],
                tab in 20.0f32..300.0,
                tab_give in 0.0f32..=1.0,
            ) {
                let others = (others, others * (1.0 - others_give));
                let tabs = (tab, tab * (1.0 - tab_give));
                let next = |folded: bool| {
                    let (width, free) = laid_out(folded, room, others, need, tabs);
                    folds(folded, need, width, free)
                };
                for start in [false, true] {
                    let decided = next(start);
                    prop_assert_eq!(next(decided), decided, "from folded {}", start);
                    if need > 0.0 && need > room - others.0 + SLACK {
                        prop_assert!(decided, "the open tabs don't fit, from folded {}", start);
                    }
                    if others.0 + need.max(tab) + SLACK <= room {
                        prop_assert!(!decided, "they fit, from folded {}", start);
                    }
                }
            }
        }
    }

    /// A tab is its padding, icon and name, then its padding or its close
    /// button; never wider than the most a tab takes; 2 points apart.
    #[test]
    fn a_tab_takes_its_name_and_icon_and_at_most_the_widest() {
        let plain = tab_width(50.0, false);
        let closing = tab_width(50.0, true);
        assert_eq!(
            plain,
            2.0 * look::TAB_PAD + look::icon() + look::icon_gap() + 50.0
        );
        assert_eq!(
            closing - plain,
            look::icon_gap() + 16.0 + 3.0 - look::TAB_PAD
        );
        assert_eq!(tab_width(2_000.0, true), look::TITLE_TAB_MAX);
        assert_eq!(row_width(&[]), 0.0);
        assert_eq!(row_width(&[10.0, 20.0, 30.0]), 64.0);
    }
}
