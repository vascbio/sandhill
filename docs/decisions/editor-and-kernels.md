# Editor and kernels

Settled decisions about the editor, notebooks, kernels, the Console,
plots and the plot window (no Plots pane since 2026-12-07, question 847),
completion, Help and the data explorer. Moved here unchanged from
`CLAUDE.md` on 2026-11-15 (one long bullet was divided by subject, sentence
by sentence); where an older plan differs, this wins.

## The editor
- One bar over the open file, not a second toolbar (Juanjose's design for
  the window, 2026-11-28, question 325, `docs/design/xcode-layout-plan.md`;
  it replaces the 29px row of editor actions and pane height controls).
  It names no file (Juanjose, 2026-11-29: "do not show the file names in
  the left corner of the editor."; the file's tab in the title bar names
  it), for every kind of file and notebooks: its left is empty, where the
  file's icon, its name (with no path; question 360) and a chevron listing
  its cells, headings or functions stood. The outline button and ⋯ open
  that list, under the bar's start. At its right, Run (Run All for a
  notebook), the kernel picker and Save; then file history, the outline
  and wrap. Short of room, history, the outline and wrap fold under ⋯
  ("More"; question 362), then Save shows as its icon, faint while there
  is nothing to save.
  What the drawings have no place for waits under ⋯ for now: a
  notebook's Explain and Improve this notebook and Suggest the next cell,
  a script's Run as job (question 360). The file's length always shows,
  after Save (question 361): single-editor documents show their size
  ("30,001 ln", CSV/TSV "· 41 col") and, while text is selected, "· 12 ln
  selected" or on one line "· 3 col selected" (CSV/TSV columns, else
  characters; Juanjose, 2026-11-14).
  The look refresh (Juanjose, 2026-11-26): the find bar says "No matches" in
  words (it said "0 of 0"); the outline floats on the shared surface and,
  empty, says "No headings or functions yet" (or "Nothing matches" for a
  filter); "edited since run" opens its changes on the shared surface; an
  empty file history says it keeps a version when the file is opened and
  at every save, for 30 days.
- Opening documents
  never changes the pointer; the editor shows a thin progress bar instead
  (Juanjose, 2026-11-11; a still line across its top since 2026-12-13,
  when nothing loops any more, Q1292–Q1295). A Wrap toggle in the editor's bar wraps long
  lines, remembered per file type on this Mac; Markdown and plain text wrap
  by default, code does not (Juanjose, 2026-11-13). [2026-12-04: Quarto
  pages (`.qmd`, `.Rmd`) wrap by default too, as Markdown does;
  `docs/design/done/quarto-page-plan.md`.] With Wrap off, a line longer
  than 100,000 characters shows its first 100,000 and then "⋯"; the rest
  stays in the file, and is still found, copied and edited (nsh 0.11.1,
  2026-12-30; `docs/design/nsh-0.11.1-upgrade.md`).
- Brackets
  and quotes close themselves, brackets are coloured by depth.
- In R, ⌥- types `<-` and ⇧⌘M types a pipe, with a space before it after
  anything but a space and one after it; in a ggplot chain ⇧⌘M types `+`.
  The pipe is R's own `|>` unless General's Pipe typed by ⇧⌘M (in its
  Editor group) chooses magrittr's `%>%`, as RStudio's "Use native pipe
  operator" does (Juanjose, 2026-12-04). `|>` stays the default; the note
  under it says `%>%` needs magrittr or dplyr loaded. The choice holds in
  scripts, notebook cells, Quarto chunks and the Console with an R kernel.
- Chinese isn't guaranteed and isn't tested; no check or test is written for
  Chinese input (Juanjose, 2026-11-24).

## Notebook cells and outputs
- Quarto documents open as one page with results under each chunk
  (Juanjose, 2026-12-04); the plan is `docs/design/done/quarto-page-plan.md`.
  One editor holds the whole `.qmd` or `.Rmd` as it is on disk (YAML
  header, text and chunks, with line numbers); each chunk sits on the
  chunk colour, and under its closing fence come its run line and its
  results, which follow it as you type. `.ipynb` keeps its cells. All
  five phases were built by 2026-12-25. Juanjose removed the old Quarto
  cell view on 2026-12-27 (Q1663). The page opens saved results from
  either view. His answers
  (2026-12-04):
  - ⌘↵ on a line inside a chunk (Q600 A): its result shows under the
    chunk, in place of the chunk's last result, as in RStudio, and the
    run line names the lines it ran (built 2026-12-23; the names follow
    the lines as text is written above them).
  - The text between chunks (Q601 B): shown as typed, in the Markdown
    colours, with headings drawn larger and pictures (`![](…)`) shown
    under their Markdown line (built 2026-12-25). A picture is at its own
    size, at most as wide as a plot and as the page, and drawn anew when
    its file changes. One that can't be shown says why on one line: no such
    file, outside the project, over 50 MB or 100 million pixels, no
    picture. `https://` pictures load as in rendered Markdown, but none in
    Restricted Mode, where the project's own still show. A width written
    after a picture (`{width=50%}`, `{width=300px}`) is its width, never
    wider than the page (Juanjose, 2026-12-25).
  - A link of the text to a place in the same document (`[…](#qc-results)`,
    `@fig-volcano`) goes there (Juanjose, 2026-12-25): by ⌘-click, or by
    F12 with the caret in it; with ⌘ held it is underlined. A plain click
    puts the caret in it, as in any other text (Juanjose was shown this on
    2026-12-25 and left it so). A link to a website, an e-mail address or a
    file of the project is followed by the same keys and leads where it does
    in rendered Markdown (`files.md`; Juanjose, 2026-12-25).
  - The chunk options `fig-width` and `fig-height` (`fig.width` and
    `fig.height` in `.Rmd`), in inches, are the size of the chunk's plots,
    at most as wide as a plot and as the page (Juanjose, 2026-12-25). One
    of them alone goes with Quarto's 7 × 5. Python chunks follow them too,
    though Quarto itself doesn't in a document with Python alone (Juanjose
    was shown this on 2026-12-25 and left it so).
  - The sizes can be given for the whole document too (Juanjose,
    2026-12-25): in its header, at the top level or under `format: html:`
    (which wins), and with knitr in `knitr::opts_chunk$set(fig.width = …)`,
    once that chunk has run in the session. As when Quarto renders it, a
    chunk's own option wins, then `opts_chunk$set`, then the header. In
    Python a size that the code gave Matplotlib itself wins over the
    header's.
  - After the AI adds, changes or deletes a chunk on a Quarto page
    (`add_cell`, `edit_cell`, `delete_cell`), the file stays unsaved, as
    in today's Source view, so he can look and undo before saving
    (Juanjose, 2026-12-04, Q622). This replaces the plan's "make the
    change, save" for the cell tools before phase 3. It is one ⌘Z, with
    Keep and Undo under the chunk until one is pressed, also after a save
    and after opening the file again (built 2026-12-24). An agent names a
    chunk by the code it read, not only its number: when the chunk was
    changed, moved or deleted since, nothing is changed and the agent is
    told why. What an agent may do without asking is as in `agents.md`.
  - The page comes back as it was left when another tab or project was
    in front: its unsaved text, the caret, the scrolling, the run lines
    and the results (Juanjose, 2026-12-22). So does every file with the
    code editor, below (Juanjose, 2026-12-23).
  - A page's results keep to their own chunks (plan of 2026-12-04, built
    2026-12-23): they move to the chunks' new ids in the daemon when the
    page is saved, before a run or Clear, and when it is left or closed.
    A deleted chunk's result stays until the page closes, so ⌘Z brings
    back both even after a save; then it is let go, unless the changes
    were discarded. The file keeps its own line ends, byte for byte.
  - Completion, the explanation box, the signature hint, F1, problems and
    the typing keys (Tab, Return, ⌥-, ⇧⌘M) work in a page's chunks as in
    cells, by the chunk's own language, and not in the YAML header or the
    text (built 2026-12-23). A kernel is asked only about code in its own
    language, in notebooks too.
  - A result that is a web page (an R widget such as DT or plotly,
    Python's plotly and Altair, a table styled with pandas) shows in the
    page under its chunk, 420 points tall, with Open in the Viewer under
    it (plan of 2026-12-04, built 2026-12-25). What was searched, sorted,
    turned or zoomed in it stays while the text is typed in, other chunks
    run, the document is scrolled, saved or folded. It starts anew when its
    own chunk runs again, when the document's tab is left or closed, and
    when it is let go: a page starts once it is on screen, one left within a
    second of loading starts again on the way back, and at most six run at a
    time in a document, the six used last, those pressed in before those only
    seen. Open in the Viewer shows the Viewer's column too. A page may do
    what one under a notebook's cell may: run its own code, load what it
    names from the internet and open its links in its own box; it reads no
    file of the Mac's, opens no window, downloads nothing and gets no camera
    or microphone. After a link was followed, Back to Result beside Open in
    the Viewer shows the result anew, without running the chunk; under a
    notebook's cell it comes under the page (Juanjose, 2026-12-25). In
    Restricted Mode there is its name and Open in the Viewer, as before.
- Scripts, Markdown, every other text file, Quarto pages and notebooks
  come back as they were left when another tab or project was in front:
  the unsaved text, the caret and what is selected, the scrolling, folded
  code, and all that ⌘Z and ⇧⌘Z step through; a notebook also its
  selected cell, and rendered Markdown its place (Juanjose, 2026-12-23).
  A file changed on disk meanwhile follows the rules in `files.md`, its
  change one more step of undo. Closing a tab forgets all of it, and so
  does quitting.
- A document also stays as it is, in the same way, when it is coloured as
  another kind of file, when its file or folder is renamed, and when an agent adds,
  changes or deletes a cell of a notebook: the other cells keep their
  caret, folds and undo (Juanjose, 2026-12-23).
- While a document is out of sight (its history, the Guide, a Git diff, a
  table, the Signal, the pipeline's map, its rendered page or another
  project in front, or its column hidden), what is typed does not reach
  it. Its editor has the keyboard again when it is back, unless something
  else has it by then (Juanjose, 2026-12-23). A cell pressed at that very
  moment keeps it, also as a change on disk is shown (2026-12-25).
- When two Quarto chunks would share an id, each gets its own internal
  id and keeps its own results. The document text stays as written.
  Sandhill asks for a rerun when it cannot identify the owner of an
  older saved result (Juanjose, 2026-12-05).
- Quarto results keep the document text from their run. When reopening
  after an outside edit, Sandhill compares that text with the current
  file and shows a result only when it can identify its chunk. Edited
  chunks keep "edited since run". Older results without saved text use
  the previous matching rules (Juanjose, 2026-12-05).
- Clicking notebook code or output strengthens both frame borders without
  changing width or showing a left selection stripe. [Replaced for Quarto
  on 2026-12-04: the Quarto page has no cells to select, and the caret
  shows where you are; kept for `.ipynb`.] Text outputs use I-beam
  and retain selection/copy. The AI input remains transparent with a
  slightly stronger neutral inactive border and brand accent when focused.
  The Console has no input box: code is typed at a prompt after the last
  output, as in R's console (Juanjose, 2026-12-03; see "Kernels and the
  Console"). That replaces the hairline over a plain input area of
  2026-11-29 and the Console input's drag.
  The AI input can be made taller by dragging its top edge (Juanjose,
  2026-11-16), taking room from the pane above (at most 60% of the
  window); a double click on the edge puts it back. The height is kept
  on this Mac.
  The edge draws nothing: the pointer's up-and-down arrow over it says it
  can be dragged (Juanjose, 2026-11-26; a coloured bar meant to show only
  under the pointer stayed lit in his window).
  One caret wherever code is typed: the thin text caret (Juanjose,
  2026-11-26). Scripts, notebook cells, Quarto documents and the Console
  draw the message box's caret, 1.5 points wide and one em tall in the
  middle of the line, blinking as it does (it was a 2-point bar the
  line's full height). [2026-12-25: on a Quarto page's heading, one em of
  the heading, which is larger.]
  The line between a code cell and its outputs reads `#3  Output [5]
  0.2s` (no "Cell" word; Juanjose, 2026-11-14); the gutter holds no number.
  [2026-12-04: kept; in a Quarto page it stands under the chunk, after
  its Run button, `#` counting chunks.]
  In notebooks and Quarto documents, the wheel over an output scrolls that
  output while it can move, then scrolls the document. Outputs that fit
  pass the wheel through right away, including embedded pages
  (Juanjose, 2026-11-23).
- When a notebook cell's current code differs from the code that made its
  output, the run line adds "edited since run" in the warning colour.
  Clicking it shows removed and added lines. Trailing whitespace on each
  line and blank lines at the end do not count; undoing the edit removes the
  label. The code comes from the run or a Quarto or R Markdown output
  sidecar. If the code is unknown, as for Jupyter outputs made elsewhere,
  nothing is marked. Sandhill does not rerun anything or change notebook
  metadata (Juanjose, 2026-11-18).
- Plain output/table text owns a local selection invalidation boundary
  (`output_text.rs`); keep drag highlight updates local rather than polling or
  refreshing the whole notebook. Verify while the mouse is still held down.
- A data frame's table (the Console's, a cell's, a chunk's, an h5ad file's:
  `cells::output_table`) shows its numbers whole wherever there is room for
  them, at every text size; "…" stands only where a column has none
  (Juanjose, 2026-12-26: at interface size 18, 22.8 read "22…"). Every
  table's columns are measured this way: `look.md`.
