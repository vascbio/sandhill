# Sandhill's copy of nsh-base 0.12.0

Source: the crates.io release `nsh-base` 0.12.0 (<https://github.com/longbridge/nsh>,
<https://nsh.dev>), Apache-2.0 (its `Cargo.toml`; the licence text is
`LICENSE-APACHE`, beside this file), used through `[patch.crates-io]` in
`app/Cargo.toml` (first 0.6.1 on 2026-11-24, phase 2 of
`docs/design/done/nsh-rewrite-plan.md`, which allows a patched copy of an nsh crate
when Sandhill needs a change nsh does not have yet; copied again from 0.7.0
and the changes re-applied on 2026-11-24; moved to 0.7.1 on 2026-11-25;
copied again from 0.8.1 and every change re-applied on 2026-12-04;
copied again from 0.9.0 and every change re-applied on 2026-12-11,
Q1239; from 0.10.0 on 2026-12-16; from 0.11.0 on 2026-12-25; from 0.11.1 on
2026-12-30), and from 0.12.0 on 2026-12-30
(`docs/design/nsh-0.12.0-upgrade.md`).

The release's `tests/` folder and `Cargo.lock` are left out, with the
`[[test]]` entries of `Cargo.toml` that point into `tests/`
(Juanjose, 2026-12-04, `docs/design/less-code-plan.md`). Leave them out
again when the copy is made from a newer release.

