# The Report step's third kind: slides and scripts

Plan for the Report step of the Bulk RNA-seq and Bulk ATAC-seq Guides
(both in R). Drawn on 2026-12-06 and approved by Juanjose the same day
with his answers to Q807–Q812 (below); built the same day (section 8
says how it differs). Drawings:
[`ui/report-slides/report-slides-page.html`](ui/report-slides/report-slides-page.html);
where they differ from the answers, the answers win.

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

## Juanjose's answers (2026-12-06)

- **Q807:** one button, Write the Report, makes all three: `report.qmd`,
  the HTML page, and the slides with their scripts.
- **Q808:** no "Run it all again" button. The whole-analysis script is
  the check.
- **Q809:** each figure slide places the picture its step saved, as it
  is. The slides need no R. The figure scripts are still written, for a
  paper or a grant, but making the slides doesn't run them.
- **Q810:** results first, then the quality figures at the end under
  "Quality".
- **Q811:** one methods slide per step, then the references.
- **Q812:** named calls to a file of drawing functions.

## Today, before this plan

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
- **Every figure a step draws in the app is already saved**, with one
  exception (section 5). It is written as a PNG in `results/figures/`
  (`write_figure` in `quick.R`, `figure_target` in `run.rs`). Each step
  records its files in `.sandhill/analysis.json` as
  `{file, label, plot, table}`.
  - The pictures are 200 dpi, mostly 8 × 6 in (4:3).
  - Pathways' two-sided dot plot is 14 × 7 in.
  - The heatmap of changed genes or regions is up to 8 × 12.5 in,
    upright.
  - Read quality's strips are up to 28 × 6 in, at 150 dpi.
- **Some of what the report shows is weak today.**
  - Figures drawn in a chunk have no caption.
  - The Bulk RNA-seq report shows no tables at all.

## 1. The report places what the steps saved

`report.qmd` places each figure and table the steps recorded, instead
of running the steps again:

- **Figures** go in as `![caption](results/figures/….png)`.
  - Each caption names the figure and its comparison: "Volcano · R1881
    vs Vehicle". A step with two or more comparisons gives each its own
    heading, with its figures and then its code.
  - Only files the step recorded are placed, never the whole folder.
  - A recorded file that is gone shows as "Missing: … Run Find changed
    regions again."
- **Tables** go in as their first rows, with the path of the whole
  `.csv`. These are the changed genes or regions, the pathway terms,
  nearby genes and motifs.
- **Code:** each step's recorded lines stay beside its figures as R
  chunks with `eval: false`. They are folded, with the label "Code (not
  run here)", so a click shows them, but they are not run.
  - Quarto still starts R once, through knitr, to read the tables'
    first rows. Nothing heavy runs, so the page takes seconds.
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
  again, run `scripts/00-whole-analysis.R`."

**No "Run it all again" button (Q808).** The whole-analysis script in
`scripts/` (section 3) is the check. It runs every step again from the
counts into `results-again/` and never writes into `results/`. A
reviewer can run it outside Sandhill.

## 2. The slides

**How they are made.**

- The daemon writes a second document, `report-slides.qmd`, from the
  same record, with `format: pptx`. It has no executable cells, so
  Quarto never starts R for it.
- `quarto render report-slides.qmd` makes `report-slides.pptx`. Quarto's
  own pandoc does the work, so there is no new R package and nothing is
  installed into anyone's R.
- `report.qmd` itself isn't rendered to pptx. Pandoc starts a new slide
  at every heading, so the report's prose, check lists and methods would
  each become a slide.
- The slides are 16:9. If pandoc's default slide file isn't 16:9,
  Sandhill ships a 16:9 reference file (`reference-doc`).

**What they hold, in order (Q810, Q811).**

1. **A title slide:** the study's name, the groups and their sizes
   ("Vehicle (3) and R1881 (3)"), the kind of analysis with the organism
   and annotation, the date, and "Made with Sandhill".
2. **The results, one slide per figure,** in step order: Nearby genes,
   Find changed genes or regions, Motifs, Pathways.
   - The slide's title is the take-home in one line of plain words,
     written by Sandhill from the numbers the step recorded, never by
     an AI. For example: "R1881 opened 60 regions and closed 20".
   - Under it is the picture the step saved, as it is (Q809).
   - A caption names the figure, the comparison and the script that
     draws it ("scripts/05-volcano-r1881-vs-vehicle.R").
   - The speaker notes hold the step's explanation from the report.
3. **"Quality",** a section slide, then one slide per quality figure:
   Read quality, the two countings compared when both were ticked, and
   Quality check.
4. **Methods:** one slide per step's paragraph, with tools and versions,
   reference and annotation, cutoffs and citations (Q811).
   - Find changed genes or regions' paragraph gains its cutoffs ("…with
     an adjusted p below 0.05 and |log2 fold change| above 1 were counted
     as changed"). Before, only the Pathways paragraph stated them.
5. **References,** as many slides as they need.

The same methods and references are saved as `methods.txt` for pasting
whole.

**No editable charts.** PowerPoint's own charts would need R packages
Sandhill doesn't have (officer with mschart or rvg). They only cover
plain bar and line charts, not volcanoes, heatmaps or dot plots.

## 3. The scripts

"Scripts" means R files in `scripts/`, beside the report:

