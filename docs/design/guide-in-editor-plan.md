# The Guide as a tab in the editor

Juanjose, 2026-11-22. Status: approved by Juanjose (2026-11-22) with every
recommended answer: explored tables' Guide moves too, no split editor
for now, and the Guide tab has a × that hides it. The same day Juanjose had
Welcome's Explore a Table row removed (Start an Analysis → A table
someone gave me opens it).

## Why

Juanjose, 2026-11-22: the Guide is too small, and with many samples the
sample information fills the whole pane. Variables should stay visible in
the left column, and people may want to see the sample sheet or a data
frame as a table.

Today the Guide is the first tab of the left column's top group (Guide,
Variables, Help, Packages, Kernels), so it hides Variables while it is
open, and it is only as wide as the left column
(`docs/design/guided-analysis-plan.md`, section 1; `docs/decisions/window.md`).

## What changes

**The Guide moves to the middle column**, as the first tab of the editor,
in front of the files, notebooks and the Data Explorer. It shows in the
project's tab capsule like any other tab. It is still only in guided
projects (Start an Analysis projects and explored tables); ordinary
projects look as today.

**The left column** keeps Variables, Help, Packages and Kernels, with
Variables open at the top and Plots below it. A step's data frames and
Seurat objects show in Variables as the steps make them.

**The columns** go back to the usual 1 : 2 : 1. The wider left column
(1.2 : 1.8 : 1) was only there to fit the Guide.

**Opening a guided project** shows the Guide tab. Open Table and the
other table buttons in the Guide open the Data Explorer as the next tab,
as now; the Guide is one click away in the capsule.

**Closing the Guide:** the tab's × hides it, like Close Guide in the
project menu; Show Guide brings it back and selects it. Both are
remembered for the project on this Mac, as now.

**Guided Layout and Full Layout** in the View menu still open or collapse
panes and never change widths. The Guide tab stays in both.

## Many samples

In "Your samples", for single-cell and bulk:
- A summary line comes first: "16 samples · 2 conditions (ctrl 8, stim 8)".
- The per-sample rows (name, cells, genes, and the condition chooser) sit
  in a list that scrolls on its own after about 8 rows, so the steps
  below stay in view. The page scrolls on when the list is at its end,
  as on the R and Python page.
- **Open as Table** opens the sample sheet in the Data Explorer: one row
  per sample with its conditions, and for single-cell its cells and
  genes. The same table is in Variables as `samples`, so it can be used
  in the Console too.

## Questions for Juanjose

1. Explored tables (Explore a Table) also have a Guide, the "What we know"
   card with Make Plots, Find Changed Genes and Find Enriched Pathways.
   Today the card and the table show side by side.
   - **Recommended:** move it to the editor too, one rule for every Guide.
     The table is one click away in the capsule.
   - Or keep the left-column Guide for explored tables only.
2. The editor shows one tab at a time, so the Guide and a table can't be
   seen side by side.
   - **Recommended:** accept that for now; Plots and Variables stay in
     view on the left while the Guide is open.
   - Or let the editor split in two, the Guide beside a table. That is a
     bigger change for every project, and it would get its own plan.
3. Should the × on the Guide tab be there at all?
   - **Recommended:** yes, it hides the Guide as Close Guide does.
   - Or no ×, the Guide always first; hiding only from the menu.

## How it is built

- `app/src/workbench.rs`, `workbench/tabs.rs`, `view/top_bar.rs`,
  `view/cells.rs`: the Guide becomes a shown state of the editor, drawn
  first in the tab capsule, taking part in Close Tab.
- `app/src/view/quick.rs`, `view/quick/guided.rs`: the Guide is drawn in
  the editor area instead of the left column.
- `app/src/shell/pane_sizes.rs`, `shell/guided_layout.rs`,
  `shell/main_menu.rs`, `shell/command_palette.rs`: `TopTab::Guide` goes
  away; a saved `"guide"` top tab reads as Variables, so saved layouts
  keep working; `GUIDED_LEFT` goes back to the usual share; Close and
  Show Guide act on the editor tab.
- `app/src/view/quick/single_cell.rs`, `view/quick/differential.rs`,
  `app/src/quick/*.rs`: the summary line, the capped sample list, Open
  as Table, and `samples` put into the R session.
- Docs: the decision in `docs/decisions/window.md`, section 1 of
  `docs/design/guided-analysis-plan.md`, and the mockup
  `docs/design/ui/guided-layout.html`.
- No change to the daemon or the protocol.

## Checks

- App: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, with the layout tests changed to the Guide in the editor
  and a test that a saved `"guide"` top tab reads as Variables.
- In the built app: a single-cell project with the 16 Kang samples (the
  list scrolls, Open as Table shows 16 rows, Variables stays visible),
  a bulk project, and an explored table.
