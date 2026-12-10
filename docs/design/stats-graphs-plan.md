# Statistics and graphs for bench data

Juanjose asked on 2026-12-08: "能否加入像graphpad prism那样的统计作图功能" (can
Sandhill do statistics and graphs the way GraphPad Prism does?), and then
asked for a plan (Q1061). This is the plan, with drawings. **Status:
approved on 2026-12-08** (Q1065 to Q1078, every recommendation; his
answers are near the end). Phase 0, the measured trial, was done on
2026-12-09: its report is the last section, with questions of its own.

What he means: type or paste a small table of measurements, pick a test,
and get a figure fit for a paper with the significance marked on it.

Drawings, light and dark, in [`ui/stats-graphs/`](ui/stats-graphs/):
`drawings.html` (every mockup at its real size; `build.py` makes it), a
picture of each as `-light.png` and `-dark.png`, and the page for
Juanjose, [`stats-graphs-page.html`](ui/stats-graphs/stats-graphs-page.html).
The data in the mockups is made up, on a human study (LNCaP cells given
Vehicle, the androgen R1881, or R1881 with enzalutamide; PSA in the medium
measured in five independent experiments). Every number shown is worked
out from those made-up values, so the tables, sentences and figures agree.

**Read** marks what was read on 2026-12-08, on the web or in Sandhill's
code (section 12 lists every source and says what could not be opened).
Numbers called **proposals** (cut-offs, defaults) are for Juanjose to
approve before the phase that uses them ships, and phase 0 tries them
first. Sandhill's design here is its own: the plan learns from what Prism
and similar tools offer, and copies no tool's name, look, icons or
wording.

## Why

A lab's sequencing sits beside dozens of small experiments: an ELISA, a
count of colonies, tumour sizes over weeks, a dose series, a survival
curve. Each is a few groups and a handful of values. Today those numbers
go from Excel into Prism, a paid program (from 265 US dollars a year for
one person, **read** [G12]) that the person must already know how to
drive: which kind of table, which test, which correction.

The ways this goes wrong are the ones the plan is built against:

- **Wells counted as samples.** Three wells of one culture typed as three
  values. Lazic found this in 12% of one journal issue's papers, with
  another 36% suspected [J5]. "Sample size is where you randomise" [J6].
- **A matched design tested as unmatched,** so the day-to-day differences
  drown the effect; or the reverse.
- **Several t-tests where one ANOVA and a correction belong.**
- **A test picked by a normality test** run on five values, which cannot
  tell anything at that size.
- **Ratios tested as differences.** The drawing `results` shows it: a
  group higher than control in all five experiments, p = 0.08.
- **Bars that hide the data.** 85.6% of 703 papers used bar graphs, with a
  median smallest group of 4 [J1]. JBC asks for scatter plots "whenever
  possible" and does not generally allow bars of mean ± SEM [J3].
- **A figure nobody can redo:** no record of the test, the correction, or
  what the error bars are.

Sandhill already answers most of these inside its Guides: the unit is the
sample, every value is drawn, the test is named with its reason, and the
methods are written. This plan gives the same to any table of numbers.

## A few words used below

- A **group** is a set of values that share a treatment. A **sample** is
  one independent thing measured: an animal, a person, or an experiment
  done on its own day. A **repeat** (a technical replicate) is the same
  sample measured again: wells, fields, lanes.
- **Matched** (paired): the values of different groups belong together,
  because they come from one person or one experiment. A **block** is
  what they share.
- **A test** asks how often a difference this large would turn up if the
  treatments did nothing; that share is the **p-value**. An **interval**
  (95% confidence interval) is the range the true difference plausibly
  lies in.
- **ANOVA:** one test of whether any of three or more groups differs.
  **Multiple comparisons:** asking several such questions at once, which
  needs a **correction** so that the chance of any false alarm stays at
  5%. Dunnett's is the correction for "each group with the control",
  Tukey's for "every pair", Holm's for any chosen set.
- **A rank test** (nonparametric) uses only the order of the values.
- **A fit:** the curve of a given shape that runs closest to the points.
  **IC50 / EC50:** the dose that gives half of the drug's effect.
- **Survival curve** (Kaplan–Meier): the share of people still free of an
  event over time. **Censored:** followed only so far, with no event yet.
- **An engine:** here, the R code that runs the tests and draws the
  figures, used from more than one place.
- **A package:** an add-on to R. **A licence:** the terms a program may
  be used under.

## What exists today that this builds on

Read in the code and the decision files on 2026-12-08.

- **Explore a Table** (`docs/design/quick-tools-plan.md`,
  `app/src/quick/view/`): a table dropped on Start an Analysis ("a table
  someone gave me") opens as a project in the guided layout. Its Guide tab
  has two columns: at the left, 320 points wide, the session's buttons
  (Add Table…, Save Session…, Export…), its tables, and **What we know**:
  one row for each fact, with where it came from ("found in the table",
  "you said", "suggested") and "Still needed" when missing; at the right,
  what can be made (Make Plots, Find Changed Genes, Find Enriched
  Pathways), each button asleep with "Needs…" until its facts are known.
  - It reads `.csv`, `.tsv`, `.txt` and Excel files; the files stay where
    they are; nothing is written beside them until the person keeps the
    session (`.sandhill/quick.json` holds the card; `steps.R` replays
    every run; Export… writes a workbook and `methods.txt`).
  - It recognises five kinds of table, all from sequencing
    (`QuickTableKind`: results, counts, normalised expression, a sample
    sheet, enrichment results). A table of bench measurements is "not
    recognised" today.
  - Its plots and analyses are **requests** to one R file
    (`crates/daemon/assets/quick/quick.R`) run in the session's R, shown
    in the Console; settings go in as data, never as code.
- **Compare groups in the image Guide**
  (`crates/daemon/assets/quick/images/compare.R`): one value per sample;
  Welch's t-test; ANOVA with Dunnett's comparisons; the paired test; the
  experiment as a block; a mixed model; Holm's adjustment across
  measures; a plot that shows every field and every sample. It writes
  `samples.csv`, `comparisons.csv` and a table "laid out for Prism".
- **RT-qPCR's Compare groups** is being built now (phase 2 of
  `western-qpcr-plan.md`). On 2026-12-08 its request (`QpcrCompare`), its
  settings and its four plots were defined, and its numbers on the log
  scale were worked out in the daemon; **the R that runs its tests and
  draws its figures was not yet written** (read in the other thread's
  folder, not changed). Its plan says "the image Guide's Compare groups,
  as built".
- **Figure options and the project's colours**
  (`figure-options-plan.md`, `crates/proto/src/figure.rs`): Options…
  under a figure, the figure drawn again as options change, Keep and
  Cancel; one set of colours for a project (NPG for up to ten groups,
  Colour-blind safe, Your own). Built for the Bulk RNA-seq and ATAC-seq
  Guides only; the image Guide's figures take neither.
- **The plot window's Save** draws a Guide figure again in R at any size
  as PNG, SVG or PDF. Bulk Guides only.
- **The report's slides and scripts** (`report-slides-plan.md`): one R
  script for each figure with named arguments, a script for the whole
  analysis, `methods.txt`. Bulk Guides only.
- **Sandhill's own R:** an environment of its own (`sandhill-r`), made on
  request and filled by named kits of packages; the "plots" kit already
  holds patchwork, cowplot and ggpubr. PubOmixR, Juanjose's figure
  package, is pinned to one commit (0.3.5) and gives the theme and the
  NPG colours.
- **Not there at all:** a table that can be typed into (the data explorer
  and Explore's tables are read-only; nsh's table has no way to edit a
  cell); any test outside the Guides; curves, survival or counts; TIFF.

Four things in the image Guide's Compare groups do not match what its
screen says. They were found while reading for this plan and are not
changed by it (question Q1078):

1. For three or more groups the screen offers a rank test and names
   Kruskal–Wallis; the daemon refuses a rank test unless there are two
   groups, and `compare.R` has no Kruskal–Wallis.
2. The screen says "then Tukey's test"; the app never asks for pairs, so
   Dunnett's test always runs, against the first group in the samples'
   order.
3. With three or more groups the figure's one bracket runs from the first
   group to the last and carries the overall ANOVA's p, which reads as a
   comparison of those two groups.
4. emmeans, multcomp and lme4 are in no kit, so a person meets them only
   as "Missing R packages" after pressing the button.

## The short answer

1. **It lives in Explore a Table** (question Q1065). A table of
   measurements becomes a kind of table Explore understands; What we know
   holds the design; **Compare Groups**, and later Fit a Curve, Compare
   Survival and Test the Counts, are what can be made. **New Table…**
   lets a person type or paste, which Explore cannot do today. A Guide's
   Compare groups gets **Explore This Table**.
2. **Five layouts to start from,** named for what they look like: Groups
   side by side, Two things varied, X and Y, Time to an event, Counts.
   Sandhill reads what it can from the table and always asks the one
   thing it cannot know: **what one row is**.
3. **The test follows the design, as in the Guides,** not a normality
   test: two groups, Welch's t-test; more, ANOVA then Dunnett's or
   Tukey's; matched rows, the paired test or a block; rank tests behind
   Change…, each with when it fits. It runs at once, says the answer in a
   sentence, and warns in plain words when what it assumes does not hold.
4. **Every value is drawn:** dots with the mean and its interval, bars,
   boxes or violins behind them, brackets with p-values or stars, the
   project's colours, Options… as the Guides have them, and Save at a
   journal's width as PDF, SVG, PNG or TIFF.
5. **One engine for this and for every Guide's Compare groups,** grown
   from `compare.R`. It fixes the four mismatches above in one place and
   gives the bench Guides the figure options and scripts they lack.
6. **Almost nothing new to install.** R's own tests, with emmeans and
   multcomp (already asked for by the image Guide) and survival and nlme
   (which come with R). A few small tests are Sandhill's own R, checked
   against published answers.
7. **Each result leaves an R script and a methods paragraph** naming the
   test, the correction and the package versions.
8. **Prism's own files are not read at first** (question Q1075): its
   maker's terms restrict parsing them, and pasting from Prism works.
9. **Six phases.** Phase 0 has no screen: it tries the engine against
   answers written in advance, and measures the grid a person types into.
   Then groups, the Guides and two things varied, curves, survival and
   counts, and a page of panels.

## 1. Where it lives

Four places were weighed. Drawings `results`, `as-document` and
`as-guide` show the same table in the first three.

| | A. In Explore a Table (**recommended**) | B. A file of its own | C. A Guide | D. The Console |
|---|---|---|---|---|
| What it is | a new kind of table in Explore, with New Table… | a new kind of file (a "stats sheet") that opens as a tab in any project | a new row in Start an Analysis, with steps: Your numbers, Your samples, Compare groups, Report | R functions a person calls |
| Built already and used again | the two columns, What we know, "Needs…", reading Excel and CSV, Keep and Recent, Export…, `steps.R`, `methods.txt`, the requests to R | the plot window, the requests to R | Your samples, the notes column, the report | the scripts |
| New to build | the grid to type into; the facts and buttons for measurements | the grid; a file format; a new kind of tab; saving, history and versions for it | the grid; a kind of analysis; a step for each kind of table | nothing on screen |
| Many small tables | one session holds several tables; a session costs nothing until kept | one file each | one project folder each, named before the first number is typed | — |
| Beside other work | a session of its own, which can be kept inside any project's folder | inside any project, beside notebooks | a project of its own | inside any project |
| Fits a bench scientist | yes: it is where "a table someone gave me" already goes | less: it sits with the code files | yes, but heavy for one small table | no: it needs R |

**Why A.** Explore a Table was made for exactly this person and this
moment: someone with a table and no wish to make a project. Its card
already works the way a test should be chosen: each fact shown with where
it came from, and a button that will not wake until the facts it needs
are known. The engine fits too, since Explore's plots are requests to R,
and RT-qPCR's Compare groups is being built as one of those requests. A
costs the least and keeps one way of doing things.

**What A lacks, and how the plan fills it.**

- **Typing and pasting.** Explore reads files and edits nothing. New
  Table… adds a grid (section 2). This is the one new piece of screen.
- **Seeing the numbers, the answer and the figure together.** Explore
  shows tables in the data explorer's tab. A small typed table also shows
  in the Guide tab, beside its figure (drawing `results`).
- **The Guide's manners.** The made thing is drawn as a Guide's step is:
  a title, a sentence, the figures, the table, a notes column with
  warnings first and What to look at, and a bar with Change….

**The doors in.**

- Start an Analysis ▸ "a table someone gave me" takes a dropped file as
  today, and gains **New Table…**. Its line becomes "A table of numbers:
  someone's results, or my own measurements" (**proposal**).
- Start an Analysis ▸ Data from my own experiment ▸ Images, blots and
  qPCR gains a last row, **Other measurements**, which opens the same
  page. A person who measured something with no Guide looks there.
- **Explore This Table** in Compare groups of the image, RT-qPCR and
  Western blot Guides opens the step's per-sample table in Explore with
  its groups, its matching and its test already filled in (section 6).
- A `.csv` or `.xlsx` in any project: Open in Explore a Table from its
  right-click menu (dropping it on Welcome does this today).

**What a project keeps.** As Explore keeps a session today, with three
additions:

```
PSA ELISA/
  tables/psa-elisa.tsv        a table typed in Sandhill (new)
  .sandhill/quick.json        What we know, each test's settings and each
                              figure's options (the last two new)
  results/stats/psa-elisa/    values.tsv, comparisons.tsv (new)
  results/figures/            the figures, as the steps of a Guide save them
  steps.R                     every run, to replay
  scripts/                    one script for each result (new, section 5)
  methods.txt                 on Export…
```

**B stays possible later** (question Q1065, choice D). If tables inside
ordinary projects turn out to matter, a file of its own can be added on
the same engine. **The Console gets nothing of its own:** the scripts run
there, as any R does.

## 2. Data tables

### The layouts

Five, each named for what it looks like (drawing `new-table`). A person
picks one for a new table; for a pasted or dropped table Sandhill picks
it and says so.

| Layout | What it holds | Used for | Phase |
|---|---|---|---|
| **Groups side by side** | one column for each group; one row for each sample or experiment | two groups or more, matched or not | 1 |
| **Two things varied** | rows are one thing (the cell line), columns the other (the drug), with repeats side by side | two factors and their interplay; the same subjects over time | 2 |
| **X and Y** | a dose, a time or another measure in the first column, then one column for each experiment or series | a line, a correlation, a dose-response curve, a standard curve | 3 |
| **Time to an event** | one row for each person: the time, whether the event happened, the group | survival curves | 4 |
| **Counts** | how many fell in each box | responders by treatment, and the like | 4 |

A sixth is read but never offered as a starting grid: **one row for each
measurement** (a column of values and columns that say the group, the
sample and so on). It is how the Guides write their tables and how R
wants them, and it is what every layout becomes inside: one long table
with a value and what it belongs to. The tests and the scripts only ever
see that long table.

### What Sandhill reads, and what it asks

Shown in What we know, each with where it came from:

- **Table:** which layout.
- **Groups:** the names over the columns, or a column's values.
- **One row is** (or, for X and Y, **One column is**): asked, always
  (question Q1067, drawing `table`). Three answers:
  - *A separate sample each time.* The groups share nothing.
  - *One experiment (or person), with every group in it.* The rows are
    matched, and the test compares inside each row.
  - *Repeats of one sample.* Wells, fields, lanes. They are averaged
    first and count as one value. A table that holds only repeats of one
    sample in each group cannot be tested, and Sandhill says so: more
    experiments are needed, not another test.

  Sandhill guesses from the row names ("Exp 1", "Mouse 3", "well A1") and
  from the shape, marks the guess **Guess**, and waits. This is the rule
  RT-qPCR's plain tables follow (Q1055): only the person can say whether
  columns are one sample's wells or separate experiments. Repeats and
  samples together (three wells in each of four experiments) are a
  column that names the sample; the figure then shows each repeat as a
  small faint dot and each sample as a large one, as the image Guide's
  does.
- **Compare with:** the control group. The first column, unless a name
  says otherwise (Vehicle, Control, Ctrl, Untreated, WT, DMSO, Mock,
  siCtrl, 0: **proposal**).
- **Values:** what was measured and its unit, typed once; it names the
  axis.
- **Compare as:** differences (as measured) or ratios (section 3).

### Typing and pasting

- **The grid** is Sandhill's own, in the Guide tab: cells typed into,
  arrows, Tab and Return to move, a name over each column and before each
  row, a spare column and row to grow into, ⌘Z to undo, and copy as the
  data explorer copies. It is for small tables: up to 2,000 cells
  (**proposal**; phase 0 measures typing and pasting at that size).
  Larger tables come from a file and are not typed into.
- **Pasting from Excel** arrives as text with tabs. The reader takes
  decimal commas when the whole paste agrees on them, a `%` after a
  number, thousands marks, and blanks as missing. What it will not guess
  it marks in the cell and lists in the notes: text among numbers
  ("n.d.", "<0.1", ">100"), a number Excel turned into a date, two
  numbers in one cell. Nothing is turned into a number silently, as
  RT-qPCR never turns "Undetermined" into a Cq.
- **Importing a file** works as Explore's drop does today (`.xlsx`,
  `.xls`, `.csv`, `.tsv`, `.txt`): the file stays where it is and is read
  again when it changes. **Edit a Copy** makes it a table of Sandhill's
  own in the session, which can be typed into.
- **Leaving a value out** never deletes it: Leave Out… asks for a reason,
  strikes the cell through, and the methods say which and why. Sandhill
  points at a value far from the rest and never drops one itself, the
  rule the qPCR wells follow (Q1045).
- **No formulas in cells.** What people use formulas for is offered by
  name: compare as ratios; divide each row by its control (which then
  has no spread, and Sandhill says what that does to the test); per cent
  of the largest. Each is recorded as a step, not written over the
  numbers.

### Prism's own files

**Read** in GraphPad's guides and terms [G9, G10, G11]:

- Prism 11 saves `.prism` by default and still opens and saves `.pzfx`
  and `.pzf`. `.pzf` is binary. In `.pzfx` the data tables and notes are
  plain XML, and results, graphs and layouts can be read only by Prism.
  `.prism` "operates much like a zip file", with data as CSV and the
  rest as JSON; no description of it is published.
- GraphPad offers the XML description of `.pzfx` to download, with no
  licence stated.
- Its Terms of Service (in force from 10 June 2025, for purchases before
  12 August 2026) say: "You may not permit any third party to parse any
  proprietary elements of the Product, including, but not limited to,
  proprietary file types such as .pzfx or .prism files, for any
  commercial purpose." This binds the person who holds the Prism
  licence. Sandhill is not commercial, and a lab reading its own numbers
  is not an obvious commercial purpose; but the terms for purchases
  after 12 August 2026 could not be found, and this is a reading by an
  engineer, not by a lawyer.
- Readers exist: the R package pzfx 0.3.1 (MIT; reads and writes
  `.pzfx`), and two young readers of `.prism` (prsmfile 0.1.2 for Python,
  MIT, "reverse-engineered from 75 public files"; prism2R, not on CRAN)
  [R-pzfx, G13].

**Recommended (question Q1075): not at first.** Copying a table in Prism
and pasting it into Sandhill brings the numbers and the names, and Prism
exports any table as text. If Juanjose's lab has many old `.pzfx` files,
a later phase can read their data tables (numbers, names and repeats
only; never results or graphs) with a reader of Sandhill's own in the
daemon, where spreadsheets and XML are already read, after he has read
the sentence above. `.prism` and `.pzf` are left out. Sandhill never
writes a Prism file; the table "laid out for Prism" that the Guides write
is a plain CSV and stays.

## 3. Analyses

### How a test is chosen

From four facts in What we know, never from a normality test (question
Q1068):

| Groups | One row is | Asked for | Test (**the default**) | Behind Change… |
|---|---|---|---|---|
| 1 | — | against a number (1, 100, 0) | one-sample t-test | Wilcoxon signed-rank |
| 2 | separate samples | — | **Welch's t-test** | Student's t-test; Mann–Whitney |
| 2 | one experiment or person | — | **paired t-test** | Wilcoxon signed-rank; ratio paired t-test (as ratios) |
| 3 or more | separate samples | each with the control | **one-way ANOVA, then Dunnett's** | Welch's ANOVA then Dunnett's T3; Kruskal–Wallis then Dunn's |
| 3 or more | separate samples | every pair | **one-way ANOVA, then Tukey's** | Welch's ANOVA then Games–Howell; Kruskal–Wallis then Dunn's |
| 3 or more | separate samples | chosen pairs | **one-way ANOVA, then the pairs with Holm's** | Bonferroni's, Šídák's |
| 3 or more | one experiment or person | any of the three | **ANOVA with the experiment as a block,** then the same comparisons | Friedman's then ranks; a mixed model when a row lacks a group |
| any | repeats inside samples | — | the samples' averages, tested as above | every repeat, with the sample as a grouping (a mixed model) |

These are the image Guide's rules as Juanjose chose them (question 469,
question 515), written out for every design.

- **It runs at once.** As soon as the facts are known the default runs;
  nothing is chosen from a list first. The sentence names the test, and
  Change… shows why it was picked, what else fits with when to use each,
  and what does not fit with the reason (drawing `choose`).
- **Rank tests are never the default.** With 3 samples against 3,
  Mann–Whitney's smallest two-sided p is 0.1; with 5 matched rows, two
  groups compared by signed ranks cannot go below 0.0625. Change… says
  so for the table at hand.
- **Why not pick by a normality test.** With a handful of values such a
  test almost never says no, whatever the truth, and choosing the test
  by its verdict changes the error rates of what follows [J7]. Prism's
  own checklist does not do it either: it offers three ways out
  (transform, a rank test, or the t-test anyway) [G4].
