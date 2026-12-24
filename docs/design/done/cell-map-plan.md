# Cell maps drawn by the graphics card

Status: **built**, steps 0 to 4, by 2026-12-24; nothing is open. What was
built and measured is under "To confirm while building", a part for each
step. What follows is the plan as it was approved.

Juanjose, 2026-12-04: **approved** by Juanjose on 2026-12-04
(Q618 approve; Q619 A, a tab beside the documents, opened from Variables
like a table; Q620 A, R or Python draws a saved figure and it lands in
Plots, and the map itself is not saved as a picture). Step 0, the trial,
is built first. Step 0 ran on 2026-12-04: zooming 2 million points gave
about 40 frames a second, under the limit of 60, so `shader` is off
again and the next step waits for Juanjose (numbers under "To confirm
while building"). A measuring copy of nsh with a fourth frame buffer
(Q625) reached 60 the same day; what that would take is under "A fourth
buffer". Plots went on 2026-12-07 (question 847,
`docs/design/done/remove-plots-pane-plan.md`): step 4's figure shows in the
Console like any run and opens in the plot window, as
`docs/decisions/editor-and-kernels.md` says.
Juanjose picked it on 2026-12-04 from the features nsh 0.8 makes possible
(item 5, "Interactive cell maps drawn by the graphics card"). That page
advised waiting, so this plan says plainly whether it is worth doing.
Drawings: [`../ui/cell-map/cell-map-page.html`](../ui/cell-map/cell-map-page.html).

This was written as a plan only. Its decision is recorded in
`docs/decisions/` (see "Decision to record once approved").

Words used here:
- **Cell map:** the picture of a single-cell dataset where each dot is one
  cell and similar cells sit together: a UMAP, a t-SNE, or two principal
  components. R and Python call the positions an *embedding* or a
  *reduction*.
- **Graphics card:** the chip that draws the screen. It can draw millions
  of dots many times a second.
- **nsh:** the toolkit that draws Sandhill's Mac window.
- **GpuView:** nsh's new box in a window that an app's own graphics-card
  code draws into.
- **`shader`:** the switch in nsh that turns that box on. Sandhill leaves
  it off today.
- **wgpu:** the open-source graphics library nsh uses for the box. On a
  Mac it talks to Metal, Apple's way to reach the graphics card.
- **Session:** the running R or Python that holds the data.
- **Daemon:** Sandhill's background program (`sandhilld`), between the
  window and the sessions.

## In short

- **Should Sandhill have a cell map? Yes**, built in steps. The first step
  is a measured trial that can end the work cheaply.
- **Why yes.**
  - It is the picture single-cell work goes back to most.
  - Today each look is a run and a new picture: no zooming in, no cell
    names, no way to pick cells by hand.
  - No viewer he can use today works on the object in the live session.
- **What speaks against it.**
  - The work is large, and the drawing is the small part of it.
  - His test data are 2,700 and 24,679 cells. At that size the gain is the
    looking and picking, not the speed.
  - GpuView is one week old.
- **Where:** a tab beside the documents, opened from Variables, like a
  table (Q619).
- **Cost of switching `shader` on** (estimates, nothing was built): 3 to
  6 MB on a 110 MB program, one to two minutes on a build from nothing,
  little on most check runs. Sandhill's patched nsh copies are not
  touched.
- **Settled lines.** "no `js` or `shader`" is replaced. "Plots are
  pictures from the kernel" stays and gains one sentence.

## 1. Should Sandhill have a cell map at all?

### What he can do today

- **Pictures from R or Python.** `sc.pl.umap(adata, color="CD3E")`,
  `DimPlot(seu)`, `FeaturePlot(seu, "CD3E")`, scop's `CellDimPlot`,
  OmicVerse's `ov.pl.embedding`, and the guided single-cell steps. Each
  one lands in Plots or under its chunk.
  - Another gene or another colouring is another run and another picture.
  - Zoom in Plots makes the picture bigger. The dots grow; no detail
    appears. Looking at one corner means writing axis limits.
  - A dot has no name. Finding out which cell it is takes code.
  - Picking cells takes code that compares coordinates.
- **Viewers that already exist.** None of them works on the object in the
  live session, shows it natively and sends picked cells back.

| Viewer | What it gives | Why it is not the answer |
| --- | --- | --- |
| plotly, or Seurat's `HoverLocator`, in Sandhill's Viewer | Names under the pointer and zooming | Every point is written into a web page, so it suits tens of thousands of cells, not hundreds of thousands (my judgement, not measured). Python's plotly loads its script from the internet. Picked cells don't come back to the session. |
| Seurat's `CellSelector` | Pick cells in a small window and get their names | R only. It holds the R session while open. Not checked in Sandhill's Viewer. |
| cellxgene (CZ CELLxGENE Annotate) | Made for exactly this: its README says "at least 1 million cells", with lasso and colour by gene | It reads a saved `.h5ad` file, not the session: save, launch, look, export labels, read them back. AnnData only. It is another install into a Python environment, and a web page with its own look. |
| iSEE | The same for SingleCellExperiment, as a Shiny app | R only, a separate app, heavy with large data. |
| jupyter-scatter | The closest: millions of points and a lasso that works both ways | It is a Jupyter widget, and Sandhill doesn't show Jupyter widgets. Python only. |

### Who would use it, and for what

Juanjose, and biologists like him who run the guided single-cell steps or
their own scanpy or Seurat code.

- **Checking clusters.** After clustering: does a cluster follow biology,
  or a sample, or a quality measure? Colour by cluster, by sample, by
  genes per cell, by mitochondrial share, one after another, and zoom into
  the bridge between two clusters. Today that is one run per colouring.
- **Finding a gene's cells.** Type `CD3E`, then `MS4A1`, then `NKG7`, and
  watch where each lights up. This is most of naming clusters. Today that
  is a run and a picture per gene.
- **Picking cells.** Circle an odd island and ask what those cells are, or
  set them aside as doublets, or take the T cells and cluster them again.
  A picture can't do this at all.

### The weighing

For:
1. Every single-cell analysis returns to this picture many times, so a
   faster way to look pays back often.
2. It fits what Sandhill already has. Variables lists an AnnData's
   `obsm` entries. The data explorer already opens `adata.obs`. The
   guided steps Clusters and Name the clusters end in exactly this
   picture.
3. Sending picked cells back to code is new. Nothing in Sandhill does it
   today.
4. Positions are read once and kept on the Mac, so the map keeps working
   while R or Python is busy with a long calculation.

Against:
1. **The size of the work.** The drawing is perhaps a fifth of it. The
   rest is reading positions and values out of three kinds of object,
   colours and legends, picking, and saving.
2. **Scale is not his need today.** The single-cell plan's test data are
   PBMC3k (2,700 cells) and Kang 2018 (24,679 cells). R and Python draw
   those in a second or two. "Millions of cells" is a later gain. The
   session that holds 2 million cells needs tens of gigabytes of memory
   anyway, far more than the map, so R or Python sets that limit, not the
   map.
3. **GpuView is young.** It was merged on 2026-11-26. nsh's own list of
   what is left includes input, and its interface may change in 0.9.
   Sandhill moves to each new nsh release, so a change arrives at once.
4. **Figures for a paper still come from R or Python.** There are then
   two ways to see a UMAP. Section 5.6 keeps them in step.
5. **Tests can't see the dots.** nsh's headless test driver draws no GPU
   views, so the drawing needs checks on a real screen.
6. **It takes the place of other work.** It is the largest of the nsh 0.8
   items.

### The answer

**Yes.** The looking and the picking are worth it at any size of data, and
the three reasons to wait have answers:
- *"It is in no plan."* This is the plan.
- *"The work around the drawing is large."* It is cut into steps that are
  each useful alone (section 5.9). Steps 1 and 2 give most of the gain.
- *"GpuView is new."* Step 0 tries it with 2 million made-up points and
  measures the costs before anything else is built. All GpuView code
  stays in one small file. The daemon work and the tab around the map,
  which are most of the plan, would be the same with any way of drawing.

When the answer would be no: if the guided steps' fixed pictures are
enough and he rarely explores by hand. He picked this feature against the
earlier advice, so I take it that he does explore.

### The smaller step, if the answer is no or the trial fails

**Colour by… on the embedding in Variables:** a small form (a column or a
gene) that writes the one plotting line and runs it. The picture lands in
Plots. No new drawing, no `shader`. It finds a gene's cells without
typing code, but there is no zooming in, no cell name and no picking. The
same code is step 4's Save as Figure, so it isn't wasted either way.

## 2. GpuView (#3223)

