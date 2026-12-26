//! Data Explorer. The kernel sorts and filters; nsh draws only the visible
//! rows and columns. Requests fetch a bounded rectangle around the viewport.

mod copy;
mod path;
mod ui;
mod view_state;
mod widths;

use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

use nsh_base::{DataTableColumn, DataTableRange, DataTableRows};
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, ColumnSummary, TableColumn, TableFilter, TableRows, TableSort, TableSummary,
};
use serde_json::Value;

use crate::{layout::Panel, look, workbench::Workbench};
use view_state::{ViewState, Widths};

const PAGE: u32 = 160;
const COLUMN_BUFFER: usize = 12;

#[derive(Clone)]
pub struct Explorer {
    tabs: Signal<Vec<Table>>,
    active: Signal<Option<u64>>,
    next: Signal<u64>,
    owner: Option<Owner>,
    /// The grid that has the keyboard in the window in front, with the
    /// number of the pane showing it: the Edit menu's Copy and Select All
    /// act on it ([`Self::edit_menu`]).
    menu: Signal<Option<(u64, Table)>>,
    /// What those two items can do there, read by the menu bar: it is
    /// made again only when this changes, not at each step of a drag.
    edit: Memo<Option<EditMenu>>,
    /// The cell maps, whose tabs sit after the tables' and share their
    /// numbering and the one shown (`cellmap`).
    pub maps: crate::panes::side::cellmap::Maps,
}

/// What the Edit menu's Copy and Select All can do in the grid that has
/// the keyboard: Copy needs a block, Select All a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditMenu {
    pub copy: bool,
    pub select_all: bool,
}

/// Whether the keyboard focus is in the window as nsh knows it: in one of
/// its text inputs, or on a view Tab or the app moved it to. A press on a
/// grid's cell gives the grid the keyboard without moving it there (it
/// leaves it on the window), so a press in an input afterwards tells the
/// grid nothing; the Edit menu's items look here (`ui::follow_edit_menu`).
#[derive(Clone, Copy)]
pub(crate) struct WindowFocus(pub(crate) Signal<bool>);

/// Follows the keyboard focus in the window whose root view carries `root`,
/// for the data explorer panes in it.
pub fn follow_window_focus(root: ElementRef) {
    let within = signal(false);
    root.on_focus_in(move || within.set(true));
    root.on_focus_out(move || within.set(false));
    provide_context(WindowFocus(within));
}

impl Default for Explorer {
    fn default() -> Self {
        let menu = signal(None::<(u64, Table)>);
        let (active, next) = (signal(None), signal(0));
        Self {
            tabs: signal(Default::default()),
            active,
            next,
            maps: crate::panes::side::cellmap::Maps::new(active, next),
            owner: Default::default(),
            menu,
            edit: computed(move || {
                let table = menu.with(|menu| menu.as_ref().map(|(_, table)| table.clone()))?;
                Some(EditMenu {
                    copy: table.block(true).is_some(),
                    select_all: table.row_count(true) > 0,
                })
            }),
        }
    }
}

#[derive(Clone)]
struct Table(Rc<State>);

impl PartialEq for Table {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

struct State {
    id: u64,
    session: String,
    path: Vec<String>,
    project: Option<String>,
    key: String,
    columns: Signal<Vec<TableColumn>>,
    shape: Signal<(u64, u64)>,
    code: Signal<String>,
    matrix: Signal<bool>,
    page: Signal<Option<Buffered>>,
    named_rows: Signal<bool>,
    view: Signal<ViewState>,
    dragged: RefCell<Widths>,
    search: Signal<String>,
    failure: Signal<Option<String>>,
    loading: Signal<bool>,
    ended: Signal<bool>,
    request: Signal<u64>,
    in_flight: RefCell<Option<Request>>,
    rows: Signal<(u32, u32)>,
    across: Signal<(u32, u32)>,
    column_panel: Signal<bool>,
    column_query: Signal<String>,
    summaries: Signal<std::collections::HashMap<u32, ColumnSummary>>,
    expanded: Signal<Option<u32>>,
    editing: Signal<Option<FilterEdit>>,
    selected: Signal<Option<nsh_base::DataTableSelection>>,
    /// The table has the keyboard: Sandhill's own keys for it are bound
    /// (⌘C, ⌘A, the Shift-arrows; nsh's `onFocusChange`).
    keys: Signal<bool>,
    /// The column a title's press without Shift picked last, as its index
    /// among the grid's columns: a Shift-press on another selects every
    /// column between.
    column_anchor: Cell<Option<u32>>,
    /// How many cells the last copy put on the clipboard, for a few seconds.
    copied: Signal<Option<u64>>,
    copying: Signal<Option<u64>>,
    copies: Cell<u64>,
    /// Why the last copy copied nothing, until the selection changes or
    /// the next copy.
    copy_note: Signal<Option<copy::Note>>,
    grid: ComponentRef<nsh_base::DataTable>,
    detached: Signal<bool>,
    window: RefCell<Option<nsh_core::element::desktop::WindowRef>>,
}

#[derive(Clone, PartialEq)]
struct FilterEdit {
    column: u32,
    replace: Option<usize>,
    op: String,
    value: String,
}

#[derive(Clone, PartialEq)]
struct Request {
    offset: u32,
    limit: u32,
    columns: Vec<u32>,
}

#[derive(Clone, PartialEq)]
struct Buffered {
    offset: u32,
    columns: Vec<u32>,
    labels: Vec<String>,
    values: Vec<Vec<Value>>,
    data: DataTableRows,
}

impl Explorer {
    pub fn new() -> Self {
        let explorer = Self::default();
        Self {
            owner: Some(Owner::current()),
            maps: explorer.maps.clone().owned_by(Owner::current()),
            ..explorer
        }
    }

