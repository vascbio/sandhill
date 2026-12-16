# The Guide's Pathways step, redesigned

Status: **answered and built** (Juanjose, 2026-12-16: option C with
Method as a menu too, and P2–P5 A; "Answers" and "As built" below).
Written on 2026-12-16 after his "Pathways页面也太乱，按钮太多，需要重新设计"
(the Pathways page is too busy, too many buttons; it needs a redesign),
with a picture of step 8 of a Bulk RNA-seq Guide (three comparisons, GSEA and
KEGG chosen, the cutoffs and Merge similar GO terms open, a dot plot and a bar
plot for each comparison). No code has changed. It follows the way part 3 of
`docs/design/find-changed-genes-plan.md` was done (answered option C on
2026-12-15, F1–F7) so that the two steps read alike.

Drawings, light and dark, at real size: `docs/design/ui/pathways/`
(`build.py` makes `drawings.html` and the PNGs; `now/` holds pictures of
today's page; `fig/` the figures, today's and as proposed). The page with the
drawings and the questions, in Chinese: `docs/design/ui/pathways/questions.html`.

## 1. How the page was looked at

- A test app with its own temporary home and its own background program,
  on This Mac, R 4.6.2 with a library made for the tests (read only:
  PubOmixR 0.3.7, clusterProfiler 4.20.3, org.Hs.eg.db 3.23.1), built from
  main 14801740 (nsh 0.10.0, with Find changed genes' option C).
- Human data only, GEO's GSE52778 (airway smooth muscle cells, eight samples,
  untreated or dexamethasone, four cell lines):
  - one comparison, dexamethasone vs untreated: 85 terms higher, 81 lower;
  - three comparisons, from Find changed genes' "Each cell_line against
    N61311": N052611 (73 higher, 26 lower), N080611 (180, 0) and N061011
    (39, 0). This is the shape of his picture: three comparisons, and some
    with no terms on one side.
- States pictured, light and dark, in a 1,760 × 1,100-point window with the
  right column and the Console hidden (`now/`): before a run with the
  choices closed and open, running, finished, finished with Change… open,
  and Change… with GSEA and KEGG pressed after a GO run, which is his
  picture. The screen was locked, so the app drew its own windows.
- Not run: GSEA, g:Profiler and the downloaded gene sets (KEGG, Reactome,
  WikiPathways, transcription factor targets). They download gene sets or
  send the gene lists to a website; what their page shows is read from the
  code.
- The figures as proposed (`fig/proposed-*`) are the same saved results
  drawn again with PubOmixR 0.3.7 and a few lines of ggplot2
  (`proposed.R`), to show what a fix would look like; they are not
  Sandhill's code.

## 2. What makes it busy

With three comparisons the page holds 33 buttons: Ask AI; three methods and
eight gene sets; for each comparison two Options…, two Ask AI and two
tables; and the footer's three. His picture, which ends at the first
comparison's tables, shows 18 of them. Below, `choices.rs` is `app/src/quick/view/pathways.rs`,
`pathways.rs` `app/src/quick/pathways.rs`, `view.rs`
`app/src/quick/guided/view.rs` and `guided.rs` `app/src/quick/guided/mod.rs`.

Said more than once:

1. **The comparisons, twice**: a sentence lists them ("For N052611 vs N61311,
   N080611 vs N61311 and N061011 vs N61311.", `pathways_text`,
   `guided.rs:717`, shown by `view.rs:2025`), and each result is headed by
   its comparison again (`view.rs:2802`).
2. **What the step finds, twice**: the step's explanation ("Pathways and
   other gene sets that stand out…", `view.rs:237`) and the method's own
   sentence at the top of the choices (`method_explanation`,
   `pathways.rs:43`, drawn by `choices.rs:139`). Before a run, "It makes two
   figures…" sits between them.
3. **"Term hits" is Higher plus Lower** (`view.rs:2819`), a third number
   that Find changed genes calls "In all".
