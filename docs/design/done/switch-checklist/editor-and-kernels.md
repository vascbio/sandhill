# Switch checklist: editor and kernels

Every screen and action named in `docs/decisions/editor-and-kernels.md`,
checked in Sandhill Next (`app-next/`) before the switch
(`docs/design/done/nsh-rewrite-plan.md`, "Checks"). Checked on 2026-11-25 by
Agent K2 with the check aid (`SANDHILL_NEXT_CHECKS`) in a test home of its
own with a test daemon and the throwaway R 4.5.3 (IRkernel), reading the
code of both apps where a picture can't show it. The Mac's screen was
locked for most of the checks, so pictures are the app's own drawing of
its windows (no glass behind them).

- ✅ works as the decision says.
- ⚠️ works, but differs (how is said).
- ❌ missing or broken.
- ⏸ only Juanjose can check it (what to do is said).

Pictures: `~/.local/share/ghostex/i/k2-switch-*.png`.

## The editor

- ✅ **One action row (2026-11-14).** Run line, Run as job, Wrap, Save, the
  size, the outline button and the pane's height buttons share one 29px
  row.
- ⚠️ **The size at the row's right (2026-11-14).** Shows "17,522 ln". Not
  yet: "· 41 col" for CSV and TSV, "· 12 ln selected" or "· 3 col
  selected", and a file ending in a new line counts one line too many.
  Needs the editor's selection hook and today's column helpers (about half
  a day).
- ⏸ **Opening never changes the pointer; a thin progress bar instead
  (2026-11-11).** The pointer never changes. Fixed in code: a thin accent
  bar moves under the action row while "Opening…" shows; opening was too
  quick to picture, even for a 17 MB CSV. Juanjose: open a large notebook
  from a server project (or a large CSV as text): a thin blue bar moves
  along the top of the editor until it shows.
- ✅ **A Wrap toggle in the action row, remembered per file type on this
  Mac; Markdown and plain text wrap by default (2026-11-13).** Fixed (it was
  missing): scripts, text files and notebook code cells read the saved
  choice; tables never wrap. Pictures `wrap-off`, `wrap-on`.
- ✅ **Brackets and quotes close themselves; brackets coloured by depth.**
- ✅ **Chinese input isn't tested (2026-11-24).** Nothing to check, as
  decided.

## Notebook cells and outputs

- ✅ **Clicking code or output strengthens both frame borders
  (2026-11-16).** Fixed: the last cell clicked (its code, or its output)
  keeps both frames in the accent colour until another is clicked; same
  width, no stripe. Picture `cell-selected-plots-fit`.
- ✅ **Text outputs use the I-beam and keep selection and copy.**
- ⏸ **Console and AI inputs: transparent, a neutral border, the accent
  when focused.** The Console's input is right. The AI pane's box was
  filled and had no focus colour; fixed by Agent K3 on 2026-11-25
  (`app-next/src/agents/view.rs`): no fill, the neutral edge, the accent
  while typing in it. Needs a picture.
- ⏸ **Inputs made taller by dragging their top edge, at most 60% of the
  window; a double click puts it back; kept on this Mac (2026-11-16).** The
  Console's input does all of this. The AI pane's box does too since Agent
  K3's fix of 2026-11-25 (same file; kept as `inputHeights.agent`, as
  today's app). Juanjose: drag the AI box's top edge up, quit and reopen: it
  keeps its height; double-click the edge: back to its own size.
- ✅ **The run line reads `#2  Output [1]  0.1s`; no number in the gutter
  (2026-11-14).** Picture `notebook-run`.
- ⏸ **The wheel over an output scrolls it, then the document; outputs
  that fit pass the wheel through, web pages too (2026-11-23).** A script
  can't send a wheel. Juanjose: in Sandhill Next open a notebook, run
  `for (i in 1:60) cat(i, "\n")` in a cell, put the pointer over its
  output and scroll down: the output scrolls to its end, then the notebook
  moves. Over a short output the notebook moves at once.
- ✅ **"edited since run" (2026-11-18).** Editing a run cell adds
  "· edited since run" in the warning colour; it survives reopening (the
  code comes from the sidecar); outputs made elsewhere aren't marked.
  Picture `edited-since-run`.