```
report.qmd                the editable report
report.html               its page
report-slides.qmd         the slides' source
report-slides.pptx        the slides
methods.txt               the methods and references, to paste
scripts/
  README.txt              what each script draws, how to run it
  sandhill-figures.R      the drawing functions the scripts call
  00-whole-analysis.R     every step again, from the counts,
                          into results-again/
  05-volcano-r1881-vs-vehicle.R
                          one per figure, numbered as its slide
  …
results/redrawn/          what the figure scripts draw
```

- **Each figure's script** is numbered and named as its slide. It makes
  one named call, such as:
  `volcano_plot(results = "results/…csv", fold_change = "log2FoldChange",
  adjusted_p = "padj", higher = "R1881", lower = "Vehicle", file =
  "results/redrawn/05-volcano-r1881-vs-vehicle.png")`.
- **The drawing functions (Q812)** are in `scripts/sandhill-figures.R`:
  one function per kind of figure, with named arguments.
  - Each hands its arguments to Sandhill's own drawing code in
    `.sandhill/quick.R`, the code the app ran. So a script draws what the
    step drew, and the two can't drift.
  - A script writes into `results/redrawn/`, never over the step's own
    picture.
  - Nearby genes' and Motifs' figures come out of their step's analysis,
    so their scripts run that step again (seconds for Nearby genes,
    minutes for Motifs).
- **The whole-analysis script** is the done steps' recorded requests in
  order, taken from `analysis.json`. It isn't `steps.R`, which also
  holds every exploring run and repeat.
  - Its outputs go to `results-again/`. The pipeline's own files and
    the analysis's inputs are still read where they are.

## 4. The Report step (Q807)

- **"What this step makes"** lists three files: Quarto report, HTML
  report, and "Slides and scripts: PowerPoint slides of the figures with
  their methods, and the R script that draws each figure, for papers and
  grants".
- **One button, Write the Report, makes all three.** Placing saved
  figures makes the HTML a matter of seconds, so the two Guides lose
  their separate Make the HTML button.
  - Single-cell and immunofluorescence keep Make the HTML until their
    reports place saved figures too. Until then the Report step differs
    between Guides.
  - When it is done, a row offers Open report.qmd, Open the HTML, Open
    the Slides and Show the Scripts in Finder. The methods box stays as
    it is.
- **Without Quarto,** `report.qmd`, `methods.txt` and the scripts are
  still written. The footer says the HTML and slides need Quarto.

## 5. Every figure and table the report shows, and whether its step saves it

Checked in both Guides on 2026-12-06. "Placed" means the report showed
the saved file before this plan. "Drawn again" means a chunk ran the
step's code again.

| Guide · step | Figures and tables | In the report before | Saved by the step |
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

Built with this plan:

- **ATAC-seq's four Read quality figures are saved.** The daemon draws
  them with base R at Read quality, as RNA-seq's pipeline already does
  (`reads/pipeline/quality.rs`), and records them on the step.
- **What was saved but not shown is placed:** each gene's mean count
  both ways, and the results and terms tables.

## 6. Not in this plan

- The single-cell and immunofluorescence Guides' reports, and the Python
  report; they can follow once this is built.
- Editing slides inside Sandhill, and choosing a slide theme.
- Changing the steps' own saved pictures (200 dpi, 4:3).

## 7. Checks

- Daemon tests on a recorded analysis of each Guide:
  - The report places every recorded figure and table.
  - It names the comparison in each caption.
  - It marks missing files.
  - It contains no chunk that runs.
- A daemon test for each Guide that makes all three from a small human
  test project, skipping with a message when R or Quarto is missing.
  - Reads the pptx's slide size, slide count and order back.
  - Checks that every figure slide's picture exists.
  - Checks that the scripts are written beside `report.qmd`.
- The HTML's time is measured on the same project before and after.

## 8. As built (2026-12-06)

- **Time.** On the made-up LNCaP-style ATAC-seq study (300 regions, 6
  samples), `quarto render report.qmd` took 29.7 s before (DESeq2 and the
  pathways ran again) and 3.4 s after (R only reads the tables' first
  rows). `report-slides.pptx` takes about 1 s and starts no R.
- **The slides** are pandoc's own 16:9 (10 × 5.625 in), so Sandhill ships
  no slide file of its own. Pandoc places each saved picture at about
  4 × 3 in under the title, with its caption below.
- **Read quality.** ATAC-seq's four figures are now drawn by the daemon
  with base R (`assets/quick/atac-read-quality.R`, one function per
  figure) into `results/figures/read-quality-*.png` and recorded on the
  step; their scripts call those functions on the measurements in
  `results/peaks/read_quality_figures/`. RNA-seq's Read quality figures
  (the counting's two, the full pipeline's four) and the two countings'
  figure have named functions too (Juanjose, 2026-12-06, question 829):
  `sandhill-figures.R` runs their base-R drawing files, copied into
  `scripts/`, as Sandhill runs them, and keeps the picture the slide
  shows. Every figure in the deck has its script.
- **ATAC-seq's volcano** labels each gene once, at its most significant
  changed region, and never an unchanged region (question 829): Sandhill
  picks the rows and hands vizVolcano their names. RNA-seq's volcano is
  drawn as before.
- **While it works,** the footer says "Writing the report, its page and
  the slides…" as one line, not which file it is on.
