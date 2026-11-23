# What to compare in a GEO study

Juanjose, 2026-11-23. Status: approved by Juanjose (2026-11-23) with every
recommended answer: the Compare menu with Also use tick boxes, named
"Compare:".

## Why

Juanjose, 2026-11-23, about the GEO samples page: "Groups come from" confuses
people; they don't know what it is for. And how would someone set up a
comparison with more than one factor?

## What happens today

- The menu picks one GEO label, for example `treatment`. Its values become
  the groups that Find changed genes compares (No treatment and Mechanical
  strain in GSE337220); a control-like value is the reference.
- Every other label (`genotype`, `cell line`...) is kept as a column of the
  samples sheet in `data/`, but is not a factor.
- In the Guide, Your samples → + Factor can turn any of those columns into a
  factor later. With two factors, Find changed genes already offers the
  ready-made designs: each factor, one factor within each level of the
  other, their interaction, and a custom formula.

So more than one factor is possible today, but only in the Guide, and
nothing on the GEO page says so.

## What changes

Below the samples table, a small section **What to compare**:

1. **Compare:** [treatment ▾]. The menu lists the same labels as now, with
   the suggested one picked. Under it, in grey, what it means for these
   samples: "Find changed genes compares No treatment (reference, 9 samples)
   with Mechanical strain (9 samples)."
2. **Also use:** a tick box for each other label whose values differ
   between the kept samples, for example ☐ genotype (Wildtype, NOTCH1+/-).
   None ticked at first. Under it, in grey: "A ticked label becomes a second
   factor: Find changed genes can then compare within each genotype, take it
   into account, or test whether the change differs between genotypes. You
   can add factors later in Your samples too."
3. Labels that are the same for every kept sample (`cell line: Human iPSC`)
   are not offered, as now.

The "Group" column in the table keeps showing the Compare label's values.
The analysis is created with the Compare label as its first factor and each
ticked label as another factor, each with a control-like value as its
reference when there is one. The Guide's Your samples shows them all, so
they can still be renamed, reordered or removed there.

## Questions for Juanjose

1. The page:
   - **Recommended:** the Compare menu plus Also use tick boxes, as above.
   - Or only rename and explain the menu; extra factors stay in the Guide's
     + Factor.
2. The menu's name:
   - **Recommended:** "Compare:" with the sentence under it.
   - Or "Groups to compare:".

## How it is built

- `crates/proto`: `GuidedCreateGeo` carries the Compare label and the
  ticked labels (today one `group`).
- `crates/daemon/src/quick/geo.rs`: `finish_inputs` makes one factor per
  label (`geo_factor`), the Compare label first.
- `app/src/welcome/start_screen/start_analysis/geo.rs`: the section, its
  sentence, and the tick boxes (Kit checkboxes, `look::` sizes).
- Docs: `docs/decisions/window.md` (the GEO samples page).

## Checks

Daemon tests for the factors written (one label, two labels, a label that
doesn't vary); app fmt, clippy and tests; then GSE337220 on Juanjose's screen:
Compare treatment, also genotype, and Find changed genes offering the
two-factor designs.