- **As ratios** (question in the card, not a test of its own): the values
  are compared as doublings (log2) and the answer is said as "times the
  control" with its interval turned back the same way. Sandhill suggests
  it, never switches to it by itself, when every value is above zero and
  the spread grows with the size of the values (drawing `results`), or
  when the values are named as a fold, a ratio or a concentration.
- **Across several measures** in one table (three cytokines, each a
  column of its own): each is tested alike, and each p is also adjusted
  across the measures with Holm's method, as the Guides do. Benjamini and
  Hochberg's is the choice for ten measures or more (**proposal**).
- **Two-sided, always.** 95% intervals; 0.05 is used only for the stars.

### Everything it can do, and with what

| Family | What | With | Phase |
|---|---|---|---|
| Describing | n, mean, SD, SEM, 95% interval, median, quartiles, smallest and largest, geometric mean (as ratios), for each group | R's stats | 1 |
| Two groups | Welch's, Student's and paired t-tests; one-sample; Mann–Whitney; Wilcoxon signed-rank | `t.test`, `wilcox.test` | 1 |
| Three or more | one-way ANOVA; Welch's ANOVA; the block; Kruskal–Wallis; Friedman's | `aov`, `oneway.test`, `kruskal.test`, `friedman.test` | 1 |
| Comparisons | Dunnett's; Tukey's; Holm's, Bonferroni's, Šídák's; Games–Howell; Dunnett's T3; Dunn's | emmeans with multcomp and mvtnorm; `p.adjust`; Sandhill's own R for the last three | 1 |
| Checks | spreads compared; values far from the rest; the shape of what is left over, drawn; Shapiro–Wilk from 8 in a group, as information | R's stats | 1 |
| Two things varied | two-way ANOVA with the interplay; each level of one inside each level of the other | `lm`, emmeans | 2 |
| The same subjects again | matched rows as a block; a mixed model when a subject lacks a value | `aov`, `nlme::lme` | 2 |
| Repeats in samples | the samples' averages; or every repeat with the sample as a grouping | `nlme::lme` | 2 |
| Two measures | Pearson's and Spearman's correlation with its interval; a straight line with slope, intercept, R² and its band | `cor.test`, `lm` | 3 |
| Curves | dose and response with four numbers (top, bottom, IC50 or EC50, slope) or three; a saturating curve (Michaelis–Menten, binding); rise or decay to a plateau; two curves compared; a standard curve, and unknowns read off it | `nls` with Sandhill's own starting values | 3 |
| Survival | Kaplan–Meier curves; the log-rank test; median survival; the hazard ratio with its interval | survival (`survfit`, `survdiff`, `coxph`) | 4 |
| Counts | Fisher's exact test; chi-square; the odds ratio and the risk ratio with intervals | `fisher.test`, `chisq.test` | 4 |

Notes on the choices:

- **Dunnett's p must be the same every time.** emmeans and multcomp work
  it out through mvtnorm, whose default method uses random numbers: "the
  default procedure is stochastic" [R-multcomp], so the last digit can
  move between runs. The engine uses mvtnorm's exact method for the few
  comparisons a bench table has, or a fixed seed where it must, so the
  same table always gives the same p. Phase 0 checks this.
- **Unequal spreads with three or more groups:** Welch's ANOVA, then
  Games–Howell for every pair or Dunnett's T3 against the control, which
  is what Prism's guide recommends for fewer than 50 in a group [G5].
- **Curves are fitted to each experiment, then put together** (drawing
  `dose-response`): the unit is the experiment, so three experiments of
  nine doses are 3 values of the IC50, not 27 points. One curve through
  everything is behind Change… for a single experiment. The IC50 is said
  as what it is: the dose halfway between top and bottom, not the dose
  where the response is 50, unless that is asked for.
- **Survival with three or more groups:** one log-rank test of all, then
  the pairs with Holm's.
- **Counts:** a two-by-two table gets Fisher's exact test; larger tables
  chi-square, with a warning and Fisher's when a box expects fewer than
  5. Sandhill asks what was counted: 400 cells from two cultures are not
  400 samples.

### What Sandhill says, and what it warns about

In the Guides' manner: one sentence, then the checks in the notes column,
warnings first, each saying what it found on this table and what to do.

