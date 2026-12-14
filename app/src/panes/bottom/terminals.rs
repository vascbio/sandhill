//! The Terminal: a project's shells. sandhilld owns every program, so
//! switching tabs, opening another project or closing this window leaves
//! the programs running.
//!
//! The Terminal has no row of its own (Juanjose, 2026-12-14, Q1354–Q1358,
//! `docs/design/terminal-redesign-plan.md`; it had one, 28 points with
//! "Terminal ×" and "+", under the Console panel's bar). While it is in
//! front, the panel's bar holds its "+" and, from two terminals on, their
//! tabs ([`tools`]); one terminal has no tab, since the bar's "Terminal"
//! names it. Tabs that don't fit fold into one capsule that lists them.

use std::{cell::Cell, rc::Rc};

use nsh_base::TerminalEmulatorEvent;
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, TERMINAL_SHELL, TerminalEvent, TerminalExit, TerminalInfo, TerminalSubscribed,
};
use sandhill_terminal::{
    GhosttyTerminal, GhosttyTerminalApi, GhosttyTerminalEvent, TerminalBuffer, ghostty_terminal,
};
use serde_json::Value;

use super::{icon_button, in_window, note, require_trust, unsubscribe_terminal};
use crate::{icons::icon, look, window::button, workbench::Workbench};

const SCROLLBACK: u32 = 10_000;

#[derive(Clone)]
pub(super) struct Grid {
    id: String,
    cwd: String,
    buffer: TerminalBuffer,
    component: ComponentRef<GhosttyTerminal>,
    title: Signal<String>,
    read_only: bool,
    next_offset: Rc<Cell<Option<u64>>>,
}

impl PartialEq for Grid {
    fn eq(&self, other: &Self) -> bool {
        self.buffer == other.buffer
    }
}

impl Grid {
    pub(super) fn new(info: &TerminalInfo, read_only: bool) -> anyhow::Result<Self> {
        Ok(Self {
            id: info.id.clone(),
            cwd: info.cwd.clone(),
            buffer: TerminalBuffer::new(SCROLLBACK)?,
            component: component_ref(),
            title: signal(info.name.clone().unwrap_or_else(|| info.title.clone())),
            read_only,
            next_offset: Rc::default(),
        })
    }

    pub(super) fn api(&self) -> Option<Rc<GhosttyTerminalApi>> {
        self.component.api::<GhosttyTerminalApi>()
    }

    /// The visible grid as plain text, shown or not (a job's lock note).
    pub(super) fn screen_text(&self) -> String {
        self.buffer.screen_text()
    }

    pub(super) fn subscribe(&self, wb: &Workbench, error: Signal<Option<String>>) {
        let Some(daemon) = wb.daemon() else { return };
        let epoch = wb.bottom.epoch();
        let state = wb.bottom.clone();
        let done = daemon.call_in_order::<TerminalSubscribed>(Call::SubscribeTerminal {
            terminal: self.id.clone(),
            from: None,
            chat_from: None,
        });
        in_window(wb.bottom.owner, async move {
            if let Err(err) = done.await
                && state.epoch() == epoch
            {
                error.set(Some(format!("Could not read the terminal output: {err:#}")));
            }
        });
    }

    pub(super) fn feed(&self, wb: &Workbench, event: &TerminalEvent) {
        let Some(mut bytes) = event
            .data
            .as_deref()
            .and_then(|data| sandhill_proto::decode_base64(data).ok())
        else {
            return;
        };
        if let Some(offset) = event.offset {
            let end = offset.saturating_add(bytes.len() as u64);
            let next = self.next_offset.get().unwrap_or(offset);
            if end <= next {
                return;
            }
            bytes.drain(..next.saturating_sub(offset) as usize);
            self.next_offset.set(Some(end));
        }
        if let Some(api) = self.api() {
            if event.replay {
                api.replay(&bytes);
            } else {
                api.write(&bytes);
            }
        } else {
            for item in self.buffer.feed(&bytes) {
                match item {
                    TerminalEmulatorEvent::Reply(bytes) if !event.replay && !self.read_only => {
                        self.input(wb, &bytes);
                    }
                    TerminalEmulatorEvent::Title(title) => {
                        self.title.set(title);
                    }
                    _ => {}
                }
            }
        }
    }