    pub fn open(&self, wb: &Workbench, session: String, path: Vec<String>) {
        if let Some(id) = self.open_behind(wb, session, path) {
            batch(|| {
                self.active.set(Some(id));
                wb.layout.reveal(Panel::Editor);
            });
        }
    }

    /// The table's tab, with what is in front left there: for one that comes
    /// by itself, after something else was opened. Its id.
    pub fn open_behind(&self, wb: &Workbench, session: String, path: Vec<String>) -> Option<u64> {
        if !wb.trusted() || path.is_empty() {
            return None;
        }
        if let Some(table) = self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .find(|t| t.0.session == session && t.0.path == path)
                .cloned()
        }) {
            return Some(table.0.id);
        }
        self.next.update(|id| *id += 1);
        let id = self.next.get_untracked();
        let language = wb.bottom.console.language_of(&session).unwrap_or_default();
        let key = format!("{}:{}", language.to_lowercase(), path.join("\u{1f}"));
        let project = wb.project_path();
        let make = || Table::new(id, session, path, project, key);
        let table = self.owner.as_ref().expect("the window owner").run(make);
        self.tabs.update(|tabs| tabs.push(table.clone()));
        table.load(wb, true);
        Some(id)
    }

    /// The table in front is `name` of a session that has ended: the same
    /// table read again takes its place.
    pub fn ended_in_front(&self, name: &str) -> bool {
        self.active_table()
            .is_some_and(|table| table.0.ended.get_untracked() && table.name() == name)
    }

    pub(crate) fn check_row(&self, row: u32) {
        if let Some(table) = self.active_table()
            && let Some(api) = table.0.grid.api::<nsh_base::DataTableApi>()
        {
            api.scroll_to_row(row, Some(false));
        }
    }

    pub(crate) fn check_pin(&self, wb: &Workbench, column: u32) {
        if let Some(table) = self.active_table() {
            table.change(wb, false, |v| {
                if !v.pinned.contains(&column) {
                    v.pinned.push(column);
                }
            });
        }
    }

    /// Column `column`'s statistics unfolded in the column list.
    pub(crate) fn check_fold(&self, wb: &Workbench, column: u32) -> Result<(), String> {
        let table = self.active_table().ok_or("No active table.")?;
        table.0.expanded.set(Some(column));
        table.summary(wb, column);
        Ok(())
    }

    /// What the column list has of column `column`: its distinct and
    /// missing counts and the values it colours, in their order.
    pub(crate) fn check_summary(&self, column: u32) -> Result<String, String> {
        let table = self.active_table().ok_or("No active table.")?;
        table
            .0
            .summaries
            .with_untracked(|all| {
                all.get(&column).map(|c| {
                    format!(
                        "summary: {} distinct · {} missing · levels {:?}",
                        c.distinct.map_or("—".into(), |n| n.to_string()),
                        c.missing,
                        c.levels
                    )
                })
            })
            .ok_or_else(|| "No summary yet.".to_string())
    }

    /// The active table's cells from row R0, column C0 to row R1, column
    /// C1 selected, as a drag selects them (`value` is "R0 C0 R1 C1": rows
    /// as shown, columns as the grid's, 0 the `#` column).
    pub(crate) fn check_select(&self, value: &str) -> Result<(), String> {
        let table = self.active_table().ok_or("No active table.")?;
        let numbers = value
            .split_whitespace()
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>();
        let Ok(&[r0, c0, r1, c1]) = numbers.as_deref() else {
            return Err("Expected four numbers: R0 C0 R1 C1.".into());
        };
        table.set_selection(Some(copy::range((r0, c0), (r1, c1))));
        Ok(())
    }

    /// The active table's block copied, as ⌘C does (`names`: as
    /// right-click ▸ Copy with Names does); what went on the clipboard, or
    /// why nothing did.
    pub(crate) fn check_copy(&self, wb: &Workbench, names: bool) -> Result<String, String> {
        let table = self.active_table().ok_or("No active table.")?;
        let style = if names {
            copy::Style::WithNames
        } else {
            copy::Style::Values
        };
        if let Some(text) = table.copy(wb, style) {
            Ok(format!("copied: {text:?}"))
        } else if let Some(cells) = table.0.copying.get_untracked() {
            Ok(format!("Copying {cells} cells…"))
        } else {
            Err(match table.0.copy_note.get_untracked() {
                Some(copy::Note::Message(message)) => message,
                Some(copy::Note::Limit(cells)) => format!("Too many cells to copy: {cells}."),
                None => "Nothing selected.".into(),
            })
        }
    }

    pub(crate) fn check_pop_out(&self, wb: &Workbench) -> Result<(), String> {
        let table = self.active_table().ok_or("No active table.")?;
        ui::pop_out(wb, &table);
        Ok(())
    }

    fn active_table(&self) -> Option<Table> {
        let id = self.active.get_untracked()?;
        self.tabs
            .with_untracked(|tabs| tabs.iter().find(|t| t.0.id == id).cloned())
    }

    pub fn close_active(&self) -> bool {
        let Some(id) = self.active.get_untracked() else {
            return false;
        };
        self.close(id);
        true
    }

    fn close(&self, id: u64) {
        if self.maps.close(id) {
            return;
        }
        batch(|| {
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|t| t.0.id == id) {
                    let table = tabs.remove(index);
                    table.cancel_copy();
                    table.0.request.update(|request| *request += 1);
                    table.0.ended.set(true);
                    table.show_here();
                    if self.active.get_untracked() == Some(id) {
                        self.active
                            .set(tabs.get(index.saturating_sub(1)).map(|t| t.0.id));
                    }
                }
            });
        });
    }

    pub fn close_all(&self) {
        self.maps.close_all();
        for t in self.tabs.get_untracked() {
            t.cancel_copy();
            t.0.request.update(|request| *request += 1);
            t.0.ended.set(true);
            t.show_here();
        }
        self.tabs.set(Vec::new());
        self.active.set(None);
    }

    pub fn document(&self) {
        self.active.set(None);
    }

    pub fn shown(&self) -> bool {
        self.active.with(Option::is_some)
    }

    /// What the Edit menu's Copy and Select All can do here: `None` unless
    /// a grid has the keyboard in the window in front, when they are the
    /// macOS items for the text that has it.
    pub fn edit_menu(&self) -> Option<EditMenu> {
        self.edit.get()
    }

    /// Edit ▸ Copy, as ⌘C in the grid that has the keyboard. False when no
    /// grid has it any more: the menu's own Copy is the caller's.
    pub fn menu_copy(&self, wb: &Workbench) -> bool {
        let Some(table) = self.menu_table() else {
            return false;
        };
        drop(table.copy(wb, copy::Style::Values));
        true
    }

    /// Edit ▸ Select All, as ⌘A there; false as [`Self::menu_copy`].
    pub fn menu_select_all(&self) -> bool {
        let Some(table) = self.menu_table() else {
            return false;
        };
        table.select_all();
        true
    }

    fn menu_table(&self) -> Option<Table> {
        self.menu
            .with_untracked(|menu| menu.as_ref().map(|(_, table)| table.clone()))
    }

    /// Pane `pane`'s grid has the keyboard in the window in front
    /// (`table`), or no longer has (`None`: forgotten only if it is still
    /// the one the menu acts on).
    fn set_menu_table(&self, pane: u64, table: Option<Table>) {
        match table {
            Some(table) => self.menu.set(Some((pane, table))),
            None if self
                .menu
                .with_untracked(|menu| menu.as_ref().is_some_and(|(p, _)| *p == pane)) =>
            {
                self.menu.set(None)
            }
            None => {}
        }
    }

    pub fn finished(&self, wb: &Workbench, session: &str) {
        self.maps.finished(wb, session);
        for tab in self
            .tabs
            .get_untracked()
            .into_iter()
            .filter(|t| t.0.session == session)
        {
            tab.refresh(wb, false, true);
        }
    }

    pub fn ended(&self, session: &str) {
        self.maps.ended(session);
        for tab in self
            .tabs
            .get_untracked()
            .into_iter()
            .filter(|t| t.0.session == session)
        {
            if tab.0.copying.get_untracked().is_some() {
                tab.cancel_copy();
                tab.copy_message(copy::ENDED);
            }
            tab.0.ended.set(true);
            tab.0.request.update(|n| *n += 1);
            tab.0.loading.set(false);
        }
    }
}

