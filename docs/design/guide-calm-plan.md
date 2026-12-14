# A calmer Bulk RNA-seq Guide page: plan

Status: **answered and built**. Written on 2026-12-14 (asked the evening
before) after Juanjose's request
"bulk rna seq 向导页面看起来有点乱，能否看起来更简洁" (the Bulk RNA-seq
Guide page looks a bit messy; can it look cleaner?). He answered every
question the same day, all A (Q1335–Q1340; "Answers" below), and it was
built the same day; "As built" says where it differs.
Drawings, light and dark, at real size: `docs/design/ui/guide-calm/`
(`build.py` makes them). The page with the drawings and the questions, in
Chinese: `docs/design/ui/guide-calm/guide-calm-page.html`.

## How the page was looked at

- A test app with its own temporary home and its own background program,
  on This Mac, R 4.6.2. The data is human: GEO's GSE52778 (airway smooth
  muscle cells), eight samples, untreated or dexamethasone, four cell
  lines, started from its count table with a sample sheet.
- Every step was run: Your samples (gene symbols added), Quality check (no
  warnings), Find changed genes (988 changed: 534 higher, 454 lower),
  Pathways (166 terms), Report.
- For a warning, a second analysis from the same counts with GSM1275863's
  group changed to untreated: the Quality check's real warning
  ("GSM1275863 is more like the dexamethasone samples than the other
  untreated samples.").
- The run pages (the quick count, the full pipeline with its map, a step
  running again) are the check aid's made-up human run states: a real run
  on a server takes hours.
- Windows of 1,512 × 945 and 2,560 × 1,400 points, light and dark,
  pictured by window number on the main display (the screen was unlocked).
- The Ask AI entries and the suggestion card being built on
  `ghostex/ai-a` (`docs/design/ai-guide-plan.md`, "As built") are not on
  main yet. They are drawn where they will sit, so the calmer page has room
  for them.

## What makes it look busy

Each item says where it is drawn. `view.rs` is
`app/src/quick/guided/view.rs`.

### Words and numbers said more than once

1. **Your samples says its groups four times**: the header ("8 samples"),
   the step list ("8 samples · 2 conditions"), the check line ("2 groups:
   untreated (4), dexamethasone (4). untreated is the reference, the group
   the others are compared with; move another group to the top to change
   it.") and the bold summary under it ("8 samples · 2 conditions
   (untreated 4, dexamethasone 4)"). The check is written in
   `app/src/quick/guided/mod.rs:461`, the summary in `view.rs:827`
   (`samples_summary`, from `app/src/quick/samples.rs:202`).
2. **The same group sentence opens Find changed genes' notes column**:
   the step copies Your samples' checks as its own
   (`app/src/quick/guided/run.rs:799`).
3. **Experiment design says "Skipped: started from a count table" three
   times**: its line in the step list, the page and the footer
   (`app/src/quick/guided/design/mod.rs:123`, used by all three).
4. **A run page says its progress three times**: the step list ("Full
   pipeline · 2 of 8 samples done"), the line over the bar ("2 of 8
   samples done · 2 measuring quality · 1h 12m so far · about 1h 40m
   left") and the footer ("Full pipeline: 2 of 8 samples done"); a step
   running again says its time in the step list and the footer
   (`view.rs:3967` `reads_rail`, `view.rs:3324` `running_footer`).
5. **Quality check counts its warnings three times**: "No warnings" in
   the step list, a tile "0 Warnings" with a green 0, and the passed checks.
   Its "8 Libraries" tile repeats the header's 8 samples. With one warning
   the tile reads "1 Warnings" (`view.rs:1904–1909`).
6. **A finished step's footer says "Ready to continue" with a green mark
   even when the step has a warning**: the amber warning in the step list
   and the notes, and a green "Ready to continue" under them
   (`view.rs:3267`).

### Boxes and lines

7. **The number tiles are boxes with both an edge and a fill** (a 1-point
   `glass_edge` edge, the `chrome` fill and `look::RADIUS`;
   `view.rs:476–496` `text_tile`). A page's group has one look in
   `look.md` (2026-11-26, `look::group()`: a hairline edge, 12-point
   corners, no fill).
8. **Every figure sits in a hairline-edged box filled with the panel
   colour** (`app/src/guide/figures.rs:354–366`, `look::HAIRLINE`,
   `p.line`, `p.panel`; also `view.rs:602` `thumbnail_box`). A figure that
   isn't 4:3 shows that colour beside it: the heatmap (1600 × 2500) and
   Pathways' bar plot (2800 × 1400) get grey bands in light and black
   bands in dark. In dark the white figures stand as bright blocks inside
   grey edges.
9. **Your samples has four boxes and sixteen capsules**: the table's box,
   three separate cards beside it (Sample sheet, Gene symbols, View
   assignments; `app/src/quick/samples_view.rs:264–270, 954–990`), and
   each factor value drawn as a capsule with an arrow (8 samples × 2
   factors).
10. **The run page's sample table has a second header inside it** ("The
    study · State" under the samples), so it reads as one table that
    changes its columns.

### Buttons

11. **Under every figure: its name and Options…, centred under the
    figure** (`view.rs:554–596` `thumbnail`). With the Ask AI sparkle from
    `ghostex/ai-a` beside each, Quality check will show four Options… and
    four sparkles under its figures, and Ask AI on the title line.
12. **Every table has its own row and its own "Open Table"**: two on Find
    changed genes ("All results", "Changed genes"), two on Pathways
    (`view.rs:528` `result_table`; `view.rs:2180–2230`, `view.rs:2418`).
13. **The Report's sentence names three files, then four buttons name them
    again** ("Wrote report.qmd, report.html and report-slides.pptx." then
    Open report.qmd, Open the HTML, Open the Slides, Show the Scripts in
    Finder; `view.rs:2429–2530`).

### Text, sizes and spacing

14. **Every gap in a step is the same 6 points** (`look::GAP_6`): between
    a title and its line, between the numbers and the figures, between
    the figures and the tables. Nothing groups, so the parts read as one
    long list.
15. **Figure names are centred under their figures** while the text,
    numbers and tables start at the step's left edge (the rule of
    2026-12-08, Q1039: text starts at the tables' left edge).
16. **A finished step keeps its explanation above its results** (two lines
    at 1,512 points; `view.rs:184` `explanation`): useful the first time,
    then it pushes the numbers down every time.
17. **The warning, the most important line on the page, is cut to one
    line with "…"** ("GSM1275863 is more like the dexame…"); the whole
    sentence is only in its tooltip (`view.rs:390–437` `guide_checks`,
    `number_of_lines(1)`).
18. **"What to look at" starts with a small letter** in Quality check and
    Pathways ("in the PCA, samples of one group…"; `view.rs:284, 296,
    300`).
19. **At 2,560 points the Your samples page and the Report sit in the
    left third** of a 1,530-point step. That follows the reading width
    (Q1039) and is right, but the separate boxes make the empty room look
    emptier. Nothing is widened here.

### Against the settled rules

- `look.md`, groups (2026-11-26): the tiles' edge with a fill (7) and the
  three sample cards as three boxes (9).
- `window.md`, Q1039 (2026-12-08): the centred figure names (15).
- `window.md`, the Guide (2026-11-22, `docs/design/guide-editor-plan.md`)
  settled "cards for the sample sheet (by its file name), gene symbols and
  Open as Table" beside Your samples' table, and "a finished step shows
  number tiles". So items 7 and 9 are what he chose then; option A changes
  that decision (asked, Q1338 and Q1339).
- The notes column at 30% beside the results from the title down (Q919),
  the figure widths (Q920), the still running marks (Q1292–Q1296) and the
  metro map (Q1308–Q1312) are kept as they are; nothing found against
  them.

## The proposal (option A, recommended)

Keep every result, check and button; make it calmer by saying each thing
once, using fewer boxes, folding what can wait, and evening out sizes and
gaps. Drawings `a-*`.

1. **Say each thing once.**
   - Your samples: one line, "8 samples in 2 groups: untreated 4, the
     reference, and dexamethasone 4.", then in the muted colour "Move
     another group to the top of treatment's menu to compare against it."
     The bold summary goes (1).
   - Find changed genes no longer lists Your samples' checks; its own
     checks stay (2).
   - Experiment design: the step list says "Skipped"; the page says why
     once; the footer keeps Fill In only (3).
   - Run pages: the progress once, over the bar; the footer keeps the
     running mark, "Counting the reads · 1h 12m so far", Show Log and
     Stop; the step list keeps "2 of 8 samples done" (4).
   - Quality check: no tiles; its line under the title says "No warnings ·
     8 libraries, 19.2 to 39.1 million reads" (5).
   - A step with a warning: the footer says "1 warning · you can still
     continue" with the warning mark (6).
2. **Fewer boxes.**
   - The numbers as plain figures without a box, each in the Guide's
     colours (534 higher in the higher colour, 454 lower in the lower
     colour, 988 in all) (7).
   - Figures without an edge on a white backing, so a tall or wide figure
     never shows grey or black bands; in light a hairline at the figure's
     own edge, in dark none (8).
   - Your samples: values as plain text with a small arrow (the menu is
     the same), and the three cards as one group of rows (`look::group()`):
     Sample sheet, Gene symbols, The sample table (9).
   - Run page: the study's own line as a small table of its own under the
     samples' table (10).
3. **Buttons where they belong.**
   - Each figure's name at the figure's left edge, its Options… (and the
     Ask AI sparkle) at its right edge (11, 15).
   - Tables on one line: "Tables" then one button per table, named for it
     ("All results", "Changed genes") (12).
   - Report: no change to its buttons; its sentence stays (13 is small;
     left out).
4. **Fold what can wait.**
   - A finished step's explanation folds under "About this step" (closed
     after the step has run, open before it runs). The explanation stays
     in the middle column where the rule puts it (16; Q1336).
   - Passed checks fold into one line, "2 checks passed"; a press shows
     them. Warnings never fold (Q1337).
5. **Even sizes and gaps.**
   - Gaps in three sizes: 2 points between a title and its line, 12 to the
     numbers, 16 between the numbers, the figures and the tables (14).
   - The warning written whole, wrapped, in a tinted row (17).
   - "What to look at" starts with a capital (18).

### The AI entries in option A

Drawn as built on `ghostex/ai-a`: Ask AI at the right of the title line;
the sparkle after Options… under each figure; the sparkle at the end of a
warning's row; the suggestion card under the step's line, above the
numbers; "1 suggestion" as a third line on the step's row in the step
list. They sit at the right edge of their rows, so they add nothing to the
left edge where the results start.

## Option B (quieter still)

As option A, and (drawings `b-*`):

- **A figure's buttons only under the pointer.** Each figure shows only its
  name; Options… and Ask AI appear while the pointer is over that figure,
  or when it has the keyboard's focus. Their room is kept, so nothing
  moves; VoiceOver reads them always.
- **The numbers in the result's sentence** ("DESeq2 · dexamethasone
  compared with untreated: 534 higher, 454 lower, 988 in all"), with no row
  of numbers.

Option B hides what a new user may not find (Options…, Ask AI), and the
numbers are the first thing he reads on Find changed genes. So A is
recommended.

## What stays

- The step list's place and width, the notes column at 30% from the title
  down (Q919), figures two to a row up to 560 points (Q920), the reading
  width (Q1039), the still running marks (Q1292–Q1296), the metro map
  (Q1308–Q1312), the footer's buttons (Change…, Run Again, Continue), the
  header row and its file chips.
- None of the four layouts turned down on 2026-12-07
  (`docs/design/done/guide-side-columns-plan.md`) is drawn again: the
  steps and notes stay in the Guide, and the step list doesn't fold to
  numbers.
- What option A changes of `window.md` (2026-11-22): the number tiles
  become plain numbers (Q1338) and the three cards beside Your samples'
  table become one group of rows (Q1339).
- Options… under each figure (Q864): option A keeps it always shown;
  option B shows it only under the pointer, which would change that
  decision (asked, Q1335).

## Which Guides it touches

`view.rs` draws the step page for the Bulk RNA-seq, Bulk ATAC-seq and
ChIP-seq / CUT&RUN / CUT&Tag Guides and the single-cell Guides in R and
Python (Your samples, the checks, the tiles, the figures, the tables, the
footer). `app/src/guide/figures.rs` draws every Guide's thumbnails. The
reads and pipeline pages are shared by the Bulk Guides. Changing them for
Bulk RNA-seq only would leave the Guides looking different from each
other, so the proposal is every Guide that uses these parts (Q1340).
RT-qPCR, Western blot and immunofluorescence draw their own pages and are
not touched.

## What each change costs

"Small" is under an hour, "medium" about half a day, "larger" about a day,
each with its tests.

| Change | Where | Size | Tests whose words or parts change |
|---|---|---|---|
| Your samples: one line for the groups | `guided/mod.rs:461`, `view.rs:827` | small | `quick/single_cell/python/tests.rs` (the "conditions (" line), `guided/mod.rs` unit tests at :971 |
| Find changed genes without Your samples' checks | `guided/run.rs:799` | small | none found by words (the check's own words are tested in `guided/mod.rs` at :971) |
| Experiment design said once | `design/mod.rs:123`, `view.rs` footer | small | `design/tests.rs:78`, `tests/guided.rs`, `tests/fastq_start.rs` |
| Run pages' progress once | `view.rs:3324`, reads pages | small | `reads/metro_stations_tests.rs` ("of 8 samples done"), `reads/pipeline/tests.rs` |
| Quality check without tiles, its line | `view.rs:1894–1918` | small | none found by words |
| The warning's footer | `view.rs:3267` | small | "Ready to continue" stays for steps without a warning; the tests that read it (`reads/tests.rs`, `reads/quality/tests.rs`, `reads/atac/tests.rs`, `reads/pipeline/tests.rs`, `reads/pipeline/tests/atac.rs`, `images/tests.rs`, `tests/guided_python_pbmc3k.rs`, `tests/support/recovery.rs`) change only where their step has a warning |
| Plain numbers | `view.rs:440–496` | small | none by words; the figure options' colours test (`tests/figure_options.rs`) |
| Figures on white, no edge in dark | `guide/figures.rs:354`, `view.rs:602` | small | none |
| Figure name at the left, buttons at the right | `view.rs:554–596` | small | `tests/figure_options.rs` (`figure-options-open-…` stays) |
| Tables on one line | `view.rs:528`, `:2180–2230`, `:2418` | small | `images/tests/cells.rs`, `reads/pipeline/tests/atac.rs`, `single_cell/python/tests.rs` ("Open Table") |
| Your samples' values and one group | `quick/samples_view.rs` | medium | the samples table's screen tests; Explore a Table shares the cards (`samples_view.rs`), so it changes too |
| About this step (fold) | `view.rs` step body | medium | `notes_column_tests.rs`, `tests/guided_python_steps.rs` |
| Passed checks folded | `view.rs:390–437` | medium | `notes_column_tests.rs`, `tests/guided_python_pbmc3k.rs` ("What to look at" stays) |
| The warning whole, in a row | `view.rs:390–437` | small | `notes_column_tests.rs` |
| Gaps in three sizes | `view.rs` step body | small | none |
| "What to look at" with a capital | `view.rs:284, 296, 300` | small | none found |
| Option B: buttons under the pointer | `view.rs:554–596` | medium | `tests/figure_options.rs` presses Options… (it would hover first) |

All of option A is about two days with its tests; option B adds about half
a day. Each part can be built and checked on its own, Your samples' first.

**Order with `ghostex/ai-a`.** The AI thread's branch changes the same rows
of `view.rs` (the title line, a figure's caption row, the check lines). So
the calm page is built on top of that branch once it is merged into main,
not beside it; until then only the parts it doesn't touch (Your samples,
the run pages, Experiment design, the numbers) can start.

## Decisions this would add

A bullet in `docs/decisions/window.md`, beside the Guide's layout: each
fact said once, the numbers without boxes, figures on white with the name
at the left, tables on one line, About this step and the passed checks
folded, the warning written whole, and the footer naming a warning, as
answered. If Q1338 and Q1339 are answered A, it replaces the 2026-11-22
words "cards for the sample sheet (by its file name), gene symbols and Open
as Table" and "a finished step shows number tiles".

## As built (2026-12-14)

Option A, in every Guide that uses the shared step page (Q1340): Bulk
RNA-seq, ATAC-seq, ChIP-seq / CUT&RUN / CUT&Tag and single-cell in R and
Python, by changing the shared parts in `app/src/quick/guided/view.rs`,
`app/src/guide/figures.rs`, `app/src/quick/samples_view.rs`, the reads
pages' words and `app/src/look.rs` (`GAP_16`, `figure_paper`,
`figure_edge`). RT-qPCR, Western blot and immunofluorescence keep their
own pages; the figure thumbnail they share keeps its old look there.

