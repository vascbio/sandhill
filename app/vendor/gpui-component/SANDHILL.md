# Sandhill's copy of GPUI Component 0.11.0

Source: the crates.io release `gpui-component` 0.11.0
(<https://github.com/longbridge/gpui-kit>), Apache-2.0 (`LICENSE-APACHE`),
used through `[patch.crates-io]` in `app/Cargo.toml` (Juanjose, 2026-11-13;
rebased from 0.9.1 on 2026-11-16: 0.10.0's files, with the five files below
kept as Sandhill had them plus 0.10's own small changes to them, the
`IntoElement` impls guarded by `#[cfg(not(feature = "gpui-fast"))]`;
rebased from 0.10.0 on 2026-11-24: 0.11.0's files with the changes below
merged back three ways. Upstream had changed six of them; only the
highlighter's imports clashed. 0.11 drops the guarded `IntoElement` impls
in `caret_anchored.rs` and `hover_popover.rs`, and adds a background drop of
syntax trees beside Sandhill's shared queries. Upstream has none of the
changes below yet, so all are kept).

## Sandhill changes

- `src/input/popovers/caret_anchored.rs`: caret-anchored menus (completion,
  code actions) open above the caret when they don't fit below it and there
  is more room above. The Console input sits at the bottom of the window, so
  its completion list was cut off by the window's edge. (0.10 now does this
  too; Sandhill's version stays, as it also keeps clear of the bars below.)
  Menus also stay clear of the bands `set_popup_insets` names (Sandhill's
  title and status bars; 2026-11-14). A side panel (the completion
  documentation) is placed after the menu, which is placed by its own size:
  right of it, else left, else under (over, when it opened upward), inside
  those bands.
- `src/input/mod.rs`: exports for the above.
- `src/input/popovers/completion_menu.rs` (2026-11-14): a lettered,
  coloured badge before each item says its kind. The documentation is a
  side panel of one size for every item (scrolling inside), so browsing
  never moves the list or the panel; its corner drags to resize it for the
  session. Clicks in it don't dismiss the menu. (2026-11-15) An item
  selected without documentation asks the editor's `CompletionDocs`
  (`set_completion_docs`) after 120 ms and shows the answer. The panel
  itself shows only 3 s after the last new items (typing), or at once
  where `show_completion_docs_now` (Tab) asked.
- `src/input/popovers/mod.rs` (2026-11-14): documentation renders as the AI
  pane's replies do, prose in the interface font and code blocks in the
  code font; fences that name no language take the editor's. (2026-11-15)
  Prose is 13px and code 12px.
- `src/input/popovers/hover_popover.rs` (2026-11-15): the hover popup
  sets the interface font (it inherited the editor's code font) and the
  popups' 13px, and its corner away from the text drags to resize it for
  the session.
- `src/input/input.rs` and `src/input/editor.rs` (2026-11-16):
  `extend_context_menu` adds items after the right-click menu's own (or a
  custom one's), for the editor's "Ask AI About Selection".
- `src/highlighter/highlighter.rs` (2026-11-17): share immutable compiled
  highlight/injection queries between editors of the same language, while
  retaining separate parsers and trees. Building Python's queries for each
  newly visible notebook cell stalled scrolling; grammar/query changes replace
  the cached template rather than reusing stale captures.
- `src/checkbox.rs` and `src/radio.rs` (2026-11-22): a disabled box or
  radio that is ticked keeps a readable mark: the neutral `secondary`
  fill with an `input` edge, and the mark in `muted_foreground` at full
  strength. Kit drew half-strength white on half-strength `primary`, which
  Juanjose couldn't make out in either theme (installed kits in R and Python).

Everything else is unchanged. Return to the crates.io release once upstream
offers the same, and remove the patch.
