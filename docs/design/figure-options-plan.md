# Figure options in the Guides

Plan for letting people change how the figures of the Bulk RNA-seq and
Bulk ATAC-seq Guides (both in R) look: the colours, how many genes are
labelled and which, the text size, the axes and the titles. Written on
2026-12-06; Juanjose answered Q831–Q835 on 2026-12-07, each with the
recommended choice (below), and approved the plan the same day (question
864), to be built now, in phases (section 8). Its settled decisions
(section 7) were written into `docs/decisions/` that day. Once the first
build was shown, Juanjose answered Q873–Q877, Q879, Q886 and Q887 the
same day (below).

Changed on 2026-12-15 after Juanjose's words (typing lost the keyboard,
and Keep brought the page to its top): Options… is a dialog over the
window, a change draws nothing until Preview or Keep, and the page stays
where it was scrolled; the rule is in `docs/decisions/window.md`, the
pictures in `ui/figure-options/dialog.html`. The same day (Q1378) the
other figures with Options… of their own (Western blot's blot for a
figure, the image Guide's SuperPlots, Statistics and graphs) opened the
same dialog: `ui/figure-options/other-dialogs.html`. Where this plan says "a panel
that takes the place of the step's figures" or "drawn again as they
change", that is history.

Drawings, light and dark:
[`ui/figure-options/figure-options-page.html`](ui/figure-options/figure-options-page.html).
Their figures are drawn in R from made-up human data: today's pictures by
Sandhill's own `quick.R`, the ones with options by PubOmixR 0.2.0's
`vizVolcano()` and by copies of `quick.R`'s MA plot and heatmap code with
the new colours (the 16-point text imitates the missing `base_size` by
enlarging PubOmixR's own text). The page still shows every choice as it
was asked, and calls the plot window by its old name, the zoom window;
where it differs from this plan, this plan wins.

## What Juanjose asked (2026-12-06)

> guided 分析里面的图能否定制，比如火山图用什么颜色，标注多少个基因等等

Can the figures in the guided analyses be changed: for example which
colours the volcano plot uses, how many genes are labelled, and so on?
He chose to have this plan written once the Report step's slides were
built (question 817); they are built (`report-slides-plan.md`).

## Juanjose's answers (2026-12-07)

- **Q831:** a figure's options open in the step, in place of the step's
  figures and its "What to look at" column.
- **Q832:** one set of colours for the whole project; everything else is
  each figure's own.
- **Q833:** Sandhill's red and blue and D3's group colours stay the
  default; Colour-blind safe is offered, with a warning when two colours
  a figure uses look alike to colour-blind readers.
- **Q834:** PubOmixR 0.3.0 adds a text size for the whole figure
  (`base_size`) to the volcano and the pathway plots, and colours to the
  pathway plots.
- **Q835:** for a paper, the plot window's Save draws a Guide figure again
  at any size and format; the options have no size of their own.
- **Question 864:** the plan is approved: "批准，现在开始做" (approved, start
  now).

## Juanjose's answers after the first build (2026-12-07)

- **Q873:** Sandhill's own colours never show the colour-blind warning.
  It shows only when colours picked by hand under Your own look alike;
  Colour-blind safe stays. As built, a pair of colours warns only when
  at least one of them is neither Sandhill's nor the colour-blind safe
  colour for its place, so Sandhill's light red against grey and the D3
  group colours stay quiet (section 5).
- **Q874:** the plot window's Save draws every figure of the two Guides
  again in R at the size picked, not only those with options: Read
  quality, the two countings compared, Nearby genes and Motifs included
  (section 8, phase 4).
- **Q875:** PubOmixR 0.3.0 is on its `main` on GitHub (commit
  `44f1a001d617df233f059cff9b498b7e0af682b2`), and Sandhill's pin moved
  to it (`PUBOMIXR` and `PUBOMIXR_VERSION` in
  `crates/daemon/src/quick/setup.rs`).
- **Q876:** a bug found while building: reopening a project after Write
  the Report read the Report's `methods.txt`, at the project's top, as a
  table and said "methods.txt: Could not read the table". A guided
  analysis now leaves its own files there (its sheet of reads and
  `methods.txt`) out of the tables it reads.
- **Q877:** Read quality's bars size their bottom margin to the longest
  sample name instead of a fixed 7.5 lines, never less than a quarter of
  the picture's height (so the step's own 8 by 6 inch picture is
  unchanged for ordinary names) nor more than half of it. On a 7 by 3
  inch page the frame grows from a third of the height to 58%. It
  applies to the quick count's and the full pipeline's Read quality, in
  the step and in Save for a paper.
- **Q879:** three follow-ups to Q877. ATAC-seq's Read quality bars
  (usable fragments, fragments in consensus regions) take the same
  bottom margin; on their 8 by 6 inch step picture the floor raises it
  from about 1.08 in to 1.5 in for ordinary names, and on 7 by 3 inches
  their frame grows from 45% to 56% of the height. Q879 named all four
  of ATAC-seq's figures; its two line figures (fragment sizes, signal
  around gene starts) were left as they were, waiting for Juanjose's
  word: they have no sample names, so the rule would only add its floor,
  raising their step pictures' bottom from 0.9 in to 1.5 in of blank
  space, and on 7 by 3 inches give less room (0.75 in) than their axis
  numbers and title have now. In every Read quality bar figure the right
  margin leaves room for the last slanted names. The full pipeline's
  read pairs no longer lose their bars when every aligned share is a
  whole number (R read them as integers and the product overflowed).
- **Q886:** ATAC-seq's two line charts (fragment sizes, signal around
  gene starts) stay as they are, with no quarter floor.