    fn input(&self, wb: &Workbench, bytes: &[u8]) {
        let Some(daemon) = wb.daemon() else { return };
        let sent = daemon.call_in_order::<Value>(Call::TerminalInput {
            terminal: self.id.clone(),
            data: String::from_utf8_lossy(bytes).into_owned(),
        });
        in_window(wb.bottom.owner, async move {
            if let Err(err) = sent.await {
                tracing::debug!("terminal input: {err:#}");
            }
        });
    }

    pub(super) fn view(&self, wb: &Workbench, focus: bool) -> View {
        let wb = wb.clone();
        let grid = self.clone();
        let self_wb = wb.clone();
        if focus {
            let grid = self.clone();
            request_animation_frame(move |_| {
                if let Some(api) = grid.api() {
                    api.focus();
                }
            });
        }
        provide_context(self.buffer.clone());
        view().size_full().p(px(look::GAP_6)).child(
            ghostty_terminal()
                .component_ref(&self.component)
                .test_id(if self.read_only {
                    "job-log"
                } else {
                    "terminal-grid"
                })
                .native_renderer(true)
                .transparent(true)
                .read_only(self.read_only)
                // General's code font, as the editor and the Console have.
                .font_family(look::picked_code_font)
                .ligatures(look::code_ligatures)
                .font_size(move || px(look::code()))
                .line_height(move || px(look::code_line()))
                .on_data({
                    let wb = wb.clone();
                    let grid = grid.clone();
                    move |bytes: &Vec<u8>| grid.input(&wb, bytes)
                })
                .on_resize(move |event: &GhosttyTerminalEvent| {
                    if !grid.read_only
                        && let GhosttyTerminalEvent::Resize(cols, rows) = *event
                        && let Some(daemon) = wb.daemon()
                    {
                        // Queue resize with keystrokes so a full-screen app
                        // uses the dimensions the current click was in.
                        let done = daemon.call_in_order::<Value>(Call::ResizeTerminal {
                            terminal: grid.id.clone(),
                            cols: cols as u16,
                            rows: rows as u16,
                        });
                        in_window(wb.bottom.owner, async move {
                            let _ = done.await;
                        });
                    }
                })
                .on_open_link({
                    let wb = self_wb.clone();
                    let cwd = self.cwd.clone();
                    let read_only = self.read_only;
                    move |link: &sandhill_terminal::Link| {
                        if !read_only {
                            super::terminal_links::open(&wb, &cwd, link);
                        }
                    }
                })
                .on_title_change({
                    let title = self.title;
                    move |name: &SharedString| title.set(name.to_string())
                }),
        )
    }
}

#[derive(Clone, PartialEq)]
struct Shell {
    grid: Grid,
    number: u32,
    exit: Signal<Option<TerminalExit>>,
}

#[derive(Clone)]
pub struct Terminals {
    shells: Signal<Vec<Shell>>,
    active: Signal<Option<String>>,
    loading: Signal<bool>,
    loaded: Signal<bool>,
    error: Signal<Option<String>>,
    serial: Signal<u32>,
    /// The bar's room for the terminals' tabs, and the width they need, in
    /// points: short of room they fold into one capsule ([`folds`]).
    room: Signal<f32>,
    need: Signal<f32>,
    /// The folded tabs' list, open.
    list: Signal<bool>,
}

impl Terminals {
    pub(super) fn new() -> Self {
        Self {
            shells: signal(Vec::new()),
            active: signal(None),
            loading: signal(false),
            loaded: signal(false),
            error: signal(None),
            serial: signal(0),
            room: signal(0.0),
            need: signal(0.0),
            list: signal(false),
        }
    }

    pub(super) fn reset(&self, wb: &Workbench) {
        for shell in self.shells.get_untracked() {
            unsubscribe_terminal(wb, shell.grid.id);
        }
        self.shells.set(Vec::new());
        self.active.set(None);
        self.loading.set(false);
        self.loaded.set(false);
        self.serial.set(0);
        self.error.set(None);
        self.list.set(false);
    }