Where it differs from the proposal and the drawings:

- **Find changed genes' checks.** Its record keeps Your samples' checks, as
  before (a warning such as "the same samples are grouped by X and Y"
  matters on this step and drives its state); the notes column leaves out
  only Your samples' passed groups line, also in records written before.
- **Your samples' groups line** reads "8 samples in 2 groups: untreated 4
  (the reference) and dexamethasone 4." and the muted line under it "To
  compare against another group, open Levels… in treatment's menu and move
  it to the top." The bold summary stays when samples are left out (the
  only place that says how many were kept) or when a warning takes the
  groups line's place.
- **Quality check's line** is "No warnings · 8 libraries" (the libraries'
  range stays in its passed check).
- **The numbers** keep their labels as they were ("Higher", "Lower", "In
  all"), each number over its label without a box, so the single-cell
  steps' "Cells read · Cells kept · Cells removed" lost their boxes, not
  their numbers.
- **About this step** sits under the title, above the result's line (the
  drawing put it under the line). A step with no explanation has no fold.
  Your samples keeps its instruction open.
- **The warnings' "1 warning" heading** in the notes column went: the step
  list, the warning's own row and the footer say it.
- **Run pages:** the footer says what runs and for how long ("Full pipeline
  running · 5h 20m so far", "Counting the reads · 1h 12m so far", "Finding
  peaks · 5h 20m so far"); a failed sample joins it with " · KO_2 failed".
- **Gaps:** a finished step's results are 12 points apart and Find changed
  genes' numbers, figures and tables 16; the title's own gaps are as
  before.
- **"What to look at"** gets its capital where it is shown, so every
  Guide's sentences, and the agent's copies of them, are unchanged.

Checks: unit tests (the groups line with three groups, the footer's
warnings and their number), the updated tests whose words changed, and a
screen test of the finished step (`app/tests/guide_calm.rs`: About this
step folded and opened, the warning whole, "1 warning · you can still
continue", the passed checks folded and opened, the tables line with no
"Open Table", Options… kept). The AI and Guide tests (`guide_ai.rs`,
`guide_ai_signed_out.rs`) pass unchanged. Before and after pictures, light
and dark, on GSE52778 and pbmc3k (human):
`docs/design/ui/guide-calm/built.html`.

## Answers (Juanjose, 2026-12-14)

- **Q1335:** A. Option A: everything shown, said once, fewer boxes.
- **Q1336:** A. A finished step's explanation folds under "About this
  step" once the step has run; open before.
- **Q1337:** A. Passed checks fold into one line ("2 checks passed");
  warnings always shown, written whole.
- **Q1338:** A. Find changed genes and Pathways show plain numbers in the
  Guide's colours, without boxes; Quality check loses its tiles. This
  replaces the 2026-11-22 "number tiles" in `docs/decisions/window.md`.
- **Q1339:** A. Your samples: values as plain text with a small arrow;
  the sample sheet, gene symbols and Open as Table become one group. This
  replaces the 2026-11-22 "cards" in `window.md`.
- **Q1340:** A. Every Guide that uses the same step page: Bulk RNA-seq,
  ATAC-seq, ChIP-seq / CUT&RUN / CUT&Tag, single-cell in R and Python.

## Questions for Juanjose (answered above)

- **Q1335. Which page?** A. Option A: everything shown, said once, fewer
  boxes (**recommended**). B. Option B: as A, and a figure's buttons only
  under the pointer, the numbers in the sentence. C. Keep today's page.
- **Q1336. A finished step's explanation?** A. Folded under "About this
  step" once the step has run, open before (**recommended**). B. Always
  shown, as today.
- **Q1337. Passed checks?** A. Folded into "2 checks passed"; warnings
  always shown, whole (**recommended**). B. All listed, as today.
- **Q1338. The numbers on Find changed genes and Pathways?** A. Plain
  numbers in the Guide's colours, without boxes; Quality check without its
  tiles (**recommended**). B. The tiles as today. A changes the number
  tiles settled on 2026-11-22 (`window.md`).
- **Q1339. Your samples?** A. Values as plain text with a small arrow, and
  one group for the sample sheet, gene symbols and the table
  (**recommended**). B. As today. A changes the three cards settled on
  2026-11-22 (`window.md`).
- **Q1340. Which Guides?** A. Every Guide that uses the same step page
  (Bulk RNA-seq, ATAC-seq, ChIP-seq / CUT&RUN / CUT&Tag, single-cell in R
  and Python) (**recommended**). B. Bulk RNA-seq only.