Source: [longbridge/nsh #3223](https://github.com/longbridge/nsh/pull/3223),
"gpu_view: Draw a view with an app's own wgpu renderer", merged
2026-11-26; and the 0.8.1 sources of `nsh-gpu`, `nsh-engine`
(`src/gpu.rs`), `nsh-core` and `nsh-platform-macos` (`src/gpu_view.rs`).

### What it offers in nsh 0.8.1

- **A box the app draws itself.** `gpu_view()` is a view like any other:
  it has a size, a place in the layout and rounded corners. The app gives
  it a *renderer*, a piece of Rust that draws with wgpu.
- **Its own thread.** The renderer runs on a thread of its own
  ("nsh-gpu-views"), so drawing never holds up the window.
- **No copying.** The finished frame is handed to macOS as it is (an
  IOSurface set as the layer's contents).
- **Frames only when needed.** A frame is drawn when a value, the size or
  the screen scale changed, and on every screen refresh only while the
  renderer says it is animating. A view out of sight draws nothing.
- **Ordinary views on top.** The box takes children, drawn over the
  frame. So the tooltip, the labels and the lasso line can be ordinary
  Sandhill views that follow the look rules.
- **Messages both ways.** The window sends the renderer named values
  (`prop`), and animated numbers and colours. The renderer sends events
  back (`emit`).
- **Nothing until used.** nsh starts the thread and opens the graphics
  device when a window first shows a GPU view (`GpuViews::send`). A
  Sandhill that never opens a cell map pays nothing while it runs.

### How a Sandhill view would use it

```rust
// A sketch, not code to copy.
gpu_view()
    .renderer(move || CellMapRenderer::new(cells.clone())) // nsh-gpu
    .prop("view", view)       // centre, zoom, dot size: small JSON
    .on_wheel(..).on_pinch(..).on_mouse_move(..)           // the view's own events
    .child(labels).child(tooltip).child(lasso_line)
```

- **The cells go through shared memory.** Positions, colours and the
  picked set live in memory that the tab and the renderer both hold (an
  `Arc`). The renderer copies them to the graphics card when they change.
- **The view goes through `prop`.** Centre, zoom, dot size and "the data
  changed" counters are small values. Each change draws one frame.
- **One draw for all cells.** Every cell is one small round dot, all
  drawn in a single call. 2 million cells are about 24 MB on the graphics
  card (estimate).
- **The pointer is Sandhill's job.** The view gets the pointer, the
  wheel, pinches and drags as any nsh view does. Sandhill turns them into
  a new centre and zoom. The cell under the pointer is found on the Mac's
  processor with a grid over the positions, not on the graphics card.
- **Text is Sandhill's job.** The renderer draws only dots. Names,
  labels, the legend and the tooltip are nsh views.

### What it can't do yet

1. **The renderer gets no pointer or keys.** nsh lists input as work
   still to do. This isn't in the way: the view gets them.
2. **Values are JSON.** Millions of numbers can't go through `prop`,
   hence the shared memory above. That works only because the renderer is
   Sandhill's own Rust in the same program.
3. **A renderer is made again each time its view comes back,** for
   example after switching tabs. The data must live outside it. Copying
   it to the graphics card again takes a moment (my estimate: well under
   a tenth of a second for 2 million cells).
4. **4,096 pixels a side at most.** A larger view is drawn at a lower
   sharpness. A map across a whole 5K display would be slightly soft.
5. **The app can't read a frame back.** "Save the map as I see it" needs
   the renderer to draw into a picture of its own (section 5.6).
6. **Headless tests see nothing.** nsh's test driver switches on the
   shader compiler but not the drawing, so the dots can't be checked
   there.
7. **No graphics card, no dots.** Where no device answers, the box stays
   empty. The tab must say so in words.
8. **It may change.** It is one week old. The pull request lists what
   was still to come: handing frames to macOS without a copy (already in
   0.8.1), Windows, Android, input for the renderer, the web and demos.

### Other ways to draw it, considered

- **A web page inside the tab, drawing with WebGL** (what jupyter-scatter
  and cellxgene use). It needs no `shader`. It costs a second language, a
  WebKit process per map, copying the data into the page and a look that
  isn't native. This is the fallback if the trial shows GpuView isn't
  ready.
- **nsh's own chart parts** (`plot` in nsh-base, with a dot scatter).
  They are made for charts of hundreds or thousands of marks.
- **Apple's Metal directly.** Mac only, unsafe code, and it goes around
  nsh.

## 3. Turning on nsh's `shader` feature

Nothing was built for this plan. Sizes and times below are **estimates**
from reading `app/Cargo.toml`, `app/Cargo.lock`, the two check workflows
and the sources. Step 0 measures them.

### What changes in the files

- `app/Cargo.toml`: `"shader"` joins the features of `nsh-platform-macos`.
  That feature only forwards to `nsh-engine/shader`, which pulls in wgpu,
  `nsh-gpu`, `pollster`, `objc2-metal` and `nsh-core/shader`.
- `app/Cargo.toml`: a new line `nsh-gpu = "=0.8.1"`. The renderer's trait
  lives there, and it hands on the matching wgpu.
- `app/Cargo.lock`: wgpu, wgpu-core, wgpu-hal, wgpu-types,
  wgpu-naga-bridge and wgpu-core-deps-apple (all 29.0.4), nsh-gpu 0.8.1,
  pollster 0.4.0, objc2-metal 0.3.2 and a few small helper crates. About
  20 packages on today's 543 (estimate).
- naga 29.0.4, the shader compiler, is already in the lock file: nsh's
  test driver asks for it, so test builds compile it today. It would now
  be in the shipped app too.

### What it pulls in

Lines of Rust, counted in the released sources. wgpu 29.0.4 was fetched
from crates.io for reading and matches the checksums in nsh-engine's lock
file.

| Part | Lines | On a Mac |
| --- | ---: | --- |
| wgpu | 35,500 | Built |
| wgpu-core | 46,100 | Built |
| wgpu-hal | 51,400 | Only its Metal part (7,500 lines) and shared parts. The DirectX, Vulkan and OpenGL parts (34,600) are for other systems and aren't built. |
| wgpu-types | 14,400 | Built |
| naga | 115,300 | Already built for tests. In use: reading WGSL (14,800) and writing Metal's language (9,600). Its other readers and writers (57,300) stay off. |
| objc2-metal | 41,100 | Generated bindings to Metal; only the pieces used are built. |
| nsh-gpu, pollster and two small wgpu parts | under 1,000 | Built |

That is about 263,000 lines without the Metal bindings (the earlier page
said about 275,000). About 92,000 of them are for other systems or
switched off. New in a Mac build: about 113,000 lines of wgpu, and the
Metal bindings in use.

### The cost

- **App size.** The program inside today's app is 110 MB (the build of
  2026-12-04; the daemon beside it is 54 MB and the whole app folder
  about 330 MB). My estimate is **3 to 6 MB more**, about 3 to 5% of the
  program.
- **Build time.** **One to two minutes more** for a build from nothing
  (estimate). A rebuild after editing Sandhill's own code only links the
  new parts: a second or two.
- **The 45-minute check runs.** `mac-app.yml` keeps built dependencies
  between runs (`Swatinem/rust-cache`). The graphics library is compiled
  only on a run where `app/Cargo.lock` changed. On such a run it is
  compiled three times: for clippy, for the tests (which build
  dependencies fully optimised) and for the release build. My estimate:
  **3 to 6 minutes on those runs, under a minute on the others.**
  `ci.yml` doesn't build the app, so it changes only by the new daemon
  tests.
- **Licences.** wgpu and naga are MIT or Apache-2.0, both already
  accepted in `notices/about.toml`. `notices/make.sh` adds their texts by
  itself.
- **What is drawn today.** Nothing changes. nsh-base has no shader code.
  In nsh-platform-macos the switch only forwards to nsh-engine. nsh's own
  `shader()` views become possible; Sandhill doesn't use them.

### The patched copies in `app/vendor/`

**Not affected.**
- `vendor/nsh-platform-macos` differs from 0.8.1 in `input.rs`, `lib.rs`,
  `native.rs`, `scroll.rs`, `system.rs`, `text.rs`, `view.rs`,
  `window.rs` and `output_wheel.js`. Its `gpu_view.rs` is the released
  file, and its `Cargo.toml` already has the line
  `shader = ["nsh-engine/shader"]`.
- `vendor/nsh-base` differs in the data table, the editor, the rich
  editor and the text view. None of it touches shaders.
- One thing to watch: Sandhill's wheel and glide patches decide which
  view gets a scroll. The map takes scrolls for itself and sits in no
  scrolling list (under Q619 A), so they shouldn't meet. Step 0 checks
  it.

### What `CLAUDE.md` would say

Today, under Conventions: "Current stack: nsh 0.8.1 (`nsh-core`,
`nsh-base`, `nsh-platform-macos`, exact versions, no `js` or `shader`)".
The new wording is in "Decision to record once approved". The two
comments in `app/Cargo.toml` that say the app has no `shader` change with
it.