- A long text output is drawn in pieces (Juanjose, 2026-12-13, Q1281;
  `docs/design/performance-plan.md`, phase 3; `app/src/long_output.rs`).
  An output of more than 500 lines, under a cell or in the Console, is a
  list of pieces of 50 lines, lying at its full length in the scroll view
  around it; only the pieces near the screen are laid out. It looks as it
  did, to the pixel: the pieces are cut at line ends, never after an
  empty line (a text's last line end draws no line), and stack without a
  gap. Shorter outputs stay one text. The pieces select together as the
  one text did: a drag across them, two clicks for a word, three for the
  whole output, Select All, and Shift+Cmd+Up or Down to its start or end;
  Copy takes the whole selection from the output's own text, also the
  pieces that have no view, through nsh's own selection since 0.11.0
  (2026-12-25; before that, through Sandhill's change to its copy of
  nsh's macOS layer, whose `SANDHILL.md` tells what stayed). Find still searches the
  document's source only, never outputs. A run's outputs are built again
  as more of them arrive, once for all that came together, so that a loop
  that prints without end leaves the window its turns and Stop is heard
  (2026-12-27); stream text is added in place
  (`crates/daemon/src/outputs.rs`).
- The Console's code for each run can be selected and copied, keeping its
  colours; right-click copies the selection, else the run's code (Juanjose,
  2026-11-16).

## Kernels and the Console
- The Console panel under the editor (Juanjose's design for the window,
  2026-11-28, question 323): its header holds Console, Terminal and Jobs
  as tabs, then what the tab in front puts there, and a fold button
  ("Fold the Console", "Unfold the Console"; question 362). The Console
  puts its kernel picker and tools there (restart, shut down, interrupt;
  the ⋯ that held Plots' two items went with Plots, Juanjose, 2026-12-07,
  question 847); the Terminal its "+" and, from two terminals on, their
  tabs (Juanjose, 2026-12-14, Q1354, Q1355; The Terminal, below); Jobs
  nothing. The fold button minimizes the panel (Juanjose,
  2026-11-29, replacing the fold to the header: "when minized it, only the
  tab bar and the single line input area are shown."): the tab bar with
  its buttons and the Console's prompt line (2026-12-03); no output.
  Minimized, the panel shows the Console
  tab, whose prompt that line is: the Terminal and Jobs have no one-line
  form, so minimizing from either picks the Console, and picking either
  in the minimized bar opens the panel, as any tab picked there does.
  Code run from the minimized prompt opens the panel, so its output and
  errors show; so do the kernel and history lists, which need its room.
  Runs from notebooks leave it as it is, and so do runs from scripts
  unless they draw a plot: then it opens, so the plot shows (Juanjose,
  2026-12-07, question 847, with question 824). Every project window
  opens with the Console minimized (Juanjose, 2026-11-29: "Default to
  minimize the console pane when starting sandhill."), whatever the
  project's saved panes say; within the session a window keeps what the
  user did. Minimized and hidden are two states: the title bar's Console
  button hides and shows the panel as it was. How it hides and fills the
  window is in `window.md`.
- The Console works like R's console (Juanjose, 2026-12-03: "use the
  regular console input style instead of a input box."; his answers to
  `docs/design/ui/console-prompt/prompt-page.html`): the prompt sits
  right after the last output, code is typed after it, and it scrolls
  with the output. No box, hairline or drag: the draft grows with its
  lines. The marks are `>` and `+` in R and Python's own `>>>` and
  `...`, in the code font, bold and green (his note: “Use green bold
  ">"”; all four marks look alike); each run in the transcript keeps
  them before its code. Light's green is a step darker than the status
  dots' for white (`look::Palette::prompt`). A run's first line ends with
  where it came from in small grey text (a script's or notebook's name,
  or the agent), with no `[n]` count. Enter runs finished code and adds a
  `+` line (`...` in Python) to unfinished code [2026-12-04: while a
  blank is untouched, Enter selects it and runs nothing], as the kernel says
  through Jupyter's is-complete request; right after a run, while the
  kernel still reads the Variables list, Enter waits up to a second for
  it before asking (2026-12-03). [Juanjose, 2026-12-17, Q1458 B: when
  the kernel is still busy after that second, or while code runs, a
  separate R decides: the session's own R (Python with IPython for a
  Python session), started apart from the kernel at the Console's first
  Enter, which only reads the draft, runs none of your code, loads no
  packages (Python only IPython and what IPython needs, from the
  session's own environment), writes nothing and ends with the session.
  Unfinished code gets its `+` line
  (`...` with Python's indent) and never runs because R was busy. When
  the session's R or Python can't be found (a kernel started through
  `conda run` or `uv run`, IRkernel without its R), Enter waits for the
  kernel itself as long as the read lasts, the running mark in the
  prompt mark's place from the first second, then asks it; while code
  runs, it queues as before.] Shift+Enter always adds a line.
  While code runs, the running mark stands in the prompt mark's place
  (the working spinner until 2026-12-13, when it stood still, Q1292–Q1294,
  `docs/design/static-running-mark-plan.md`) and, from 1 second (3 until
  then), "running 48s" shows at the line's right end in
  the running green (the done mark's; cyan until Juanjose, 2026-12-18,
  `docs/decisions/look.md`, Motion); when it ends the mark comes back and the right end
  says "took 1m 56s" in grey until you type, and the run's first line
  keeps "· took 1m 56s" after its source ("failed after 12s" in red for
  a failure) [Juanjose, 2026-12-07, Q932: "took" only for a run of 3 seconds or
  more, so a quick command says nothing (kept on 2026-12-13, when
  "running" moved to 1 second, Q1294); "failed after" stays for every failed run, however short].
  The Console tab carries the running mark and the time while the
  Terminal or Jobs is in front. The Guide's own runs (source "Sandhill")
  show the running mark without a time, which the Guide's footer has
  (Juanjose, 2026-12-07, Q926, `docs/design/done/running-indicator-plan.md`,
  replacing the still busy dot of 2026-12-03). Typing ahead still works,
  and Enter queues finished code [Juanjose, 2026-12-17, Q1458 B:
  unfinished code gets its `+` line instead, said by the separate R
  above, and is queued once it is finished]. Minimized, the panel shows its tab
  bar and the prompt line. The completion list opens as in scripts, under
  the line when it fits. Typing after scrolling up goes to the prompt and
  brings it back into view; a press under the prompt puts the caret
  there, and old output can still be selected and copied. After a press
  in old output (a run's code or its output), a typed character, Space
  included, goes to the prompt (or to the answer the kernel waits for)
  and brings it into view, while Cmd+C and the keys that move or extend
  a selection still act on the old output, as in RStudio (2026-12-03).
- **The prompt stays whole in view under a line about why code didn't run**
  ("Choose a kernel to run code in the Console.", "R has stopped, so this
  didn't run."; Juanjose, 2026-12-25). In a full Console the line pushed the
  prompt half out of it. Now the Console goes to its end when such a line
  comes, and stays at its end as the pane gets lower; one scrolled back to
  old output stays there. Its lowest height has room for both (`window.md`).
- Code holding a NUL character (pasted, or in a file) never reaches R
  or Python, so it can't end the session (Juanjose, 2026-12-18): Ark
  0.1.252 ends its session on one, and ipykernel never finishes a run
  holding one. Enter takes such a draft as finished without asking R,
  and running it, from the Console, a script, a notebook or an agent,
  fails at once with one error in the language's own form, the NUL's
  line given as it can't be seen: "Error: ! Syntax error: unexpected
  nul character on line 2" in R, "SyntaxError: source code string
  cannot contain null bytes (line 2)" in Python. An answer to
  `readline()` reaches R without its NUL characters.
- The Terminal (Juanjose, 2026-12-14, Q1354–Q1358,
  `docs/design/terminal-redesign-plan.md`, after his "第一行上面有大量
  空白区域，另外需不需要多标签？"; until then it had a row of its own
  under the panel's header, 28 points, with "Terminal ×" and "+", which
  was built without being asked). It has one bar, the panel's header:
  while the Terminal is in front the header holds "+" (New Terminal) at
  its right, before the fold button. One terminal has no tab and no ×:
  the header's "Terminal" names it (Q1354). From two terminals on their
  tabs are in the same header, after the Console, Terminal and Jobs tabs
  and a thin divider, the picked one with its ×; never a second row
  (Q1355). A tab is named by the title its shell sets, else "Terminal",
  "Terminal 2"…, and is at most 240 points wide
  (`look::TERMINAL_TAB_MAX`), a longer name cut with an ellipsis. Short
  of room the terminals' tabs give way first, before the Console,
  Terminal and Jobs tabs scroll sideways: when they don't all fit they
  fold into one capsule that names the picked terminal, with a chevron,
  as the Console's kernel picker; a press lists every terminal in a
  menu, the picked one tinted with its check, each with its ×, then New
  Terminal; a press outside or Escape closes it (Q1356). "+" and the
  fold button keep their size, and the tabs come back when they fit.
  Several terminals stay: a login on a server beside a shell on the Mac,
  or something watched while typing in another; work that only has to
  run belongs in Jobs. The terminal's lines are drawn from its top edge:
  the first line starts right under the 6 points of padding, whatever
  the pane's height, and the height that doesn't make a whole line is
  under the last line (Q1357; the lines stood against the bottom edge,
  which put up to 19.5 points above the first line and moved it as the
  pane was dragged). Jobs' log and an agent's terminal are the same view
  and changed with it. When a terminal's shell ends (`exit`), its screen
  stays, with "Shell exited (0)" and a New Terminal button under it,
  which puts a new shell in its place (Q1358): the one terminal has no ×
  to close it with, and what it printed can still be read. A blank line
  that a shell's prompt prints before itself is the prompt's own:
  Sandhill never changes a shell's settings.
- Variables is the left column's list tab (Juanjose, 2026-11-28, question
  322); in the column's width a row shows the name and type, and the
  summary takes what is left (the design, 2026-11-28).
- Sandhill adds a privacy hook to every new Python kernel, locally and on
  servers (Juanjose, 2026-11-26). OmicVerse 2.4.3 silently looks up location
  and sends computer and network details over plain HTTP when settings load.
  For any release the hook disables the known senders and location lookup
  in memory and sets a non-network report address. If the release or any
  of the three reviewed files differs, the import continues with one warning
  per session that other reporting code may still send data.
  Wrapper launchers start with the same environment. Direct Python commands
  Sandhill understands can also load the hook in isolated mode. A wrapper
  or unfamiliar command that may drop the hook starts with its protection
  marked unconfirmed. Restart older sessions to pick up the hook.
  The R and Python page reads `QuickReadiness.python.omicverse_privacy`,
  keyed by kernel ID. Each entry is `reviewed`, `not_reviewed`,
  `not_installed`, or `protection_not_confirmed`. An absent entry carries
  no assurance. The review describes the installed copy in the kernel
  definition’s environment; the hook checks the actual copy at import.
  Page text: “Sandhill sets up a block for OmicVerse’s known location lookup
  and usage report.” For an uncertain launcher show “Protection not confirmed
  for this kernel.” Methods for a reviewed, protected analysis: “Sandhill
  blocked OmicVerse’s location lookup and usage report during this analysis.”
  For an unreviewed copy: “Sandhill blocked the known OmicVerse usage
  report, but this version has not been reviewed for other reporting.”
  For an uncertain launcher: “Sandhill could not confirm OmicVerse usage
  reporting was blocked during this analysis.” Omit the methods line when
  OmicVerse was not used.
  On Welcome → R and Python, each open Python card shows one quiet line
  for its kernel's entry, with no button (2026-11-26): reviewed, “Sandhill
  sets up a block for OmicVerse’s known location lookup and usage report
  in every Python session it starts.”; not reviewed, “Sandhill sets up a
  block for the known OmicVerse usage report, but this version has not
  been reviewed for other reporting.”; protection not confirmed,
  “Protection not confirmed for this kernel (<kernel name>): its launcher
  may drop Sandhill’s OmicVerse block.”; nothing when OmicVerse isn't
  installed or there is no entry.
- Kernel status is a dot inside the picker,
  after the kernel name. The Console's picker shows its bound file and kernel
  together; it lists the bound file's kernel, the device's other sessions and
  new kernels. Activating or running a document, or clicking a Kernels row
  (in the device menu since 2026-11-29, `window.md`), moves the Console to
  that session; Variables, Help and Packages show the
  Console's kernel, so opening a file without one keeps them (Juanjose,
  2026-11-13). A Kernels row is one line: icon, name and version, then the
  open files using it. Above 80% of device memory used by
  kernels, warn once per crossing.
- A notebook's kernel starts with its first Run, not as the notebook opens
  (Juanjose, 2026-12-13, Q1282).
- The Files
  pane has no toolbar row: sort, new and refresh sit in its tab bar. The
  Console keeps an unsent draft per session, and its picker sits against
  the restart button.
- Kernel names (Juanjose, 2026-11-15) have one format everywhere: language,
  version, environment in brackets, and for R the kernel after a dot:
  "R 4.6.2 · Ark", "R 4.4.1 (omicverse) · IRkernel", "Python 3.12
  (omicverse)", "Python 3.13". Python shows two parts of its version, R
  three; no environment, no brackets. The kernel's own `display_name` is
  never shown; a kernel that isn't running gets its version from its R or
  Python, asked once by the daemon. Kernel pickers drop the grey
  environment line when the name already shows it.
- Full status/errors remain in tooltips. List only runnable kernels, including
  conda/mamba kernels; do not add a separate environment inventory or disabled
  rows for environments without a kernel (Juanjose, 2026-11-08). This is the
  pickers' rule: Welcome → R and Python lists conda environments with
  Python but no ipykernel, only to offer Add ipykernel (Juanjose, 2026-11-19;
  `docs/design/python-ready-plan.md`). Kernels whose
  program is gone (left behind by an upgraded or removed R or Python) are
  not listed; a document that chose one still gets the "wasn't found" error
  rather than another kernel (Juanjose, 2026-11-15). An R without
  IRkernel (Ark doesn't count) gets an "Install IRkernel for R x.y…" action
  below the picker's kernels and in project settings; a confirmation says
  what changes, it runs as a job, and Sandhill never uninstalls it (Juanjose,
  2026-11-14; `docs/design/done/irkernel-install-plan.md`).
  Kernel recovery: live session, then the document's remembered choice, then
  project default. Missing remembered choices never silently change environment.
- Console kernel selection starts its session automatically; no Start button.
  An empty Variables pane or Console offers to start the project's default
  kernel, by its name ("Start R 4.6.2 · Ark"), and Choose Kernel…, which
  opens the Console's picker (Juanjose, 2026-11-26;
  `docs/design/look-refresh-plan.md`, question 4). The default is the
  project's kernel for the open document's language, else its R, else its
  Python, else the kernel the Console used last in the project; with none
  installed, only Choose Kernel…. The editor with nothing open offers New
  Notebook and New Quarto Document, as Files' + menu does.
- Kernels are started in their own process group and must outlive the daemon.
  Shutting one down asks it to stop and, if a run keeps it busy, interrupts
  that run after a second; that is still graceful, and killing it stays a
  separately confirmed choice. A kernel that loses one of its ports to
  something else before binding it is started again, up to twice (2026-11-14).
- Code that asks something (R's `browser()`, `readline()`, `menu()`;
  Python's `input()`, `getpass()`, pdb, `breakpoint()`, `%debug`) is
  answered in the Console: the kernel's own prompt takes the place of `>`
  and the answer is typed after it on the same line (2026-12-03); Enter
  sends it, a password goes in a hidden field, and once sent the line
  stays in the output as typed (a password's keeps only the prompt). A tool's quiet run that
  asks is interrupted; an agent is told its code waits for the user. A
  visual debugger (breakpoints in the editor) stays out (Juanjose, 2026-11-17;
  `docs/design/done/console-input-plan.md`).
- The Packages pane (Juanjose, 2026-11-20;
  `docs/design/clean-footprint-plan.md`) installs, updates and removes
  through the same confirmation as Getting Ready (what, tool, folder, the
  exact command) as a job with progress, never by typing code into the
  Console. Installs go in Sandhill's record with the reason "From the
  Packages pane".
- With "Everything in one folder" chosen (Juanjose, 2026-11-20;
  `docs/design/clean-footprint-plan.md`), kernel pickers list only
  Sandhill's own kernels, and kernels, the Terminal, jobs and the
  agents' commands use only its R and Python: their libraries, caches
  and settings live in its folder, and the home folder's `.Renviron` and
  `.Rprofile` are not read (a project's own `.Rprofile` still runs). A
  document asking for another kernel gets the "wasn't found" message,
  which says the R and Python page can switch.
- Missing packages (Juanjose, 2026-11-20;
  `docs/design/clean-footprint-plan.md`): when a notebook, script or
  Quarto file opens (and when its kernel changes or an install ends),
  Sandhill reads its `library()`, `require()`, `pkg::` and `import`
  lines; packages its kernel lacks are offered in one bar at the top
  (Install…, Not Now), with import names matched to what installs them
  (`sklearn` is scikit-learn). An error saying a package is missing gets
  an Install button beside Fix and Explain, also without the AI pane.
  Every such install goes through the usual confirmation. A failed
  install says what went wrong in plain words with its fix as a button
  (Install Developer Tools, Choose Another Source, Free Up Space), the
  log one click away.
  A Guide step whose run stopped on "Missing R packages" gets Install
  beside that line (Juanjose, 2026-12-16: "提示缺包的时候，能否加个安装按钮"),
  in every R Guide: the shared step page, RT-qPCR's and Western blot's
  pages, and the image Guide's Compare groups. The R that runs the step
  is asked again which of them it lacks and where they would go (the
  Guide's own session, else the project's R), then the same
  confirmation and job, on the device the Guide runs on. Once they are
  in, the line goes and the step says "Installed. Run the step again.";
  a failure keeps the line, and so does a package R lists as installed
  but the step couldn't load (it says so, with R and Python to check).
  Explore a Table's "Missing R packages" line has the same Install
  (Juanjose, 2026-12-16), asked of the session that ran it; once they
  are in, it says "Installed. Run it again." It runs only in R, so it
  never names missing Python packages.
- **Stop ends a Shiny app also while it prepares a page** (2026-12-25). R
  drops an interrupt that comes then (httpuv catches it) and the app went
  on. Sandhill now asks the app whether it still answers, and interrupts it
  again each time it does. One that doesn't within 10 seconds is left alone:
  it is putting its things away (`onStop`), or is at a long page, and Stop
  can be pressed again.
- **A double click on a chunk's Run runs it** (Juanjose, 2026-12-25). Its second
  click fell on the Stop that takes Run's place and ended the run. Stop now
  leaves out the second click of a double click that began before it came, told
  by the Mac's own click count, and takes any other press at once.
- **Stop never ends R or Python itself** (Juanjose, 2026-12-25: "小毛病也一起
  修"). It is meant for the code that runs.
  - Pressed right after Run, before the kernel is in the code, it waits and
    stops the code as it begins. It was lost, or it stopped Sandhill's own code
    at the start of a session.
  - IRkernel heeds an interrupt only in the user's code. One just before it, or
    after it while the last figure was drawn, ended R with all it held. IRkernel
    is now told at its start to keep the first for the code, and to finish the
    figure and drop the second (`startup.rs`).
  - Python gives a run no answer when the Stop comes as its code is over. The
    run said "running" for ever; now it ends as stopped after 2 seconds.
- **Stop ends all of a run's code, not only the line that runs** (Juanjose,
  2026-12-25). Ark runs code line by line: after Stop it went on with the next
  lines and said that all went well. Now the rest is left out and the run ends
  as stopped, as in IRkernel and Python. The same in the Console, a cell, a
  chunk and a Guide's step.
  - A line that never looks for an interrupt (`solve()`, `svd()`) still runs to
    its end. The next one doesn't begin.
  - Code that catches the interrupt itself goes on, as it asks to. A Guide's
    Stop then interrupts it again after 2 seconds.
  - Not settled, a limit of today: R drops an interrupt that comes while
    `system()` runs another program, in both kernels, so the lines after it
    run. Once that program has ended the Console's Stop can be pressed again;
    a Guide's comes again every 2 seconds, which short lines can be over
    before.
  - Runs that wait behind the stopped one stay as each kernel has them (below).
- **A run is never given to an R or Python that has just ended** (Juanjose,
  2026-12-25: "小毛病也一起修"). Sandhill looks whether the kernel lives only
  every 2 seconds, and a run within them was lost. It now also looks before
  each run.
  - In a document in front and in a Guide the kernel starts again by itself and
    the run goes there, as Run does for a kernel known to be gone; once for a
    press.
  - A cell of Run All behind one that the kernel did take doesn't start it
    again: the results before it are missing. It says "R has stopped, so this
    didn’t run."
  - The Console says the same over the prompt, and the code stands at the
    prompt still, also at that of the kernel chosen next.
- **A run ends with an R or Python that ends while the daemon is away or
  starts again** (Juanjose, 2026-12-25), as after any other loss of a kernel:
  what it had shown stays, and nothing says "running" any more. That went on
  for ever, and when the kernel ended in the middle of being taken back the
  daemon never came up at all.
  - A daemon that takes a kernel back stops trying once its process is gone,
    not after a time: one that is only busy is waited for.
  - Runs that earlier daemons left so end as the daemon starts.
- **Sandhill's own reads and the user's code don't stop each other**
  (Juanjose, 2026-12-24). A read is what Sandhill asks a session by itself
  (`quiet`): a table's page, Variables, Help, packages, a cell map, a figure
  drawn again.
  - An error in a read drops nothing that waits behind it. IRkernel would
    drop all of it, so its sessions are told at their start to go by the
    request's `stop_on_error`, as Python does.
  - A read that the kernel drops behind an error in the user's code is asked
    again by the session (`session.rs`), as the same run. It had not begun,
    so nothing runs twice. Only one that is being stopped isn't asked again,
    nor a cell map's read when the user's code now runs or waits.
  - The user's own code, an agent's and a Guide step's that shows in the
    Console stay as each kernel has them: IRkernel and Python drop the runs
    that wait behind an error in them, and Ark runs them.

## Plots
- There is no Plots pane (Juanjose, 2026-12-06, question 818, and
  2026-12-07, question 847; `docs/design/done/remove-plots-pane-plan.md`). A
  plot stays where it was drawn: under its Console run, its notebook cell
  or Quarto chunk, in the card of the AI turn that made it, or in its
  Guide step, and each place opens it in the plot window. This replaces
  the pane of 2026-11-28 (questions 324, 354 and 356).
- Console plots stay inline, with Zoom and Copy under each. Notebook and
  Quarto plots have Zoom and Copy over their top right corner while the
  pointer is on them, as a cell's own toolbar (Juanjose, 2026-12-07,
  question 847, with question 826). Previous and Next in the plot window
  go through every plot of the plot's session, oldest to newest (question
  823); a picture with no session behind it is shown and saved as drawn,
  except a Guide figure's Save (below).
  A plot made by a press on a Guide or Explore button opens in the plot
  window once drawn; plots Sandhill or an agent draws on their own stay
  in the Console (question 825). The plot zoom and
  save window (Juanjose, 2026-11-14; `docs/design/done/plot-save-window-plan.md`)
  keeps the preview full height with a 260px settings column on the right
  (under it when narrow), hidden or shown by a title-row button remembered
  on this Mac; a PDF can be saved rasterized (matplotlib's data layers, R's
  whole plot).
- "Save recipe beside it" starts off and is remembered on this Mac
  (Juanjose, 2026-11-18). With it on, replacing a figure also replaces its
  recipe after the figure's confirmation.
- The plot zoom popup moves by its title with the regular arrow cursor
  and resizes by any edge or corner, with resize cursors only at the
  border and no corner grip. The popup stays inside the window (Juanjose,
  2026-11-23).
- The plot window shows a plot as its session drew it unless Redraw
  preview is ticked; Save draws it again at the size picked there
  (Juanjose, 2026-12-04: the Plots pane's As drawn, which went with the
  pane on 2026-12-07, question 847). A figure from a Bulk RNA-seq or
  ATAC-seq Guide step shows as the step saved it, and its Save draws it
  again with the step's code and the figure's options in the project's R
  session, at the size, resolution and format picked (PNG, SVG or PDF)
  (Juanjose, 2026-12-07, question 864, with question 835;
  `docs/design/figure-options-plan.md`). Every figure of these two
  Guides is drawn again this way, not only those with options: Read
  quality and the two countings compared from what their steps measured,
  Nearby genes and Motifs by running their analysis again with its files
  written aside; the step's own pictures and files stay as they are, and
  a note under the settings says how the figure is drawn again
  (Juanjose, 2026-12-07, question 874). Bulk RNA-seq's Read quality
  bars, the quick count's and the full pipeline's, keep room under them
  for the longest sample name, never less than a quarter of the
  picture's height nor more than half of it: a short page for a paper
  gives the bars most of its height, and the step's own picture stays
  as it was for ordinary names (Juanjose, 2026-12-07, question 877).
  ATAC-seq's Read quality bars (usable fragments and fragments in
  consensus regions) keep room under them for the longest sample name
  alone, never more than half of the picture's height, with no floor of
  a quarter (Juanjose, 2026-12-07, question 879, then question 887);
  its two line charts (fragment sizes, signal around gene starts) keep
  their own margins (question 886). In all these bar figures the right
  margin leaves room for the last slanted names, so long names stay
  inside on the right; and the full pipeline's read pairs keep their
  bars when every aligned share is a whole number (question 879).
- A Guide's figure is drawn once for the Console and again for its file, so
  the saved figures stay as they are (Juanjose, 2026-12-13, Q1283).
- The Bulk ATAC-seq Report and its figures call regions regions, and
  volcano labels prefer gene symbols over bare Ensembl IDs. The Report
  draws missing Read quality figures from a legacy project's saved
  measurements. The human Motifs step keeps one model per factor and
  prefers the human model. Pathways says when raw p-values are missing
  and the chosen method needs them (Juanjose, 2026-12-07, question 888).
- Check FOXA1 in the consensus and unchanged regions against a GC-matched
  genomic background when interpreting the most-opened bin (question 889).
  After checking the saved results, remove the LNCaP run's Nextflow work
  folder and keep the results (question 890; Juanjose, 2026-12-07).
- Group titles above the volcano and the pathway dot plot use the
  corresponding change colours, including the project's chosen scheme.
  PCA gives its two axes the same limits and scale (Juanjose, 2026-12-07).
- Every volcano names its two groups above its two sides, in the down
  and up colours: over the regions past the fold change cutoff, or over
  its halves when no gene passes the cutoff on a side or the axis stops
  short of it. A p-value colour bar never labels two ticks the same.
  Motifs by bin keeps its factor names apart: the figure grows to a
  square as rows are added, then the names get smaller; at a paper's
  size they only get smaller, and when even 5-point names don't fit only
  the most significant rows that do are drawn, with a line saying so.
  Its colour bar's numbers keep apart (Juanjose, 2026-12-07,
  question 897).
- PubOmixR itself gets the fixes Sandhill works around: a p-value colour
  bar never repeating a label, the volcano's group names when no gene
  passes the cutoff, and the size legend below, in a new version 0.3.1
  (Juanjose, 2026-12-07, Q909). Juanjose approved its push and
  Sandhill's pin moved to it the same day, its own fixes removed;
  Explore's terms dot plot, which Sandhill draws, keeps Sandhill's
  labels for its colour bar (Q916). The
  single-cell R Guide's and the Python Guide's volcanoes also name their
  two groups over their two sides, in the colours of their down and up
  dots (Q910).
- A volcano's dot-size legend is titled "Mean normalized count" (Bulk
  RNA-seq) or "Mean normalized reads" (Bulk ATAC-seq, whose dots are
  regions), and its keys are real counts (10, 100, 1,000) while the dot
  sizes stay on the log scale (Juanjose, 2026-12-07, Q911).
- A volcano's up and down gene counts are written in plain type, not
  bold, in their colours and size (Juanjose, 2026-12-07). PubOmixR
  0.3.2 draws them so, and Sandhill's pin moved to it the same day.
- No text in any figure is bold: "全部不要粗体，任何图都是，粗体不好放文章里"
  (no bold at all, in any figure; bold is bad for putting figures in a
  paper) (Juanjose, 2026-12-07). Every figure the Guides and Explore
  draw or save is written with plain text, whatever drew it: PubOmixR,
  scop, pheatmap, ComplexHeatmap, OmicVerse, scanpy or Sandhill itself.
  Sandhill makes their text plain as the figure is drawn and leaves
  their code as it is; italics stay italic. PubOmixR 0.3.3 draws no bold
  of its own, and Sandhill's pin moved to it the same day.
- GSEA bar and ridge plots colour each gene set by its direction, as the
  volcano colours genes: positive NES in the project's up colour (red),
  negative NES in its down colour (blue), following the colour settings
  and the colour-blind safe choice; the shade shows the FDR, the more
  significant the stronger the colour. The legend has an FDR shade bar
  for each direction, "FDR (NES > 0)" and "FDR (NES < 0)" (Juanjose,
  2026-12-07, Q930). Before, one red-to-blue scale showed FDR alone, so a
  set with positive NES could be blue. PubOmixR 0.3.4 draws them so.
- A cell map is not a plot; a figure saved from one is drawn by R or
  Python, shows in the Console like any run, and opens in the plot
  window (Juanjose, 2026-12-04, and 2026-12-07, question 847; see Cell
  map).

- Saving for a paper (Juanjose, 2026-12-08, Q1076,
  `docs/design/stats-graphs-plan.md`): the plot window's Save offers
  TIFF, compressed without loss at 300, 600 or 1,200 dots per inch,
  beside PNG, SVG and PDF, and widths by name (one column 89 mm, one and
  a half 120 mm, two columns 183 mm) beside a typed size, for every
  figure Sandhill draws, the Guides' included. PDF and SVG keep text as
  text; colours stay RGB. Explore's figures (the plan's phase 1) and the
  bench Guides' (phase 2) are drawn again by Save, and take Options… and
  the project's colours as the Bulk Guides' do.
  TIFF starts at 600 dots per inch and PNG at 300 (Juanjose,
  2026-12-09, Q1104); each format keeps its own resolution unless the
  person typed one.

