# Brightfield phase 1 · People mark nuclei, Sandhill calculates scores

Juanjose, 2026-12-30. Q1707 A allows graded points, hand outlines and
QuPath nuclear outlines. Q1708 A requires reviewing the entire chosen
area in tiles, without sampling. Q1709 A requires the arithmetic and
handling checks below, with independent validation before enabling
either measured colour score. Q1710 A rules out machine suggestions.
Q1711 A approves building this separate manual route. Merging still
requires a separate decision.

Proposal for Juanjose, 2026-12-30. [Chinese choices and sketches](ui/brightfield/manual.html).
The [original plan](brightfield-plan.md) still covers file types, human research use
and stain separation. [Finder results](brightfield-finder-review.md) explain Q1706 A.

Juanjose said “想做” about a separate manual route. This authorises planning.
Keep automatic finding paused. Leave the original 40 bladder fields, reference
interiors, one-to-one overlap of at least 0.5, F1 of at least 0.80 and median
absolute positive-share error of at most five percentage points unchanged.
No new finder runs, tuning or alignment. A pass here cannot qualify a finder.

## 1. What a person does

Start with single-frame 8-bit RGB TIFF, PNG or JPEG DAB photos on This Mac.
Confirm patient, group, section, field, marker, batch and control. Before showing
group results, define which nuclei count, what to exclude and how to treat
unreadable ones. Keep one scoring method per comparison. Hide group names
and live percentages while marking. Show how many places remain to check.

| Method | Work for 300 nuclei | What it supports |
|---|---|---|
| Click a centre with a grade selected | 300 clicks. At an assumed 2 seconds each, about 10 minutes | Counts and positive share with human positive/negative calls. Human H-score only if every included nucleus has a 0–3 grade. |
| Trace each rim with a closed stroke | 300 strokes. At an assumed 10 seconds each, about 50 minutes | Mean brown stain inside each nucleus, positive share and H-score after confirming the lines. |
| Import existing outlines | One export per photo and an overlay check, then fixes | Same readings as tracing if these really are nuclear boundaries. |

Times illustrate effort, excluding review. They are not measured. Recommend
clicks for new counts and QuPath outlines for existing work. Add tracing for
missing or damaged outlines. A bare point has no grade. Never infer strength
from one pixel or a guessed disc. A blue nucleus next to brown tissue can
otherwise look positive.

Use keys 0–3 or labelled buttons, then click. In binary mode offer negative
and positive only. Keep the selected grade until changed. Draw a small symbol
with the grade, with a hold-to-hide overlay and a magnified view. Pan without
marking. Select a mark to move, change grade, exclude with a reason or remove.
Reject an identical click. Flag close neighbours or intersecting outlines for
zoomed review, never silently combine them. Resolve overlap before measuring.
An added outline replaces its linked point. Never count both. Undo and redo
one change or a whole import. Keep previous versions with source and time.

Walk through numbered tiles in order, show an overview and let the reader
flag uncertain marks. Revisit flagged and unfinished tiles before confirming,
including a second sweep with marks hidden. A program cannot tell whether
every nucleus was clicked. Empty tiles need explicit confirmation. Autosave
each edit in the project with original pixel positions, image fingerprint,
grade rules, zoom, tile, history and progress. Show save failure immediately,
block completion and offer retry. On reopening restore the last saved state,
including undo. Changed image content blocks reuse. Editing marks or rules
makes affected results and comparisons stale until recalculated and checked.

### Many nuclei

Default to the entire eligible area. Move a window over it with overlapping
view margins and non-overlapping counting boxes. Assign by centre, including
top and left edges and excluding bottom and right. For outlines use the
area centroid. Keep the entire outline for stain readings. Flag cut-off
nuclei at the actual photo edge under the same exclusion rule for all groups.