    pub(super) fn open(&self, wb: &Workbench) {
        if !wb.trusted() || self.loaded.get_untracked() || self.loading.get_untracked() {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        self.loading.set(true);
        self.error.set(None);
        let wb = wb.clone();
        let terminals = self.clone();
        let epoch = wb.bottom.epoch();
        in_window(wb.bottom.owner, async move {
            let listed = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals).await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            terminals.loading.set(false);
            match listed {
                Ok(listed) => {
                    terminals.loaded.set(true);
                    for info in listed.into_iter().filter(|info| {
                        info.kind == TERMINAL_SHELL
                            && info.running
                            && info.project.as_ref() == Some(&project)
                    }) {
                        terminals.add(&wb, info);
                    }
                    if terminals.shells.with_untracked(Vec::is_empty) {
                        terminals.start(&wb);
                    }
                }
                Err(err) => terminals.error.set(Some(format!(
                    "Could not find this project's terminals: {err:#}"
                ))),
            }
        });
    }

    pub fn start(&self, wb: &Workbench) {
        if self.loading.get_untracked() || !require_trust(wb, "start a terminal") {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        self.loading.set(true);
        self.error.set(None);
        let wb = wb.clone();
        let terminals = self.clone();
        let epoch = wb.bottom.epoch();
        let started = daemon.call_in_order::<TerminalInfo>(Call::StartTerminal {
            kind: TERMINAL_SHELL.into(),
            cwd: Some(project.clone()),
            project: Some(project),
            cols: Some(80),
            rows: Some(24),
            options: Default::default(),
            prompt: None,
        });
        in_window(wb.bottom.owner, async move {
            let result = started.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            terminals.loading.set(false);
            match result {
                Ok(info) => {
                    terminals.loaded.set(true);
                    terminals.add(&wb, info);
                }
                Err(err) => terminals
                    .error
                    .set(Some(format!("Could not start the terminal: {err:#}"))),
            }
        });
    }

    fn add(&self, wb: &Workbench, info: TerminalInfo) {
        match wb.bottom.owner.run(|| Grid::new(&info, false)) {
            Ok(grid) => {
                // With none left the count starts again, so the terminal
                // that takes an ended one's place is "Terminal", not
                // "Terminal 2".
                if self.shells.with_untracked(Vec::is_empty) {
                    self.serial.set(0);
                }
                self.serial.update(|n| *n += 1);
                let shell = Shell {
                    grid: grid.clone(),
                    number: self.serial.get_untracked(),
                    exit: wb.bottom.owner.run(|| signal(info.exit)),
                };
                self.shells.update(|tabs| tabs.push(shell));
                self.active.set(Some(grid.id.clone()));
                grid.subscribe(wb, self.error);
            }
            Err(err) => self
                .error
                .set(Some(format!("Could not open the terminal: {err:#}"))),
        }
    }

    pub fn pick(&self, number: u32) {
        if let Some(id) = self.shells.with_untracked(|tabs| {
            tabs.iter()
                .find(|tab| tab.number == number)
                .map(|tab| tab.grid.id.clone())
        }) {
            self.active.set(Some(id));
        }
        self.list.set(false);
    }

    /// New Terminal under an ended shell's screen (Juanjose, 2026-12-14,
    /// Q1358): a new shell takes the ended one's place. The one terminal
    /// has no tab and so no × to close it with; until this is pressed its
    /// screen stays, so what it printed can be read.
    fn again(&self, wb: &Workbench, ended: String) {
        if self.loading.get_untracked() || !require_trust(wb, "start a terminal") {
            return;
        }
        // Both are sent in order: the ended one is gone before the new
        // one is added.
        self.close(wb, ended);
        self.start(wb);
    }

    /// The shown terminal's id.
    pub(super) fn active_id(&self) -> Option<String> {
        self.active.get_untracked()
    }

    /// The folded tabs' list, opened or closed.
    pub(super) fn toggle_list(&self) {
        self.list.update(|open| *open = !*open);
    }

    /// What the bar shows of the terminals, for the check aid: how many
    /// there are, whether their tabs are folded, and the points they have
    /// and need.
    pub(super) fn check_bar(&self) -> String {
        let count = self.shells.with_untracked(Vec::len);
        let (need, room) = (self.need.get_untracked(), self.room.get_untracked());
        format!(
            "terminals: {count}, tabs: {}, room {room}, need {need}",
            match bar_tabs(count, need, room) {
                BarTabs::None => "none",
                BarTabs::Tabs => "in the bar",
                BarTabs::Folded => "folded",
            }
        )
    }

    pub(super) fn close(&self, wb: &Workbench, id: String) {
        let Some(daemon) = wb.daemon() else { return };
        let terminals = self.clone();
        let epoch = wb.bottom.epoch();
        let state = wb.bottom.clone();
        let done = daemon.call_in_order::<Value>(Call::CloseTerminal {
            terminal: id.clone(),
        });
        in_window(wb.bottom.owner, async move {
            let result = done.await;
            if state.epoch() != epoch {
                return;
            }
            if let Err(err) = result {
                terminals
                    .error
                    .set(Some(format!("Could not close the terminal: {err:#}")));
                return;
            }
            let mut tabs = terminals.shells.get_untracked();
            let Some(index) = tabs.iter().position(|tab| tab.grid.id == id) else {
                return;
            };
            tabs.remove(index);
            batch(|| {
                if terminals.active.get_untracked().as_ref() == Some(&id) {
                    let next = tabs.get(index).or_else(|| tabs.last());
                    terminals.active.set(next.map(|tab| tab.grid.id.clone()));
                }
                terminals.shells.set(tabs);
            });
        });
    }

    pub(super) fn event(&self, wb: &Workbench, event: &TerminalEvent) {
        let shell = self.shells.with_untracked(|tabs| {
            tabs.iter()
                .find(|tab| tab.grid.id == event.terminal)
                .cloned()
        });
        if let Some(shell) = shell {
            shell.grid.feed(wb, event);
            if let Some(exit) = &event.exit {
                shell.exit.set(Some(exit.clone()));
            }
        }
    }

    pub fn active_api(&self) -> Option<Rc<GhosttyTerminalApi>> {
        let active = self.active.get_untracked()?;
        self.shells
            .with_untracked(|shells| shells.iter().find(|s| s.grid.id == active)?.grid.api())
    }
}

/// How the bar shows the terminals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarTabs {
    /// One terminal, or none: no tab. The bar's "Terminal" names it.
    None,
    /// Two or more: their tabs, in the bar.
    Tabs,
    /// Two or more whose tabs don't fit: one capsule that lists them.
    Folded,
}

