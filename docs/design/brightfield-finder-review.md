# Brightfield nucleus finder check, 2026-12-22

Juanjose paused automatic nucleus finding on 2026-12-22 (Q1741 A).
The Chinese pages and pictures mentioned below are on `ghostex/7fe4fadd`
at `a82ece19` under `docs/design/ui/brightfield/`. See `finder-choice.html`
for Q1663 and the `review/` folder for Q1664–Q1666 and Q1741.

Juanjose chose Q1662 A. Keep the Guide out of main until F1 reaches
0.80 and median absolute error in positive share is at most five
percentage points. Both must pass on the same 40 fields.

## Licence check before evaluation

Under [Sandhill’s rules](../decisions/licences.md) and
[section 7](brightfield-plan.md), code and model permissions are
separate. No model or Python package is included in this change.

- [InstanSeg code](https://github.com/instanseg/instanseg) is Apache 2.0.
  The [model index](https://github.com/instanseg/instanseg/blob/main/instanseg/bioimageio_models/model-index.json)
  and both downloaded model descriptions also specify Apache 2.0.
  The model file checksums matched their descriptions. The archives
  credit the following training sources.
  - [brightfield_nuclei 0.1.1](https://github.com/instanseg/instanseg/releases/tag/instanseg_models_v0.1.1)
    lists TNBC, LynSec, NuInsSeg and IHC TMA under CC BY 4.0 and
    CoNSeP under Apache 2.0. Model SHA-256
    `0c724da169d507d8dd2e206ad3675a0b1566824eee6e20ad9a0ba916311d9dd0`.
  - [single_channel_nuclei 0.1.2](https://github.com/instanseg/instanseg/releases/tag/instanseg_models_v0.1.2)
    lists CPDMI 2023 under CC BY 4.0 and DSB 2018 and BSST265 under CC0.
    Model SHA-256
    `118066231fb7753ffb048bcd2164186397bcc5c8fc4ad7f826efe928b515794c`.
  - These permit evaluation. Before offering downloads, verify the
    dataset credits separately and include the required notices.
    The test ran the packaged TorchScript files directly with temporary
    PyTorch 2.10.0 and torchvision 0.25.0 (BSD-3-Clause).
- [StarDist](https://github.com/stardist/stardist) code is BSD-3-Clause.
  The H&E weights use [MoNuSeg](https://monuseg.grand-challenge.org/Data/)
  (CC BY-NC-SA 4.0) with no clear broader permission. Excluded.
- [Cellpose](https://github.com/MouseLand/cellpose) code and
  [cpsam_v2](https://huggingface.co/mouseland/cellpose-sam) list
  BSD-3-Clause. The CC BY-NC training data trigger Sandhill’s separate
  non-commercial review. Excluded pending that decision.

## How the settings were chosen

Only human [DeepLIIF](https://zenodo.org/records/4751737) bladder fields
(CC BY 4.0, Ghahremani and colleagues) were read. From the same 125 sorted
filenames as before, development used every fifth file from 1 through
76. No development field shared the two coordinate numbers in a held-back
field name. Donor independence is unknown.

The RGB model used the original first panel. The single-channel model
used the sum of the two separated stains. Each input channel was scaled
by its 0.1 and 99.9 percentiles. Select the highest pooled F1 among
192, 256, 320, 384 and 512 pixels per side, then adjust the boundaries
at full resolution. Choose the DAB line with the lowest median error
on those 16 fields in steps of 10 from 50 to 800. Freeze before scoring.

| Model | Side | Expand without overlap | DAB line | Development F1 |
|---|---:|---:|---:|---:|
| RGB | 256 | 2 pixels | 600 | 0.424 |
| Single channel | 192 | 1 pixel | 590 | 0.464 |

The lines are for this test only. They do not validate the four grades.
Use fields 85 through 124 once per model. Reuse the original classical
result at 150. The share errors compare complete settings, so the change
in error cannot be attributed to the finder alone. Match red and blue
interiors from the final panel once at intersection over union ≥ 0.5.
Count a possible split or join when one object overlaps multiple others
by at least 50 pixels each. These counts can overlap misses and extras.

## One pass on 40 held-back fields

| Finder | F1 | Median error (points) | Matches | Misses | Extras | Possible splits | Possible joins |
|---|---:|---:|---:|---:|---:|---:|---:|
| Classical | 0.406 | 17.30 | 860 | 1,379 | 1,136 | 338 | 194 |
| InstanSeg RGB | 0.527 | 14.43 | 1,111 | 1,128 | 870 | 210 | 174 |
| InstanSeg single channel | 0.445 | 15.75 | 998 | 1,241 | 1,245 | 232 | 193 |

Neither target was reached. Stop before integration. See
Q1663.

## Q1663 A. Development review, 2026-12-22

Juanjose chose to investigate errors on development photos and improve
the colour model. The 16 development fields had 1,768 reference nuclei
and 1,528 predictions. The original RGB finder matched 690, missed
1,078 and had 838 extras. Of the misses, 248 had no intersection with
any prediction, 272 touched the frame, 142 had fewer than 150 pixels
and 164 overlapped at least two predictions by 50 pixels each. Categories
overlap. Only 69 extras had no intersection with the reference. A single
displaced nucleus can count as both a miss and an extra.

I visually checked fields Bladder_38000_38000_0_2, Bladder_38000_40000_0_1
and Bladder_48000_62000_2_1. The selected examples show a faint missed
shape, a pale extra detection, a dark cluster split into two and a
reference contour over pale background left of a visible nucleus.
The last pair shares only 5.7% of the union. These examples illustrate
the errors. They cannot establish how often a reference is wrong.

Two sensitivity checks used only the original development predictions.

- Holding the coordinates fixed, 345 more pairs match at 0.4 instead of
  0.5. F1 would be 0.635 instead of 0.424. That difference is 56% of
  the gap to 0.80. This also admits poorly drawn outlines.
- At 0.5, shifting the prediction mask once per field to maximise
  foreground correlation with the reference within 30 pixels on either
  axis raises matches to 1,127 (F1 0.684 with the original counts).
  This optimistic diagnostic accounts for about 71% of the gap. It
  uses the answers and cannot establish which side caused a shift.
  Using the accompanying DAPI image and summed stain intensity to
  estimate a shift independently gave only 772 matches (F1 0.468).
  These effects overlap. None is a correction applied to the test.

I kept both targets and the original matching rule. The new RGB finder
uses the same Apache-2.0 weights. It checks the original and its 180°
rotation at 192, 256 and 320 pixels. It keeps pixels supported by at
least two predictions of the same object and adds recurring detections
that are mostly clear of existing nuclei. It uses the rotated 192-pixel
result as the starting set, expands outlines by two pixels without
overlap and uses a DAB line of 420. The first ten development fields
selected settings. The last six checked them, though all 16 were used
in the earlier study. Development F1 rose from 0.424 to 0.458.
Median error went from 1.405 to 1.673 points. No reference, DAPI
image, coordinate offset or field identifier is used to make predictions.

The frozen method was scored once on the same 40 fields. Of 2,239
reference nuclei and 2,042 predictions, 1,184 matched. F1 was 0.553
and median absolute error was 6.63 percentage points. There were
1,055 misses, 858 extras, 186 possible splits and 166 possible joins.
The positive line also changed from 600 to 420, so the reduction in
error cannot be credited to outlines alone. Neither target passed.
See Q1664 and the development crops.

## Q1664 A · Checking the reference, 2026-12-22

Juanjose asked for a development-only check before any more tuning.
I used the same 16 human bladder fields and the frozen Q1664 finder.
The best whole-field shift between the reference and the haematoxylin
panel was zero in both directions in all 16. DAPI itself moved relative
to the reference (−10 to +5 pixels across, −1 to +10 down).

I compared the darkness of the colour and haematoxylin photos, without
using predictions or outlines to choose the shift. I smoothed at 2 pixels,
removed the local background at 18 pixels and divided by background
raised to 0.6 (minimum divisor 1). I used the peak cross-correlation
within 40 pixels each way. To bring haematoxylin to the colour photo,
the shifts in development order (right, down in pixels) were
(8,3), (9,3), (10,6), (7,4), (5,5), (5,4), (4,3), (4,3),
(3,4), (3,6), (1,8), (1,8), (1,7), (−1,8), (−1,6), (−2,7).
The median distance was 7.2 pixels. A single shift for all photos
would miss the change in direction.

I moved the outlines in memory for a second score, clipping at the
edge and retaining all 1,768 original nuclei in the denominator.
With 1,546 predictions and the same one-to-one 0.5 overlap rule,
matches increased from 758 to 1,148, misses fell from 1,010 to 620
and extras from 788 to 398. All 16 fields gained matches. Pooled F1
rose from 0.45745 to 0.69282, closing 69% of the distance to 0.80.
Moving outlines does not change either positive count. Median absolute
error stayed at 1.673 percentage points. This measures sensitivity
to alignment. It cannot assign 69% of errors to the reference.

I inspected four 150 × 150 crops with surrounding context. I counted
outlines by centre, compared haematoxylin and DAPI with the original
photo, and estimated visible centres by eye. Distances are from the
original outline centre before shifting. Five pixels is a descriptive
cutoff here only. Estimates near it can change with a few pixels.

| Bladder field | Crop origin x,y | Outlines | Paired by eye | At least 5 px away | Approx. distances in px |
| --- | --- | ---: | ---: | ---: | --- |
| 38000_38000_0_2 | 100,12 | 5 | 5 | 5 | 6–10 |
| 38000_40000_0_1 | 10,10 | 6 | 6 | 6 | 20–43 |
| 38000_46000_1_1 | 60,165 | 16 | 14 | 10 | 1–7 |
| 48000_62000_2_1 | 160,80 | 4 | 4 | 4 | 5–12 |

Median distance over 29 pairs was about 6.5 pixels. In the crowded
third crop, outlines 77 and 94 were hard to place individually.
I saw no clear extra outline or certain omission. One likely omission
in the first crop near (135,83) has faint support in both stains.
Two faint spots in the third crop near (80,20) and (130,105) were
inconclusive. Coordinates here are relative to the crop. This small
purposive sample is a visual check, not an expert recount.

A separate alignment check is justified. Local differences as large
as 43 pixels make automatic replacement unsafe. Keep the official
reference, overlap rule, targets and 40 held-back fields unchanged.
No held-back files were opened. See Q1665.

## Q1665 A · Local alignment on development photos, 2026-12-22

Juanjose asked for a separate score. I kept the finder, DAB threshold,
reference counts and one-to-one overlap requirement unchanged. I used
only the same 16 development photos. No held-back field was opened.

On each colour image I compared 225 overlapping 96 × 96 pixel regions
with the haematoxylin image, using the same contrast preparation as
above. Centres were 32 pixels apart. I searched up to 48 pixels each
way by normalised correlation and checked the reverse direction.
3,535 of 3,600 regions scored at least 0.45 both ways and returned
within five pixels. I smoothed the shifts over neighbouring regions
(Gaussian width one grid step, squared weaker correlation as weight,
whole-field shift weight 0.012), interpolated between centres and
sampled the original outlines in memory by nearest pixel. Neither
predictions nor outlines selected shifts. All 23 labels lost at the
image boundary or during resampling still count as misses.

| Development comparison | Matches | Misses | Extras | Pooled F1 | Median absolute error in percentage points |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original | 758 | 1,010 | 788 | 0.457 | 1.67 |
| Whole photo | 1,148 | 620 | 398 | 0.693 | 1.67 |
| Local | 1,201 | 567 | 345 | 0.725 | 1.67 |

I inspected one 150 × 150 crop per field, using the same four crops
as before and (180,180) as the origin elsewhere. I compared the stain,
both alignments, the plain colour image and the finder outlines.
For the same 29 visually located centres, median distance went from
6.5 to 2.4 to 2.3 pixels. Counts at least five pixels away fell from
25 to 8 to 2. Only 15 of 29 were closer than with whole-photo alignment.
The large nucleus previously 43 pixels away was now about 4 pixels
away. That field alone contributed 26 of the 53 net gains. Across
fields 13 improved, two tied and one lost two matches. In field
48000_62000_0_2 two blue neighbours still shared one reference outline
while the finder drew two. The likely omission in 38000_38000_0_2
remained. Visual inspection cannot settle these labels.

At fixed counts (1,768 reference, 1,546 predicted), F1 of 0.80 needs
1,326 matches, 125 more. Even recovering all 23 lost labels would
leave a gap. Alignment alone cannot improve positive share because
it changes neither count nor grade. Three fields still exceeded five
points of error. The median passes only on development data. This
does not establish a ceiling or a new official result. I recommend
pausing tuning until an independent check on human photos with
outlines drawn directly on the colour image. See Q1666.

## Q1666 A · Independent check, 2026-12-22

Juanjose paused tuning. Both sets below are human and absent from the
training list shipped with brightfield_nuclei 0.1.1. That is a check
of published sources, not a guarantee of patient independence.
The split is by source image. I made no settings changes and scored
each reserved photo once. Neither set replaces the original test.

- [CryoNuSeg v7](https://www.kaggle.com/datasets/ipateam/segmentation-of-nuclei-in-cryosectioned-he-images)
  by Mahbod and colleagues. Kaggle lists MIT. The authors describe
  [manual ImageJ tracing](https://github.com/masih4/CryoNuSeg)
  on H&E crops from 30 frozen TCGA slides across ten organs. I used
  the first biologist's original labelled masks, without erosion or
  modification. One 512 × 512 tile per slide. Suffix 01 per organ
  was development, 02 and 03 were reserved. This is an external
  evaluation, separate from the authors' ten-fold training benchmark.
  H&E has no positive-share labels.
- [BC-DeepLIIF](https://zenodo.org/records/4751737) by Ghahremani
  and colleagues, CC BY 4.0. The [authors](https://github.com/nadeemlab/DeepLIIF#contributing-training-data)
  describe manual segmentation of 41 human breast Ki-67 photos from
  BCDataset, whose original annotations were centres. I used the 41
  unsuffixed PNGs from the two BC archives (35 and 6), one released
  512 × 512 colour panel and its final mask per source. No numbered
  variants, overlapping crops or inferred stain images were scored.
  This differs from the 164 crops mentioned in the paper. Image 7
  was inspected for format and kept for development. The other 40
  were reserved before scoring, independent of the authors' split.
  I kept the earlier decoder. Red and blue interiors give the positive
  and negative nuclei. Green separates them and does not count towards
  overlap. Thick borders can therefore affect F1.
- [LyNSeC 1](https://zenodo.org/records/8065174), CC BY 4.0, has
  87,316 nuclei from four lymphoma cases. Two trained students traced
  contours and marked positive and negative cells. InstanSeg names
  LyNSeC as training data, so I excluded it from independent scoring.

Same six views, two-pixel expansion and DAB threshold 420 as Q1664.
F1 pools one-to-one matches at overlap of at least 0.5. The share
error is the median absolute difference per photo in percentage points.
Possible splits and joins use the earlier 50-pixel overlap check and
can also count as misses or extras.

| Set | Photos | Reference | Predicted | Matches | Misses | Extras | Possible splits / joins | F1 | Share error |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| CryoNuSeg development | 10 | 2,967 | 1,774 | 1,155 | 1,812 | 619 | 102 / 434 | 0.487 | — |
| CryoNuSeg reserved | 20 | 5,521 | 3,336 | 2,426 | 3,095 | 910 | 125 / 695 | 0.548 | — |
| BC development | 1 | 180 | 89 | 27 | 153 | 62 | 0 / 1 | 0.201 | 39.71 |
| BC reserved | 40 | 6,051 | 5,143 | 1,590 | 4,461 | 3,553 | 16 / 158 | 0.284 | 10.03 |

Neither held-back set reached 0.80. The breast set also exceeded five
points. The finder overestimated positive share in 39 of 40 fields.
Only ten were within five points. A change of reference alone does not justify release. I recommend
keeping the original test and pausing automatic detection. The two
examples on Q1741 are development
crops. No official scores, settings or product files changed.
