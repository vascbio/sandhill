# The Report step's third kind: slides and scripts

Plan for the Report step of the Bulk RNA-seq and Bulk ATAC-seq Guides
(both in R). Drawn on 2026-12-06; waiting for Juanjose's answers to
Q807–Q812 on the drawing page,
[`ui/report-slides/report-slides-page.html`](ui/report-slides/report-slides-page.html).
Nothing here is built yet.

## What Juanjose asked (2026-12-06)

> 报告汇总的时候除了qmd和html, 第三种类型是powerpoint slides + scripts，
> 这样对于不懂生信的人相对友好，他们可能只关注最终的图，代码是什么以及分析方法
> 可以直接用于文章或者基金申请书

Besides the Quarto document and its HTML page, the Report step should
make a third kind: PowerPoint slides plus scripts. It is for people who
don't know bioinformatics. They mostly look at the final figures, and
the code behind each figure and the methods text should go straight
into a paper or a grant application.

He also said Quarto is too slow at making the report, and asked why the
report can't use the figures the steps already made.

## Today

- **Write the Report** writes `report.qmd` in the project folder
  (`report_text_with`, `crates/daemon/src/quick/guided.rs`).
  **Make the HTML** runs `quarto render report.qmd` on it
  (`guided::render`), with `format: html`, `code-fold: true` and a
  30-minute limit.
- **Most figures are drawn again by running the analysis again.** Each
  step's recorded requests become R chunks, written as
  `sandhill_quick(jsonlite::fromJSON('…'))` lines that call
  `.sandhill/quick.R` (`run::recorded_line`).
  - Rendering runs Quality check, Find changed genes or regions (DESeq2,
    edgeR or limma) and Pathways (the enrichment) again.
  - That rewrites `results/*.csv` and the pathway `.rds` files.
  - With g:Profiler, it asks the internet again, so the terms can
    change between renders.
- **Some steps already place what they saved.** Read quality,
  ATAC-seq's Nearby genes and Motifs, and immunofluorescence place the
  pictures their steps saved. The last two also show the first rows of
  their tables.
- **Every figure a step draws in the app is already saved.** It is
  written as a PNG in `results/figures/` (`write_figure` in
  `quick.R`, `figure_target` in `run.rs`). Each step records its files
  in `.sandhill/analysis.json` as `{file, label, plot, table}`.
  - The pictures are 200 dpi, mostly 8 × 6 in (4:3).
  - Pathways' two-sided dot plot is 14 × 7 in.
  - The heatmap of changed genes or regions is up to 8 × 12.5 in,
    upright.
  - Read quality's strips are up to 28 × 6 in, at 150 dpi.
- **Some of what the report shows is weak today.**
  - Figures drawn in a chunk have no caption.
  - The Bulk RNA-seq report shows no tables at all.
- **A precedent exists.** Immunofluorescence's Report already ends with
  "Pictures for the paper" and a methods file. The plan below follows
  it.

## 1. The report places what the steps saved

`report.qmd` places each figure and table the steps recorded, instead
of running the steps again:

- **Figures** go in as `![caption](results/figures/….png)`.
  - Each caption names the figure and its comparison: "Volcano · R1881
    vs Vehicle".
  - Each caption also says when its step saved it.
  - Only files the step recorded are placed, never the whole folder.
  - A recorded file that is gone shows as "Missing: … Run Find changed
    regions again."
- **Tables** go in as their first rows, with a link to the whole
  `.csv`. These are the changed genes or regions, the pathway terms,
  nearby genes and motifs.
- **Code:** each step's recorded lines stay beside its figures as R
  chunks with `eval: false`. They are still folded, so a click shows
  them, but they are not run.
  - Quarto still starts R once, through knitr, to show the code and read
    the tables' first rows.
  - Nothing heavy runs, so the page should take seconds, not minutes.
    The time is to be measured when building.
  - If starting R is still too slow, the other way is for the daemon to
    write the tables itself and give no chunks at all. Quarto then never
    starts R. The code would fold in a collapsed callout instead of
    Quarto's code folding.
- **Out of date:** the Report step already says "Out of date: run it
  again" when a step ran after the report was written. Placing saved
  files keeps that rule.

**What a reader loses, and how the report says so.**

- The page no longer proves that its code makes its figures in that
  render. Each figure is the picture its step saved when it ran.
- Editing the code in `report.qmd` no longer changes the figures.
- A short note under the report's first line says so: "The figures and
  tables are the ones each step saved when it ran. The code under each
  figure is how it was drawn; it is shown here, not run again. To draw a
  figure again, run its script in `scripts/`; to run the whole analysis
  again, run `scripts/00-whole-analysis.R`." The code fold's label says
  "Code (not run here)".

**"Run it all again to check" (Q808).** Today's render is that check,
but it overwrites the saved results and takes minutes (30 at most).

- If it stays, it must write into its own folder (`results-again/`) and
  never overwrite `results/`.
- It would also have to compare its numbers with the saved ones, such
  as changed genes, terms and motifs, and say whether they match.