4. **Notes on their own lines**: the method's line under its buttons, the
   gene sets' "Works offline." or "Downloaded once into results/genesets,
   then offline." under theirs; and KEGG's licence inside its button's name,
   "KEGG pathways (free for academic use)" (`pathways.rs:56`), the widest
   button.

Choices that don't apply, shown anyway:

5. **Merge similar GO terms**, greyed with a line saying why, for every
   method and gene set but clusterProfiler on GO (`choices.rs:236–257`):
   his picture (GSEA, KEGG) has the greyed tick and its line.
6. **Gene set sizes**, greyed with a line, for g:Profiler
   (`choices.rs:226–233`).

Layout:

7. **Eleven buttons of choices in one column**: three methods, eight gene
   sets in one or two rows, muted headings 6 points apart (`look::GAP_6`),
   the whole width (`choices.rs:96–176`).
8. **Before a run the choices hide behind Change…** (`view.rs:2030`, only
   while `q.guide_choices` is Pathways): the page says "The usual choices
   are picked; change them if you like." without saying which. Find changed
   genes shows its choices before a run since 2026-12-15 (F1).
9. **After a run, Change… puts the choices above the results**
   (`view.rs:2024–2032`): with them open the first figure starts half a
   screen down, as in his picture.
10. **The choices stay open and pressable while it runs**; a press changes
    the next run (as Find changed genes did before F2).
11. **Each comparison repeats the whole block** (its name, three numbers,
    two figures each with Options… and Ask AI, Tables with two buttons;
    `view.rs:2794–2878`): with three comparisons, six figures, twelve figure
    buttons and six table buttons, about two and a half screens.

### 2.1 The faults in his picture, checked

- **The choices shown are not what the results were found with: real.**
  Change… shows the card's choices (`q.card.enrichment`), which a press
  changes at once (`quick_set_enrichment`, `pathways.rs:395`); the results
  are the run's (`step.requests`). Nothing says which: each result is
  headed only by its comparison (`view.rs:2802`), the step stays done and
  green, and the footer says "Ready to continue". Reproduced
  (`now/changed-choices-*`): a GO biological process over-representation
  run, then GSEA and KEGG pressed: the method's sentence turns to GSEA's,
  the figures stay the GO run's. That is his picture.