## 4. The settled decisions, and where the map lives

### What is written today

No line says "plots are pictures from the kernel" in those words. It is
what three places say together:
- `docs/decisions/editor-and-kernels.md`, Plots: "Plots is the right
  column's second tab … one list that scrolls, newest at the bottom …
  each plot in a card".
- The same section, in a line settled on 2026-12-04 while this plan was
  written: "The Plots pane shows each plot as it was drawn by default …
  the picture its R or Python session drew".
- `docs/design.md`, Built: Plots: "Plots shows every image the project's
  live sessions drew, R and Python together".

A cell map is not a picture a session drew. It is a live view of an
object, as the data explorer is a live view of a table. Under the answers
recommended here, Plots stays exactly as it is and the decision gains one
sentence that says so.

### Where it could live (Q619)

- **A. A tab beside the documents, like a table (recommended).**
  - It opens from Variables, as a table does, and can be given a window
    of its own, as a Data Explorer can.
  - It has the most room, and View ▸ Fill the Window gives it all of it.
  - The AI, Plots, the Viewer and Help stay in view beside it. A figure
    saved from the map lands in Plots next to it.
  - It covers the document while it shows, as a table tab does.
  - No settled line is replaced. The line about new windows gains a note
    that a cell map's own window is one of them.
- **B. A fifth tab in the right column, beside Plots.**
  - It feels like a kind of plot.
  - The right column is 3 parts in 10 of the window, narrow for a map,
    and the AI is hidden while the map shows.
  - It replaces "Right: the AI, Plots, the Viewer and Help as icon tabs
    (question 324)" in `window.md`.
- **C. A card inside Plots.**
  - There is no new place to learn.
  - It mixes one live view into a history of up to 100 pictures. Scrolling
    the list and zooming the map fight over the same gesture. A picture
    in a card is at most 720 points wide.
  - It changes what Plots is: "each plot in a card" would no longer mean
    a picture.
- **D. Inside the data explorer: a Table | Map switch on the cells'
  table** (`adata.obs`, `seu@meta.data`).
  - One tab shows the cells as rows or as dots. The table's filters could
    dim cells on the map, and cells picked on the map could filter the
    table.
  - The map belongs to the whole object (positions in `obsm`, genes in
    the matrix), not to that one table. The table reads a page of rows at
    a time; the map holds every cell. Keeping the two in step is the most
    work of the four.
  - A can grow this link later ("Show Picked Cells in Table") without
    joining the two views.

Under A, B or D, Plots keeps only pictures.

## 5. The cell map itself

Written for answer A to Q619. B, C or D change where the view sits, not
how it gets its data.

### 5.1 Opening one

- **From Variables.** An object with an embedding gets a map button beside
  its table button: an AnnData with a 2-D entry in `obsm`, a Seurat object
  with a reduction, a SingleCellExperiment with a `reducedDim`. The
  embedding's own row (`X_umap`) gets the button too.
- **Which embedding.** The object's button opens UMAP if there is one,
  then t-SNE, then the first other one. A menu in the tab switches, and
  picks which two components to show (PCA 1 and 2, or 2 and 3).
- **The tab.** Its title is the object and the embedding, "adata · UMAP".
  One tab per object: the button goes back to an open one.
- **Live.** After each run in the session the map checks whether the
  object changed and reads it again if so, as a table tab does.
  [2026-12-04, step 1: keeping the zoom when positions were read again
  left a zoomed map empty after a real R run moved the UMAP by 50.
  Juanjose's answer, Q630 "Always fit": whenever the positions of an open
  map change in any way, it fits the whole new layout, whatever the zoom
  was; recolouring, renaming values, or a run that leaves every position
  exactly as it was keeps the view
  (`docs/decisions/editor-and-kernels.md`, Cell map).]
- **Remembered.** The project keeps each map's embedding, colouring and
  zoom, as it keeps a table's view.
  [2026-12-04, Q631 "Fix it now": the zoom is kept with a fingerprint of
  the positions; a map reopened on other positions, or with a zoom saved
  without one, fits the whole map (`docs/decisions/editor-and-kernels.md`,
  Cell map).]

### 5.2 Getting positions out, through the daemon

New daemon calls, modelled on the `table_*` calls and addressed by the
same `path` as `list_variables` (`["adata"]`, `["seu"]`). The names are
working names.

| Call | What it returns |
| --- | --- |
| `cellmap_describe` | The kind of object, how many cells, its embeddings, the columns that can colour it (name, type, number of values), whether it has gene names, and a fingerprint. Small and quick. |
| `cellmap_points` | The positions of every cell for one embedding and two components. |
| `cellmap_values` | One value per cell: a column's categories, a column's numbers or a gene's expression (section 5.3). |
| `cellmap_names` | The cells' names (barcodes), fetched in the background. |

- **How the code reads them.**
  - AnnData: `adata.obsm["X_umap"]`, `adata.obs`, `adata.obs_names`.
  - Seurat: `Embeddings(seu, "umap")`, `Reductions(seu)`, `seu[[]]`,
    `colnames(seu)`.
  - SingleCellExperiment: `reducedDim(sce, "UMAP")`,
    `reducedDimNames(sce)`, `colData(sce)`, `colnames(sce)`.
- **Big answers never go through the session's message channel.** The
  session writes them into a temporary file that it shares with the
  daemon. `table_copy` already works this way, so that a large clipboard
  stays out of the run journal. The daemon hands the bytes to the app in
  pieces of at most 4 MiB, as `read_bytes` does for downloads, and deletes
  the file.
- **Small on the wire.** A position is two 32-bit numbers: 8 bytes a
  cell. 2,700 cells are 22 KB, 100,000 cells 0.8 MB, 2 million cells
  16 MB. A cell with no position isn't drawn and is counted in the footer.
- **Without freezing R or Python.**
  - Each call is one whole-array step in the session, not a loop over
    cells: a fraction of a second for positions and columns (estimate).
  - They are quiet calls, like the table ones. They never run while the
    session is busy with his code; they wait, and the map shows what it
    has with "Waiting for the session".
  - Positions are read once. Zooming, panning, the name under the pointer
    and the lasso then happen on the Mac and never ask the session.
- **Noticing changes.** After a run, `cellmap_describe` is asked again.
  Its fingerprint is the number of cells, the embedding's shape and a
  hash of a small sample of positions. If it changed, positions and the
  current colouring are read again, and a picked set is cleared with a
  line in the footer.
- **Memory on the Mac.** About 20 bytes a cell without names and about
  60 with them (estimate): 40 to 120 MB for 2 million cells.
- **A limit.** Past 10 million cells the tab says the object is too large
  to map. Step 0's numbers may move that limit.
- **A server.** The same calls run over ssh. 16 MB take a few seconds
  (estimate), so the tab shows "Reading 2,000,000 cells…" with Cancel, as
  copying a large block does.

### 5.3 Colour

- **Colour by.** A panel at the left of the tab lists the object's
  columns with their type badges, as the data explorer's Columns panel
  does. A field over it finds a column or a gene by name.
- **A category** (cluster, sample, cell type):
  - The object's own colours when it has them (scanpy keeps
    `adata.uns["leiden_colors"]` after its first plot), so the map
    matches the pictures already made. They are moved only as far as they
    need to read on the tab's background, as the explorer's are.
  - Otherwise the plot style's D3 colours: category10, category20 past
    ten, in the data explorer's values (`look::data::value_colour`).
  - Past 20 values: the plot style's further colours, as its pictures use.
  - **The legend is the column, opened:** its values with a dot each and
    a count, in the panel. Pointing at a value dims every other cell. A
    click hides or shows that value's cells.
- **A number** (genes per cell, mitochondrial share, a gene):
  - One scale from a faint grey, for zero, to the single-cell teal of the
    file colours: darker with more in Light, lighter with more in Dark.
    The exact colours are checked for both appearances and for
    colour-blind readers while building.
  - The scale's ends are the 1st and 99th percentile, so one extreme cell
    doesn't wash out the rest. The panel shows a colour bar with the two
    numbers.
- **A gene:**
  - The value is the one each tool's own plot would show: scanpy's `raw`
    when there is one, else `X`; Seurat's `FetchData` in the default
    assay; `logcounts` for a SingleCellExperiment. A menu picks another
    layer or assay.
  - **Honest about "at once".** A gene's values must come from the
    session. For up to a few hundred thousand cells that is well under a
    second. For millions it is seconds, because the usual sparse storage
    has to be walked from end to end to pull one gene out. The app keeps
    the last 20 genes, so going back is instant. All of these are
    estimates; the tests measure them.
  - While the session is busy a new gene has to wait. Columns and genes
    already fetched still switch at once.
