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

From this crate, with Zig 0.17 on the path:

```sh
GHOSTTY_VT_FROM_SOURCE=1 cargo build --locked --example terminal
target/debug/examples/terminal --native
```

The example opens a single window with the user's login shell. Omit
`--native` to use nsh's built-in row drawing. The example runs as a
binary in this crate's `target/` directory.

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