- The recommendation is no separate button. The whole-analysis script
  in `scripts/` (section 3) is the check: it runs every step again from
  the input data into `results-again/`. A reviewer can run it outside
  Sandhill.

## 2. The slides

**How they are made.**

- The daemon writes a second document, `report-slides.qmd`, from the
  same record, with `format: pptx`. It has no executable cells.
- `quarto render report-slides.qmd` makes `report-slides.pptx`. Quarto's
  own pandoc does the work, so there is no new R package and nothing is
  installed into anyone's R.
- `report.qmd` itself isn't rendered to pptx. Pandoc starts a new slide
  at every heading, so the report's prose, check lists and methods would
  each become a slide.
- The slides are 16:9. If pandoc's default slide file turns out not to
  be 16:9, Sandhill ships a 16:9 reference file (`reference-doc`); this
  is to check when building.

**What they hold.**

1. **A title slide:** the study's name, the groups and their sizes
   ("Vehicle (3) and R1881 (3)"), the kind of analysis with the organism
   and annotation, the date, and "Made with Sandhill".
2. **One slide per figure.**
   - The slide's title is the take-home in one line of plain words,
     written by Sandhill from the numbers the step recorded, never by
     an AI. For example: "R1881 opened 60 regions and closed 20".
   - The figure fills the slide under it.
   - A caption names the figure, the comparison, the cutoffs and the
     script that draws it ("scripts/05-volcano-r1881-vs-vehicle.R").
   - The speaker notes hold the step's "What to look at" text.
   - Which figures, and in what order, is Q810.
3. **Methods:** the report's methods paragraphs with tools and versions,
   reference and annotation, cutoffs and citations, then a References
   slide. How they fit on slides is Q811.
   - The same text is saved as `methods.txt` for pasting whole.
   - Find changed genes or regions' paragraph gains its cutoffs ("…with
     an adjusted p below 0.05 and |log2 fold change| above 1 were counted
     as changed"). Today only the Pathways paragraph states them.

**The pictures (Q809).**

- The recommendation is to redraw each figure for its slide as a picture
  at 16:9: 10 × 5.6 in at 300 dpi (3000 × 1688 pixels).
  - `docs/design.md`'s plot saving offers "a 16:9 slide, at 300 dpi".
  - 10 × 5.6 in is the figure's part of a 13.33 × 7.5 in slide, under
    its title and above its caption.
- Each figure's script draws it from the saved results, so only the
  plotting runs, never DESeq2 or the enrichment. It runs in the
  analysis's own R session, which already has the packages.
- These pictures are also the ones to use in a paper: they are saved in
  `results/slides/`.
- On a slide the heatmap shows the 25 most changed rows each way, so its
  names can be read. The report keeps 50 each way.
- The other way is to place the step's saved 4:3, 200-dpi picture as
  it is. That is instant and needs no R, but the picture is softer and
  leaves the slide's sides empty.
- **No editable charts.** PowerPoint's own charts would need R packages
  Sandhill doesn't have (officer with mschart or rvg). They only cover
  plain bar and line charts, not volcanoes, heatmaps or dot plots.

## 3. The scripts

"Scripts" means R files in `scripts/`, beside the report:

```
report.qmd                the editable report (today)
report.html               its page (today)
report-slides.qmd         the slides' source (new)
report-slides.pptx        the slides (new)
methods.txt               the methods and references, to paste (new)
scripts/
  README.txt              what each script draws, the R packages and
                          versions it used, how to run it
  00-whole-analysis.R     every step again, from the input data,
                          into results-again/
  05-volcano-r1881-vs-vehicle.R
                          one per figure, numbered as its slide
  …
results/slides/           the 300-dpi pictures the scripts drew
```

- **Each figure's script** reads the saved results (for example
  `results/<comparison>.csv`, or the pathway `.rds`) and draws that one
  figure into `results/slides/`. It is named and numbered to match its
  slide.
- **The whole-analysis script** is the done steps' recorded requests in
  order, taken from `analysis.json`. It isn't `steps.R`, which also
  holds every exploring run and repeat. Its paths point into
  `results-again/`.

**What the code in them is (Q812).** Today's recorded lines are JSON
handed to a 4,154-line `quick.R`. They run exactly, but a paper's
reader learns nothing from them. Three ways:

- **a. Sandhill's functions as they are.** Each script is a few lines
  around the recorded call, with a copy of `quick.R`.
  - The cheapest, and it runs exactly as the step did.
  - It is unreadable.
- **b. A file of drawing functions, called by name (recommended).**
  `quick.R`'s drawing code moves into plain functions with named
  arguments, in `scripts/sandhill-figures.R`. For example:
  `volcano_plot(results, fold_change = "log2FoldChange", adjusted_p =
  "padj", cutoffs = c(0.05, 1), labels = "nearest_gene", higher =
  "R1881", lower = "Vehicle")`.
  - The app itself calls the same functions, so the scripts can't drift
    from what the app draws.
  - Each script is short and readable, and so is the functions file
    (several hundred lines, not 4,000).