- **Which dot is on top.** For a gene, cells with more of it are drawn
  last, so a few expressing cells aren't buried. For a category the order
  is shuffled once, so no cluster covers another.
- **Dot size and see-through.** Chosen from the number of cells and the
  zoom, so 2,700 cells are clear dots and 2 million a fine texture. A
  slider in the gear menu changes it.
- **Labels.** An option writes each value's name at the middle of its
  cells.

### 5.4 Zoom, pan and the cell under the pointer

- **Zoom.** Pinch on the trackpad, turn a mouse wheel, ⌘-scroll, or ⌘+
  and ⌘−. The point under the pointer stays where it is.
- **Pan.** Two fingers on the trackpad, or drag. nsh tells a trackpad
  from a mouse wheel (`WheelDelta::Points` and `Lines`), so this follows
  Apple's Maps. A Magic Mouse scrolls like a trackpad, so it pans, and
  ⌘-scroll zooms.
- **Fit.** A button and ⌘0 show every cell again, moving for about 0.2
  seconds.
- **The cell under the pointer.** The nearest cell within a few points
  gets a thin ring. A one-line tooltip names it and gives its value in
  the current colouring: "TTGCATGACCTGGA-1 · CD14 monocytes". Until the
  names have arrived it shows the cell's number.
- **Keys.** Arrows pan, Escape clears a pick. The view has a spoken label
  for VoiceOver ("Cell map of adata, 2,638 cells, coloured by
  cell_type"), and the legend is a real list.

### 5.5 Picking cells with a lasso

- **The lasso.** A button in the tab's row, or ⇧ held: draw a loop, and
  the cells inside are picked. ⇧ adds to a pick, ⌥ takes away, Escape
  clears. Picked cells keep their colour and the others dim. The footer
  says "312 of 2,638 cells picked".
- **Worked out on the Mac.** No session is needed, and it is quick for
  millions of cells (estimate: under a tenth of a second).
- **What happens with the picked cells.** Buttons in the footer:
  - **Copy Names:** the names to the clipboard, one a line.
  - **Send to Python…** or **Send to R…**: a small popup with a name
    (`picked_cells`) and three choices:
    - the names, as a list or character vector (the default);
    - a yes or no column in `obs` or `meta.data`, ready for
      `rank_genes_groups` or `FindMarkers`;
    - a new object holding only those cells (`adata[picked].copy()`,
      `subset(seu, cells = picked)`).
  - The popup shows the code before it runs. It then runs as an ordinary
    run: it shows in the Console, it is in the history, and Copy as Code
    puts it in a notebook. Nothing changes in the session without that
    click.
  - A few cells are written into the code itself. Many go into a small
    file in the project that the code reads, so the notebook can be run
    again later.

### 5.6 Saving a figure (Q620)

- **A. Save as Figure…: R or Python draws it (recommended).**
  - Sandhill writes the plotting line for the same embedding, colouring,
    order and zoomed region: `sc.pl.embedding(…)` with axis limits,
    `DimPlot` or `FeaturePlot` with `coord_cartesian(…)`,
    `scater::plotReducedDim`.
  - It shows the line, runs it, and the picture shows in the Console like
    any run and opens in the plot window, with its recipe, sizes, PDF and
    Save (it landed in Plots until Plots went, 2026-12-07, question 847).
  - The figure in a paper then comes from code he can keep and run again.
    Every picture in the plot window still comes from a session.
  - It needs an idle session, and takes as long as that plot takes.
- **B. Also Copy Picture: the map as it looks.**
  - Instant, with no session: handy for a message or a slide.
  - There is no code behind it. The legend and labels must be drawn into
    the picture separately, because they are views on top of the dots,
    and GpuView doesn't hand frames back (section 2). It is more work
    than it looks.
  - It would be the one picture in Sandhill that no session drew.
- **How the two relate.** The map is for looking and picking. R and Python
  make the figures. Their colours agree because the map uses the object's
  own colours or the plot style's.

### 5.7 The look

Following `docs/decisions/look.md`, with the values in `app/src/look.rs`.

- **The tab** sits in the row of the document's tabs, as a table's tab
  does.
- **Its row of tools,** like the data explorer's: the panel's fold
  button, the object's name with the status dot, the embedding menu; then
  the find field, Lasso, Fit, Labels, Save as Figure, Read Again, Open in
  a New Window and the gear. Icon buttons are muted at rest, with the 8%
  wash on hover and the 10% fill while on.
- **The map** fills the rest on the editor's own background (white in
  Light, `#1E1E1E` in Dark). No card and no frame.
- **The panel** at the left is the explorer's Columns panel: the same
  badges, the same dots before a category's values.
- **The footer** as the explorer's: the pick and its buttons at the left,
  "2,638 cells · UMAP 1 and 2" at the right.
- **The tooltip** is the floating surface: white or `#1C1C1C`, a hairline
  edge, 6-point corners, one soft shadow. The cell's name is in the code
  font.
- **The accent** only for what is picked: the lasso's line at one point
  and the pick's fill, in the explorer's selection shares (15% in Light,
  25% in Dark). The ring under the pointer is the text colour.
- **Text** at the label and small sizes through `look::label()` and
  `look::small()`, numbers with fixed-width digits.
- **Icons** from Lucide through the icon catalog: a scatter chart for the
  map button, a lasso, and a frame for Fit.
- **Motion** only for Fit: about 0.2 seconds, no bounce.
- **Words for its states:** "Reading 2,000,000 cells…", "Waiting for the
  session", "The session has ended" (the map stays; new genes can't be
  fetched), "This object has no embedding yet", "This Mac's graphics card
  didn't answer".

### 5.8 Tests

- **Daemon, with real kernels** (`crates/daemon/tests/cell_map.rs`), as
  `CLAUDE.md` asks:
  - Python: a small AnnData made in the test, with known `obsm["X_umap"]`,
    a category with stored colours, a number column and a sparse matrix
    with a gene named as a human gene (`CD3E`). The test skips with a
    message when `anndata` is missing, as the variable tests do.
  - R: the same for a Seurat object when SeuratObject is installed, and a
    SingleCellExperiment when it is installed. Each skips with a message
    otherwise.
  - Checked: the description; that the position bytes equal the array; a
    category, a number and a gene, with both sparse layouts; cells
    without a position; a three-column embedding; that a busy session is
    refused; that the fingerprint changes after UMAP is run again; that
    the temporary file is gone.
  - Temporary folders come from `common::tempdir()`.
  - On GitHub these tests skip today, because the check machines install
    none of the three packages. Adding `anndata` to the test Python there
    would make the Python ones run. That is a small separate choice.
- **A timing test,** not run by default: 2 million made-up cells, timing
  the positions and one gene.
- **The app, without a graphics card:** zooming about a point, Fit, the
  nearest cell, cells inside a lasso, colours for values, the fingerprint,
  and the code written for sending cells and saving a figure, for all
  three kinds of object.
- **The renderer:** a few known dots drawn off screen and their pixels
  read back. It skips with a message where no graphics card answers.
- **Headless screen tests:** the tab, its row, the panel, the tooltip and
  the footer. They can't see the dots.
- **On a real screen,** when Juanjose asks for a build: window pictures
  in Light and Dark with human data only. PBMC3k and Kang 2018 are
  already the single-cell plan's test data. For scale, a public human
  dataset of more than a million cells, picked with him.

### 5.9 Steps, smallest useful first

| Step | What he gets | Size |
| --- | --- | --- |
| 0. The trial | Nothing to use yet. `shader` on, 2 million made-up points in a test view, and measured numbers. | Small |
| 1. See the map | The map button in Variables; positions; colour by a column; the legend; zoom, pan and Fit; the cell under the pointer; live after each run; a window of its own. **Checking clusters works.** | Large |
| 2. Colour by gene | The gene field, the colour bar, recent genes kept, labels on the map. **Finding a gene's cells works.** | Medium |
| 3. Pick cells | The lasso, Copy Names, Send to Python or R. **Picking cells works.** | Medium |
| 4. Save as Figure | R or Python draws the same view; it shows in the Console like any run and opens in the plot window (into Plots until it went, 2026-12-07). | Small |
| 5. Later, each its own decision | A map straight from an `.h5ad` file with no session; maps in the guided steps; opening one from code, as `View()` and `%view` open a table. | Separate plans |

