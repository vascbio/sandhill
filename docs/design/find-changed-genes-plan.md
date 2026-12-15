# Explore a Table: Find Changed Genes, designs, batch effects, compressed files

Part 3, added on 2026-12-15, is the Guide's Find changed genes page
redesigned after Juanjose's "这个find changed genes页面有点乱", answered the
same day (option C, every recommendation). Parts 1 and 2 are the approved
plan of 2026-11-19, unchanged.

Juanjose, 2026-11-19. Status: approved by Juanjose (2026-11-19) with these
choices: batch in the model, SVA, RUVSeq, ComBat-seq and ComBat-ref (not
random effects); archives as well as gzipped tables; and, his addition,
designs with two factors of two or more levels, ready-made formulas to
choose from and the user's own formula (section 1.1, confirmed the same
day, with the dose trend).

Juanjose asked (2026-11-19) for differential expression in Explore a Table with
a choice of method (DESeq2, edgeR, limma) and of batch handling (in the
design formula, SVA, ComBat-seq, ComBat-ref, limma's
`removeBatchEffect()`), and for compressed tables to open. This is phase 3
of `docs/design/quick-tools-plan.md` (which had DESeq2 only), widened.

## 1. Find Changed Genes
From a raw counts table with sample factors on the card (typed, or read
from a sample sheet) and what to compare.

### 1.1 Sample factors, and which question to ask
The card's groups become **sample factors**: every column of a sample
sheet besides the sample names (for example `genotype`, `dose`, `batch`,
`donor`) is offered as a factor, each with its levels in an order the user
can change (the first is the reference: wild type, dose 0). Typed groups
are one factor. Plots colour by the factor chosen.

Most people don't know which formula to write, so Find Changed Genes asks
**what do you want to find?** and offers ready-made designs, each showing
the formula and test it runs and one line on when to use it. For one
factor (say `condition`):

| Question | Formula and test |
|---|---|
| Compare two groups (B vs A) | `~ condition`, Wald test of B vs A |
| Each group against the reference | `~ condition`, one Wald test per level against the first; one results table each |
| Any difference among 3 or more groups | `~ condition` against `~ 1`, likelihood ratio test (LRT; F-test in edgeR and limma) |

For two factors (say `genotype`: WT, KO and `dose`: 0, 1, 10):

