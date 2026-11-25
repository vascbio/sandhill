# Sandhill's copy of nsh-platform-macos 0.6.1

Source: the crates.io release `nsh-platform-macos` 0.6.1
(<https://github.com/longbridge/nsh>, <https://nsh.dev>), Apache-2.0 (its
`Cargo.toml`; the licence text is `LICENSE-APACHE`, beside this file), used
through `[patch.crates-io]` in `app-next/Cargo.toml` (2026-11-25), as
`docs/design/nsh-rewrite-plan.md` allows for a fix Sandhill can't wait for.
Every file is the release's, unchanged, except the one below.

## Sandhill changes

- `src/surface.rs`, `Surface::frame`: a frame that arrives while the
  mounter is borrowed waits for the next one. Applying a batch can run a
  nested run loop: a window's `SetMode(Maximized)` calls AppKit's `zoom:`,
  which animates the frame in a run loop of its own, and the display link
  ticks inside it. That tick applied the next queued batch inside the one
  still holding the mounter, and `handle` panicked with "RefCell already
  borrowed" (`surface.rs:779`), aborting Sandhill Next in about one launch
  in three. With the change, 30 launches in a row started cleanly.

nsh 0.7.0 and nsh's `main` (checked 2026-11-25) have the same code. The fix
is to be offered to nsh; return to the crates.io release, and remove the
patch, once nsh has it.