/// What the bar shows for `count` terminals whose tabs need `need` points
/// where the bar has `room` (Juanjose, 2026-12-14, Q1354–Q1356).
fn bar_tabs(count: usize, need: f32, room: f32) -> BarTabs {
    if count < 2 {
        BarTabs::None
    } else if folds(need, room) {
        BarTabs::Folded
    } else {
        BarTabs::Tabs
    }
}

/// Whether tabs that need `need` points fold where there are `room`. Half
/// a point is given, so a rounding in the layout folds nothing.
fn folds(need: f32, room: f32) -> bool {
    need > room + 0.5
}

/// A terminal's name: the title its shell set, or "Terminal", "Terminal 2"…
fn tab_name(title: &str, number: u32) -> String {
    if title.trim().is_empty() || title == "Terminal" || title == "Shell" {
        if number == 1 {
            "Terminal".into()
        } else {
            format!("Terminal {number}")
        }
    } else {
        title.to_string()
    }
}

/// The folded capsule at its narrowest: its room either side, its chevron
/// and the gap before it, with no name (as the Console's kernel picker).
fn list_least() -> f32 {
    2.0 * look::TAB_PAD + look::GAP_4 + look::icon_small()
}

/// The room the divider before the terminals' tabs takes
/// (`look::capsule_divider`: 1 point with 3 either side).
const DIVIDER: f32 = 7.0;