- **The sentence:** the difference (or the ratio) with its 95% interval,
  the p-value, and when it matters a plain reading ("by this test it
  cannot be told from Vehicle"). Never the bare word "significant".
- **Why this test,** in Change…: one line for each fact that led to it.
- **The numbers of samples:** with 2 in a group the test runs with a
  caution that only a large difference can show; with 1 it does not run.
- **Groups that do not vary alike:** the largest SD more than 3 times the
  smallest (**proposal**) warns, and offers ratios when the spread grows
  with the values, Welch's ANOVA otherwise.
- **The shape.** Under 8 values in a group: "too few for a test of their
  shape to tell anything; look at the dots". From 8: what is left over
  after the group means is drawn, and Shapiro–Wilk's p is given as
  information with what to try, never as a switch.
- **A value far from the rest:** pointed at, with Leave Out… and its
  reason; never removed. No outlier test decides.
- **A control with no spread** (every control value exactly 1 or 100):
  "each row was divided by its control. The control then has no spread
  to test against: compare the ratios with 1 instead (a one-sample
  test), or give the values before dividing." This is the Western blot
  plan's fixed-point case.
- **Matched rows with a gap:** which row lacks which group, and that the
  mixed model is used instead.
- **Many comparisons:** how many, and which correction covers them.
- **A curve whose ends are not flat:** "the highest dose is still
  falling: the bottom is a guess, and so is the IC50", with fixing the
  bottom at 0 or the top at 100 as choices.
- **Survival curves that cross,** and fewer than 10 events
  (**proposal**).
- **Per cent near 0 or 100,** and counts tested as measurements.

## 4. Graphs

| Table | Graphs | The default |
|---|---|---|
| Groups side by side | dots; bars, boxes or violins with the dots over them; matched dots joined by a line; repeats as small faint dots behind each sample's large one | dots, the mean a line, its interval a bar |
| Two things varied | the same, grouped side by side; or lines across one of the two things | grouped dots |
| X and Y | points with the fitted line or curve and its band; a tenfold axis for doses | points, the curve |
| Time to an event | stepped curves with a tick at each censored person; the numbers still followed under the axis | curves with ticks |
| Counts | bars of shares, stacked or side by side, the counts written in | stacked shares |

- **Every value is drawn, always.** Bars, boxes and violins go behind the
  dots, never instead of them, up to 200 values in a group
  (**proposal**), after which the dots become a faint cloud.
- **The line and the bar** (question Q1070): the mean with its 95%
  interval, as the RT-qPCR and Western blot figures were approved
  (Q1031). SD and SEM are one click away in Options…, and the median
  with the quartiles for rank tests. The line under the figure always
  says what they are and how many values each group has.
- **The marks over the groups** (question Q1069): one bracket for each
  comparison the test made, stacked so none crosses another, with the
  p-value over it. Stars are a choice in Options…: `*` below 0.05, `**`
  below 0.01, `***` below 0.001, `****` below 0.0001, "ns" otherwise,
  with a line under the figure saying so. A bracket is drawn only for a
  comparison that was tested; the overall ANOVA is never drawn as a
  bracket. The brackets are Sandhill's own drawing in ggplot2, as the
  image Guide's is today; ggpubr and ggsignif are not needed.
- **Exact p-values,** as journals ask ("Give P values as exact values
  whenever suitable" [J2]), written as the Guides write them: two
  decimals, more when small, "< 0.0001" below that.
- **Options…** (drawing `graph-options`) opens in the step's place, as in
  the Guides (Q831): the kind of graph, the line and the bar, the marks,
  the axis (its name, even or doubling or tenfold, its ends), the groups
  (order and names), the text size, a title, and whether the line under
  the figure is drawn. The figure is drawn again half a second after a
  change; Keep, Cancel and Reset to Sandhill's as built.
- **Colours are the project's** (Q832): Sandhill's (NPG for up to ten
  groups), Colour-blind safe, or Your own, in every figure of the
  session. A session of Explore has no Guide record, so its colours are
  kept in its own card (`.sandhill/quick.json`); a table opened from a
  Guide starts with that Guide's colours.
- **No bold, anywhere** (Juanjose, 2026-12-07). PubOmixR's theme.
- **Panels side by side,** two ways:
  - *Several measures in one table* (three cytokines) are drawn as
    panels of one figure, as RT-qPCR draws its targets. Phase 1.
  - *A figure page* (phase 5): the kept figures of a session arranged in
    a grid, lettered a, b, c, at a journal's width. Each panel is drawn
    again at its final size, so the text is one size across the page.
    patchwork (MIT) does the arranging and is in the plots kit already.
- **Saving for a paper** (question Q1076) is the plot window's Save, as
  for the Guides (Q835), with two additions for every figure Sandhill
  draws:
  - **TIFF** beside PNG, SVG and PDF, compressed without loss, at 300,
    600 or 1,200 dots per inch. Journals still ask for it: eLife takes
    TIFF at 300 dpi or more [J4]; JCB wants 300 dpi at least, 600 for
    mixed figures and 1,000 for line art [J8].
  - **Widths by name:** one column (89 mm), one and a half (120 mm) and
    two columns (183 mm), Nature's own widths [J9], beside a typed size.
    A note says what the text will measure at that size; Nature asks for
    5 to 7 points [J9].

  PDF and SVG keep the text as text, so a journal's staff can edit it.
  Colours stay RGB, which Nature recommends and eLife asks for [J9, J4];
  CMYK is left out.

  Today only the Bulk Guides' figures are drawn again by Save; phase 1
  opens that to Explore's figures and phase 2 to the bench Guides'.

## 5. Reproducible

- **`steps.R`** already holds every run of an Explore session as a line
  that replays it. That stays.
- **A script for each result,** written on Script and Methods… and on
  Export…, in the report scripts' manner (`report-slides-plan.md`,
  section 3): named arguments a person can read and change, calling the
  engine's functions from `scripts/sandhill-stats.R`, a copy of the code
  the app ran, so the two cannot drift.

```r
source("scripts/sandhill-stats.R")
compare_groups(
  table = "tables/psa-elisa.tsv",
  groups = c("Vehicle", "R1881", "R1881 + Enza"),   # the columns
  one_row_is = "experiment",        # or "sample", "repeat"
  compare_with = "Vehicle",         # or "every pair", or a list of pairs
  compare_as = "ratios",            # or "differences"
  test = "anova with a block",      # what Sandhill ran; see README.txt for the others
  comparisons = "dunnett",
  left_out = NULL,
  # How it looks (Options… in Sandhill). Change these and run again.
  kind = "dots", line = "mean", bar = "95% interval", marks = "p",
  colours = c(Vehicle = "#E64B35", R1881 = "#4DBBD5", `R1881 + Enza` = "#00A087"),
  text_size = 13, axis = "doubling", axis_name = "PSA in the medium (ng/mL)",
  file = "results/redrawn/psa-elisa-by-group.pdf", width_mm = 89, height_mm = 70
)
```

  It writes into `results/redrawn/`, never over what Sandhill saved, and
  runs outside Sandhill in any R that has the packages named below.
- **A methods paragraph,** written by Sandhill from the record, never by
  an AI, into the notes column's Methods box and `methods.txt`:

  > PSA in the medium was measured in 5 independent experiments, each
  > with every group. Values were compared as ratios (log2). Groups were
  > compared with Vehicle by ANOVA with the experiment as a block,
  > followed by Dunnett's test (two-sided). Figures show every
  > experiment, the mean and its 95% confidence interval. No value was
  > left out. R 4.6.2; emmeans 2.0.5; multcomp 1.4-32; mvtnorm 1.5-0;
  > ggplot2; PubOmixR 0.3.5; Sandhill 0.1.0.

  The versions are read from the R that ran it, as the Guides read
  theirs. The references (R, and each package's own citation) follow.
- **The numbers kept:** `results/stats/<table>/values.tsv` (the long
  table the test saw, with what was left out and why) and
  `comparisons.tsv` (one row for each comparison: the test, the
  difference or ratio, its interval, p, the adjusted p, the sentence),
  with every digit; the screen rounds, the files do not (Q1056).

### The packages, and where they are installed

**Nothing new ships inside Sandhill.** Versions and licences **read** on
CRAN on 2026-12-08.

| Package | Version | Licence | Used for | Installed |
|---|---|---|---|---|
| stats, graphics, grDevices | 4.6.2 | part of R (GPL-2 or GPL-3) | every test not named below; `nls`; TIFF | with R |
| survival | 3.8-13 | LGPL (>= 2) | survival curves, log-rank, hazard ratio | comes with R (see below) |
| nlme | 3.1-173 | GPL (>= 2) | mixed models | comes with R (see below) |
| emmeans | 2.0.5 | GPL-2 or GPL-3 | means and comparisons from a fitted model | on request; the image Guide asks for it already |
| multcomp, with mvtnorm | 1.4-32, 1.5-0 | GPL-2 | Dunnett's and Tukey's exact p | the same |
| ggplot2, ggsci, PubOmixR | as Sandhill pins them | MIT, GPL-3, Juanjose's own | the figures | already asked for by every Guide |
| patchwork | 1.3.2 | MIT | the figure page (phase 5) | in the plots kit already |
| readxl | 1.6.0 | MIT | Excel files | already asked for by Explore |

- **A kit of its own, "statistics":** emmeans, multcomp and mvtnorm (and
  survival and nlme, if phase 0 finds that Sandhill's own R was made
  without the packages that normally come with R). Kits are how
  Sandhill's own R environment (`sandhill-r`) is filled; this one is
  offered on the R and Python page and in Explore's Getting Ready, so a
  person sees what will be installed before pressing Compare Groups,
  instead of meeting "Missing R packages" after.
  (2026-12-09: Sandhill's install list now has a "Statistics" kit with
  emmeans, multcomp and mvtnorm, added for the Guides' Compare groups;
  phase 2 extends that kit with survival and nlme rather than making a
  second one.)
- **Where:** into the R the session uses, by the rules already settled.
  With Sandhill's own R, into that environment and nowhere else. With a
  person's own R, Explore's review asks first and records what Sandhill
  added so it can be taken out again (`explore-next-plan.md`, 1.2).
  Sandhill never updates or removes a package the person already has.
- **Checks and trials** for this plan never install into, change or
  borrow from Juanjose's R libraries: they run in a temporary home with
  an empty library, as the Guides' tests do.

**Why Sandhill's own code for a few small tests, and not more packages**
(question Q1072).

| Left out | State (**read**) | Why |
|---|---|---|
| rstatix 1.1.0 (GPL-2), ggpubr 1.0.0 (GPL >= 2) | active | the popular pair for "test, then brackets". They would bring a second way of doing what `compare.R` does, their own table shapes and wording, and ggpubr's own look over PubOmixR's. What they add that base R lacks is three short tests |
| PMCMRplus 1.9.13 (GPL >= 3) | active | every post-test there is; needs the gmp and mpfr system libraries, the heaviest install read |
| dunn.test, FSA, DescTools | active | each holds Dunn's test; dunn.test's default is one-sided |
| car 3.1-5, afex 1.5-1, lme4 2.1-0, lmerTest | active | other ways to the same ANOVA tables and mixed models; nlme comes with R |
| drc 4.0-0 (GPL-2) | active (2026-09-29) | the usual dose-response package; brings car, gtools, multcomp, plotrix, sandwich and scales for what `nls` fits. It is the answer key in the checks |
| survminer, ggsurvfit | active | survival figures; a stepped line and ticks are little to draw, and PubOmixR's theme is kept |
| ggprism 1.0.7 (GPL >= 3) | active | imitates Prism's look, which this plan must not |

Games–Howell, Dunnett's T3 and Dunn's test are a few lines each on R's
own distributions. Writing them keeps every number explainable in the
step, needs nothing installed, and the published answers and the
packages above make them checkable (section 7). This is the choice
RT-qPCR made for its arithmetic.

All of these are under licences that sit with Sandhill's GPL-3.0-or-later
as separately installed packages; none is copied into Sandhill. If a
later step copied code from one, the file would keep its header and its
notice would ship (`docs/decisions/licences.md`).

## 6. Shared with the Guides

**One engine, recommended** (question Q1073).

**Today** there is one R file for one Guide, and a second Guide about to
need the same:

| | Image Guide | RT-qPCR phase 2 (being built) | This plan |
|---|---|---|---|
| Runs | a separate R, as a job | in the session's R, as a request | in the session's R, as a request |
| Takes | every field, and a design | `samples.tsv`: one value per sample and target, a block | the table, and What we know |
| Tests | `compare.R` | "the image Guide's, as built"; not yet written | section 3 |
| Writes | `comparisons.csv` | `fold-changes.tsv`; columns not yet set | `comparisons.tsv` |
| Figure options, colours | none | defined for its four plots | section 4 |
| Drawn again by Save; scripts | no | to come | yes |

**The engine:** `compare.R` grows into `assets/quick/stats.R`, loaded
with `quick.R`:

- **One input:** the long table (value, group, and what each value
  belongs to) with a design: what the unit is, what is matched, the
  control, the pairs, differences or ratios, the test when it is not the
  default. The image Guide's `ImageComparison` becomes that design, with
  the image-only parts (fewest fields, fewest cells, regions) left with
  the image Guide.
- **One set of tests and corrections** (section 3's table).
- **One output:** `comparisons.tsv` with one set of columns; the sentence
  and the warnings written in one place.
- **One figure** of groups, taking the project's colours and a figure's
  options, with one bracket for each comparison.
- **Two ways to call it,** both kept: a request in the session's R
  (Explore, RT-qPCR, Western blot), and the image Guide's separate R,
  whose driver calls the same functions.

**What that changes.**

- **For a person:** every Guide's Compare groups offers the same tests
  behind Change…, says its answer in the same words, and has **Explore
  This Table**, which opens the step's per-sample table in Explore with
  the design filled in, to try another test or make another figure
  without touching the Guide's own result. The table "laid out for
  Prism" stays for people who use Prism (question Q1074).
- **For the image Guide:** the four mismatches listed above go
  (Kruskal–Wallis exists; Tukey's runs when every pair is asked for; a
  bracket for each comparison; the kit). Its figures take the project's
  colours and Options…, and are drawn again by Save. Its numbers for the
  tests it runs today must not change: phase 2's gate is that the engine
  gives the same `comparisons.csv` as `compare.R` on the image Guide's
  test data, digit for digit, before `compare.R` goes.
- **For RT-qPCR:** its phase 2 needs Welch's test, ANOVA with Dunnett's
  or Tukey's, the paired test and the block, on log2 values, said as a
  fold with its interval. That is the engine's "as ratios" with nothing
  added. Its R is not yet written, so there is a choice of order
  (question Q1077): write it once, as the engine's first piece; or let
  phase 2 finish on `compare.R` and move it in this plan's phase 2.
- **For Western blot** (phases 3 and 4 of its plan): the same as
  RT-qPCR, with the one-sample test for the fixed-point case.
- **For Sandhill:** one place to fix a test, and the answers written in
  advance (section 7) guard every Guide. The cost is that a change to
  the engine can reach four places at once, which is what the gate and
  the known answers are for.

**Not shared:** Find changed genes (DESeq2, edgeR, limma) and single-cell's
Compare conditions. Those are tests for thousands of genes at once, with
methods of their own.

## 7. Checks

### Answers written in advance

Before the engine is written, a file in the repository
(`tests/fixtures/stats-known-answers.json`) holds each example's data,
the call, and the published answer with how close the engine must come.
The engine passes when it reproduces them. Every source below was
**read** on 2026-12-08 and prints the numbers given. Real data is human;
the rest is instruments, generated numbers or other non-living things.
No mouse and no other species: R's best-known examples (ToothGrowth,
PlantGrowth, chickwts, every set in drc) are left out for that reason.

| What is checked | Data | The answer | Source |
|---|---|---|---|
| mean and SD, hard cases | NIST's Michelso (speed of light, 100 values) and NumAcc1 to 4 | mean 299.852400000000, SD 0.0790105478190518; NumAcc exact | [K1] |
| one-way ANOVA | NIST's SiRstv (silicon resistivity, 5 instruments), AtmWtAg, SmLs01 | F = 1.18046237440255 (4, 20); 15.9467335677930 (1, 46); 21 exactly (8, 180) | [K1] |
| a straight line | NIST's Norris; Anscombe's four sets | slope 1.00211681802045, R² 0.999993745883712; slopes 0.500 and intercepts 3.00, r = 0.816 | [K1, K2] |
| a saturating curve | NIST's Misra1d (y = b1·b2·x / (1 + b2·x)) | b1 = 437.36970754, b2 = 3.0227324449E-04 | [K1] |
| paired and one-sample t-tests | Student's sleep data (10 patients) | t = −4.0621, 9 df, p = 0.002833, difference −1.58 (−2.4598858 to −0.7001142); t = 3.413, 19 df, p = 0.002918 | [K2] |
| Wilcoxon signed-rank | Hamilton depression scores, 9 patients | V = 40, two-sided p = 0.03906 | [K2] |
| Mann–Whitney | permeability of human chorioamnion | W = 35, one-sided p = 0.1272 | [K2] |
| Kruskal–Wallis, Dunn's with Holm's | mucociliary efficiency, three groups of people; ozone by month | 0.77143, 2 df, p = 0.68; 29.267, 4 df, p = 6.901e-06; Dunn's pairs 0.000099, 0.00032, 0.01036, 0.02428 | [K2, K3] |
| Friedman's | baseball players' times to round first base, three ways | 11.143, 2 df, p = 0.003805 | [K2] |
| two-way ANOVA, Tukey's | loom data (warpbreaks) | wool F = 3.339, tension F = 7.537; L against H 14.722, p = 0.0011218 | [K2] |
| Tukey's intervals | NIST's handbook, 4 groups of 5 | F = 9.724; 0.29 to 4.47, 1.13 to 5.31 and four more | [K4] |
| Dunnett's | minutes to recover after surgery, by blanket (multcomp's recovery) | b2 − b0 = −7.4667, p < 0.001; b1 − b0 = −2.1333, p = 0.2412 (one-sided) | [K5] |
| Holm's, Bonferroni's | four p-values by hand; ozone by month | 0.01, 0.04, 0.03, 0.005 give 0.03, 0.06, 0.06, 0.02 | [K6, K2] |
| repeated measures | self-esteem of 10 people at 3 times (datarium) | F(2, 18) = 55.469, p = 2.01e-08 | [K7] |
| survival | Freireich's 6-MP trial (42 patients with leukaemia) | log-rank 16.8, p = 4e-05; hazard ratio 4.817 (2.147 to 10.81) | [K8] |
| survival | lung cancer, 228 patients (survival's lung) | median 310 days (285 to 363); by sex 10.3, p = 0.001; hazard ratio 0.5880 | [K9] |
| Fisher's exact | the lady tasting tea | one-sided p = 0.2429 (17/70), odds ratio 6.40832 | [K2] |
| chi-square | party by gender (Agresti); smokers in four groups | 30.07, 2 df, p = 2.954e-07; 12.6, p = 0.005585 | [K2] |
| dose and response | PC-3 (human prostate cancer cells) with thioguanine, from the NCI-60 screen | IC50 2.522415e-06 (2.031172e-06 to 3.161178e-06), a five-number fit | [K10] |

Three gaps, said plainly:

- **No published four-number dose-response fit on human data was
  found.** The engine's four-number fit is checked against drc and nplr
  on the PC-3 data in the checks' own R, and against a curve generated
  from known numbers.
- **Games–Howell and Dunnett's T3** have no printed example among what
  was read; they are checked against rstatix and PMCMRplus in the
  checks' own R, which never ship.
- **No textbook's unpaired t-test on human data** could be opened;
  Welch's test is checked on Student's sleep data against R itself.

### The other checks

- **Gate for the Guides** (phase 2): the engine against `compare.R` on
  the image Guide's test data, digit for digit.
- **Property tests,** by the rule for parsers
  (`property-tests-plan.md`): the reader of pasted text (any table
  written out and pasted back is the same table; nothing that is not a
  number becomes one); recognising a layout (turning a table to the long
  layout and back loses nothing); the brackets (none crosses another).
- **With a real R,** as every daemon feature: each request on a made-up
  table in a temporary home, skipped with a message when R or a package
  is missing; the script a result writes runs outside Sandhill and gives
  the same `comparisons.tsv`.
- **On screen:** the "Needs…" text until a fact is known; the guess that
  waits; a figure drawn again under Reduce Motion; light and dark.
- **Juanjose's acceptance,** at the end of each phase, on human data
  only: a table of his own lab's, and the public sets above. Mouse is
  his to test.

## 8. What is left out at first

- **Tests:** three factors or more; a measure adjusted for another
  (ANCOVA); regression on several measures at once; logistic regression;
  Bayesian tests; tests that decide which values to drop; power and how
  many samples to plan (that belongs to Experiment design); ROC curves;
  agreement between two methods (Bland–Altman); meta-analysis.
- **Curves:** an equation typed by the person; one fit across several
  curves with shared numbers, beyond comparing two IC50s.
- **Graphs:** pie charts, heat maps of small tables, three axes, a break
  in an axis, arrows and text boxes drawn by hand, charts that stay
  editable inside PowerPoint.
- **Tables:** formulas in cells; more than 2,000 typed cells; a workbook
  written back to Excel with its formulas.
- **Files:** Prism's own (section 2).
- **Python:** R only, as Explore a Table is.
- **Servers:** it runs where the session is, which for these tables is
  This Mac; a table on a server works as Explore does there today.
- **The AI:** nothing here needs it. With an agent signed in, the AI
  pane can fill a fact as "suggested", which takes a click before a test
  uses it, as today.

## 9. Phases

Each ships on its own and ends with its check.

| Phase | What | Its check |
|---|---|---|
| **0. A measured trial, no screen** | The engine's tests for groups, in R, against section 7's answers and against `compare.R`. Dunnett's p the same on every run. A grid of 2,000 cells in nsh: typing, pasting and undo, timed. A figure drawn again in the session's R, timed. Whether Sandhill's own R holds survival and nlme. | A report to Juanjose with the numbers, the proposals tried, and anything the plan must change |
| **1. Groups** | New Table… and the grid; pasting; the layout and the facts; What is one row?; Compare Groups for two groups and more, matched or not, as differences or ratios; the checks; the figure with its brackets; Options…; Save with TIFF and the named widths; the script and the methods; the statistics kit | The known answers for phase 1's rows; property tests of the paste reader; Juanjose on a table of his lab's |
| **2. The Guides, and two things varied** | The image and RT-qPCR Guides on the engine, with Explore This Table, the colours, Options… and Save; Two things varied; the same subjects again; repeats inside samples | The gate against `compare.R`; the two-way and repeated-measures answers |
| **3. X and Y** | A line and a correlation; dose and response; the other curves; a standard curve with unknowns read off | Misra1d, Norris, Anscombe, PC-3 |
| **4. Time to an event, and Counts** | Survival curves and tests; counts | Freireich, lung; tea, party |
| **5. Panels, and what was left** | The figure page; Prism's `.pzfx` if question Q1075 says so; what phases 1 to 4 showed was missing | A page of four panels at 183 mm whose text is one size |

Each phase's changed screens are drawn and shown before it is built, as
RT-qPCR's were. Western blot's Compare groups joins the engine in its own
plan's phase.

## 10. Settled decisions this touches

Written into `docs/decisions/` with the date once approved; none is
changed by this plan as it stands.

- `window.md`: Explore a Table gains New Table…, the measurement
  layouts, their facts and buttons; a made thing drawn as a Guide's step
  with its notes column; Start an Analysis gains Other measurements and
  new words for "a table someone gave me".
- `editor-and-kernels.md`: a table that can be typed into, in Explore
  only (the data explorer stays read-only); the plot window's Save gains
  TIFF and named widths, and draws Explore's and the bench Guides'
  figures again; figure options reach those figures.
- `files.md`: what a pasted table's reader takes and refuses; Prism's
  files, whichever way Q1075 goes.
- `licences.md`: the statistics kit and its licences.
- The image Guide's Compare groups (question 469, question 515) keeps
  its rules; its screen and its R are brought into line (Q1078).
- `explore-next-plan.md` and `quick-tools-plan.md`: "Editing values in a
  table" was not included there; it now is, for typed tables.

## 11. Risks

- **The grid.** nsh's table cannot edit a cell, so the grid is new work
  in Sandhill, and a grid that feels wrong is worse than none. Phase 0
  measures it before anything is promised; if it does not hold up,
  phase 1 ships with pasting and files only, and typing follows.
- **A wrong test, confidently said.** A guess about what one row is, or a
  default that does not fit, reaches a paper. Hence the question that
  waits, the reasons in Change…, and the answers written in advance.
- **One engine, four callers.** A fix for one can break another. Hence
  the gate and the fixtures.
- **Random last digits.** Dunnett's p through mvtnorm can differ between
  runs unless the engine pins the method (section 3).
- **Scope.** Prism has 105 built-in curves and decades of tests. This
  plan is the part a bench lab uses weekly; section 8 says what waits.
- **Timing with RT-qPCR phase 2,** which is being built on `compare.R`
  now (question Q1077).
- **Prism's terms** may change again with its new owner (section 2).

## 12. What was read, and what wasn't

All on 2026-12-08. "In full" means the page was opened and read;
"excerpt" means only a search result's lines were seen.

**GraphPad Prism** (graphpad.com; guide pages are titled Prism 11 but
some carry an older footer, so some text may be old)

- [G1] Updates: Prism 11.2.0, 16 November 2026. In full.
  https://www.graphpad.com/updates
- [G2] The eight kinds of data table. In full.
  https://graphpad.com/guides/prism/latest/user-guide/using_data_table_format.htm
- [G3] Features (the list of tests and graphs). In full.
  https://www.graphpad.com/features
- [G4] Choosing a t test; the unpaired t test's checklist; choosing an
  analysis. In full.
  https://www.graphpad.com/guides/prism/latest/statistics/stat_choosing_a_t_test.htm ,
  https://graphpad.com/guides/prism/11/statistics/stat_checklist_unpairedttest.htm
- [G5] One-way ANOVA's choices and its multiple comparisons. In full.
  https://graphpad.com/guides/prism/latest/statistics/stat_options_tab_1wayanova.htm
- [G6] Repeated measures and the mixed model; normality tests; outliers;
  survival's choices; contingency tables; dose-response with a variable
  slope. In full (the hazard ratio and the equal-variance tests as
  excerpts).
- [G7] Stars and the decimals of p; brackets drawn from an analysis. In
  full.
  https://www.graphpad.com/guides/prism/11/statistics/extremely_significant_results.htm ,
  https://www.graphpad.com/guides/prism/latest/user-guide/simple_pairwise_comparisons.htm
- [G8] Export formats and options. In full.
  https://graphpad.com/guides/prism/latest/user-guide/chosing_an_export_format.htm
- [G9] `.pzf`, `.pzfx` and `.prism`. In full.
  https://graphpad.com/guides/prism/latest/user-guide/pzf_vs__pzfx_file_format.htm ,
  https://www.graphpad.com/guides/prism/10/user-guide/prism_file_format.htm
- [G10] The XML description of `.pzfx`. The page, in full; no licence on
  it.
  https://www.graphpad.com/support/faq/prism-xml-style-sheet-and-schema-that-define-the-pzfx-format
- [G11] Terms of Service, in force from 10 June 2025. The PDF, in full.
  https://www.graphpad.com/docs/Prism-Terms.pdf . The terms for
  purchases from 12 August 2026 (Dotmatics) were opened, but their
  software schedule was **not found**.
- [G12] Prices. In full. https://www.graphpad.com/how-to-buy/
- [G13] Readers of Prism's files: pzfx for Python, prsmfile. In full;
  prism2R as an excerpt (its page refused).
  https://pypi.org/project/pzfx/ , https://pypi.org/project/prsmfile/

**Other tools** (each tool's own page, in full): JASP 0.19.3 (AGPL-3.0),
jamovi 2.7 (AGPL-3 with GPL-2+ parts), ggstatsplot 1.1.4 (MIT), DABEST
(estimation plots), PlotsOfData (GPL-3.0), BoxPlotR. What they share and
this plan takes: every value drawn; the answer as a size with its
interval, not only a p; the R shown for what was clicked (jamovi's
"syntax mode").

**R packages:** each package's DESCRIPTION on CRAN, in full
(`https://cran.r-project.org/web/packages/<name>/DESCRIPTION`), for
every package named in section 5 and its "left out" table; [R-pzfx]
pzfx 0.3.1; [R-multcomp] multcomp's and emmeans's reference manuals for
how Dunnett's p is worked out.

**Journals and papers**

- [J1] Weissgerber and others, PLoS Biology 2015, 13:e1002128. In full.
- [J2] Nature Portfolio's reporting summary (April 2023). The PDF, in
  full. https://www.nature.com/documents/nr-reporting-summary-flat.pdf
- [J3] JBC, collecting and presenting data. In full.
  https://www.asbmb.org/journals/author-resources/collecting-and-presenting-data
- [J4] eLife's instructions for authors. In full.
- [J5] Lazic, BMC Neuroscience 2010, 11:5. Abstract.
- [J6] Lazic and others, PLoS Biology 2018, 16:e2005282. In full.
- [J7] Rochon, Gondan and Kieser, BMC Medical Research Methodology 2012,
  12:81. Abstract: testing for normality first "seriously altered the
  conditional Type I error rates", though the overall rates stayed
  acceptable. It supports "not by a pre-test alone", not a ban.
- [J8] JCB's figure guidelines. In full.
  https://rupress.org/jcb/pages/fig-vid-guidelines
- [J9] Nature's final artwork guide. The PDF, in full.
  https://www.nature.com/documents/nature-final-artwork.pdf
- Lord and others, Journal of Cell Biology 2020 (SuperPlots), and Ho and
  others, Nature Methods 2019 (estimation plots): abstracts.
- **Could not be opened:** Cell's, Science's and PNAS's own figure pages
  (all refused), so their widths are not quoted; the text of Krzywinski
  and Altman's "Error bars" (Nature Methods 2013).

**The known answers**

- [K1] NIST's Statistical Reference Datasets; the certified values are
  in each file's heading. https://www.itl.nist.gov/div898/strd/
- [K2] R's own saved example output (`datasets-Ex.Rout.save`,
  `stats-Ex.Rout.save`). https://svn.r-project.org/R/trunk/tests/Examples/
- [K3] DescTools's page for Dunn's test.
  https://andrisignorell.github.io/DescTools/reference/DunnTest.html
- [K4] NIST's handbook, sections 7.4.3.6 and 7.4.7.1.
  https://www.itl.nist.gov/div898/handbook/prc/section4/prc436.htm
- [K5] multcomp's saved demonstration output.
  https://raw.githubusercontent.com/cran/multcomp/master/demo/Ch_Appl.Rout.save
- [K6] The Holm–Bonferroni method, Wikipedia's worked example.
- [K7] Datanovia's lesson on repeated measures ANOVA in R. Whether the
  set is real or made up is not said there.
- [K8] MASS's `gehan` and its saved output; G. Rodríguez's notes.
  https://grodri.github.io/survival/gehan
- [K9] E. Zabor, Survival analysis in R.
  https://www.emilyzabor.com/survival-analysis-in-r.html
- [K10] nplr's vignette.
  https://cran.r-project.org/web/packages/nplr/vignettes/nplr.pdf

**In Sandhill's code:** `app/src/quick/view/` (Explore's Guide and the
card), `crates/proto/src/quick.rs`, `figure.rs`, `guided.rs`,
`imaging.rs`, `crates/daemon/assets/quick/quick.R` and
`images/compare.R`, `crates/daemon/src/quick/setup.rs`, `run.rs`,
`report_bulk.rs`, `images/cells/statistics.rs`,
`app/src/quick/guided/images/view/compare.rs`, `app/src/plot_window/`,
and the RT-qPCR phase 2 work in its own folder (read, never changed).

**Not done for this plan:** no R was run, nothing was installed, and no
Mac app was built. The numbers in the drawings come from the small
arithmetic in `ui/stats-graphs/build.py`, whose Dunnett's values were
checked against the published table (2.67 for two comparisons and 8
degrees of freedom; 2.57 for 10; 2.38 for 20).

## Questions for Juanjose

Each has a recommended choice, first. The page
[`stats-graphs-page.html`](ui/stats-graphs/stats-graphs-page.html) asks
the same questions in Chinese with the drawings.

**Q1065. Where does statistics and graphs for bench data live?**

- **A (recommended): in Explore a Table,** with New Table… to type or
  paste. Why: it is where a table without a project already goes; its
  card is the right place for the design; least to build.
- B: a file of its own, a tab in any project. Why one might: tables
  beside notebooks. Costs: a new file format and kind of tab.
- C: a Guide with steps. Costs: a project folder for every small table.
- D: A now, and B later if tables inside ordinary projects turn out to
  matter.

**Q1066. After groups, which kind of table comes next?**

- **A (recommended): two things varied, and the same subjects again**
  (two-way ANOVA, repeated measures). Why: the nearest to what is built,
  and the commonest after one-way.
- B: X and Y (dose-response, standard curves, a line).
- C: survival curves and counts.

**Q1067. Must Sandhill ask what one row is before the first test?**

- **A (recommended): yes, always, once for each table;** its guess is
  marked and waits. Why: it decides the test, and only the person knows
  it; this is the commonest mistake.
- B: use the guess and show it in What we know, to change afterwards.
  One click fewer; a wrong guess can reach a figure unseen.

**Q1068. How is the test chosen?**

- **A (recommended): from the design, as the Guides do;** rank tests
  behind Change…, each with when it fits; the checks warn in words.
- B: Sandhill runs a normality test first and switches to a rank test
  when it fails. What many people expect; with small groups the
  normality test cannot tell, and rank tests on 3 or 4 values cannot
  reach 0.05.

**Q1069. What goes over the brackets?**

- **A (recommended): the p-value, with stars as a choice in Options…**
  Why: journals ask for exact p-values, and the Guides' figures do this.
- B: stars, with p-values as the choice.

**Q1070. What is the bar, when nothing is chosen?**

- **A (recommended): the mean's 95% interval,** as the RT-qPCR and
  Western blot figures (Q1031). It answers "how sure is the mean".
- B: the SD. It answers "how much do samples differ"; JBC prefers it.
  The image Guide's figure uses it today.
- C: the SEM. The smallest bar and the commonest in old papers; JBC does
  not generally allow it on bar graphs.

Whichever is chosen, the other two stay one click away, and the line
under the figure says which it is.

**Q1071. When a number in the table changes, what happens to the result?**

- **A (recommended): it is worked out again by itself,** half a second
  after the last change, while R is running; otherwise it says "Out of
  date: run it again".
- B: only when a button is pressed.

**Q1072. Which R packages?**

- **A (recommended): R's own tests, with emmeans and multcomp, and three
  short tests written in Sandhill's own R** (Games–Howell, Dunnett's T3,
  Dunn's), checked against published answers. Almost nothing new to
  install.
- B: build on rstatix and ggpubr. Less to write; a second way of doing
  what the Guides do, with its own look and more to install.

**Q1073. One engine for this and for every Guide's Compare groups?**

- **A (recommended): yes.** The image and RT-qPCR Guides move onto it in
  phase 2, behind a gate that their numbers do not change.
- B: keep them apart. Nothing in the Guides can break; every test and
  fix is then written twice or three times.

**Q1074. The Guides' table "laid out for Prism"?**

- **A (recommended): keep it, and add Explore This Table** beside it.
- B: replace it with Explore This Table.

**Q1075. Prism's own files (`.pzfx`, `.prism`)?**

- **A (recommended): not read at first.** Paste from Prism, or export
  from it as text. Why: Prism's terms restrict parsing its files, and
  pasting works.
- B: read the data tables of `.pzfx` in phase 5 (numbers and names only),
  after you have read the sentence from its terms in section 2.
- C: B, and `.prism` too. Its layout is not published; any reader is a
  guess that can break with each Prism release.

Does your lab have many old Prism files? Roughly how many?

**Q1076. TIFF and named widths in the plot window's Save?**

- **A (recommended): for every figure Sandhill draws,** Guides included.
- B: only for these figures.

**Q1077. When is this built, given RT-qPCR phase 2 is being built now?**

- **A (recommended): phase 0 now, beside it;** RT-qPCR phase 2 finishes
  on `compare.R` as planned and moves onto the engine in this plan's
  phase 2. Why: nothing waits on anything.
- B: hold RT-qPCR phase 2's tests until the engine's first piece exists,
  and write them once. Less written twice; RT-qPCR waits.
- C: after Western blot, the whole of this plan.

**Q1078. The four mismatches found in the image Guide's Compare groups**
(a rank test offered for three groups that cannot run; Tukey's named but
Dunnett's run; one bracket carrying the overall p; the packages in no
kit)?

- **A (recommended): fix them with the engine, in phase 2,** and until
  then change only the screen's words so they say what runs. A small
  fix now, the real one once.
- B: fix all four now in `compare.R`, apart from this plan.
- C: leave them until phase 2.

## Juanjose's answers (2026-12-08)

Asked on one page as Q1065–Q1078. He took every recommendation:
1. (Q1065) In Explore a Table, with New Table… to type or paste.
2. (Q1066) After groups: two things varied, and the same subjects again.
3. (Q1067) Sandhill always asks what one row is, once for each table,
   before the first test; its guess is marked and waits.
4. (Q1068) The test is chosen from the design, as the Guides do; rank
   tests behind Change…; the checks warn in words.
5. (Q1069) The p-value over the brackets, with stars as a choice in
   Options….
6. (Q1070) The bar is the mean's 95% interval when nothing is chosen.
7. (Q1071) A changed number is worked out again by itself.
8. (Q1072) R's own tests, with emmeans and multcomp, and three short tests
   in Sandhill's own R (Games–Howell, Dunnett's T3, Dunn's).
9. (Q1073) One engine for this and for every Guide's Compare groups; the
   image and RT-qPCR Guides move onto it in phase 2, behind a gate that
   their numbers do not change.
10. (Q1074) The Guides' table laid out for Prism stays, with Explore This
    Table beside it.
11. (Q1075) Prism's own files are not read at first.
12. (Q1076) TIFF and the named widths in Save, for every figure Sandhill
    draws.
13. (Q1077) Phase 0 now, beside RT-qPCR phase 2, which finishes on
    `compare.R` as planned.
14. (Q1078) The image Guide's four mismatches are fixed with the engine in
    phase 2; until then only the screen's words change, to say what runs.

## Phase 0: the measured trial (2026-12-09)

Built and measured with no screen, as section 9 asks, plus two things
the answers asked for now: the decisions written into `docs/decisions/`
(section 10) and the image Guide's words (Q1078). Its open choices are
Q1097, Q1098 and Q1084 to Q1087, asked on
[`phase-0-page.html`](ui/stats-graphs/phase-0-page.html) in Chinese.

### What was made

- **The known answers,** `tests/fixtures/stats-known-answers.json`: 24
  cases and 123 answers for the tests for groups (section 7's rows for
  phase 1, and the block), each with its data, its design, its source and
  its licence, committed before any engine code. Four tolerances were
  changed afterwards, in a commit of their own that says why (below).
- **The engine's first piece,** `crates/daemon/assets/quick/stats.R`:
  describing, the two-group tests, one-way and blocked ANOVA, Welch's
  ANOVA, Kruskal–Wallis, Friedman's, Dunnett's, Tukey's, chosen pairs
  with Holm's, Bonferroni's or Šidák's, Games–Howell, Dunnett's T3 and
  Dunn's, as differences or as ratios. It is not loaded by `quick.R` yet;
  phase 1 does that.
- **Its test,** `crates/daemon/tests/stats_engine.rs`: every known answer,
  ten of the same tables through `compare.R`, and twenty runs of one
  table after other random numbers. It skips with a message unless
  `SANDHILL_TEST_RSCRIPT` names an isolated R with jsonlite (and ggplot2,
  emmeans and multcomp for the part with `compare.R`).
- Everything ran in the Mac's R 4.6.2 with a temporary library (jsonlite,
  ggplot2 4.0.5, emmeans 2.0.5, multcomp 1.4-32, mvtnorm 1.5-0, and
  PMCMRplus 1.9.13 as an answer key), deleted afterwards. Juanjose's own
  libraries were left out on purpose: Homebrew's R reads its
  `site-library` unless told not to, which every check on this Mac must
  remember.

