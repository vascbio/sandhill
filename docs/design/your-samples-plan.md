# Your samples: levels, samples to keep, combined factors

Juanjose, 2026-11-23. Status: approved by Juanjose (2026-11-23) with every
recommended answer: the Levels… panel, an optional reason, Compare chosen
pairs.

## Why

Juanjose, 2026-11-23:
1. In Your samples, putting a factor's levels in order (each level is a
   submenu with Move Up and Move Down) is not straightforward.
2. People should be able to choose which samples to keep for the next
   steps and which to leave out.
3. In What to compare (the GEO page) and + Factor (the Guide), people
   should be able to combine two or more factors, for specific comparisons.

## Today

- A factor's column menu has Rename…, Add Level…, a "Level order" list
  where each level opens a submenu (Move Up, Move Down, Remove Level), and
  Remove Factor. The first level is the reference, which only the label
  "(reference)" explains.
- Samples can only be left out in the Quality check step (Leave Out a
  Sample…, with a reason the report gives), and only for the steps after it.
- Find changed genes already handles one factor with many groups: Compare
  two groups (any pair), Each group against the reference, Any difference
  among the groups. Two factors get the ready-made two-factor designs.
  There is no way to make one factor out of two.

## What changes

### 1. Levels…

The factor's menu gets **Levels…** in place of the "Level order" list.
It opens a small panel below the table, as Rename… does today:

```
Levels of treatment                                         Done
  Reference  (•) No treatment          9 samples    ↑  ↓
             ( ) Mechanical strain     9 samples    ↑  ↓    Remove
The reference is the group the others are compared with: a positive fold
change means higher than in the reference. The order is the order in plots.
```

- Choosing a level's round button makes it the reference (it moves to the
  top).
- ↑ and ↓ move a level one place; the first row's ↑ and the last row's ↓
  are greyed out.
- Remove shows only on a level no sample uses.
- Add Level… moves into the panel too.

### 2. Keep

Your samples gets a **Keep** tick box as its first column, all ticked at
first, as on the GEO page; a tick box in the header ticks or unticks all.
- An unticked sample is greyed and left out of every step from the
  Quality check on, plots included. The line above the table says "16 of
  18 samples kept".
- Unticking asks for an optional reason in the panel below the table
  ("Why leave it out? The report gives the reason."), which can be left
  empty; the report lists the samples left out in Your samples, with the
  reason when given.
- Ticking a sample again puts it back. Either change marks the steps after
  Your samples as needing a new run, as other changes there do.
- The Quality check's Leave Out a Sample… stays for samples that look wrong
  in its plots; those are left out of the steps after it, as now.

### 3. Combining factors

**In the Guide:** + Factor gets **Combine Factors…** (under the sample
sheet's columns, above New Factor…). It opens a panel with a tick box per
factor and sample-sheet column; ticking two or more shows the groups it
would make and their sizes:

```
Combine:  [x] genotype   [x] treatment   [ ] cell type
Makes 4 groups: Wildtype / No treatment (6), Wildtype / Mechanical strain (6),
NOTCH1+/- / No treatment (3), NOTCH1+/- / Mechanical strain (3)
                                                       [Add Factor]
```

The new factor is named after its parts ("genotype / treatment"), each
group joins the values with " / " (as Sandhill's plots already do), and the
reference is the group made of each part's reference. The original
factors stay; the user can remove them. A group with one sample is marked
"(1 sample)" in grey, as it can't be compared on its own.

**On the GEO page:** the Compare menu gets **Combine Labels…** at its end,
which shows the same tick boxes for the labels; Compare then reads
"genotype / treatment" and the sentence lists the combined groups. Also use
is hidden while labels are combined.

**Comparing chosen groups:** with one factor of many groups, Find changed
genes' Compare two groups picks one pair today. It becomes **Compare chosen
pairs**: a tick box per pair ("NOTCH1+/- / Mechanical strain vs Wildtype /
Mechanical strain"), each ticked pair giving its own results table, so one
run answers several specific questions.

## Questions for Juanjose

1. Levels:
   - **Recommended:** the Levels… panel with a Reference choice and ↑ ↓.
   - Or drag rows to reorder (harder to find, but quicker with many
     levels).
2. A reason for leaving a sample out in Your samples:
   - **Recommended:** optional; the report gives it when there is one.
   - Or required, as in the Quality check today.
3. Comparing chosen groups:
   - **Recommended:** Compare chosen pairs, ticking several pairs at once.
   - Or keep picking one pair per run.

## How it is built

- `crates/proto/src/guided.rs`: the Samples step keeps its own `left_out`
  (the field exists on every step); `guided_left_out` and the Quality
  check's request leave both lists out where they apply.
- `app/src/view/quick/differential.rs`: the Keep column, the Levels panel,
  Combine Factors…; `app/src/quick.rs`: edits for reference, move,
  combine (`Edit::CombineFactors`), kept samples.
- `app/src/quick/differential.rs`: Compare chosen pairs (several effects
  from one design).
- `app/src/welcome/start_screen/start_analysis/geo.rs` and
  `crates/daemon/src/quick/geo.rs`: Combine Labels… on the GEO page and the
  combined factor written with the analysis.
- The report (`crates/daemon/assets/quick/quick.R` and the report
  template): samples left out in Your samples and their reasons.
- Docs: `docs/decisions/window.md` (Your samples, Find changed genes, the
  GEO page).

## Checks

Tests for combining (names, groups, reference, one-sample groups), the
kept samples reaching the Quality check and Find changed genes requests,
the level edits, and several chosen pairs giving several tables; app and
daemon checks; then on Juanjose's screen with GSE337220: reorder and pick a
reference, untick two samples, combine genotype and treatment, compare two
chosen pairs.
