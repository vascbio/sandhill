# The Brightfield Guide for DAB and H&E tissue sections

The pause applies to automatic finding. Juanjose approved a [separate manual route](brightfield-manual-plan.md) on 2026-12-30 (Q1707–Q1711).


**Paused at phase 1 (Q1741, 2026-12-22)**

Juanjose paused automatic nucleus finding until a better method is
available. The improved InstanSeg colour finder missed too many nuclei
and often overestimated the share that stained brown. We wanted an F1
score of at least 0.80 for finding nuclei and a median absolute error
of at most 5 percentage points for the positive share.

| Photos set aside for checking | F1 | Median error in positive share |
|---|---:|---:|
| DeepLIIF bladder (40) | 0.553 | 6.63 percentage points |
| BC-DeepLIIF breast (40) | 0.284 | 10.03 percentage points |
| CryoNuSeg H&E (20) | 0.548 | No positive labels |

On 16 separate bladder photos, the reference outlines lined up with
the blue stain but were shifted from the colour photo by a median of
7.2 pixels. Aligning small regions raised F1 from 0.457 to 0.725 on
those photos alone. The original check and its targets still stand.
See the [finder review](brightfield-finder-review.md) for details.

The phase 1 code stays on `ghostex/7fe4fadd` at `affea3b2`. The branch
also keeps the review, questions and pictures at
`a82ece1969fb5fcef4e6d5e56475731aae09757c`. Nothing from that branch
has been merged into main.

The [questions and pictures](ui/brightfield/questions.html) are in Chinese.
The pictures show three ways to start in a test copy of Sandhill, in light
and dark. They show the choices before any image is measured.

This takes up the work left for later in the
[immunofluorescence plan](immunostaining-plan.md), sections 8 and 10 to 13.

## 1. Juanjose's answers and the pictures he brings

| Answer on 2026-12-22 | What it means for phase 1 |
|---|---|
| Q1621 B | Give brightfield its own Guide beside Immunofluorescence. |
| Q1622 A | Start with microscope photos in TIFF, PNG and JPEG. |
| Q1623 A | The photos are mainly on the Mac. Start on This Mac. |
| Q1624 A | Measure the share of nuclei positive for DAB and the H-score first. |

| Answer on 2026-12-22 | What Juanjose decided |
|---|---|
| Q1625 | Start building phase 1. |
| Q1661 A | Show DAB alone until H&E and QuPath are ready. |
| Q1662 A | Meet both accuracy targets before merging the Guide. |
| Q1663 A | Study errors on development photos and improve the InstanSeg colour finder. |
| Q1664 A | Compare reference outlines with the matching stains by eye before further tuning. |
| Q1665 A | Align small regions on development photos and report that score separately. |
| Q1666 A | Stop tuning and check independent human photos with outlines drawn by hand on the colour image. |
| Q1741 A | Pause automatic nucleus finding, keep the work and wait for a better method. |

A field is the part of the tissue in one microscope photo. A donor may have
several sections, each with several fields. The first result should tell
Juanjose how many nuclei were counted for each donor, how many stained
brown and how strong the staining was. He can go back to the fields to
see which nuclei went into the answer.

A folder might hold a few photos or hundreds. A colour photo takes about
9 MB at 2048 × 1536 pixels or 72 MB at 6000 × 4000 when opened at one byte
per colour. Compressed files can take much less space on disk.

Later, the Guide can also take two other kinds of input.

- A scanner's whole slide can take hundreds of MB to several GB on disk.
  At 0.25 micrometres per pixel, a 20 mm square gives 80,000 × 80,000
  pixels, about 19.2 GB opened at once. Many labs keep these on a server.
- A QuPath table can have one row per nucleus, region or sample, sometimes
  millions of rows. A lab can bring the table without bringing the slide.

## 2. Where the Guide goes

**B, the separate Guide, was Juanjose's choice.** In Start an Analysis,
under Images, blots and qPCR, Brightfield tissue sits beside
Immunofluorescence images. Start with DAB photos. Add H&E and QuPath
results as those steps become available. This keeps the familiar
fluorescence steps and gives each stain its own checks. It adds a Guide
to maintain. Both Guides can use the same picture viewer, drawing tools,
samples, group comparisons and reports.

The other two choices on the page were these.