### The engine against the answers

- **All 123 answers are met.** NIST's certified values: Michelson's mean
  exactly and its SD to 13.9 digits; the silicon F to 13.1 digits, the
  silver F to 10.2, SmLs01's exactly.
- **Two tolerances were wrong, not the engine.**
  - NumAcc4's SD: 10000000.2 has no exact binary form, so the SD of the
    numbers as any program holds them is 0.10000000056, and R's SD equals
    that to 2e-15. No program working in binary can give 9 digits; the
    answer now asks for 8.
  - multcomp's printed one-sided Dunnett limits: its quantile, 2.1816,
    came from mvtnorm's random method at its default error. The exact
    quantile is 2.182684 (multcomp finds 2.18257 with its error set to
    1e-6), so the printed limits are off by up to 0.0017. A published
    answer made with random numbers carries them.
- **Without a printed answer,** checked in the trial's own R: Games–Howell
  equals PMCMRplus to 4e-15; Dunn's with Holm's equals PMCMRplus and
  DescTools' printed table; Tukey's equals R's `TukeyHSD` to 1e-15.
- **Dunnett's T3** differs from PMCMRplus by up to 0.011 (the blanket
  data, groups of 3). PMCMRplus rounds each pair's Welch degrees of
  freedom to a whole number; with them rounded, the engine agrees to
  1e-5. The engine keeps them as they are, as Dunnett (1980) defines the
  test.
- The rank tests also give the Hodges–Lehmann estimate and its interval,
  as `compare.R` does.

### Dunnett's p, the same every time (the plan changes here)

- Section 3 counted on "mvtnorm's exact method for the few comparisons a
  bench table has". There is none for a two-sided t: Miwa's method is
  for the normal distribution only, TVPACK for one-sided regions of up to
  three. mvtnorm's method for t uses random numbers.
- **How much they move,** at mvtnorm's default error (0.001), as
  `compare.R` uses it through emmeans: on the blanket data, over 20 seeds,
  a p of 0.000122 came out between 0.00011 and 0.00013, and a p of
  0.18198 between 0.18187 and 0.18208.
- **A tighter error costs time:** the intervals for 8 comparisons took
  2.7 s at 1e-4 and 25 s at 1e-5, and mvtnorm still warned at 1e-6. Too
  slow for Q1071. mvtnorm 1.5-0's own `seed` makes a run repeatable and
  puts the session's random numbers back, but keeps the wrong digits.
- **What the engine does instead.** Comparisons with one control, in one
  way or in complete blocks, have correlations λi·λj, so Dunnett's
  distribution is an integral over two shared variables. The engine
  takes the control's mean at 64 fixed Gauss–Hermite points and the
  spread with R's `integrate`: no random numbers.
  - It matches a slow double integration to 1e-15 and multcomp within
    multcomp's own error.
  - It matches Dunnett's printed table for two comparisons: 2.67, 2.57
    and 2.38 at 8, 10 and 20 degrees of freedom (2.6728, 2.5683, 2.3787).
  - It matches the blanket demonstration's one-sided p: 0.2412, below
    0.001, and 0.0924 against a printed 0.0925 from the random method.
  - A p takes 5 to 17 ms, an interval 0.08 to 0.32 s.
- **Tukey's** is R's own studentized range (`ptukey`): Tukey–Kramer when
  the groups differ in size, as R's `TukeyHSD` and NIST's handbook do;
  no random numbers. multcomp's exact form gives p up to 0.017 smaller on
  very uneven groups (20, 3, 3 and 15).
- **So phase 1 needs nothing installed:** R's stats alone. emmeans and
  multcomp earn their place with two factors and mixed models (phase 2).
  Q1097 asks about Dunnett's, Q1098 about Tukey's, Q1084 about the kit.

### Against `compare.R`

- On ten tables (Welch's, paired, Wilcoxon's, Mann–Whitney's, one-way
  and blocked ANOVA with Dunnett's, and Tukey's), the engine and
  `compare.R` agree to 1e-14, except Dunnett's: `compare.R`'s random
  method differs from the exact numbers by up to 0.00011 in p and
  0.00093 in an interval.
- Phase 2's gate, "the same `comparisons.csv`, digit for digit", cannot
  hold for Dunnett's rows. Proposal (Q1085): 0.001 for their p, 0.002 for
  their intervals, every other number digit for digit.
- Two more things in `compare.R` for phase 2 (not changed now: RT-qPCR's
  phase 2 is built on it):
  - It sets the seed once, before all the measures, so one measure's
    Dunnett p depends on how many measures ran before it. Run in the
    session's R, as RT-qPCR's requests are, `set.seed` also resets the
    person's own random numbers; `quick.R`'s figure writer guards against
    that, `compare.R` does not. The engine never touches them.
  - With groups named by numbers ("1", "2"), emmeans calls them "group2 -
    group1", and the filter for Tukey's pairs keeps nothing.
- RT-qPCR's Compare groups, built the same day on `main`
  (`assets/quick/qpcr.R`), asks emmeans for Dunnett's the same way
  (`adjust = "mvt"`) with no seed at all: its Dunnett p can change in
  the fourth decimal from one run to the next, and it draws on the
  session's random numbers. Not changed here (RT-qPCR's own file); it
  moves onto the engine in phase 2 with the same gate.

### `survival` and `nlme` in Sandhill's own R

Neither is there. conda-forge's `r-base` 4.6.2 is built with
`--with-recommended-packages=no`; the Core kit brings neither; multcomp
brings survival (with MASS and Matrix) but nothing brings nlme. The kit
names both (`licences.md`). conda-forge's mvtnorm is 1.4-1, without
`pmvt`'s `seed` (CRAN has 1.5-0); the engine does not need it.

### A figure drawn again (Q1071)

In one warm R, the way Explore's requests run: a number changed, the
test run again, the figure built with ggplot2 and written as the PNG the
Guide shows (89 × 70 mm, 200 dots per inch, cairo), 30 times on each
table.

| Table | The test | Figure built | PNG | All (worst) | PDF and SVG, on saving |
|---|---|---|---|---|---|
| 3 groups × 5 experiments, matched, ratios, Dunnett's | 0.057 s | 0.073 s | 0.090 s | 0.22 s (0.30 s) | 0.17 s |
| 6 groups × 8, every pair, Tukey's | 0.014 s | 0.074 s | 0.099 s | 0.20 s (0.27 s) | 0.18 s |
| 4 groups × 500 (2,000 values), Dunnett's | 0.16 s | 0.070 s | 0.12 s | 0.35 s (0.42 s) | 0.21 s |

- Once for each session: 0.47 s to load the engine and ggplot2, and
  0.37 s for the first figure.
- With Q1071's half second of waiting, a new figure shows about 0.7 to
  0.9 s after the last keystroke. Measured on an M1 Ultra while other
  builds were running; the kernel's own round trip is not included.
- PubOmixR's theme was not used (it needs ComplexHeatmap from
  Bioconductor); `theme_classic` stood in for it.

### The grid for New Table…

A throwaway trial (never committed): nsh's `DataTable`, 100 rows by 20
columns (2,000 cells) in a window of 1,650 by 962 points, with one text
box in the active cell, Return to start and end typing, ⌘V spreading
Excel's text from the active cell, and ⌘Z undoing a whole change. Run
on nsh's headless driver with the Mac's Core Text laying the text out,
on the same busy M1 Ultra:

| What | Time |
|---|---|
| Opening the window with the grid | 57 ms |
| A value typed and entered (Return, the value, Return), 20 values | median 33 ms, worst 54 ms |
| One keystroke in the open text box | 0.4 ms |
| Pasting 2,000 cells (CR LF, tabs, blanks, "n.d.", a quoted line break, a decimal comma) | 15 ms |
| Undoing that paste | 9 ms |
| The same at 10,000 cells (500 rows) | paste 18 ms, undo 10 ms, a value 34 ms |

What it shows for New Table… in phase 1:

- **Speed is no concern.** The table makes only the cells in view, so
  2,000 cells or 10,000 cost the same. The proposed limit of 2,000 is
  about what a person types by hand, not about speed.
- **While a cell's text box has the keyboard, nsh's table turns its own
  keys off** (arrows, Tab, Return: `When::NotEditing`). Sandhill binds
  Return, Tab and the arrows in the text box itself, to keep the value
  and move, as the trial does for Return.
- **Typing straight into a selected cell,** as in Excel, needs a text box
  always waiting in the active cell: nsh has no binding for "any
  letter". The trial started typing with Return. Phase 1 draws and
  checks the waiting text box, with the arrows bound by Sandhill.
- **Pasting:** ⌘V, bound while no text box edits, reads the clipboard
  (nsh's `clipboard_string`) and spreads the rows and columns from the
  active cell. Inside a text box a paste is the box's own; one with tabs
  or line breaks can be spread the same way (`on_paste`).
- **Undo** is Sandhill's own list of changes, one step for a whole paste;
  inside a text box ⌘Z is the box's own.
- **Excel's text** is Sandhill's to read (tabs, CR LF, quoted cells with
  line breaks): the reader of section 2, with its property test.
- **Not measured:** drawing on the real screen, Chinese input in a cell,
  and the feel of a held key. They belong to phase 1's screen checks,
  under Reduce Motion and in both themes.

Section 11's fallback (paste and files only, typing later) is not
needed. Q1087 asks to keep typing in phase 1.

### The proposals tried

- **The warning when groups do not vary alike** (the largest SD more
  than 3 times the smallest): with the small groups of bench work it
  fires by chance alone, when every group truly varies alike.

  | Groups | 3 of 3 | 3 of 4 | 3 of 5 | 3 of 8 | 3 of 12 |
  |---|---|---|---|---|---|
  | How often 3× fires by chance | 39% | 21% | 13% | 2.3% | 0.2% |
  | The ratio such groups pass 1 time in 20 | 9.2× | 5.4× | 4.0× | 2.7× | 2.1× |

  For two groups of 3 it fires 20% of the time; for four groups of 3,
  55%. None of the real tables among the known answers reaches 3× (the
  highest, 2.8, is the mucociliary data). Proposal (Q1086): warn above
  the ratio that groups of this size pass 1 time in 20.
- **2,000 typed cells:** fast at 2,000 and at 10,000 (the grid above); a
  limit on typing by hand, not on speed.

### Q1078, done

The image Guide's Compare groups now says what `compare.R` runs, in its
own commit:

- For three groups or more: "A one-way ANOVA runs, then Dunnett's test
  of each group against Vehicle, the first in Your samples" (the group
  named), and the same after a block; never Tukey's.
- Change… offers no rank test for three groups or more, and says rank
  tests run only for two; a rank test chosen earlier says to choose the
  ANOVA.
- Beside the figures, with three groups or more: where a figure shows
  three groups or more, its bracket's p is the overall test's, not a
  comparison of the first group with the last (a figure of two regions
  within samples carries the paired test's p, a real comparison).
- The methods name Dunnett's against that group, never Tukey's, and a
  rank test with pairs is Wilcoxon's signed-rank, not Mann–Whitney (the
  daemon's methods sentence, as the coordinator asked).
- A page test draws three groups and checks the words.

### What the plan changes

1. Section 3 and Q1072: Dunnett's is Sandhill's own exact calculation and
   Tukey's is R's `ptukey`, so Sandhill's own code holds four short tests,
   not three; multcomp and mvtnorm only for the designs phase 2 brings
   (Q1097, Q1098).
2. Section 5: phase 1 installs nothing; the kit (emmeans, multcomp,
   mvtnorm, survival, nlme) comes with phase 2 (Q1084).
3. Section 6: the gate's allowance for Dunnett's rows (Q1085), and
   `compare.R`'s seed and numbered groups fixed with the engine.
4. Section 3: the SD warning by the groups' sizes (Q1086).
5. Section 2 and the risks: the grid holds up, so typing and pasting
   both stay in phase 1, with Return, Tab and the arrows bound by
   Sandhill in the cell's text box and a text box waiting in the active
   cell (Q1087).

## Juanjose's answers to phase 0 (2026-12-09)

Asked on one page as Q1097, Q1098 and Q1084–Q1087. He took every
recommendation:
1. (Q1097) Dunnett's p is Sandhill's own exact calculation: the same p on
   every run, nothing to install.
2. (Q1098) Tukey's with unequal groups is Tukey–Kramer, R's own `ptukey`.
3. (Q1084) Phase 1 installs nothing; the statistics kit (emmeans,
   multcomp, mvtnorm, survival, nlme) comes in phase 2, when two factors,
   repeated measures and mixed models need it.
4. (Q1085) Phase 2's gate against `compare.R` allows 0.001 in a Dunnett's
   p and 0.002 in its interval, the old random method's own error.
5. (Q1087) New Table… in phase 1 takes typing and pasting; Sandhill handles
   Return, Tab and the arrows in the grid, with a text box always waiting
   in the active cell, as in Excel.
6. (Q1086) The "groups don't vary alike" warning uses a limit set by the
   table's number of groups and group sizes, so a false alarm comes 1 time
   in 20 when the groups truly vary alike.

## Phase 1: the changed screens (2026-12-09)

Before phase 1 is built, the screens that differ from the approved
drawings, or that phase 0 and its answers changed, are drawn in light
and dark ([`phase1-drawings.html`](ui/stats-graphs/phase1-drawings.html),
made by `ui/stats-graphs/phase1.py`; pictures `p1-*-light.png` and
`p1-*-dark.png`) and asked on
[`phase-1-page.html`](ui/stats-graphs/phase-1-page.html) in Chinese
(Q1100 to Q1105). Nothing is built until Q1105 says so.

- **`p1-typing`: typing straight into a cell** (Q1087, Q1071). The cell
  picked takes the typing at once and replaces its value; one muted line
  under the grid says the keys: Return keeps it and goes down (Q1100),
  Tab goes right, the arrows move, Escape puts back what was there, a
  double-click changes part of a cell, ⌘V pastes from the cell picked,
  ⌘Z undoes a change (a whole paste at once). The result dims while a
  number is being changed and is worked out again half a second after
  the typing stops.
- **`p1-paste`: cells the paste reader will not guess** (section 2):
  "<0.5", "n.d.", a date Excel made, two numbers in one cell, each
  marked in the grid and said in the notes with what to do. Proposal
  (Q1101): Compare Groups waits until each is a number or left out with
  a reason.
- **`p1-results`: the spread warning by the groups' sizes** (Q1086). The
  approved result, its warning now saying how far apart groups of this
  size spread by chance: for three groups of 5, 3.9 times (Hartley's
  table, 15.5 for the variances, its square root for SDs), against
  R1881's 7.1. Phase 1 works the limit out exactly, by integration, for
  any number of groups and sizes; no random numbers.
- **`p1-gap`: an experiment lacks a group.** With nothing installed in
  phase 1 (Q1084) there is no mixed model. Proposal (Q1102): the
  experiments with every group are tested, the one with a gap still
  shows in the figure, and the notes and methods say it was left out of
  the test and why.
- **`p1-repeats`: what one row is, answered "repeats of one sample"**
  with only repeats in the table: Sandhill says nothing can be tested and
  what would make a test possible. Drawn for the first time; the rule is
  section 2's.
- **`p1-choose`: Change… for phase 1.** Friedman's test followed by the
  rank sums inside each experiment (proposal, Q1103: the smallest p with
  5 experiments is 0.003, against 0.0625 for Wilcoxon's signed-rank
  pairs); Tukey's named Tukey–Kramer for unequal groups (Q1098);
  Dunnett's p "the same on every run" (Q1097); the mixed model shown as
  not fitting yet.
- **`p1-save`: the plot window's Save** (Q1076), for every figure: TIFF
  beside PNG, SVG and PDF, widths by a journal's columns (89, 120 and
  183 mm) or typed, the size the text will have, and 300, 600 or 1,200
  dots per inch. Proposal (Q1104): TIFF starts at 600; PNG stays at 300.
- **`p1-methods`: Script and Methods…** (section 5), in the step's place:
  the methods paragraph written from what ran (Dunnett's p "worked out
  exactly, by numerical integration"; no emmeans or multcomp in phase 1),
  with Copy, and the script that runs it again outside Sandhill, with
  Copy and Save to Project; the references beside them.

### Juanjose's answers to phase 1's screens (2026-12-09)

Asked on one page as Q1100–Q1105. He took every recommendation and
approved the eight drawings:
1. (Q1100) In the grid, Return keeps a value and moves down, as in Excel;
   Tab moves right.
2. (Q1101) No test while a cell cannot be read: Compare Groups waits
   until each marked cell is a number or left out with a reason.
3. (Q1102) A matched table where an experiment lacks a group tests only
   the complete experiments, and says which one was left out and why.
4. (Q1103) After Friedman's test, each group is compared with Vehicle by
   the rank sums within each experiment, with Holm's adjustment.
5. (Q1104) TIFF starts at 600 dots per inch; PNG stays at 300.
6. (Q1105) Approved: phase 1 is built from these eight drawings and the
   answers above.

## Phase 1: groups, as built (2026-12-09)

Built from the eight approved drawings and the answers above, with
nothing installed (Q1084). Each part is a commit of its own.

### What was built

- **The engine** (`crates/daemon/assets/quick/stats.R`), now in the
  session's templates beside `quick.R`:
  - Friedman's test followed by the rank sums within each experiment
    with Holm's (Q1103); the exact limit for the spread warning for any
    group sizes (Q1086); a matched table tests its complete experiments
    and says which was left out and why (Q1102); repeats of one sample
    alone cannot be tested; a cell that isn't a number stops the test
    unless it is left out with a reason (Q1101).
  - `sandhill_compare$run`: reads the table (typed TSV, CSV or Excel),
    tests, draws the figure with ggplot2 (every value, the mean, the
    bar, one bracket for each comparison, plain text), writes
    `results/stats/<table>/values.tsv` and `comparisons.tsv`, and says
    the sentence and the methods. `compare_groups()` with named
    arguments runs the same outside Sandhill.
- **The daemon:** `QuickRequest::CompareGroups` (a live rerun runs
  quietly and isn't added to `steps.R`); `QuickTableKind::Measurements`
  and the table's facts on the card (`MeasureFacts`); the script writer
  (`quick::compare_script`, with `stats.R` copied beside it as
  `scripts/sandhill-stats.R`); `Call::QuickFigureExport`, which draws a
  Compare Groups figure again for Save; the folder mirror copies
  `tables/` and `scripts/` to a kept session.
- **The paste reader** (`quick::paste`): Excel's clipboard text (tabs,
  CR LF, quoted line breaks), decimal commas only when the whole paste
  agrees, and a reason for every cell it won't take as a number (a
  limit, not determined, a date Excel made, several numbers, an
  ambiguous comma). A dot is a decimal point unless the paste agrees on
  commas, so whole numbers with dots between thousands (`12.500`) read
  as decimals.
- **Save, for every figure drawn again** (Q1076, Q1104): TIFF after PDF
  (R draws a PNG; the daemon writes an LZW TIFF with its resolution
  tagged, so it works in an R without TIFF support, as Homebrew's here
  is), widths by a journal's columns (89, 120 and 183 mm) or typed, mm
  beside px, in and cm, TIFF starting at 600 dpi and PNG at 300.
- **The app** (`app/src/quick/measure/`): New Table…; the grid with a
  text box always waiting in the picked cell, Return down, Tab right,
  the arrows, Escape, a double press to change part of a cell, ⌘V
  through the paste reader, ⌘Z a whole paste at once, ⇧⌘Z again,
  Backspace to empty; marked cells and Leave Out… with a reason; What we
  know's measurement facts with the question of what one row is; the
  result page with the figure (opening in the plot window, whose Save
  draws it again), the grid beside it, the comparisons and the warnings
  first; the reruns half a second after typing stops, an older result
  never replacing a newer one; Change…, Options… and Script and
  Methods….

### Checks

- **Known answers:** 28 cells of Hartley's table added before the code.
  The exact limit agrees with 4 to 6 million simulated draws everywhere,
  and with the printed table in 23 cells; in five the printed value is
  off (3 groups on 6 df, 4 on 3, 5 on 3, 5 on 8, 4 on 8), and their
  tolerances were changed in commits of their own that say why. All
  answers pass (`stats_engine.rs`).