- **Step 0 decides.** It reports the app's size before and after, the
  time of a build from nothing, the time of a check run, the frames a
  second while zooming 2 million points on his Mac, the memory used, and
  window pictures before and after to show nothing else moved.
- **Stop and ask if** the program grows by more than 10 MB, a build from
  nothing takes more than 3 minutes longer, zooming 2 million points
  falls under 60 frames a second, or anything else in the window looks or
  scrolls differently. If it stops, `shader` goes off again.
- Steps 1 to 3 are the cell map. Each one ends in something he can use.

### 5.10 How it is built

- **Daemon:** a `cellmap` module beside `tables`, with the R and Python
  code for the three kinds of object and the calls of section 5.2,
  written into `docs/protocol.md`.
- **App:** a `cellmap` module beside the data explorer's
  (`app/src/panes/side/data/`): the tab's state, fetching, the grid that
  finds cells, colours, the tab's views, and the code it writes.
- **All GpuView and wgpu code in one file,** so a change in nsh touches
  one place and the web-page fallback could take its place.
- **No new settings and nothing installed.** The map reads only what the
  session already holds.

## Questions for Juanjose

- **Q618:** approve the plan, or change it (say what in a note).
- **Q619, where the cell map lives:**
  - A (recommended): a tab beside the documents, opened from Variables,
    like a table.
  - B: a fifth tab in the right column, beside Plots.
  - C: a card inside Plots.
  - D: a Table | Map switch inside the data explorer.
- **Q620, saving a figure:**
  - A (recommended): Save as Figure only. R or Python draws it and it
    lands in Plots.
  - B: that, and Copy Picture for the map as it looks.

His answers (2026-12-04): Q618 approve; Q619 A, a tab beside the
documents, opened from Variables like a table; Q620 A, R or Python draws a
saved figure and it lands in Plots; the map itself is not saved as a
picture.

## Decision to record once approved

Adjusted to Juanjose's answers; written here for Q619 A and Q620 A.
Written into `docs/decisions/`, `docs/design.md` and `CLAUDE.md`'s list of
design docs on 2026-12-04, once Juanjose approved. The stack line in
`CLAUDE.md` and the two comments in `app/Cargo.toml` change only with
`shader`, in step 0, and only if the trial passes. The line numbers in
this plan are those of when it was written; other work has moved some.

**`CLAUDE.md`, Conventions.** The line "Current stack: nsh 0.8.1
(`nsh-core`, `nsh-base`, `nsh-platform-macos`, exact versions, no `js` or
`shader`);" is replaced by:

> Current stack: nsh 0.8.1 (`nsh-core`, `nsh-base`,
> `nsh-platform-macos`, `nsh-gpu`, exact versions, no `js`; `shader` is on
> for the cell map: Juanjose, 2026-12-04,
> `docs/design/done/cell-map-plan.md`);

`CLAUDE.md` keeps no history, so the old wording is kept in the decision
below. `docs/design/done/cell-map-plan.md` joins its list of design docs.

**`app/Cargo.toml`.** Two comments are reworded with the change:
- "only the parts Sandhill uses (no `js`, `shader` or `updater`, …)"
  becomes "(no `js` or `updater`, …; `shader` for the cell map)".
- "Its nsh-core asks for the `shader` feature, so test builds have it;
  the app does not." loses "the app does not".

**`docs/decisions/editor-and-kernels.md`, a new section after Data
explorer:**

> ## Cell map
> - Sandhill has a cell map (Juanjose, 2026-12-04;
>   `docs/design/done/cell-map-plan.md`, waiting for approval): a UMAP or other
>   embedding of the object in a session, drawn on the Mac by the graphics
>   card.
>   - **The drawing.** nsh's GpuView with wgpu; nsh's `shader` feature is
>     on for it. This replaces "no `js` or `shader`" in the stack
>     (`CLAUDE.md`, until 2026-12-04).
>   - **Where.** A tab beside the documents, opened by the map button on
>     an AnnData, Seurat object or SingleCellExperiment in Variables; one
>     tab per object; Open in a New Window as a Data Explorer has (Q619).
>   - **Data.** Positions are read once through quiet daemon calls and
>     kept on the Mac, so zooming, panning, the name under the pointer and
>     the lasso never ask the session. It is live after each run.
>   - **Colour.** By a column or a gene. Categories take the object's own
>     colours when it has them, else the plot style's D3 colours in the
>     data explorer's values; the legend is the column's values in the
>     panel. Numbers and genes run from a faint grey to the single-cell
>     teal.
>   - **Picking.** A lasso. Copy Names, and Send to Python or R, which
>     shows its code and runs it as an ordinary run.
>   - **Figures.** Save as Figure asks R or Python to draw the same view;
>     it lands in Plots. The map itself is not saved as a picture (Q620).
>   - **The look.** The data explorer's row, panel and footer; the
>     floating surface for the tooltip; the accent only for what is
>     picked.

**`docs/decisions/editor-and-kernels.md`, Plots.** One line is added, and
none is replaced:

> - Plots holds the pictures R and Python draw. A cell map is not a plot
>   and is never kept in Plots; a figure saved from one is drawn by R or
>   Python and lands here like any plot (Juanjose, 2026-12-04; see Cell
>   map).

**`docs/decisions/window.md`, Title bar, windows and Welcome.** The line
"A new Sandhill window (the main window, Settings, a
Data Explorer of its own) opens on the screen of the Sandhill window used
last" is kept, not replaced. It gains a dated note, as the Quarto page's
lines did:

> [2026-12-04: a cell map of its own is such a window too;
> `docs/design/done/cell-map-plan.md`.]

**`docs/design.md`.** A new part, "Cell map", records why: GpuView over a
web page, positions kept on the Mac, figures left to the sessions.

**With other answers.**
- Q619 B: in `window.md`, "Right: the AI, Plots, the Viewer and Help as
  icon tabs (question 324)" is marked replaced, and the new line adds the
  cell map as a fifth tab.
- Q619 C: in the Plots section, "each plot in a card, its buttons over it
  and Export under it" is marked replaced, and the new line says a card
  may hold a live cell map.
- Q619 D: the Cell map lines go into the Data explorer section, with the
  Table | Map switch.
- Q620 B: the Figures line adds Copy Picture, and the Plots line says
  which pictures no session drew.

## To confirm while building

- Step 0's numbers, against the limits in section 5.9. [Measured on
  2026-12-04, below: one limit crossed, the frames a second. With a
  fourth frame buffer in nsh, 60 (Q625, below).]
- Whether the check machines on GitHub give the renderer test a graphics
  card. If they don't, it skips there and runs on this Mac. [2026-12-04:
  not settled by reading, below.]
- How long one gene takes for 100,000, 1 million and 2 million cells, in
  both sparse layouts, from R and from Python. [Measured 2026-12-23,
  under "Step 2".]
- Seurat v5 objects with split layers or on-disk matrices, and AnnData
  opened in backed mode: `FetchData` and plain indexing should handle
  them, slowly. A clear message when a gene takes too long. [Seurat:
  and AnnData: values checked 2026-12-23, on disk not timed.]
- Gene names: symbols and Ensembl IDs, and the column of symbols when the
  names are IDs. [2026-12-23: a column of symbols is used when more than
  half the names are Ensembl IDs.]
- Where the file of picked names goes in the project. [The session's
  folder, 2026-12-24.]
- The number scale's exact colours. [2026-12-23, under "Step 2".]
- That Sandhill's scroll patches and the map's zoom don't meet.
  [2026-12-04: half checked, below. Step 1, the same day: three real
  wheel notches posted from outside the app over the map in its tab all
  reached it and zoomed it about the pointer, and nothing around it
  scrolled. Trackpad scrolls and pinches still unchecked: the tool that
  posts events sends wheel lines only.]

### Step 0, measured on 2026-12-04

On this Mac (Apple M1 Ultra; the trial window on the 60 Hz U28H75x
screen), with `shader` on and the trial's test view (2 million made-up
points in a window of its own, opened only by the check aid), against
the same code without it. Nothing else was compiling during the timed
builds, except twice, briefly, during the test run with `shader` on.

| | Without `shader` | With `shader` | Estimate | Limit | Result |
| --- | ---: | ---: | --- | --- | --- |
| Program, `app/target/release/sandhill` | 112.3 MB | 117.4 MB (+5.1 MB) | 3 to 6 MB more | 10 MB more | Passes |
| Release build from nothing | 227 s and 224 s | 239 s (+12 to 15 s) | 1 to 2 min more | 3 min more | Passes |
| `cargo clippy --all-targets`, after that build | 162 s | 170 s | | | |
| `cargo test`, after that | 625 s, 786 passed | 649 s, 789 passed | | | |
| Memory, the project open | 93 MB | 92 MB | | | |
| Memory, with the map of 2 million points | | 178 MB (+86 MB) | | | |
| Frames a second, zooming 2 million points | | about 40 | | 60 at least | **Fails** |
| Pictures of the main window | | the same | | nothing moves | Passes |