- **c. Plain R written out per figure.** Each script spells out its
  package calls and data preparation, such as `PubOmixR::vizVolcano(…,
  lfc_threshold = 1, padj_cutoff = 0.05)` and the heatmap's z-scores.
  - The most open of the three.
  - About 17 kinds of figure, each needs its own writer that must match
    the app's drawing. A test draws both and compares them, and any
    change to `quick.R` must be made twice.

## 4. The Report step (Q807)

- **"What this step makes"** lists three files: Quarto report, HTML
  report, and "Slides and scripts: PowerPoint slides of the figures with
  their methods, and the R script that draws each figure, for papers and
  grants".
- **One button, Write the Report, makes all three (recommended).**
  Placing saved figures makes the HTML a matter of seconds, so a
  separate Make the HTML button has nothing left to save.
  - Single-cell and immunofluorescence keep Make the HTML until their
    reports place saved figures too. Until then the Report step differs
    between Guides.
  - While it works, the footer says which file it is on.
  - When it is done, a row offers Open report.qmd, Open the HTML, Open
    the Slides and Show the Scripts in Finder. The methods box stays as
    it is today.
- **Without Quarto,** `report.qmd`, `methods.txt` and the scripts are
  still written. The footer says the HTML and slides need Quarto.
- **The other way** is a third footer button, Make the Slides, beside
  Make the HTML.

## 5. Every figure and table the report shows, and whether its step saves it

Checked in both Guides on 2026-12-06. "Placed" means the report shows
the saved file today. "Drawn again" means a chunk runs the step's code
again.

| Guide · step | Figures and tables | In the report today | Saved by the step |
|---|---|---|---|
| RNA-seq (from reads) · Read quality | Read pairs per sample; Reads on ribosomal RNA genes; with the full pipeline also Where the reads fall, Coverage along genes | Placed | Yes, `results/figures/` (150 dpi) |
| RNA-seq · Compare countings (both ticked) | Each gene's mean count, both ways | **Not shown**, only its paragraph | Yes, `results/compare/counts-both-ways.png` (outside `results/figures/`) |
| ATAC-seq · Read quality | Fragment sizes; Signal around gene starts; Usable fragments per sample; Fragments in consensus regions | **Not shown** | **No.** The app draws them from the run's measurements (`reads/atac/figures.rs`), and no file is written |
| Both · Your samples | (no figure) | n/a | n/a |
| Both · Quality check | Library sizes; Count distribution; PCA; Sample correlation | Drawn again, no captions | Yes, `results/figures/quality-check-*.png` |
| Both · Find changed genes or regions, per comparison | MA plot; Volcano; Heatmap | Drawn again (the whole test again), no captions | Yes, `results/figures/find-changed-genes-*-<comparison>.png` |
| Both · Find changed genes or regions | Results table; normalised values | **Not shown** | Yes, `results/<table>.csv`, `results/<stem>_normalized.csv` |
| Both · Pathways, per comparison | Dot plot; Bar plot (GSEA: volcano, ridge, bar) | Drawn again (the enrichment again), no captions | Yes, `results/figures/pathways-*-<comparison>.png` |
| Both · Pathways | Terms tables | **Not shown** | Yes, `results/<object>_up.csv`, `_down.csv` or `_gsea.csv`, and `.rds` |
| ATAC-seq · Nearby genes | Where the regions fall; Distance to the nearest gene start; Regions and nearest genes (first 6 rows) | Placed | Yes |
| ATAC-seq · Motifs, per comparison | Motifs by bin; The bins; Enriched motifs (first 6 rows) | Placed, but the labels don't name the comparison | Yes |

Not saved today, so they need work before the report or slides can
show them:

- **ATAC-seq's four Read quality figures.** The daemon should draw and
  save them at Read quality, as RNA-seq's pipeline already does with
  base R (`reads/pipeline/quality.rs`).

Saved but not shown, so they only need placing:

- Each gene's mean count, both ways.
- The results and terms tables.

## 6. Not in this plan

- The single-cell and immunofluorescence Guides' reports, and the Python
  report; they can follow once this is built.
- Editing slides inside Sandhill, and choosing a slide theme.
- Changing the steps' own saved pictures (200 dpi, 4:3). The slides'
  pictures are separate.

## 7. Checks when building

- Daemon tests on a recorded analysis of each Guide:
  - The report places every recorded figure and table.
  - It names the comparison in each caption.
  - It marks missing files.
  - It contains no chunk that runs.
- A real render, with Quarto and the test R, of `report.qmd` to HTML
  and of `report-slides.qmd` to pptx on the made-up ATAC-seq study and
  the RNA-seq fixture.
  - Read the pptx's slide size, slide count and picture sizes back.
  - Time both renders.
- Each figure script, run with the test R, writes its picture at 3000 ×
  1688. With choice b, a test compares it with the picture the app
  draws through the same function.
- A property test of the caption and file-name writer, since comparison
  names can hold any characters.