Optional sampling needs a decision. Before marking, draw eligible tissue and
exclusions while blind to groups, freeze the grid size and number of boxes,
then draw uniformly without replacement from all boxes touching eligible
tissue. Include partial boxes and empty selections. Use the same sampling
fraction across fields, or weight counts by the reciprocal of each box's
inclusion probability before pooling. If fewer boxes exist, take all.
Save the candidate list, random seed and selections. No redraw to find
browner areas. Record damaged areas and any fresh sampling as a new version.
Report sampled counts, coverage and estimates separately from full counts.
Sampling within a chosen photo cannot remove bias in choosing the photo.
Start with full counts until sampling has its own check against complete fields.

## 2. Bringing in work from another program

Start with QuPath. Its [export guide](https://qupath.readthedocs.io/en/stable/docs/advanced/exporting_annotations.html)
and [0.7.0 writer](https://github.com/qupath/qupath/blob/v0.7.0/qupath-core/src/main/java/qupath/lib/io/QuPathTypeAdapters.java)
describe full-resolution pixels from the top left. Export objects as GeoJSON
from the same original photo. Read FeatureCollection, Feature or a list.
Check properties.objectType and the feature's id. A cell's geometry is
its outer boundary. Require nucleusGeometry for its nucleus. A detection
or hand-drawn annotation may use geometry only after the user identifies
a nuclear class or a dedicated nuclear export. Otherwise annotations stay
regions. Accept closed Polygon rings, preserving holes and floating point
coordinates. Flag disconnected parts for review. Never treat a tissue
region as one nucleus. Ask whether outlines were drawn or generated
elsewhere. Keep this origin in the report and require review either way.

A matching measurement CSV or tab-separated table is optional. Join by
unique Object ID within the correct image. Report missing, duplicate and
unmatched rows. Keep classes and measurements beside the new readings.
As in Q542–Q543, use the confirmed Sandhill lines, warn if over 5% of
comparable mapped classes disagree, show the denominator and record
undoable changes from QuPath. No standalone totals, unlabelled centroids
or live project files. Table-only grading would need its own mapping and
approval. Keep QuPath separate. No new installation.

Second choice if needed later is Fiji/ImageJ. The official [ROI Manager](https://imagej.net/ij/developer/source/ij/plugin/frame/RoiManager.java.html)
saves a set as a ZIP of individual .roi files. The [decoder](https://imagej.net/ij/developer/source/ij/io/RoiDecoder.java.html)
defines the Iout header, type, bounding box, point count and coordinates.
Start only with single-plane polygon and freehand area selections, one
nucleus per entry. Integer coordinates are offsets from left and top.
Handle absolute subpixel arrays explicitly or reject them. Skip no
unsupported entries silently. Lines, composite shapes and point sets
cannot supply nuclear interiors. Limit expanded archive size and count.
Review a reader's licence before adding it. No copying either program's code.

### Prevent a wrong match

1. Pair one export with one original. Check identity and original dimensions
   where supplied, source crop, orientation, plane, units, pixel scale,
   finite coordinates, closed valid rings, IDs and bounds. Never guess a
   scale from the largest coordinate. Reject known mismatches and unsupported
   transforms. For example, “The outline reaches x = 812 but this photo is
   512 pixels wide. Export again on the full original.”
2. A file may lack an image identifier or still fit the wrong photo. Require
   explicit confirmation of the original and an overlay at the centre and
   distant occupied edges, with a zoomed toggle. Show any missing metadata.
   If identity, crop or alignment is uncertain, block scoring and request a
   fresh export. No automatic scaling, flipping or shifting. Manual confirmation
   cannot guarantee identity. Save the confirmed pair with both file hashes.
3. Preview accepted, rejected and unresolved counts. Commit only after review.
   Reimport by source ID with a difference view. Preserve edits and flag
   conflicts. An unchanged import adds zero marks. Save revisions locally.

## 3. Scoring and comparison

The reader sets a positive boundary using negative and positive controls
before seeing group results. For manual calls save labelled example images
and the same written rule for all readers. For measured outlines display
original, separated brown stain, histogram, draggable lines and examples
on either side. Measure the mean DAB optical density inside each confirmed
outline from original pixels, including pixels whose centres lie inside,
excluding holes. Record units in thousandths of optical density and keep
unrounded means for decisions. Equality takes the stronger grade. One
line gives binary calls. Three increasing lines give 0, 1, 2 and 3.
No preset from the paused finder. If controls or boundaries are missing,
keep draft counts and withhold measured grades.

Lock the grade examples or lines, stain settings and exposure checks across
a marker and batch. A change creates a new version for the whole batch.
Remeasure outlines or require manual regrading as appropriate. Flag mixed
exposures and block pooling incompatible methods, scales or batches until
comparability is documented. Show excluded and uncertain counts separately.
Unresolved marks prevent finalisation. No eligible nuclei means no score.

For N eligible nuclei, positive share is 100 × positive count / N.
H-score is 100 × (weak + 2 × moderate + 3 × strong) / N, from 0 to 300.
For 4 negative, 3 weak, 2 moderate, 1 strong, show 60% and 100.
Binary-only data cannot give H-score. Preserve raw counts in exports.

Sum counts across distinct fields and sections for each patient, marker,
condition and named region before dividing. For 1/2 and 9/98 from one
patient show 10/100, or 10%. Check duplicate and overlapping photos.
Count a nucleus once per region and once in the overall union. Keep
exclusions across regions. Compare groups through the existing statistics
engine with one value per patient per condition. Pair repeated conditions
by patient, show individual values and missing pairs, and suppress group
tests without enough independent patients. Always show patient counts.

## 4. Proposed checks for Juanjose to choose

- **Required arithmetic check.** Import the published red and blue interiors
  from the original 16 human DeepLIIF development fields as supplied labels
  in an evaluation harness. Keep the source IDs and compare against a separate
  tally of the same interiors. Require exact IDs, grades and counts, and
  absolute errors below 0.01 percentage point and 0.01 H-score unit versus
  independent arithmetic before display rounding. Use hand-entered grade
  examples for H-score because binary reference colours cannot validate it.
  Include equality, empty, all strong, overlapping regions and unequal fields.
- **Required handling check.** Verify a real QuPath export from a public human
  photo. Require identical object counts, unchanged source coordinates and
  overlay landmarks within one original pixel. Check wrong size, duplicate,
  mirrored, scaled, cropped, same-size wrong photo and missing identity cases.
  Require every known mismatch to block and every ambiguous case to stop for
  review. Require zero lost or duplicated edits after undo, reopen or reimport.
  Compare patient results against Explore a Table on identical patient rows.
- **Additional gate for measured colour, recommended.** After fixing control
  lines on separate examples, use at least 20 new public human DAB fields
  with verified same-image nuclear outlines and independent positive calls.
  Propose median absolute share error at most 5 percentage points and report
  every field. For measured H-score require independent four-grade readings
  on those fields and propose median absolute error at most 10 H-score units.
  These are proposals. Without suitable licensed labels or a pass for an
  endpoint, keep that measured endpoint off. Manual-grade arithmetic can
  proceed separately. Also have two readers independently grade the same
  practice fields and report disagreements separately from arithmetic.
- For diagnosis of errors only, compare colour readings inside unchanged
  development outlines with their published calls. Prior whole-field shifts
  had a median length of 7.2 pixels. A misplaced outline can sample a neighbour
  or background while imported label arithmetic remains exact. Show overlays
  and the difference with and without the prior development-only alignment
  separately. Never replace official answers. Do not revisit the 40 reserved
  fields. See the [data licences and previous review](brightfield-finder-review.md).

## 5. Delivery after approval

Start a fresh branch from current main (reviewed at `e0669aa43`). Keep
`ghostex/7fe4fadd` intact. Bring across only reviewed pieces of `affea3b2`.
Main has since added QuPath exchange, corrections and hand-count screens.
Keep its current shared viewer and protocol. Do not replace whole files or
merge the paused branch. Carry the dated decisions and checks into the new
plan history. No change to main until Juanjose chooses to merge.

1. **Point counts.** Show a separate DAB entry, photo, eligibility regions,
   grade buttons, saved progress and a count table. Reuse dab_photo in
   brightfield.py, main's app/src/images viewer, regions, zoom and hand
   counting gestures. Add persistent graded points independent of a finder.
   Check reopen, undo and the hand examples with Juanjose.
2. **Outlines.** Show tracing, QuPath preview and the review of mismatches.
   Adapt main's qupath.py, quick/images/qupath.rs and view/qupath.rs.
   Keep a nuclear-only path through corrections. Validate imports before
   enabling colour scores. Keep fluorescence behaviour and tests intact.
3. **Results.** Show the locked rules, patient table, comparisons and report.
   Reuse dab_grade and dab_summary in cells.py and patient pooling through
   cells/statistics.rs. Check each endpoint above and present a test build
   walkthrough in both themes for a separate merge decision.

No dab_diameter, dab_nuclei, Find Again, model download or automatic
proposals by default. A separate future trial could pre-draw outlines for
people to correct. It may save time on clear fields but directs attention
toward detected nuclei and can hide omissions. It conflicts with Q1706 A
unless separately approved. Compare blinded manual and assisted readings,
misses and time on development photos first. It cannot bypass the automatic
targets. No H&E analysis, whole slides, servers, Allred, tumour diagnosis,
clinical cutoffs or treatment decisions. Research use only.

## Implementation record · 2026-12-30

The first local checkpoint covers the manual grade buttons and keys, tile
navigation, separate counts of ungraded nuclei, blocking confirmation,
and pooled results. Colour scoring and automatic finding remain off.

For the software check only, the public human DeepLIIF bladder fields
Bladder_38000_38000_0_3, Bladder_38000_38000_1_0 and
Bladder_38000_38000_1_2 supplied the first colour panels as PNG, JPEG
and TIFF respectively. These are reserved photos. No labels were read
and no settings or thresholds were chosen. The test opened them, drew
an ungraded outline, checked that confirmation failed, undid the outline,
saved ten hand-entered grades per field and read back the pooled report.
The three lists of four negative, three weak, two moderate and one strong
gave 18/30 positive (60%) and H-score 100. A separate arithmetic check
with ten marks, one strong mark and an empty field gave 7/11 positive
and H-score 1300/11. The empty field had no score.

These checks do not establish agreement with a human reader. The full
checks in section 4 and the window walkthrough remain separate steps.

### QuPath import checkpoint

Used QuPath 0.4.3's PathIO exporter on the public human PNG above.
Four hand-entered example ellipses used original pixel centres (34,100),
(225,326), (410,218) and (226,44), with larger outer cell outlines. This
checks file handling only. The original four IDs and coordinates survived
import unchanged. All four raster centres differed by less than 0.001 pixel.
A conflicting point blocked import. With points outside the four ellipses,
import added four ungraded nuclei, repeating the same objects changed
nothing, and one undo restored the ten manual grades in that field.

A duplicate ID was rejected. For negative cases we added explicit source
metadata to copies of that export. Wrong width, mirror, half scale, cropped
bounds and the hash of the other 512 × 512 photo all blocked import. Those
declarations are optional, not standard evidence that QuPath supplies.
Without them even a transformed file can fit. The Guide asks the reader
to confirm one original at a time and review the overlay before scoring.
A changed existing object stops for review instead of overwriting grades.
The current path requires cell objects with a separate nuclear polygon.
Standalone detections without one cannot supply grades.

### Patient scores and reporting checkpoint

Use one marker and one staining batch in each analysis. Before preparing
fields, enter the eligibility rule and identify the controls and grade
examples in writing. Preparing the fields locks these entries. Use a new
analysis if the rule changes. The original photos stay in the analysis.
The current form records the names of control examples in text. It does
not create a separate gallery of labelled example images.

A patient is the comparison unit. Identical photo hashes and declared
mixed batches are rejected. The reader still needs to check for partial
overlaps, different encodings and exposure differences. The field table
passes the counts for positive share and the weighted sum for H-score
to the existing comparison engine. Both use the total eligible count
as denominator. The Guide also writes patients.csv and a report without
requiring comparisons or an invented pixel calibration.

The isolated test read back the patient row with 12 negative, 9 weak,
6 moderate and 3 strong marks. The written report included the batch,
60.00 percent positive and H-score 100.00. This was a one-patient example.
It did not test a group difference.

### Walkthrough and independent arithmetic check · 2026-12-30

In a test window on the PNG, changing weak to strong left one point.
Undo restored weak. After closing and reopening the photo the count was
two marks, one ungraded. Giving the outline grade 3 and adding a grade 0
point gave 2 of 3 positive (66.7%) and an H-score of 133.3. The other two
fields were empty and showed no score. One click during a busy period
failed to save and needed a retry. Grade saves now wait up to two seconds
for the image worker and still check the revision. A regression check
holds that lock for 400 ms during grading.

The arithmetic check used the final panels of the original 16 development
photos only (every fifth bladder filename starting at the first, through
the 76th). SciPy and scikit-image independently labelled red and blue
interiors sharing a side. Counting diagonal contact too would join 11
objects. With side contact the two label maps agreed pixel for pixel
and reproduced the earlier total of 1,768 (1,493 blue and 275 red).
The test assigned an ID to each interior and passed the IDs and binary
grades to the Guide's table writer. All IDs, grades and counts survived.
Every field's positive share agreed to within 0.01 percentage point.
The reference has no four-level grades. Its alignment with the original
photo cannot affect this calculation on supplied grades.

Separate hand entries checked equal counts, no nuclei, all strong,
overlapping regions and unequal fields. Four grades (0, 1, 2, 3) and
one further strong nucleus pooled to 80% and 180. The two overlapping
regions scored 133⅓ and 200. All unrounded results agreed within 0.01
of hand calculation. A comparison against Explore a Table still needs
an isolated R test environment. Automatic proposals and measured colour
scores remain off.

The test window reopened the saved project. The QuPath preview showed
four objects and kept import disabled pending a source check. The patient
table and its CSV agreed on the three marks. Opening the written report
revealed unrelated gene and fluorescence text. The report now describes
the patient as the unit and manual grading as the method. The regression
test rejects the old gene, automatic cell count and patch review claims.

### Follow-up after Q1715 A and Q1716 B · Juanjose, 2026-12-30

Keep the marking controls. Hold the merge for checks. The branch already
included main at 6b11ef3b3. No change to fluorescence or grading was
needed for the following checks.

#### Patient rows against Explore a Table

Eight hand-entered patients had two fields each. The first field had one
negative nucleus. The second had nine nuclei. The positive counts out of
ten were 2, 3, 4, 5 in A and 5, 7, 8, 9 in B. Weighted sums were 4, 7,
8, 9 and 10, 13, 17, 18. The image comparison read the field rows.
Explore read one value per patient. Both ran through the R dispatcher.
Patient IDs, groups and values matched for both outcomes. Welch's tests
agreed on differences, intervals and raw p values within 1e-10.

| Outcome | A mean | B mean | B minus A | 95% interval | Raw p |
| --- | ---: | ---: | ---: | ---: | ---: |
| Positive share | 35% | 72.5% | 37.5 points | 10.8278 to 64.1722 points | 0.01436652 |
| H-score | 70 | 145 | 75 | 19.3969 to 130.6031 | 0.01820121 |

Explore ran one outcome at a time. Applying Holm's correction together
to the two raw p values gave 0.02873305 for both, matching the Guide.
The check used the two calculation paths directly, without clicking
through the Explore window.

#### QuPath source and safeguards

QuPath 0.4.3 PathIO wrote GeoJSON via its Java API. The test supplied
four example ellipses over the original public DeepLIIF human bladder
photo Bladder_38000_38000_0_3.png. It did not run QuPath detection or
use the desktop export menu. The objects carried source width and height.
IDs and coordinates matched and rasterised centres were within one pixel.

| Case | Outcome |
| --- | --- |
| Width declared as 1,024 instead of 512 | Blocked |
| Repeated object ID in one file | Blocked |
| Same unchanged import again | No new nuclei |
| Mirror declared | Blocked |
| Half scale declared | Blocked |
| Crop declared | Blocked |
| Same size, hash of the other TIFF | Blocked |
| No proof of original photo | Preview paused for human confirmation |

The incompatible declarations were deliberately added to copies of the
export. A file without those details can hide a mirror, scale change,
crop or substitution. Check landmarks on the original and the overlay.

#### Previously failing image tests

All seven failed on the main snapshot and the manual branch with the
same messages below. The temporary Python used tifffile 2026.12.12 and
Zarr 3.5.0. Six traces show byte-range requests that the TIFF store
rejects. The pyramid test reported only a missing value. Switching only
Zarr to 3.4.2 in a separate temporary environment made all seven pass on
the manual branch, along with the human DAB and QuPath test. Optional
Cellpose and InstanSeg trials had no weights. The regular test Python
lacks NumPy, so the ordinary suite alone cannot confirm these results.

**the_tissue_holds_what_lies_between_nuclei_and_ends_where_the_picture_does**

```text
NotImplementedError: byte_range=RangeByteRequest(start=0, end=22528) not supported
```

**vessel_hand_count_uses_five_calibrated_blind_squares_and_reports_differences**

```text
Error: No image fields could be read. data/Synthetic field.ome.tif: byte_range=RangeByteRequest(start=0, end=512) not supported. See Your images for every file's reason and export instructions.
```

**untiled_display_pyramid_and_native_tiff_subifd**

```text
called `Option::unwrap()` on a `None` value
```

**automatic_tissue_keeps_the_clear_surround_out_of_preview_and_areas**

```text
Error: No image fields could be read. data/Single CD31.ome.tif: byte_range=RangeByteRequest(start=0, end=2) not supported. See Your images for every file's reason and export instructions.
```

**areas_and_vessels_across_tiles_with_regions_controls_and_report**

```text
Error: No image fields could be read. data/A_field01.ome.tif: byte_range=RangeByteRequest(start=0, end=2) not supported. See Your images for every file's reason and export instructions.
```

**qupath_regions_and_cells_keep_full_resolution_coordinates_and_table_ids**

```text
called `Result::unwrap()` on an `Err` value: Remote("byte_range=RangeByteRequest(start=0, end=40960) not supported")
```

**cells_and_markers_from_synthetic_images_to_the_report**

```text
called `Result::unwrap()` on an `Err` value: Remote("byte_range=RangeByteRequest(start=0, end=114688) not supported")
```

#### Final checks on 0b31be659

Formatting and Clippy passed for the workspace and app. Linux Clippy
also passed. The full run used the main checkout's test Python and the
installed R. It listed 4,182 tests, including 173 skipped and 29 partly
skipped, with 19 more manual-only tests. Two failed:

- `guided::pubomixr_styles_a_grouped_plot_in_a_real_r_session` failed
  its check for PubOmixR 0.3.9 in the R session.
- `figure_options::no_figure_has_bold_text` stopped because thisplot
  did not export DimDataPlot.

The R number-format and kernel-record tests ran successfully. The
own_environment and own_lock tests passed too. The R library inventory
matched before and after (885 DESCRIPTION file entries compared by
path, modification time and size, including overlapping library paths).

The temporary home first lacked the short ir kernel name, Ark on the
test path and local copies of the public PBMC3k and Kang samples. The
follow-up runs used copies of the existing kernel descriptions and
public samples. The PBMC3k copy had to keep its original directory
layout for the sample name check. These were targeted reruns.

Matching names across the full run and reruns leaves 111 skipped and 11
partial workspace tests, plus 4 skipped and 4 partial app tests. The
earlier workspace-only run had 117 skipped and 10 partial. Of its 127
names, 121 still appear. Six image tests listed above now ran fully.
The seventh, cells_and_markers, ran except for its model trials. The
only additional workspace name was
`lsp::python_language_relay_shares_servers_and_routes_replies_and_diagnostics`
because ty was unavailable on the isolated path. The eight app names
are outside that comparison. Three required the OmicVerse test
environment, four needed pandas and one lacked a Python completion
reply. No real agent was used.