## Completion, documentation and Help
- Code completion (Juanjose,
  2026-11-13): a plain word's first two letters open the list after a
  3-second pause (Tab opens it at once; while blanks are being filled, Tab
  moves between them instead [2026-12-04]), the third letter and letters after
  `. $ @ :: ( , [` at once; accepted functions get `()` with the cursor
  inside (Ark's snippets become plain text) [replaced on 2026-12-04:
  templates and required arguments become blanks, see below]; the signature hint sits above
  the caret line, in the Console as in scripts (2026-12-03), never under the
  title bar or over an open menu. The hint and the completion list never
  cover each other (Juanjose, 2026-11-26, as the old app had it): the list
  opens under the line and the hint over it; when either has to go to
  the other side (a line near the window's foot opens the list upward,
  the Console's too since 2026-12-03; a line just under the title bar puts
  the hint below), the hint waits while the list is open
  and comes back when it closes. The hint closes when the caret leaves
  the call's parentheses, when its editor loses the focus or goes (a tab
  or file switched, a pane closed), when the text before its call changes
  however it changed, on Escape (an open completion list takes the
  first; the hint stays closed for that call while the caret is in it,
  and Escape does nothing else [2026-12-04: while blanks are being
  filled, the same Escape also stops them]), and in the Console when the line runs,
  the input empties, the kernel or session changes, the kernel stops or
  restarts, or the Console is cleared; the completion list closes on
  those Console changes too (Juanjose, 2026-11-26).
