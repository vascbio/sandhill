# Sandhill's copy of nsh-base 0.6.1

Source: the crates.io release `nsh-base` 0.6.1 (<https://github.com/longbridge/nsh>,
<https://nsh.dev>), Apache-2.0 (its `Cargo.toml`; the licence text is
`LICENSE-APACHE`, beside this file), used through `[patch.crates-io]` in
`app-next/Cargo.toml` (2026-11-24, phase 2 of
`docs/design/nsh-rewrite-plan.md`, which allows a patched copy of an nsh crate
when Sandhill needs a change nsh does not have yet). Every file is the
release's, unchanged, except the two below.

## Sandhill changes

- `src/editor/completion.rs`: an `EditorCompletionLook` an app gives the
  editors below it with `provide_context`. Its `kind` draws the completion
  list's kind column (width and element per kind), in place of the short
  muted words ("fn", "var"): Sandhill's lettered, coloured badges.
  Its `documentation` draws what shows beside the list for the selected
  item, in place of the item's `documentation` as plain text: Sandhill's
  own panel (Markdown, one fixed size with a resize corner, shown after a
  pause in typing or at once on Tab, filled by asking the language server).
  Without the context the list is exactly as before.
- `src/editor/mod.rs`: exports `EditorCompletionLook`.

The change is to be offered to nsh. Return to the crates.io release, and
remove the patch, once nsh offers the same.

- RichEditor accepts a Rust shortcut handler through its parent context.
  Sandhill's conversation composer uses it to send on Enter, navigate
  mentions and recall prompts before the editor changes the document.
