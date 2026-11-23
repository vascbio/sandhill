# A Guide that uses the editor's space

Juanjose, 2026-11-22. Status: approved by Juanjose (2026-11-22) with every
recommended answer: the steps column, the samples table, tiles and
thumbnails for finished steps, and explored tables in the same frame.
Mockup: `docs/design/ui/guide-editor.html` (light and dark images beside it).

## Why

Juanjose, 2026-11-22: since the Guide moved into the editor
(`docs/design/guide-in-editor-plan.md`), the space is not well used;
there are many big blank areas.

What the Guide looks like today in a 1,150-point-wide editor (a bulk
analysis of 17 samples, screenshot 2026-11-22):
- **One column across the whole width.** A sample's name is at the left
  edge and its condition at the right edge, about 1,000 points apart; the
  same for Add Gene Symbols and the Up and Down buttons. The sample sheet
  button and Import a Sample Sheet… are bars as wide as the pane, and so
  are the New factor name and New level fields.
- **The steps are one list.** The open step pushes the next steps down;
  under the last step the bottom 40% of the pane is empty.
- **The pane's top row is empty** except for the window buttons, and the
  title under it repeats the project name already in the tab capsule.
- **The loaded sample sheet shows by its R name** (`samples_2`), not its
  file name.

## What changes

The Guide gets three parts in the editor: a header row, a column of steps
on the left, and the open step on the right.

**Header row** (the pane's top row, empty today): the analysis's kind and
facts ("Bulk RNA-seq · human · 17 samples") at the left, the input files
as chips at the right, before the window buttons. The big title goes: the
project's name is in the tab capsule.

**Steps column** (left, about 240 points, its own scroll): every step as
a row with its mark (done, warning, open, to do), its name and, once
done, its result in one line ("17 samples · 3 conditions", "1 warning:
trt_2 sits apart", "1,234 genes changed"). A click opens that step on the
right. Report is the last row. The column stays put while the step
scrolls.

**The open step** (the rest of the width, its own scroll): what the step
is for, then its content laid out in the width:
- **Your samples** is a table: one row per sample, a column for each
  factor (condition, batch, ...) with a chooser in each cell, and for
  single-cell the cells and genes. A factor's column header has its menu:
  rename, the order of its levels (the first is the reference), remove.
  "+ Factor" is the last header. The table scrolls on its own after about
  12 rows. Beside it, small cards: the sample sheet (its file name,
  Take Factors From It, Import a Sample Sheet…), Gene symbols (Add Gene
  Symbols) and Open as Table.
- **A done step** shows its numbers as tiles (for Find changed genes: 610
  higher, 624 lower, 1,234 in all), its plots as thumbnails that open in
  Plots, its tables with Open Table, then "What to look at" and its
  checks.
- **Warnings and checks** sit at the top of the step, where they are
  seen before Continue.
- **A bar at the bottom of the step** that stays in view: the step's
  state at the left ("Ready to continue" or the problem), Change… and
  Continue at the right.

Every control keeps its natural width (buttons, choosers, fields of a
sensible length); nothing is stretched across the pane or pushed to its
far edge. Below about 760 points of width (the editor narrowed) the steps
column folds into a row of step chips above the step.

**Explored tables** (the What we know card of Explore a Table) get the
same header row and two columns: the tables and what we know on the left,
what can be made (Make Plots, Find Changed Genes, Find Enriched Pathways)
on the right.

## Questions for Juanjose

1. Steps in a column on the left, the open step on the right?
   - **Recommended:** yes, as described.
   - Or keep the steps as one list, with the open step's content laid out
     in the width.
2. Your samples as a table with a column per factor?
   - **Recommended:** yes; reordering levels moves into the column's menu.
   - Or keep a row per sample with its chooser next to the name.
3. Done steps with number tiles and plot thumbnails?
   - **Recommended:** yes.
   - Or text only, as now.
4. Explored tables in the same frame?
   - **Recommended:** yes, so every Guide looks alike.
   - Or leave the What we know card as it is for now.

## How it is built

- `app/src/view/quick/guided.rs`: the header row, the steps column and
  the open step's frame with its bottom bar.
- `app/src/view/quick/differential.rs`: the factor editor becomes the
  samples table with column menus; `app/src/view/quick/single_cell.rs`
  uses it with its cells and genes columns.
- `app/src/view/quick/single_cell/compare.rs`,
  `single_cell/pathways.rs`, `pathways.rs` and the bulk steps: done steps
  with tiles, thumbnails and tables.
  Guided runs save the same plots shown in Plots as PNGs in
  `results/figures/` and record them with the step's other outputs.
  Thumbnails read those files through the daemon on this Mac or a server.
  A file that is missing leaves the existing plot action available.
- `app/src/view/quick.rs`: the explored-table Guide in the same frame,
  and the shared header.
- `app/src/quick/*.rs`: each step's one-line result for the steps column,
  and the sample sheet shown by its file name.
- Everything with `look::` values and Kit's Button. Thumbnails use the
  existing file reading and image preview; report rendering still replays
  the analysis.
- Docs: the decision in `docs/decisions/window.md`; the mockup above.

## Checks

- App: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, with tests for the step summaries and the narrow-width
  fold if they are pure functions.
- In the built app on Juanjose's screen: a bulk analysis of 17 samples and a
  single-cell one of 16, the editor wide and narrow, light and dark.