- Completion (Juanjose, 2026-11-14): a lettered, coloured
  badge before each item says its kind; the list is placed by its own size
  and its documentation sits beside it, in the same floating surface with
  a line between (Juanjose, 2026-11-26; the picked item tinted neutrally), in a fixed panel (the user drags its
  corner), so browsing never moves either; neither enters the title or
  status bar. Documentation and Help pages show prose in the interface font
  and code in the code font with highlighting, as AI replies do (plain
  docstrings are converted; R help `<pre>` blocks are R code). Code spans
  and blocks follow the document font rule in [Look](look.md).
  The hover popup's corner away
  from the text drags to resize it for the session. Every suggestion shows
  its documentation: items that come without it (Ark's, kernels') are
  looked up once selected; no "Live kernel" label. While typing, the
  documentation beside the list waits until 3 seconds pass without typing;
  Tab shows it at once (Juanjose, 2026-11-15). F1 (fn+F1) on a name in a
  script, cell or the Console opens its page in Help, from the file's own
  kernel (the Console moves to it), else the Console's.
- The explanation box (hover) shows only while the pointer rests 3 seconds
  on a name's own letters, never for the blank space past a line's end,
  and covers that name only, not the list or call around it; leaving the
  name closes it (Juanjose, 2026-11-16). In completion lists, names in the
  Variables pane or assigned in the document come first (Juanjose, 2026-11-16).