/// What the Terminal puts in the Console panel's bar while it is in front
/// (Juanjose, 2026-12-14, Q1354–Q1356), as the Console puts its kernel
/// picker and buttons there: with two or more terminals a divider and
/// their tabs, the picked one with its ×; then "+" at the right, beside
/// the fold button. Tabs that don't fit fold into one capsule naming the
/// picked terminal, as the Console's kernel picker, whose list has every
/// terminal with its × and New Terminal. Short of room these give way
/// before the Console, Terminal and Jobs tabs do.
pub(super) fn tools(wb: &Workbench) -> View {
    let terminals = wb.bottom.terminals.clone();
    let (shells, room, need, list) = (
        terminals.shells,
        terminals.room,
        terminals.need,
        terminals.list,
    );
    let project = wb.project;
    // A folder not opened or not trusted has no terminal to add or pick.
    let usable = computed(move || project.with(|p| p.as_ref().is_some_and(|p| p.trusted)));
    let shown = computed(move || {
        if usable.get() {
            bar_tabs(shells.with(Vec::len), need.get(), room.get())
        } else {
            BarTabs::None
        }
    });
    // The bar is built again when the Terminal comes back in front: a
    // list left open behind another tab does not open again by itself.
    if list.get_untracked() {
        list.set(false);
    }
    let anchor = element_ref();
    let new = wb.clone();
    let tabs_wb = wb.clone();
    let capsule_wb = wb.clone();
    let list_wb = wb.clone();
    effect(move || {
        if shown.get() != BarTabs::Folded {
            list.set(false);
        }
    });
    view()
        .flex_grow(1.0)
        .flex_shrink(1000.0)
        .min_w(move || {
            px(match shown.get() {
                BarTabs::None => look::tab_track(),
                _ => DIVIDER + list_least() + look::tab_track(),
            })
        })
        .flex_row()
        .items_center()
        .test_id("terminal-tools")
        .child(when(
            move || shown.get() != BarTabs::None,
            || look::capsule_divider().flex_none(),
        ))
        .child(
            // The tabs' room. They are laid out at their own width whether
            // they show or not, so the bar knows when they fit again.
            view()
                .flex_1()
                .min_w(px(0.0))
                .h(move || px(look::tab_track()))
                .relative()
                .overflow_hidden()
                .flex_row()
                .items_center()
                .on_layout(move |b: &Bounds<Points>| {
                    if room.get_untracked() != b.size.width.0 {
                        room.set(b.size.width.0);
                    }
                })
                .child(when(
                    move || shown.get() != BarTabs::None,
                    move || {
                        let wb = tabs_wb.clone();
                        dynamic(move || tabs_row(&wb, shown.get() == BarTabs::Tabs))
                    },
                ))
                .child(when(
                    move || shown.get() == BarTabs::Folded,
                    move || folded_capsule(&capsule_wb, anchor),
                )),
        )
        .child(when(
            move || usable.get(),
            move || {
                let new = new.clone();
                icon_button("add", "New Terminal")
                    .test_id("terminal-new")
                    .on_press(move || new.bottom.terminals.start(&new))
            },
        ))
        .child(when(
            move || list.get() && shown.get() == BarTabs::Folded,
            move || terminal_list(&list_wb, anchor),
        ))
}

/// The terminals' tabs at their own width, at the left of their room.
/// `live`: they show and take presses; otherwise they are only measured,
/// behind the folded capsule.
fn tabs_row(wb: &Workbench, live: bool) -> View {
    let terminals = wb.bottom.terminals.clone();
    let shells = terminals.shells;
    let need = terminals.need;
    let wb = wb.clone();
    let row = view()
        .absolute()
        .left(px(0.0))
        .top(px(0.0))
        .bottom(px(0.0))
        // Wider than any bar, so the tabs keep their own width inside it.
        .w(px(look::TERMINAL_TABS_SPAN))
        .flex_row()
        .items_center()
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_none()
                .test_id(if live {
                    "terminal-tabs"
                } else {
                    "terminal-tabs-measured"
                })
                .on_layout(move |b: &Bounds<Points>| {
                    if need.get_untracked() != b.size.width.0 {
                        need.set(b.size.width.0);
                    }
                })
                .child(each(
                    move || shells.get(),
                    |shell| shell.grid.id.clone(),
                    move |row, _| terminal_tab(&wb, row.get_untracked(), live),
                )),
        );
    if live {
        row
    } else {
        row.opacity(0.0).pointer_events(PointerEvents::None)
    }
}

/// The folded tabs: one capsule naming the picked terminal, with a
/// chevron, as the Console's kernel picker. A press lists the terminals.
fn folded_capsule(wb: &Workbench, anchor: ElementRef) -> View {
    let p = look::palette();
    let terminals = wb.bottom.terminals.clone();
    let (shells, active, list) = (terminals.shells, terminals.active, terminals.list);
    let name = computed(move || {
        let id = active.get();
        shells.with(|tabs| {
            tabs.iter()
                .find(|tab| Some(&tab.grid.id) == id.as_ref())
                .map(|tab| tab_name(&tab.grid.title.get(), tab.number))
                .unwrap_or_else(|| "Terminal".into())
        })
    });
    look::capsule(look::tab_track())
        .px(px(look::TAB_PAD))
        .gap(px(look::GAP_4))
        // Short of room its name gives way, never its chevron.
        .flex_shrink(1.0)
        .min_w(move || px(list_least()))
        .overflow_hidden()
        .element_ref(&anchor)
        .test_id("terminal-list")
        .tooltip(look::tip("Terminals"))
        .label("Terminals")
        .focus_visible(look::focus_ring)
        .style_when(move || list.get(), move |s| s.bg(p.ink(look::ON_TINT)))
        .on_press(move || list.set(!list.get_untracked()))
        .child(
            text(move || name.get())
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .flex_shrink(1.0)
                .min_w(px(0.0))
                .text_size(move || px(look::small())),
        )
        .child(icon("chevron.down", look::icon_small, p.muted).flex_shrink_0())
}

