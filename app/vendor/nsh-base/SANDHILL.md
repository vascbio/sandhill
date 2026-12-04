# Sandhill's copy of nsh-base 0.8.1

Source: the crates.io release `nsh-base` 0.8.1 (<https://github.com/longbridge/nsh>,
<https://nsh.dev>), Apache-2.0 (its `Cargo.toml`; the licence text is
`LICENSE-APACHE`, beside this file), used through `[patch.crates-io]` in
`app/Cargo.toml` (first 0.6.1 on 2026-11-24, phase 2 of
`docs/design/done/nsh-rewrite-plan.md`, which allows a patched copy of an nsh crate
when Sandhill needs a change nsh does not have yet; copied again from 0.7.0
and the changes re-applied on 2026-11-24; moved to 0.7.1 on 2026-11-25;
copied again from 0.8.1 and every change re-applied on 2026-12-04). Every
file is the release's, unchanged, except the files below.

## Sandhill changes

- `src/editor/completion.rs`: an `EditorCompletionLook` an app gives the
  editors below it with `provide_context`. Its `kind` draws the completion
  list's kind column (width and element per kind), in place of the short
  muted words ("fn", "var"): Sandhill's lettered, coloured badges.
  Its `documentation` draws what shows beside the list for the selected
  item, in place of the item's `documentation` as plain text: Sandhill's
  own panel (Markdown, one fixed size with a resize corner, shown after a
  pause in typing or at once on Tab, filled by asking the language server).
  Its `surface` gives the list and that panel one box of the app's (the
  list then draws no box of its own) and `picked` the selected item's
  background in place of the accent (2026-11-26, Sandhill's floating
  surface). Without the context the list is exactly as before.
  Explicit replacement ranges are carried through typing and deletion,
  including edits made while the server's answer is pending. The range
  starts before text typed at its start and ends after text typed at its end.
  0.8 expands snippet items (`snippet.rs`) into that carried range.
- `src/editor/controller.rs`: passes typing changes to completion so the
  list can track those ranges. 0.8's step over an auto-closed character
  makes no edit and passes none.
- `src/editor/mod.rs`: exports `EditorCompletionLook`; and
  `EditorApi::scroll_offset_tracked`, the scroll offset read reactively,
  so the CSV's pinned header row follows the text's scrolling (added
  2026-11-25; nsh's `scroll_offset` reads it untracked). 0.8 added an
  `onScroll` event (`EditorEvent::Scroll`), but no tracked read: kept.
- `src/editor/view.rs`: every editor's caret is a text field's, as
  `RichEditor` draws its own (1.5 points on whole device pixels, one em
  tall in the middle of its row), in place of the 2-point bar the row's
  full height (Sandhill's one caret wherever code is typed, 2026-11-26),
  with the test id `editor-caret`. Since 0.8 each caret has its own row's
  height (rows can be taller than a line); the caret is centred in that.
- `src/editor/mod.rs` and `src/editor/completion.rs`:
  `EditorApi::text_revision_tracked` and
  `EditorApi::completion_open_tracked`, the text's revision and whether
  the completion list shows, read reactively (Sandhill's signature hint
  goes when the text before its call changes, and waits while the list
  could cover it); the list's box has the test id `editor-completion`.
- `src/text_view/view.rs`: `TextView`'s `body_size` and `code_family` let
  Sandhill set the document's body size and code font. With `body_size`
  set, code inherits the surrounding text's size (2026-11-25). Its
  `line_spacing` sets the text's line height in place of the reading 1.7
  (code blocks take it too), `heading_sizes` the four heading sizes in
  place of the fixed 27, 20, 17 and 15 (spaced 1.25, the font's own
  letter spacing, levels 4 to 6 muted), and `code_under` puts code spans
  and blocks that many points under the text around them, a heading's
  included (2026-11-26, Sandhill's Text design). Without these settings
  the sizes and font are nsh's. 0.8 moved the centring of an image in a
  line into `inline_image_shift`, which takes the spacing, and sizes
  the stand-in for a long list run it defers by the text's own line.
- `src/editor/controller.rs` and `src/editor/mod.rs`: an
  `EditorReadOnlyTyping` an app gives the editors below it with
  `provide_context`. A read-only editor hands it what is typed there (a
  line break excepted) in place of dropping it (2026-12-03: the Console's
  old runs send typing to its prompt). Without the context, typing in a
  read-only editor does nothing, as before.
- `src/rich_editor/view/mod.rs`: a `RichEditorShortcuts`, a Rust shortcut
  handler an app gives a RichEditor through its parent context with
  `provide_context`; returning true takes the key before the editor
  inserts text or moves its caret. Sandhill's conversation composer uses it
  to send on Enter, move through mentions and recall earlier prompts.
- `src/rich_editor/view/controller.rs`: the editor reads that context and
  asks it first about each key.
- `src/data_table/mod.rs` and `src/data_table/controller.rs`: a
  `DataTable` event, `FocusChange(bool)` (`onFocusChange`), when the table
  takes the keyboard or gives it up (2026-12-04,
  `docs/design/explorer-copy-plan.md`). Its keys act only while it has
  the keyboard, and nsh tells an app nothing of it, so Sandhill binds its
  own ⌘C (a block of cells, where nsh copies one cell), ⌘A and Shift-arrows
  for the table only for as long. nsh 0.8.1 has no such event (checked
  2026-12-04).

nsh 0.7.0 has none of these changes (checked 2026-11-24), nor has 0.7.1
(checked 2026-11-25), nor 0.8.1 (checked 2026-12-04: its completion list
has no app hook for kinds, documentation or its box, and still reads an
item's range against the text as it is when the item is accepted, not as
it was when asked; its editors drop typing
while read-only; its RichEditor offers Rust no key hook; its TextView has
no body size, code font, spacing or heading sizes). All are to be offered
to nsh. Return to the crates.io release, and remove the patch, once nsh
offers the same.