- **Q887:** ATAC-seq's two bar charts drop the quarter floor: the room
  under them holds the longest sample name alone, still at most half the
  page; RNA-seq keeps its rule. For ordinary names (Vehicle_1 to DHT_3)
  the bottom is 0.67 in on any page: on the step's 8 by 6 inch picture
  the bars get 79% of the height (66% with Q879's floor, 73% before
  Q879), and on 7 by 3 inches 59% (56% with the floor, 45% before).

## Today, before this plan

- **Each figure is drawn once, by Sandhill's own R code, and saved.** A
  step draws its figures with `crates/daemon/assets/quick/quick.R` in the
  project's R session and saves each as a PNG in `results/figures/`, 8 × 6
  inches at 200 dpi (the heatmap of changed genes taller, the pathway dot
  plot 14 × 7). The step records what it drew in
  `.sandhill/analysis.json`: each request (`{action: "plot", plot, table,
  settings}`) and each picture (`{file, label, plot, table}`).
- **Nothing about a figure's look can be changed in the Guide.** The look
  is PubOmixR's, Juanjose's package, by a settled decision: 13-point text,
  red `#E41A1C` for higher, blue `#1F78B4` for lower, their light shades,
  grey for the rest, and ggsci's D3 colours for groups.
- **The volcano is PubOmixR's `vizVolcano()`.** Sandhill passes the
  cutoffs, `top_n_labels = 10`, the two group names (`title_up`,
  `title_down`), the axis name "log2 fold change", no title, and the
  average expression (`baseMean`) when the table has one.
  - `vizVolcano()` already takes most of what people change: its five
    colours (`col_up_high`, `col_up_low`, `col_down_high`, `col_down_low`,
    `col_ns`), `top_n_labels`, `label_genes`, `label_size`, `point_size`,
    `xlim`, `ylim`, `title`, `title_up`, `title_down` and `title_wrap`.
  - `top_n_labels` counts **on each side**: 10 labels up to 20 genes, the 10
    most significant higher and the 10 most significant lower.
  - `label_size` is 4 in the code (its help page says 3).
  - It has **no text size for the whole figure**. Inside PubOmixR the axis
    text is 13 points, the group names 15.6 points and the counts 12.8
    points, all fixed.
  - **`point_size` does nothing when the table has an average.** The dots
    are then sized by average expression (0.15 to 3), and Sandhill passes
    the average for DESeq2's results, so for most volcanoes.
- **The pathway plots are PubOmixR's `vizEnrichment()`.** It takes the
  number of terms (`showCategory`), where term names wrap (`label_wrap`),
  the titles and, for GSEA, the sets labelled; its colours and text sizes
  are fixed inside PubOmixR.
- **The other figures are Sandhill's own code** in `quick.R` (ggplot2 and
  pheatmap): the MA plot, the heatmap of changed genes, PCA, library
  sizes, count distribution and sample correlation. Any option there is
  Sandhill's to add.
- **A click on a figure opens it in the plot window** (the zoom window
  until the Plots pane went, 2026-12-07), **shown and saved as drawn.**
  No R session is behind it there, so its Save can't draw it again at
  another size (`open_guide_figure` in `app/src/guide/figures.rs` opens it
  with `open_saved_png`).
- **Changing the cutoffs already redraws figures without analysing
  again.** Find changed genes' Change… edits the recorded plot requests,
  draws the volcano, MA plot and heatmap again, and marks Pathways and the
  Report out of date (`recut` in `app/src/quick/guided/mod.rs`). Figure
  options take the same path for one figure.

## 1. Which figures get options, and which options

The rule: options go where people really change something for a paper or
a grant, and only on figures Sandhill draws from a saved table with its
own plot code (the figures recorded with a `plot`).

### The volcano, first

| Option | Choices | Sandhill's | Handed to R as |
|---|---|---|---|
| Colours | the project's (section 5) | red and blue | `col_up_high` … `col_ns` |
| Genes beyond the fold-change cutoff | None, 5, 10, 15, 20 or 30 on each side, ranked by adjusted p-value among genes passing both cutoffs (2026-12-15) | 10 | `top_n_labels`, `label_beyond_threshold = TRUE` |
| Also label | gene names typed, commas between | none | `label_genes` |
| Text size | 10 to 24 points | 13 | `base_size` (PubOmixR 0.3.0, Q834) and `label_size` = 4 × size ÷ 13 |
| Dots | By average expression; Small, Medium or Large | by average expression when the table has one, else Medium | the average left in or out; `point_size` 0.8, 1.2 or 2 |
| Fold change axis | Automatic, or up to ± a number | Automatic, the same both sides | `xlim = c(-x, x)` |
| Significance axis | Automatic, or up to a number | Automatic | `ylim = c(0, y)` |
| Group names above | the two names, as typed | the groups' names | `title_up`, `title_down` |
| Title | none, or typed | none | `title` |

- **Also label** finds each name as Gene by group finds a gene today: its
  symbol or its ID as written, then ignoring capitals. A name that isn't
  in the table is listed under the box ("Not in this table: KLK33"), never
  dropped without a word. A named gene that didn't change is labelled
  too, in dark grey.
