# Motifs against the genome

A plan for the Bulk ATAC-seq Guide's Motifs step, asked for by Juanjose on
2026-12-07 (Q897, after Q889) and **approved by him the same day
(Q903–Q908)**; the approved design is also section 7 of
`docs/design/atacseq-plan.md` (Motifs). Numbers were measured on the saved LNCaP results (GSE247591,
human) on the lab server, read-only. The mock picture is
`docs/design/ui/motifs-against-the-genome/mock-lncap.png`.

## Why

Motifs by bin compares the bins with each other: it finds the factors
that mark the regions that changed most. A factor whose motif sits in
every open region, changed or not, never stands out there. In LNCaP that
is FOXA1, the partner of the androgen receptor. This check asks a second
question: **which motifs are more common in this cell's open regions
than in the rest of the genome?**

## What it computes

- **Regions:** 20,000 open regions picked at random from the consensus
  regions, the same ones every time (choice 1).
- **Window:** the 200 bases around each region's summit, as Motifs by bin.
- **Background:** for each region, two random stretches of the genome of
  the same length, outside the open regions; one of each two is kept so
  that their GC content (the share of G and C letters) matches the open
  regions', and the rest of the difference is weighed out. This is
  monaLisa's genome background, which follows HOMER's.
- **Motifs and test:** the same as Motifs by bin: JASPAR 2024's motifs,
  one per factor (human first, Q888), and monaLisa's test (Fisher's
  test, p-values adjusted for the 816 motifs).
- **Rows of the figure:** motifs that are nearly the same DNA word share
  one row (monaLisa's motif similarity). FOXA1 and 27 other forkhead
  factors bind almost the same word, so no tool can tell them apart. The
  table keeps every motif.

**Time and memory** (LNCaP, 816 motifs, 4 cores; Motifs by bin today:
41 seconds):

| Regions | Time | Memory |
|---|---|---|
| 20,000 picked at random | 1.5 minutes | 8.4 GB |
| All 205,002 | 12 minutes | 33 GB |
| Three groups of 5,000 (choice 3) | 1.1 minutes | 6.9 GB |

About 3 GB of the memory is the genome, which monaLisa's genome
background reads in whole; the step frees it as soon as the check ends.
The app waits at most 10 minutes for an answer from R.

## What LNCaP shows

FOX motifs are in 27% of open regions against 12% of the genome (2.3
times); FOXA1's own motif 20% against 8.5%. CTCF is 3.6 times, the
androgen, glucocorticoid and progesterone receptors' word 2.1 times, then
AP-1, NFI, GRHL2 and HOX (HOXB13). The quick check for Q889 counted
only closer matches (FOXA1's in 6% of regions, here 20%), so its numbers
were higher (FOXA1 about 4 times), but FOXA1 stands out in both.

## How it shows up

- **Motifs step:** a second figure, "Motifs in all open regions, against
  the genome", below Motifs by bin, and a second table,
  `motifs_vs_genome.csv` (each motif: its share of open regions and of
  the genome, how many times more common, adjusted p, its row). The
  step's sentence gains a line: "Across all open regions: FOX, CTCF and
  androgen receptor motifs stand out against the genome".
- **Report:** in the Motifs section, after Motifs by bin, with a
  paragraph saying what each compares; the methods gain one sentence.
- **Slides:** one slide after Motifs by bin, titled from that sentence,
  its notes explaining the comparison.
- **Scripts:** one script drawing the figure from the saved table,
  without running the analysis again.
- **Kept apart from the heatmap:** a title that names the comparison; a
  different chart (two dots a row, not a grid of coloured cells); black
  and grey, not the heatmap's blue; and Motifs by bin gains the subtitle
  "Each bin against the other bins".

## Choices for Juanjose

1. **Which regions?** *Recommended: 20,000 picked at random,* 1.5
   minutes and 8 GB. Its numbers were within about a tenth of those from
   all regions (FOXA1 2.3 against 2.5 times, AR 2.1 against 2.1, CTCF
   3.6 against 4.0). All 205,002 regions take 12 minutes and 33 GB, past
   the app's 10-minute wait and a 16 GB Mac, and most of their p-values
   reach the smallest number R can hold, so they no longer rank the
   motifs.
2. **Background inside open regions?** *Recommended: outside them,* so
   the background is the rest of the genome. They are about 4% of it, so
   taking them in should change little (not measured).
3. **Opened, unchanged and closed apart as well?** *Recommended: in the
   table only, not in a figure* (1 more minute). In LNCaP the androgen
   receptor's motif is 3.8 times more common than in the genome where
   R1881 opened, and not more common where R1881 closed (0.8); FOXA1's
   is 2.7, 2.6 and 2.3 times in opened, unchanged and closed. A figure
   by group would look like the heatmap, which is what to avoid.
4. **One row per group of near-identical motifs?** *Recommended: yes*
   (15 rows); one row per factor fills the top with forkhead factors.
5. **Always part of Motifs?** *Recommended: yes,* with no extra setting.
6. **The LNCaP gate (Q889).** *Recommended:* FOXA1's row among the top
   5 against the genome, and AR, GR or PR among the top 10 of the
   most-opened bin. Both pass on LNCaP.

## Juanjose's answers (2026-12-07)

Every recommended answer:
- **Q903.** 20,000 open regions picked at random, the same ones every
  time (a fixed seed).
- **Q904.** The background is the genome outside the open regions only.
- **Q905.** Opened, unchanged and closed regions against the genome go in
  the table only, with no figure.
- **Q906.** Near-identical motifs share one row of the figure.
- **Q907.** It always runs with Motifs, with no setting.
- **Q908.** The LNCaP gate: FOXA1's row among the top 5 against the
  genome, and one of AR, GR or PR among the top 10 of the most-opened
  bin.
- **Q910**, with it: Motifs loads PubOmixR's style itself, so its figures
  look the same whatever ran before.

## As built (2026-12-07)

On LNCaP (human, read-only) the whole Motifs step took 2 minutes 50
seconds and 8.6 GB on 4 cores; Motifs by bin's table and sentence came out
exactly as before. The gate (Q908) passed: the forkhead row ("FOX: 28
factors", FOXA1 among them) came first against the genome, FOXA1's own
motif 11th of 816 at 2.4 times (20% of open regions against 8.2% of the
genome, and 2.5, 2.5 and 2.3 times in opened, unchanged and closed
regions), and AR first in the most-opened bin, with GR and PR in its top
10.