impl Table {
    /// The table at `path` of a session, nothing read yet; its signals are
    /// the owner's in whose scope it is made.
    fn new(
        id: u64,
        session: String,
        path: Vec<String>,
        project: Option<String>,
        key: String,
    ) -> Self {
        Table(Rc::new(State {
            id,
            session,
            path,
            project,
            key,
            columns: signal(Vec::new()),
            shape: signal((0, 0)),
            code: signal(String::new()),
            page: signal(None),
            named_rows: signal(false),
            matrix: signal(false),
            view: signal(ViewState::default()),
            dragged: RefCell::default(),
            search: signal(String::new()),
            failure: signal(None),
            loading: signal(false),
            ended: signal(false),
            request: signal(0),
            in_flight: RefCell::default(),
            rows: signal((0, 1)),
            across: signal((0, 1)),
            column_panel: signal(
                crate::settings::side_preference("deColumnStats")
                    .as_bool()
                    .unwrap_or(true),
            ),
            column_query: signal(String::new()),
            summaries: signal(Default::default()),
            expanded: signal(None),
            editing: signal(None),
            selected: signal(None),
            keys: signal(false),
            column_anchor: Cell::new(None),
            copied: signal(None),
            copying: signal(None),
            copies: Cell::new(0),
            copy_note: signal(None),
            grid: component_ref(),
            detached: signal(false),
            window: RefCell::default(),
        }))
    }

