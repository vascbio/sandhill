# Sandhill's copy of nsh-platform-macos 0.7.0

Source: the crates.io release `nsh-platform-macos` 0.7.0
(<https://github.com/longbridge/nsh>, <https://nsh.dev>), Apache-2.0 (its
`Cargo.toml`; the licence text is `LICENSE-APACHE`, beside this file), used
through `[patch.crates-io]` in `app-next/Cargo.toml` (first 0.6.1, copied
again from 0.7.0 and the change re-applied on 2026-11-24), as
`docs/design/nsh-rewrite-plan.md` allows for a fix Sandhill can't wait for.
Every file is the release's, unchanged, except the one below.

## Sandhill changes

- `src/surface.rs`, `Surface::frame` (which takes a third argument, `drawn`,
  since 0.7.0): a frame that arrives while the mounter is borrowed waits
  for the next one. Applying a batch can run a nested run loop: a window's
  `SetMode(Maximized)` calls AppKit's `zoom:`, which animates the frame in a
  run loop of its own, and the display link ticks inside it. That tick
  applied the next queued batch inside the one still holding the mounter,
  and `handle` panicked with "RefCell already borrowed" (`surface.rs:779`
  in 0.6.1), aborting Sandhill Next in about one launch in three. With the
  change, 30 launches in a row started cleanly, on 0.6.1 and again on 0.7.0.

nsh 0.7.0 still needs it (checked 2026-11-24): its new `await_layout`
skips a resize while the mounter is borrowed, but `frame` still ticks, and
so applies queued batches, inside a batch being applied. nsh's issue is
<https://github.com/longbridge/nsh/issues/3175>, still open. Return to the
crates.io release, and remove the patch, once nsh has the fix.