- **A. One Guide for stained images.** Rename the fluorescence entry and
  ask for the stain each time. This saves an entry but adds a choice for
  everyone doing fluorescence. Old analyses would have to open on the
  fluorescence branch. It would change the entry settled in Q476 and
  Q480–494. Brightfield would still need its own reading and scoring steps.
- **C. Tables alone.** Add a QuPath import to Explore a Table. This is
  the shortest way to compare groups for labs that have already counted
  everything. They would still need QuPath to see the tissue, change a
  boundary or count again.

### Decisions that carry over

The chosen route leaves the [window decisions](../decisions/window.md)
on fluorescence in place. Keep the Guide in the middle column with
[30% for notes](done/guide-side-columns-plan.md) and use the
[usual controls](../decisions/look.md). Follow the [file rules](../decisions/files.md)
in Q481–482 and Q544–547. An ordinary colour picture still opens in
Preview when double-clicked. Start a brightfield analysis from the Guide.

Under the [device rules](../decisions/devices.md) in Q464, Q471,
Q485–486, Q491 and Q530, link to the originals where they are. Review any
tools needed there before making the separate sandhill-imaging environment.
Follow the [app design](../design.md). The background program does the
work on that device. The Mac shows the pictures and results. Work on a
server can continue after the Mac disconnects.

## 3. From a folder to the tissue to measure

1. Choose the folder. Confirm the stain, colour image, orientation and
   scale. File names can suggest a sample. The person confirms each
   field, section, donor, group, marker, staining batch and control.
   Record whether fields were random, regularly spaced or picked for
   strong staining. Report those last fields separately. They cannot
   stand for the whole section.
2. Prefer the original colour files. Flag JPEG compression. Set aside
   display copies when the originals exist. A screenshot alone can help
   explore counts and areas after excluding lettering and scale bars.
   Leave strength scores blank for such copies. Without a scale, keep
   counts, percentages and pixel measurements. Leave out measurements
   in micrometres and densities per square millimetre.
3. Look for poor focus, uneven light, colour casts, folds, pen marks and
   areas too bright or dark to measure. Mark what to leave out and why.
   Draw regions to include or exclude. An exclusion wins wherever they
   overlap. Later, a rough outline can suggest tissue by looking for
   connected patches that differ from the glass. Check pale tissue and
   holes by eye. This outline says nothing about which tissue is tumour.
4. Review the original beside the stain views and outlines. Zoom, pan
   and draw as in Immunofluorescence. Changing the brightness on screen
   leaves the measurements alone.

### Whole slides later

A scanner usually saves a pyramid, several copies of the tissue at
different levels of detail. Start with a small view of the tissue. When
Juanjose zooms in, read only the squares in view at the closest level
with enough detail. Reuse the overview map and stop asking for squares
that have moved off screen.