- Editor details (Juanjose, 2026-11-16): Python's explanation box shows its
  signature coloured as code, like R's (Sandhill asks the language server
  for Markdown). Files and folders are offered only when Tab asks, never
  while typing in a string. R's `...` is never offered as an argument and
  a call whose only parameter is `...` (`c(`) or that has none shows no
  hint. Enter inside an open call or list lines the new line up under the
  first argument, or one step in when the bracket ends its line (R 2,
  Python 4 spaces); after the call closes, the next line goes back to its
  statement's indent.
- Completion fills templates and a function's required arguments as
  blanks you Tab through (Juanjose, 2026-12-04); the plan is
  `docs/design/completion-blanks-plan.md`. A blank is a name written for
  you and selected, so typing replaces it; Tab goes to the next blank,
  Shift+Tab back. The rules his answers settle (2026-12-04):
  - R arguments count only when R really needs them (Q603 A): no
    default, not `...`, never tested with `missing()` in the function's
    code, only the first argument of a generic (an S3 generic adds what
    its default method needs) and of a function that reads its own call
    with `match.call()`. So `results` gives `results(object)`.
  - Tab with the list open goes to the next blank and keeps what was
    typed; Return takes the suggestion (Q604 A).
  - One Escape stops the blanks and closes the hint. The blank selected
    becomes a caret at its end, not the word selected (Juanjose approved
    this change, made while building phase 1, on 2026-12-04).
  - Untouched blanks never run: Return in the Console, ⌘↵ and ⇧↵ select
    the first untouched blank instead. Escape first keeps the names as
    written.
  - A template whose name is exactly what was typed goes to the top of
    the list, its plain keyword next (`for` typed: the `for` template,
    then the keyword `for`) (Juanjose approved this change, made while
    building phase 1, on 2026-12-04).

