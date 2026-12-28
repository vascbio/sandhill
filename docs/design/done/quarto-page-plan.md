# Quarto as one page: plan

*Written 2026-12-04; approved by Juanjose on 2026-12-04 (Q599), with Q600
A and Q601 B. Drawings: [`../ui/quarto-page/quarto-page.html`](../ui/quarto-page/quarto-page.html),
in Light and Dark.*

*Built: all five phases, 2026-12-04 to 2026-12-25. Juanjose removed the
old cell view on 2026-12-27 (Q1663). The page is the only view for
`.qmd` and `.Rmd`. Earlier references to switching views are history.*

## What Juanjose chose (2026-12-04)

- From the nsh 0.8 page: **results under the code**, using nsh's new
  *editor blocks* ([nsh #3715](https://github.com/longbridge/nsh/pull/3715)).
  The editor can leave room between two lines, Sandhill draws anything in
  it, and the room moves with its line as you type.
- Where to start: **C, Quarto as one page**. One editor holds the whole
  `.qmd` as it is on disk, with each chunk's results under it. Today's
  Quarto cells go. He chose this over the recommended "scripts first",
  knowing it replaces the cell look he had settled for Quarto.
- Results under lines in plain R and Python scripts can come later. This
  plan says how it leads there (see "Other files") but does not plan it.

## What he will see

### One page

A `.qmd` or `.Rmd` opens in **one editor**, exactly as the file is on disk:
the YAML header, the Markdown text and the chunks, top to bottom.

- **Line numbers** show, as in scripts and in today's Quarto Source view
  (`look.md` already says scripts and the Source view keep them).
- **Colours** are today's for that view, which already colours the YAML
  header as YAML, the text as Markdown, and each chunk in its own language
  (`{r}` as R, `{python}` as Python) (`app/src/editor/colour.rs`).
- **Long lines wrap** by default, as Markdown does. The Wrap button in the
  editor's bar remembers the choice for Quarto files on this Mac, as for
  every file type.
- **Saving** writes the text as it is. There are no cells to put back
  together, so what you see is exactly the file.

### A chunk

A chunk's lines, from its opening fence (```` ```{r} ````) to its closing
fence, sit on the **chunk colour** (`look` `chunk`: #F5F5F5 in Light,
#262626 in Dark), across the width of the text. So a chunk stands out from
the text around it, as today's code box does. The fences and the chunk
options (`#| label: top-genes`) show as typed, in their quiet Markdown and
comment colours.

### Under each chunk: its run line and its results

Directly under the closing fence comes the chunk's **output box**, drawn as
today's settled one: inset 8 points from each side, a 1-point border on
its sides and bottom, rounded bottom corners, no top border. Its border is
the line colour, the busy colour while the chunk runs and red when it
failed, as today.

- **The run line** comes first in the box: a **Run** button, then the
  settled words `#2  Output [5]  0.4s` in the code font, small and faint.
  `#2` is the chunk's number in the document. While it waits for its turn
  it says `waiting`; while it runs, `running 12s` in the busy colour, and
  its Run button becomes **Stop**, which interrupts the kernel (new:
  today's cells have no Stop); a failed run says `failed after 0.4s` in
  red. When the chunk's code has changed since
  the run that made the results, it adds `edited since run` in the warning
  colour; a click shows the removed and added lines, as today.
  At its right: **Ask AI** (the sparkle) and **⋯**: Run Chunks Above, Run
  This Chunk and Below, Fold Result, Clear Result.
- A chunk that has **never run** shows only its run line: `Run  #3`.
- **The results** follow the run line, as today's notebooks show them.

### How results look, kind by kind

All of these are today's drawings (`render_output`, `output_table` in
`app/src/cells.rs`), moved into the page.

- **Text** (printed output): the code font at the code size, in the text
  colour; messages and warnings (what the kernel writes to stderr) in the
  warning colour. Text can be selected and copied.
- **Errors**: in red, without the kernel's colour codes, with **Install**
  (when it says a package is missing), **Fix** and **Explain** under it,
  as today.
- **Plots**: the picture at its own display size, at most 720 points wide
  and scaled down to fit, on white also in Dark (plots stay white), as
  today's notebook plots.
- **Tables (data frames)**: today's grid, in the code font at the small
  size, its header on the chunk colour, every other row faintly shaded,
  the row names muted, scrolling sideways when wide, the kernel's note
  ("A data.frame: 5 × 6") under it, and **Open top in the Data Explorer**
  when the chunk's last line names the table (`top`, `head(top)`).
- **Web pages and HTML widgets** (DT, plotly, leaflet): a page 420 points
  tall with rounded corners, as today, from phase 4. Until then such a
  result shows one line, "datatables page", with **Open in the Viewer**.

### How tall results get

- Each result is **at most 480 points** tall. Today that cap holds a
  cell's results together; in the page each result is its own block (see
  "Speed"), so each gets it. A taller one scrolls inside its own box; at its edge the wheel moves on to the page
  (today's settled rule, "the wheel over an output scrolls that output
  while it can move, then scrolls the document").
- Web pages are 420 points. Pictures are their own height (scaled with
  their width).
- **Fold Result** (in ⋯) shrinks a chunk's results to its run line. Folding
  the chunk's lines with the fold arrow hides its results too.

### Running

- **⇧↵ (Shift+Return)** in a chunk runs that chunk, as Shift+Return runs a
  notebook cell in today's app (`bind_run_key` in `cells.rs`): the caret
  stays. (`design.md` line 485 says it "runs and moves on"; today's app
  does not, and the page follows the app.)
- **⌘↵ (Command+Return)** in a chunk: **question Q600**. Recommended:
  it runs the statement at the caret (or the selection), as in scripts,
  and its result shows under the chunk in place of the chunk's last
  result, the run line naming the lines it ran (`Lines 4–5`); the caret
  moves to the next statement. This is how RStudio does it. The other
  answer sends it to the Console, as in scripts.
  In the text between chunks both keys type as usual.
- **Run** in a chunk's run line; **Run All** in the editor's bar runs the
  chunks top to bottom; ⋯ has Run Chunks Above and Run This Chunk and
  Below.
- **The kernel picker** stays in the editor's bar. A document has one
  kernel, as today.
- **Insert Chunk** (⌥⌘I, RStudio's key, also under ⋯) puts an empty chunk
  in the document's language at the caret. Typing a fence works too.

### The editor's bar

As today for a notebook: Run All, the kernel picker, Save, the file's
length ("32 ln"), file history, the outline and Wrap, and ⋯. Under ⋯: Clear
All Results, Insert Chunk, Explain this document and Improve this
document. Also **Show as Cells**, to go back to today's view, until
Juanjose has used the page and says it can go (2026-12-24).

## What happens to everything tied to Quarto cells today

What today's app does was read from its code (`app/src/cells.rs`,
`app/src/editor/jump.rs`, `app/src/agents/`), not from older plans.

| Today, in Quarto cells | In the page | |
|---|---|---|
| Code in a box; text in rendered cells (headings, tables, pictures) | Chunks on the chunk colour; text shown as typed, in Markdown colours | Replaced. Reading it rendered stays with Quarto Preview, in the Viewer. Q601 can bring back larger headings and pictures. |
| Notebook / Source switch | The page is the source | Gone. (Today's app no longer shows that switch anyway.) |
| A cell's toolbar on hover: Ask AI, Run | The run line under the chunk: Run, Ask AI, ⋯ | Moved |
| Run line `#3  Output [5]  0.2s` | Same words, after Run, `#` counting chunks | Kept |
| "edited since run" | Same, in the run line | Kept |
| Output box (inset 8, border on sides and bottom) | Same | Kept |
| One box, at most 480 tall, holds all of a cell's results and scrolls | Each result scrolls in its own box, at most 480 tall | Changed (one block per result; see "Speed") |
| Wheel over an output scrolls it, then the document | Same | Kept |
| Chunk options: `#\|` lines are the first lines of the cell's code; options in an R Markdown fence (`{r top-genes, echo=FALSE}`) are hidden with the fence | Both show as typed, fence line included; the label is still read from them | Kept, and fence options now show |
| No Stop on a cell | Run becomes Stop while the chunk runs | New |
| A clicked cell's frames turn stronger | The caret shows where you are | Lost |
| Shift+Return runs the cell; the caret stays | Runs the chunk at the caret; the caret stays | Kept |
| Run All, kernel picker | In the editor's bar | Kept |
| Clear outputs | Clear Result (chunk ⋯), Clear All Results (bar ⋯), cleared in the daemon too | Back: the daemon has it (`ClearCellOutputs`) but today's app shows no button |
| Esc, A/B, D D, Z, M/Y keys; rows that add a cell | Type a fence or use Insert Chunk; delete as text; ⌘Z brings it back | Lost for Quarto (they stay for `.ipynb`) |
| Outline: headings and labelled chunks | Same, from the whole text | Kept |
| Find and replace across cells | Find and replace in one editor: YAML, text and code | Kept, simpler. Results are not searched (they are not today either). |
| Completion, hover, signature hint, F1 help, problems in cells | Same in chunks; none in the YAML or the text | Kept (phase 2) |
| Fix, Explain, Install under an error | Same, in the result | Kept (Install from phase 1; Fix and Explain in phase 3) |
| Open … in the Data Explorer under a table | Same | Kept |
| Missing packages bar at the top | Same | Kept |
| The AI: `#` picks a cell by number | Picks a chunk by number | Kept (phase 3) |
| The AI adds or changes a cell (`add_cell`, `edit_cell`) while the window is open | One edit in the page, undone with one ⌘Z; then it runs | Kept (phase 3) |
| Keep / Undo under a cell the AI changed | The same diff, as a block under the chunk | Kept (phase 3) |
| Where the user is (`set_focus`): the cell | The chunk at the caret, and its line | Kept (phase 3) |
| The brief highlight on a cell the AI added | The chunk's lines light up for 1.6 s | Kept (phase 3) |
| Explain / Improve this notebook | Explain / Improve this document | Kept (phase 3) |
| Suggest the next cell | `.ipynb` only, as today | Unchanged |
| Line numbers hidden in cells | Shown | Changed (as the Source view) |
| Wrap per cell language | One Wrap for the page | Changed |

Copying: blocks are not text. Select All and Copy give exactly the `.qmd`
as on disk, never a result. Find searches the document only.

## Results: where they are kept, and what happens when chunks change

### Where they are kept: nothing changes

A `.qmd` has no place for results, so the daemon already keeps them beside
it (`crates/daemon/src/sidecar.rs`):

```
analysis.qmd
.analysis.qmd.out/
  index.json      chunk id -> its code, kernel, status, times and results
  blobs/<sha256>  plots, other large results, and saved document text
```

- Every run's messages are also in the daemon's journal. When a chunk's run
  finishes, the daemon writes its results into that folder, even with no
  Mac connected, so the folder is always current.
- A chunk's **id** is its label (`#| label: top-genes`, or
  `{r top-genes}` in R Markdown), else `chunk-<n>`, its place among the
  chunks (`crates/daemon/src/qmd.rs`). If two or more chunks would share
  that id, Sandhill gives each a separate internal id so both can run and
  keep their own results. The document text stays as written
  (Juanjose, 2026-12-05).
- **On open**, the app asks the daemon for the document's results
  (`FileOutputs`): each chunk's latest run from the journal, else from the
  folder. So results come back after closing the app, restarting the Mac,
  or on another Mac (the folder travels with the project).
- Results made in **today's cell view show in the page** as they are: same
  folder, same ids. The page needs no conversion.

### Tying results to chunks

- **On open**: Sandhill compares the text saved with the run to the
  current file. It uses each surviving chunk's old id to find its
  result and keeps "edited since run" if its code changed. It leaves
  uncertain results unattached. This replaces the plain "by id" step
  on open (Juanjose, 2026-12-05). The results folder keeps one copy of
  each distinct document snapshot still used by its results.
- Results saved without a copy of the text still match by unique
  label, then by id with matching code, then by identical code for
  unlabelled chunks, then by id. For an older result saved under a shared
  id, the code and language must identify exactly one of its chunks.
  If the owner is ambiguous, Sandhill asks for a rerun of the affected
  chunks that still need results (Juanjose, 2026-12-05).
- **While typing**: the editor carries each block with its line. A moment
  after typing stops, the app reads the chunks again and ties results by
  unique label, then identical code, then order. The editor's carried
  closing fences distinguish copies with the same code. Until then results
  stay where they are, so typing a new fence (which turns the text below
  it into a chunk until it is closed) does not make them jump. A chunk
  typed above another holds that one's lines until its closing fence is
  there; the page remembers what the other was, so its results wait and
  come back to it (fixed on 2026-12-24: the new chunk had kept them).

### When a chunk is edited (stale)

The result stays under its chunk and the run line adds "edited since run"
in the warning colour, as today: trailing spaces and blank lines at the end
don't count, undoing the edit removes it, a click shows the changes.
Nothing runs again by itself.

### When a chunk moves

- A uniquely labelled chunk keeps its id, so its result goes with it
  everywhere.
- An unlabelled chunk's result goes with it in the page. Its id changes
  with its place (`chunk-3` becomes `chunk-4`), so **on save** the app tells
  the daemon which ids moved, and the daemon moves the results in the
  journal and the folder (a new small call). Reopening then finds them
  under the right chunk. A server whose daemon is older than this has no
  such call: reopening there ties them by identical code instead.

### When a chunk is deleted

Its result goes with it, and ⌘Z brings back both. The folder keeps the
result until the document is closed, so ⌘Z still works after a save; on
close, results of chunks no longer in the file are let go from the folder
(the journal keeps the runs as history, as Clear does).

### Clearing

Clear Result and Clear All Results clear in the daemon too, so cleared
results stay cleared after a reopen (as `design.md` already says for notebooks).
Clearing is not undone by ⌘Z, as today.

## Speed with long documents and many results

- **One editor**, like a script, instead of one editor per cell: today's
  view makes an editor for every cell when the document opens.
- **Only what is in view is drawn.** nsh draws a block's content when it
  comes into view and lets it go when it leaves. Placing the blocks costs
  nsh one pass over them, which is fine for a few hundred chunks (checked
  in phase 4). The page decodes a plot when it first comes into view and
  keeps it in a small cache while it is near.
- **Heights are known before drawing**, so the page does not jump as
  results arrive. nsh never measures a block: Sandhill gives every height
  (see "How it is built"). Text and errors: their rows times the code
  line height (20 at the default size), counting where lines wrap, which
  the code font makes exact. Tables: the header and rows at the dense row
  height. Plots: their size, which the daemon will note when it keeps a
  picture, so the height is known before the picture arrives. Pages:
  420. Each is checked once against what was drawn and corrected if it
  differs.
- **One block per result.** In nsh any change to a block, its height
  included, draws its content again. So each result is its own block,
  stacked under the chunk, and the run line is one more. Text streaming
  into one result redraws only that block, never a plot or page beside it.
- **Reading the chunks again** after a pause in typing is one pass over
  the text; it is not done on every key.
- **Checked in phase 4** on a long human report (a single-cell analysis of
  human cells, a few hundred chunks with plots), scrolling fast and typing
  near the end.

## Other files

- **`.Rmd` follows**, in the same phase. It is already the same kind of
  document in the app (`Format::Quarto`), with the same chunk finder (which
  reads `{r name, echo=FALSE}` labels) and the same results folder.
- **`.ipynb` keeps its cells.** Its results live inside the file; its cells
  have ids, metadata and attachments, can be moved and change kind; and
  Jupyter, VS Code and GitHub show it as cells. One page would mean turning
  its JSON into text and back (as Jupytext does), with risk to files other
  tools share. Nothing in this plan changes `.ipynb`.
- **Scripts, later.** Results under lines in `.R` and `.py` files reuse this
  plan's pieces: result blocks and their heights, the run line, results
  following their lines through edits, and one block per result. A
  result would stand under a statement's last line instead of a chunk's
  closing fence. What differs is keeping them: a script has no results
  folder, so how long results stay is that plan's question.

## How it is built

For whoever builds it; Juanjose can skip this section.

- **A new kind of document view**, `app/src/quarto_page/` (view, blocks,
  ties between results and chunks, keys). It is not today's Source view:
  that view counts as a text document, which cannot run
  (`Notebook::is_text_document`, `can_run`), and its switch has no callers
  in today's app. The page keeps `Format::Quarto` and the notebook's
  kernel, session and run code (`Workbench::run_cell`, `execute`), with the
  chunk ids from `qmd::parse_chunks`.
- **nsh's blocks**: the editor's `blocks` (`EditorBlock`: id, line, above
  or below, height in points) and `render_block`, a Rust closure (no `js`
  feature needed; checked in `nsh-core` 0.8.1 `element/renderer.rs`).
  Sandhill's patched `nsh-base` copy (0.8.1) has them. Block
  ids: `<chunk key>/<run>/<n>` and `<chunk key>/run-line`, so a block keeps
  its content while it only moves. All block code sits in one module, so a
  change in nsh's API touches one place.
- **Chunk colour**: one editor decoration per chunk with a `line_class`
  background (the chunk colour), set again when the chunks are read again.
  The AI's brief highlight is the same decoration in the accent at a light
  tint.
- **Results** are drawn by today's `render_output` and `output_table`,
  moved out of `cells.rs` into a module both views share until the cell
  view goes; the run line reuses `edited_label` (`editor/diff.rs`).
- **Heights**: computed per kind as in "Speed"; each block's content
  reports its drawn height once (`on_layout`) and the block is corrected if
  they differ. Web pages keep a fixed height, so a page is never drawn
  again because a height changed.
- **Keys**: ⇧↵ and ⌘↵ bound while the page's editor has the keyboard, as
  scripts bind theirs (`editor/run.rs`); the chunk at the caret comes from
  the chunk list read after typing pauses.
- **Language features** (phase 2): today's `language::cell_source` gives
  a cell's server the document's other cells of its language; the page
  gives it the chunks of the caret's language the same way, and maps
  positions and problems between the page and the chunk.
- **Daemon changes**, small:
  1. A call that moves results to new chunk ids (journal and folder), used
     on save.
  2. Letting go of results of chunks no longer in the file, on close
     (today's clearing, without marking them cleared in the journal).
  3. A picture's size in pixels in the reference the daemon keeps for a
     large output (`{"sandhill_blob": …, "size": …}` gains `"pixels": [w,
     h]`), so its height is known before the bytes arrive. Small pictures
     come inline and their size is read from their first bytes.
  4. If Q600 is A: a ⌘↵ run is kept under its chunk with the lines it ran
     and the chunk's whole code at that moment, so "edited since run"
     compares against the chunk, not the lines.
  `docs/protocol.md` gets the new calls. The app copes with an older
  daemon that lacks them (see Risks).

## Risks

1. **Editor blocks are new.** nsh merged them on 2026-11-30 and released
   them in 0.8 this week; they may change in 0.9. To soften it: the old
   cell view stays behind ⋯ "Show as Cells" (see phase 4); all block code
   is in one module; Sandhill's own tests pin what the page needs; problems
   go to nsh as reports. The plan avoids patching nsh's editor further.
2. **Heights are Sandhill's job.** A wrong height cuts off a result or
   leaves a gap. Heights are computed, then checked once against what was
   drawn.
3. **A changed block is drawn again.** Hence one block per result and
   fixed heights for web pages.
4. **Pages are rebuilt when they scroll back into view.** A DT table's page
   or a plotly zoom starts over, and a heavy page loads again. Today's
   view keeps every page alive (and pays for it in memory). This is a
   known loss; nsh would need a way to keep a block alive to avoid it.
   [Solved in phase 4 (2026-12-24): Sandhill's copy of nsh keeps such a
   block, for the six pages used last. See "Phase 4 as built".]
5. **Scrolling inside a result.** Sandhill's copy of nsh's Mac layer hands
   the wheel from an output's box (and from a web page) to the document at
   the box's edge. It was made for today's notebook scroll; inside the
   editor's scrolling it is unchecked. Checked first in phase 1 (text) and
   phase 4 (pages).
6. **A result growing above what you read** (an earlier chunk run again)
   may move the text you are looking at. Checked in phase 1; if it does,
   the page keeps the line at the top of the view where it is.
7. **Lost for Quarto**: rendered text cells (partly back with Q601), the
   cell keys (Esc, A/B, D D, Z, M/Y), the add rows, the clicked-cell frames.
8. **Screen readers** reach a block's content before the text around it
   (a limit nsh's pull request names). **Very fast scrolls** can show an
   empty text area for a moment (also named there).
9. **Older server daemons** lack the new calls: results of moved
   unlabelled chunks are then tied by identical code on reopen, and plot
   heights correct once when the picture arrives.

## Phases

Each ends with Juanjose trying it on human data before the next starts.

1. **Read and run** (the first to try). `.qmd` and `.Rmd` open as one page:
   line numbers, colours, chunk colour, wrap. Results under each chunk
   from the folder and new runs: text, errors (with Install), plots and
   tables (Open in the Data Explorer); pages as a one-line "Open in the
   Viewer". The run line: Run and Stop, number, count, time, waiting,
   running, failed, edited since run. ⇧↵, Run All, the kernel picker,
   Save, Clear Result and Clear All Results. Results follow their chunks
   while typing. Today's cell view stays under ⋯ "Show as Cells".
   Until phase 3, the AI's cell tools (`add_cell`, `edit_cell`,
   `delete_cell`) work on a page as they already do on today's Source
   view (`agents/edits.rs`): they read the cells from the page's text,
   make the change, save, and the document then shows as cells, with Keep
   and Undo as today. [Replaced on 2026-12-04 (Juanjose, Q622): after the
   AI adds, changes or deletes a chunk on a Quarto page, the file stays
   unsaved, as in today's Source view, so he can look and undo before
   saving; see `docs/decisions/editor-and-kernels.md`, Notebook cells and
   outputs.] The run line's Ask AI, and Fix and Explain, wait for
   phase 3.
2. **Editing.** Completion, hover, the signature hint, F1 help and
   problems inside chunks; ⌘↵ as Q600 says; Insert Chunk (⌥⌘I); the chunk's
   ⋯ (Run Chunks Above, Run This Chunk and Below, Fold Result); the
   outline; ids moved on save; results of deleted chunks let go on close.
   Built on 2026-12-23: see "Phase 2 as built".
3. **The AI in the page.** Fix and Explain under errors, Ask AI in the run
   line; the AI's added and changed chunks as edits in the page (one ⌘Z),
   Keep and Undo under the chunk, `#` picking chunks, where the caret is,
   the brief highlight, Explain and Improve this document.
   Built on 2026-12-24: see "Phase 3 as built".
4. **Pages, long documents, and the end of Quarto cells.** Web pages and
   HTML widgets under their chunks; picture sizes from the daemon; the
   long-report check. Today's Quarto cell view, its Source switch and Show
   as Cells were to be removed here; they stay until Juanjose has used the
   page and says they can go (2026-12-24). See "Phase 4 as built".
5. **Text that reads like a document**, if Q601 asks for it: headings drawn
   larger, pictures under their Markdown line.
   Built on 2026-12-25: see "Phase 5 as built".

## Tests

Nothing was built or run for this plan. When it is built:

- **Daemon tests with a real kernel** (CLAUDE.md: Python from
  `SANDHILL_TEST_PYTHON` or `tests/.venv`, skipped with a message when
  missing, folders from `common::tempdir()`, no bytecode written):
  - A chunk run from a `.qmd` and from an `.Rmd` is saved in the folder and
    comes back through `FileOutputs` after the daemon restarts.
  - Moving ids: two unlabelled chunks run, their ids moved as a save does;
    `FileOutputs` and the folder both have them under the new ids.
  - Letting go on close: a deleted chunk's result leaves the folder; the
    journal keeps the run.
  - Clearing: Clear Result stays cleared after the daemon restarts.
  - Picture sizes: the kernel shows a PNG made in the test, large enough to
    be kept as a blob; its reference and the folder carry its pixel size.
  - If Q600 is A: a ⌘↵ run is kept under its chunk with its lines and the
    chunk's code, and "edited since run" compares against the chunk.
- **Shared cases**: `tests/fixtures/chunks.json` gets the chunk shapes the
  page relies on (an unclosed last chunk, Windows line ends, a fenced
  example inside text, R Markdown labels); `tests/fixtures/outputs.json`
  gets a case for any change to how results are built.
- **App screen tests** (nsh's headless driver, `cargo test` in `app/`):
  results under the right chunk; a result following its chunk through
  typing above it, a labelled chunk moved, a chunk deleted and brought back
  with ⌘Z; each kind's height; text streaming into a result does not draw
  the plot below it again (counting draws, as nsh's own block test does);
  ⇧↵ runs the chunk at the caret; Select All and Copy give the file
  exactly; folding a chunk hides its results.
- **Juanjose's checks** use human data only: a DESeq2 report on the
  human `airway` data (airway smooth muscle cells, GEO GSE52778), and
  for phase 4 a long single-cell report on human cells.

## Phase 2 as built (2026-12-23)

Where this differs from the text above, this is what the app does.

- **⌘↵** runs the statement at the caret and moves to the next one, staying
  in its chunk; after the last one the caret is at its end, where no hint
  of a call written over several lines comes up. A selection runs as it
  is, within one chunk. On the opening
  fence, a comment or an empty line it only moves on. Between the chunks,
  and in a chunk that is neither R nor Python, it is the editor's own key
  (a new line below).
- **A document with chunks of both languages** still has one kernel: Run,
  Run All and ⌘↵ send it every chunk, as before, and one in the other
  language fails there.
- **"Edited since run"** after ⌘↵ compares the whole chunk with what it was
  when the lines ran, as the plan says. The daemon keeps both
  (`ChunkPart`), so it is right after opening again too. The run line's
  `Lines 4–5` follows those lines through typing around them, and goes once
  they are changed themselves.
- **Insert Chunk** never splits a line of text: on an empty line the chunk
  goes there, on a line of text under it, in a chunk or the YAML header
  after that, with an empty line around it. In a block that is never
  closed it says so and changes nothing.
- **Fold Result** is kept while the page is open, also through other tabs,
  and for a chunk that runs again; not once the file is closed.
- **Folds**: the YAML header, headings, fenced blocks, and inside a chunk
  what folds in a script of its language.
- **The outline** has the headings and the labelled chunks, as before. A `#`
  in the YAML header or in a block of code is no heading.
- **Moving results** (`Call::MoveCellOutputs`) happens not only on save but
  before anything that names a chunk's id to the daemon (a run, Clear) and
  when the page is left or closed: else a new chunk run under an old id
  would take the place of another's result. A result in the way that no
  chunk shows is set aside, never written over.
- **Letting go** (`Call::LetGoCellOutputs`): only results set aside for a
  deleted chunk, only when the page closes as it is on disk. Discarding
  changes lets go of nothing. After Sandhill ended without closing a page,
  they go when it is next closed, also when the text on disk still has the
  chunk but with other code than made the result (found by the property
  test, 2026-12-25). One set aside only because it was in
  another's way goes a close later, once an opening has looked for its
  chunk.
- **Renaming** a file or folder in Files takes its results along since
  2026-12-24 (Juanjose): the daemon renames the file, its results folder and
  its runs in the journal together (`crates/daemon/src/sidecar/renames.rs`),
  or none of them. A run going on ends under the new name, and what a window
  still sends under the old one is taken for the new one
  (`Journal::file_now`). Until then results stayed under the old name. A new
  ending (`.qmd` to `.Rmd`) still opens a saved file afresh, now with its
  results. An older daemon leaves them behind, as before. A file that
  another program renamed is known by its number on the disk and the moment
  it was made (`document_files` in the journal), and gets its results when
  it is opened (`sidecar::opened`).
- **A change on disk** by anything else [since 2026-12-24] is taken up
  within a second when nothing is unsaved, else said in a line above the page
  with Reload and Keep Mine, as for scripts (`app/src/on_disk.rs`,
  `Page::take_up`; the rule is in `docs/decisions/files.md`). A chunk that
  goes that way leaves its result under an id of its own (`away-chunk/…`),
  which closing the page keeps. The cell view does not follow its file.
- **An older daemon** has neither call: the page then behaves as in phase 1.
- **Line ends**: the page shows a file with Windows line ends as any other,
  and saves every one of them; a new line gets the end of the line before
  [since 2026-12-24 the one most lines of the file have, and the same in
  scripts and text files].
- **Language servers** see a page's chunks of one language as one document,
  as they see a notebook's cells. A kernel answers only for its own
  language (before, a Python kernel was asked about R code in a mixed
  document). Ark's server can't start while its kernel runs code, and a
  run is what starts most kernels: it is asked again until it can, so
  problems show and names complete after the first run, in every editor.

Checked by `app/tests/quarto_editing.rs`, `quarto_results_kept.rs`,
`crates/daemon/tests/quarto_results.rs`, and property tests beside the code
(`stored_tests.rs`: any order of typing, running, saving, closing and
crashing shows each result under its own chunk), and with a real R kernel
by `quarto_editing_r.rs`. Typing in a page of 300 chunks (4,805 lines) is
measured by `app/tests/quarto_typing.rs`: milliseconds of work per key, the
middle one of 43, and of three runs taken in turn (release builds,
2026-12-24). The project has stand-ins for Python's language servers; in a
chunk it types on an empty line, so after phase 2 the completion list comes
up (24 lists and 33 changes of the text in a run; before, none).

| 8 keys a second | Before phase 2 | After |
|---|---|---|
| Text near the top | 67 | 68 |
| A chunk near the top | 78 | 80 |
| A chunk near the end | 78 | 82 |
| Text near the end | 69 | 70 |

Without a pause between the keys it is 44 to 57 before and 44 to 58 after.
Other work on the Mac disturbed single runs, on both sides (up to 103
before and 88 after). Pictures: `docs/design/ui/quarto-page/phase-2/`.

`shape::headings`, `qmd::fenced_blocks` and `qmd::front_matter_end` are there
for phase 5.

## Phase 3 as built (2026-12-24)

Where this differs from the text above, this is what the app does.

- **An agent names a chunk by its code.** An unlabelled chunk's id is its
  place, another chunk's a moment later. So for `.qmd` and `.Rmd` an agent
  gives, besides the id, the code it read (`old_code`; `after_code` for the
  chunk to add under, where a label is enough), and `line` when several
  chunks hold that code. The window compares with the page's text as it is
  and edits in the same moment. When the chunk isn't that any more (typed
  in, moved, deleted, a twin), nothing is changed, and the answer says what
  is there now. The rule is one function (`cells/chunks.rs`), used by the
  window, by today's cell view and for a file no window has open.
- **Refused too, with the reason**: a file changed on disk since the page
  read it, a page being saved, a document in a tab behind another or open in
  two windows, and a change that would break the document's other chunks.
- **Reading**: `read_cells`, a new tool, gives the chunks with the page's
  unsaved text and each one's line, also for a tab behind; it only reads, so
  it asks for nothing, like `get_focus`, which gives the chunk the caret is
  in and what is selected. Results are found by their run, not by id.
- **A change is one edit of the page**: one ⌘Z. The caret, the scrolling and
  the keyboard stay where they were; with "Follow the AI's edits" on
  in General, the page goes to the chunk and lights it, as in notebooks, and
  the caret stays. The file stays unsaved (Q622).
  `delete_cell` works on a page (before, only in `.ipynb`).
- **Where a new chunk goes**: under the chunk the agent names, else where
  the caret is, never inside a line of text. Several in a row stand in order.
- **"Codex changed this cell · +2 −1", Keep and Undo** stand right under the
  chunk, above its run line, so a tall result can't push them out of view. A
  deleted chunk leaves a line where it was, with Undo and OK; Undo and ⌘Z
  bring its result back too, and the line goes.
- **Undo** takes back only the agent's own lines: what was typed since stays.
  Where the same lines were typed on, it changes nothing and says so. ⌘Z and
  ⇧⌘Z take the card along.
- **Keep and Undo last** until one is pressed: over further typing, a save,
  and closing and opening again (kept with the document's saved state,
  `quarto_page/kept.rs`). After an outside change a card comes back only
  under a chunk with the same code that no other chunk has; else it is let go.
- **Chips** (Ask AI, `#`, Ask AI About Selection) follow their chunk while
  the message is written. When it is sent, the code goes with it. A chunk
  deleted meanwhile goes as the code it had, "(deleted since)".
- **Taking a turn back** in the conversation finds the chunk by all its code
  too, changes the page as one unsaved edit, and leaves a chunk that is not
  as the agent left it. Added and deleted chunks are not taken back that way,
  as in notebooks: their Undo is under the chunk.
- **Approvals** are as before (`docs/decisions/agents.md`).

Checked by `app/tests/quarto_ai.rs` (Claude Code's stand-in, `.qmd`, Python),
`quarto_ai_kept.rs` (after a save and opening again),
`quarto_ai_codex.rs` (Codex's, `.Rmd`, R with Ark),
`crates/daemon/tests/mcp_quarto.rs`, and property tests beside the code (any
document: a chunk is never taken for another, everything else stays byte for
byte; any typing: Undo leaves every line the agent didn't write).

Typing is as quick as before (`quarto_typing.rs`, release builds,
milliseconds of work per key at 8 keys a second, the quickest of five runs
taken in turn, 2026-12-24):

| 8 keys a second | Before phase 3 | After | With an agent's change waiting |
|---|---|---|---|
| Text near the top | 66 | 68 | |
| A chunk near the top | 79 | 79 | 81 |
| A chunk near the end | 80 | 81 | 84 |
| Text near the end | 71 | 70 | |

The quickest, not the middle one as for phase 2: other work on the Mac put
about half the runs of both sides at 85 to 108.
Pictures: `docs/design/ui/quarto-page/phase-3/`.

The editor reports an edit made in code a moment later. What edits the page
that way calls `Page::edited` at once, or the page still works with the
chunks from before (it ran the old code, and cards came loose). Cards and
lines that come or go with such an edit are changed in `splice`'s `then`,
or the page moves under the reader.

The editor draws a block again whenever its height changes, and styles a
line again only when other marks lie on it. So what is typed or opened
inside a block is lost when its height changes, and a line's colour is
changed by adding a mark, not by changing one.

Removed with the cell view (2026-12-27): `edits::same_chunk` and
`notebook/quarto_cells.rs`; `cells/chunks.rs` and `cell_ai` stay (notebooks
use the second). New kinds of results need nothing for the AI: `get_outputs`
reads what the daemon keeps, by its run.

## Phase 4 as built (2026-12-25)

- **What is a page here.** What notebooks show as one: an R widget (seen
  with DT, plotly, reactable and ggiraph), a plotly or Altair figure, HTML
  with scripts or longer than 64 KB. New for both: a table styled with
  pandas, however small (`notebook/shown.rs`), as its colours are in the
  page's own style.
- **One height.** 420 points (`look::PAGE_HEIGHT`), and what is longer
  scrolls inside, as a ggiraph figure as wide as the page does. A block
  whose height changes is drawn anew, and what is open in it is lost, so the
  height never depends on the page. Under it is a line with its name and
  Open in the Viewer, which now also shows the Viewer's column when that is
  hidden.
- **What keeps its state, and how.** The editor lets go of a block that is
  scrolled away or folded. Sandhill's copy of nsh got `EditorBlock::keep`:
  such a block stays made and hidden (`app/vendor/nsh-base/SANDHILL.md`). So
  a page stays as the reader left it (searched, sorted, turned, zoomed)
  while they type, also above it, run other chunks, scroll away, fold the
  result or its heading, save, change the window's width or switch between
  light and dark. Seen in a real window with R on the PBMC 3k cells, and
  checked by `app/tests/quarto_web_results.rs`.
- **When it starts anew**: its own chunk runs again; the chunk is deleted
  and brought back; the document's tab is left or closed; or
  it was let go (next point).
- **How many run** (`quarto_page/live.rs`, with a property test): a page
  starts once its block has been in view for 0.15 seconds, so scrolling past
  starts few or none. It is kept out of view once it has been in view for a
  second after it loaded; one left sooner starts again on the way back. At
  most six run, or as many as are in view. The one unseen longest goes
  first, and one the reader pressed in only when no other is left. A page
  only turned with the wheel counts as not pressed in. One not running says
  "Loading the page…" for a moment when it comes into view.
  [2026-12-25, found by `quarto_web_results.rs` failing now and then on a
  busy Mac: the second was counted from when the page started, also while it
  was still loading. So a slow page left before it had come was kept, loaded
  where nobody saw it, and took one of the six places. Now the second starts
  when it has loaded, as written here, and one left before that starts again
  on the way back.]
- **Why a second**: in one trial (a debug build, the Mac busy) three pages
  that were left within 0.4 seconds of loading stayed blank, also after
  coming back. It did not happen again in about 200 tries, also with the
  same build, so the cause is not known. The rule covers all three.
- **What a page may do** is what one under a notebook's cell may: both are
  made by `cells::web_page`. It runs its own code and loads what it names
  from the internet (a plotly figure from Python loads plotly itself from
  there). A link opens in the page's own box. It can't read the Mac's files,
  open a window, download, or use the camera or microphone. A link to a
  place further down in the same page does nothing. [2026-12-25: it goes
  there now, and after a link to another page, Back to Result shows the
  result again.] In Restricted Mode no
  page starts; its name and Open in the Viewer stand there, as before
  (`app/tests/quarto_web_restricted.rs`).
- **Pictures' sizes.** The daemon reads a picture's width and height from
  its first bytes (`crates/daemon/src/pixels.rs`) and gives them with the
  reference (`"pixels"`, `docs/protocol.md`), so a block has the right
  height before the picture is fetched, and the page doesn't move. Results
  kept before this have none and are estimated as before.
- **A fault from the phases before, fixed**: a chunk typed by hand above
  another one held its lines until the closing fence was there, and then
  kept its results. See "While typing"; a property test holds the rule.
- **The long report**: 320 R chunks on the PBMC 3k cells, with 25 plotly
  pages and a DT table. All ran in 1 minute 15; the results folder holds
  108 MB. A plotly page takes about 75 MB, the table 25; with six running,
  WebKit's processes together 440 to 560 MB. Nothing beyond six ran.

Typing and scrolling are as quick as before in the long report
(`quarto_typing.rs`, `typing_in_a_long_report`; release builds,
milliseconds of work, the middle of 43 keys at 8 a second or of 150 turns of
the wheel; one run of each side, one after the other, 2026-12-25):

| The long report | Before phase 4 | After | With an agent's change waiting |
|---|---|---|---|
| Scrolling, each turn | 9.9 | 10.9 | |
| Text near the top | 68 | 66 | |
| A chunk near the top | 78 | 76 | 81 (before: 84) |
| A chunk near the end | 81 | 80 | 83 (before: 85) |
| Text near the end | 70 | 68 | |
| Opening it | 253 | 277 | |

Opening it was about 23 ms slower in both of the two rounds taken.

That test draws no real web pages. So the same report was also opened in a
real window (release builds, taken in turn, the Mac busy with other work),
with six plotly pages alive after the change and none before: 40 letters at
8 a second took the app 47, 48 and 52 ms of work each (before: 62, 64 and
65), a turn of 300 points past the pages 37 and 37 (before: 35 and 36), and
in neither was the window held for over 50 ms more than once. The pages'
own work is in WebKit's processes and is not counted.

The document of 300 chunks with text results, a little earlier in the
phase, before and after: scrolling 10.7 and 11.0; typing 53 and 55, 58 and
59, 71 and 70, 68 and 67; opening 245 and 232.

- **Removed on 2026-12-27** (Juanjose, Q1663). Show as Cells, Show as
  Page, the code for switching editors, `edits::same_chunk` and
  `notebook/quarto_cells.rs` are gone. The separate Source switch was
  already absent. The editor opens the whole text directly. Saved tabs
  record paths and the selected file, with no view choice. Older results
  still use the same chunk ids. Agent mentions and recorded edits can
  still read chunks individually. Notebooks keep `cell_ai`, and the
  shared `cells/chunks.rs` stays.
- **For phase 5**: `shape::headings`, `qmd::fenced_blocks` and
  `qmd::front_matter_end` find what is a heading and what is not. A picture
  under its Markdown line is a block like a result: give it its height
  before it is read (`pixels.rs` reads it for PNG, JPEG and GIF), or the
  page moves. A larger heading changes the lines' heights, which the folds
  and the blocks' places count with.

Not tried: what is shown when macOS ends a page's process ("The page
stopped.", with Show Again). Leaflet is not installed here, and the tests'
Python has no pandas, plotly or Altair: their results were made by hand in
the form those packages send.
Pictures: `docs/design/ui/quarto-page/phase-4/`.

## Phase 5 as built (2026-12-25)

- **Headings.** The text still shows as typed, in the code font, `#`
  included. A heading is bold and as large as in a rendered document: 22,
  17, 15 and 15 points at General's defaults, for `#`, `##`, `###` and
  below (`look::page_heading`). They follow General's text size, and are
  always a point larger at least than the code size, the size of the text
  around them. A `#` in a chunk, in the YAML header or in a fenced example
  is no heading (`shape::prose`).
- **A line of another height.** The sizes are read from the text as it is at
  that moment, not from the colours, which come a little later in a long
  document: a line would otherwise be as tall as the heading that stood
  there before. The caret is as tall as its line's text (a change in
  Sandhill's copy of nsh, `app/vendor/nsh-base/SANDHILL.md`). Caret,
  selection, folding, search and ⌘Z on such lines are checked by
  `app/tests/quarto_headings.rs`.
- **Pictures.** `![Volcano](figures/volcano.png)` shows the figure under its
  line, level with the text (`quarto_page/pictures/`). It is as large as it
  is in pixels, at most 720 points wide (as a plot), 1,440 high, and as wide
  as the page. White is under it in Dark too, as a figure's empty parts are
  paper; a thin line shows where a white one ends in Light. Two pictures in
  one line stand one below the other. A picture in the YAML header, in a
  chunk, between backticks or in an HTML comment is none, and neither is
  what Pandoc doesn't take for one (`pictures/find.rs`, with property
  tests).
- **The page doesn't jump.** The daemon says a file's width and height with
  its size and time of change (`stat_files` with `pixels`,
  `docs/protocol.md`), so the room is there before the file comes. A kind
  whose size it can't say, and a picture from the web, say "Loading the
  picture…" on one line until they are there. When a picture above what is
  being read gets another height, the page scrolls along, and the lines
  stay where they are.
- **A figure written again.** The files of the pictures seen are looked at
  once a second, as the document itself is. A changed one is drawn anew; the
  one before stays until the new one is there. So a chunk that writes
  `figures/volcano.png` shows it in the text below within a second or two.
- **What can't be shown says so** on one line under its line, with the
  address:

  | What is the matter | What it says |
  |---|---|
  | No such file | No such file in this project: … |
  | Outside the folder | Outside this project, so not shown: … |
  | Over 50 MB, or 100 million pixels | Too large to show here (46,000 × 32,914 pixels): … |
  | A PDF, a folder, another kind | Not a kind of picture shown here: … |
  | Empty or broken off | Could not be read: … |
  | A web address without `https` | Only https:// pictures are loaded from the web: … |
  | A site that doesn't answer | Could not be loaded: … |
  | From the web, in Restricted Mode | Restricted Mode: trust this folder to load pictures from the web. |

  In Restricted Mode nothing is asked of the web, and the project's own
  pictures still show, as in Files. A web address that failed is asked again
  when the document is opened again.
- **Not followed**: what Quarto reads after a picture, such as
  `{width=50%}`. It counts when Quarto exports the document. [2026-12-25: a
  width is followed now, the rest still is not.]
- **Not the same everywhere, left as it is**: rendered Markdown (`.md`, text
  cells of notebooks) loads pictures from the web in Restricted Mode too.
  [2026-12-25: not any more (`docs/decisions/files.md`).]

Typing in the text and scrolling are as quick as before. In a chunk the
test shows about 4 ms more for each key, which the real report below does
not (`quarto_typing.rs`, `typing_in_a_long_report`: 300 chunks, 123 KB, now
also with 60 pictures written in the text; release builds, milliseconds of
work, the middle of 43 keys at 8 a second or of 150 turns of the wheel; the
mean of two rounds taken in turn, 2026-12-25):

| The long report | Before phase 5 | After |
|---|---|---|
| Scrolling, each turn | 9.9 | 9.9 |
| Text near the top | 89 | 88 |
| A chunk near the top | 103 | 106 |
| A chunk near the end | 102 | 107 |
| Text near the end | 88 | 88 |
| A chunk with an agent's change waiting | 103 | 107 |
| Opening it | 266 | 252 |

Both sides are higher than in phase 4's table, most likely as other tests
ran on the Mac at the time, so only the difference counts. Where the extra
in a chunk goes was not found: a profile showed no step that stands out.

The real report of 320 chunks, with its plotly pages and 20 figures written
in its text, in a real window (release builds, taken in turn, twice each;
the app's processor time): a letter in the text 71 and 73 ms before, 73 and
70 after; a letter in a chunk 81 and 82 before, 84 and 73 after; a turn of
300 points 49 and 50 before, 51 and 44 after.

Seen in a real window (on the main display) on that report and on a short
one: light and dark, a page 640 points wide, a chunk writing the figure its
text shows, a figure above written again at another height (the lines below
stayed the same to the pixel), and one picture from the web. The Mac's
screen was locked, so the pictures are the app's own drawing of its window
and not photographs of the screen. The tests load nothing from the web.

Pictures: `docs/design/ui/quarto-page/phase-5/`.

## Questions for Juanjose

- **Q599. Approve this plan?** Approve, or change it (with a note).
- **Q600. ⌘↵ on a line inside a chunk: where does its result go?**
  A (recommended): under the chunk, in place of the chunk's last result,
  as in RStudio. B: in the Console, as in scripts; the chunk keeps the
  result of its last whole run.
- **Q601. The text between chunks: how should it look?**
  A: as typed, in the code font and Markdown colours, as the editor shows
  a Markdown file; no extra work. B (recommended): also headings drawn larger and
  pictures (`![](figures/volcano.png)`) shown under their line; phase 5,
  small. C: B, and the text in the interface font, like a document; more
  work, and Markdown tables and lists no longer line up.

His answers (2026-12-04): Q599 approve; Q600 A, under the chunk; Q601 B,
larger headings and pictures shown under their Markdown line.

## Decision to record once approved

Written into `docs/decisions/` on 2026-12-04, once Juanjose approved. The
line numbers below are those of when the plan was written; other work had
moved the ones in `editor-and-kernels.md` since.

**`docs/decisions/editor-and-kernels.md`**, under "Notebook cells and
outputs", and **`docs/decisions/files.md`**, after "Notebook formats":

> Quarto documents open as one page with results under each chunk; the
> plan is `docs/design/done/quarto-page-plan.md`, waiting for approval
> (Juanjose, 2026-12-04).

(Once approved, "waiting for approval" becomes "approved on <date>", with
his answers to Q600 and Q601.)

**Lines to mark as replaced for Quarto, not deleted:**

- `docs/decisions/editor-and-kernels.md` line 46, "Clicking notebook code or
  output strengthens both frame borders…": replaced for Quarto (no cells to
  select in the page); kept for `.ipynb`.
- `docs/decisions/editor-and-kernels.md` line 66, "The line between a code
  cell and its outputs reads `#3  Output [5] 0.2s`": kept, and for Quarto it
  stands under the chunk after Run, `#` counting chunks.
- `docs/decisions/editor-and-kernels.md` lines 37–38, the Wrap toggle "Markdown
  and plain text wrap by default, code does not": add that Quarto pages
  wrap by default.
- `docs/decisions/files.md` lines 60–61, "Rendered Markdown (files,
  notebook and Quarto text cells)": "Quarto text cells" replaced; the page
  shows the text as typed.
- `docs/decisions/look.md` line 53, "scripts and Quarto Source view keep
  them": "Quarto Source view" replaced by the Quarto page, which keeps
  them.
- `docs/decisions/look.md` line 392, "Notebook text cells take the same
  width but keep to the left": replaced for Quarto (no text cells).
- `docs/design.md` lines 469–494 (Positron-style cells): for Quarto,
  "Pointing at a cell shows its tools" (line 471), "Rows between cells add
  a code or Markdown cell" (line 478), "Esc leaves a cell's editor…" (line
  482) and "Adding and deleting work in `.qmd`/`.Rmd` too… D D deletes a
  cell and Z restores its exact source bytes" (lines 488–490) are replaced
  by the page; "The editor's action row switches each Quarto document
  between Notebook and whole-file Source views" (line 492) is replaced (the
  page is the source).
- `docs/design.md` line 479, "Long outputs scroll in a box 480 px tall":
  for Quarto, each result scrolls in its own box up to 480 (one box per
  result in the page). The wheel rule that replaced the rest of that
  sentence (`editor-and-kernels.md` line 68) is kept.
- `docs/design.md` line 485, "Shift+Enter runs and moves on": for Quarto,
  ⇧↵ runs the chunk and the caret stays, as today's app already does for
  cells.

Kept as they are, now also for the page: "edited since run"
(`editor-and-kernels.md` line 72), the wheel over an output (line 68), the
one caret (line 61), and the results folder (`design.md` §4).

## Not checked for this plan

Read in the code, not seen on screen, because nothing was built or run:

- Whether the wheel passes from a result's scroll box, or from a web page,
  inside a block out to the editor's scrolling.
- How web pages clip at the edges of the editor's scrolling.
- Whether the text you read stays put when a block above it grows.
- What a screen reader reads in the page.
- The drawings against a screenshot of the running app: they follow the
  sizes and colours in the code (`look.rs`, `colour.rs`, `cells.rs`,
  `editor/jump.rs`), but the app was not run to compare.
- Whether a `{python}` chunk in an R document runs as it does today: the
  page keeps today's run code, which was not traced for mixed documents.