- **In ATAC-seq** the labels are the nearest genes: each gene labelled
  once, at its most significant changed region, and never an unchanged
  region (Juanjose, 2026-12-06, question 829; built). The row reads
  "Regions labelled". A typed gene labels its most significant changed
  region; one with no changed region is listed under the box ("No changed
  region: KLK33") instead of labelling an unchanged one.
- **Axis limits** draw the dots beyond them at the edge (`vizVolcano()`'s
  rule), and the panel says so under the box.
- **Several comparisons:** each comparison's volcano has its own options.
  With two or more, a tick "The same for every comparison's volcano"
  copies them to the others when kept, so a paper's volcanoes can share
  their axes.

### Sandhill's own figures, second

| Figure | Options |
|---|---|
| MA plot | Colours (the project's), Text size, Dots (Small, Medium as today, Large), Fold change axis |
| Heatmap of changed genes | Genes shown (10, 25 or 50 on each side; 50 today), Gene names (shown as today, or hidden), Text size, Title; colours from the project |
| PCA | Group colours (the project's), Sample names (shown as today, or hidden), Dots (Medium as today, Large), Text size, Title |
| Library sizes, Count distribution | Text size; group colours from the project |
| Sample correlation | Text size; its scale and group colours from the project |

- The MA plot gets no labels: it shows where changes fall along
  expression, and naming genes is the volcano's job.

### Pathways, third

These need PubOmixR 0.3.0, which takes their colours and a text size
(Q834, phase 0).

| Figure | Options |
|---|---|
| Dot plot | Terms on each side (5, 10, 15 or 20; 10 today), Term names wrap at (30, 40 or 50 letters; 40 today), Panel titles, Text size, Colours |
| Bar plot | Terms on each side, Text size, Colours |
| GSEA volcano | Sets labelled on each side, Also label sets by name, Text size, Colours |
| GSEA ridge and bar plots | Sets on each side, Text size, Colours |

### Left out, and why

- **Fonts.** R's plain font (Helvetica on a Mac, Arial-like elsewhere) is
  what journals ask for. Any other font must be installed where R runs,
  so a font that works on the Mac can fail on a server.
- **Cutoffs.** The adjusted p and fold change decide what counts as
  changed, the counts, Pathways and the methods, not only the picture.
  They stay under Find changed genes' Change….
- **Dot shapes, transparency, line widths, the frame, legends and axis
  wording.** Rarely changed for a paper, and each would add a row. The
  figure's script is plain R for anyone who needs them, and
  `vizVolcano()` takes more arguments than Sandhill offers.
- **Another house style** (grid lines, dark backgrounds, other themes).
  The look is settled as PubOmixR's.
- **Read quality's figures** (RNA-seq's and ATAC-seq's) **and the two
  countings compared.** They are quality checks drawn by their own base-R
  files and rarely go in a paper. Their scripts stay for anyone who wants
  to change them. The plot window's Save still draws them again at a
  paper's size from what their steps measured (Q874).
- **Nearby genes and Motifs.** Their figures come out of the step's
  analysis, so drawing them again means running it again (seconds for
  Nearby genes, minutes for Motifs), and the motif heatmap is monaLisa's
  own drawing. The plot window's Save does run it again, with its files
  written aside, to draw them at a paper's size (Q874).
- **The single-cell, immunofluorescence and Python Guides, and Explore a
  Table's Make Plots.** Make Plots shares the templates, so it can offer
  the same options later with its own plan; these Guides' figures are
  drawn by other code.
- **A size for the paper inside the options.** The plot window's Save
  draws a Guide figure again at the size, resolution and format a journal
  asks for (Q835, phase 4), so the options stay about the look.

## 2. Where the options are on screen

Drawn from `app/src/quick/guided/view.rs` (`changed_results`,
`plot_grid`, `thumbnail`) and `app/src/guide/figures.rs`.

- **Options… under each figure that has options.** The line under a
  thumbnail holds its name, as today, and a small Options… button
  (Sandhill's Button). In Chinese, 图的选项. Figures without options
  (Read quality, Nearby genes, Motifs) have no button. A click on the
  picture still opens the plot window.
- **Options… opens the figure's options in the step** (Q831), in place of
  the step's figures and its "What to look at" column:
  - A title line: "Volcano options · R1881 vs Vehicle", with "Redrawing…"
    at its right while R draws.
  - The figure on the left, as large as fits (about 470 points wide at
    the window's first size), drawn at its real size and scaled down.
  - The options on the right in a 280-point column, in groups: Colours,
    Labels, Text and dots, Axes, Titles. Menus are Sandhill's dropdowns;
    a colour is a swatch with its menu of named colours, as the channel
    colours of immunofluorescence are
    (`app/src/quick/guided/images/view/channels.rs`).
  - At the bottom: Reset to Sandhill's on the left; Cancel and Keep on the
    right, Keep the primary button.
- **A change redraws the figure by itself.** Half a second after the last
  change (or a pause in typing), the project's R session draws the figure
  again with the new options into `.sandhill/figure-preview/`. Only the
  newest options are drawn; a draw still running is replaced. The step's
  own picture doesn't change yet.
  - The preview is drawn only into its file, never live as well (as
    `run_request` in `quick.R` draws a step's volcano today), so trying
    options adds no plots to the Console or to the session's plots that
    the plot window steps through.
  - While a step runs, R is busy: the panel says "Waiting for R…" and
    draws when R is free.
  - If the options leave nothing to draw, or the draw fails, the last
    picture stays and one line under it says why, as a skipped figure
    does today.
- **Keep** makes the drawn picture the figure's own:
  - it moves the preview into `results/figures/` under the figure's
    name, which depends only on the comparison, so the report and slides
    find it where they did;
  - it records the options in the step's request for that figure (section
    3) and refreshes the thumbnail;
  - it marks the Report out of date, as changing the cutoffs does ("Out of
    date: run it again");
  - when the project's colours changed, it says so above the buttons
    ("Keep also draws the MA plot and the heatmap again in these colours")
    and draws them, with the step's footer saying "Drawing the figures
    again: 2 of 3…".
- **Cancel** (or Escape) closes the panel and changes nothing.
- **Reset to Sandhill's** puts every option of this figure back to
  Sandhill's and draws it again; Keep saves that, Cancel forgets it. The
  project's colours have their own reset: "Sandhill's red and blue" in
  the Colours menu.
- **A figure with its own options** says so under its name, in a small
  muted line: "Your options".
- **The result tiles** (Higher, Lower) take the project's colours, as
  they take the volcano's colours today.
- **One panel at a time:** while one is open, the other Options… buttons
  are dimmed.

## 3. Where the choices are kept

- **In the Guide's record,** `.sandhill/analysis.json`, saved with the
  project like the rest of the Guide; it goes wherever the project folder
  goes, and into Git with it.
- **Each figure's options are in its own recorded request,** as new
  settings: `settings.figure` (the options) and `settings.colours` (the
  colours it was drawn with). What is recorded is exactly what was drawn.
- **The project's colours** are in the record's new `figure_colours`: the
  scheme, the colours for higher, lower and not changed, and one colour
  per group.
- **Reopening the project** keeps them: the record is read back as it was.
- **Running a step again keeps them.** A step that runs again (Change…,
  Leave Out a Sample, another method) builds its plot requests fresh. Before
  they go to R, Sandhill copies each figure's options from the earlier
  request **for the same kind of figure and the same comparison**, never by
  the table's name, which holds the method (`…_deseq2_…`), so moving from
  DESeq2 to edgeR keeps them.
  - Changing the cutoffs keeps them too: it edits the recorded requests.
  - A comparison that is removed takes its figures' options with it.
  - Typed gene names the new results lack are listed under Also label.
- **Keeping one figure replaces one request and one picture.** Today a
  step's plots are put back all at once (`guided_plots_into` and
  `put_plots`), which drops every plot request, replaces the figures and,
  in Find changed genes, rewrites the counts per comparison. Keep needs its
  own way that replaces only that figure's request and picture and leaves
  the step's other figures, counts and sentence alone, then asks the
  thumbnails to read the file again (`Figures::invalidate`).

## 4. The report, the slides and the scripts

- **The report and the slides need nothing new.** They place each
  figure's saved picture, and after Keep that is the one drawn with the
  options. Until the report is written again, its step says "Out of date:
  run it again"; writing it takes seconds.
- **Captions and methods don't change.** How a figure looks isn't a
  method.
- **Each figure's script carries the same options, as plain named
  arguments.** The script writer (`figure_script` in
  `crates/daemon/src/quick/report_bulk.rs`) already writes every recorded
  setting by name. Two changes:
  - It skips settings that are empty, false or missing today; the figure
    options are always written, with their values, even when they are
    Sandhill's, so a reader sees every knob.
  - The options recorded together under `settings.figure` and
    `settings.colours` are written one by one, as top-level arguments and
    R vectors (`c("KLK3", "AR")`), under one comment line;
    `sandhill_settings()` in `sandhill-figures.R` gathers them back. Names
    that differ from the record's go in both `script_name` (in
    `report_bulk.rs`) and `sandhill_names` (in `sandhill-figures.R`).

```r
volcano_plot(
  table = "results/lncap_counts_deseq2_R1881_vs_Vehicle.csv",
  ids = "gene_id",
  fold_change = "log2FoldChange",
  adjusted_p = "padj",
  …
  # How it looks (Options… in the Guide). Change these and run again.
  colours = c(higher = "#D55E00", higher_light = "#E8A673", lower = "#0072B2",
              lower_light = "#73B1D5", unchanged = "grey70"),
  labelled = 5,                             # genes labelled on each side
  label_genes = c("TMPRSS2", "AR", "MYC"),  # also labelled, by name
  text_size = 16,                           # points
  dots = "by average",                      # or "small", "medium", "large"
  fold_change_limit = NULL,                 # NULL: automatic, the same both sides
  significance_limit = NULL,                # NULL: automatic
  group_titles = c("R1881 10 nM", "Vehicle"),
  title = NULL,                             # NULL: no title
  file = "results/redrawn/02-volcano-r1881-vs-vehicle.png"
)
```

- **All five colours are written,** light shades included, so the script
  draws exactly what the Guide drew whichever scheme made them.
- **`00-whole-analysis.R`** replays the recorded requests, so it draws with
  the same options.
- **`scripts/README.txt`** says which arguments change the look.

## 5. The project's colours, and colour-blind readers

- **Colours are the project's, everything else is the figure's** (Q832).
  One set of colours serves every figure of the project: higher, lower and
  not changed (with the volcano's light shades and the heatmap's scale
  made from them), and one colour per group. A paper's volcano, MA plot,
  heatmap and pathway plots then always agree, and a group keeps its
  colour from the PCA to the heatmap's band.
- **The Colours group** shows in every figure's options, with "For every
  figure in this project" under its heading, and a menu of three:
  - **Sandhill's red and blue** uses PubOmixR's change colours and group
    palette. Since 2026-12-08, up to ten groups use ggsci's NPG
    (`pal_npg("nrc")`) in order: `#E64B35`, `#4DBBD5`, `#00A087`,
    `#3C5488`, `#F39B7F`, `#8491B4`, `#91D1C2`, `#DC0000`,
    `#7E6148`, `#B09C85`. Past ten, D3 category20 supplies the first
    twenty colours, with Dark 3 colours added past twenty.
  - **Colour-blind safe**: Okabe and Ito's colours (2008), which journals
    point to: vermillion `#D55E00` for higher, blue `#0072B2` for lower,
    their light shades `#E8A673` and `#73B1D5`, grey for the rest; groups
    in the order blue, vermillion, bluish green, orange, reddish purple,
    sky blue, yellow, black.
  - **Your own**: each swatch opens a menu of named colours (Sandhill's and
    the NPG and D3 group colours, the colour-blind safe ones, black and
    greys), with Other Colour… for a
    code such as `#7B3294`. The light shades are each colour mixed with 45%
    white.
- **How the colours hold up.** Measured with Machado, Oliveira and
  Fernandes' (2009) model of colour blindness at full strength, as the
  CIEDE2000 distance between two colours (as a rule of thumb, under about
  10 they are hard to tell apart as small dots):

| Pair | Most readers | Protan | Deutan |
|---|---|---|---|
| Sandhill's red against blue | 50 | 46 | 54 |
| Sandhill's light red against grey | 23 | **8** | 14 |
| D3 orange (group 2) against green (group 3) | 55 | **1.3** | 15 |
| D3 green (group 3) against red (group 4) | 72 | 25 | **4.6** |
| Okabe–Ito, any two of the first eight groups | 21.7 or more | 12.2 or more | 11.6 or more |
| Colour-blind safe light shades against grey | 22 / 18 | 19 / 15 | 21 / 17 |

  - Sandhill's red and blue already hold up. The weak point of the change
    colours is the light red (changed, but by less than the fold-change
    cutoff), which looks grey to protan readers.
  - The D3 group colours fail from the third group on: orange and green
    become one colour for protan readers. Most bulk designs have two
    groups (blue and orange, 52 apart), so the gain is real but narrow.
  - **Q833's original defaults** were Sandhill's red and blue and the D3
    group colours. The NPG palette for up to ten groups was approved on
    2026-12-08. Colour-blind safe remains available in the Colours menu.
- **A warning when it matters.** When two colours one figure uses come
  closer than 10 for protan or deutan readers, a line under Colours says
  "Orange and green look alike to some colour-blind readers" with Use
  Colour-Blind Safe. Sandhill works this out itself from the colours; no
  R is needed. Only colours picked under Your own warn (Q873): Sandhill's
  red and blue and the colour-blind safe ones never do, and a pair warns
  only when one of its colours was picked by hand.

## 6. Old projects, and figures saved before options

- **Nothing changes until someone keeps a change.** A recorded request
  with no options is drawn with Sandhill's choices, as today; a record
  with no `figure_colours` uses Sandhill's red and blue.
- **Figures drawn by an older Sandhill:** the panel's first picture is
  drawn with today's code, so it can differ a little from the saved one
  (for example one drawn before the PubOmixR look of 2026-11-26). Cancel
  leaves the old picture; Keep replaces it.
- **Reports already written** stay as they are; writing the report again
  places the current pictures.
- **An older Sandhill** that saves the Guide's record drops the options it
  doesn't know and keeps the pictures. A newer Sandhill opening the
  project afterwards draws with Sandhill's choices until someone keeps
  options again.

## 7. The settled decisions this changes

Written into `docs/decisions/` on 2026-12-07, when Juanjose approved the
plan (question 864), with his answers to Q831–Q835. Each line is quoted
as it stood, then as it reads now. `window.md` and `editor-and-kernels.md`
changed. After the first build, Q873 changed the colour-blind warning in
`window.md`, Q874 the Guide figure's Save in `editor-and-kernels.md`, and
Q875 and Q876 were added to `window.md`; each of those lines names its
question.

1. **window.md, a finished step's figures.**
   > … a finished step shows number tiles, thumbnails of its plots saved
   > in `results/figures/` (a click opens the plot's zoom window, Juanjose,
   > 2026-11-23), and its tables.

   Now followed by: In the Bulk RNA-seq and ATAC-seq Guides, each figure
   Sandhill draws from a saved table has Options… under its thumbnail:
   its colours, labels, text size, axes and titles, in a panel that takes
   the place of the step's figures, the figure drawn again as they change;
   Keep saves them with the figure, Cancel forgets them, and Reset to
   Sandhill's brings back Sandhill's. They are kept with the project, also
   when the step runs again (Juanjose, 2026-12-07, question 864, with
   question 831; `docs/design/figure-options-plan.md`).

2. **window.md, the shared look.**
   > Explore and guided analyses get their shared theme and colours from the pinned
   > PubOmixR package. Each figure keeps its own labels, limits and layout.
   > (Juanjose, 2026-11-26)

   Now followed by: These are Sandhill's choices; in the Bulk RNA-seq and
   ATAC-seq Guides each figure's options can change its labels, limits,
   titles and text size, and the project's colours its colours (Juanjose,
   2026-12-07, question 864, with question 832).

3. **window.md, the plot style.**
   > Explore's plot style (Juanjose, 2026-11-19): Sandhill's own plots take the
   > look of PubOmixR, Juanjose's package (public on GitHub since 2026-11-21):
   > `theme_classic` at 13 pt, a thin black frame, black axis text, no grid;
   > up red `#E41A1C`, down blue `#1F78B4`, their light shades, grey for the
   > rest; dashed grey cutoff lines with bold counts; enrichment dots outlined
   > in black, red to white, on banded rows. Groups and other categories take
   > ggsci's D3 colours (Juanjose, 2026-11-21): category10, category20 past ten.

   Now followed by: These are the defaults (Juanjose, 2026-12-07, question
   864, with question 833). In the Bulk RNA-seq and ATAC-seq Guides each
   figure's options can change its text size from 13 points, and the
   project can choose Colour-blind safe colours (Okabe and Ito's) or its
   own for every figure; when two colours a figure uses look alike to
   colour-blind readers, its options say so and offer the safe ones.
   Explore's Make Plots keeps the defaults.

4. **window.md, the volcano.**
   > The volcano's log2 fold-change limits are symmetric by default, and each
   > group name is centred above its shaded high-change region (Juanjose, 2026-11-23),
   > alone, without "Higher in", and wrapped onto more lines when it is too
   > long for its region (Juanjose, 2026-11-23).

   Now followed by: In a Guide, the volcano's options can set its limits
   and the names shown above it, and how many genes are labelled (10 on
   each side by default) and which (Juanjose, 2026-12-07, question 864).

5. **window.md, the heatmap of changed genes.**
   > Find changed genes also draws, per comparison, a heatmap of the 50 most
   > significant genes up and the 50 down (row z-scores of the normalized
   > expression, samples grouped by condition, PubOmixR's blue to red), saved
   > beside the volcano and MA plots and in the report (Juanjose, 2026-11-23).

   Now followed by: Its options show 10, 25 or 50 on each side, with or
   without the gene names, and its colours are the project's (Juanjose,
   2026-12-07, question 864).

6. **window.md, the sample correlation heatmap's colours** (two places).
   > Quality check also shows
   > each sample's count distribution; the sample correlation heatmap uses
   > PubOmixR's blue-to-red map; Add Gene Symbols puts gene_symbol first
   > (Juanjose, 2026-11-23).

   Now: … the sample correlation heatmap uses the project's colours,
   PubOmixR's blue-to-red map unless the project chose others (Juanjose,
   2026-12-07, question 864); Add Gene Symbols puts gene_symbol first
   (Juanjose, 2026-11-23).

   > The sample correlation heatmap's scale runs from the lowest correlation
   > (down to the next 0.05) to 1 when all are above 0, in PubOmixR's blue to
   > red (Juanjose, 2026-11-23; it was white to red); a
   > negative one brings back the -1 to 1 scale.

   Now: … in PubOmixR's blue to red (Juanjose, 2026-11-23; it was white to
   red), or in the project's colours when it chose others (Juanjose,
   2026-12-07, question 864); a negative one brings back the -1 to 1
   scale. This second place was found when the decisions were written;
   section 1 already gives the correlation's scale the project's colours.

7. **window.md, the Report.**
   > Each figure's
   > script is a named call to a drawing function in
   > scripts/sandhill-figures.R; every figure in the deck has one, RNA-seq's
   > Read quality and the two countings included (question 829).

   Now followed by: A Guide figure's options go into its script as named
   arguments, written even when they are Sandhill's, and keeping a figure
   with new options puts the Report out of date (Juanjose, 2026-12-07,
   question 864).

8. **window.md, skipped figures.**
   > When the data can't support one of a step's figures (a heatmap, volcano
   > or MA plot, PCA, correlation or pathway plot), the step keeps its result
   > and says in one line which figure was skipped and why, never an error
   > (Juanjose, 2026-11-27, approving the wording).

   Now followed by: Options that leave nothing to draw do the same in the
   options panel, and the figure keeps its picture (Juanjose, 2026-12-07,
   question 864).

9. **editor-and-kernels.md, Plots: saving a Guide figure.**
   > a picture with no session behind it is shown and saved as drawn.

   Now: a picture with no session behind it is shown and saved as drawn,
   except a Guide figure's Save (below).

   > - The plot window shows a plot as its session drew it unless Redraw
   >   preview is ticked; Save draws it again at the size picked there
   >   (Juanjose, 2026-12-04: the Plots pane's As drawn, which went with the
   >   pane on 2026-12-07, question 847).

   Now followed by: A figure from a Bulk RNA-seq or ATAC-seq Guide step
   shows as the step saved it, and its Save draws it again with the step's
   code and the figure's options in the project's R session, at the size,
   resolution and format picked (PNG, SVG or PDF) (Juanjose, 2026-12-07,
   question 864, with question 835; `docs/design/figure-options-plan.md`).

Unchanged: `look.md`, `agents.md` and `files.md`, and the ATAC-seq
volcano's labels (each gene once, never at an unchanged region, question
829), which typed genes follow too.