    fn show_here(&self) {
        if let Some(window) = self.0.window.borrow_mut().take() {
            window.close();
        }
        self.0.detached.set(false);
    }

    fn name(&self) -> String {
        self.0.path.join(".")
    }

    fn shown_columns(&self, tracked: bool) -> Vec<u32> {
        let state = &self.0;
        let order = |view: &ViewState| {
            let range = |cols: &[TableColumn]| view.order(cols.len());
            if tracked {
                state.columns.with(|cols| range(cols))
            } else {
                state.columns.with_untracked(|cols| range(cols))
            }
        };
        if tracked {
            state.view.with(order)
        } else {
            state.view.with_untracked(order)
        }
    }

    /// How many rows are shown (they pass the filters and the search).
    fn row_count(&self, tracked: bool) -> u32 {
        let shape = if tracked {
            self.0.shape.get()
        } else {
            self.0.shape.get_untracked()
        };
        shape.0.min(u64::from(u32::MAX)) as u32
    }

    /// The grid's columns: the `#` column and those shown.
    fn grid_columns(&self) -> u32 {
        self.shown_columns(false).len() as u32 + 1
    }

    /// Sets what is selected, as the table's presses and Sandhill's keys
    /// and menus do: the last copy's result and its note go.
    fn set_selection(&self, selection: Option<nsh_base::DataTableSelection>) {
        let s = &self.0;
        batch(|| {
            s.selected.set(selection);
            s.copied.set(None);
            s.copy_note.set(None);
        });
    }

    /// Nothing selected. The grid keeps its own selection when Sandhill
    /// gives it none, so it is given an empty one.
    fn clear_selection(&self) {
        self.set_selection(Some(nsh_base::DataTableSelection::default()));
    }

    /// The block selected now.
    fn block(&self, tracked: bool) -> Option<copy::Block> {
        let selection = if tracked {
            self.0.selected.get()
        } else {
            self.0.selected.get_untracked()
        };
        copy::block(
            selection,
            &self.shown_columns(tracked),
            self.row_count(tracked),
        )
    }

    /// The selection's corners: where it began and its far corner.
    fn corners(&self) -> Option<(copy::At, copy::At)> {
        copy::corners(
            self.0.selected.get_untracked(),
            self.grid_columns(),
            self.row_count(false),
        )
    }

    /// ⌘A: every cell shown, the row names too.
    fn select_all(&self) {
        let Some(last) = self.row_count(false).checked_sub(1) else {
            return;
        };
        let columns = self.grid_columns();
        self.set_selection(Some(copy::range((0, 0), (last, columns.saturating_sub(1)))));
    }