| Question | Formula and test |
|---|---|
| The drug's effect within each genotype (recommended start) | `~ group`, where group is genotype and dose together (WT_0, WT_1...); Wald tests of each dose against dose 0, separately in WT and in KO |
| The genotype's effect at each dose | `~ group`; Wald tests of KO against WT at each dose |
| The genotype's effect, the same at every dose | `~ dose + genotype`, Wald test of KO vs WT (assumes the genotype changes genes the same way at every dose) |
| Does the drug act differently in KO than in WT? | `~ genotype + dose + genotype:dose`; with two doses a Wald test of the interaction; with three or more an LRT against `~ genotype + dose` |
| Genes that respond to the drug at all, in either genotype | LRT of `~ genotype + dose + genotype:dose` against `~ genotype` |
| Genes that rise or fall with dose (offered when a factor's levels are all numbers) | `~ genotype + dose`, with dose as a number; Wald test of the dose slope (log2 fold change per unit of dose) |

When to use an LRT, in the help beside the choices: a Wald test compares
exactly two things (KO vs WT, dose 10 vs dose 0) and gives a fold change
for them. An LRT asks whether a whole set of terms matters at once (any
of several doses, an interaction with three or more levels, a time
course) and gives one p-value per gene; the fold change shown is for one
comparison the user picks.

Batch, donors or pairs, when chosen (section 1.2), are added as a term
first (`~ batch + ...`), and to the reduced formula of an LRT too.

**Write my own formula**, for those who know: a design formula
(`~ batch + genotype * dose`), then either a Wald test of a contrast
(a factor and two of its levels, or a coefficient by name, listed from
the design) or an LRT with a reduced formula. Sandhill checks the formula
in R before running (every term is a factor on the card, the design has
full rank, no group without samples) and says what is wrong in plain
words.

Each comparison makes its own results table, named for it.

### 1.2 Method and batch

**Method** (one choice, DESeq2 first):

| Method | What runs |
|---|---|
| DESeq2 | `DESeq()` then `results()` for the comparison, with `lfcShrink(type = "apeglm")` offered as a tick for the fold changes shown |
| edgeR | `filterByExpr`, `normLibSizes`, `glmQLFit`, `glmQLFTest` (the quasi-likelihood pipeline edgeR's authors recommend) |
| limma | `voom` (or `voomWithQualityWeights`, a tick), `lmFit`, `eBayes`, `topTable` |

Each gives the same results table shape (gene, average expression, log2
fold change, p-value, adjusted p-value, plus the method's own columns), so
every Quick Plot works on it, and normalized values (DESeq2's
`vst`, edgeR's and limma's log2 CPM) for PCA and heatmaps.

**Batch** (one choice, "None" first). The batch is one of the sample
factors (section 1.1):

| Choice | What it does | Notes shown |
|---|---|---|
| None | `~ group` | |
| Batch in the model (recommended) | `~ batch + group` for the chosen method | The usual, statistically sound way |
| Pairs or donors in the model | `~ donor + group` | For before/after or matched samples |
| Unknown batches: SVA | `sva::svaseq` estimates hidden factors, added to the model | When batches weren't recorded |
| Unknown batches: RUVSeq | `RUVSeq::RUVg` with empirical control genes (least changed in a first pass), factors added to the model | Alternative to SVA |
| ComBat-seq | `sva::ComBat_seq` corrects the counts, then the method runs on them | Changes the counts; the model choice is usually preferred |
| ComBat-ref | ComBat-seq with the batch of least dispersion as the reference, which is kept as is | Not on CRAN or Bioconductor: its MIT-licensed R code is copied into Sandhill's templates with its notice |

`limma::removeBatchEffect()` is not offered for testing: limma's own help
says it is for plots and clustering, not for the data a test is run on.
It is used, when a batch is set, for the batch-corrected values that PCA
and heatmaps draw, and the plot says so.

Other approaches people use, not built now:
- Random effects for donors or batches: limma's `duplicateCorrelation`,
  or `dream` from variancePartition. Worth adding for repeated measures.
- `variancePartition` to measure how much batch explains, and PCA coloured
  by batch, as a check before choosing (the PCA plot gets a "colour by
  batch" choice now).
- ComBat (not -seq), for log-scale or microarray data, and Harmony, fastMNN
  and others, which are for single-cell data.

**Checks before it runs, in plain words:** whole-number counts only
("These look normalized: DESeq2, edgeR and limma-voom need raw counts");
at least two samples in each group being compared; a batch that isn't the
same as the groups (confounded: "Every control is batch 1, so batch and
group can't be told apart"); at least two samples per batch for
ComBat-seq/ComBat-ref.

**Results:** a new table on the card, `<counts>_<method>_<higher>_vs_<lower>`,
recognised as results with the comparison already filled in, shown in the
Data Explorer, and the Make Plots choices for it. The sentence says the
method, the design and how many genes changed. Gene symbols carry over.
`steps.R` records it, and the methods text names the method, design,
batch handling and package versions.

**Packages:** DESeq2, edgeR, limma, apeglm, sva and RUVSeq install on
demand from Getting Ready, as the gene symbol packages do (one row, "For
finding changed genes", asking which R library).

## 2. Compressed files
- Gzipped tables (`.csv.gz`, `.tsv.gz`, `.txt.gz`, `.tab.gz`, as GEO
  gives them) open like their uncompressed forms: dropped, chosen,
  imported as a sample sheet, or added to a session. R reads them
  directly; nothing is unpacked on disk.
- Archives (`.zip`, `.tar`, `.tar.gz`, `.tgz`, like GEO's `_RAW.tar`):
  opening one lists the tables inside (gzipped ones too) with ticks; the
  ticked ones are copied out into the session folder and opened. The
  archive itself is never changed.
- When the ticked files are one per sample, each a gene column and a
  count column (as in many `_RAW.tar` files), Sandhill offers **Combine
  into One Counts Table**: one column per sample, named from the file
  names, genes matched by ID, and says how many genes every file had.

## Settled rules this changes
- `docs/decisions/window.md`: Find Changed Genes, its methods and batch
  choices; gzipped tables.
- `docs/decisions/licences.md`: ComBat-ref's R code (MIT, xiaoyu12/Combat-ref)
  is copied into the templates with its licence notice.

## Checks
- Template tests with real R on `sandhill-sample-real`'s GSE159851 counts:
  each method gives a results table whose top genes agree with running the
  package directly; batch choices change the design as described; the
  refusals above.
- A gzipped GEO table loads and is recognised the same as unzipped.
- App tests: the method and batch choices reach the request; the new
  results table appears on the card with its comparison.

## 3. The Guide's Find changed genes page, redesigned (2026-12-15)

Status: **answered and built** on 2026-12-15 (F1–F7, every
recommendation: option C; "Answers" and "As built" below). Written on
2026-12-15 after his "这个find changed genes页面有点乱，能否重新设计一下"
(this Find changed genes page is a bit messy; can it be redesigned?), with a
picture of step 7 of a Bulk RNA-seq Guide while it ran. Design only: no
code has changed. Drawings, light and dark, at real size:
`docs/design/ui/find-changed-genes/` (`build.py` makes them; `now/` holds
the pictures of today's page). The page with the drawings and the
questions, in Chinese: `docs/design/ui/find-changed-genes/questions.html`.

### 3.1 How the page was looked at

- A test app with its own temporary home and its own background program,
  on This Mac, R 4.6.2, built from main (b843ea62, after e19253c5's design
  check).
- Human data only, GEO's GSE52778 (airway smooth muscle cells):
  - the 18-sample test table (the 8 samples repeated under made-up names;
    the second and third copies have the same counts) with the factors
    treatment, cell_line, GEO sample, group and a made-up batch, for the
    two-factor choices in Juanjose's picture;
  - the 8 samples themselves, already run, for the finished step and for
    designs that can't run (each treatment and cell_line pair has one
    sample).
- Seven states pictured, light and dark, in a 1,700 × 1,400-point window
  with the right column and the Console hidden, as in his picture (the
  screen was locked, so the app drew its own windows): not run with the
  choices closed; the choices open with two factors; running; a failed
  run; finished; finished with Change… open; designs greyed by the design
  check.
- The failed run came from the made-up copies (identical counts leave
  DESeq2 no spread to fit: "all gene-wise dispersion estimates are within 2
  orders of magnitude"). His data would not fail that way; what the picture
  shows is how an error is said (item 15).

### 3.2 What makes it look busy

The page is short before a run: the explanation, What this step makes, the
comparisons and the cutoffs. The sprawl is the comparison choices, which
open from Change… ▸ Comparison and Method (or an agent's suggestion's
Apply, `app/src/quick/guided/ai.rs:298`) and then **stay open and pressable
while the step runs and after it** (`q.show_differential` is never cleared).
His picture is exactly that: the step running, every choice still on the
page. `form.rs` below is `app/src/quick/view/differential.rs`, `view.rs`
`app/src/quick/guided/view.rs`, `de.rs` `app/src/quick/differential.rs`,
`guided.rs` `app/src/quick/guided/mod.rs`.

Said more than once, or longer than it needs:

1. **What this step makes** lists five outputs as a heading, two
   subheadings and five name-and-line pairs, ten lines in all (`view.rs`
   `preview`, line 3282).
2. **The comparisons line** lists every comparison with its joined group
   names: "Compares dexamethasone_N61311 vs untreated_N61311,
   dexamethasone_N052611 vs untreated_N052611, …" (`guided.rs:650`
   `comparisons_text`); with 18 samples and two factors it is two lines of
   names nobody reads.
3. **The cutoffs line** says the fold change twice: "more than 2-fold
   (|log2 fold change| above 1)" (`guided.rs:512` `cutoffs_text`).
4. **After a run, Change… shows the comparison twice**: "Compares
   dexamethasone vs untreated." above the choices and "DESeq2 ·
   dexamethasone compared with untreated" over the results.
5. **A design that can't run says why under every greyed design**: with
   two factors and one sample per pair, the same sentence four times, and a
   fifth time in the footer (`form.rs:333–384`, the reasons from
   `crates/daemon/src/quick/differential_design.rs`).
6. **"Comparisons to test" offers each pair both ways** (dexamethasone vs
   untreated, untreated vs dexamethasone) as two ticks (`form.rs:393`).
7. **"4 results tables."** stands on its own line under the designs, apart
   from the comparisons line that says the same (`form.rs:405`).

Words a biologist has to translate:

8. **"First factor (genotype for two factors)" and "Second factor, if
   needed (dose or treatment)"** label the factor rows whatever the factors
   are called (`form.rs:308, 312`).
9. **The designs' names are fixed words**: "Effect of genotype at each
   dose" when the first factor is treatment and the second cell_line
   (`de.rs:401–507`). The names appear only on this form; the report,
   methods and `steps.R` use the formula.
10. **Every design shows its formula and its test** ("~ group_2 (group_2
    joins treatment and cell_line); Wald test"), five formulas at once.

Layout:

11. **One column, the whole width.** The form's notes (`form.rs` `note()`)
    have no reading width: the Wald and LRT paragraph runs as one line of
    about 1,150 points, and the right side of the step stays empty (the
    30% notes column only shows once the step has run).
12. **Seven batch buttons in a row** and their line under them
    (`form.rs:420–465`); Batch in the model adds a row of factors.
13. **Every heading, note and button is 6 points from the next**
    (`look::GAP_6`); headings ("Method", "Batch handling") are muted, like
    the notes, so nothing groups.
14. **The choices stay pressable while it runs**: what a press then
    changes is unclear (it applies to the next run).

When something goes wrong:

15. **R's error is shown raw, twice**: in red on the page, with R code
    ("dds <- estimateDispersionsGeneEst(dds)"), and again in the footer
    (`view.rs:1928–1936` and the footer's line).

Shared by more than this page:

16. **The form is Explore a Table's too** (`form.rs`
    `find_changed_genes`, with "Set Up a Comparison…" and Hide Setup when
    there is no Guide).
17. **ATAC-seq and ChIP-seq / CUT&RUN / CUT&Tag add "Normalise by"** with
    one to two long lines (`form.rs:138–190`).

### 3.3 What every option does

These follow the rules already answered (Q1335–Q1340: each thing said
once, a finished step's explanation folded under About this step), so all
three options share them:

- **Run closes the choices.** While the step runs the page shows its title,
  its explanation and one line of what is running: "DESeq2 · dexamethasone
  vs untreated within each cell_line · 4 results tables · no batch
  correction · changed: adjusted p below 0.05 and more than 2-fold" (14).
  Drawing `all-running`.
- **What this step makes in one sentence** at the end of the explanation:
  "For each comparison it makes a volcano plot, an MA plot and a heatmap,
  and two tables: all results and the changed genes." (1). It folds with
  the explanation under About this step once the step has run (Q1336).
  `preview()` draws What this step makes for every step; following Q1340,
  every step's list would become its sentence, not this step's alone.
- **The comparisons in one line**: "4 comparisons: dexamethasone vs
  untreated within each cell_line." with Show all 4 for the list (2); the
  cutoffs as "Changed: adjusted p below 0.05 and more than 2-fold." (3).
- **After a run, the comparison said once**, on the result's line (4).
- **A greyed design's reason once**: each different reason once, above
  the designs it greys, with the design that can run (e19253c5's rule:
  they stay visible and greyed, with the reason and what would work) (5);
  the footer says "Choose a design that can run".
- **One tick per pair, with Swap** for its direction (6); the count of
  results tables joins the comparisons line (7).
- **Every line within the reading width** (11).
- **An R error in one plain line**, "Find changed genes stopped: DESeq2
  could not fit the counts.", with R's own message folded under it, said
  once on the page; the footer says only that it stopped (15). A failed
  run opens the choices again, under that line, so they can be changed.
- **The labels "Compare" and "Within each"** for the two factor rows (8),
  and the designs named from the factors (9), if F4 is answered A:
  "dexamethasone vs untreated within each cell_line" for "Effect of
  genotype at each dose", "dexamethasone vs untreated, the same in every
  cell_line" for "Genotype effect, the same at every dose", "Does
  dexamethasone act differently by cell_line?", and so on.
- **"Batch handling" keeps its name**: an agent's suggestion names the
  choice by it (`crates/proto/src/guide_ai.rs`, `BATCH`).

### 3.4 Option A: the same page, each thing said once

Drawings `a-ready`, `a-grey`, `all-running`.

- **Changes:** the common changes above, nothing else. The choices stay in
  one column, in today's order: Method, What do you want to find?, the two
  factor rows, the designs, Batch handling.
- **Removed:** the repeats (1–7).
- **Folded:** the Wald and LRT paragraph, behind a "Wald or LRT?" link
  beside Ready-made design / Write my own formula.
- **Kept as settled:** every design keeps its formula, test and line on
  when to use it (2026-11-19); the seven batch buttons.
- **Against the rules:** none.
- **After a run**, Change… shows the same choices above the results.
- **With F3 and F5:** answered A, the formula and its line show under the
  chosen design only, and Batch handling becomes a menu in the same place.
  Option A has no conflict with the settled rules only if F3 and F5 are
  answered B.
- **What it leaves:** with two factors the page is still about 30 lines of
  choices in one column, and the right side stays empty (his "right side
  blank").

### 3.5 Option B: four rows, each with its menu

Drawings `b-ready`, `b-menu`, `all-running`.

- **Changes:** the choices become one group of four rows (`look::group()`):
  Method (DESeq2, fold changes shrunk with apeglm), What to find (the
  chosen design, its formula and how many results tables), Batch handling
  (None, its line), Changed when (the cutoffs). Each row's menu holds that
  row's choices: What to find's menu has the two factors at its top, the
  designs with their formulas, greyed designs with their reason once, and
  Write My Own Formula…, which opens the formula's rows in place.
- **Removed:** the comparison choices and the cutoffs as two separate
  panels behind Change… (they are the same four rows). After a run, Change…
  shows the same four rows above the results.
- **With F3 and F5:** its rows are menus whatever F5's answer; F3 answered
  B adds each design's line on when to use it to its menu item.
- **Folded:** everything but the chosen values, into the menus.
- **Against the rules:**
  - 2026-11-19, "each showing the formula and test it runs and one line on
    when to use it", with the Wald and LRT help "beside the choices": the
    other designs' formulas show only in the menu, their lines on when to
    use them nowhere until chosen.
  - e19253c5: greyed designs stay visible only while the menu is open.
  - Q1335 A (everything shown): the choices are one click further away.

### 3.6 Option C: the choices at the left, their help at the right (recommended)

Drawings `c-ready`, `c-grey`, `c-own`, `c-done-change`, `all-running`.

- **Changes:** before a run the choices show at once, as the other steps'
  choices do (`view.rs:4160`); Change… ▸ Comparison and Method is not
  needed before a run. In the middle column, short: Method's buttons with
  Shrink fold changes beside them; Ready-made design / Write my own
  formula; Compare and Within each; the designs as one list of names (a
  round mark each, the chosen one tinted); Batch handling as a menu. In the
  30% column at the right, from the title down, what the choice means: the
  chosen design (its name, formula, test and when to use it), Wald or LRT,
  and the chosen batch handling's line. Write my own formula puts the
  formula, its test and the contrast at the left, and what the formula may
  use at the right. The cutoffs line ends with a Change… link that opens
  the cutoffs editor in place, so the cutoffs can be changed before a run
  too. After a run, Change… shows the same choices above the results, and
  the right column has the design's help above the passed checks and What
  to look at.
- **With F3 and F5:** F3 answered B puts each design's formula under its
  name in the list as well; F5 answered B puts the seven batch buttons back
  in place of the menu.
- **Removed:** the five formulas under the designs (one, the chosen
  design's, at the right); the batch buttons' row.
- **Folded:** nothing; the other designs' formulas show at the right when
  chosen.
- **Against the rules:**
  - Q919 and Q1336: the 30% column holds a finished step's checks and What
    to look at, and the explanation stays in the middle column. Here it
    also holds the help on the choices, before a run and while Change… is
    open (the explanation stays in the middle).
  - 2026-11-19: the formula and when-to-use line only for the chosen
    design, at the right (asked, F3).
- **Why it is recommended:** it answers all three things in his picture
  (the long single column, the same jargon five times, the empty right
  side) and keeps every choice one click away, as option A of Q1335 did for
  the results.

### 3.7 What else uses this page

- **Explore a Table** shares the form (16): asked (F7). If it changes too,
  it gets the option's middle column; it has no notes column, so option C's
  help sits under the choices there.
- **Bulk ATAC-seq and ChIP-seq / CUT&RUN / CUT&Tag** (17): "Normalise by"
  joins Method as a row of buttons; its lines go to the right column in
  option C and under its row in A and B. Q1340 (every Guide that uses the
  shared step page) applies.
- **Single-cell's Compare conditions** has its own page
  (`app/src/quick/single_cell/compare.rs`) and is not touched.

### 3.8 What each part costs

"Small" is under an hour, "medium" about half a day, "larger" about a day,
each with its tests.

| Change | Where | Size | Tests whose words or parts change |
|---|---|---|---|
| Run closes the choices; the running line | `view.rs` `changed_body`, the run's start | small | a new screen test; `app/tests/guide_ai.rs` (Apply opens the choices) |
| What this step makes in one sentence | `view.rs` `preview`, `explanation` | small | `reads/tests.rs:543`, `reads/quality/tests.rs`, `reads/pipeline/tests.rs` only if the reads pages follow (they say it too) |
| One comparisons line, Show all | `guided.rs:650` | small | `guided.rs` unit tests at :1283 |
| The cutoffs line | `guided.rs:512` | small | `guided.rs` tests at :1584; `app/tests/guided_python_steps.rs:501` and `single_cell/python/compare/tests.rs:49` if single-cell's line follows |
| Each greyed reason once, above the designs it greys | `form.rs:333–384` | small | `crates/daemon/tests/guided.rs` (the reasons' words stay) |
| One tick per pair with Swap | `form.rs:393`, `de.rs` pairs | medium | the pairs' unit tests in `quick/mod.rs` |
| Plain R error, R's message folded | `view.rs:1928–1936`, the footer | small | none found by words |
| Reading width on the form's lines | `form.rs` `note()` | small | none |
| "Compare", "Within each" and designs named from the factors (F4) | `form.rs:308–312`, `de.rs:401–507` (titles become words built from the factors) | medium | `quick/mod.rs:1564–1650` (`ready_designs`) |
| Batch handling as a menu (F5) | `form.rs:420–465` | small | `app/tests/guide_ai.rs:296` keeps "Batch handling" |
| Option B's four rows and menus | `form.rs` (new rows), `view.rs` footer's Change… | larger | the form's screen tests, `guide_ai.rs` |
| Option C's two columns | `form.rs` split into choices and help, `view.rs` step body (the notes column before a run) | larger | `notes_column_tests.rs`, `guide_calm.rs`, a new screen test |

Option A is about a day with its tests; B and C about two days each.
The check aid's `quick de on|off`, `de-method` and `de-first` keep
working; a `de-second` and `de-design` would let the screen tests and
pictures pick the rest without a click.

### 3.9 Questions for Juanjose

Tagged F1–F7 on the page; their Q numbers are given when the answers are
recorded.

- **F1. Which page?** A. Option A, the same page said once. B. Option B,
  four rows with menus. C. Option C, the choices at the left and their help
  at the right (**recommended**). D. Keep today's page.
- **F2. While it runs?** A. Run closes the choices to one line of what is
  running (**recommended**). B. The choices stay open, as today.
- **F3. The designs' formulas?** A. Only the chosen design's, with its
  line on when to use it (**recommended**; option C puts them at the
  right, B under its row, A under the chosen design). B. Under every
  design, as settled on 2026-11-19.
- **F4. The designs' names?** A. Made from your factors ("dexamethasone vs
  untreated within each cell_line") (**recommended**). B. The fixed words,
  as today ("Effect of genotype at each dose").
- **F5. Batch handling?** A. A menu showing the chosen one and its line
  (**recommended**; it applies to options A and C, B's rows are menus
  anyway). B. Seven buttons, as today.
- **F6. A design that can't run?** A. Each different reason once, above
  the designs it greys, with the design that can run (**recommended**).
  B. Under each greyed design, as today.
- **F7. Which pages change?** A. The Guides that use this step (Bulk
  RNA-seq, ATAC-seq, ChIP-seq / CUT&RUN / CUT&Tag) and Explore a Table,
  which shares the form (**recommended**). B. The Guides only.

### 3.10 Answers (Juanjose, 2026-12-15)

- **F1:** C. The choices at the left, their help in the 30% column at the
  right.
- **F2:** A. Run closes the choices to one line of what is running.
- **F3:** A. Only the chosen design's formula and when-to-use line.
- **F4:** A. The designs named from his factors and their levels.
- **F5:** A. Batch handling as a menu.
- **F6:** A. Each different reason once, above the designs it greys.
- **F7:** A. The Guides that use this step (Bulk RNA-seq, ATAC-seq,
  ChIP-seq / CUT&RUN / CUT&Tag) and Explore a Table.

### 3.11 As built (2026-12-15)

Option C with F2–F7 A, in the Bulk RNA-seq, ATAC-seq and ChIP-seq /
CUT&RUN / CUT&Tag Guides and Explore a Table (F7), on main 73a596f9
(with Q1368's cutoffs in the Volcano and MA Options…, which stay as they
are beside the step's own cutoffs line).

- **The form** (`app/src/quick/view/differential.rs`) gives its choices
  and their help apart (`DeView`). The Guide puts the help in the 30%
  column before a run (its own split: a step that hasn't run has no
  notes column) and, after a run with Change… open, above the checks;
  narrower than the notes' split, under the choices. Explore a Table puts
  it under the choices (`find_changed_genes_below`).
- **The default design with two factors** is the one the words "Compare
  X, Within each Y" describe (X's levels in each Y), now first and the
  recommended start. The design isn't saved with an analysis (only the
  method, shrinking and the batch handling come back with it), so only
  which design is picked first after choosing a second factor changes.
- **Names** from the factors and levels, including a first factor of
  three or more levels ("each dose against 0 within each genotype"),
  one factor ("Each treatment against untreated", "Any difference among
  the treatment levels") and the dose trend ("Genes that rise or fall
  with dose"). Only this form shows them; designs are still told apart
  by their question, never by name.
- **Greyed designs:** each different reason once, with a warning mark,
  above the list; the designs that can run are the ones not greyed (no
  separate line naming them). e19253c5's second factor that would work
  stays in the reason's own words.
- **The footer** says "The chosen design can’t run with these samples:
  choose one that can." (or "Your formula can’t run with these samples:
  see why above."), "Choose at least one comparison." when nothing is
  ticked, and "Find changed genes stopped." after an error; before a run
  it has no Change…, after it Change… and Hide Choices.
- **A failed run:** an error from R (the daemon passes it on as "daemon
  error: Error in …") is said as "Find changed genes stopped: R reported
  an error." (for DESeq2's dispersion error: "…DESeq2 could not fit the
  counts. The samples in each group may be too alike, such as the same
  counts twice."), R's message under "R’s message", and the footer says
  "Find changed genes stopped."; the Guide's own reasons ("Choose at least
  one comparison first.") are said as they are. With Write my own formula
  and no formula yet the footer says "Write a formula and choose what to
  compare.".
- **What a step makes:** the shared `preview()` is one sentence ("It makes
  three figures (Volcano, MA plot and Heatmap) and two tables (All results
  and Changed genes).") in every step that uses the shared step page,
  after the explanation. The reads and images pages draw their own "What
  this step makes" and keep it.
- **Single-cell** keeps its own cutoffs line (`cutoffs_text`) and its
  own Compare conditions page.
- **Check aid:** `quick de-second FACTOR|none` and `quick de-design N`;
  `guide change` on Find changed genes does what the footer's Change…
  does (it toggled the other steps' choices).

Checks: unit tests (the names and order of the designs, the comparisons
and cutoffs lines, the footer's line after an error) and two screen tests
on made-up counts named for GSE52778's airway samples:
`app/tests/find_changed_genes.rs` (the choices and their help before a
run, the sentence, the cutoffs' Change…, one tick with Swap, the designs'
names with cell_line, the batch menu, Write my own formula, then a real
DESeq2 run: the line of what runs, the finished page and Change… / Hide
Choices) and `app/tests/find_changed_genes_reasons.rs` (one sample per
treatment and cell line: the reason once, the footer, the design that can
run). The finished part of the first is skipped, saying so, when R's
PubOmixR is older than the pinned 0.3.7 (it draws the volcano and MA
plots; a test installs nothing): this Mac's R has 0.3.5, so it was
checked in the test app instead; there, with that R, the page says
after the tables "Volcano was not drawn. Update PubOmixR to 0.3.6 or later
in Getting Ready… MA plot was not drawn. Update PubOmixR to 0.3.7…", and
the test stops on that line (`guide-error`) rather than wait out its time.
`app/tests/figure_options.rs` failed at its Options… preview on b843ea62
and f16b4db1 alike for the same reason: with a library made for the tests
(PubOmixR 0.3.7, DESeq2, IRkernel; `R_LIBS_USER` and `R_LIBS_SITE` point
at it, read only, and `tests/support/recovery.rs` passes them on to the
test daemon) it passes, and so does the finished part of
`find_changed_genes.rs`.
Pictures before and after, light and
dark, on GSE52778: `docs/design/ui/find-changed-genes/built.html`.

### 3.12 Decisions this added

A bullet in `docs/decisions/window.md`, beside Find Changed Genes: the
choices before a run, closed to one line while it runs; each thing said
once (the comparisons, the cutoffs, a greyed design's reason, an error);
the option chosen and its layout; the designs' names and formulas as
answered (F3, F4); Batch handling as answered (F5). If F3 is answered A,
it replaces the 2026-11-19 words "each showing the formula and test it runs
and one line on when to use it"; if F1 is C, it widens Q919's notes column
to the help on a step's choices.