- ✅ **Output text keeps its own selection** (the Mac's own, local to the
  output).
- ✅ **The Console's run code can be selected and copied; right-click
  copies the selection, else the run's code (2026-11-16).** It copies at
  once, without today's small Copy menu. Neither app keeps colours on the
  clipboard.

## Kernels and the Console

- ✅ **Kernel status is a dot inside the picker, after the name
  (2026-11-13).**
- ✅ **The Console's picker shows its bound file and kernel, and lists the
  bound file's kernel, the device's other sessions and new kernels.**
  Fixed (2026-11-25, second run): "Live sessions" lists every running
  session on the device, the bound file's first, each as "file · kernel"
  (else "Console · kernel"), busy ones with the busy dot. Picture
  `console-live-sessions`.
- ✅ **Activating or running a document, or clicking a Kernels row, moves
  the Console (2026-11-13).** Fixed: running a cell of a document whose
  kernel already ran didn't move it. Variables, Help and Packages follow
  the Console.
- ✅ **A Kernels row is one line: icon, name and version, the open files.**
  Picture `kernels-pane`.
- ✅ **Above 80% of device memory used by kernels, warn once per
  crossing.** Built (second run): every 5 seconds the device's memory and
  each running kernel's are read; going over 80% shows today's notice
  once per crossing, per device. Unit-tested; not seen live (it would
  need 80% of the Mac's memory filled by kernels).
- ✅ **The Files pane has no toolbar row: sort, new and refresh in its tab
  bar.**
- ✅ **The Console keeps an unsent draft per session; its picker sits
  against the restart button.**
- ✅ **Kernel names have one format everywhere (2026-11-15).** "R 4.5.3
  (sandhill-r) · IRkernel"; no grey environment line when the name has it.
- ✅ **Full status and errors in tooltips; only runnable kernels listed
  (2026-11-08).** Fixed: the document's kernel picker had no tooltip and a
  failed start showed only a red dot; it now says the state, or why the
  kernel didn't start.
- ✅ **Kernels whose program is gone aren't listed; a document that chose
  one gets the "wasn't found" error (2026-11-15).** The error is in the
  picker's tooltip (fixed above), as in today's app.
- ✅ **"Install IRkernel for R x.y…" below the picker's kernels and in
  project settings; confirmation; a job (2026-11-14).** Code only: running
  it would change the shared test R.
- ✅ **Kernel recovery: live session, remembered choice, project default;
  never silently another environment.**
- ✅ **Choosing a Console kernel starts it; no Start button.**
- ✅ **Shutting down is graceful (interrupt after a second); killing is
  confirmed separately (2026-11-14).**
- ✅ **Code that asks is answered in the Console (2026-11-17).** R's
  `readline("Your name? ")` showed its prompt in the Console's input and
  the answer went back. Password fields are hidden (code). Picture
  `console-readline`.
- ✅ **The Packages pane installs, updates and removes through the
  confirmation, as a job, recorded "From the Packages pane"
  (2026-11-20).** Code only, to leave the shared R unchanged.
- ⚠️ **"Everything in one folder": pickers list only Sandhill's kernels; a
  document asking for another gets "wasn't found", saying the R and Python
  page can switch (2026-11-20).** The list is right. The message lacks the
  sentence about the R and Python page; today's app lacks it too (only the
  daemon has it). Small, but the app would first need to know the device
  is in that mode.
- ❌ **Missing packages: a bar (Install…, Not Now) when a file opens; an
  Install button beside Fix and Explain on "no package" errors; failed
  installs in plain words with their fix (2026-11-20).** Not built in
  Sandhill Next (today's `app/src/workbench/missing_packages.rs`, about 870
  lines; the daemon call exists). Agent K1's, as the coordinator decided
  (2026-11-25).

## Plots

- ✅ **Console plots stay inline unless sent (per plot or all); auto-send
  is an opt-in switch.** Checked with R.
- ✅ **The zoom and save window (2026-11-14):** preview full height, a
  260px settings column on the right (under it when narrow), shown or
  hidden by the title row's button and remembered; PDF can be rasterized.
  Picture `plot-zoom-save`.