    /// Right-click ▸ Select Whole Rows (`rows`) or Select Whole Columns:
    /// the block's rows across every column, or its columns down every row.
    fn select_whole(&self, rows: bool) {
        let Some(corners) = self.corners() else {
            return;
        };
        let (across, down) = copy::spans(corners);
        // `corners` is `None` for a table without rows: never below zero.
        let (last_row, last_column) = (
            self.row_count(false).saturating_sub(1),
            self.grid_columns().saturating_sub(1),
        );
        self.set_selection(Some(if rows {
            copy::range((*across.start(), 0), (*across.end(), last_column))
        } else {
            copy::range((0, *down.start()), (last_row, *down.end()))
        }));
    }

    /// A Shift-arrow: the block's far corner moves, from the cell where it
    /// began, and stays in view.
    fn extend(&self, step: copy::Step) {
        let s = &self.0;
        let Some((start, end)) = self.corners() else {
            return;
        };
        let (first, last) = s.rows.get_untracked();
        let page = last.saturating_sub(first).saturating_sub(1);
        let to = copy::stepped(end, step, self.grid_columns(), self.row_count(false), page);
        if to == end {
            return;
        }
        let next = copy::range(start, to);
        // The grid's own reveal brings the corner into view, as little as
        // it needs (a scroll to a row puts it at the top): the block with
        // the corner as its active cell first, then as it is.
        if let Some(api) = s.grid.api::<nsh_base::DataTableApi>()
            && let Some(mut reveal) = next.range
        {
            reveal.active = Some(nsh_base::DataTableCellPosition::new(to.0, to.1));
            let mut shown = nsh_base::DataTableSelection::default();
            shown.range = Some(reveal);
            api.select(Some(shown));
        }
        self.set_selection(Some(next));
    }

    /// A title pressed: with Shift, every column between it and the one
    /// picked before, down every row.
    fn column_pressed(&self, press: &nsh_base::DataTableColumnPress) {
        let anchor = &self.0.column_anchor;
        match anchor.get() {
            Some(from) if press.shift => {
                if let Some(last) = self.row_count(false).checked_sub(1) {
                    self.set_selection(Some(copy::range((0, from), (last, press.column))));
                }
            }
            _ => anchor.set(Some(press.column)),
        }
    }

    fn search_changed(&self, query: &str) {
        batch(|| {
            let s = &self.0;
            s.search.set(query.to_string());
            s.request.update(|n| *n += 1);
            s.in_flight.borrow_mut().take();
            s.page.set(None);
            self.clear_selection();
            self.invalidate_copy();
        });
    }

    fn refresh(&self, wb: &Workbench, reset_scroll: bool, headers: bool) {
        let s = &self.0;
        s.request.update(|n| *n += 1);
        s.in_flight.borrow_mut().take();
        batch(|| {
            s.page.set(None);
            s.summaries.update(|all| all.clear());
            if reset_scroll {
                s.rows.set((0, 1));
                // A sort, filters or the search show other rows.
                let changed =
                    s.copy_note.get_untracked() == Some(copy::Note::Message(copy::CHANGED.into()));
                self.clear_selection();
                if changed {
                    self.copy_message(copy::CHANGED);
                }
                if let Some(api) = s.grid.api::<nsh_base::DataTableApi>() {
                    api.scroll_to_row(0, Some(false));
                }
            }
            self.invalidate_copy();
        });
        self.load(wb, headers);
        if let Some(col) = s.expanded.get_untracked() {
            self.summary(wb, col);
        }
        self.summaries_from(wb, 0);
    }