## 8. What to build, in phases

Sizes are rough lines of code, tests included. Each phase is committed as
it is done and checked with `cargo fmt`, `cargo clippy --workspace
--all-targets -- -D warnings` and `cargo test --workspace`, and inside
`app/` with its own three. Tests with R use made-up human data and skip
with a message when R or PubOmixR is missing. No Mac app is built unless
Juanjose asks.

**Phase 0, PubOmixR 0.3.0 (Juanjose's package, Q834).** About 150 lines.
- `vizVolcano()` and `vizEnrichment()` take `base_size` (13), which sizes
  every text of the figure together: axis numbers and names, the group
  names (× 1.2), the counts and, unless given, the labels.
- `vizEnrichment()` takes `col_up`, `col_down` and `col_ns`.
- **Checked by:** the package's tests; the pictures at the defaults
  identical to 0.2.0's on the same device; `R CMD check`. Juanjose pushes
  PubOmixR, then Sandhill moves its pin (`PUBOMIXR` in
  `crates/daemon/src/quick/setup.rs`): done on 2026-12-07 (Q875).

**Phase 1, the volcano and the change colours.** About 1,700 lines.
- `crates/proto`: the options (`QuickFigure`) in `QuickSettings.figure`,
  the colours in `QuickSettings.colours`, and the record's
  `figure_colours` (about 120).
- `quick.R`: the volcano hands the options to `vizVolcano()`, finds typed
  names as Gene by group does and returns the ones it couldn't find; the
  MA plot and the heatmap's scale take the change colours (about 120).
- The daemon: drawing a preview into `.sandhill/figure-preview/` (its
  place decided by the daemon, as `figure_target` does), and Keep, which
  moves it into `results/figures/`, replaces that one request and figure
  in the record and marks the Report out of date (about 300).
- The app: Options… under the thumbnails, the panel and its controls, the
  half-second redraw, carrying options over when a step runs again (by
  kind of figure and comparison), the Colours group (its three choices,
  swatches, Other Colour… and the colour-blind line), drawing Find changed
  genes' other figures again when the colours change, and the result
  tiles' colours (about 850).
- The scripts: options always written, with their comment;
  `sandhill-figures.R` passes them on (about 100).
- **Checked by:**
  - Unit tests: options to settings and back; carried over when the
    method changes; Keep replacing one figure and keeping the others, the
    counts and the sentence.
  - Property tests (proptest) for the two new parsers: any text typed in
    Also label gives a list of trimmed, non-empty names, and any typed
    colour is either read as one colour or refused, never half-read.
  - A test that the colour-blind safe choice keeps every pair it uses 10
    or more apart for protan and deutan readers, and that the warning
    shows for D3's orange and green.
  - A real-R test on a made-up human table: the volcano drawn with each
    option; its label layer holds exactly the asked genes and the right
    number on each side; its colours, axes and picture size are as
    asked; an unknown name comes back.
  - The script of a kept figure parses in R and draws the same picture
    into `results/redrawn/`; a case in `tests/fixtures/` with options.
  - The app's tests by test id: Options… opens the panel, Cancel leaves
    the file untouched, Keep changes the thumbnail and puts the Report
    out of date.

**Phase 2, Sandhill's other figures and the group colours.** About 900
lines.
- `quick.R`: the MA plot, the heatmap, PCA, library sizes, count
  distribution and sample correlation take their own options, and every
  figure that shows groups takes the project's group colours (about 150).
- The app: those figures' options, the group colours in the Colours group,
  and drawing every figure that has options again when the colours change
  (about 500).
- **Checked by:** the same kinds of tests, and a real-R test that a
  group keeps its colour across the PCA, library sizes and the heatmap's
  band.

**Phase 3, Pathways.** About 400 lines; needs PubOmixR 0.3.0 for the
colours and text size.
- The dot and bar plots and the GSEA plots take their options.
- **Checked by:** a real-R test with a made-up gene set file, as the
  pathway tests already do (no internet).

**Phase 4, a size for the paper (Q835).** About 500 lines.
- The plot window's Save draws a Guide figure again with its step's code
  and options in the project's R session, at the size, resolution and
  format picked (PNG, SVG or PDF), instead of saving the picture as
  drawn. The figure opens from its step knowing which step and figure it
  is, where today `open_guide_figure` hands the plot window only the
  picture ("this figure is a saved PNG").
- **Every figure of the two Guides** (Q874): one with options from its
  recorded request; Nearby genes and Motifs by running their analysis
  again with its files written aside in `.sandhill/figure-preview/`;
  Read quality and the countings compared by their own base-R files,
  which take the format and size asked for, from the tables their steps
  saved. The step's own pictures and files stay as they are. The note
  under the settings says how the figure is drawn again.
- **Checked by:** a real-R test writing each format at a set size; an app
  test that Save on a Guide figure asks for a new drawing; a real-R test
  that Read quality is drawn again as a PDF of the size picked; a test
  that every figure of the two Guides has a way to be drawn again.

## 9. Risks, and what is deliberately not offered

**Risks.**
- **R is busy while a step runs,** so previews wait. The panel says so.
- **Many labels are slow and crowded.** ggrepel places every label
  (`max.overlaps = Inf`); the menu stops at 30 on each side, and the
  script takes any number.
- **Labels can sit on dots.** PubOmixR's labels keep off each other and
  their own dots, not off the cloud of other dots; a named gene inside
  the cloud can be hard to read (the drawings show TMPRSS2 and AR).
- **Axis limits hide where the dots really are.** Dots beyond are drawn at
  the edge; the panel says so.
- **Text size is in points.** On a figure later shrunk into a paper's
  column, 13 points ends up small; that is why it is an option, and why
  saving from the plot window at the journal's size (Q835) helps.
- **A new colour scheme draws many figures again** (about 10 in a
  two-group study with pathways, a few seconds each).
- **Every Keep puts the Report out of date,** on purpose: the report and
  the slides should show the figures as kept.
- **A different PubOmixR at a reader's end** can draw a script's figure a
  little differently; `methods.txt` names the versions.
- **An older Sandhill drops the options** when it saves the record
  (section 6).
- **The colour-blind numbers are a model.** They simulate full colour
  blindness; real readers vary.

**Not offered** (section 1 gives the reasons): fonts, cutoffs, dot
shapes, transparency, line widths, legends, axis wording, other house
styles, per-figure colours (Q832), a size inside the options (Q835),
options for Read quality, the countings compared, Nearby genes and
Motifs, the other Guides and Explore's Make Plots, editing figures on the
slides, and an AI setting the options for you.

## LNCaP follow-up (Juanjose, 2026-12-07)

- **Q888.** ATAC-seq's report, filenames and figure wording say regions.
  Volcano labels take named genes first, then bare Ensembl IDs if room
  remains. The report restores missing Read quality figures from saved
  measurements. Human motif results use one JASPAR model per factor,
  preferring a human model. Pathways names a missing raw p-value column
  when a ranking method needs it.
- **Q889.** Check FOXA1 in all consensus regions and in unchanged regions
  against a GC-matched genomic background. The most-opened bin ranks
  motifs specific to the strongest change in accessibility, a different
  comparison from enrichment across the accessible regions.
- **Q890.** Delete the LNCaP run's Nextflow work after checking that the
  published results are independent. Keep the results and reports.
- Volcano and pathway dot plot group titles follow the chosen change
  colours, including the colour-blind scheme. PCA uses equal x and y
  limits and a square coordinate scale.
- **Q897.** Three figure faults from the LNCaP pictures. Motifs by bin's
  rows stay 1.3 times their names' size apart (the figure grows to a
  square, then the names shrink; at a paper's size only the rows that fit
  at 5 points are drawn), and its colour bar's numbers keep apart. A
  p-value colour bar on a log scale labels its ticks 10^e, or m × 10^e
  with as many digits as keep them apart: PubOmixR 0.3.0 labels every
  tick 10^floor(log10(x)), so 3 × 10⁻⁴ and 10⁻⁴ read alike; Sandhill
  relabels the pathway dot plot, the GSEA plots and Explore's terms dot
  plot. The volcano names a group over its half when PubOmixR leaves the
  name out because no gene passes the fold change cutoff on that side.
