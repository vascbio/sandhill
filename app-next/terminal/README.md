# Sandhill terminal for nsh

This crate supplies Sandhill's Ghostty-backed terminal for macOS. Both
renderers use the same Ghostty emulator and key encoder. The app connects
them to a running program by passing output bytes to
`GhosttyTerminalApi::write` and handling the component's data and resize
events.

The default renderer uses nsh's `Terminal` view. For the single AppKit
grid, register `register_native_terminal(&options.components)` before
opening the window and set `native_renderer(true)` on the terminal.

## Run the example

From `app-next/`, with Zig 0.17 on the path:

```sh
GHOSTTY_VT_FROM_SOURCE=1 cargo build --locked -p sandhill-next-terminal --example terminal
../app/target/debug/examples/terminal --native
```

The example opens a single window with the user's login shell. Omit
`--native` to use nsh's built-in row drawing. The example shares the app’s build folder and lockfile.

Add `--check SCREENSHOT_DIR` to run a recursive listing of `/usr`, a burst
of eight more listings, a fast progress redraw, and Vim. The check also
opens htop when the login shell can find it. The example creates window
screenshots, logs timings, and closes when the checks finish. Set
`NSH_FPS=hidden` to log nsh's frame timings without overlaying the window.

## Reused code and licences

The cell-to-row conversion, dirty-row tracking, key mapping, modifier
conversion, and Ghostty key-encoder setup are adapted from
`app/vendor/gpui-cn/src/terminal/core.rs` at gpui-cn 0.9.0. That file credits
Herdr. Both of gpui-cn's licence files accompany the adapted code in
this crate. The Ghostty 1.0.1 library is reached through the same
`ghostty-vt` 0.9.0 bindings and underlying `ghostty-vt-sys` as the old app.

## Stop-point result, 2026-11-24

The single AppKit grid passed on the 60 Hz Mac used for this check. Both
runs used a 1650 × 962-point content area and a 208 × 52-cell grid.

| Check | nsh rows | Native grid |
| --- | ---: | ---: |
| One `ls -R /usr` (shell time) | 2.36 s | 0.88 s |
| Eight consecutive listings (6.23 MB) | 15.03 s | 7.32 s |
| Frame rate during the steady listing burst | 26–31 fps | 60 fps |
| Main-thread frame cost, 95th percentile during the burst | 47–54 ms | 5.4–5.5 ms |
| Progress bar at 120 requested updates per second | Display stayed on earlier listing output | 577 paints in 9.74 s, with a 0.78 ms 95th-percentile paint cost |

The shell measures one listing with `time -p`. The burst time runs from
sending the command until Ghostty has processed its final marker. Frame
rates and main-thread frame costs come from nsh's performance log in the
steady part of the burst. The native grid also logs individual paints at
the `terminal_draw=trace` level.

Vim showed line numbers, syntax colours, a cursor, and the full-width
status line with both renderers. The example sent AppKit arrow, letter,
Escape, and Return events to edit the second line and exit Vim, then
checked that the shell returned. The login shell could not find htop.

The main window uses the native grid, with Ghostty scrollback, selection,
and full-screen mouse reporting. Hold Shift to select text in a program
that tracks the mouse. Inline terminal images remain outside this port.