- ✅ **"Save recipe beside it" starts off and is remembered
  (2026-11-18)**; one confirmation covers the figure and its recipe.
- ⏸ **The zoom window moves by its title, resizes by any edge or corner,
  resize pointers only at the border, stays inside the window
  (2026-11-23).** Fixed in code (second run): the title and corners follow
  the pointer while dragging (nsh's touch responder, as its resize
  handles), the corners show diagonal resize pointers, and the window
  shrinking pulls the card back inside it (checked: picture
  `plot-card-shrunk`). Juanjose: open a plot's zoom window, drag its title:
  it follows the pointer smoothly, with the arrow; drag a corner: the
  pointer is a diagonal arrow and both sides follow.
- ✅ **The Plots pane's tab bar (seen while checking).** At the default
  left column width the toolbar's "Fit" ran over the "Viewer" tab (picture
  `cell-selected-plots-fit`). Fixed as today's app does it: crowded tabs
  shrink and scroll sideways, the tools keep their size (picture
  `plots-tabs-fixed`).

## Completion, documentation and Help

- ⏸ **Completion timing (2026-11-13).** Fixed in code: the third letter
  opens the list at once, and the 3-second pause after two letters shows
  it only if nothing was typed since (no empty list after `x <- `). It
  couldn't be seen here: in the check aid the editor never asked for
  completions at all (not even on Tab, whose request the app logs), and
  the headless test's language server didn't answer, so whether the list
  works in this setup is unknown. Juanjose: in an R or Python script type
  `su` and wait: the list comes after about 3 seconds; type `sor`
  quickly: it comes at once; type `x <- ` (or `x = `) and wait: nothing
  appears.
- ✅ **Accepted functions get `()` with the caret inside; Ark's snippets
  become plain text.** As today.
- ⚠️ **The signature hint sits above the caret line, never under the title
  bar or over an open menu.** Above, or below when there are less than 40
  points; it doesn't know about an open completion list (nsh doesn't say).
- ✅ **Lettered, coloured kind badges (2026-11-14).**
- ⚠️ **The list is placed by its own size; documentation in a fixed panel
  beside it, resized by its corner.** They're placed together, so the
  panel coming and going can move the list; the panel resizes by its right
  and bottom edges. Needs another change to Sandhill's copy of nsh.