- **Q909–Q911.** PubOmixR 0.3.1 takes those two fixes and the size
  legend's title as a parameter; Sandhill keeps its own until 0.3.1 is
  pinned. The volcano's dot-size legend says "Mean normalized count"
  (RNA-seq) or "Mean normalized reads" (ATAC-seq), with real counts as
  its keys; Dots "By average" keeps it, the other Dots have none.
- **Q916.** PubOmixR 0.3.1 is on its `main` on GitHub (commit
  `3a34eab3467e8a726450da69719a2373bfaa34a1`), and Sandhill's pin moved
  to it (`PUBOMIXR` and `PUBOMIXR_VERSION` in
  `crates/daemon/src/quick/setup.rs`). The volcano passes the size
  legend's title as `size_title`, and Sandhill's own fixes for the
  pathway and GSEA colour bars, the volcano's names over a half and the
  size legend are gone: PubOmixR does them. Explore's terms dot plot,
  which Sandhill draws, keeps Sandhill's colour-bar labels, and the
  single-cell R and Python volcanoes their group names. With an older
  PubOmixR the figures draw as that version does until Update.
- **Plain counts (Juanjose, 2026-12-07).** The volcano's up and down
  gene counts are written in plain type, not bold, in their colours and
  size. PubOmixR 0.3.2 does this in `vizVolcano()` and
  `vizGSEAVolcano()` (commit `4dc6baad2f52792e798101dec4afa5a4779aa6a6`,
  on its `main`), and Sandhill's pin moved to it. Sandhill's own
  volcanoes (the single-cell R and Python Guides') draw no bold counts.
- **No bold (Juanjose, 2026-12-07).** "全部不要粗体，任何图都是，粗体不好放文章里":
  no text in any figure is bold. Every R figure of the Guides and
  Explore is drawn by `plain_draw` in `quick.R`, which builds the
  ggplot, patchwork, pheatmap or ComplexHeatmap drawing and writes its
  fonts and plotmath plain (bold italic becomes italic), after taking
  bold off text layers that ggrepel draws later; the image comparison
  saves through it too. The Python Guide's figures have every text set
  to normal weight before `publish_guided_object` saves them, and save
  with matplotlib's weights normal. The ATAC-seq read quality's cutoff
  labels lost their bold. PubOmixR 0.3.3 (commit
  `e85496457dc722779acdc8238b7e37dd914d5be1`) draws no bold itself:
  `vizGSEAVolcano()`'s pathway names and NES/FDR labels and
  `vizHomer()`'s legend title were the last.
- **Colour bar ticks (Juanjose, 2026-12-07).** On a short p-value colour
  bar the tick labels touched: round 5's GO dot plot read 7 × 10⁻⁵ over
  10⁻⁴. Two neighbouring ticks now stay at least 1.6 times the legend
  text's height apart (`bar_gap`), so larger text gets fewer ticks; the
  powers of ten are marked as densely as they fit (every one, else every
  second, third...), then 5, 2, 3 and 7 times a power of ten where they
  fit, and a bar keeps two labels. PubOmixR
  0.3.4 (commit `f68ddbfc3d6170f86602df5400e0e0707a52255a`) does this
  for the pathway dot plot and the GSEA bar and ridge plots, and
  Sandhill for Explore's terms dot plot, whose ticks now follow
  PubOmixR's steps. The point-size legends keep their keys.
- **Q930.** GSEA bar and ridge plots colour each gene set by direction,
  positive NES in the up colour and negative in the down colour (the
  project's colours, colour-blind safe included), shaded by FDR: the
  most significant shown in the full colour, the least in a pale tint,
  on one scale for both directions. The legend has an FDR bar per
  direction. PubOmixR 0.3.4 (commit
  `f68ddbfc3d6170f86602df5400e0e0707a52255a`) does this; Sandhill passes
  the project's colours as before. The other figures already colour by
  direction; the Python Guide's pathway figure (OmicVerse) uses its own
  yellow-to-blue scale in one panel per direction.
- **Ridge plot names whole (2026-12-07).** The GSEA ridge plot drew its
  sets' names inside the panel by the zero line, so the start of a long
  one ran out of the panel ("rimary alcohol metabolic process"). PubOmixR
  0.3.4 draws them beside the panel as the axis's labels, wrapping after
  underscores too (MSigDB's names), and Sandhill wraps them to the width
  the figure is drawn at (`ridge_names_wrap`): 40 characters on the
  Guide's 8 inches, down to 10 on a narrow paper, so no name is cut off.
  Measured on GSE196813's 16 sets: at 8 by 6 and 7 by 5 inches each name
  is whole on one line; at 5 by 5 two-line names just touch; on a single
  column (3.5 inches wide) 16 sets at this text size don't fit, and their
  wrapped lines run into each other (fewer sets, smaller text or a
  taller figure would make room).