Every file is the release's, unchanged, except the files below and
those left out above. In `src/editor/completion.rs`, the release's snippet
session (`SnippetSession`) and the unit tests specific to it are left out too:
Sandhill's walk (`snippet::Walk`, below) takes its place, as it took
0.8.1's. With the session goes the menu of a blank's choices that 0.12.0 gave
it: the walk puts the first choice in, as before.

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
- `src/editor/mod.rs`: exports `EditorCompletionLook`; and
  `EditorApi::scroll_offset_tracked`, the scroll offset read reactively,
  so the CSV's pinned header row follows the text's scrolling (added
  2026-11-25; nsh's `scroll_offset` reads it untracked). 0.8 added an
  `onScroll` event (`EditorEvent::Scroll`), but no tracked read, nor has
  0.12.0: kept.
- `src/editor/view.rs`: every editor's caret is a text field's, as
  `RichEditor` draws its own (1.5 points on whole device pixels, one em
  tall in the middle of its row), in place of the 2-point bar the row's
  full height (Sandhill's one caret wherever code is typed, 2026-11-26),
  with the test id `editor-caret`. Since 0.8 each caret has its own row's
  height (rows can be taller than a line); the caret is centred in that,
  and as much taller as the row is, so it is one em of a heading's text too
  (2026-12-25, phase 5 of `docs/design/done/quarto-page-plan.md`).
- `src/editor/mod.rs` and `src/editor/completion.rs`:
  `EditorApi::text_revision_tracked` and
  `EditorApi::completion_open_tracked`, the text's revision and whether
  the completion list shows, read reactively (Sandhill's signature hint
  goes when the text before its call changes, and waits while the list
  could cover it); the list's box has the test id `editor-completion`.
- `src/editor/snippet.rs`, `src/editor/completion.rs`,
  `src/editor/controller.rs` and `src/editor/mod.rs`: blanks the app can
  drive (2026-12-04, phase 1 of `docs/design/completion-blanks-plan.md`).
  A snippet's walk (`snippet::Walk`, with its tests) keeps, per snippet,
  its stops, the one Tab is on, which were typed into, and the whole text
  it inserted.
  - `EditorApi` gains, outside the methods JS sees: `snippet_walk` and
    `snippet_walk_tracked` (the blanks' places, which is current, which
    were typed into; the second read reactively), `snippet_step` (Tab and
    Shift+Tab), `snippet_select` (make a blank current), `end_snippet`,
    `insert_snippet` (a snippet over a range, walked), `accept_completion`
    (the list's selected item) and `completion_open` (untracked).
  - `EditorSnippetKeys`, given to the editors below with
    `provide_context`: while a walk lasts, the editor binds Tab, Shift+Tab
    and Escape with `OverFocused::Always`, so they win over every other
    binding of those keys (the list's, the editor's Escape that collapses
    a selection, the app's), and hands each to the app with the editor's
    methods. The app decides at the press. The list then binds no Tab
    while a walk is on (the walk's keys would win anyway). Without the
    context the editor binds the walk's keys as before.
  - The blank Tab is on grows with what is typed at either of its edges
    (0.8.1 kept text typed at a blank's end out of it, so a third letter
    typed there ended the walk); the other blanks keep it out. 0.9.0's
    own session grows it too, but the walk replaces that session whole,
    for the calls above, so this stays part of the walk.
  - The walk survives a suggestion accepted inside the blank Tab is on:
    its edit moves the blanks (an accepted item's edit no longer skips
    them), and a suggestion with blanks of its own is walked first, then
    the outer walk goes on. Accepted elsewhere, it ends the walk as before.
  - The walk ends sooner: when Tab reaches its final stop (`$0`, else the
    text's end), so the next Tab is an ordinary one; when the caret leaves
    the text the snippet inserted; and when the app sets the text through
    `set_value`, as it already did through `value`.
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
  0.9 gave headings an `align`; the heading sizes keep it. A picture in a
  line that is taller than the line has the corners of one on its own
  (2026-12-31): since 0.12.0 pictures that touch are in a line too, and in Dark
  a figure's white corners were square beside the round ones of the next.
  A view remembers the sizes of its pictures, and which failed to load
  (2026-12-31). The paragraph around a picture is made again by each of the
  next words of a reply being written: the picture had no room until nsh
  told its size again, and blinked, and one that failed, which nsh tells an
  image once, stood empty, without its name (`app/tests/agent_pictures.rs`);
  so did one that could be had later. Pictures are asked for as often as
  before.
  `image_blocks` (2026-12-31) tells the app of each block that holds an
  image, with a ref to a view around the block and the images' addresses
  (`sources`): the AI pane, notebooks and Markdown files measure it, to keep
  in place what is read under a picture that comes or changes
  (`app/src/agents/follow.rs`, `app/src/editor/page_scroll.rs`), and only
  the files of the pictures in sight are looked at. Without it a block is
  made as nsh makes it, with no view around it. Its `asks` lets the app say
  that only other pictures of a block changed: a picture of the web isn't
  asked for once more because a file of the project beside it was drawn
  again.
- `src/editor/controller.rs`, `src/editor/view.rs` and
  `src/editor/mod.rs`: an `EditorReadOnlyTyping` an app gives the editors
  below it with `provide_context`. A read-only editor hands it what is
  typed there (a line break excepted) in place of dropping it (2026-12-03:
  the Console's old runs send typing to its prompt). Since 0.10.0 the
  native input under a read-only editor is itself read-only, so nothing
  typed there reached the editor; with this context that input stays one
  that takes typing (2026-12-25, with a real key in
  `app/tests/long_output.rs`). Without the context, typing in a read-only
  editor does nothing, as before.
- `src/rich_editor/view/mod.rs`: a `RichEditorShortcuts`, a Rust shortcut
  handler an app gives a RichEditor through its parent context with
  `provide_context`; returning true takes the key before the editor
  inserts text or moves its caret. Sandhill's conversation composer uses it
  to send on Enter, move through mentions and recall earlier prompts.
- `src/rich_editor/view/controller.rs`: the editor reads that context and
  asks it first about each key.
- `src/rich_editor/view/mod.rs`: `RichEditorApi::copy`, `cut` and
  `select_all`, Rust only (not methods JS sees), which run what Command+C,
  Command+X and Command+A run (2026-12-04). The editor takes the keyboard
  through its sink, an empty native input, so the Mac's Edit ▸ Copy, Cut
  and Select All reached that input: greyed out, or selecting nothing.
  Sandhill's Edit menu runs these in the chat box instead
  (`app/src/editor/edit_menu.rs`). nsh 0.8.1's ref offers no clipboard
  commands (checked 2026-12-04), nor does 0.9.0's (checked 2026-12-11:
  its new right-click edit menu has no Rust call), nor 0.12.0's
  (checked 2026-12-30).
- `src/data_table/mod.rs` and `src/data_table/controller.rs`: a
  `DataTable` event, `FocusChange(bool)` (`onFocusChange`), when the table
  takes the keyboard or gives it up (2026-12-04,
  `docs/design/explorer-copy-plan.md`). Its keys act only while it has
  the keyboard, and nsh tells an app nothing of it, so Sandhill binds its
  own ⌘C (a block of cells, where nsh copies one cell), ⌘A and Shift-arrows
  for the table only for as long. nsh 0.8.1 has no such event (checked
  2026-12-04), nor has 0.9.0 (checked 2026-12-11) or 0.12.0 (checked
  2026-12-30). 0.9.0's table copies a
  block of cells itself, extends it with Shift and the arrows, and leaves
  on Tab at its edges and on Escape; each way out still passes through
  `set_focus`, so the event follows them. Sandhill's own keys are bound
  over the table's (`OverFocused::Always`), as before.

- `src/data_table/mod.rs` and `src/data_table/controller.rs`: four
  `DataTableApi` methods, Rust only (not methods JS sees), for a table
  that Sandhill masks and keeps the place of (2026-12-23,
  `app/src/look/wide.rs`; seven until 0.11.0, which has the other three,
  below). `column_tracked` (where a column starts and ends) is a signal:
  the table draws its cells apart from the layer that scrolls, so nsh's own
  `fading_edge_length` has nothing to fade, and Sandhill masks the table
  itself. `makes_tracked` says whether a cell is made, as one scrolled out
  of view isn't. `place_showing` works out the nearest place that shows a
  cell whole, a column that has to move stopping clear of the faded edge.
  `reveal_row` is the table's own keys' way to a row: one that shows stays
  where it is, where `scroll_to_row` brings it to the top. 0.12.0 has none
  of the four (checked 2026-12-30).
- `src/data_table/view.rs`: a line of a mouse's wheel moves a table by a row,
  both ways, as up to 0.11.1 (2026-12-31, `wheel_line_height` on its two scroll
  views). The table took the wheel itself then. 0.12.0's scroll views take it
  (#7881), and a line of theirs is AppKit's 10 points, half a row.
- `src/data_table/mod.rs`, `src/data_table/controller.rs` and
  `src/data_table/view.rs`: a `DataTable` prop, `start_offset`, where its
  body starts, as `contentOffset` is a scroll view's (2026-12-25,
  `app/src/look/wide.rs`). Explore makes the numbers table again at each
  change, and a new one starts at its top left: `scroll_to_offset` moves
  the two scroll views, and the cells follow only once those report back,
  so the table showed its start in between. With the prop the first cells
  drawn are the ones there. Sideways it needs the change to `src/mount.rs`
  in nsh-platform-macos's copy. 0.12.0 has no such prop (checked
  2026-12-30).

- `src/editor/mod.rs` and `src/editor/display.rs`: Sandhill can read the
  current lines of its blocks after an edit. The Quarto page uses its run
  blocks to keep the results under the original when a chunk is copied.
- `src/editor/buffer.rs`, `src/editor/controller.rs` and
  `src/editor/mod.rs`: `EditorApi::leave` takes out what an editor holds
  beside its text (`EditorKept`: its undo and redo steps, moved and not
  copied, its selections, folds and scroll) and `EditorApi::come_back`
  gives it to the next editor (2026-12-23). Sandhill makes a document's
  editors anew each time its tab shows (`app/src/editor/find.rs`), and an
  nsh editor starts with none of these; its ref can set the selections,
  folds and scroll, but not read or set the undo. The undo and folds are
  taken only by an editor of the same text. `EditorKept::place` gives only
  the selections and scroll, moved, to an editor of a changed text, while
  the undo waits with the text it goes with (2026-12-24).
- `src/editor/controller.rs`: the caret's blink runs under the editor's
  own owner, as its other tasks do, not under whatever called in
  (2026-12-23). A blink begun under an owner that outlives the editor went
  on after it was gone and wrote a disposed signal, which panics: seen when
  a file being typed in was coloured as another kind, which makes its
  editor again. The released 0.12.0 still does this.
- `src/editor/mod.rs`, `src/editor/state.rs` and `src/editor/display.rs`:
  `EditorApi::block_lines` reads the line each of the app's blocks is
  beside, which edits carry along, and `EditorApi::put_blocks_back` sets
  the blocks beside the lines `blocks` gives them (2026-12-24). An edit over
  the lines of several blocks leaves them all where it began; when `blocks`
  gives the same lines as before the edit, the release does not set them
  again, and a Quarto page's results stood above their code.
- `src/editor/data.rs`, `src/editor/state.rs` and `src/editor/view.rs`:
  `EditorBlock::keep` (default no): what was rendered for a block stays, and
  is hidden, while the block is out of view, in a fold or without room
  (2026-12-24, phase 4 of `docs/design/done/quarto-page-plan.md`). The release
  makes a block again each time it comes back into view, which for a web
  page under a Quarto chunk is a new page: a table's search or a plot's zoom
  was gone. For the same reason a block of a new height, or one now kept, is
  no longer rendered again: only the box around it changes. Kept blocks out
  of view lie hidden at the top of the rows, so they never make the text
  taller.
- `src/editor/mod.rs` and `src/editor/state.rs`:
  `EditorApi::blocks_in_view_tracked`, the blocks with a part on screen, read
  reactively (2026-12-24). The editor makes blocks a good way past the
  screen's edges; a web page starts only once it can be seen.
- `src/editor/display.rs`: a row draws its first 100,000 characters
  (`DRAWN_CHARS`), where the release stops at 10,000 since 0.11.1
  (2026-12-30): with Wrap off, a transcript's sequence on one line or a
  count table's header of some thousand cells was cut short by "⋯".
- `src/measured_language.rs` (new), `src/lib.rs`, `src/editor/controller.rs`
  and `src/editor/display.rs`: the editor measures its letters in the app's
  language, as its rows are drawn (2026-12-31, `app/tests/code_caret.rs`). It
  adds up the widths of single letters to place the caret, and nsh-core's
  `measure_text` measured them in no language. The Mac then goes by its own
  list of languages, and with Chinese on it a row of full-width marks is set
  closer together than Sandhill's rows draw them: each mark put the caret, and
  the input method's candidates, a third of a letter too far left (in SF Mono;
  Menlo was right). With Wrap on, a row with many marks broke too late, and its
  last letters lay past the editor's edge, unseen. Two parts, which go at
  different times:
  - The language is nsh's own change, made on its main on 2026-12-31 (#8592,
    commit `993495840`, for #8945). 0.12.0 does not have it: this part goes
    with the first release that does. nsh adds `measure_text_in_locale` to
    nsh-core, of which Sandhill has no copy. So the editor notes the language
    while it measures (`measured_in`), and the copy of nsh-platform-macos
    reads it there (`measured_language`). `forget_face_widths` is nsh's.
    Left out: its faster line breaking, which breaks at the same places, and
    its unrounded `measure_advance`.
  - A curly quote is measured between two ideographs. Each in a row of them
    is wider than one in code or in Chinese text (11 points and 8, at a size
    of 13), so with the language alone a line with quotes would be further
    off than before. nsh's change for this is open (#9126): this part stays
    until a release measures the quotes right.

  On a Mac set to Chinese the caret is as far off as before, and so it is
  with nsh's change.

## What went with 0.11.0

- **Replacement ranges carried through typing.** The release now carries a
  completion's range through the edits made while its list is open or its
  answer is pending (`map_offset` over the changes since the request), so
  Sandhill's own carrying went, with the typing changes that
  `src/editor/controller.rs` passed on for it. The release's rule for text
  typed at a range's two ends is used as it is.
- **The table's place.** `DataTableEvent::Scroll` gives the offset, the
  whole size and the size in view, and `scroll_to_offset` goes to a place
  (#7025). They took the place of `extent_tracked`, `place_tracked` and
  `scroll_to_place`: `app/src/look/wide.rs` keeps the event's numbers in
  signals of its own.

## What 0.12.0 already provides

Full-text replacement ends the active snippet through
`after_text_replaced` (since 0.10.0), so Sandhill uses that path for
`set_text`. The release also keeps read-only completion guards, so the
app-driven walk uses those where it replaces the upstream snippet session.
The rest of the completion, snippet and editor changes above still supply
Rust hooks or rendering the release does not have. It has no equivalent of
the code-block and Markdown sizing hooks, the composer's Rust key and
clipboard hooks, the table's focus event, what an editor keeps when it is
made again, or the lines and the keeping of its blocks. The DataTable's own
`copy` copies its own rectangle. Sandhill still needs the focus event to
route its table commands separately from the editor and Console. Return to
the crates.io release once nsh offers the same behavior.