- **"GO:BP" on the bar plot while KEGG is chosen: not a wrong label.**
  PubOmixR takes the axis title from the result's `source` column
  (`vizEnrichment()`'s `geneset_label`), and the result shown was a GO
  biological process run (above). It is GO's short code, though, where the
  page says "GO biological process".
- **The dot plot's x numbers run together: real, when a side has no
  terms.** Sandhill draws the dot plot 14 by 7 inches only when both sides
  have terms (`enrichment_plots`, `crates/daemon/assets/quick/quick.R:2835`),
  else at every figure's 8 by 6; PubOmixR still gives the empty side half
  the width, a blank panel with only its title ("Higher in N61311" over
  nothing; `.make_panel` in `vizEnrichment.R`). The side with terms gets
  about a third of 8 inches after its names and keys, and its numbers touch:
  "0.0250.050.0750.10.125" on N061011 vs N61311 (`now/three-done-scrolled-*`),
  as in his picture. With both sides, at 14 by 7, they come close but stay
  apart.
- **The bar plot's "2 1 0 1 2": meant, but not said.** Bars for terms
  higher go right and lower go left, and the axis shows −log₁₀ FDR on both
  sides as positive numbers (`abs()` in `.viz_ora_bar`). Nothing on the
  figure says which side is which (its colour key is off), and when a side
  has no terms its half stays empty (the limits are the same both ways):
  his first comparison (0 higher) and N080611 and N061011 here.
- **Also found: the bar plot's names run into each other.** With 20 bars
  at 8 by 6 inches a name that wraps to two lines overlaps the next row's
  ("SRP-dependent cotranslational protein targeting…" over "Regulation of
  heart contraction" and "Metal ion transport", N052611 vs N61311; the same
  on dexamethasone vs untreated). Real.
- **The right column cut off: not in Sandhill.** At 1,760, 1,600 and 1,360
  points wide, the 30% column wraps What to look at whole. In his picture
  What to look at starts about 1,295 points from the Guide's left edge, as
  it does in a 1,760-point window (1,297): his window was about that wide,
  and the picture, 1,601 wide, ends inside the column. The header's file
  chip is cut at the same edge ("01.").
- Seen in passing, not this page's: the "Pathways finished in 15s" notice
  sits over the footer's buttons for a few seconds after a run
  (`now/three-done-*`).

## 3. What every option does

These follow rules already answered (Q1335–Q1340: each thing said once, a
finished step's explanation folded under About this step; Find changed
genes' F2), so all three options share them. Drawings `all-running`,
`all-done`, `all-third`.

- **Run closes the choices** to one line of what runs: "Over-representation
  (clusterProfiler) · GO biological process · 3 comparisons · terms with
  adjusted p below 0.05, gene sets of 10 to 500 genes · the changed genes of
  Find changed genes (…)" (10).
- **One line says what the results were found with**, over them: "Found
  with Over-representation (clusterProfiler) · GO biological process · terms
  with adjusted p below 0.05, gene sets of 10 to 500 genes" (fault 1).
  After Change… and another press it stays as it was, and the footer says
  "Your changes apply when it runs again." (new words: today both this step
  and Find changed genes still say "Ready to continue" then); the figures
  stay until Run Again, as on Find changed genes (Q1334's hiding is for an
  agent's Apply). Find changed genes has the same gap, milder because its
  result line names the method and the comparison but not, say, the batch
  handling; for the two steps to read alike the footer's line goes to both.
- **Each thing said once**: before a run the comparisons in Find changed
  genes' one line ("3 comparisons: each cell_line against N61311. Show
  all 3"), after it only in the results (1); what the method finds once, in
  its help (2); "In all" for Term hits (3); KEGG's licence on its line, out
  of its button (4).
- **Each comparison a row with its numbers** ("N080611 vs N61311 · 180
  higher · 0 lower · 180 in all"), the first open, the others folded, each
  opening with a click (11), if P2 is answered A or B. This hides the other
  comparisons' figures behind a click, as Q1335's option B would have
  hidden a figure's buttons, which he turned down for option A (everything
  shown); and Find changed genes shows all its comparisons open
  (`changed_results`, `view.rs:2537`), so with A it folds them the same way.
- **The choices a method doesn't take are not shown** (Merge similar GO
  terms but for clusterProfiler on GO; the gene set sizes with g:Profiler);
  the method's help says what it takes (5, 6), if P3 is answered A.
- **The figures**, if P4 is answered A or B (drawings `all-done`,
  `all-third`; `fig/proposed-*`):
  - a dot plot with one side empty is that side's panel alone, at the full
    width, its numbers apart;
  - the bar plot shows its colour key naming the sides ("Higher in
    N052611", "Higher in N61311"); with one side, only that side's half,
    the names beside the bars;
  - names on one line up to 60 characters, and the figure taller when two
    lines are still needed, so names never overlap;
  - the gene sets named in words, "GO biological process", as the page
    names them.
- **Kept**: Options… and Ask AI under each figure (Q864, Q1335), the
  numbers as plain numbers (Q1338), What to look at in the 30% column
  (Q919), with a sentence on the bar plot added: "In the bar plots, the
  longer the bar, the surer."

## 4. Option A: the same page, each thing said once

Drawing `a-ready`.

- **Changes:** the common changes above, nothing else. The choices show
  before a run (8) and stay in one column, in today's order: Method, Gene
  sets, Cutoffs.
- **Removed:** the repeats (1–4) and, with P3 A, what doesn't apply (5, 6).
- **Kept:** the three method buttons and the eight gene set buttons.
- **Against the rules:** none.
- **After a run**, Change… shows the same choices above the results.
- **What it leaves:** eleven buttons of choices in one column; the right
  side stays empty before a run.

## 5. Option B: three rows, each with its menu

Drawings `b-ready`, `b-menu`.

- **Changes:** the choices become one group of three rows
  (`look::group()`): Method (its value and one line), Gene sets (its value
  and where it comes from), Cutoffs (the term cutoff; the sizes and merging
  under it). Each row's menu holds that row's choices: Gene sets' menu has
  the eight, each with its line (KEGG's licence there), and My Own GMT
  File… at its end; Cutoffs' opens the three numbers and the tick.
- **Removed:** every button of the choices but the three menus.
- **Folded:** everything but the chosen values, into the menus.
- **Against the rules:** Q1335 A (everything shown): the other choices are
  one click further away.

## 6. Option C: the choices at the left, their help at the right (recommended)

Drawings `c-ready`, `c-cutoffs`, `c-change`.

- **Changes:** as Find changed genes' option C as built. Before a run the
  choices show (8). In the middle column, short: the three method buttons;
  Gene sets as a menu (as Batch handling, F5); the cutoffs as one line,
  "Terms: adjusted p below 0.05, gene sets of 10 to 500 genes, similar GO
  terms not merged.", ending in Change…, which opens the three numbers and
  the tick in place (`c-cutoffs`). In the 30% column, from the title down,
  what the choices mean: the method (what it finds, and that it takes Find
  changed genes' changed genes, or that GSEA ranks every gene instead), the
  gene sets (where they come from, offline or downloaded once, KEGG's
  licence), and Merge similar GO terms when it applies. After a run, Change…
  shows the same choices above the results and the help above What to look
  at (`c-change`, his picture as it would be).
- **Removed:** the eight gene set buttons (one menu), the notes under the
  buttons (in the help), the method's sentence above the choices.
- **Folded:** nothing but the gene sets' list, into its menu.
- **Against the rules:** a small widening. `window.md` (2026-12-15, F1)
  lets the 30% column of Q919 hold what Find changed genes' choices mean,
  before a run and after Change…; option C does the same for Pathways, so
  the rule would name both steps.
- **Why it is recommended:** it removes most buttons of the choices (eleven
  to four), uses the empty right side, and reads like Find changed genes,
  the step before it.

## 7. What else uses this page

- **Explore a Table's Find Enriched Pathways** shares the choices
  (`find_pathways`, `choices.rs:18`): asked (P5). It has no notes column,
  so option C's help sits under the choices there, as Find changed genes'
  does (`find_changed_genes_below`).
- **Bulk ATAC-seq and ChIP-seq / CUT&RUN / CUT&Tag** add "Every changed
  region / Only regions at promoters" (`choices.rs:154–190`): two buttons
  beside Method in options A and C, a fourth row in B; their line goes to
  the help. Q1340 (every Guide that uses the shared step page) applies.
- **GSEA's figures** (volcano, ridge and bar) get the same rows and line;
  its bar plot has a signed axis and its own key already, so only the
  names' overlap fix reaches it.
- **Single-cell's Pathways** in R (`single_cell/view.rs:800`) and Python
  (`single_cell/python/pathways.rs`) have their own pages and are not
  touched.
- **The report, slides and scripts** place the figures the step saved
  (`report-slides-plan.md`); fixed figures reach them when Pathways runs
  again.

## 8. What each part costs

"Small" is under an hour, "medium" about half a day, "larger" about a day,
each with its tests.

| Change | Where | Size | Tests whose words or parts change |
|---|---|---|---|
| Run closes the choices; the running line | `view.rs` Pathways body, `guide_choices` cleared on run | small | a new screen test |
| The line of what the results were found with | `view.rs:2794` `pathway_results`, from each run's `settings.choices` | small | a unit test of the words |
| "Your changes apply when it runs again." when the card differs from the run, here and on Find changed genes | `view.rs` `footer_state` | small | a unit test; `app/tests/find_changed_genes.rs` if it reads the footer |
| Comparisons once, "In all", KEGG's licence on its line | `guided.rs:717`, `view.rs:2819`, `pathways.rs:56` | small | `guided/mod.rs` tests at 1364–1650 |
| Each comparison a row, the first open (P2 A or B) | `view.rs` `pathway_results`, a fold per comparison in `Quick`; with A also `changed_results` (`view.rs:2537`) | medium; a little more with A | a new screen test; `app/tests/find_changed_genes.rs` with A |
| Hide what the method doesn't take (P3 A) | `choices.rs:226–257` | small | none found by words |
| Option A | `choices.rs` | small | as above |
| Option B's rows and menus | `choices.rs` (new rows and menus) | larger | a new screen test; `app/tests/guide_ai.rs` if an agent's suggestion names a choice |
| Option C's two columns | `choices.rs` split into choices and help (as `DeView`), `view.rs` puts the help in the 30% column (as `changed_help`) | medium | `notes_column_tests.rs`, `guide_calm.rs`, a new screen test |
| Figures in PubOmixR (P4 A) | `vizEnrichment.R` (`.viz_ora_dot`: one panel when a side is empty; `.viz_ora_bar`: the key, one side's limits, the names' room), a new version pinned in Getting Ready; `quick.R` `enrichment_plots` passes the gene sets' name | medium | `crates/daemon/tests/figure_options.rs` and `guided.rs` (pathway figures); PubOmixR's own tests |
| Figures in Sandhill only (P4 B) | `quick.R` `enrichment_plots` (draws the side alone, adds the key and limits, sizes by bars) | medium | as above |

Option A is about a day with its tests; B about two; C about a day and a
half (Find changed genes' split is there to follow). The figures add about
half a day either way. The check aid's `quick enrich-method` and
`enrich-sets` keep working; a `guide pathways-open N` would let the screen
tests open a folded comparison without a click.

## 9. Questions for Juanjose

Tagged P1–P5 on the page; their Q numbers are given when the answers are
recorded.

- **P1. Which page?** A. Option A, the same page said once. B. Option B,
  three rows with menus. C. Option C, the choices at the left and their help
  at the right (**recommended**). D. Keep today's page.
- **P2. Several comparisons?** A. Each a row with its numbers; the first
  open, the others folded, each opening with a click, on Pathways and on
  Find changed genes alike (**recommended**: it cuts most of the page's
  buttons, and the two steps read alike). B. The same on Pathways only.
  C. All open, one under another, as today on both. A and B hide the other
  comparisons' figures behind a click, against the spirit of Q1335 A
  (everything shown).
- **P3. Choices the method doesn't take** (Merge similar GO terms but for
  clusterProfiler on GO; gene set sizes with g:Profiler)? A. Not shown; the
  method's help says what it takes (**recommended**). B. Greyed with a line
  saying why, as today.
- **P4. The figures' faults** (numbers run together when a side has no
  terms, the bar plot's unnamed sides and empty half, names over each
  other)? A. Fixed in PubOmixR, a new version pinned, so the figures are
  right wherever PubOmixR draws them (**recommended**). B. Fixed in
  Sandhill's drawing code only, PubOmixR unchanged. C. Left as they are.
- **P5. Which pages change?** A. The Bulk Guides' Pathways (RNA-seq,
  ATAC-seq, ChIP-seq / CUT&RUN / CUT&Tag) and Explore a Table's Find
  Enriched Pathways, which shares the choices (**recommended**). B. The
  Guides only.

## 10. Answers (Juanjose, 2026-12-16)

- **P1:** C, the choices at the left and their help in the 30% column at
  the right, with his note "Method也改成下拉列表框的形式" (Method as a menu
  too): Method and Gene sets are both menus, as Batch handling is on Find
  changed genes.
- **P2:** A. Each comparison a row with its numbers, the first open, the
  others folded, on Pathways and on Find changed genes alike.
- **P3:** A. The choices a method doesn't take are not shown; its help
  says what it takes.
- **P4:** A. The figures fixed in PubOmixR, as 0.3.9, and the pin moved.
- **P5:** A. The Bulk Guides' Pathways and Explore a Table's Find Enriched
  Pathways.

## 11. As built (2026-12-16)

Option C with Method a menu too, P2–P5 A, in the Bulk RNA-seq, ATAC-seq
and ChIP-seq / CUT&RUN / CUT&Tag Guides and Explore a Table.

- **The form** (`app/src/quick/view/pathways.rs`) gives its choices and
  their help apart (`PathwaysView`, as Find changed genes' `DeView`):
  Method and Gene sets menus (`pathways-method`, `pathways-sets`; ATAC's
  Regions or Peaks a third), the cutoffs line with its Change… opening the
  numbers and Merge similar GO terms in place (`Item::PathwayCutoffs`), and
  the help: the method, the gene sets (KEGG's licence, offline or
  downloaded once), merging when it applies. The Guide puts the help in
  the 30% column before a run and above What to look at with Change…;
  Explore a Table under the choices.
- **The words** (`app/src/quick/pathways.rs`): `cutoffs_words`,
  `found_with` and `running_words` say only the cutoffs the method takes;
  `sets_name` names a GMT file by its file; KEGG's name lost "(free for
  academic use)", now its note. The comparisons once before a run
  (`pathways_comparisons`): "For N052611, N080611 and N061011, each
  against N61311."
- **The step** (`app/src/quick/guided/view.rs`): the choices before a
  run, no footer Change… before one; Run closes them (and the cutoffs) to
  the running line; "Found with …" over the results; several comparisons
  as rows with their numbers (`comparison_row`, opened or folded in the
  Guide's `opened` set, the first open), on Find changed genes too, where
  the method is said once over the rows and the numbers only on the row;
  "In all" for Term hits; "Your changes apply when it runs again." when a
  finished step's choices differ from its run's
  (`choices_changed_since_run`: Pathways' method, sets, file and the
  cutoffs it takes; Find changed genes' method, design, batch handling,
  shrinking and comparisons, its cutoffs applying at once, Q1368).
- **The figures**: PubOmixR 0.3.9 (f62ff2d, local, pinned in
  `crates/daemon/src/quick/setup.rs`); `quick.R` passes each side's name
  to the bar plot, saves the gene sets' name in words with the result
  (`sets_words`, an older result's source code read in words) for its
  axis, keeps names on one line up to 60 characters and draws the bar
  plot taller when its rows and two-line names need it (`bar_height`).
- **Check aid**: `guide comparison N` opens or folds the open step's Nth
  comparison; `quick open pathway-cutoffs` opens the cutoffs.

Checks: PubOmixR's own tests (15,543, with the one side and the key);
the daemon's pathway figure test with 0.3.9's checks, the pin's test and
the guided run to the report; the app's unit tests (the words, the
comparisons line) and a screen test, `app/tests/pathways_page.rs` (the
page before a run after a real DESeq2 run: the menus, the help, what the
method doesn't take, the cutoffs' Change…), with the screen tests the
change touches. The run itself, the "Found with" line and the folded
comparisons were checked on GSE52778 in a test app: before and after,
light and dark, in `docs/design/ui/pathways/built.html`.

## 12. Decisions this would add

A bullet in `docs/decisions/window.md`, beside Find Enriched Pathways'
choices (2026-11-21, whose list of choices stays as it is): the choices
before a run, closed to one line while it runs; the line of what the results
were found with; the option chosen and its layout; the comparisons as
answered (P2); what isn't taken (P3). With P4 A, the PubOmixR pin in the
same file moves to the new version, and the figures' rules (one panel when a
side is empty, the bar plot's key) join the PubOmixR paragraph.
