# Copy a block of cells from the data explorer

Juanjose, 2026-12-04. Status: **approved by Juanjose on 2026-12-04**
(Q605: approve; Q606: A; Q607: a), recorded in
`docs/decisions/editor-and-kernels.md`. Juanjose picked it on 2026-12-04 from the features nsh 0.8 makes possible (item 2,
"Copy a block of cells from the data explorer").

## In short

Drag over cells in the data explorer, or press one cell and Shift-press
another. Then press ⌘C and paste into Excel, Prism, Numbers or Google
Sheets: the cells land as cells, in the order shown. Juanjose's example:
the gene, log2FoldChange and padj of the top genes in a DESeq2 result, and
the same for a block of `adata.obs`.

This brings back what the GPUI app had (`docs/design.md`, *Read-only table
selection*, 2026-11-11). That app had:
- drag and Shift-press selection, and ⌘A;
- copies as quoted tab-separated text without a header row;
- rows that weren't loaded, read before copying;
- a limit of 1,000,000 cells.

The move to nsh on 2026-11-26 lost all of it. nsh 0.8.1 can now select and
draw a rectangle of cells (#3304). Its own Copy takes only one cell of the
rectangle, so Sandhill writes the copy itself.

New beside what the GPUI app did:
- Row names can be copied: genes in a DESeq2 result, barcodes in
  `adata.obs`.
- Copy with Names.
- The Shift-arrow keys.
- Text copied in full, past the 500 characters a cell shows.
- One call to the session for a big block, in place of one call per page.

## What Sandhill has today

- **Selection.** `DataTableSelection` holds one cell or one whole column:
  - It is set by a press on a cell, a press on a title or ⋮ ▸ Select.
  - The column list shows a picked column raised.
- **`DataTableRange`.** This is only the rows and columns in view, which
  decide which page to read (`on_visible_rows_change`,
  `on_visible_columns_change`). Neither this nor the selection is a block.
- **What nsh 0.8 adds.**
  - `DataTableCellRange`, a rectangle that remembers the cell it began at,
    and `DataTableSelection::range`.
  - `cellRangeSelectable`: a drag or a Shift-press selects a rectangle.
  - Two parts that draw the rectangle, `selectionFill` and
    `selectionOutline`.
- **None of these is on.** Sandhill leaves `cell_range_selectable` off, and
  nsh draws a rectangle only when those two parts have a style.
- **Copying today.**
  - A right-click on a cell offers Copy: that cell, and only if its page is
    loaded.
  - ⋮ ▸ Copy Column copies the column's name and only the rows loaded now
    (a page of 160 to 2,000). It doesn't say the rest is missing.
  - Export ▸ Save as CSV… writes the whole table, filtered and sorted.
- **nsh's own ⌘C** acts while the table has the keyboard:
  - For a cell, it copies that cell.
  - For a rectangle, it copies only the cell where it began.
  - For a column, it copies up to 100,000 rows, with only the loaded ones
    filled in.
  - For a row, it copies the loaded columns and leaves the others empty.
- **The Edit menu's Copy** copies selected text and never reaches the table.
- **Row names.**
  - The `#` column shows each row's name: genes in `results(dds)`, barcodes
    in `adata.obs`.
  - When the table has no row names, it shows each row's number in the
    table instead.
  - The column can't be selected (`selectable: false`).
- **Reading rows.**
  - The explorer reads a page of at least 160 rows (at most 2,000) around
    the rows in view, for the columns in view, with `table_rows`.
  - It keeps one page at a time.
  - Each read filters and sorts the whole table again in the session.
  - Text cells are cut at 500 characters for showing.

## 1. Picking cells

- **A cell:** press it, as today.
- **A block:**
  - Drag from one corner to the other. Dragging past an edge scrolls the
    table (nsh does this).
  - Or press one corner and Shift-press the other.
- **The keyboard:**
  - Shift with an arrow key grows or shrinks the block one cell at a time,
    from the cell where it began.
  - Shift-Page Up and Shift-Page Down move it a page at a time.
  - ⌘⇧ with an arrow goes to the table's edge, as in a spreadsheet.
  - The far corner stays in view.
- **Whole columns:**
  - Press a title, as today, or use ⋮ ▸ Select.
  - Shift-press another title to select every column between, with all
    their rows.
- **Whole rows:**
  - With Q607's answer a: right-click ▸ Select Whole Rows turns the block
    into its rows, with every column shown. nsh's own rule also stays:
    pressing the selected cell again selects its row.
  - With answer b or c: a press on a row name selects its row, and a
    Shift-press selects the rows between, as the GPUI app's row numbers did.
- **Everything:** ⌘A selects every cell shown: all rows that pass the
  filters and search, in every shown column.
- **Clearing:**
  - Escape clears the selection, and a second Escape lets go of the
    keyboard (nsh does this). A press below the last row leaves it as it is.
  - A sort, a filter or the search clears it too, as today.
  - New: pinning, unpinning, hiding or showing a column, and Reset View,
    clear it as well, because they move the columns.
  - Reading the table again after a run keeps the selection on the same
    rows and columns as shown.
- **⌘-click is not offered.**
  - nsh keeps one rectangle, so separate blocks would need Sandhill to draw
    and track a selection of its own.
  - To bring columns together, pin the ones you want: ⋮ ▸ Pin moves a
    column to the left, after the row names. Or hide the ones between in
    the column list.
  - Juanjose's example needs this step. In `results(dds)`, baseMean sits
    between the gene names and log2FoldChange, and padj comes last.
    Pinning log2FoldChange and padj puts the three side by side.
- **How this fits today's copies.** One copy does everything:
  - ⌘C.
  - The right-click menu: Copy, Copy with Names, Select Whole Rows and
    Select Whole Columns. A right-click outside the block selects that cell
    first.
  - ⋮ ▸ Copy Column. It now copies the whole column (its name, then every
    row shown), not just the rows loaded.
  - Save as CSV… stays the way to save whole tables.

## 2. What ⌘C puts on the clipboard

- **The format.** Plain text with a tab between cells and one line per row.
  Excel, Numbers, Prism and Google Sheets paste this as cells.
- **Values only.** This is Juanjose's choice of 2026-11-11 ("values without
  a header row").
- **Copy with Names** (right-click; Q606):
  - It adds the column titles as the first line.
  - It adds the row names as the first column, when the table has row
    names.
  - The top-left corner stays empty, as in R's `write.csv`.
- **Row names** come along when the block covers the `#` column (Q607, a).
- **Numbers are copied as shown,** so the copy matches the screen.
  - R's numbers come with 15 significant digits, so 0.1 + 0.2 shows and
    copies as 0.3. Python's come in their shortest exact form,
    0.30000000000000004.
  - The copy doesn't ask R for more digits than the screen shows: 15 is far
    more than any p-value or fold change needs.
  - A padj of 3.1e-131 stays 3.1e-131. Excel, Prism and Sheets all read
    that form.
- **Missing values become empty cells.** This covers R's `NA` and `NaN`, and
  Python's `None`, `NaN`, `pd.NA` and `NaT`.
  - Excel, Prism and Sheets read an empty cell as missing.
  - The screen shows `NA`. Pasted as text, `NA` would land as a word, which
    Prism refuses in a number column.
- **Other kinds of value, each as shown:**
  - Factors and categories: their labels.
  - Yes-or-no values: `TRUE` and `FALSE` from R, `True` and `False` from
    Python. Excel reads both.
  - Dates and times: as shown, such as `2026-03-01`.
  - Infinity: `Inf` or `inf`, which spreadsheets keep as text.
- **Text with a tab, a line break or a double quote** is put in double
  quotes, and a quote inside it is doubled. Excel, Numbers and Sheets read
  that back. A single cell is copied as its bare text.
- **Text is copied in full.** A cell longer than the 500 characters the
  explorer shows, such as clusterProfiler's `geneID` lists, is copied whole.
- **The copy follows the screen:**
  - Hidden columns are left out.
  - Pinned columns come first.
  - Rows come in the order shown.
- **One limit plain text can't fix.** Excel turns some older gene symbols
  into dates (SEPT2, MARCH1) and drops the zeros at the start of IDs. Later,
  an HTML copy that marks text columns as text could prevent this. It is not
  in this plan.

## 3. Rows not loaded yet

- **Loaded blocks copy at once.** This happens when both are true:
  - every row and column of the block is in the page the explorer holds;
  - no text cell in it reached the 500-character cut.

  The copy is then made from that page, without asking R or Python. So
  small copies work even while the session runs code.
- **Otherwise one call reads the block.** A new daemon call, `table_copy`,
  runs one quiet snippet in the session:
  - with the view's filters, search and sort;
  - for exactly the block's rows: its first row, and as many as it has;
  - for the selected columns, in the order shown;
  - with or without the row names and titles;
  - with text in full.

  The daemon turns the cells into clipboard text with the same function the
  app uses for loaded blocks, so both give the same text.
- **While it reads:**
  - The footer's left says "Copying 138,894 cells…" with a Cancel button
    (Sandhill's Button), and the status dot turns amber.
  - When done it says "Copied 138,894 cells" for five seconds.
  - Cancel throws the answer away. The snippet itself runs to its end in the
    session.
  - Pressing ⌘C again replaces the first copy.
- **The limit is 1,000,000 cells**, counting rows times columns, with the
  row names as a column.
  - This was the GPUI app's limit, and it is about a whole Excel sheet of
    rows.
  - A bigger block copies nothing, and the clipboard keeps what it had.
  - The line under the strip says: "Too many cells to copy: 1,289,730. Copy
    takes 1,000,000 at most. Select fewer, or save the whole table." It
    has a Save as CSV… button.
  - Save as CSV… writes every row that passes the filters and search,
    sorted, with every column (hidden ones too) and the row names.
  - The daemon also refuses past the limit, and past 64 MB of text.
- **When the session can't answer:**
  - While it runs code: "R is running code, so rows not read yet can't be
    copied now. Copy again when it finishes." Python sessions say the same
    with "Python".
  - When it has ended: "The session has ended, so rows not read yet can't
    be copied."
- **When the table changes during the copy** (a run reads it again, or the
  sort or filters change): the answer is thrown away, and the line under
  the strip says "The table changed while copying. Copy again."
- **Where these messages go.** Too many cells, a busy or ended session and
  a changed table each mean nothing was copied, and the clipboard keeps
  what it had.
  - The reason takes one line under the strip, in the error colour. That
    is where the explorer already says it couldn't read the table.
  - It stays until the selection changes or the next copy.

## 4. Sorted, filtered and searched tables

- The block is counted in the rows as shown.
- The copy sends the view's sort, filters and search, with the block's
  first row and its length, so the session picks the same rows in the same
  order.
- Columns go by their place on screen: pinned ones first, hidden ones
  skipped. Each is sent as its position in the table.

## 5. Objects

| Object | Row names copied | Notes |
|---|---|---|
| R `data.frame` | its row names, when it has them | Without them, `#` shows each row's number in the table. |
| tibble, `data.table` | none | List columns copy as shown (`1, 2, 3`). |
| Bioconductor `DataFrame` (`results(dds)`, `colData`, `rowData`) | genes, samples | Read as a data frame, as today. |
| matrix (counts) | its row names | Unnamed columns are `[,1]`, `[,2]`, as shown. |
| Seurat `meta.data` | barcodes | |
| pandas `DataFrame` | its index, unless it is 0, 1, 2… | The same rule as Save as CSV…. |
| AnnData `obs`, `var` | barcodes, gene names | Categories copy as their labels. |
| NumPy 2-D array | none | Its columns are `0`, `1`, … |
| A table inside an object (`adata.obsm["X_pca"]`) | as for its kind | |

The explorer doesn't open sparse matrices, Polars tables or Arrow tables
(they are on its "Not yet" list), so this plan doesn't cover them. Notebook
output tables aren't the explorer's table, so they aren't part of it either.

## 6. The look

The summary page draws all of this in Light and Dark.

- **The block:**
  - It takes today's selection tint in the accent (Juanjose, 2026-11-14):
    navy `#142844` at 15% in Light, `#8DACD5` at 25% in Dark.
  - A 1-point outline in the accent goes around it.
  - The cell where it began stays untinted, as nsh draws it, so you can see
    where the keys act.
  - A whole column keeps the lighter tint (2026-11-14).
  - The accent stays for selection and focus, as `look.md` says.
- **The footer:**
  - At the left: the block's size ("6 rows × 3 columns"), replaced by the
    copy's progress or result while there is one.
  - At the right: today's counts ("19,842 of 19,842 rows · 6 columns"),
    now with thousands separators.
  - Small, muted text, with fixed-width digits.
- **When nothing could be copied,** the reason goes on one line under the
  strip, in the error colour, where the explorer already says it couldn't
  read the table. Too many cells adds a Save as CSV… button (Sandhill's
  Button).
- **Named values.** The tints written as hex in `ui.rs` today move into
  `look::data` (`app/src/look/data.rs`, beside the type colours), together
  with the outline, as CLAUDE.md's UI rules ask.
- **Menus** are the Mac's own, as today.

## 7. How it is built

**Turning the rectangle on:**
- Set `cell_range_selectable(true)`.
- Give styles to `selection_fill` and `selection_outline`.
- Make the `#` column selectable (Q607, a).

**One copy for every way in** (`app/src/panes/side/data/copy.rs`). It does
these in order:
1. Turns the selection into a block: view rows, and display columns turned
   into table positions with `shown_columns` (display 0 is the row names).
2. Checks the limit.
3. Uses the loaded page, or asks for `table_copy`.
4. Checks that the table hasn't changed since (its request generation).
5. Writes the clipboard and the footer.

⌘C, the right-click items and ⋮ ▸ Copy Column all call it. So does the Edit
menu's Copy, if it can reach it.

**Keys:**
- **The problem with ⌘C.** nsh's table binds its own ⌘C every time it takes
  the keyboard, and in nsh the newest binding wins. So Sandhill's ⌘C must:
  - be bound to come first (`KeyOptions { over_focused: Always }`);
  - exist only while the table has the keyboard, which nsh doesn't tell an
    app.
- **The fix: one small change to Sandhill's patched copy of nsh-base's
  table** (step 1): an event when the table gains or loses the keyboard
  (`onFocusChange`).
- **If that isn't enough.** If a headless test shows Sandhill's binding
  still loses, the change becomes a copy hook instead (`onCopy`: the table
  hands its copy to the app).
- Either change is listed in `app/vendor/nsh-base/SANDHILL.md`, offered to
  nsh, and dropped once nsh has it.
- **⌘A and the Shift-arrows.** nsh binds neither, so Sandhill binds them
  while the table has the keyboard and sets the selection itself.
  `api.select` doesn't report a change, so the `selected` signal is set
  directly.
- **Shift-press on a title.** nsh selects just that column and reports the
  press. Sandhill then makes the rectangle from the column picked before.

**Daemon:**
- **The new call.** `table_copy`, in `crates/daemon/src/server/table_calls.rs`,
  with a copy mode for R and Python in `tables.rs` (no 500-character cut).
  It is documented in `docs/protocol.md`.
  - It takes `session`, `path`, `sort?`, `filters?`, `search?`, `offset`,
    `limit`, `columns`, `titles` and `labels`.
  - `labels` is `none`; `shown` (the `#` column as shown); or `named` (row
    names only when the table has them).
  - It returns `{text, rows, columns}`.
- **`table_rows` gains `named_rows`,** which says whether its labels are
  names or row numbers. Copy with Names needs this for loaded blocks.
- **One text function.** `tables::copy_text` lives in the daemon crate, and
  the app uses it from there, as it does `outputs.rs`.
- **An older daemon** that doesn't know `table_copy` gets this message:
  "Update Sandhill on that computer to copy rows not loaded yet."

**Files:**
- `app/src/panes/side/data/mod.rs`, `ui.rs`, and `copy.rs` (new)
- `app/src/look/data.rs`
- `app/src/panes/side/checks.rs`
- `app/vendor/nsh-base/src/data_table/mod.rs` and `controller.rs`, and its
  `SANDHILL.md`
- `crates/proto/src/lib.rs`, `tables.rs` and `client.rs`
- `crates/daemon/src/tables.rs`, `server.rs` and `server/table_calls.rs`
- `docs/protocol.md`
- `crates/daemon/tests/tables.rs`
- `app/tests/data_copy.rs` (new)

## 8. Tests

- **Daemon tests with real kernels**, in `crates/daemon/tests/tables.rs`,
  beside today's.
  - **Setup:**
    - R uses ark, else IRkernel. Python uses python3 with pandas.
    - Each test skips, with a message, when its kernel or pandas is missing.
    - Folders come from `common::tempdir()`.
    - They use base R and pandas only. S4Vectors and AnnData cases run only
      when those are installed, and skip with a message otherwise. Nothing
      is installed.
  - **What they copy:** a block from a table that has:
    - a text cell over 500 characters;
    - tabs, line breaks and quotes in text;
    - `NA`, `NaN`, `None` and `pd.NA`;
    - a factor and a category;
    - `TRUE` and `FALSE`;
    - numbers such as `3.1e-131` and `Inf`; `1e+05`, which shows and copies
      as `100000`; and `0.1 + 0.2`, which copies as `0.3` from R and as
      `0.30000000000000004` from Python;
    - dates;
    - human gene symbols as row names, and a table without row names.
  - **The ways they copy it:**
    - after a sort, a filter and a search;
    - with columns that aren't side by side, in the order asked;
    - with titles and row names on, and off.
  - **What they refuse:**
    - past 1,000,000 cells, before running anything;
    - while the session runs code.
- **Unit tests:**
  - `copy_text`: quoting, empty cells for missing values, the names line and
    column, and one cell copied bare.
  - The block from a selection, with pinned and hidden columns and the row
    names column.
  - The limit.
  - When a loaded page is enough.
- **App headless tests** (`app/tests/data_copy.rs`, with nsh's headless
  driver):
  - A drag and a Shift-press each make a rectangle.
  - The Shift-arrows grow it.
  - ⌘A selects everything.
  - ⌘C copies a loaded block. With text selected in the editor, it copies
    the editor's text, not the table.
  - A pin clears the selection.
  - The footer says the right words.
- **Checks for the real app** (`SANDHILL_CHECKS`): `data-select` selects a
  block and `data-copy` returns what was copied. They are for a hand check
  with human data only:
  - a DESeq2 result from a human dataset;
  - `adata.obs` of a human PBMC set;
  - pasted into Excel and Prism by Juanjose.

## 9. Steps

1. **Select and copy what's loaded** (the app):
   - the rectangle and its look;
   - the keys, with the small nsh change;
   - titles and row names;
   - the right-click menu;
   - the footer;
   - clearing on pins and hiding;
   - copies from the loaded page, with or without names;
   - headless tests.

   A block that needs rows not loaded yet says "Copying rows the explorer
   hasn't read yet comes in step 2."
2. **Rows not loaded yet** (the daemon and the app):
   - `table_copy` and `named_rows`;
   - text in full;
   - the limit and its message;
   - progress and Cancel;
   - the busy and changed messages;
   - ⋮ ▸ Copy Column for the whole column;
   - the Edit menu's Copy and Select All, if they can reach the table;
   - daemon tests with real kernels.

Each step ends with `cargo fmt`, `cargo clippy` and `cargo test` (for the
workspace and for `app/`) and a commit. Nothing is pushed until Juanjose
says so, and the Mac app isn't built unless Juanjose asks.

## Settled decisions this touches

- `docs/design.md`, *Read-only table selection* (2026-11-11), and
  Juanjose's choice of copy only, values without a header row: brought
  back, with Copy with Names added (Q606).
- `docs/decisions/editor-and-kernels.md`, Data explorer (2026-11-14 on):
  this adds to it and replaces nothing. The `#` column's cells become
  selectable (Q607). The tints of 2026-11-14 stay; the outline is new.
- `docs/decisions/look.md`: the accent stays for focus and selection.

## Questions for Juanjose

- **Q605:** approve the plan, or change it (say what in a note).
- **Q606, ⌘C and column titles:**
  - A (recommended): ⌘C copies values only, keeping the 2026-11-11 choice.
    Right-click ▸ Copy with Names adds the titles and row names.
  - B: values only, with no Copy with Names.
  - C: ⌘C always adds the column titles. This changes the 2026-11-11
    choice.
- **Q607, row names (the `#` column):**
  - a (recommended): the `#` column becomes selectable, and names come
    along when the block covers them. Whole rows come from right-click ▸
    Select Whole Rows.
  - b: row names always come first, when the table has them.
  - c: names come only with Copy with Names, and a press on a name selects
    its row. This needs Q606 A: with B, names could not be copied at all.

## Decision to record once approved

This goes into the Data explorer section of
`docs/decisions/editor-and-kernels.md`, adjusted to Juanjose's answers:

> - Copying a block of cells (Juanjose, 2026-12-04;
>   `docs/design/explorer-copy-plan.md`, waiting for approval; it brings
>   back the GPUI app's *Read-only table selection* of 2026-11-11, lost in
>   the move to nsh).
>   - **Selecting.**
>     - A drag, or a press and a Shift-press, selects a rectangle of cells
>       (nsh 0.8's `cellRangeSelectable`).
>     - Shift-arrows grow it, and ⌘⇧ with an arrow goes to the table's
>       edge.
>     - A title's press selects its column, and a Shift-press on another
>       selects every column between.
>     - ⌘A selects every cell shown.
>     - Escape clears it, and so do a sort, filters, the search, pins,
>       hiding or showing columns, and Reset View.
>     - ⌘-click is not offered (one rectangle).
>     - The `#` column's row names can be part of a block (Q607).
>   - **Copying.** ⌘C, the right-click Copy and ⋮ ▸ Copy Column all go
>     through Sandhill's one copy. It gives:
>     - tab-separated text without a header row (2026-11-11);
>     - numbers as shown (15 significant digits from R, exact from Python);
>     - missing values as empty cells;
>     - factors and categories as their labels;
>     - text with tabs, line breaks or quotes in double quotes, and text in
>       full;
>     - hidden columns left out, pinned columns first, and rows in the order
>       shown.
>
>     Right-click ▸ Copy with Names adds the column titles and the row names
>     (Q606).
>   - **Big blocks.**
>     - A block in the loaded page copies at once.
>     - Otherwise one daemon call (`table_copy`) reads it, with "Copying N
>       cells…" and Cancel in the footer.
>     - More than 1,000,000 cells copies nothing and points to Save as CSV….
>   - **The look.** The block takes the 2026-11-14 tint, with a 1-point
>     accent outline. The footer shows its size at the left and the counts at
>     the right.

## To confirm while building

- Which nsh change is needed, the keyboard event or the copy hook. The
  headless test decides.
- Whether the Edit menu's Copy and Select All can reach the table without a
  further nsh change. If they can't, the keys and the right-click menu are
  enough.
- How quickly 1,000,000 cells come back from R and from Python. The limit
  stays unless that takes much longer than a few seconds.
- Pasting into Excel, Prism and Google Sheets by hand (Juanjose), with human
  data.

## Not in this plan

- Pasting or editing cells (copy only, as chosen on 2026-11-11).
- Separate blocks picked with ⌘-click (nsh keeps one rectangle; pinning or
  hiding columns brings them together).
- An HTML copy that keeps gene symbols as text in Excel.
- Notebook output tables.
- Copying plots.