- ✅ **Documentation and Help: code one pixel smaller than prose (popups
  13/12, Help 15/14, 2026-11-15).** Fixed (second run): Sandhill's copy of
  nsh's text view takes the two sizes (its `SANDHILL.md`); Help shows 15
  and 14 (picture `help-sizes`) and follows General; the popups are set
  to 13 and 12 (they can't be pictured here).
- ⚠️ **The hover box resizes by its corner away from the text.** By its
  right and bottom edges, and not taller than 320 points.
- ✅ **Every suggestion shows documentation, looked up once selected; no
  "Live kernel" label.**
- ⏸ **Documentation waits 3 seconds without typing; Tab shows it at once
  (2026-11-15).** Fixed in code: every letter restarts the wait, also
  when it only narrows the list. Juanjose, with the list open: keep typing
  letters of the name: the documentation beside it appears only once you
  stop for 3 seconds; Tab shows it at once.
- ✅ **F1 opens Help from the file's own kernel (the Console moves), else
  the Console's.**
- ⏸ **The hover box shows after 3 seconds on a name's own letters and
  closes when the pointer leaves the name (2026-11-16).** Fixed in code: it
  stayed open over a space, a bracket or the next word. Juanjose: rest the
  pointer on a function's name in an R script for 3 seconds; the box
  opens; move onto the space after the name: it closes.
- ⏸ **Variables-pane names and names assigned in the document come first
  (2026-11-16).** Fixed in code: the Variables pane's names were left out.
  Juanjose: run `my_counts <- 1:3` in the Console, then in a script type
  `my` and press Tab: `my_counts` is at the top of the list.
- ✅ **Python's hover shows its signature coloured as code (2026-11-16).**
- ✅ **Files and folders only when Tab asks.**
- ✅ **R's `...` never offered; `c(` shows no hint.**
- ✅ **Enter inside an open call lines up under the first argument (R 2,
  Python 4); after it closes, back to the statement's indent.** Unit tests
  and the headless editor test pass.

## Data explorer

- ⏸ **Column edges drag; no type line; each header's ⋮ menu; pinned
  columns stay left (2026-11-14).** Resizing, the menu and pinning work.
  Fixed in code (second run): ⇧ held while choosing Sort Ascending or
  Descending adds the column to the sort (AppKit says which keys are
  down; the separate "Add … Sort" items are gone), and Copy Column copies
  the column's loaded values under its name. Menus are the Mac's own and
  aren't in the app's pictures. Juanjose: in a table's ⋮ on one column choose
  Sort Ascending, then on another hold ⇧ and choose Sort Descending: two
  sort chips show.
- ✅ **The project keeps pins, widths, sorting, filters and hidden columns
  by column name; Reset View forgets them.**
- ⚠️ **The action row (2026-11-14).** Order and names are right ("Filter ·
  2", Copy Filters as Code dimmed). Fixed (second run): Filter, Export, the
  gear and the column panel's ⋯ open their menus under the button, and
  the gear reads "Show Column Panel by Default", ticked. Still: the
  name's code-on-hover is empty; the amber dot means "reading rows", not
  "running code"; Copy as Code leaves out filters and sorting.
- ✅ **Filter and sort chips that wrap, with Clear all.**
- ✅ **The column panel.** COLUMNS, "12 of 12", the ⋯ menu, Find column,
  32px lines with fold, badge, name, sparkline, missing share ("<0.1%"
  for a few) and checkbox. Fixed (second run): every column's summary is
  read in batches when the table loads, so sparklines and missing shares
  show without unfolding. Picture `data-sparklines`.
- ✅ **Unfolded statistics.** Numbers: histogram, range, mean and median;
  other columns: each common value with its share bar, clicked to filter;
  then "N distinct · N missing". Fixed (second run): the share bars, and
  one or the other, as today.
- ⚠️ **Clicking a column scrolls to it; columns start as wide as their
  first rows (at most 320px); a whole-column selection uses the lighter
  tint.** Scrolling works. Fixed in code (second run): selected cells and
  rows take the accent and a whole column a lighter tint (not pictured).
  Still: row names were cut ("Mazda…"), as widths are measured before the
  first rows arrive.

## Fixed while checking

All in `app-next/`, each its own commit on this branch:

- Running a cell moves the Console to its kernel; the document kernel
  picker's tooltip says the state or why a kernel didn't start
  (`src/workbench.rs`, `src/cells.rs`).
- The Wrap button, read by scripts, text and code cells
  (`src/viewers.rs`, `src/cells.rs`, `src/settings.rs`).
- Completion's pause and third letter, the documentation's wait and the
  hover box closing (`src/editor/language/completion.rs`,
  `src/editor/popups.rs`, `src/editor/language/hover.rs`,
  `src/editor/language/mod.rs`).
- A clicked cell keeps both frames strong (`src/cells.rs`,
  `src/workbench.rs`).
- The thin bar while opening (`src/cells.rs`).
- Crowded pane tabs scroll instead of running under the Plots tools
  (`src/window.rs`, `src/panes/side/plots/ui.rs`).
- Variables-pane names first (`src/editor/language/completion.rs`,
  `src/panes/side/variables.rs`).
- `Int64` columns badge "int" (`src/panes/side/data/ui.rs`).

Second run (2026-11-25), each its own commit:

- Several open files per project, with title bar tabs and today's close
  card (`src/workbench.rs`, `src/window.rs`, `src/agents/mod.rs`): a
  window.md subject, built here as the coordinator asked. Pictures
  `file-tabs`, `close-card`, `tab-background-run`.
- The memory warning (`src/panes/kernels/mod.rs`).
- The Console's live sessions (`src/panes/bottom/console.rs`).
- Popup and Help text sizes (`vendor/nsh-base`, `src/editor/popups.rs`,
  `src/panes/side/help/mod.rs`).
- The plot zoom window's drag (`src/panes/side/plots/ui.rs`).
- The data explorer's menus, ⇧ sort, Copy Column, tints, sparklines and
  share bars (`src/panes/side/data/`).