- **Compare Groups in real R** (`compare_groups_r.rs`, with an isolated
  test R): the drawings' PSA table gives the drawings' numbers (24.4
  ng/mL, p < 0.0001; F(2, 8) = 54.6; SD ratio 7.1 against a limit of
  3.9); the gap, repeats, an "n.d." cell stopped, and the same cell left
  out with a reason; Friedman's rank sums equal PMCMRplus's
  `frdManyOneDemsarTest` with Holm's (0.00313 and 0.114); the generated
  script, run outside Sandhill with `stats.R` alone, gives the same
  `comparisons.tsv`.
- **Property tests of the paste reader:** a table written back as Excel
  writes it reads the same; nothing that isn't a number becomes one;
  numbers with dot or comma decimals read back the same. 23 tests, no
  counterexample at 10,000 cases.
- **Without a window:** 44 app tests for the grid, the guesses, the
  request and every page's words, and typing into the grid with nsh's
  headless driver (Return, Tab, Escape, ⌘V, ⌘Z, Leave Out…, Change…,
  Options… keeping the keyboard). The plot window's widths and
  resolutions in every unit; TIFF's pixels, tags and LZW.
- **Pictures of the built screens** (a debug app with the check aid,
  light and dark, without R): New Table…; the drawings' table pasted,
  with its four cells marked and the one-row question; repeats of one
  sample, with "Nothing can be tested"; typing with the keys (a value
  kept by an arrow and by Return, one dropped by Escape); and, from the
  drawings' result as `stats.R` returns it (`quick measure-result`), the
  result page, Change…, Options… and Script and Methods…. Without R no
  figure is drawn, so its place says "Drawing the figure…"; the figure
  itself is checked in real R above. The pictures found two faults,
  fixed: Compare Ratios stretched across the notes column, and the
  script lost its indent (a Rust line continuation swallowed the
  spaces, in the saved file too).
- **At the width of this Mac's screen** the window can't be as wide as
  the drawings' (1,890 points), so the grid sits under the figure, not
  beside it, and the comparisons table is below the window's bottom
  edge until the page is scrolled.

### Proposals used, with the value used

- The control names (Vehicle, Control, Ctrl, Untreated, WT, DMSO, Mock,
  siCtrl, 0): one constant, `CONTROL_NAMES` in
  `app/src/quick/measure/guess.rs`.
- No limit of 2,000 typed cells was built: the grid makes only the
  cells in view, so nothing needs it yet.
- Benjamini and Hochberg from ten measures and a cloud past 200 dots
  wait for what uses them (several measures in one table; large
  groups).

### Not built yet, or different from the drawings

- **The Welcome door** ("a table someone gave me" gains New Table…): an
  Explore session can't start without a table yet; New Table… is in a
  session's facts column.
- **A table read in** can't yet be told it is "Measurements by group"
  (the Table fact's choices), and the grid's Import… is off; the new
  table's drop line says "Or add a file with Add Table…".
- **Several measures in one table, as panels** (section 4) and
  **Chosen pairs…** (shown, greyed) come later.
- **Options…** leaves out the dot size, "line at", leaving out marks
  above 0.05, the axis's ends, and the groups' order and names.
- **The "Coming from a Guide" note** keeps the drawn words about Explore
  This Table, which phase 2 builds.
- A table becoming ready by typing (not by an answer) has its first
  result worked out live, so `steps.R` gets its line from the next run
  that isn't live.
- A typed table keeps the name `table-<n>`; there is no way to rename it
  yet.

### Juanjose's answers to phase 1's report (2026-12-09)

1. (Q1125) The rest of phase 1 is finished before phase 2 starts: the
   list above, the capsule round the chosen option that the drawings
   show (in light too), and a typed table's first result in `steps.R`.
2. (Q1126) When the window is too narrow for the grid beside the figure,
   the comparisons table goes straight under the figure and the typed
   grid after it, so the result is seen without scrolling.

## Phase 1: the rest, as built (2026-12-09)

Built on local main after Q1125 and Q1126, each part a commit of its own:

- **Options…, the rest of `graph-options`:** the dots' size (small,
  medium, large); Line at, the mean (with its 95% interval, SD or SEM)
  or the median (with the quartiles), the median by itself for a rank
  test (section 4); Leave out those above 0.05, said under the figure;
  the axis's ends, which crop the view and never drop a value (above 0
  on a doubling or tenfold axis); the groups' order (as in the table, or
  by the mean, lowest or highest first: a proposal, Q1131) and names,
  which change the figure only. The script and `compare_groups()` carry
  them. Drawing them found three faults, fixed: a group's colour
  followed its place once the order changed, brackets could cross each
  other's words (the shorter now lower, sharing a level when they don't
  overlap), and the line under the figure ran past its edges (now
  wrapped).
- **Chosen pairs…** in Change… (three groups or more): each later group
  with an earlier one to tick; the ANOVA then the pairs with Holm's,
  Bonferroni's and Šidák's among the tests that fit. Its known answers
  (two pairs of multcomp's recovery table, worked out with R's own
  `pairwise.t.test` and `p.adjust`) were added first, in a commit of
  their own; the engine meets all 14.
- **The capsule** round the picked choice in Change… and Options…: each
  row of choices on one faint track with the pick raised on it, as the
  pane tabs are (`look.md`), in light as in dark.
- **Q1126:** when the grid can't sit beside the figure, the comparisons
  come straight after the figure and the grid after them, decided from
  the page's middle column's width.
- **A typed table's first result in `steps.R`:** the request may ask to
  be recorded although worked out live; the table's facts note it, so a
  reopened session adds no second line.
- **Renaming a typed table** from its name in the grid's bar: the file
  moves, `steps.R`'s lines name the new file (with a line saying so),
  and a kept session's old copy goes. A name starts with a letter or
  digit and holds letters, digits, spaces, - _ or ., at most 60.
- **The Welcome door:** New Table… beside Choose a File… on Explore a
  Table's page, with a Compare Groups row; "A table someone gave me"
  says "A table of numbers: someone's results, or my own measurements";
  Images, blots and qPCR ends with Other measurements.
- **Tables read from their files:** the Table fact offers Measurements by
  group; the typed grid's Import… adds a file as Add Table… does and
  marks it so; its grid shows the file's cells read-only (the RT-qPCR
  readers' decoding, at most 2,000 rows and 100 columns), each through
  the paste reader; Edit a Copy makes a typed copy to change.