- **Frames a second.** Three runs on the release build: 39.2, 39.8 and
  39.9, on a screen that shows 60. The gaps between frames go 17 ms,
  33 ms, 17 ms, 33 ms: two frames shown for every three refreshes.
- **The graphics card is not the limit.** The same 2 million points drawn
  off screen at the window's size, each frame waited for, take 3.1 ms
  (5.5 ms for the slowest 5%): room for over 300 frames a second.
  Encoding a frame takes about 0.5 ms.
- **Nor is Sandhill's code.** 20,000 points also give 40 a second, and so
  does the renderer zooming by itself with nothing in the window
  changing.
- **Likely cause, not proven.** nsh hands each frame to the screen in one
  of three buffers per view (`SLOTS = 3` in nsh-engine 0.8.1's
  `shader_surfaces.rs`) and skips a frame when none is free; the Mac's
  window server keeps two of them in use. A copy of nsh-engine with a
  fourth buffer would show whether that is it. It was not tried: it
  would be a third patched copy of an nsh crate. [2026-12-04: Juanjose
  asked for that copy, for measuring only (Q625). It confirmed the
  cause: with four buffers the map zooms at 60 frames a second. See "A
  fourth buffer" below.]
- **Other numbers.** The 2 million points were made up in 0.12 s and put
  on the graphics card in 8 ms; the first frame came 79 ms after the
  window opened. The map's memory counts only positions and groups, not
  the names and colours the plan's 40 to 120 MB include.
- **Pictures.** The main window with a project and `analysis.py` open, in
  light, scrolled down, in dark, and after ten real wheel notches over
  the editor: pixel for pixel the same before and after.

What turned out different from the plan:
- `app/Cargo.lock` gains 46 packages, not about 20. Most are for other
  systems (Vulkan, OpenGL, Windows, Android, the web) and are never
  compiled on a Mac: a Mac build compiles 15 of them, and naga, until now
  built only for the tests, is built into the app.
- A build from nothing takes about 15 s longer, not 1 to 2 minutes.
- The frame rate: the plan expected the graphics card to set the limit;
  the hand-off of frames to the screen does.

GitHub's check machines: not settled by reading. They are virtual Macs.
GitHub's page on its larger runners says Metal Performance Shaders don't
work there, because of Apple's virtualization. wgpu runs its own
graphics tests on Macs hired from another company, and on GitHub's own
(`macos-26`) only in other people's copies of its project, which hints
but doesn't show that they work there. The trial's drawing test skips
with a message when no graphics card answers, so it can't fail there for
that reason; the first check run with `shader` on would show which.

Scroll patches: the main window scrolls the same (pictures above). The
map's own zoom against Sandhill's wheel patches was not checked: the
trial view is in a window of its own, and the trial's way of posting
scroll events to it didn't reach the map (0 of 400), so the zooming above
was driven through the map's own view instead. It belongs to step 1, when
the map is a tab.

`shader` is off again, as section 5.9 says. The trial's code is kept on a
local branch, `cell-map-trial-step0` (not pushed), so a later try doesn't
start over.

### A fourth buffer, 2026-12-04 (Q625)

Juanjose decided on 2026-12-04 (Q625) to try a fourth frame buffer in
nsh, for measuring only, to see whether the map can zoom at 60 frames a
second. Nothing of it goes into `main`.

**Status: measured. Four buffers give 60 frames a second; three give
40.** The Mac's screen was locked from 09:23 until after 12:42, so the
frame rates were measured at 12:57 and 12:58, once it was unlocked.

**What was built.** On the trial branch only (started from
`cell-map-trial-step0`, not pushed):
- A copy of nsh-engine 0.8.1 in `app/vendor/nsh-engine`, used through
  `[patch.crates-io]` in `app/Cargo.toml`. One line differs in what it
  does: `SLOTS` is 4, not 3, in `shader_surfaces.rs`. Its `SANDHILL.md`
  says what changed and that it is a measuring experiment.
- Two measuring aids in the copy. They do nothing unless their switch is
  set:
  - `SANDHILL_TRIAL_SLOTS=N` sets how many buffers a view keeps, so one
    build measures 3, 4 and 5 back to back, under the same conditions.
  - `SANDHILL_TRIAL_COUNTERS=1` prints, once a second, what happened in
    that second: the screen refreshes nsh got, the frames shown, the
    frames asked for, the frames drawn, and the frames skipped. For each
    skip it also prints where every buffer was: being drawn, done, on
    screen, or let go by nsh but still held by the window server.
- `app/Cargo.lock` changes only nsh-engine's source line. The program is
  117.6 MB (117.4 MB at step 0). `cargo fmt` and `cargo clippy
  --all-targets -- -D warnings` pass.

**Why a fourth buffer should help, from reading the code.** On each
screen refresh, nsh's main thread does two things. It shows the newest
finished frame by making its buffer the view's picture, and it asks the
drawing thread for the next frame. The drawing thread draws only into a
buffer that nsh is done with *and* the window server has let go. When
there is none, it draws nothing until the next refresh. With three
buffers:
- one was handed over this refresh and waits for the window server's
  next pass;
- one is on the screen;
- the one it replaced a refresh earlier is let go by the window server
  only around this refresh.

When it is let go a little late, no buffer is free, and the frame comes
a refresh later. That gives gaps of 17 and 33 ms in turn, about 40
frames a second, as step 0 measured. A fourth buffer leaves one free
even when the window server is late.

**What the counters showed.** The reading holds:
- **Three buffers:** in about 1,050 screen refreshes, 690 frames were
  drawn and shown and 342 were skipped, 20 in every 60. In 339 of the
  342 skips the buffers were in the same places: one just shown, and the
  other two let go by nsh but still held by the window server.
- **Four buffers:** in about 1,050 refreshes, 2 frames were skipped, both
  as the first turn started. Every other refresh showed a new frame.

**The measurement, 2026-12-04.** The release build of the trial branch,
the trial window (1,650 × 962 points) on the 60 Hz U28H75x, its own test
home and daemon under `/tmp`. Two launches a minute apart, the same
build, with 3 buffers then 4, the same steps as step 0. Each step was
sent only once the screen was unlocked and the test app's window was the
top window on the U28H75x. Nothing was compiling (load about 2).

| Buffers | Turning by itself, 4 s | Zooming, 4 s | Turning by itself, 6 s | Gaps between frames |
| --- | ---: | ---: | ---: | --- |
| 3, nsh 0.8.1 (step 0) | 39.2 | 39.8 | 39.9 | 17, 33, 17, 33 ms |
| 3, this build | 39.7 | 39.9 | 40.1 | 17, 33, 17, 33 ms |
| 4, this build | 59.5 | 60.0 | 60.0 | 16.7 ms each; 2 of 33 ms as the first turn started |
| 5 | not measured: 4 reached 60 | | | |

- **20,000 points:** 39.8 frames a second with 3 buffers, 60.0 with 4.
- **Drawn off screen**, 2 million points, each frame waited for: 2.71 ms
  (3 buffers) and 2.67 ms (4); step 0 had 3.09 ms. The drawing is
  unchanged; only the hand-off to the screen differs.
- With the screen locked, earlier the same day, the same build drew 1
  frame in 4 s turning by itself and 17 a second zooming, from nsh's
  fallback timer. A locked Mac gives windows no screen refreshes, so
  those numbers say nothing about 60.

**Whether 60 is reachable: yes, with a fourth buffer, and not with
three.** No other change was needed, so none was tried.

**What it would take.**
- **Nothing in Sandhill's own code can do it.** The number of buffers is
  inside nsh-engine, and GpuView gives the renderer no say over it.
  Going around it means drawing with Metal directly, which section 2 set
  aside.
- **A change in nsh.** One line, the same as this copy without its
  measuring aids. Until nsh makes it, Sandhill could keep this copy as a
  third patched nsh crate, which step 0 wanted to avoid. That is
  Juanjose's decision, not this experiment's.
- **The cost.** One more buffer per view, width × height × 4 bytes:
  about 25 MB for the trial view (3,300 × 1,860 pixels), at most about
  67 MB at GpuView's largest size, 4,096 pixels a side. Worked out, not
  measured.

**A note that could go to nsh's makers.** A draft, not sent:

> **GpuView on macOS: about 40 frames a second on a 60 Hz screen
> (nsh-engine 0.8.1)**
>
> A GpuView that animates on a 60 Hz screen shows about 40 frames a
> second. The gaps between frames go 17, 33, 17, 33 ms. The GPU draws
> each frame in about 3 ms and encoding takes about 0.5 ms, and 20,000
> points give the same 40 as 2 million, so drawing isn't the limit.
>
> `shader_surfaces.rs` keeps `SLOTS = 3` IOSurfaces per view and skips
> the frame when none is free (idle and not `is_in_use()`). We counted
> where the surfaces were each time `render()` found none free. In 339
> of 342 such frames, one surface was the one just set as the layer's
> contents, and the other two were idle in the pool but still
> `is_in_use()`, held by the window server. That happened on 20 of
> every 60 display-link ticks, and each time the frame waited a tick.
>
> With `SLOTS = 4` and nothing else changed, the same view shows 59.5 to
> 60.0 frames a second over three runs of 4 to 6 s, with every gap
> 16.7 ms. Only 2 frames in about 1,050 ticks waited for a surface, as
> the animation started. With 3 surfaces it shows 39.7 to 40.1. Would
> you consider 4 surfaces on macOS, or adding one to the pool when every
> idle surface is still in use, up to a cap? It costs one surface per
> view, about 25 MB at 3,300 × 1,860 pixels.
>
> Measured on an Apple M1 Ultra, macOS 27.2.1, a 60 Hz display, release
> build, with a GpuView drawing up to 2 million instanced points.

### Step 2, colour by gene, built on 2026-12-23

What is settled is in `docs/decisions/editor-and-kernels.md`, "Cell map",
and the calls are in `docs/protocol.md`. Pictures:
[`../ui/cell-map/gene.html`](../ui/cell-map/gene.html). What differs from the
plan above, and what was measured:

- **One read at a time, and the picture stays until the next is whole.**
  `app/src/panes/side/cellmap/reads.rs` decides, without a window or a
  session, what is read next and which picture is due; it is tested with
  made-up orders of picks, runs, busy sessions and late answers. Values
  carry the hash of the positions they were read beside, and are shown
  only with those positions.
- **The last 20 genes** are those read since the last run. A run may have
  changed any of them, so after one they are read again when picked; the
  list of names stays. All kept values together take at most 320 MB.
- **The scale's ends.** A gene in fewer than one cell in a hundred has the
  same 1st and 99th percentile. Step 1's scale then painted every cell
  full teal; now it runs from the lowest to the highest value.
- **The scale's colours.** In OKLab's lightness the scale only ever moves
  away from the background, in both appearances, and each eighth of it is
  as clear a step, with all cones and without each kind (Machado, Oliveira
  and Fernandes 2009). The app's unit tests check it.
- **Names** sit on the cell nearest the median of a category's positions,
  or above the group where they would cover it (PBMC3k's 14 platelets).
- **Compared with the tools' own plots,** cell by cell, in Ark and in
  IRkernel: Seurat's `FeaturePlot` (default assay, another assay, split
  layers, a BPCells matrix on disk, 39 genes of PBMC3k), and scater and
  `logcounts` for a SingleCellExperiment (also an HDF5 matrix on disk).
- **AnnData,** with anndata 0.14.0 and 0.12.19 and scanpy 1.13.1, in a
  throwaway Python (Q1808): what the object holds (raw, X, layers, a view,
  a backed file by cells and by genes, names shared and by symbol), and
  `sc.pl.umap` cell by cell, 39 genes of PBMC3k among them, from raw and
  from the scaled X. These tests skip without `anndata`, `scanpy` and
  `ipykernel` in `SANDHILL_TEST_PYTHON`, as they do on GitHub.
- **anndata 0.14 was not recognised.** Its class says it is from `anndata`,
  no longer from `anndata._core.anndata`, so neither the map nor Variables
  knew such an object, since step 1. Fixed, with a test that needs no
  package. Its layers also list X, under no name; the map leaves that out.
- **Left as it is:** a gene is read again after every run unless the map
  has over 500,000 cells and the read took over a second. A slow matrix on
  disk with fewer cells is therefore read again each time, and holds the
  session while it is. The time alone could decide.

One gene, made-up cells, on this Mac (Apple M1 Ultra), R in Ark, with the time
until the daemon holds the values, and until they are in the app. The
matrices are in memory; one kept on disk was checked for its values, not
timed:

| Cells | Genes a cell | Seurat | SingleCellExperiment | AnnData by cells | AnnData by genes |
| ---: | ---: | --- | --- | --- | --- |
| 100,000 | 1,000 | 0.19 to 0.20 s, 0.26 to 0.27 s | 0.19 to 0.21 s, 0.26 to 0.30 s | 0.08 s, 0.15 s | 0.02 s, 0.08 s |
| 1,000,000 | 500 | 0.83 to 0.92 s, 1.5 to 1.6 s | 0.85 to 0.87 s, 1.5 s | 0.38 to 0.41 s, 1.1 s | 0.04 s, 0.7 s |
| 2,000,000 | 250 | 1.2 to 2.7 s, 2.7 to 5.1 s | 1.4 to 1.7 s, 3.2 to 4.0 s | 0.5 s, 1.8 s | 0.06 s, 1.4 s |

Zooming 2,000,000 made-up cells (`cellmap sweep`, release build, 60 Hz
screen; step 1 gave 58.7 to 59.4):

| Coloured by | Frames a second | Gaps: median, 95th, longest |
| --- | ---: | --- |
| A gene | 58.5, 59.5 | 16.7 ms, 17.7 to 18.2 ms, 33 to 34 ms |
| A gene, with names | 59.5, 59.9 | 16.7 ms, 18.1 to 18.5 ms, 33 to 35 ms |
| A category, with names | 59.3, 59.0 | 16.7 ms, 17.9 to 18.8 ms, 37 to 48 ms |
| A category | 57.7, 59.6 | 16.7 ms, 17.5 to 20.0 ms, 34 to 50 ms |

At that size a gene is on the map 0.28 s after it is picked the first time
(made up in the app, so without a session's time), 0.18 s when it is one of
the kept ones; for PBMC3k in a real R session, 45 to 67 ms and 5 ms, and
in a real Python session 35 to 43 ms the first time.
Panning and a real pinch were not measured; the sweep only zooms.

**For step 3.** The names under the pointer may be older than the object:
Copy Names and Send must read them again and check the positions' hash
first (over 500,000 cells, names are read once and kept until the positions
change). Hidden values are drawn see-through, not left out, so the lasso has
to pass over them itself.

### Step 3, picking cells, built on 2026-12-24

What is settled is in `docs/decisions/editor-and-kernels.md`, "Cell map",
and the calls are in `docs/protocol.md`. Pictures:
[`../ui/cell-map/pick.html`](../ui/cell-map/pick.html). What differs from the
plan above, and what was checked:

- **The lasso is exact.** `app/src/panes/side/cellmap/lasso.rs` decides
  each cell by the sign of an exact product, so a cell on the line is
  always in, whatever the zoom. A loop that crosses itself picks all it
  goes around, its middle too (the winding rule), as a hand drawing
  several rounds means.
- **What is copied is read then.** Names and positions are read together
  in one quiet call, and the positions' hash must be the map's. Names under
  the pointer may be older; they are never copied.
- **`cellmap_send`** reads the object again when Send is pressed, and runs
  the code only if the session is idle and took no run since that reading;
  this last check and the run are one step in the session's own queue. A
  run between showing the code and pressing Send does no harm unless it
  changed the cells. A file written for a Send that is then refused is
  removed.
- **More than the plan asked.** Names already used, reserved names, names
  that aren't valid; names that several cells share, that are missing or
  that have line breaks (cells then go by number, with a check in the
  code); a new file for each send.
- **Dimming.** The plan's dimming, a see-through dot, did not hold on a
  large map: thousands of them on each other were as strong as the picked
  ones. A cell that isn't picked now has a fifth of its colour mixed into
  the background, and is as opaque as before.
- **Two older faults, found by these checks and fixed.** A map could say
  "Waiting for the session" for good when the gene shown was picked again
  while a column waited (found by the property test at 20,000 cases). And
  when one map's object was removed, the maps beside it said they could
  not be read: IRkernel drops what waits behind an error.
- **Compared with counts made apart** (angles summed around each cell, with
  exact arithmetic on the line), names included, in numpy for AnnData and
  in R for Seurat and SingleCellExperiment, on PBMC3k's 2,638 cells: a
  star, a figure of eight, new then add then take away, boxes with sides
  and corners on cells, a zoomed and panned map, a map coloured by a gene,
  hidden groups, names cut so that many repeat. All the same. The list, the
  column and the object sent were compared in the session as well, and
  `rank_genes_groups` and `FindMarkers` ran on the column.
- **Seurat keeps its own order.** `seu[, rev(cells)]` gives the object's
  order back, so a pick rightly stays; a SingleCellExperiment is really
  reordered, and its pick is cleared.

2,000,000 made-up cells (PBMC3k's, repeated and scattered a little) in a
real session, release build, on this Mac (Apple M1 Ultra). Each time is one
run; the lasso's are the range over the loops drawn:

| | Python, AnnData | R (IRkernel), SingleCellExperiment |
| --- | --- | --- |
| The lasso, a box, from letting go to the count | 43 to 89 ms | 34 to 87 ms |
| The lasso, drawn by hand: 269, 709 and 1,949 corners | 81 to 87, 95 to 126, 126 to 135 ms | the same code |
| Copy Names, about 100,000 cells, until the text is ready | 0.49 s (103,446) | 3.6 s (89,066) |
| Copy Names, about 1,000,000 cells, until the text is ready | 0.48 s (1,141,589) | 4.2 s (912,372) |
| Send: until the popup is open | 0.45 to 0.51 s | 2.9 to 4.2 s |
| Send: until the code starts | 0.51 to 0.58 s | 2.7 to 4.2 s |
| The code itself, about 100,000: list, column, object | 0.01, 0.47, 0.07 s | 0.06, 0.43, 0.24 s |
| The code itself, about 1,000,000: list, column, object | 0.04, 0.47, 0.68 s | 0.30, 1.3, 0.78 s |
| The file, about 100,000 and 1,000,000 cells | 2.5 MB, 28 MB | 2.2 MB, 22 MB |

The time before the code goes into reading the object's 2,000,000 names and
positions again, not into the picked cells, so 100,000 and 1,000,000 take
the same. There is no limit on how many are copied or sent. The hand-drawn
loops were counted again in numpy as well, one of them three times around.
Not timed: Seurat and Ark at this size, and the clipboard itself with 28 MB,
which these checks never touch. Zooming with 1,256,947 of
them picked: 59.7 frames a second, gaps 16.7 ms (median), 17.7 ms (95th),
33.1 ms (longest). On PBMC3k the lasso takes 0.3 to 5 ms, copying 16 to
82 ms, and the popup opens in 17 to 93 ms.

Not checked: panning's frames, and a real trackpad's pinch.

**For step 4.** The check before Send (`fetch.rs`, `send()`; the daemon's
`cellmap_send`) runs any code only while the object still is what the map
shows, so Save as Figure can use it as it is. The map draws single
precision positions, a gene's cells with more on top, and a category's
cells in a shuffled order that only the app could make. Whether a saved
figure fades the cells that aren't picked is not settled. [All three under
"Step 4".]

### Step 4, Save as Figure, built on 2026-12-24

What is settled is in `docs/decisions/editor-and-kernels.md`, "Cell map",
and the call is in `docs/protocol.md` (`cellmap_send`). Pictures:
[`../ui/cell-map/figure.html`](../ui/cell-map/figure.html). What differs
from the plan above, and what was checked:

- **The code draws the dots itself**, with ggplot2 or matplotlib, not with
  `DimPlot`, `FeaturePlot`, `plotReducedDim` or `sc.pl.embedding`. Those
  have orders, sizes and scales of their own, and each version its own; the
  same view needs the map's.
- **One order for the map and the figure.** A category's cells go by
  `(i × 0.618…) mod 1`, which spreads them as a shuffle does and which R
  and Python write in one line. The map's own order changed to it.
- **Colours.** ggplot2 mixes the number scale's two ends as the map does,
  within one shade of 255. matplotlib mixes in sRGB, so it is given eight
  steps, which keep it within two.
- **ggrastr with ragg.** Its usual device, Cairo, draws a dark edge around
  each dot, which darkens a dense map. scattermore takes its place when
  ggrastr is missing; its dots shrink when the figure is saved smaller.
  Without either, dots stay shapes up to 100,000 cells, and above that the
  popup asks for one of the two.
- **`FetchData` leaves out cells** that a Seurat assay lacks, so its values
  are matched to the cells by name.
- **The values are checked too.** `cellmap_send` takes the hashes of the
  colouring and of the column whose names are on the map.
- **An older fault of the plot window, found here and fixed.** Ark shows a
  plot that takes a while as far as it is drawn, then puts the whole one in
  its place. The Console followed; `session_plots` kept the first, so the
  plot window, the @ menu and agents had a blank page for a plot made with
  ggrastr, and half of one drawn in steps. It now gives what the run left
  (a property test compares it with the Console's outputs).
- **The figure's own dots against the map's.** The dots ggplot2 and
  matplotlib hold after the run were compared with what the graphics card
  was given: how many, where, in what order, the colour of each and which
  are picked. In the real program on PBMC3k: AnnData by group, by a gene
  from `raw` and from `X`, by a number, zoomed with a hidden group, with
  names, with cells picked, with the object's own colours; Seurat by cell
  type, by a gene from `data` and from `counts`, zoomed with a hidden group
  and names, with cells picked; SingleCellExperiment by cell type, by a
  gene, with cells picked; Seurat again on Ark, by a gene, and by cell type
  with names. Then 100,000 and 2,000,000 cells from Python and R. Every
  place and order was the same; colours were the same for groups and at most
  3 shades of 255 apart for numbers (the map's own scale has 256 steps). The
  tests in `crates/daemon/tests/cell_map/figures.rs` do the same on Ark,
  IRkernel and Python with values and positions missing, a group without a
  name, genes that share a name, another assay, and names with quotes and
  dollar signs.

PBMC3k, and its cells repeated to 100,000 and 2,000,000, release build, on
this Mac (Apple M1 Ultra). One run each, or the range over the figures
above. The PDF is 7 × 5.5 inches at 300 dots an inch, saved in the plot
window:

| | 2,638 cells | 100,000 | 2,000,000 |
| --- | --- | --- | --- |
| Python: until the popup is open | 0.03 s | 0.06 s | 0.3 s |
| Python: from Draw until the code starts | 0.05 to 0.07 s | 0.12 s | 0.3 s |
| Python: the code itself | 0.1 s | 0.4 s | 5.7 s |
| Python: saving the PDF | 0.4 s, 0.21 MB | 1.0 s, 0.29 MB | 16 s, 0.40 MB |
| R: until the popup is open | 0.1 to 0.2 s | 0.13 s | 3.9 s |
| R: from Draw until the code starts | 0.1 to 0.3 s | 0.18 s | 2.7 s |
| R: the code itself | 0.3 to 0.7 s | 1.6 s | 11.6 s |
| R: saving the PDF | 0.3 s, 0.23 MB | 0.5 s, 0.31 MB | 4.4 s, 0.45 MB |

R is IRkernel with a Seurat object at 2,638 cells and a
SingleCellExperiment above. matplotlib draws the dots twice for a PDF whose
layout it works out itself, which is most of the 16 seconds.

**Not checked, of the whole map.** Panning's frames and a real trackpad's
pinch; 28 MB of names really on the clipboard; Seurat and Ark at 2,000,000
cells; how fast matrices kept on disk are read; a figure from a session on a
server; a figure saved as SVG or TIFF. GitHub's machines have no Seurat,
SingleCellExperiment or scanpy, so they skip the tests on real objects and
show them as passed. Names on the map are placed for the figure's usual
size: saved much smaller they can cover each other.

## Not checked for this plan

- **No builds and no runs.** App size, build time, check time, frame
  rates and memory are estimates. [2026-12-04: step 0 measured them; see
  "To confirm while building".]
- wgpu 29.0.4 was read, not compiled.
- Whether Seurat's `CellSelector` or `HoverLocator` open in Sandhill's
  Viewer.
- Whether cellxgene installs beside OmicVerse 2.4.3, and how well it is
  kept up. Its README carries no notice either way; its package page
  couldn't be read.
- How many points plotly handles before it slows. The table's remark is
  my judgement.

## Not in this plan

- Jupyter widgets in general.
- Maps under notebook cells or Quarto chunks.
- 3-D maps, and spatial data (cells at their place in a tissue image).
- Two maps side by side that move together, such as one per condition.
- Naming a group of picked cells by hand. It follows step 3 easily.
- Windows and Linux. The Ubuntu app is on hold; there wgpu would use
  Vulkan.
- Other species in tests: human data only; Juanjose tests mouse himself.

## Sources

- nsh #3223: <https://github.com/longbridge/nsh/pull/3223>
- cellxgene: <https://github.com/chanzuckerberg/cellxgene>
- jupyter-scatter: <https://github.com/flekschas/jscatter>
- Seurat's interactive plotting:
  <https://satijalab.org/seurat/articles/visualization_vignette>
- The earlier advice: "What nsh 0.8 makes possible", item 5 (2026-12-04).