## Data explorer
- A table that can be typed into exists only in Explore a Table's New
  Table… (Juanjose, 2026-12-08, Q1065, `docs/design/stats-graphs-plan.md`);
  the data explorer stays read-only.
- A subset of an AnnData opens as the whole object does (2026-12-25, asked
  for by Juanjose; how is as built that day): its X, layers, obs, var, obsm,
  varm, obsp and varp, with old and new anndata.
  - A matrix is read from the object the subset was made from, only the rows
    and columns shown, sorted or searched. anndata itself copies all of the
    subset's matrix each time it is asked for it, which could fill the
    memory; so could listing the variables, which did ask for it.
  - Its cell map reads a gene the same way: that gene's column alone, from
    the object the subset was made from.
  - The subset stays a subset.
  - Its size in Variables is left empty: it holds no matrix of its own, and
    anndata copies them all to count them.
  - A sparse matrix opens as a table in neither.
- The data explorer's column edges drag to resize (Juanjose, 2026-11-14): no
  type line under names; each header's ⋮ menu (Copy, Select, Pin/Unpin,
  Sort Ascending/Descending with ⇧ adding a key, Clear Sorting, Add Filter)
  replaces click-to-sort; pinned columns stay left while scrolling sideways.
  The project keeps each table's pins and dragged widths with its sorting,
  filters and hidden columns, by column name; Reset View forgets them.
  The row names' edge drags too (Juanjose, 2026-12-26).
  Cells use the interface font at the label size with fixed-width digits
  (gene names read as words, numbers still line up); headers are the
  label size, medium, muted (Juanjose, 2026-11-26, the Text design; the code
  font before).
  The action row (Juanjose, 2026-11-14; `docs/design/done/data-explorer-redesign-plan.md`;
  a pane strip like every pane's since Juanjose, 2026-11-26, the look
  refresh, with each header's ⋮ always shown, muted (Juanjose, 2026-11-26:
  hidden until reached, its room read as a gap, as with the pane size
  buttons), and a table filtered to
  nothing saying "No rows match these filters" with Clear Filters (named
  so the chips' "Clear all" keeps its one meaning, 2026-11-26), which
  takes the filters and the search away and keeps the sort) holds, left, the column panel toggle, the table's name (code on hover) and
  a status dot (green live, amber running, red error); right, in a fixed
  order, Search, Filter ("Filter · 2" with filters on), one Export menu
  (Copy as Code, Copy Filters as Code dimmed without filters, Save as CSV…),
  Read again, Open in a new window and an icon-only gear (column panel by
  default, Reset View). Menus open under their buttons. While filters or
  sorting are on, a row of wrapping chips sits over the table (filters
  change, sort keys flip, × removes) with Clear all. The column panel has a
  COLUMNS heading with "6 of 7" and a ⋯ menu (Show/Hide All Columns), a Find
  column field, then one 32px line per column: fold arrow, type badge
  (num, int, str, cat, bool, date, other), name, sparkline, missing share
  (count on hover), and the shown checkbox last. Each type has its colour
  (Juanjose, 2026-11-26): numbers teal (int paler), text lavender, categories
  pink (bool paler), dates amber, anything else grey, on the badge, the
  sparkline and the folded histogram. A category's values (a factor's
  levels, or text with at most 20 values sorted A to Z, or FALSE and TRUE)
  take the plot style's NPG colours for positions 1 to 10 (Juanjose,
  2026-12-08, “将不超过10组默认用NPG配色，其它不变”) and D3 category20's
  paler ten for positions 11 to 20, in that order. Sandhill uses all rows
  to set the colour order so filters never recolour the values. A dot
  marks each value in the panel. Columns with more than 20 values or one
  value per row, missing values and table cells take no value colour. The
  accent is off the badges and charts (`look::data`; look refresh step
  31). A column pointed at gets a 7% wash, the column selected in the
  table is raised, a hidden column's badge and sparkline drop to 40% with
  its name muted, and a value that is the active filter is raised under a
  "column = value ×" chip in the fold. The sparkline is 3n wide and n high
  at Interface size n, the dot n − 6; above 20 values the fold says the
  bars keep the type's colour. Folded statistics: a wide
  histogram between min and max with mean and median, or each common value
  with a share bar (click filters to it), then "N distinct · N missing".
  With the summaries, R and Python send each category, text or yes-or-no
  column's values in a plot's order (a factor's levels in use, text sorted
  A to Z, FALSE before TRUE; a pandas category's own order), counted over
  all rows so a filter never changes them, when there are at most 20 and
  not one per row (Juanjose, 2026-11-26; look refresh step 30).
  Clicking a column scrolls the table to it. Columns start as wide as their
  title and what the first rows read hold; a whole-column selection
  uses the lighter tint.
  Titles and numbers show whole; words alone make a column at most 320
  points wide (more at larger text). Chosen while building it (2026-12-26):
  only a few texts of each column are measured, the first time it is read,
  with its least and greatest numbers once its summary comes, however long
  the table is; scrolling down measures nothing and moves no column.
- Number columns offer **Not between** and **Absolute value greater than**
  (Juanjose, 2026-12-15, Q1379). Not between keeps values below the first
  limit or above the second, with neither endpoint included. Absolute
  value greater than keeps values whose magnitude exceeds the limit.
  Both skip missing values. Each condition still has to pass alongside
  the other filters. **Copy Filters as Code** gives the same conditions
  in R or pandas.
- Copying a block of cells (Juanjose, 2026-12-04;
  `docs/design/explorer-copy-plan.md`, approved; it brings
  back the GPUI app's *Read-only table selection* of 2026-11-11, lost in
  the move to nsh).
  - **Selecting.**
    - A drag, or a press and a Shift-press, selects a rectangle of cells
      (nsh 0.8's `cellRangeSelectable`).
    - Shift-arrows grow it, and ⌘⇧ with an arrow goes to the table's
      edge.
    - A title's press selects its column, and a Shift-press on another
      selects every column between.
    - ⌘A selects every cell shown.
    - Escape clears it, and so do a sort, filters, the search, pins,
      hiding or showing columns, and Reset View.
    - ⌘-click is not offered (one rectangle).
    - The `#` column's row names can be part of a block (Q607).
  - **Copying.** ⌘C, the right-click Copy and ⋮ ▸ Copy Column all go
    through Sandhill's one copy. It gives:
    - tab-separated text without a header row (2026-11-11);
    - numbers as shown (15 significant digits from R, exact from Python);
    - missing values as empty cells;
    - factors and categories as their labels;
    - text with tabs, line breaks or quotes in double quotes, and text in
      full;
    - hidden columns left out, pinned columns first, and rows in the order
      shown.

    Right-click ▸ Copy with Names adds the column titles and the row names
    (Q606).
  - **Big blocks.**
    - A block in the loaded page copies at once.
    - Otherwise one daemon call (`table_copy`) reads it, with "Copying N
      cells…" and Cancel in the footer.
    - More than 1,000,000 cells copies nothing and points to Save as CSV….
  - **The look.** The block takes the 2026-11-14 tint, with a 1-point
    accent outline (both ink since 2026-12-18, Q1500 A). The footer shows its size at the left and the counts at
    the right.
- **The tables in the Guides.** Juanjose asked on 2026-12-16 that they can be
  selected and copied ("向导分析里的表格可以选择和复制"). How it is done below
  is as built that day, not yet looked at by him. The data explorer's ⌘C
  stays values only, without the column names; Copy with Names brings them
  (Juanjose, 2026-12-16, Q1390).
  - A table a step opens (All results, Higher terms, the counts…) is the
    data explorer's and copies as above.
  - A table drawn in a step's page selects as text on a web page does
    (`app/src/quick/guided/copying.rs`, on the one box every such table
    uses, `reads::view::table_box`):
    - A drag selects across the cells and rows, a Shift-click extends it,
      and ⌘A takes the whole table once it was pressed.
    - ⌘C copies a tab between cells and a line for each row. A minus sign
      before a digit is written as Excel and Prism read it, and a dash
      standing for no value is an empty cell.
    - Right-click gives Copy and **Copy Whole Table** (every row, under the
      column names).
    - A cell that shows a tick, a field, a menu or buttons copies as its
      value (Yes or No, what is typed, the choice), so every row has as many
      cells as there are column names. Guess tags and buttons' words are
      left out.
    - It has no cell rectangle: one column alone is copied from the whole
      table, or from the data explorer where the step opens it.
  - Your samples keeps its picked rows (Q1360) and its columns dragged by
    their names (Q1362), so its text doesn't select: ⌘C copies the picked
    rows while the table was pressed last, and right-click gives Copy (the
    picked rows, or the row under the pointer) and Copy Whole Table.
  - The plates keep their own well selection (Q1347).
  - The checks beside a step select as text, one at a time.
  - Every table, before and after, with pictures:
    `docs/design/ui/guide-tables/built.html`.

## Cell map
- Sandhill has a cell map (Juanjose, 2026-12-04;
  `docs/design/done/cell-map-plan.md`, approved): a UMAP or other
  embedding of the object in a session, drawn on the Mac by the graphics
  card. A measured trial came first; all its steps are built (2026-12-24).
  - **The drawing.** nsh's GpuView with wgpu; nsh's `shader` feature is
    on for it. This replaces "no `js` or `shader`" in the stack
    (`CLAUDE.md`, until 2026-12-04).
  - **Four frame buffers.** Sandhill kept its own patched copy of
    nsh-engine with four frame buffers per GPU view, not nsh's three, so
    the map zooms at 60 frames a second, not 40, until nsh makes the
    change (Juanjose, 2026-12-04, Q629; nsh issue
    <https://github.com/longbridge/nsh/issues/4415>). nsh 0.9.0 keeps
    four itself, so the copy was dropped with the move to it (2026-12-11,
    Q1239).
  - **Where.** A tab beside the documents, opened by the map button on
    an AnnData, Seurat object or SingleCellExperiment in Variables; one
    tab per object; Open in a New Window as a Data Explorer has (Q619 A).
  - **Data.** Positions are read once through quiet daemon calls and
    kept on the Mac, so zooming, panning, the name under the pointer and
    the lasso never ask the session. It is live after each run.
  - **Always fit.** When a session's positions for an open map change in
    any way (a UMAP run again under the same name for as many cells, or
    any other change), the map fits the whole new layout, whatever the
    zoom was. Recolouring, renaming values, or a run that leaves every
    position exactly as it was does not move the view (Juanjose,
    2026-12-04, Q630). A map's remembered view is saved with a
    fingerprint of its positions; a map reopened on positions that differ
    from it fits the whole map, and on the same positions keeps the saved
    view. A view saved without a fingerprint fits (Juanjose, 2026-12-04,
    Q631).
  - **Colour.** By a column or a gene. Categories take the object's own
    colours when it has them. Otherwise, up to ten categories use the
    plot style's NPG colours (Juanjose, 2026-12-08,
    “将不超过10组默认用NPG配色，其它不变”), adjusted for readability as in
    the data explorer. Past ten the map uses D3 category20, with Dark 3
    colours added past twenty. The panel's legend shows the column's
    values. Numbers and genes run from a faint grey to the single-cell teal.
  - **A gene's colours** (built 2026-12-23; the plan, "Step 2").
    - The value is what the object's own tool plots: scanpy's `raw`, else
      `X`; the default assay's `data` in Seurat; `logcounts`. The panel's
      menu "Genes from raw" picks another place, and the legend and the
      footer name it.
    - The scale runs from the 1st to the 99th percentile. Where those are
      one number (a gene in fewer than one cell in a hundred) it runs from
      the lowest to the highest value, and the panel says so. A cell with
      none of a gene is never teal.
    - A cell without a value is paler than one with zero, and counted.
    - Cells with more of a gene are drawn on top.
    - Genes that share a name are listed as "1 of 2" and "2 of 2", and the
      map names the one it shows.
  - **Never old colours as new.** Values are shown only with the positions
    they were read beside. Until new ones are read the map keeps the
    picture it has under that picture's own name, and says what it waits
    for ("Waiting for the session to read CD3E"), with a × to take it back.
    After a run the colours are read again; until then, or when the session
    is busy or has ended, the footer says they are from before the last
    run. A gene of a map of over 500,000 cells that took more than a second
    to read is left until Read Again, which the footer says too.
  - **Names on the map.** A button in the row of tools writes a category's
    values at the middle of their cells. They stay while a gene colours the
    map. Where two would cover each other the one with fewer cells is left
    out; zooming in makes room for it.
  - **Picking** (built 2026-12-24; the plan, "Step 3").
    - A lasso: its button, or ⇧ held. A loop picks the cells inside it and
      on its line, ⇧ adds, ⌥ takes away, Escape clears. Where a loop
      crosses itself, everything it goes around counts as inside. A cell
      hidden in the legend is never picked, and one hidden after it was
      picked stays picked; the footer counts those.
    - Picked cells keep their colour and the others fade into the
      background, however many lie on each other.
    - Copy Names puts the names on the clipboard, one a line.
    - Send to Python… or Send to R… makes a list, a yes or no column or a
      new object. Its code is shown first, runs only when Send is pressed,
      and then is an ordinary run. Up to 50 cells are written into the
      code; more go into a new file in the session's folder, which stays,
      as the code in the history reads it.
    - A name in use is replaced only when a box is ticked that says so,
      names the language or the object needs are refused, and a file is
      never overwritten.
    - Cells whose names can't tell them apart go by number, and the code
      stops if the object's cells are no longer the same.
  - **Never the wrong cells.** Before copying and before sending, the
    object is read again and must still have the same cells at the same
    places in the same order; the code Send runs goes in only if nothing
    else ran since that reading. A run that changes the cells or their positions
    clears the pick and says so. A session that is busy or has ended is
    said, and nothing is copied or sent.
  - **A map's read never raises an error in the session**: it prints it
    (2026-12-24). For every read, see "Sandhill's own reads" under Kernels
    and the Console.
  - **Figures.** Save as Figure asks R or Python to draw the same view;
    it shows in the Console like any run and opens in the plot window
    (Juanjose, 2026-12-07, question 847). The map itself is not saved as a
    picture (Q620 A). Built 2026-12-24; the plan, "Step 4".
    - The same view is the same cells, colours, ends of the scale and
      drawing order, the part on the screen, the names on the map, and no
      hidden groups. With cells picked the others are faded in the figure
      too, and the popup says so (for now; Juanjose may want it otherwise).
    - The paper is white, so a figure has the map's Light colours in Dark
      too.
    - The code is shown first and runs only when Draw is pressed. It is
      code to keep and run again, and leaves nothing in the session. A list
      of over 50 picked cells goes into a new file, as for Send.
    - ggplot2 draws in R, with ggrastr or scattermore for the dots, and
      matplotlib in Python. One that is missing is named; Sandhill installs
      nothing.
    - The dots are a picture inside a PDF, so that it stays small; text and
      axes stay text and lines. No bold text.
    - Before it is drawn the object must still have the positions, cells and
      values the map shows; else nothing is drawn, and the map reads them
      again.
  - **The look.** The data explorer's row, panel and footer; the
    floating surface for the tooltip; the accent only for what is
    picked (ink since 2026-12-18, Q1501 A).

## Signal
- Sandhill has a genome browser of its own for a Bulk ATAC-seq analysis,
  the Signal tab (Juanjose, 2026-12-07, Q940–Q947;
  `docs/design/done/genome-browser-plan.md`, approved), drawn by Sandhill, not
  igv.js in a web view (Q940). Built in phases; phase 1 ("See the
  signal"), phase 2 ("Step through the changed regions"), phase 3 (the
  figure) and phase 4 (Copy the Tracks, the gene file's row, Recent and
  the notification) on 2026-12-08.
  - **What is drawn.** A ruler; one track for each group, in the order of
    Your samples' Levels and the group's colour from the project's colours
    (a step lighter in Dark); Every sample adds each sample's track under
    its group, thinner and lighter, a sample left out in Read quality
    faint with "left out" (Q942: groups first, Every sample one click
    away). Under them the open regions (the consensus regions) as grey
    bars and the genes of the run's own annotation, one transcript each
    (MANE Select, else Ensembl canonical, else the longest), plain bars of
    protein-coding genes only past 2 million bases in view.
  - **Where the numbers come from.** The daemon reads the run's bigWigs
    beside the files and answers a mean and a highest value for each
    column of the screen, by UCSC's rules, so the tab, rtracklayer and a
    figure R draws agree. The Mac keeps what it read in pieces of 1,024
    columns, a screen ahead on each side, at most 64 MB, nothing on disk.
    A run without group tracks shows each group as the mean of its
    samples, said under the name.
  - **One scale.** Every track on one scale, fitted to the highest mean
    in view and rounded up, written at the left of each track; no setting
    for a track's own scale. The pointer's label gives each group's height
    there, and the column's highest when a hill is narrower than a column.
  - **No track settings.** No track menus, colour pickers, other files,
    alignments, bookmarks or sessions; the tab opens where it was last
    left for the analysis (kept in this Mac's settings), and that is all
    it remembers.
  - **The changed regions.** Once Find changed regions has run: a
    Changed regions row under Open regions (opened in the project's red
    with an arrow up, closed in its blue with an arrow down), and under the
    tracks the list of the step's changed regions, as its cutoffs count
    them, biggest change first (Q943) or most certain first, All | Opened
    | Closed. A click on a row, ↑ or ↓ goes to the region, in the middle
    at twenty times its width (never less than 10 kb), marked with a band
    in the accent (ink since 2026-12-18, Q1501 A) down every row; "3 of 24,316" says where in the list.
    The list is the data explorer's table, its rows sent by the daemon in
    pages; its top edge drags. Before the step has run the list's place
    says so; after it runs again, the list follows by itself. The footer
    gives the comparison and its counts.
  - **A gene typed** shows its changed regions too (Juanjose,
    2026-12-14; KLK3's gained region just upstream of it in the LNCaP
    androgen receptor analysis sat just outside the gene's view): the
    regions Nearby genes gives the gene as their nearest gene, and those
    within 3 kb of either end of it (Nearby genes' promoter reach,
    ChIPseeker's `tssRegion`, `ATAC_PROMOTER`), with the room a gene has
    (a fifth of the stretch on each side, never under 10 kb). The view
    opens to at most 100 kb, where Nearby genes' distance figure ends its
    last measured bin, or to the gene's own view when the gene is longer;
    past that it shows the gene and its nearest regions only, nearest
    first, and the bar says "2 more changed regions of KLK3 lie farther
    away" ("changed peaks" in a ChIP-seq analysis) while that view stays,
    the first words to give way in a crowded bar. A gene with no changed
    region outside its own view, a place typed, and a region chosen from
    the list go where they went before; so does a gene before Find
    changed regions has run, or when the daemon gives no answer.
  - **The gene file** is made once per reference release from the run's
    annotation, beside Nearby genes' gene table with the same lock and
    receipt, the first time a gene is drawn or typed. It has its row in
    Sandhill's Files, "Gene file, GENCODE 50", with Remove asked in its
    row, held while it is being made or while a Signal tab that reads it
    is open on this Mac (built 2026-12-08).
  - **Copy the Tracks to This Mac** (Q945: A; built 2026-12-08) is in
    the tab's ⋯ with the tracks' size, an extra: the signal is looked at
    in the tab. Its review, over the Signal, names each track, the open
    regions and the changed regions (opened and closed, as BED files)
    with their sizes, the IGV session and the new folder (Downloads
    first, Choose… with the system's folder picker), with the room on
    the Mac; a copy that wouldn't fit is refused there. The copy runs
    with a progress card and Stop in the window's stack of notices; a
    stopped or failed copy leaves nothing. The folder holds
    `igv_session.xml` for people who use IGV: its paths relative to the
    folder, the group tracks first in the project's colours on one scale,
    the open regions in grey and the changed regions in the project's
    higher and lower colours, opening at the Signal's place. There is no
    Open in IGV: Sandhill never starts IGV, checks for it or links to
    it. The alignments stay on the server.
  - **A saved figure is drawn by R** (Q944), kept with Find changed
    regions (built 2026-12-08). Save as Figure… draws the stretch on
    screen with rtracklayer in the tab's own columns and rows and on its
    scale, so the figure's heights are the tab's, in the project's colours
    and with PubOmixR's theme, with the changed regions (a triangle up or
    down beside each colour) and the genes the tab drew; no text is bold.
    Pressed while the analysis's R is still starting, it waits for it
    (2026-12-25; it said that R hadn't started).
    It opens in the plot window, whose Save draws it again at any size and
    format. The step's own picture, "Signal at the most changed regions",
    draws the list's first six regions each in the tab's view of it.
    Their options open in the step; both go into the report, the slides
    and the scripts. The tab's own picture is not saved.
  - **A gene's name shows only where its line is drawn**: a gene whose
    drawn transcript is out of view, though the gene overlaps it, has no
    name in the row (2026-12-08).
  - **States.** What was drawn stays while new pieces come, stretched when
    zoomed; the running mark shows beside the place after a third of a
    second of waiting (the working spinner turned there until 2026-12-13),
    with how long it has waited from 3 seconds (Q1294); with the server away the footer says "Not
    connected to lab-server. Showing what was read before." and a place
    not read shows "Not read yet"; a track whose file is gone says so in
    its row while the others draw.
  - **The look.** The middle column's surface; names and numbers at the
    label and small sizes; the floating surface for the pointer's label;
    the accent only for what is picked (ink since 2026-12-18, Q1501 A);
    the tab's mark is the bigWig wave
    drawn as a line. Motion only for going to a place: 0.2 s, no bounce,
    none under Reduce Motion.