/// The folded capsule's list, a menu under it: every terminal, the picked
/// one tinted with its check, each with its ×; then New Terminal. A press
/// outside or Escape closes it.
fn terminal_list(wb: &Workbench, anchor: ElementRef) -> impl IntoElement + use<> {
    let terminals = wb.bottom.terminals.clone();
    let (shells, active, list) = (terminals.shells, terminals.active, terminals.list);
    look::on_escape(move || list.set(false));
    let rows_wb = wb.clone();
    let new = wb.clone();
    overlay()
        .anchor(&anchor)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(look::GAP_4))
        .on_press_outside(move |_: &Point<Points>| list.set(false))
        .child(
            look::menu()
                .w(px(look::TERMINAL_LIST_WIDTH))
                .test_id("terminal-menu")
                .child(dynamic(move || {
                    let picked = active.get();
                    let mut rows = view().gap(px(look::GAP_2));
                    for shell in shells.get() {
                        let on = picked.as_ref() == Some(&shell.grid.id);
                        rows = rows.child(list_row(&rows_wb, &shell, on));
                    }
                    rows
                }))
                .child(look::menu_separator())
                .child(
                    look::menu_row(Some("add"), "New Terminal", None, false)
                        .test_id("terminal-menu-new")
                        .on_press(move || {
                            list.set(false);
                            new.bottom.terminals.start(&new);
                        }),
                ),
        )
}

/// A terminal's row in the folded capsule's list: its check while it is
/// the picked one, its name, and its × at the right.
fn list_row(wb: &Workbench, shell: &Shell, picked: bool) -> View {
    let p = look::palette();
    let terminals = wb.bottom.terminals.clone();
    let number = shell.number;
    let id = shell.grid.id.clone();
    let title = shell.grid.title;
    let close = wb.clone();
    let row = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .pl(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .gap(move || px(look::icon_gap()))
                .role(AccessibilityRole::Menuitem)
                .test_id(&format!("terminal-menu-{number}"))
                .on_press(move || terminals.pick(number))
                .child(
                    view()
                        .w(move || px(look::icon()))
                        .flex_none()
                        .child(picked.then(|| icon("check", look::icon, p.text))),
                )
                .child(
                    text(move || tab_name(&title.get(), number))
                        .flex_1()
                        .min_w(px(0.0))
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                ),
        )
        .child(
            look::close_button()
                .tooltip(look::tip("Close Terminal"))
                .test_id(&format!("terminal-menu-close-{number}"))
                .on_press(move || close.bottom.terminals.close(&close, id.clone())),
        );
    if picked {
        row.bg(p.ink(look::MENU_TINT))
    } else {
        row
    }
}

pub(super) fn pane(wb: &Workbench) -> View {
    let terminals = wb.bottom.terminals.clone();
    let body = wb.clone();
    view().flex_1().min_h(px(0.0)).child(dynamic(move || {
        let p = look::palette();
        let terminal = terminals.active.get();
        let displayed = terminals.shells.with_untracked(|tabs| {
            tabs.iter()
                .find(|t| Some(&t.grid.id) == terminal.as_ref())
                .cloned()
        });
        let error = terminals.error;
        let mut content = view()
            .flex_1()
            .min_h(px(0.0))
            .relative()
            .child(dynamic(move || error.get().map(|e| note(e, p.err))));
        if let Some(shell) = displayed {
            let exit = shell.exit;
            let ended = shell.grid.id.clone();
            let again = body.clone();
            content = content
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(shell.grid.view(&body, true)),
                )
                .child(dynamic(move || {
                    exit.get().map(|e| {
                        let message = match (e.code, e.signal) {
                            (Some(code), _) => format!("Shell exited ({code})"),
                            (_, Some(signal)) => format!("Shell stopped (signal {signal})"),
                            _ => "Shell ended".into(),
                        };
                        // The ended shell's screen stays above this line,
                        // and New Terminal puts a new shell in its place
                        // (Juanjose, 2026-12-14, Q1358).
                        let (again, ended) = (again.clone(), ended.clone());
                        view()
                            .flex_row()
                            .items_center()
                            .flex_none()
                            .pr(px(look::PANE_PAD_X))
                            .pb(px(look::GAP_4))
                            .test_id("terminal-ended")
                            .child(note(message, p.muted))
                            .child(
                                button("New Terminal", false)
                                    .test_id("terminal-again")
                                    .on_press(move || {
                                        again.bottom.terminals.again(&again, ended.clone())
                                    }),
                            )
                    })
                }));
        } else if terminals.loading.get() {
            content = content.child(note("Starting the terminal…", p.muted));
        } else if body.project.with(Option::is_none) {
            content = content.child(note("Open a project to start a terminal in it.", p.muted));
        } else if body
            .project
            .with(|p| p.as_ref().is_some_and(|p| !p.trusted))
        {
            content = content.child(note("Trust this folder to start a terminal.", p.muted));
        }
        content
    }))
}