- Check the [OpenSlide format list](https://openslide.org/formats/) for
  Aperio SVS, Hamamatsu NDPI and MIRAX MRXS. Keep the MRXS folder with
  its file. For Olympus VSI and its companion folder, check that
  [Bio-Formats](https://bio-formats.readthedocs.io/en/stable/formats/cellsens-vsi.html)
  can read a small area of the selected image. Ask which tissue image
  to use if there are several. Explain missing files or unsupported
  compression and how to export a tiled OME-TIFF with its scale.
- Show the estimated time and space before making a display copy of a
  large file that cannot be read in squares. Keep it in the analysis,
  show its actual cost and ask before deleting it.
- Keep every outline in pixels from the top left of the full image.
  Use each level's actual scale and both pixel dimensions. Record colour
  settings, orientation, white reference and the resolution used to count.
- Read beyond each square far enough to see a whole nucleus and its
  surroundings. Join outlines across edges. Count a nucleus in the one
  square containing its centre. Read a wider patch for unusually large
  objects. Count area only inside each square. Save completed squares
  so a stopped run can resume with the same image, regions and settings.
  Unfinished areas stay blank.
- On a tissue array, assign each tissue spot to its donor before combining
  spots. A single slide may contain samples from many people.
- Make the overview from the tissue itself. Leave label photos, barcodes,
  patient notes and scanner thumbnails out of the viewer and report.
  Use project IDs in reports and preview any crop before export. Send
  only the requested picture squares and results over Sandhill's existing
  connection. Nothing goes to an outside image service.

### Where the work fits

Use the existing drawing and zoom tools in `app/src/images/` and the
Guide steps in `app/src/quick/guided/images/`. Add the entry in
`app/src/welcome/start_analysis/`. Reading, checking, counting and
QuPath exchange belong beside their counterparts in
`crates/daemon/src/quick/images/`.

Today each square starts a Python reader for one colour channel. For
slides, keep a small number of readers open while in use and send the
three colours together. Limit the space used for recent squares. Match
them by file version, image, level, position and display settings. If an
older app cannot read them, explain which part needs updating.

## 4. How DAB gives two answers

Haematoxylin stains nuclei blue. DAB leaves a brown stain. A strongly
positive nucleus may look almost entirely brown. Counting only blue
nuclei would miss some of the very nuclei Juanjose wants to count.

1. Pick clear glass as the white reference. Check the negative and
   positive controls. For each colour, measure how much light the tissue
   blocks relative to white. This is optical density, the negative log
   of the pixel value divided by the white value, with a small amount
   added to both to handle zero.
2. [Separate the stains](https://scikit-image.org/docs/stable/api/skimage.color.html#skimage.color.separate_stains)
   using standard colours or patches of blue alone and brown alone.
   Show the original, blue, brown and any colour left over. Pause scoring
   if the controls fail, the colours mix badly or dark areas have lost
   detail. Allow another choice of patches or drawing regions alone.
   Brown can saturate, so strength cannot tell us the amount of protein.
3. Find nuclei in the blue view and look for missed dark brown nuclei.
   Smooth small specks, separate the background locally and use the peaks
   inside touching nuclei to split them. Flag unusual sizes and shapes.
   Try pale, dark and crowded fields first. Let the person split, join,
   remove or draw nuclei and undo each correction. Keep the changes.
4. Start with mean brown optical density inside each nucleus. Hide group
   names while choosing the three dividing lines. Use the negative
   control for the first and reference areas for moderate and strong.
   Show examples from each band. Without a control, record the manual
   choice and reason. A value on a line enters the higher band.
5. Keep one set of lines per marker and part of the cell across groups.
   Save the old settings when a line changes and score all affected
   samples again from their readings. Separating the stains again also
   means measuring again. If each group was stained in a different
   batch, show the results by batch and explain why the group effect
   cannot be separated from staining.

Give the four counts for each region, field and sample. Count all
eligible nuclei unless someone has identified a particular population.
A nucleus belongs to a region by its centre. Overlapping regions can
each have results. Count their shared nuclei only once in the total.
Check for duplicate fields. Show exclusions and doubtful objects. If
there are no eligible nuclei, leave both answers blank and say why.

| Strength | Example count | Points per nucleus |
|---|---:|---:|
| Negative | 40 | 0 |
| Weak | 20 | 1 |
| Moderate | 30 | 2 |
| Strong | 10 | 3 |

- **Share positive** = 100 × (weak + moderate + strong) / all eligible
  nuclei. Here 60 of 100 are positive, or 60%.
- **H-score** = 100 × (weak + 2 × moderate + 3 × strong) / all eligible
  nuclei. Here the score is 110. The range is 0 to 300.

### Other measurements later

For diffuse brown staining, measure the share of usable tissue area
above a separate brown line, including pixels on the line. Give the
area too. Area alone cannot tell how many cells are positive. For a
rough estimate of staining around a nucleus, extend its outline a set
distance in micrometres and stop halfway to its neighbour. Label this
as an estimate of the cytoplasm. It cannot trace a true cell membrane.

For ER or PR research, offer an Allred record only after the reviewer
confirms the target tumour nuclei. Keep the
[proportion and average strength](https://pmc.ncbi.nlm.nih.gov/articles/PMC7920867/)
separate. Give 0 points for none, 1 for above zero but below 1%, 2 for
1% through 10%, 3 for above 10% through 33%, 4 for above 33% through
66%, and 5 for above 66%. With no positives the strength is 0. Otherwise
the reviewer confirms weak, moderate or strong for 1, 2 or 3 points.
The total is 0 or 2 to 8. The example gives 4 + 2 = 6 if moderate is
confirmed. Leave the total blank until confirmed. Give no treatment advice.

[QuPath 0.7.0](https://github.com/qupath/qupath/blob/v0.7.0/qupath-core-processing/src/main/java/qupath/lib/lazy/objects/DetectionPathClassCounts.java)
uses the same H-score. Its Allred proportion gives 3 at exactly 10%
where the rule above gives 2. It also uses exact thirds and can set a
minimum positive share. It grades average positive strength automatically
at values above 5/3 and 7/3. Save the rule, minimum, original percentage
and both parts with the total. Keep scores from different or unknown
rules in separate columns and comparisons.

## 5. What H&E can tell us

In a section stained with haematoxylin and eosin, use haematoxylin to
find nuclei and eosin to help see the surrounding tissue. Start with
regions a person draws or brings from QuPath. Give each region's area,
nucleus count and nuclei per square millimetre. Show the spread of
nuclear sizes, the median area, the ratio of long to short axis and
roundness (4π × area / perimeter squared). Use both pixel dimensions.
Keep a count of nuclei cut by the picture edge and leave incomplete
shapes out of the shape measurements.

Thickness, the angle of the cut, tissue preparation and crowded nuclei
all affect these readings. A nucleus count alone cannot give a cell
count. Compare DAB and H&E by donor and named region. Adjacent sections
need not contain the same cells.

Leave tumour, stroma, normal tissue and dead tissue labels to the person
reviewing the section. Automatic tissue typing, tumour grading, finding
metastases, identifying immune cells, lining up serial sections and
predicting another stain are outside this plan. The Guide gives research
measurements and makes no diagnosis.

## 6. Working with QuPath and comparing groups

**Compare donors.** Pool counts within each donor, condition and region
before calculating percentages and H-scores. Two fields with 1 of 2 and
9 of 98 positive give 10 of 100 together. Averaging the two percentages
would give the tiny field as much weight as the large one. Pool usable
areas the same way. For shape, go back to the individual nuclei before
taking the median.

Use the [shared statistics](stats-graphs-plan.md) in Compare groups and
Explore a Table. Give both the same sample rows, pairs and choices of
comparisons. Show each donor's point, group sizes, differences, uncertainty
intervals and adjusted p-values. For two independent groups with continuous
measurements, offer Welch's test. Pair regions from the same donor. Under
Q541, compare groups within a region only when every group has it.
Leave missing regions blank and show whole tissue separately.

For several groups distinguish the overall test from the pairs chosen.
Start with Holm's correction when testing several measures together.
Show the distribution of grades and offer a rank test only for designs
the shared tools support. With too few donors, show the values alone.
Keep outlines, dividing lines, exclusions, batches, formulas and counts
in the report so a reader can trace a group result back to a nucleus.

**Bring work across later.** Labs can keep drawing and counting in QuPath.
Use its [exported outlines](https://qupath.readthedocs.io/en/stable/docs/advanced/exporting_annotations.html)
in GeoJSON and its CSV or tab-separated tables. Leave QuPath projects,
.qpdata files and scripts to QuPath. Sandhill need not start it.

- With the image, match the image, the particular view in that file and
  QuPath's Object ID. Check the scale, direction, holes in regions and
  landmarks on the original. Stop on missing or repeated IDs, ambiguous
  names or points outside the picture. Keep the original classes, units
  and readings beside Sandhill's fresh measurements. Warn above 5%
  difference and allow imported corrections to be undone (Q542–543).
  Send back full-size outlines and a table with the same IDs.
- With a table alone, say “From QuPath, not measured again”. Keep the
  method, version and dividing lines where known. Without the underlying
  counts, leave regional percentages separate. A finished score per donor
  can go into Explore a Table. Never average several Allred grades.
- For files over the current 256 MiB limit, start with one export per
  slide. Later, read large files a piece at a time and look up just the
  objects in view.

## 7. Tools and permission to use them

Follow the [licence decisions](../decisions/licences.md), including Q472,
Q473, Q486, Q503, Q505, Q530 and Q546–547. Code included in Sandhill must
fit GPL-3.0-or-later. Review the code, other packages it needs, trained
model files and training pictures separately. A free download alone
does not give permission to pass something on.

Keep the exact versions, sources, sizes, licences and file checks in
the existing imaging lists and notices. Show them before an optional
download from the author to the device holding the images. Keep the
credits. Check the chosen versions again before offering them.

- [scikit-image](https://scikit-image.org/docs/stable/license.html)
  (BSD-3-Clause) is the first choice with the existing NumPy, SciPy and
  tifffile tools. Check any exceptions for the parts used. Separating
  colours, splitting touching nuclei and measuring shapes need no trained
  model.
- [OpenSlide and its Python reader](https://openslide.org/license/)
  (LGPL-2.1) can read slides. Review the separately replaceable library
  from conda-forge, its dependencies, notices and source access. Keep
  the earlier plan's exclusion of the openslide-bin bundle with an
  advertising clause incompatible with Sandhill's licence.
- [Bio-Formats](https://www.openmicroscopy.org/bio-formats/) 8.5.0
  (GPL-2.0-or-later) and OpenJDK 21 with the Classpath exception already
  have a separate review. Check brightfield VSI files in their own right.
- [QuPath](https://github.com/qupath/qupath) (GPL v3) stays separate.
  Exchange files using the formats checked for 0.7.0. Leave the program,
  extensions and models out of Sandhill.
- [InstanSeg](https://github.com/instanseg/instanseg) (Apache-2.0) could
  help find nuclei later. The [model list](https://github.com/instanseg/instanseg/blob/main/instanseg/bioimageio_models/model-index.json)
  and [brightfield_nuclei 0.1.1](https://github.com/instanseg/instanseg/releases/tag/instanseg_models_v0.1.1)
  both say Apache-2.0. Its notes list TNBC, LynSec, NuInsSeg and IHC TMA
  under CC BY 4.0 and CoNSeP under Apache-2.0. Check each source and
  credit before a separate review. Use independent human images to judge
  it. Keep the fluorescence model for fluorescence.
- [StarDist](https://github.com/stardist/stardist) code is BSD-3-Clause.
  Its [2D_versatile_he model](https://github.com/stardist/stardist-models/releases/tag/v0.1)
  learned from TNBC and [MoNuSeg](https://monuseg.grand-challenge.org/Data/).
  MoNuSeg has a non-commercial, share-alike licence, CC BY-NC-SA 4.0.
  The model archive gave no clear separate permission for wider use.
  Leave this model out.
- [Cellpose 4.2.1.1](https://pypi.org/project/cellpose/4.2.1.1/) carries
  the BSD-3-Clause notice recorded by Sandhill. The [cpsam_v2 model
  page](https://huggingface.co/mouseland/cellpose-sam) says BSD-3-Clause.
  The [authors](https://github.com/MouseLand/cellpose) report CC BY-NC
  training data. Keep the separate non-commercial review. An existing
  fluorescence installation does not turn it on for brightfield.

## 8. Human pictures with answers to check against

Use only files confirmed to be human, with the stain and reference
measurements identified. After approval, take only the files needed into
a temporary folder. Record the authors, licence, version, file IDs and
checksums. Keep patients used to choose settings separate from patients
used to judge the results. Leave the images out of Sandhill, reports
and the repository. Skip uncertain sources and record the gap.

| Source and licence | How to get the files | What they can check |
|---|---|---|
| [Human Protein Atlas](https://www.proteinatlas.org/), its own images under [CC BY 4.0](https://www.proteinatlas.org/about/licence) | From a protein's Tissue page choose a human organ, antibody, picture and matching notes. Record the direct link and credit. Check the [tissue data](https://www.proteinatlas.org/about/download) and exclude restricted third-party material. | Location, strength and broad staining levels help check colour separation. A tissue summary cannot identify every positive nucleus. |
| [DeepLIIF, Ghahremani and colleagues](https://zenodo.org/records/4751737), [CC BY 4.0](https://zenodo.org/api/records/4751737) | Under Files choose DeepLIIF_Testing_Set.zip and Evaluation_Excel_Files.zip. Match human Ki-67 fields to reference outlines and counts by case. Leave out models and training files. | Positive and negative counts, outlines and positive share. Distinguish references made by aligning stains from those checked by hand. These do not settle all four grades or Allred. |
| [MoNuSeg 2018](https://monuseg.grand-challenge.org/Data/), CC BY-NC-SA 4.0 | Download Training data and pair the human H&E TIFFs with the matching XML outlines. Use only for permitted non-commercial checks with credit and share-alike terms. | Hand-drawn nuclear boundaries check counts, sizes and separation of touching nuclei. A model trained on these cases needs other cases for an independent check. |
| [S-BIAD1031](https://www.ebi.ac.uk/biostudies/BioImages/studies/S-BIAD1031), [CC BY 4.0](https://www.ebi.ac.uk/biostudies/api/v1/studies/S-BIAD1031) | In Files use FT_svs_files.json to choose one human tissue array in Aperio SVS. Confirm the stain and use one connection. | Check scanner details, spot positions and landmarks at different zoom levels against QuPath. There is no reference count of positive nuclei here. |
| [CAMELYON16](https://registry.opendata.aws/camelyon/), CC0 | Browse the public s3://camelyon-dataset/ collection without signing in. Choose a training slide of a human lymph node with a matching H&E TIFF and XML lesion outline. Record both paths. | Check coordinates, enclosed area and joins between squares. A lesion outline cannot stand for all tissue or individual nuclei. |

We still need expert agreement on individual strength grades and Allred,
precise whole-tissue outlines and suitable human NDPI, MRXS and VSI files.
Until then, report which parts have only arithmetic or visual checks.
Verify each scanner format separately before offering it.

## 9. Phases and how to check each one

Phase 1 follows Juanjose's four answers of 2026-12-22. The order after
that is proposed. The numbers below are targets for development. No
accuracy results have been measured. Keep a record of errors and the
worst cases by organ, stain and batch. If the evidence falls short, keep
the affected measurement under manual review.

### Phase 1. DAB-positive nuclei and H-score from microscope photos on This Mac

Open the separate Brightfield Guide (Q1621 B). Choose a local folder
of TIFF, PNG or JPEG photos (Q1622 A, Q1623 A). Confirm donors and
fields, check the pictures and draw the tissue to include or leave out.
Separate brown from blue, find nuclei without a trained model and let
Juanjose correct the outlines and check the four strength bands.

Show the positive share and H-score together with the counts behind
them (Q1624 A). Give results by region, field and donor. Compare groups
by donor and save the report. This first path can run from the original
photos without QuPath, a server or a whole-slide reader.

**Checks before moving on**

- Open each photo format on the Mac. Check scale, orientation, pale
  staining, folds and dark brown nuclei against the original. Use the
  Atlas and DeepLIIF to check the stain views. Changing display
  brightness must leave the counts and scores unchanged.
- On held-back DeepLIIF cases, match each nucleus at most once. Require
  the overlap to cover at least half the combined outline area. Record
  misses, extra nuclei, splits and joins. Aim for an F1 score of at
  least 0.80, a measure that balances missed and extra detections.
  Aim for a median absolute error of at most 5 percentage points in
  the positive share per photo.
- From identical agreed grades, check all four counts and the H-score
  against a separate calculation from a QuPath table. Check the example
  in section 4, values exactly on a line, all negative, all strong and
  no eligible nuclei. Agreement on arithmetic cannot validate the grades.
- Check overlapping regions, corrected outlines and unequal field sizes.
  Follow a donor's result back to the counted nuclei. Compare groups and
  Explore a Table must agree on donor numbers, estimates, intervals and
  corrections when given the same rows and choices.

### Phase 2. Positive area, other DAB readings and QuPath exchange

Suggest a tissue outline for review. Add positive area, estimates around
nuclei and the reviewed Allred record. Bring in QuPath tables and
outlines and send corrections back.

**Check** the tissue outline by eye. With the same region and dividing
line, an independent pixel count must give the same usable and positive
areas. Check Allred at 0, 1, 10, 33, 66 and 100%, at exact thirds and
without reviewer confirmation. Use real exports from public human images
to check missing counts, duplicate IDs, units, pairing and the return of
outlines to their original positions.

### Phase 3. Whole slides on the Mac and server

Browse at several levels, draw regions, run DAB by region and resume
interrupted work. Use S-BIAD1031 and CAMELYON16 for the viewing checks.

**Check** landmarks against QuPath to within one full-size pixel. Move
the joins between squares and check that counts and areas stay the same.
Check stopping, disconnection, low disk space, missing companion folders,
changed originals and the absence of slide labels in reports.

### Phase 4. H&E regions and nuclear shape

Give tissue areas, nuclear density and shape by region and donor.

**Check** unseen MoNuSeg cases against hand-drawn outlines. Use the
phase 1 F1 target, report overlap and aim for a median relative count
error of at most 10% per picture with a nonzero reference count.
Check areas against the drawn shapes, omit physical units when the scale
is missing and check paired regions from the same donor under Q541.
Review any proposed trained model separately.