Pictures of the built screens (a debug app with the check aid, light
and dark, without R): Welcome's Explore page with New Table… and the
Compare Groups row, and the new line under "A table someone gave me";
a session from that door; the result with the comparisons under the
figure at this Mac's width (Q1126); Change… on chosen pairs; Options…'
new fields; Script and Methods… with the new arguments; a renamed table;
and a CSV read in, read-only, with its "n.d." marked. They found a
table read in being saved over its file before a run (the daemon
refused it: the file is a link to the person's own), a New Table…
session named by its folder's id, and three wordings; all fixed.

**Several measures in one table, as panels** had no drawing and no
settled shape, so it is drawn (`ui/stats-graphs/phase1b.py`,
`p1b-measures-table` and `p1b-measures-results`) and asked on
[`phase-1b-page.html`](ui/stats-graphs/phase-1b-page.html) as Q1129 to
Q1132; it waits for those answers. The proposal drawn: a table with a
column naming the group, one naming the experiment and a column for each
measure, read or pasted (New Table… keeps one measure); a panel for each
measure on its own axis; one comparisons table with a Measure column;
each p Dunnett's inside its measure, then Holm's across the measures (as
RT-qPCR across its targets), Benjamini and Hochberg's from ten measures.

### Juanjose's answers on several measures (2026-12-09)

Asked on `phase-1b-page.html` as Q1129–Q1132. He took every
recommendation and approved the two drawings:
1. (Q1129) A table of several measures comes from a file or a paste,
   with one column naming the group, one naming the experiment (it may
   be missing) and one column for each measure; New Table… stays one
   measure to a table.
2. (Q1130) As drawn: a panel for each measure, on its own axis, in one
   figure; one comparisons table with a Measure column; each p Dunnett's
   (or the test's own) inside its measure, then adjusted across the
   measures with Holm's, Benjamini and Hochberg's from ten measures; the
   figure marks the adjusted p.
3. (Q1131) The groups' order in Options…: as in the table, by the mean
   lowest first, or highest first (as built).
4. (Q1132) Approved: several measures is built from the two drawings.

### Several measures, as built (2026-12-09)

Built on local main from the two approved drawings, each part a commit
of its own:

- **The known answers first** (`tests/fixtures/stats-several-measures.json`,
  written by `ui/stats-graphs/several_measures_answers.py` from the
  drawing's own Python, apart from the engine): the three cytokines,
  Holm's across their 6 comparisons, and a made-up table of ten
  measures, Benjamini and Hochberg's across its 20.
- **The engine** (`stats.R`): a table with a group column, an
  experiment column (or none) and a column for each measure runs each
  measure through the same test, then adjusts every comparison's p
  across the measures; one `comparisons.tsv` with a measure column and
  `p_across`; one figure, a panel for each measure on its own axis,
  marked with the adjusted p; the methods end with the adjustment. A
  cell that isn't a number stops the run, naming its experiment, group
  and measure, until it is left out; a value is left out by its line
  in the file and its measure. The script and `compare_groups()` carry
  `measures`, `group_column` and `block_column`; its figure is 183 by
  80 mm.
- **Finding the table** in the app, read from a file or pasted (New
  Table… stays one measure; a paste of that shape becomes several): a
  column of words naming the group, one named Experiment, Donor or
  Mouse (or the like) for the experiment, and every other column
  numbers. What we know follows the columns, guesses one row as one
  sample of an experiment when each experiment holds every group once,
  and asks as before.
- **The two pages as drawn:** Your numbers with the table as it is
  (read in, no spare row or column; the first column's name shown),
  What is one row? with the experiment's column, the marked cells,
  Leave Out… and Put Back by line and measure; Compare groups with a
  sentence for each measure, the wide figure, the overall line, one
  comparisons table (Measure on each block's first row, p inside the
  measure and p across the measures) and the footer. What we know says
  Measurements by group, a column for each measure, the column Group,
  a Measures fact and "One sample; Experiment says which experiment";
  the header counts measures, groups and experiments.

Where the drawings were silent, chosen to match them:
- Options… leaves out From, to: each panel keeps its own axis.
- The groups' order by the mean (Q1131) is by the first measure's
  mean, and says so ("By IL-6’s mean, lowest first").
- Change… adds one line: "Three measures, each tested alike; every p is
  then adjusted across all their comparisons with Holm’s (Benjamini and
  Hochberg’s from ten measures)."
- Script and Methods… adds Holm's paper (1979), or Benjamini and
  Hochberg's (1995) from ten measures, to its references.

### Checks

- The engine meets the known answers: every ratio to 1e-6 (relative),
  the intervals to 1e-3 and the p to 1e-4 (the Python's numerical
  integral), in both cases; every p across the measures equals R's own
  `p.adjust` (Holm's, and Benjamini and Hochberg's) to 1e-12.
- Each measure gives what the table of that measure alone gives; an
  "n.d." stops the run, and left out, the methods name "Exp 1, LPS +
  Dex, IL-6"; the script run outside Sandhill writes the same
  `comparisons.tsv` (a temporary R library, deleted after).
- Tests without a window: the table found read or pasted and never in
  groups side by side; the facts; a cell waiting until left out; Edit a
  Copy keeping the columns; both pages' words; Options… without From,
  to; Change…'s line.
- The table as New Table… writes a paste (`tables/table-2.tsv` from
  the test app) run with the script Script and Methods… shows: the
  known answers. Its PDF dropped the β of IL-1β (R's own PDF device),
  so a PDF is now Cairo's when R has it, and the R test fails on that
  warning; the same table written as a paste is in the R test too.
- Pictures with the test app, light and dark, of every screen: the CSV
  read in, a paste with its result, Options…, Change… and Script and
  Methods… (without R, so the result is made up from the known answers
  and no picture shows the figure itself). Laid beside the two drawings,
  they found a spare row and column on a table read in, words placed
  like numbers, the Compare with fact and note saying "the first
  column", the wide figure squeezed into the usual frame, no "No
  warnings", "three" for "3", the test line's order, the figure's name
  (Cytokines by group) and the header of a table read in; all fixed.
  Still different: a table read in shows its numbers as the file has
  them (2189.7, where the drawing has 2,189.7), and the sentences and
  the table keep phase 1's three figures (1.21 times, 0.818 to 1.79)
  where the drawing rounds to two.

### Juanjose on a table of his lab's

Waiting for Juanjose: a table of his lab's measurements, typed or pasted
into New Table…, compared and saved for a paper.

Done on 2026-12-09 (Q1137), in the Mac app built from 843eaee4: Juanjose
tried New Table… with a table of his lab's and reported nothing wrong.
That build has phase 1 without several measures, which came later.

## Phase 2: the Guides, and two things varied

Juanjose said to start phase 2 now (Q1139, 2026-12-09), with phase 1
merged. As section 9 asks, its changed screens are drawn in light and
dark and shown before anything is built; the build waits for his
answers.

### The changed screens (2026-12-09)

Drawn in light and dark ([`phase2-drawings.html`](ui/stats-graphs/phase2-drawings.html),
made by `ui/stats-graphs/phase2.py`; pictures `p2-*-light.png` and
`p2-*-dark.png`) and asked on
[`phase-2-page.html`](ui/stats-graphs/phase-2-page.html) in Chinese
(Q1146 to Q1153). Nothing is built until Q1153 says so. Every study is
made up, on human cells or people, and every number is worked out in
`phase2.py`.

- **`p2-image-compare`: the image Guide's Compare groups on the engine.**
  LNCaP cells on coverslips, 4 a group, 6 fields each, Ki-67-positive
  cells and AR in the nucleus. A bracket for each comparison (never the
  overall ANOVA, Q1078), the project's colours and Options… under each
  figure, the engine's sentences and column names, Holm's across every
  comparison of both measures (Q1147), and Explore This Table beside the
  files. The bar is the mean's 95% interval (Q1146).
- **`p2-image-choose`: its Change…, with Q1078's four fixed.** Every pair
  runs Tukey's; three groups or more can take Kruskal–Wallis then Dunn's
  with Holm's (the smallest p with 4 coverslips a group, 0.003, said);
  the mixed model is worked out with nlme and marked "Needs the
  Statistics kit" until it is installed (Q1148); the image-only settings
  stay, under For images.
- **`p2-qpcr-compare`: RT-qPCR's Compare groups on the engine.** The
  approved screen, with Dunnett's p worked out exactly, the engine's
  column names (p (Dunnett's), p, 3 targets (Holm's)) and Explore This
  Table. Western blot's Compare groups is the same code (Q1149).
- **`p2-explore-from-guide`: Explore This Table, opened** (section 6,
  Q1150). The Guide writes its samples as a table of several measures
  (one row a sample, one column a target) into its results folder; a new
  Explore session reads it, with What we know filled "from the RT-qPCR
  Guide", the Guide's colours, a band saying the Guide's own result is
  not touched, and Open the Guide. The same numbers as the Guide until
  something is changed.
- **`p2-two-way-table` and `p2-two-way-results`: two things varied.**
  LNCaP and PC-3 (no androgen receptor) under the three treatments, 3
  experiments, viable cells after 5 days. The layout card now picked; a
  row for each cell line, a column for each treatment with its repeats
  side by side; What we know names Rows and Columns; "What is each
  repeat?" waits as always, with four answers: a separate culture, one
  experiment holding every place (a block), the same person or culture
  followed down the rows of its column (the same subjects over time, a
  mixed model with the subject as a grouping), or repeats of one
  culture. The result: the interplay first, the
  two-way ANOVA with the experiment as a block, then each treatment with
  Vehicle inside each cell line (Dunnett's), Holm's across the cell lines
  (Q1151); grouped dots with a bracket for each comparison.
- **`p2-same-people`: the same people again, one value missing.** CRP of
  6 people before knee surgery and on days 2 and 7, Person 4's day 7
  missing: with the Statistics kit, a mixed model (each person's own
  level, REML, nlme's degrees of freedom) keeps every value, replacing
  phase 1's leaving the person out (Q1152). With every value there it
  gives the blocked ANOVA's answer.
- **`p2-repeats-question` and `p2-repeats-inside`: repeats inside
  samples** (section 3's rule, no question). Rows whose names repeat (3
  wells in each of 3 experiments) give what one row is a fourth answer, a
  well of an experiment, guessed and waiting; the wells are averaged,
  then the experiments compared inside each; the figure shows each well
  faint behind its experiment; every well, with each experiment's
  culture as a grouping inside its experiment (a mixed model), is behind
  Change…. (A model grouped by the experiment alone would count the
  wells as samples.)

Not drawn: survival and nlme join the Statistics kit already on main
(not a second kit, Q1084); the plot window's Save… and the other
Guides' PDFs use Cairo's PDF when R has it, so Greek letters are kept;
the gate.

### What reading the code found (2026-12-09)

Four things decide what the gate (Q1073, Q1085) can promise:

1. **The image Guide's Holm's** adjusts each comparison across the
   measures on its own (`ave(..., interaction(test, comparison))` in
   `compare.R`): R1881 against Vehicle across the measures, then
   enzalutamide against Vehicle. The engine, RT-qPCR and Explore adjust
   every comparison together. The raw p and the intervals agree; the
   adjusted p does not (in `p2-image-compare`, 0.0004 together against
   0.0001 apart). Q1147.
2. **The image Guide's mixed model** (behind Change…) runs on lme4 by
   maximum likelihood with a normal approximation; nlme by REML with its
   own degrees of freedom gives slightly larger p. The gate cannot cover
   it either way. Q1148.
3. **The image Guide's two-way ANOVA** (`group*second`, comparisons of
   the groups averaged over the second factor) already runs, so it is
   under the gate; its Dunnett's needs the general case when the cells
   are uneven.
4. **Western blot's blocks** may hold several samples of a group on one
   blot. The exact Dunnett's (correlations λi·λj) holds for one-way
   designs and complete blocks, not for those; there the engine keeps
   today's seeded multivariate t, so its numbers stay as they are.
   RT-qPCR's blocks hold one sample a group, so its Dunnett's becomes
   exact. Q1149.

### Juanjose's answers to phase 2's screens (2026-12-09)

Asked on `phase-2-page.html` as Q1146–Q1153. He took every
recommendation and approved the nine drawings:
1. (Q1146) The image Guide's bar is the mean's 95% interval, as every
   other figure; SD and SEM are one click away in Options….
2. (Q1147) Across measures, Holm's adjusts every comparison together,
   as RT-qPCR and Explore do; the image Guide's adjusted p changes, and
   the report and methods say so.
3. (Q1148) The mixed model is nlme's own: REML, with nlme's degrees of
   freedom for small samples, everywhere (the image Guide's every
   field, a matched table with a gap, repeats inside samples, the same
   subjects followed down a column).
4. (Q1149) Western blot's Compare groups moves onto the engine with
   RT-qPCR's, after the Western blot thread's work lands; its uneven
   blocks keep today's seeded multivariate t.
5. (Q1150) Explore This Table opens a new Explore session reading the
   table the Guide writes; Save Session… keeps it in the Guide's
   project folder.
6. (Q1151) Two things varied compares inside each row: each column with
   the control (Dunnett's), then Holm's across the rows; every cell with
   every other, and the main effects, are behind Change….
7. (Q1152) A matched table with a gap uses the mixed model once the
   Statistics kit is in R, so every value counts; without the kit it is
   tested as Q1102 said (only the complete experiments, the one left out
   named), with a line offering the kit. This replaces Q1102's way once
   the kit is installed.
8. (Q1153) Approved: phase 2 is built from the nine drawings and these
   answers. The parts that do not touch `qpcr.R` or the blots code come
   first; RT-qPCR and Western blot move after the Western blot thread's
   work is on main.

## Phase 2, as built (2026-12-09)

Built from the nine approved drawings and Q1146–Q1153; the parts away
from `qpcr.R` and the blots code first, RT-qPCR and Western blot after
the Western blot thread's work reached main (a8725ac2). Each part is a
commit of its own.

### What was built

- **The Statistics kit** gains survival and nlme (Q1084: the same kit,
  not a second); every Guide's PDFs and the plot window's Save… use
  Cairo's PDF writer when R has it, so IL-1β keeps its β.
- **The known answers first** (`tests/fixtures/stats-phase2-answers.json`):
  R's own warpbreaks for two things varied (both models, Tukey's) and
  datarium's self-esteem table for the same people again, F(2, 18) =
  55.469.
- **The engine** (`stats.R`):
  - Two things varied: the two-way ANOVA, with the repeat as a separate
    culture, a block, the same subject down its column (nlme) or
    repeats of one culture; each column with the control inside each
    row (Dunnett's), Holm's across the rows (Q1151); every cell with
    every other and the main effects behind Change….
  - nlme's mixed model by REML with nlme's degrees of freedom (Q1148):
    every field of the image Guide, a matched table with a gap (Q1152,
    with the kit; without it Q1102's way and a line offering the kit),
    wells inside experiments, the same subjects.
  - Wells inside experiments: averaged into their experiment first.
  - Dunnett's for any design through the seeded multivariate t when no
    exact form holds (`dunnett_any`; mvtnorm), the session's random
    numbers put back.
- **Explore a Table:** Two things varied as drawn (the layout, the
  grid's repeats, What we know's Rows and Columns, What is each repeat?,
  the result with the interplay first); a fourth answer to What is one
  row? for repeated names, a well of an experiment; the gap's words.
- **The image Guide on the engine** (`images/compare.R`): its tests,
  SuperPlots (a bracket for each comparison, every field faint, the
  project's colours, the mean's 95% interval; Q1146), Holm's across
  every comparison of every measure (Q1147) and the engine's sentences.
  Change… is a page of its own as drawn (`p2-image-choose`): Compare,
  As, the suggested test with why, Explore's other tests, every field
  with nlme, the tests that do not fit and why, For images, and Use
  This Test. The result as drawn (`p2-image-compare`): one line a
  measure, the test with Change…, the overall tests in one line, the
  comparisons table, Explore This Table and Show in Finder, and
  Options… under each SuperPlot (the bar, the marks, the dots, the text
  size, the project's or colour-blind safe colours; Draw Again).
- **RT-qPCR and Western blot on the engine** (`qpcr.R`, Q1149): Welch's
  or the paired t-test, the ANOVA (with the block when asked) then
  Dunnett's exactly or Tukey's for chosen pairs, a blot's uneven blocks
  by the seeded multivariate t, the fixed point unchanged; the columns
  p (Dunnett's) and p, 3 targets (Holm's), and the check line as drawn
  (`p2-qpcr-compare`). Western blot's Compare groups moved with it.
  Neither needs emmeans now.
- **Explore This Table** (Q1150) in the image, RT-qPCR and Western blot
  Guides: the Guide writes its samples one column a measure
  (`measures-per-sample.tsv`, `relative-expression.tsv`,
  `band-ratios.tsv`) beside its tables; a new Explore session reads it
  with the design filled in, What we know saying "from the … Guide",
  the Guide's colours, the band with Open the Guide, the session named
  "From …", and Save Session… starting in the Guide's project folder.

### Checks

- **The gates** (Q1073, Q1085), recorded from main before each move:
  the image Guide (`tests/fixtures/image-compare-gate.*`) agrees to
  1e-12 in every number but Dunnett's intervals, 0.000005 apart;
  RT-qPCR and Western blot (`tests/fixtures/qpcr-compare-gate.*`, nine
  cases with a blot of uneven blocks) agree exactly but Dunnett's p,
  2e-15 apart, and its intervals, 0.00014 apart. Allowed: 0.001 and
  0.002.
- The known answers to every digit; the mixed model equal to nlme run
  directly; wells equal to averaging by hand; a two-way request and its
  script run outside Sandhill give the same comparisons; Explore's
  engine on RT-qPCR's table gives the Guide's numbers.
- The full runs: the app's 1,087 tests and its other test programs
  pass, but for the two known unrelated failures (the Console's and the
  editor's completion); the root suite passes with the test R, but for
  the image Guide's ANOVA test, which needs PubOmixR (not on CRAN, and
  never borrowed from another R), whose new expectations were checked by
  hand in R instead.
- Pictures of the Explore pages in light and dark from the test app
  (two things varied, wells, the gap with the mixed model, a table
  opened from a Guide), made-up replies, no figure drawn.

### Not built, or different from the drawings

- **"Needs the Statistics kit"** beside the mixed model in the image
  Guide's Change… is not shown: the app doesn't know whether the kit is
  in the project's R. The right column says what needs the kit and
  offers Get the Statistics Kit….
- **Options… under the SuperPlots** changes every SuperPlot alike (one
  panel, opened from any of them); no title, axis or group names yet.
  Draw Again compares the groups again, so the numbers stay the same.
- **Save** is the plot window's Save… (TIFF and the journals' widths,
  as every figure), not a button on the Guide's page.
- **Explore This Table** opens with the Guide's own choices (the
  comparisons, a test picked from the list, ratios, the figure's
  options, Tukey's for RT-qPCR's chosen pairs), so the numbers match;
  every field (the mixed model) and a blot's fixed point need what the
  pooled table no longer has, so Explore starts from the design's own
  test there.
- **RT-qPCR's and Western blot's Change…** still offer their own choices
  (the reference, matched samples, the comparisons); Explore's other
  tests are reached through Explore This Table.
- **Western blot's page** (not drawn in phase 2) keeps its one p column,
  Holm's across the proteins, and gains Explore This Table.
- **The image and RT-qPCR Guides' pages were not pictured in the test
  app:** that needs real microscope images or a PCR machine's export
  run through an R with IRkernel. Their pages are checked by the page
  tests instead.

## Phase 3's changed screens (2026-12-09)

Juanjose started phase 3, X and Y, with "现在开始，先画图" (start now, the
drawings first; Q1173). The drawings are in `ui/stats-graphs/`, made by
`phase3.py` (`phase3-drawings.html`, `p3-*-light.png` and `-dark.png`), and
asked in Chinese on [`phase-3-page.html`](ui/stats-graphs/phase-3-page.html).
The first round's `dose-response` drawing (one curve, three experiments)
stays as it is; these are what it did not show. Every study is made up, on
human cells or people, and every number is worked out in `phase3.py`.

- **`p3-xy-table`: the X and Y table.** Docetaxel on PC-3 and DU145
  prostate cancer cells, 8 doses, 3 experiments with both cell lines in
  each. X in the first column, then each series (a cell line) with its
  repeats side by side, as two things varied lays them out. What we know
  names X (a dose, found from its tenfold steps), Y and the series, and
  suggests the curve; what each repeat is waits, with three answers: one
  experiment with both cell lines (fitted each, put together, compared
  inside each experiment), a separate experiment each time, or wells of
  one experiment (averaged, one curve).
- **`p3-two-curves`: two curves compared, one bottom not reached.** A
  four-number curve for each cell line in each experiment, each IC50 put
  together on the log scale, the two compared inside each experiment (a
  paired t-test on the log IC50s: 13 times, 6.4 to 25, p = 0.004). DU145 is
  still falling at 300 nM, so its bottom (13%, −5.8 to 32) and its IC50 are
  a guess, and the warning says what to do.
- **`p3-curve-choose`: Fit a curve's Change….** How experiments are put
  together, the bottom and top fitted or fixed, what is compared; the
  suggested curve with why, the other curves that fit (three numbers,
  five numbers, a line on the log of the dose), and those that do not
  (rise to a plateau, decay over time, a straight line, a standard curve)
  with why.
- **`p3-line`: a line and a correlation.** HbA1c against mean glucose in
  24 people: the slope with its interval and band, the intercept, R², and
  Pearson's r with Fisher's interval, said together; each person left out
  in turn; Spearman's ρ in Change….
- **`p3-standard-curve`: a standard curve, with unknowns read off.** An
  IL-6 ELISA: 8 standards and a blank in duplicate, 8 patients' sera
  diluted 2 times. Rows with no X are the samples. A four-number curve
  through the standards, each standard read back (95 to 113%), each
  sample's wells averaged, read off and multiplied by its dilution; one
  sample below the lowest standard and one above the highest are said,
  not read off.
- **`p3-decay`: another curve.** MYC mRNA after actinomycin D in HeLa
  cells, 3 experiments: X is a time, so a decay to a plateau is
  suggested, with the start fixed at 100 and the half-life put together on
  the log scale (22 minutes, 20 to 25).

### Questions for Juanjose (phase 3's screens)

Each has a recommended choice, first.

**Q1174. A curve whose end is not reached (the bottom or the top)?**

- **A (recommended): fit it anyway, warn in words with how wide the
  guess is, and offer "Bottom fixed at 0" and "Top fixed at 100" in
  Change…;** Sandhill never fixes an end by itself. Why: fixing an end
  says something about the experiment ("enough drug kills every cell")
  that only the person knows.
- B: fix the end at 0 or 100 by itself. One click fewer; wrong unseen when
  the cells do not all die.
- C: no IC50 until an end is fixed or doses are added.

**Q1175. Two curves compared?**

- **A (recommended): from the experiments:** each experiment's IC50s,
  their ratio with its interval and p, paired when an experiment held
  both. Why: the experiment is the unit (section 3).
- B: Prism's way: one fit through every point and an F test of a shared
  IC50. It counts every point as independent, so its p is much smaller.

**Q1176. Two measures of the same people or samples: what is said?**

- **A (recommended): both together:** the line's slope with its interval
  and band, and Pearson's r with its interval; Spearman's in Change…. Why:
  r says how closely they go together, the slope how much one changes
  with the other.
- B: ask first whether they go together (a correlation) or one predicts
  the other (a line).
- C: the correlation alone, the line behind Change….

**Q1177. A standard curve's line, when nothing is chosen?**

- **A (recommended): suggested from the standards:** four numbers when
  they make an S on the tenfold axis (an ELISA, as its kit says), a
  straight line when they lie on one (BCA, Bradford), saying why; Change…
  has the other.
- B: always four numbers.
- C: always a straight line.

**Q1178. A sample outside the standards?**

- **A (recommended): not read off;** said as "below 3.125 pg/mL" or "above
  400: dilute more and run again", never as 0. Why: the curve is flat at
  its ends, so a value read beyond them can be many times off.
- B: read off by extending the curve, marked as outside.

**Q1179. Each standard read back from the curve?**

- **A (recommended): yes,** with a warning when one is outside 80 to 120%
  of what it is (75 to 125% at the lowest), naming which. Why: a high R²
  can hide a curve that is wrong at its ends.
- B: no; R² alone.

**Q1180. Build phase 3 from these six drawings?**

- **A (recommended): approve,** with the answers above.
- B: change some first (say where).

### Juanjose's answers to phase 3's screens (2026-12-09)

Asked on `phase-3-page.html` as Q1174–Q1180. He took every
recommendation and approved the six drawings:
1. (Q1174) A curve whose end is not reached is fitted anyway, with a
   warning saying how wide the guess is and Change… offering "Bottom fixed
   at 0" and "Top fixed at 100"; Sandhill never fixes an end by itself.
2. (Q1175) Two curves are compared from the experiments: each
   experiment's IC50s, their ratio with its interval and p, paired when an
   experiment held both.
3. (Q1176) Two measures of the same people or samples give both: the
   line's slope with its interval and band, and Pearson's r with its
   interval; Spearman's in Change….
4. (Q1177) A standard curve's line is suggested from the standards: four
   numbers when they make an S on the tenfold axis, a straight line when
   they lie on one, saying why.
5. (Q1178) A sample outside the standards is not read off; it is said as
   below the lowest or above the highest (dilute more), never as 0.
6. (Q1179) Each standard is read back from the curve, with a warning when
   one is outside 80 to 120% of what it is (75 to 125% at the lowest).
7. (Q1180) Approved: phase 3 is built from the six drawings and these
   answers.

## Phase 3, as built (2026-12-09)

Built from the six approved drawings and Q1174–Q1180, in this order:
the known answers, the engine, the request and its script, then the
app. Each part is a commit of its own.

### What was built

- **The known answers first** (`tests/fixtures/stats-phase3-answers.json`,
  `crates/daemon/tests/stats_phase3_r.rs`): NIST's Norris (a straight
  line) and Misra1d (a saturating curve), Anscombe's four sets, nplr's
  PC-3 with thioguanine from the NCI-60 screen (drc's four- and
  five-number fits and nplr's IC50, recorded in the checks' own R; drc
  and nplr never ship), a four-number curve made from known numbers
  (bottom 12, top 98, IC50 2.1, slope 1.3) and a decay made from a known
  floor (6) and half-life (22).
- **The engine** (`stats.R`, `sandhill_xy`), on R's own `nls` and `lm`
  with nothing to install:
  - The curves: dose and response with four, three (slope fixed at 1)
    or five numbers, in drc's form on log10 of the dose; a straight line
    on the log of the dose; a saturating curve; a decay or a rise to a
    plateau; a straight line. Starting values worked out from the table,
    a Gauss–Newton polish, and `optim` when `nls` fails.
  - Each experiment fitted on its own, each number put together as a
    mean with its t interval (an IC50, a half-life or a half-maximal X
    on the log scale), wells averaged first; or one curve through every
    value (Change…).
  - An end not reached (under 90% of the way to it inside the doses) is
    fitted anyway and said: how wide the guess is, and Change… offering
    the bottom fixed at 0 or the top at 100 (Q1174). Nothing is fixed by
    Sandhill itself.
  - Two curves or more compared from the experiments: the IC50s' ratio
    with its interval and p, paired when an experiment held both,
    Welch's when not, Holm's for more than one comparison; "every
    number" compares each number (Q1175).
  - Two measures of the same rows: the line's slope and intercept with
    their intervals and band, R², Pearson's r with Fisher's interval,
    Spearman's ρ beside it or chosen in Change…; whether the dots bend
    away from the line (a quadratic term), whether what is left over
    spreads alike along it, and each row left out in turn (Q1176).
  - A standard curve: a straight line suggested when the standards lie
    on one (R² ≥ 0.995, or a span under 30 times), else four numbers,
    saying why (Q1177); each sample's wells averaged, read off and
    multiplied by its dilution; a sample outside the standards said as
    below the lowest or above the highest, never read off (Q1178); each
    standard read back and held to 80 to 120% (75 to 125% at the
    lowest; Q1179); the wells' agreement and the blank said.
  - The sentences, checks, methods (in a paper's words) and figures as
    drawn; `fit_xy()` in the script, which runs outside Sandhill.
- **The request** (`sandhill-proto`'s `XySpec` and `XyResult`): X's
  column, the series and their repeats, the curve and Change…'s
  choices; What we know's `XyFacts`.
- **Explore a Table:**
  - X and Y read from the table's shape: X going one way down the
    first column (or the rows' names), at least 4 values, the series
    named over their repeats or one series; rows without an X under
    standards make a standard curve. Two measures of the same rows are
    X and Y when said so: New Table…'s X and Y card, or X and Y under
    What we know's Table, which also goes back to Groups side by side.
  - What X is (a dose in tenfold steps, a time, a measure, standards),
    its name and unit from its heading, and the curve suggested.
  - Your numbers as drawn (`p3-xy-table`): the layout cards with X and
    Y picked, the grid with each series' name and colour over its first
    repeat, What is each repeat? (or What is one row? for a line) with
    Sandhill's guess, always asked (Q1067).
  - Fit a curve, Fit a line and Read off a standard curve as drawn: the
    sentence, the curve with Change…, the figure, the curve's numbers for
    each series (a bottom not reached marked a guess), the curves
    compared, the line's table, the samples read off; the engine's
    checks, warnings first; the footer counting the curves and saying
    why it warns.
  - Change… (`p3-curve-choose`): how the experiments are put together,
    the bottom and top fitted or fixed, what is compared, the curve
    suggested with why, the other curves that fit, those that do not
    and why, Use This Curve; for a line Pearson's or Spearman's, for a
    standard curve its dilution.
  - What we know: Table, X and what it is, Y, the series, what each
    repeat (or one row) is, a standard curve's samples and dilution, and
    the curve; the header counting doses, series and experiments.
  - Options… offers what an X and Y figure takes (the colours, the dot
    size, the axis's name, the text, the title, the caption); Script and
    Methods… is titled by what was done and cites R's nls (Bates and
    Watts) or Fisher's z; the plot window's Save… draws the same request
    again, TIFF and the journals' widths included.

### Checks

- **The known answers:** Norris to 1e-13 (certified slope 1.00211681802045,
  R² 0.999993745883712); Anscombe's four sets to their printed 0.005;
  Misra1d to 3e-10 of NIST's certified b1 and b2; PC-3's four-number fit
  to 3e-6 of drc's LL.4, its five-number fit's sum of squares at or below
  drc's LL.5, and its IC50 2.536e-06 against nplr's 2.522e-06 (nplr
  weights the points; within its 10%); the made-up four-number curve and
  decay give back their numbers. The three-number curve, the line on
  the log of the dose and the rise have no test of their own yet, and
  no outside answer.
- **The drawings' tables:** docetaxel 13 times (6.4 to 25, p = 0.004),
  IC50 36 against 2.9 nM; enzalutamide 2.3 µM (1.3 to 3.9); HbA1c 0.64
  points per mmol/L (0.57 to 0.70), r = 0.98; the ELISA's 6 of 8 samples
  read off, the standards read back 95 to 113%; MYC's half-life 22 min
  (20 to 25), floor 6.1%: the drawings' numbers.
- **The app's own request:** for each of the five tables, the file the
  app writes and the request it builds were run through the engine and
  gave the replies the page tests use word for word and number for
  number.
- The request and its script give the same parameters.tsv; the page
  tests (78 in Explore a Table) cover each page, Change…, Options…,
  Script and Methods… and New Table…'s X and Y card.
- Pictures in the test app, light and dark, of the six pages (the
  table waiting, two curves, Change…, one curve, a line, a standard
  curve, a decay): the results are the engine's own replies on the
  drawings' tables and its own figures, both made with the temporary R;
  no R ran inside the test app.
- The full runs, after rebasing onto main: the root suite with the test
  R, 1,377 tests pass; two fail, neither from phase 3: the image Guide's
  ANOVA test, which needs PubOmixR (not on CRAN, never borrowed from
  another R), and RT-qPCR's new `the_linear_range_is_drawn_from_the_series`,
  whose shared setup reads a `samples.tsv` the test does not write. The
  app's 1,190 tests pass (1,134 of them its own), but for the two known
  unrelated failures (the Console's and the editor's completion).
  Formatting and lint are clean in both.

### Not built, or different from the drawings

- **"Each curve follows its dots: no dose sits on one side of its curve
  in all three experiments"** (`p3-two-curves`) is not a check: with 3
  experiments at 8 doses, some dose has all three on one side 9 times
  in 10 by chance alone, so it would warn on most good tables.
- **"In the serum"** is "In the sample", in the table and the sentence:
  the table does not say what the sample is.
- **MYC's What to look at** says a treatment takes a few minutes to
  act, not actinomycin D and the first 15 minutes: the page does not
  know the drug.
- **The grid sits under the tables,** not beside the figure, when the
  middle column is narrower than both (Q1126's rule); at the pictures'
  window size it is under on every page.
- **What we know says "suggested"** for Sandhill's guess at what each
  repeat is, as the other facts do, where the drawing says "Guess"; the
  question box under the table says "Guess".
- **Change… for a line and for a standard curve** were not drawn; they
  follow the curve's (Pearson's or Spearman's; four numbers or a
  straight line, and the dilution).
- **Two measures of the same rows** start as groups when pasted and
  become X and Y when said so (the drawing's "you said"), as the
  layout cannot be told from the table.

### Juanjose on a table of his lab's

Done on 2026-12-09 (Q1193), in the Mac app built from cc870ab5: Juanjose
tried Fit a Curve and a standard curve on a table of his lab's, with his
own R, and reported nothing wrong.

## Phase 4's changed screens (2026-12-09)

Juanjose started phase 4, Time to an event and Counts, with "现在开始，先画图"
(start now, the drawings first; Q1191). The drawings are in
`ui/stats-graphs/`, made by `phase4.py` (`phase4-drawings.html`,
`p4-*-light.png` and `-dark.png`), and asked in Chinese on
[`phase-4-page.html`](ui/stats-graphs/phase-4-page.html). Settled
already and not asked again: Kaplan–Meier, the log-rank test, the
median and the hazard ratio, three groups or more tested together then
in pairs with Holm's (section 3); Fisher's exact test for two by two,
chi-square for larger tables with a warning and Fisher's when a box
expects fewer than 5; the figures of section 4; and the one thing only
the person knows always asked, its guess waiting (Q1067).

The survival example is real and public: Freireich's 6-MP trial, 42
people with leukaemia in remission (the plan's known answer [K8]); the
drawing's numbers meet the published ones (log-rank 16.8; hazard ratio
4.817, 2.147 to 10.81). The counts are made up, on organoid lines from
human patients, and the tea data checked the odds ratio (6.40832).

- **`p4-survival-table`: Time to an event.** One row a person: the
  weeks in remission, Relapsed (1 or 0), the treatment. What we know
  names the time, the event, the groups and one row a person; what the
  event column says waits (1 relapsed, 0 still in remission when last
  seen, or the other way round).
- **`p4-survival-curves`: two groups compared.** A Kaplan–Meier curve
  for each treatment with a tick for each person still in remission
  when last seen, the numbers still followed under the axis; the
  sentence with the hazard ratio, the log-rank p and the medians; the
  medians' table (6-MP's upper limit not reached) and the hazard ratio's.
- **`p4-survival-choose`: Compare survival's Change….** The hazard
  ratio's method; three groups or more all at once then each pair; the
  log-rank test suggested with why; Gehan–Breslow–Wilcoxon and the
  stratified log-rank that fit; a trend test, a t-test on the weeks and
  Fisher's on who relapsed that do not, with why.
- **`p4-counts-table`: Counts.** A two-by-two table of 30 organoid
  lines, KRAS by response to cetuximab; what each count is waits (a
  person each, or cells and fields from a few samples, which are then
  tested as samples in Groups side by side).
- **`p4-counts-result`: a two-by-two table tested.** Fisher's exact
  test; the two shares with Wilson's intervals and their difference
  (Newcombe's interval) first, the risk ratio and the odds ratio in the
  table; mutant against wild-type, the first row (as groups compare with
  the first column or a name like WT); stacked bars of shares with the
  counts written in and the p over them.
- **`p4-counts-larger`: a larger table, one box small.** Three tumour
  stages: a box expects 3.9, so Fisher's exact test across the table in
  place of chi-square (said with chi-square's own answer); each pair
  with Fisher's and Holm's; a trend test in Change… for rows in an
  order.

### Questions for Juanjose (phase 4's screens)

Each has a recommended choice, first.

**Q1194. Which value of the event column means it happened: asked for
every table?**

- **A (recommended): asked once for each table,** guessed from the
  column's name and values, marked Guess and waiting, as what one row is
  (Q1067). Why: written the other way round, the whole answer turns over
  and nothing on the figure shows it.
- B: take 1 as happened without asking when the column holds only 1
  and 0; ask for any other coding (1 and 2, words).

**Q1195. Which survival tables are read?**

- **A (recommended): one row a person, and Prism's layout when pasted
  from Prism** (the time, then a column for each group holding 1 or 0),
  turned into one row a person; two dates later. Why: tables move from
  Prism by pasting; dates bring time zones, formats and gaps.
- B: one row a person only.
- C: A, and two dates (the start and the last seen) turned into the time.

**Q1196. How is the hazard ratio worked out?**

- **A (recommended): Cox's model,** Mantel–Haenszel's in Change…. Why:
  it is R's survival package's (the known answer 4.817 is Cox's), the
  script gives the same number outside Sandhill, and other factors can
  join it later.
- B: Mantel–Haenszel's first, as Prism shows it.
- C: both, side by side in the table.

**Q1197. What each count is: asked for every counts table?**

- **A (recommended): asked once for each table,** the guess waiting;
  cells or fields become each sample's share in a table for Groups side
  by side, and the samples are tested. Why: counting cells as samples is
  the commonest mistake with these tables.
- B: asked only when the counts are large (hundreds), as cells are.

**Q1198. A two-by-two table's sentence leads with which number?**

- **A (recommended): the two shares and their difference in percentage
  points with its interval;** the risk ratio and the odds ratio in the
  table. Why: "54 out of every 100 fewer" can be pictured; the odds ratio
  is unsure with small counts (0.0067 to 0.58 here).
- B: the odds ratio, as Fisher's test gives it and many papers write it.
- C: the risk ratio ("how many times as likely").

**Q1199. A table larger than two by two: after the test across it?**

- **A (recommended): each pair of rows too,** Fisher's exact test with
  Holm's, as survival with three groups; for rows in an order, a test
  for trend (Cochran–Armitage) in Change…. Why: after "the three
  differ", the next question is always which two.
- B: the test across the table only; pairs and trend later.

**Q1200. Build phase 4 from these six drawings and the answers above?**

- **A (recommended): approve.**
- B: change some things first (say which in the note).

### Juanjose's answers to phase 4's screens (2026-12-09)

Asked on `phase-4-page.html` as Q1194–Q1200. He took every
recommendation and approved the six drawings:
1. (Q1194) Which value of the event column means it happened is asked
   once for each table, guessed from the column's name and values,
   marked Guess and waiting, as what one row is (Q1067).
2. (Q1195) Survival tables are read as one row a person, and in Prism's
   layout when pasted from Prism (the time, then a column for each group
   holding 1 or 0), turned into one row a person; two dates later.
3. (Q1196) The hazard ratio comes from Cox's model (R's survival
   package, the same number in the script); Mantel–Haenszel's is in
   Change….
4. (Q1197) What each count is gets asked once for each table, the guess
   waiting; cells or fields counted from a few samples become each
   sample's share, tested as samples in Groups side by side.
5. (Q1198) A two-by-two table's sentence leads with the two shares and
   their difference in percentage points with its interval; the risk
   ratio and the odds ratio are in the table.
6. (Q1199) A table larger than two by two is tested across it, then each
   pair of rows with Fisher's exact test and Holm's; for rows in an
   order, a test for trend (Cochran–Armitage) is in Change….
7. (Q1200) Approved: phase 4 is built from the six drawings and these
   answers.

## Phase 4, as built (2026-12-09)

Built from the six approved drawings and Q1194–Q1200, in this order:
the known answers, the engine, the request and its script, then the
app. Each part is a commit of its own.

### What was built

- **The known answers first** (`tests/fixtures/stats-phase4-answers.json`,
  `crates/daemon/tests/stats_phase4_r.rs`): Freireich's 6-MP trial (42
  people with leukaemia; the log-rank test, Cox's hazard ratio, the
  medians, the stratified test by pair and Gehan's W), survival's lung
  (228 people; the median, the log-rank test by sex and its hazard ratio,
  status written 1 and 2), the lady tasting tea, Fisher's twins (an
  exact interval for the odds ratio), Agresti's job satisfaction (Fisher's
  exact test on a 4 by 4 table) and party by gender (chi-square), Fleiss's
  smokers (chi-square and the test for trend), R's own Wilson interval
  and Newcombe's printed differences (his method 10). Each is run through
  Sandhill's own request as well as its parts.
- **The engine** (`stats.R`, `sandhill_survival` and `sandhill_counts`):
  - Survival on R's survival package (in the Statistics kit): each
    group's Kaplan–Meier curve with log intervals and its median; the
    log-rank test across the groups, then each pair with Holm's (or all
    at once only); Cox's hazard ratio (Efron's ties), said so that it is
    1 or more ("People on placebo relapsed 4.8 times as fast as those on
    6-MP"), Mantel–Haenszel's, exp((O − E) / V) as Prism works it out, in
    Change… with Cox's beside it (Q1196); Gehan–Breslow–Wilcoxon, the
    stratified log-rank test and the log-rank test for trend as Sandhill's
    own sums, the log-rank test's with other weights or scores.
  - The event's value is always said (Q1194); one row a person, or
    Prism's layout read by its groups' named columns (Q1195).
  - Counts: Fisher's exact test for two by two; the two shares with
    Wilson's intervals and their difference with Newcombe's first
    (Q1198), the risk ratio (log interval) and the odds ratio (Fisher's
    conditional estimate and exact interval) in the table. Larger
    tables: chi-square, or Fisher's exact test across the table when a
    box expects fewer than 5 (said with chi-square's own answer), then
    each pair of rows by Fisher's with Holm's; the test for trend (R's
    prop.trend.test) in Change… for rows in an order (Q1199).
  - The sentences, checks (warnings first), methods in a paper's words,
    and the figures: the curves with a tick for each person last seen
    without the event and the numbers still followed in a block under the
    axis; stacked shares with the counts written in and the p over the
    pairs said to differ.
- **The request** (`sandhill-proto`): `SurvivalSpec` and `CountsSpec`
  in Compare's request, `SurvivalFacts` and `CountsFacts` in What we know,
  `SurvivalResult` and `CountsResult` in the reply; `compare_survival()`
  and `test_counts()` in the script Script and Methods… writes, which
  runs outside Sandhill and gives the same `groups.tsv`, `counts.tsv` and
  `comparisons.tsv`.
- **Explore a Table:**
  - Time to an event found in the table before X and Y: a column of
    times and a column of two values, one of them named for a time or
    an event (Weeks, Days, Relapsed, Status, Died…), at least 4 rows; or
    Prism's layout, the times first and a column for each group holding 1
    or 0, one filled in each row. Counts found from 2 to 10 rows named in
    words (not as samples: "Exp 1", "Mouse A"), 2 to 6 columns, every box
    a whole number; or picked.
  - Your numbers as drawn (`p4-survival-table`, `p4-counts-table`): the
    layout cards with the layout picked, the grid, and the one question,
    its guess marked and waiting (Q1194, Q1197): which value of the event
    column means it happened (1 of 1 and 0, 2 of 1 and 2, a word for the
    event); what each count is (cells when a heading says so or the
    counts run to hundreds).
  - Counts of cells from a few samples (Q1197): Make a Table of Shares
    makes a new table, `tables/<name>-shares.tsv`, each sample's share of
    the first column in per cent, a column for each group (the rows'
    names without their number: Ctrl 1, Ctrl 2), one row a sample, for
    Groups side by side; without such rows, the page says to give each
    sample a row.
  - Compare survival and Test the counts as drawn (`p4-survival-curves`,
    `p4-counts-result`, `p4-counts-larger`): the sentence, the test with
    Change…, the figure beside the grid, the medians and the hazard ratio
    (each pair's with three groups or more), the shares and the
    difference, risk ratio and odds ratio, or each pair with Holm's; the
    engine's checks, warnings first; the footer counting what was
    compared and why it warns.
  - Change… (`p4-survival-choose`, and counts' own, not drawn): the
    hazard ratio's method, three groups or more, the test suggested with
    why, those that fit and those that do not with why; for counts the
    test, three rows or more and whether the rows are in an order.
  - What we know: Time, Event, Groups and One row is; Rows, Columns,
    Each count is, Compare with and Counted (what was counted, typed);
    the Table fact offers all four layouts on a typed table. New Table…
    offers Time to an event and Counts; the Guide's header counts people,
    groups and events, or the table's size and what was counted;
    Options… offers what these figures take; Script and Methods… is titled
    by what was done and cites Kaplan and Meier, Mantel, Cox and Therneau,
    or Fisher, Wilson and Newcombe.

### Checks

- **The known answers:** Freireich's log-rank 16.8 (p = 4e-05) and
  hazard ratio 4.817 (2.147 to 10.81) to the printed digits; the medians
  23 (16 to not reached) and 8 (4 to 12); stratified by pair 10.7 (p =
  0.001); Gehan's W = 271; lung's median 310 days (285 to 363), log-rank
  by sex 10.3 (p = 0.001), hazard ratio 0.5880 (1.7007 when said as 1 or
  more); the tea's one-sided p 0.2429 and odds ratio 6.40832 with its
  lower limit 0.3135738; the twins' p 0.0005367 and odds ratio 0.04693664
  (0.003317164 to 0.363189602); job satisfaction's p 0.7827; party's
  chi-square 30.07 (p = 2.954e-07); the smokers' 12.6 (p = 0.005585) and
  trend 8.2249 (p = 0.004132); Wilson's 0.4231658 to 0.6153545;
  Newcombe's 0.0524 to 0.3339 and 0.1705 to 0.8090.
- **R 4.6.2's own fisher.test** stops its search for the odds ratio
  early (the twins' lower limit 0.0033258); the engine searches to 1e-12
  and gives the saved output's numbers (newer R's), so the conditional
  odds ratio is the engine's own few lines.
- **The drawings' tables:** placebo 4.8 times as fast as 6-MP (hazard
  ratio 4.82, 2.15 to 10.8); 54 percentage points fewer (19 to 74), risk
  ratio 0.21 (0.055 to 0.78), odds ratio 0.084 (0.0067 to 0.58), p =
  0.004; the stages' Fisher's p = 0.01, chi-square 8.89, stage II against
  IV p = 0.02 after Holm's: the drawings' numbers.
- **The request and its script:** Freireich's table as the app sends
  it, with a row left out and with Mantel–Haenszel's hazard ratio, and
  the drawing's two by two, with an empty box (an odds ratio of 0), give
  the same tables through the request and through the script.
- **The app's own request:** the replies the page tests read
  (`made_up_replies/p4-*.json`) are the engine's on the requests the app
  builds for the drawings' three tables. 8 new page tests cover each
  page, Change…, the shares table and the guesses, and 7 the models
  (the layouts read, groups or curves not taken for them, Leave Out…
  on a time that is not a number); with phases 1–3's, Explore a Table's
  93 tests pass.
- Pictures in the test app, light and dark, of nine pages (the survival
  table waiting, the curves, survival's Change…, the counts waiting, the
  two by two, the larger table, counts' Change…, counts of cells, and
  the table of shares made from them): the results are the engine's own
  replies and figures, made with the temporary R; no R ran inside the
  test app. Make a Table of Shares ran there end to end: Ki67 counts of
  three samples a group gave a new table of shares (24.0, 18.0, 21.0
  against 8.0, 11.0, 9.6) for Groups side by side.
- The full runs, after rebasing onto main: the root suite with the test
  R, 1,412 tests pass; one fails, not from phase 4: the image Guide's
  ANOVA test, which needs PubOmixR (not on CRAN, never borrowed from
  another R). The app's 1,215 tests pass but for the two known unrelated
  failures (the Console's and the editor's completion). Formatting and
  lint are clean in both. The test R first lacked ggsci and did not pass
  the tests' figure device on to R; both were mended in the temporary R,
  not in Sandhill.

### Not built, or different from the drawings

- **Too few events warns under 10 in all,** not in a group: the drawing
  called 6-MP's 9 relapses enough while saying "a warning under 10 in a
  group". 9 and 21 is 30, enough (**proposal**).
- **Curves that cross** are said where each group still follows a
  tenth of its people (and at least 3) and each is at least 5 points
  above the other somewhere (**proposal**).
- **6-MP's median with no upper limit** is said as the top of its
  curve's interval staying above half, not the curve itself (it does
  fall below half, at 23 weeks).
- **What to look at** names where the group followed longest first has
  5 people or fewer (6-MP's tail, 5 at 25 weeks; drawn 4 at 30).
- **The two by two's sentence says "responded",** not "responded to
  cetuximab": the columns say only Responded. What was counted
  ("organoid lines") is typed in What we know's Counted, else "samples";
  the columns' thing (Cetuximab) is the table's name unless it names the
  rows.
- **The stratified log-rank test** is in the engine and the script, but
  the app does not yet find a column that says the pair: Change… shows it
  greyed, as drawn ("needs a column that says the pair").
- **Gehan–Breslow–Wilcoxon** uses Breslow's variance, the log-rank
  test's; Gehan's own (a permutation variance) gives 3.61 where this gives
  3.67 (as chi-square, 13.0 and 13.5) on Freireich's data.
- **The figure's name** is "Still in remission by treatment" (drawn
  "Remission by treatment"); Mantel–Haenszel's hazard ratio, chosen,
  shows Cox's beside it.
- **The Event and Each count is facts** say "suggested" while guessed,
  as the other facts do; the question box under the table says "Guess".
- **Counts' Change…** was not drawn; it follows survival's.
- **Prism's layout** is covered by the model's and the engine's tests,
  not pictured.
- **Leave Out… on a survival table** points at the first time that is
  not a number and leaves out that person's whole row (struck through,
  with Put Back in the notes), not one cell.
- **A table found to be counts or time to an event** (not picked) cannot
  be turned back into Groups side by side, as X and Y found from a table
  cannot: the Table fact says what was read. A table of whole numbers
  whose rows are named in words (not as samples) is read as counts, so
  such a groups table would need its rows named as samples (Donor 1,
  Donor 2).

## Phase 5's changed screens (2026-12-10)

Juanjose started phase 5, panels and what was left, with "现在开始，先画图"
(start now, the drawings first; Q1204). The drawings are in
`ui/stats-graphs/`, made by `phase5.py` (`phase5-drawings.html`,
`p5-*-light.png` and `-dark.png`), and asked in Chinese on
[`phase-5-page.html`](ui/stats-graphs/phase-5-page.html). Settled already
and not asked again: the figure page of section 4 (the session's figures
in a grid, lettered, at a journal's width, each drawn again at its final
size so the text is one size; patchwork, in the plots kit); Save with
TIFF and the journals' widths (Q1076); and Prism's own files, which stay
unread (Q1075: not at first), so `.pzfx` is not drawn.

Nature's final artwork guide [J9], read again on 2026-12-10 for the page:
89 mm for one column and 183 mm for two, 120 or 136 mm for one and a
half; a page 247 mm deep; text 5 to 7 pt; "Separate panels in multi-part
figures should be labelled with 8 pt bold, upright (not italic) a, b,
c's"; white space kept to a minimum, and Nature may rearrange the parts.
The bold letters meet Juanjose's rule that no text in a figure is bold
(`docs/decisions/editor-and-kernels.md`, 2026-12-07), so the drawing keeps
them plain and Q1210 asks.

What phases 1 to 4 left, and where it goes:
- **A screen, drawn here:** a table read as Counts, Time to an event or
  X and Y cannot be turned back into Groups side by side (the Table fact
  shows only "Read from the table…" and the Groups card does nothing),
  and a groups table of whole numbers whose rows are named in words is
  read as counts without a word (phase 4); the stratified log-rank test,
  greyed for want of a column that says the pair (phase 4).
- **No new screen** (each follows a drawing already approved), built in
  phase 5 if Q1215 approves: "Needs the Statistics kit" beside the mixed
  model in the image Guide's Change…, once the app asks the project's R
  (phase 2); Options… under the SuperPlots gains the title, the axis and
  the groups' names, as `graph-options` (phase 2); a picture of Prism's
  layout pasted, beside phase 4's (phase 4).
- **Proposals of phase 4,** kept as built unless Q1214 says otherwise.

The drawings:
- **`p5-figure-page`: a figure page.** A session's figures on a page
  183 mm wide, two columns, lettered a to d: viability over cetuximab's
  doses for a KRAS wild-type and a KRAS mutant organoid line (X and Y),
  phase 4's responses by KRAS (counts), Ki67-positive cells in six
  wild-type lines untreated and treated (groups, matched), and the
  progression-free months of the 30 patients the lines came from, by
  KRAS (time to an event); made up, on human patient-derived organoids.
  Each panel is drawn at its place's size in millimetres, every word at
  7 pt and each letter at 8 pt (`phase5.py` stops if any other size is
  used): the plan's check. The page lives under the session's tables
  ("Figure pages", New Figure Page); its width (89, 120 or 183 mm, or
  typed), columns (1 to 3), text (5 to 7 pt) and letters (a, b, c or
  A, B, C) are picked over it; the panels are listed in order, each one
  column or the whole width, with Add a Figure… for the session's other
  figures (a figure with several measures is one panel). A changed table
  draws its panel again. The lines under the figures are left off the
  page (Q1211). Save… is the plot window's, at the page's size;
  Script and Methods… writes the page's R (patchwork) and its legend.
- **`p5-counts-or-groups`: measurements or counts, asked.** Colonies in
  a well after KRAS was knocked down, in three human colorectal cancer
  lines (HCT116, SW480, LoVo), pasted: whole numbers with rows named in
  words. The Table fact waits, its guess Measurements by group, with a
  box under the table ("What are these numbers?"); every layout card
  says what it would make of this table, and the ones that cannot say
  what they need. The Table fact says "suggested", as guessed facts do as
  built; the box under the table says "Guess".
- **`p5-table-kind`: X and Y turned into groups.** Viability of one
  organoid line at 0, 0.1, 1 and 10 µg/mL, read as X and Y. The Table
  fact, open, and the cards offer every layout, the one read from the
  table marked Found: Groups side by side makes each dose a group,
  compared with 0. A layout picked by hand says "you said", and picking
  the one read goes back. Not drawn, in words: time to an event picked
  as groups compares the times by group and sets the event column aside,
  so it warns that the people still followed are then miscounted (the
  "t-test on the weeks" that phase 4's Change… says does not fit); counts
  picked as groups read the columns as groups and the rows as samples,
  and ask what one row is, as any groups table does.
- **`p5-survival-pairs`: survival in matched pairs.** Freireich's trial as
  it was run, 21 pairs with one person on each treatment: a column named
  Pair is found as Matched by; the log-rank test stratified by pair
  (10.7, p = 0.001, the fixture's known answer) and Cox's model stratified
  by pair (hazard ratio 6.0, 1.77 to 20.4, as R 4.6.2's survival gives
  with `strata(pair)`, checked on 2026-12-10); "in 18 of the 21 pairs the
  person on placebo relapsed first, in 3 the one on 6-MP" (18 / 3 = 6).
  Not counting the pairs (16.8; 4.8) is said in the checks.
- **`p5-pairs-choose`: Change… with the pairs found.** The stratified
  test suggested with why; the plain log-rank test and Gehan's by pair
  beside it; a column is Matched by when it is named Pair, Block,
  Hospital or Centre (or picked) and every value holds people of more
  than one group.

The check, when built: the known answers first (Freireich's pairs: the
stratified log-rank test 10.7, p = 0.001; Cox's model by pair 6.0, 1.77
to 20.4), then a page of four panels at 183 mm arranged by patchwork in
R, saved as a PDF, with every word's size read back from the PDF: 7 pt,
the letters 8 pt (section 9).

### Questions for Juanjose (phase 5's screens)

Each has a recommended choice, first.

**Q1208. Where does a figure page live, and how does a figure get onto
it?**

- **A (recommended): in the session, under its tables** ("Figure pages",
  New Figure Page), opened where a table opens; any figure the session
  draws is added from the page's Add a Figure… or from Add to Page beside
  the figure's Options…. Why: the figures are the session's, and each is
  drawn again by the session's R.
- B: a page of its own in the project, holding figures from several
  sessions and from the Guides. Why one might: a paper's figure mixes a
  Guide's figure and Explore's. Costs: a new kind of file, and each panel
  drawn again by whichever R made it.

**Q1209. What can a panel be?**

- **A (recommended): only figures Sandhill draws,** each drawn again at
  its place's size, so the text is one size; pictures later. Why: that
  is the page's point and its check.
- B: also a picture file (a blot, a micrograph) placed as it is. Why: a
  bench figure often puts a blot beside its numbers. Costs: the
  picture's own words cannot be made 7 pt; Sandhill would say so.

**Q1210. The panels' letters: bold, as Nature asks?**

- **A (recommended): plain, 8 pt, a, b, c** (A, B, C a choice), keeping
  the rule that no text in a figure is bold. Why: your rule; PDF and SVG
  keep the letters as text, so a journal's staff can make them bold.
- B: bold 8 pt letters only, as Nature asks: the one bold thing Sandhill
  draws (the rule changes for the letters).
- C: plain, with bold letters a choice on the page.

**Q1211. The line under each figure, on the page?**

- **A (recommended): left off the page;** Script and Methods… writes
  them as the figure's legend, a sentence for each panel, to paste into
  the paper. Why: journals put these in the legend, and a page has no
  room for four.
- B: kept under each panel, at 7 pt.

**Q1212. A table that could be counts or measurements, and going back to
Groups side by side?**

- **A (recommended): the layout waits with a guess** when a table fits
  more than one (whole numbers with rows named in words), as one row
  does; every layout card and the Table fact can be picked, the one read
  marked Found, those that cannot fit saying what they need; X and Y
  picked as groups makes each X a group; time to an event picked as
  groups compares the times and warns that the people still followed are
  miscounted; counts picked as groups ask what one row is.
- B: keep reading such tables as counts, and let the cards and the Table
  fact switch back without asking.

**Q1213. A survival table with a column that says the pair?**

- **A (recommended): found as Matched by** (a column named Pair, Block,
  Hospital or Centre, or picked, whose every value holds people of more
  than one group); the log-rank test and Cox's model stratified by it are
  then suggested, the plain test in Change…. Why: the design decides the
  test, as matched groups do (Q1068).
- B: found, but the plain log-rank test stays suggested; the stratified
  one in Change….
- C: not found; picked in Change… only.

**Q1214. Phase 4's two proposals: keep them as built?**

The few-events warning counts events in all groups together (under 10
in all; 6-MP's 9 and placebo's 21 are 30, no warning), and curves are
said to cross where each group still follows a tenth of its people (at
least 3) and each is at least 5 points above the other somewhere.

- **A (recommended): keep both as built.**
- B: warn under 10 events in any one group (6-MP's 9 would then warn).
- C: change them (say how in the note).

**Q1215. Build phase 5 from these five drawings and the answers above?**

With the three things that need no new screen: "Needs the Statistics
kit" beside the mixed model, the SuperPlots' title, axis and names in
Options…, and a picture of Prism's layout.

- **A (recommended): approve.**
- B: change some things first (say which in the note).

### Juanjose's answers to phase 5's screens (2026-12-10)

Asked on `phase-5-page.html` as Q1208–Q1215. He took every
recommendation and approved the five drawings:
1. (Q1208) A figure page lives in the session, under its tables ("Figure
   pages", New Figure Page), opened where a table opens; any figure the
   session draws is added from the page's Add a Figure… or from Add to
   Page beside the figure's Options….
2. (Q1209) A panel is only a figure Sandhill draws, drawn again at its
   place's size so the text is one size; pictures later.
3. (Q1210) The panels' letters are plain, 8 pt, a, b, c (A, B, C a
   choice); the rule that no text in a figure is bold stays.
4. (Q1211) The lines under the figures are left off the page; Script and
   Methods… writes them as the figure's legend ("a, …; b, …").
5. (Q1212) A table that fits more than one layout (whole numbers with
   rows named in words) waits with a guess; every layout card and the
   Table fact can be picked, the one read marked Found; X and Y picked as
   groups makes each X a group, time to an event picked as groups warns
   that the people still followed are miscounted, and counts picked as
   groups ask what one row is.
6. (Q1213) A survival table's column that says the pair (named Pair,
   Block, Hospital or Centre, or picked, every value holding people of
   more than one group) is found as Matched by, and the log-rank test and
   Cox's model stratified by it are suggested; the plain test is in
   Change….
7. (Q1214) Phase 4's two rules stay as built: the few-events warning
   under 10 events in all, and the crossing rule.
8. (Q1215) Approved: phase 5 is built from the five drawings and these
   answers, with "Needs the Statistics kit" beside the mixed model, the
   SuperPlots' title, axis and names in Options…, and a picture of
   Prism's layout.

## Phase 5, as built (2026-12-10)

Built from the five approved drawings and Q1208–Q1215, in this order:
the known answers, the engine, the request and its scripts, then the
app, each part a commit of its own.

### What was built

- **The known answers first** (`tests/fixtures/stats-phase4-answers.json`,
  `freireich.stratified`): Cox's hazard ratio inside each of Freireich's
  21 pairs, 6.0 (1.767 to 20.37), and Mantel–Haenszel's, 4.17 (1.77 to
  9.82), from R 4.6.2's survival with `strata(pair)`, and the 18 pairs
  against 3 that make Cox's ratio.
- **The engine** (`stats.R`):
  - Survival by pair (Q1213): the hazard ratio inside each stratum
    (`coxph(… + strata())`, Mantel–Haenszel's on the stratified sums);
    in matched pairs the sentence says it inside each pair and how many
    pairs went each way, the checks say what not counting the pairs
    gives, and the methods say "stratified by pair".
  - Tables read as groups another way (Q1212, `as_groups`): X and Y
    turned, each row a group and each other column a sample (the rows'
    names' empty column passed over); times compared by their group's
    column, with a warning first that the people still followed are
    miscounted ("12 of the 42 were still followed when last seen…").
  - The figure page (Q1208–Q1211, `sandhill_page$run`): each panel's
    own request run again with its figure kept as an object, every word
    set to one size (the theme's text and every text layer; a blank
    element stays blank) and the survival curves' block too; patchwork
    puts the panels in order, a wide one on a row of its own, each row as
    tall as its tallest panel; the letters plain, 8 pt; the lines under
    the figures gathered as the legend ("a, …; b, …"); checks for the
    page's depth (247 mm) and text (5 to 7 pt); the methods with each
    package's version.
  - The request (`QuickRequest::FigurePage`), run quietly and not added
    to `steps.R` (its script is Script and Methods…'s); Save… draws it
    again at the page's own size as PDF, SVG, PNG or TIFF; the page's
    script, `figure_page()` with the page's request.
- **The app:**
  - Every layout card and the Table fact can be picked (Q1212), the one
    read from the table marked Found, each card saying what it would
    make of this table and the ones that cannot fit what they need;
    Groups side by side from any layout. On an X and Y table it turns
    the table (each dose a group, compared with 0); on a time-to-an-event
    table it compares the times by group, one person a row.
  - What are these numbers? for whole numbers with rows named in words:
    guessed measurements when the columns are named like groups with a
    control (siCtrl, Vehicle) and none like an outcome, else counts;
    waiting, as what one row is.
  - Matched by (Q1213): a column named Pair, Block, Hospital, Centre,
    Site, Stratum, Matched or Litter, other than the time, the event and
    the groups, whose every value holds people of more than one group,
    or one picked in the fact; the stratified test is then suggested (and
    the plain one when it goes), Change…, the test line, the hazard table
    and What to look at say so.
  - The figure page: Figure pages under the session's tables with New
    Figure Page; Add to Page beside each figure's Options… (onto the
    newest page, then "On Figure 2" opens it); the page's width, columns,
    text and letters over its picture; the panels in order, each moved
    by dragging its grip, one column or the whole width, ×; the session's
    other drawn figures to add; the engine's checks beside; Save… and
    Script and Methods… (the legend, the methods, the script, Save
    Script). Each table keeps the request its figure was last drawn by,
    which the page draws again.
  - The three things that needed no screen: "Needs the Statistics kit"
    beside the image Guide's mixed model, when the comparison plan finds
    the analysis's own R lacks nlme; the SuperPlots' Options… with each
    group's name, and with one measure compared its title and axis; a
    picture of Prism's layout pasted.

### Checks

- The engine meets the known answers (the stratified test 10.7, p =
  0.001; Cox's 6.0 and Mantel–Haenszel's 4.17 to 1e-6, relative), as a
  request and as its script.
- **The phase's check, done for real:** a page of four panels (a curve,
  counts, groups and survival curves) at 183 mm, put together by
  patchwork in R, saved as a PDF by Save…'s own path and by the page's
  script; every word's size read back from the PDF's text (Cairo's text
  matrices): every word 7 pt and the four letters, a to d, 8 pt; the
  page 183 mm wide (Cairo writes 518 points, whole points). Three
  columns, capitals and a panel across the width draw too.
- The turned dose table gives what the same numbers typed as groups
  give; the times as groups warn first; each script gives Sandhill's own
  `comparisons.tsv`. A review after the full runs found the turned table
  as the app writes it (the rows' numbers first, then the doses) read
  wrongly, the numbers taken for the doses; the engine now finds X as the
  first column holding every group asked for, and the test has the app's
  own file shape too.
- App tests: the numbers' question and its answers, X and Y and time to
  an event picked as groups, Matched by found and not, the page's
  request from the tables' drawn requests, the pages' words (the
  numbers' question, survival in pairs), and the Statistics kit's note.
- Pictures of the built pages with the test app (light and dark, without
  R; the engine's own replies on the app's own requests): the colonies
  asking what their numbers are, the Table fact open on an X and Y
  table, the same table turned into groups, Freireich in pairs and its
  Change…, Prism's layout pasted, the figure page and its Script and
  Methods…. They found the cards' last line running past their edges, X
  and Y claiming a table it did not fit, a turned table counting its
  rows as typed and dotting columns that were not groups, the page
  showing a table's facts and header, the paired hazard table too wide,
  and Sandhill's version twice in the page's methods; all fixed.
- The full runs once at the end, with a temporary R library of the
  test's own (deleted after): formatting and lint clean in both; the
  workspace's tests 1,464 passed and 1 failed, the image Guide's ANOVA
  test that needs PubOmixR (not on CRAN), as phases 3 and 4 recorded (two
  figure tests first failed on the temporary R's wrapper, which split
  their setting at its spaces, and passed once it no longer did); the
  app's 1,232 passed and 2 failed, the Console's and the editor's
  completion tests, the same pair as before.

### Not built, or different from the drawings

- **The drawing's colonies** (HCT116, SW480, LoVo; siKRAS 1, siKRAS 2)
  would not ask: names ending in a number read as samples, so such a
  table is groups side by side at once. The made-up table pictured uses
  RKO, LoVo and LS174T, and siCtrl, siKRAS and siKRAS + Cetuximab.
- **Phase 4's counts tables now ask twice:** what the numbers are
  (guessed counts), then what each count is.
- **A turned table's** one-row question still speaks of rows ("row 1 of
  0"), and Leave Out… keeps the grid's own rows and columns; the groups
  are named by the X values ("0", "0.1").
- **Two things varied** stays pickable only on an empty table, as
  before; Prism's layout picked as groups reads its columns as they are.
- **The figure page's panels move by dragging their grip** (a row at a
  time), not by dragging the pictures; Save…'s widths do not change a
  page, which keeps its own size.
- **"Needs the Statistics kit"** asks the analysis's R each time the
  comparison plan is read (a short Rscript run).
- **The SuperPlots' title and axis** are kept only with one measure
  compared: each SuperPlot is a measure of its own.
- **X read as "a time"** for doses 0, 0.1, 1 and 10 (phase 3's guess, a
  0 among them); the turned groups are not affected.
- **Juanjose's try on a table of his lab's** waits: no Mac app build of
  phase 5 for now (Q1226, "Not now", 2026-12-10).

## One file to send: an Explore session packed (2026-12-10)

Juanjose answered Q1217 "保持文件夹，加单文件打包" (keep the folder, add
packing into one file). An Explore session stays a folder as it is
today (section 1, "What a project keeps"); it gains **Save as One
File…**, which packs that folder into a single file to send to someone.
Sandhill opens such a file again by a double-click in Finder or a drop
on its window. Inside are the same plain files as the folder (the
tables as TSV, `.sandhill/quick.json`, `steps.R`, the scripts and the
results): a zip under its own name, not a new data format. Prism's
`.pzfx` stays unread (Q1075).

**What is new.**

- **Save as One File…** in the session's actions, beside Save Session…
  and Export…: a card asks the file's name and where it goes, says what
  goes in and its size, and writes the file there.
- **Opening one:** a double-click on the file in Finder, a drop on any
  Sandhill window, or Choose a File… on Explore a Table. Sandhill
  unpacks a copy, opens it as a session (its tables, What we know, its
  results and figure pages as they were), and says where it came from;
  the file itself is never changed. Save Session… keeps the copy where
  the person chooses, as for any new session.
- **Opening it again:** the same file opened twice goes back to the copy
  opened before, unless that copy was changed; Recent lists it under its
  file's name.
- **A file from a newer Sandhill:** what this Sandhill can read opens,
  and a line says what was left out and that a newer Sandhill reads it
  all.

**What it touches beyond Explore.** A file type of Sandhill's own needs
the Mac app bundle to declare it, so that Finder opens it with Sandhill
and shows its icon: `CFBundleDocumentTypes` and
`UTExportedTypeDeclarations` in the bundle's `Info.plist`, which is
written in two places, `app/bundle-mac.sh` and
`.github/workflows/mac-app.yml` (they change together, as the version
does), and an icon for the file made with the app's own icons
(`app/assets/icon/make.mjs`). The app already receives the links the Mac
opens it with (`application:openURLs:` in the patched
`nsh-platform-macos`); a file's link would reach Explore a Table there.
The Ubuntu app is on hold, so only the Mac is drawn.

The drawings are in `ui/stats-graphs/`, made by `one_file.py`
(`one-file-drawings.html`, `of-*-light.png` and `-dark.png`), and asked
in Chinese on [`one-file-page.html`](ui/stats-graphs/one-file-page.html).

The drawings:
- **`of-save`: Save as One File….** The card over the session: the
  file's name (`PSA ELISA.sandhill-session`) and where it goes, what
  goes in (the table, What we know, the results, the steps and
  scripts), its size, and its icon as Finder shows it.
- **`of-opened`: opening such a file.** The session as it was sent, its
  results showing without R, and a line in its column: opened from the
  file, made on which day with which Sandhill, a copy in Sandhill's own
  storage that Save Session… keeps, the file left as it is.
- **`of-again`: the same file opened again.** Back to the copy opened
  before; when that copy changed since, a card asks: Go to the Copy, or
  Open the File Again (a fresh copy beside it, PSA ELISA 2).
- **`of-newer`: a file from a newer Sandhill.** What this Sandhill reads
  opens; a warning line says what was left out and that a newer
  Sandhill opens it all.

### Questions for Juanjose (one file)

Each has a recommended choice, first.

**Q1220. The file's name ending and its icon?**

- **A (recommended): `.sandhill-session`,** a white page with Sandhill's
  mark and the word SESSION. Why: plainly a Sandhill session; a
  double-click opens it in Sandhill.
- B: `.sandhill`. Shorter; a project already holds a hidden folder of
  that name.
- C: `.zip`. Opens on any computer, but a double-click unpacks it with
  Archive Utility instead of opening Sandhill.

**Q1221. What goes in?**

- **A (recommended): everything:** the tables, What we know, the results
  (comparisons and figures), `steps.R` and the scripts. Why: the person
  sent it sees the results and figures without R (1.8 MB here).
- B: the tables and settings only (What we know, the figures' settings,
  the figure pages). Smaller; the results are worked out again with
  their R, and nothing shows without it.

**Q1222. Where does an opened copy go?**

- **A (recommended): Sandhill's own storage,** as a session not yet
  kept; Save Session… keeps it where the person chooses. Why: as a new
  session does, nothing appears in their folders unasked.
- B: a folder of the same name beside the file. Easy to find; the
  Downloads folder gains folders.
- C: asked each time.

**Q1223. The same file opened again?**

- **A (recommended): back to the copy opened before,** asked only when
  that copy changed since (the changed copy, or a fresh one beside it).
  Why: no pile of identical copies, and changes are never overwritten.
- B: a new copy every time.

**Q1224. A file from a newer Sandhill?**

- **A (recommended): open what this Sandhill reads,** with a line saying
  what was left out and that a newer Sandhill reads it all. Why: the
  tables and results always open.
- B: refuse, and ask to update Sandhill first.

**Q1225. Build it from these four drawings and the answers above?**

Including the change to the bundle's `Info.plist`, in `app/bundle-mac.sh`
and `.github/workflows/mac-app.yml`.

- **A (recommended): approve.**
- B: change some things first (say which in the note).

### Juanjose's answers (one file, 2026-12-10)

Choice A, the recommendation, for every question:

- **Q1220:** `.sandhill-session`, the white page carrying Sandhill's
  mark and the word SESSION.
- **Q1221:** everything goes in: the tables, What we know, the results
  (comparison tables and figures), `steps.R` and the scripts.
- **Q1222:** an opened file unpacks into Sandhill's own storage as a
  session not yet kept; Save Session… keeps it.
- **Q1223:** the same file opened again goes back to the copy opened
  before, and asks when that copy was changed since.
- **Q1224:** a file from a newer Sandhill opens what this one reads,
  with one line naming what was not read and suggesting the newer
  Sandhill.
- **Q1225:** approved as drawn, with the change to the bundle's
  `Info.plist` in both places, kept in step. To be built with a property
  test that packing then unpacking gives back the same files, and the
  newer Sandhill's and the changed copy's cases.

## One file, as built (2026-12-10)

Built the same day as answered (Q1220-Q1225), on the daemon's
`quick::session_file` and the app's `quick::one_file`.

**What was built.**

- **Save as One File…** beside Save Session… and Export… in an Explore
  session's actions: the card as drawn, with the file's name (the
  session's, without " (Sandhill)") and folder (the Desktop at first,
  Change…), What goes in with the number of tables, the file's size as
  packed, and its icon. Saved, a line says where, with Show in Finder.
- **The file** (`NAME.sandhill-session`): a zip of the session's own
  files: the tables (the files its links name, as they are), the files
  at its top, `tables/`, `results/`, `data/` and `scripts/`, the card,
  `.sandhill/quick.R` for `steps.R`, and a note of which Sandhill made it,
  when, and the file's own id. The card goes in rewritten, with no path
  of the sender's Mac (the tables' paths, where it was kept, a Guide's
  folder, a gene set file outside it). No other link, no hidden file and
  no AI conversation goes in. Written whole or not at all, never over a
  file already there, readable as any document.
- **Opening one:** a double-click in Finder (the bundle declares the
  type), a drop on any Sandhill window, Choose a File… or a drop on
  Explore a Table, or the file named at launch. The copy is unpacked into
  Sandhill's own storage as a session not kept yet, named by the file
  ("PSA ELISA"), its header saying "opened from a file", and a line in its
  column: "Opened from PSA ELISA.sandhill-session, made on 10 December
  2026 with Sandhill 0.1.0. This is a copy in Sandhill's own storage: Save
  Session… keeps it where you choose. The file is left as it is." Save
  Session… offers the file's own folder. Nothing is written outside the
  copy, no link is made, a name reaching outside refuses the whole file,
  and only the session's own kinds of files are taken (a newer folder, or
  a note that would make it a guided analysis, is counted as not used);
  more than 20,000 files or 4 GB is not opened.
- **The same file opened again** goes back to its copy (in Sandhill's
  storage, or kept where the user chose). Unchanged, it comes forward.
  Changed, the card asks, naming what changed ("the tables and What we
  know"): Go to the Copy, or Open the File Again, a fresh copy beside it
  ("PSA ELISA 2"). The results count as changed when `steps.R` did or a
  result came or went, not when one is drawn again as it was (each
  opening in R draws it again).
- **A file from a newer Sandhill** opens what this one reads, each
  table's and figure page's settings apart, then the session's own: the
  line warns "made with Sandhill 0.3.0, newer than this one (0.1.0) …
  left out: 1 setting of the table psa-elisa. A newer Sandhill opens it
  all."
- **The bundle:** `CFBundleDocumentTypes` and `UTExportedTypeDeclarations`
  (`dev.sandhill.session`, Sandhill the owner, `.sandhill-session`,
  `application/x-sandhill-session`), with the icon `SandhillSession.icns`
  copied in, alike in `app/bundle-mac.sh` and
  `.github/workflows/mac-app.yml`. The icon (a white page, the crane,
  SESSION; the small sizes without the word) is drawn by
  `docs/design/ui/brand/build.py` and packed by
  `app/assets/icon/make-session.sh` (rsvg-convert and macOS's iconutil;
  nothing fetched).
- **The check aid:** `quick one-file [save|cancel|NAME]`, `quick again
  [fresh]` and `welcome open-file PATH` (the same path a double-click
  takes).

**Checks.**

- The daemon's tests: a session packs its own files and opens as it
  was, with no path of this Mac in any of its files (the card rewritten;
  `steps.R`, the scripts and Export's files were not searched for one on a
  real session); a missing table is named,
  not packed; the same file opened again goes back to its copy and says
  what changed (a result drawn again is no change), and Open the File
  Again makes "PSA ELISA 2", then "3"; a kept copy is gone back to; a
  newer Sandhill's file opens what this one reads and names the rest; a
  name reaching outside, or a link, never writes outside; a card this
  Sandhill wrote reads with nothing left out. A property test packs then
  opens random sessions (up to 16 files in the session's folders) and
  gets back the same files, byte for byte, and the same card.
- The app's tests: the name ending, the file's name and size words, the
  line, a card with phase 5's measured tables and a figure page read back
  with nothing left out, and both Info.plist writers declaring the type
  alike (a plain comparison, so it runs anywhere). Both Info.plists,
  written with stand-in values, pass `plutil -lint` and read the same.
- Pictures in light and dark on a test copy of the app (its own home,
  storage and daemon, no R): the Save card, the saved line, the copy
  opened, the same file opened again unchanged (the same tab comes
  forward) and changed (the card), Open the File Again, and a stand-in
  file from "Sandhill 0.3.0". They found three things, fixed: the
  left-out line named a table by its card name (`psa_elisa`), a saved file
  was readable only by its owner, and a copy not yet showing a table said
  nothing of the file in its header.
- The full runs once at the end: formatting and lint clean in both; the
  workspace's tests 1,475 passed, none failed (without a test R, so the
  statistics engine's R tests skipped; no R changed in this step); the
  app's 1,239 passed and 2 failed, the Console's and the editor's
  completion tests, the same pair as before.

**Not built, or different from the drawings.**

- **The double-click in Finder, the file's icon in Finder and Open With**
  need a Mac app build to be tried; the open path a double-click takes
  (the same function) was tried through the check aid. A file named at
  launch was not tried.
- **The results in an opened copy** are its files (the comparisons and
  figures open without R); the result panel draws again when R is
  ready, as for any session reopened. Without R the copy shows its tables
  and every answer, its result waiting for R.
- **Recent** lists an opened copy once it is kept (Save Session…), as
  any session, under the name it is kept by; a copy not kept and closed
  unchanged leaves nothing, and the file opens afresh next time.
- **The question for a changed copy** has three buttons (Cancel, Open the
  File Again, Go to the Copy) with a line under each choice, instead of
  the drawn choices and two buttons.
- **The type is plain data,** not a zip to Finder, so a double-click never
  goes to Archive Utility; the file is still a zip any tool can open.