/// A terminal's tab in the bar: its name, at most `look::TERMINAL_TAB_MAX`
/// wide, and after the picked one its ×. Only measured while `live` is
/// false: then it takes no presses.
fn terminal_tab(wb: &Workbench, shell: Shell, live: bool) -> View {
    let pick = wb.bottom.terminals.clone();
    let active = pick.active;
    let select = shell.number;
    let id = shell.grid.id;
    let close = wb.clone();
    let title = shell.grid.title;
    view().flex_none().child(dynamic(move || {
        let selected = active.with(|a| a.as_ref() == Some(&id));
        let id = id.clone();
        let close = close.clone();
        let pick = pick.clone();
        let name = tab_name(&title.get(), select);
        let tab = look::tab(&name, selected).max_w(px(look::TERMINAL_TAB_MAX));
        let x = crate::look::close_button();
        view()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .child(if live {
                tab.test_id(&format!("terminal-{select}"))
                    .on_press(move || pick.pick(select))
            } else {
                tab
            })
            .child(if !selected {
                view().into_element()
            } else if live {
                x.tooltip(crate::look::tip("Close Terminal"))
                    .test_id("terminal-close")
                    .on_press(move || close.bottom.terminals.close(&close, id.clone()))
                    .into_element()
            } else {
                x.into_element()
            })
    }))
}

#[cfg(test)]
mod tests {
    use super::{BarTabs, bar_tabs, folds, tab_name};

    /// Juanjose, 2026-12-14 (Q1354, Q1355): one terminal has no tab; from
    /// two on their tabs are in the bar, whatever the room, until they
    /// don't fit (Q1356), when they fold into one capsule.
    #[test]
    fn one_terminal_has_no_tab_and_tabs_that_do_not_fit_fold() {
        for (need, room) in [(0.0, 0.0), (400.0, 100.0), (100.0, 400.0)] {
            assert_eq!(bar_tabs(0, need, room), BarTabs::None);
            assert_eq!(bar_tabs(1, need, room), BarTabs::None);
        }
        for count in 2..6 {
            assert_eq!(bar_tabs(count, 400.0, 520.0), BarTabs::Tabs);
            assert_eq!(bar_tabs(count, 400.0, 400.0), BarTabs::Tabs);
            assert_eq!(bar_tabs(count, 400.0, 399.0), BarTabs::Folded);
            assert_eq!(bar_tabs(count, 400.0, 0.0), BarTabs::Folded);
        }
        // Before the first layout nothing is known: the tabs show.
        assert_eq!(bar_tabs(3, 0.0, 0.0), BarTabs::Tabs);
        // A rounding of the layout folds nothing.
        assert!(!folds(400.2, 400.0));
        assert!(folds(401.0, 400.0));
    }

    #[test]
    fn a_terminal_is_named_by_its_shell_or_its_number() {
        assert_eq!(tab_name("", 1), "Terminal");
        assert_eq!(tab_name("Terminal", 1), "Terminal");
        assert_eq!(tab_name("Shell", 3), "Terminal 3");
        assert_eq!(tab_name("  ", 2), "Terminal 2");
        assert_eq!(
            tab_name("ana@lab-server: ~/rnaseq/counts", 2),
            "ana@lab-server: ~/rnaseq/counts"
        );
    }
}
