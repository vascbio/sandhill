# One title bar, no status bar

Juanjose, 2026-11-23. Status: approved by Juanjose (2026-11-23) with every
recommended answer: messages in a bottom-right popup, CPU and memory at
the top of the device capsule's menu.

## Why

Juanjose, 2026-11-23: move the buttons after the traffic lights to the far
right, after the home button; move the device capsule from the status bar
to the title bar, after the traffic lights; no status bar; the AI usage goes
to Welcome's Usage page; other information from the status bar can go to a
popup when needed.

## What the status bar shows today (`app/src/view.rs`, `render_status`)

- the device capsule (name, connection dot, CPU and memory when wide);
- the Restricted chip when the folder isn't trusted;
- the progress of compressing or extracting files;
- the latest message: a problem in red with ×, or a notice in grey;
- the AI usage capsules (5h, 7d) at the right.

## What changes

**Title bar, left to right:** the traffic lights, the device capsule
(name and connection dot; its menu as today), the Restricted chip when
shown, then the project capsules in the middle as today. **Right end:** the
theme switch, the home button, then the buttons that sat after the traffic
lights: left panes, columns, AI pane, search, menu.

**No status bar.** The window's content reaches the bottom edge.

**AI usage** moves to Welcome's Usage page (the 5h and 7d limits of each
signed-in agent, as the capsules showed them). The "usage in the status
bar" setting goes away.

**CPU and memory** show in the device capsule's menu, at its top, for the
device the project is on.

**Messages and progress** appear in a small popup at the bottom right of
the window, over the panes:
- a problem stays until its × is clicked;
- a notice ("Find changed genes finished in 38 s") fades after a few
  seconds;
- compressing or extracting shows its progress there until it ends.
Several stack, newest at the bottom.

## Questions for Juanjose

1. Messages:
   - **Recommended:** the bottom-right popup described above.
   - Or a bell button at the right of the title bar that lists them, with a
     dot when something new arrived.
2. CPU and memory:
   - **Recommended:** at the top of the device capsule's menu.
   - Or not shown in the main window any more (Resources and Storage in
     Welcome still has them).

## How it is built

- `app/src/view/top_bar.rs`: the new order of the title bar.
- `app/src/view.rs`: `render_status` goes; its parts move to the title bar,
  the device menu and a new popup (`app/src/view/notices.rs`).
- `app/src/welcome/start_screen/usage.rs` (or where the Usage page is): the
  usage capsules.
- `app/src/prefs.rs`, `app/src/connection.rs`, `app/src/panes/machine.rs`:
  the usage setting goes.
- Docs: `docs/decisions/window.md` (title bar, status bar),
  `docs/decisions/agents.md` (where usage shows).

## Checks

App fmt, clippy and tests; then on Juanjose's screen: the title bar's order,
a problem and a notice popping up, the device menu's CPU and memory, the
Usage page.