    fn load(&self, wb: &Workbench, headers: bool) {
        let s = &self.0;
        if s.ended.get_untracked() || s.in_flight.borrow().is_some() {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let (first, last) = s.rows.get_untracked();
        let (left, right) = s.across.get_untracked();
        let ordered = self.shown_columns(false);
        let view = s.view.get_untracked();
        let visible = displayed(&ordered, &view, left..right, 0);
        if !headers
            && s.page.with_untracked(|page| {
                page.as_ref().is_some_and(|p| {
                    let count = s.shape.get_untracked().0.min(u64::from(u32::MAX)) as u32;
                    first >= p.offset
                        && last.min(count) <= p.offset.saturating_add(p.values.len() as u32)
                        && visible.iter().all(|col| p.columns.contains(col))
                })
            })
        {
            return;
        }
        let request = Request {
            offset: first.saturating_sub(PAGE / 3),
            limit: PAGE
                .max(last.saturating_sub(first).saturating_add(PAGE / 2))
                .min(2_000),
            columns: if headers {
                (0..ordered.len().clamp(1, 50) as u32).collect()
            } else {
                displayed(&ordered, &view, left..right, COLUMN_BUFFER)
            },
        };
        // Contiguous mode returns all column headings in one reply.
        let call = Call::TableRows {
            session: s.session.clone(),
            path: s.path.clone(),
            offset: request.offset.into(),
            limit: Some(request.limit),
            // Read fresh headings before applying filters saved by column
            // name. A run can replace the table with fewer columns.
            sort: if headers { Vec::new() } else { view.sort },
            filters: if headers { Vec::new() } else { view.filters },
            search: s.search.get_untracked(),
            columns: (!headers).then(|| request.columns.clone()),
            column_offset: 0,
            column_limit: Some(request.columns.len() as u32),
            cells_only: !headers,
        };
        *s.in_flight.borrow_mut() = Some(request.clone());
        s.loading.set(true);
        s.failure.set(None);
        let table = self.clone();
        let wb = wb.clone();
        let generation = s.request.get_untracked();
        let reply = daemon.call_in_order::<TableRows>(call);
        wb.clone().task(async move {
            let answer = reply.await;
            let s = &table.0;
            if generation != s.request.get_untracked() {
                return;
            }
            s.in_flight.borrow_mut().take();
            s.loading.set(false);
            let page = match answer {
                Ok(page) => page,
                Err(error) => {
                    s.failure.set(Some(format!("{error:#}")));
                    return;
                }
            };
            let row_count = page.rows;
            let total = page.total;
            // The object may have been replaced since the previous run.
            let mut restore = false;
            if headers {
                let old = s.columns.get_untracked();
                let saved = if old.is_empty() {
                    s.project.as_ref().and_then(|p| view_state::read(p, &s.key))
                } else {
                    Some(view_state::Saved::from_live(
                        &s.view.get_untracked(),
                        &s.dragged.borrow(),
                        &old,
                    ))
                };
                if let Some(saved) = saved {
                    let (restored, dragged) = saved.to_live(&page.columns);
                    *s.dragged.borrow_mut() = dragged;
                    restore = !restored.sort.is_empty() || !restored.filters.is_empty();
                    s.view.set(restored);
                }
                s.columns.set(page.columns.clone());
                table.summaries_from(&wb, 0);
            }
            let offset = page.offset.min(u64::from(u32::MAX)) as u32;
            let cols = if headers {
                (0..request.columns.len().min(page.width as usize) as u32).collect()
            } else {
                page.column_indices.clone().unwrap_or(request.columns)
            };
            batch(|| {
                s.shape.set((row_count, total));
                s.code.set(page.code);
                s.matrix.set(page.matrix);
                s.named_rows.set(page.named_rows);
                s.page
                    .set(Some(buffered(offset, cols, page.labels, page.values)));
            });
            if restore {
                table.refresh(&wb, false, false);
            } else if u64::from(s.rows.get_untracked().0) >= row_count && row_count > 0 {
                // A run or filter can shrink the table under the old viewport.
                let row = (row_count - 1).min(u64::from(u32::MAX)) as u32;
                s.rows.set((row, row.saturating_add(1)));
                if let Some(api) = s.grid.api::<nsh_base::DataTableApi>() {
                    api.scroll_to_row(row, Some(false));
                }
                table.load(&wb, false);
            } else if row_count > 0 {
                table.load(&wb, false);
            }
        });
    }

    fn viewport(&self, wb: &Workbench, range: &DataTableRange, rows: bool) {
        if rows {
            self.0.rows.set((range.start, range.end));
        } else {
            // The first fixed column is for the row names.
            self.0
                .across
                .set((range.start.saturating_sub(1), range.end.saturating_sub(1)));
        }
        self.load(wb, false);
    }

    fn change(&self, wb: &Workbench, reread: bool, f: impl FnOnce(&mut ViewState)) {
        let placed = |v: &ViewState| (v.pinned.clone(), v.hidden.clone());
        let before = self.0.view.with_untracked(placed);
        self.0.view.update(f);
        // Pinning, hiding or showing a column moves the columns under a
        // block: it goes.
        if self.0.view.with_untracked(placed) != before {
            self.clear_selection();
            self.invalidate_copy();
        }
        self.persist();
        if reread {
            self.refresh(wb, true, false);
        } else {
            self.load(wb, false);
        }
    }

    /// Each column dragged goes back to the width Sandhill gives it. The
    /// grid keeps a drag until it is told otherwise.
    fn forget_dragged(&self) {
        let dragged = self.0.dragged.take();
        let Some(grid) = self.0.grid.api::<nsh_base::DataTableApi>() else {
            return;
        };
        for column in untracked(|| self.make_columns()) {
            if (column.key.parse()).is_ok_and(|col: u32| dragged.contains_key(&col))
                && let Some(width) = column.width
            {
                grid.set_column_width(column.key.to_string(), width);
            }
        }
    }

    fn persist(&self) {
        let s = &self.0;
        if let Some(project) = &s.project {
            let saved = view_state::Saved::from_live(
                &s.view.get_untracked(),
                &s.dragged.borrow(),
                &s.columns.get_untracked(),
            );
            view_state::write(project, &s.key, saved);
        }
    }

    /// Every column's summary, 40 at a time and at most 200 columns, for
    /// the column panel's sparklines and missing shares (today's batches).
    pub(crate) fn summaries_from(&self, wb: &Workbench, start: u32) {
        const BATCH: u32 = 40;
        const MOST: u32 = 200;
        let s = &self.0;
        let count = s.columns.with_untracked(Vec::len) as u32;
        if s.ended.get_untracked() || start >= count.min(MOST) {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let state = self.clone();
        let generation = s.request.get_untracked();
        let request = daemon.call_in_order::<TableSummary>(Call::TableSummary {
            session: s.session.clone(),
            path: s.path.clone(),
            filters: s.view.with_untracked(|v| v.filters.clone()),
            search: s.search.get_untracked(),
            column_offset: start,
            column_limit: Some(BATCH),
        });
        let wb2 = wb.clone();
        wb.task(async move {
            if let Ok(reply) = request.await
                && generation == state.0.request.get_untracked()
            {
                state.0.summaries.update(|all| {
                    all.extend(reply.columns.into_iter().map(|c| (c.column, c)));
                });
                state.summaries_from(&wb2, start + BATCH);
            }
        });
    }

    fn summary(&self, wb: &Workbench, col: u32) {
        let s = &self.0;
        if s.ended.get_untracked() || s.summaries.with_untracked(|all| all.contains_key(&col)) {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let state = self.clone();
        let generation = s.request.get_untracked();
        let request = daemon.call_in_order::<TableSummary>(Call::TableSummary {
            session: s.session.clone(),
            path: s.path.clone(),
            filters: s.view.with_untracked(|v| v.filters.clone()),
            search: s.search.get_untracked(),
            column_offset: col,
            column_limit: Some(1),
        });
        wb.task(async move {
            if let Ok(reply) = request.await
                && generation == state.0.request.get_untracked()
            {
                state.0.summaries.update(|all| {
                    all.extend(reply.columns.into_iter().map(|c| (c.column, c)));
                });
            }
        });
    }

    fn make_columns(&self) -> Vec<DataTableColumn> {
        use nsh_base::DataTableAlign;
        let s = &self.0;
        let mut index = DataTableColumn::default();
        index.key = "_index".into();
        index.title = Some("#".into());
        // Room for a million-row index and the padding used in each cell.
        index.width = Some(px(7.0 * look::label() * 0.66 + 2.0 * look::GAP_8));
        index.resizable = Some(false);
        // Row names can be part of a block (Q607, 2026-12-04).
        index.selectable = Some(true);
        index.fixed = true.into();
        index.align = DataTableAlign::End;
        let mut result = vec![index];
        let ordered = self.shown_columns(true);
        s.columns.with(|cols| {
            s.view.with(|view| {
                for col in ordered {
                    let source = &cols[col as usize];
                    let mut spec = DataTableColumn::default();
                    spec.key = col.to_string().into();
                    spec.title = Some(source.name.clone().into());
                    spec.fixed = view.pinned.contains(&col).into();
                    spec.width = Some(px(s.dragged.borrow().get(&col).copied().unwrap_or_else(
                        || {
                            // Measure only the first buffered sample, never the whole table.
                            let chars = s.page.with_untracked(|page| {
                                let Some(p) = page else {
                                    return source.name.chars().count();
                                };
                                let Some(at) = p.columns.iter().position(|i| *i == col) else {
                                    return source.name.chars().count();
                                };
                                p.values
                                    .iter()
                                    .take(24)
                                    .filter_map(|r| r.get(at))
                                    .map(|v| cell_text(v).chars().count())
                                    .chain(std::iter::once(source.name.chars().count()))
                                    .max()
                                    .unwrap_or_default()
                            });
                            (chars as f32 * look::small() * 0.62 + 34.0).clamp(64.0, 320.0)
                        },
                    )));
                    spec.align = if source.kind == "number" {
                        DataTableAlign::End
                    } else {
                        DataTableAlign::Start
                    };
                    result.push(spec);
                }
            })
        });
        result
    }
}

pub fn open_from_code(wb: &Workbench, session: &str, language: &str, title: &str) {
    if let Some(path) = path::variable_path(title, language) {
        wb.side.data.open(wb, session.to_string(), path);
    } else {
        wb.notice
            .problem("To view an expression, assign it to a variable first.");
    }
}

fn displayed(order: &[u32], view: &ViewState, visible: Range<u32>, extra: usize) -> Vec<u32> {
    let first = (visible.start as usize)
        .saturating_sub(extra)
        .min(order.len());
    let last = (visible.end as usize)
        .max(first + 1)
        .saturating_add(extra)
        .min(order.len());
    order
        .iter()
        .enumerate()
        .filter(|(i, col)| (first..last).contains(i) || view.pinned.contains(col))
        .map(|(_, &col)| col)
        .take(1000)
        .collect()
}

fn buffered(
    offset: u32,
    columns: Vec<u32>,
    labels: Vec<String>,
    values: Vec<Vec<Value>>,
) -> Buffered {
    let mut data = DataTableRows::new(values.len()).texts("_index", &labels);
    for (i, col) in columns.iter().enumerate() {
        data = data.texts(
            &col.to_string(),
            values
                .iter()
                .map(|r| r.get(i).map(cell_text).unwrap_or_default()),
        );
    }
    Buffered {
        offset,
        columns,
        labels,
        values,
        data,
    }
}

fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => "NA".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub use ui::editor;

pub(crate) fn check_save_csv(wb: &Workbench) {
    if let Some(table) = wb.side.data.active_table() {
        ui::export_csv(wb, &table, wb.project_chooser);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn table_numbers_read_from_json_are_shown_and_copied_at_the_same_precision() {
        let values: Vec<Vec<Value>> =
            serde_json::from_str("[[1.27e-24, 0.30000000000000004, 5560]]").unwrap();
        let shown: Vec<_> = values[0].iter().map(cell_text).collect();
        assert_eq!(shown, ["1.27e-24", "0.30000000000000004", "5560"]);

        let page = buffered(0, vec![0, 1, 2], vec!["1".into()], values);
        let block = copy::Block {
            rows: 0..1,
            labels: false,
            columns: vec![0, 1, 2],
        };
        assert_eq!(
            copy::from_page(&page, &block, None, false)
                .unwrap()
                .unwrap(),
            "1.27e-24\t0.30000000000000004\t5560"
        );
    }

    proptest! {
        /// Every number R or Python writes reaches the table, and its copy,
        /// with exactly the same value (9c190cc3): read from the JSON the
        /// background program sends, any finite number shows and copies as
        /// text that reads back as that number. Whole numbers past 2^53
        /// keep every digit.
        #[test]
        fn every_number_is_shown_and_copied_exactly(
            x in any::<f64>().prop_filter("a finite number", |x| x.is_finite()),
            whole in any::<i64>(),
        ) {
            let sent = serde_json::to_string(&[[serde_json::json!(x), serde_json::json!(whole)]]).unwrap();
            let values: Vec<Vec<Value>> = serde_json::from_str(&sent).unwrap();
            let shown: Vec<String> = values[0].iter().map(cell_text).collect();
            prop_assert_eq!(shown[0].parse::<f64>().unwrap(), x, "{}", shown[0]);
            prop_assert_eq!(&shown[1], &whole.to_string());
            let page = buffered(0, vec![0, 1], vec!["1".into()], values);
            let block = copy::Block {
                rows: 0..1,
                labels: false,
                columns: vec![0, 1],
            };
            let copied = copy::from_page(&page, &block, None, false).unwrap().unwrap();
            prop_assert_eq!(copied, format!("{}\t{}", shown[0], shown[1]));
        }
    }

    #[test]
    fn a_far_horizontal_view_still_fetches_the_pinned_columns() {
        let mut view = ViewState::default();
        view.pinned.extend([9, 5]);
        let columns = view.order(20_000);
        let projection = displayed(&columns, &view, 15_000..15_004, COLUMN_BUFFER);
        assert_eq!(&projection[..2], &[9, 5]);
        assert_eq!(projection.len(), 30);
        assert!(projection.contains(&columns[15_001]));
        assert!(!projection.contains(&800));
    }
}
