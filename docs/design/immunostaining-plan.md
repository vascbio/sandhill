# Immunostaining images: immunofluorescence first

Juanjose asked on 2026-12-01 whether immunostaining or H&E analysis could
come into Sandhill. The answer was yes, as a guided analysis like the
sequencing ones (Start an Analysis…, the Guide's steps, a report), with the
tools installed into their own environment after Sandhill's review. His
answers the same day: immunofluorescence comes first, multi-channel images
from a confocal or widefield microscope (question 456); brightfield DAB and
H&E whole slides are later stages, which this plan sketches without
designing them in full; and the plan comes first (question 457).

**Status: approved for building (Juanjose, 2026-12-01, question 479:
"approve, draw first"); phase 1's screens drawn and approved (Juanjose,
2026-12-01, questions 480 to 494); phase 2's screens drawn and approved
(Juanjose, 2026-12-01, questions 501 to 517); phase 3's screens drawn and
approved (Juanjose, 2026-12-02, questions 532 to 548).** Phase 1 is built
from its drawings (`docs/design/ui/immunofluorescence/screens-page.html`),
phase 2 from its own (`docs/design/ui/immunofluorescence/phase2-screens-page.html`)
and phase 3 from
`docs/design/ui/immunofluorescence/phase3-screens-page.html`, and he may
still change any part of the plan.

Juanjose answered all 15 questions on 2026-12-01 (questions 464 to 478 on
his page), each with the recommended choice. So every recommendation in
this plan is now its choice; his answers are recorded under each question
at the end. He then answered the drawings' 15 questions the same day
(questions 480 to 494), each with the recommended choice; the text below
says where they change or settle the plan, and they are listed at the end.
Phase 2's drawings followed, and he answered their 17 questions the same
day (questions 501 to 517), again each with the recommended choice; they
are listed at the end too. One of them changes earlier answers: question
507 brings Merge, Split and Draw into Sandhill, where questions 470 and
474 had sent drawing a missed cell to QuPath. Phase 3's drawings came
next, and he answered their 17 questions on 2026-12-02 (questions 532 to
548), each with the recommended choice; they are listed at the end. One
changes a settled line: question 548 has a gain that follows the groups
mark positive cells, areas and vessels too, where phases 1 and 2 said
counts and areas "are still fair".

**Read** marks what was read in Sandhill's code or on the web on 2026-12-01
(section 16). Sizes and times not marked read are **estimates** until
phase 1 measures them, as in the other plans. Numbers called **proposals**
(cut-offs, defaults) are for Juanjose to approve before the phase that uses
them ships.

## Why

A person has a folder of immunofluorescence images: tissue sections or
cultured cells stained with antibodies, each antibody carrying a dye of its
own colour, photographed on a confocal or widefield microscope. Typically
3 to 6 animals or people per group, two to four groups, 3 to 10 pictures per
sample and 2 to 5 colours: DAPI for the nuclei and one to three markers.
They want numbers and plots they can trust and put in a paper: how many
cells carry a marker, how many carry two, how much of the tissue is
positive, how dense the vessels are and how well covered, with the
statistics done the way reviewers expect, a methods paragraph, and pictures
with scale bars.

Today such a person opens the pictures in Fiji or the microscope's own
software, sets a threshold by eye on each picture, copies numbers into Excel
and tests them in Prism. The usual ways this goes wrong are the ones this
plan is built against:
- measuring pictures saved for display (8-bit colour "merged" exports,
  JPEGs, contrast already stretched) instead of the microscope's own files;
- a threshold set again on each picture, so the line moves with the
  picture's brightness;
- every cell or every picture counted as a replicate, when the experiment
  has only as many replicates as animals, people or independent cultures;
- saturated pixels, blurred fields and uneven lighting measured as if they
  were signal;
- control and treated pictures taken with different exposure, laser power
  or gain;
- red blood cells and lipofuscin, which shine in every colour in human
  tissue, counted as positive;
- maximum projections of thick stacks, which merge cells lying at different
  depths and make areas look bigger;
- figure panels in which each picture was given its own brightness.

Sandhill's manners stay: every step shown before it runs and explained on
the person's own images, asked before anything installs or downloads,
working without an AI account, and leaving a report the person owns.

## A few words used below

- A **channel** is one colour of a picture, made by one dye: DAPI (blue)
  for nuclei, a green dye on one antibody, a red one on another. A
  **marker** is what an antibody shows: CD31 on blood-vessel cells, αSMA
  (alpha smooth muscle actin) on the muscle cells around larger vessels,
  Ki67 in dividing cells.
- A **field** is one picture of one place. A **sample** is one animal, one
  person, or one independent experiment (cells grown and stained on another
  day); it usually has several fields.
- A **z-stack** is a pile of pictures of the same place at different depths.
  A **maximum projection** keeps, for every pixel, the brightest value in
  the pile; a **sum projection** adds the values up.
- **Finding cells** (segmentation) draws an **outline** around each nucleus
  or cell. Where the cell's own edge isn't stained, a cell is taken as its
  nucleus grown outwards by a few micrometres, as QuPath does.
- **Intensity** is how bright a pixel or a cell is in a channel. A
  **threshold** is the line above which a cell or a pixel counts as
  **positive**. A **double-positive** cell is above the lines of two
  markers.
- **Positive area fraction:** the share of the tissue's area that is above
  a channel's threshold.
- **Bit depth:** how many brightness steps a picture can hold (8-bit 256,
  12-bit 4,096, 16-bit 65,536). A **saturated** pixel sits on the top step,
  so its true brightness is lost.
- **Background** is light where there is no stain. **Uneven illumination**
  makes a field brighter in the middle than in its corners. **Bleed-through**
  is one dye's light showing in another dye's channel. **Autofluorescence**
  is light the tissue gives off by itself.
- **Pixel size:** how many micrometres (µm) one pixel covers, set by the
  objective and the camera. Sandhill gives every size and distance in µm,
  never in pixels.
- **Controls:** a no-primary (secondary antibody only) or isotype control
  shows how bright an unstained cell looks; a single-stained control (one
  dye only) shows bleed-through.
- **OME-TIFF** is the open format for microscope pictures together with
  their settings, from the Open Microscopy Environment (OME). A **pyramid**
  stores a big picture at several zoom levels cut into **tiles**, so a
  viewer reads only what is on screen.
- A **unit of analysis** is what counts as one replicate in a test. Here it
  is the sample (section 6).

## What exists today that this builds on

Read in the code and the decision files:

- **Guided analyses** (`crates/proto/src/guided.rs`): bulk RNA-seq, bulk
  ATAC-seq and single-cell. `.sandhill/analysis.json` records the inputs
  with their SHA-256 and each step's settings, checks, outputs and package
  versions; each step reads the files earlier steps saved; inputs are
  linked into `data/`, never copied.
- **Your samples** (a sheet or factors, Levels…, Keep, Combine Factors…),
  **Leave Out a Sample…** with a reason, and **the report**: `report.qmd`
  written from the record, its code folded, with methods and citations,
  never written over once the person has changed it.
- **Figures** go to `results/figures/` and show as thumbnails in the Guide.
  The R Guide draws in PubOmixR's style (`theme_pubomixr()`, ggsci's D3
  colours); the Python Guide uses OmicVerse's settings, and its plan built
  no style.
- **Sandhill's own environments** (`crates/daemon/src/quick/`):
  `sandhill-rnaseq` runs the quick count as a job with a row per sample,
  and the R Guide carries on from its table (`quick/reads/`);
  `sandhill-omicverse` is pinned as exact conda builds for Apple silicon and
  x86-64 Linux plus exact PyPI versions, reviewed with its measured size,
  with Check and Repair and the install record. It runs in CPU mode so that
  results don't depend on the machine, and already holds scikit-image and
  tifffile, but no PyTorch.
- **The sample is already the unit** in single-cell's Compare conditions,
  which tests samples, never cells (`docs/decisions/window.md`,
  2026-11-22).
- **Jobs** outlive the app, and a Mac stays awake while one runs. The
  daemon already finds the **graphics chips**, Apple's (IOKit) and NVIDIA's
  (`nvidia-smi`), for the status bar (`system_hardware.rs`).
- **The picture preview** (`app/src/media/`): PNG, JPEG, TIFF and the like
  open read-only in a tab. The daemon's page server, which answers only
  whole-file requests (`pages.rs`), copies the whole file to the Mac, and
  AppKit draws it with Fit, the zoom, Actual Size and the hand: one picture
  per file (only PDFs have pages), no channels, colours, contrast,
  outlines, z-slices or settings, at most 512 MiB and 64 million pixels. A
  12-bit camera picture stored in 16 bits likely shows nearly black
  (**estimate**, not tried).
- **Microscope files** (`.czi`, `.lif`, `.nd2`, `.oir`) have no preview and
  offer the default app (`docs/decisions/files.md`).
- **The AI pane** in a guided analysis starts with its tables as @ chips; a
  change it suggests takes a click.
- **Not there:** reading any microscope format or its settings, channels,
  finding cells, a viewer that reads only the visible part of a big
  picture, and partial reads from the page server.

## The short answer

1. **A fourth kind of guided analysis, "Immunofluorescence images",** from
   a folder of microscope files, on This Mac or a connected server,
   wherever the images are. Ten steps: Your images, Channels, Your samples,
   Image quality, Find the cells, Check the cells, Positive cells, Positive
   areas, Compare groups, Report.
2. **The pictures are worked on in Python,** as jobs in a new environment of
   Sandhill's own, `sandhill-imaging`, made on request after the review; the
   tables, statistics, figures and report in the analysis's R with
   PubOmixR's style, as bulk RNA-seq from FASTQ already works (Juanjose's choice, question 464).
3. **Every format through permissive Python readers:** tifffile for
   OME-TIFF and TIFF, czifile for `.czi`, liffile for `.lif`, nd2 for
   `.nd2`, oirfile for `.oir`; Bio-Formats (Java) only on request
   (Juanjose's choice, question 472). The settings read from the files feed the checks and the
   methods.
4. **Finding cells:** InstanSeg (Apache-2.0, from QuPath's team) by
   default, the classical way when the nuclei are well separated, and
   Cellpose only on request, because every Cellpose model was trained on
   images shared for non-commercial use (Juanjose's choice, question 465). In tissue a cell is
   its nucleus grown by 5 µm.
5. **One threshold per marker for the whole experiment,** from a control
   when there is one, set with the group names hidden, never set again for
   each picture (Juanjose's choice, question 466).
6. **Measures:** per-cell brightness, positive and double-positive cells,
   positive area fraction, and vessels as the worked example (CD31 area,
   density and sizes, αSMA coverage); every size in µm.
7. **The sample is the unit:** fields are pooled into one value per sample,
   then Welch's t-test or ANOVA, shown as SuperPlots (Juanjose's choice, question 469).
8. **Image quality is checked before anything is measured:** pictures saved
   for display, saturation, focus, uneven light, background, bleed-through,
   autofluorescence, and the same microscope settings across groups.
9. **A new image view** with channels, brightness, outlines and moving
   between images; the daemon cuts display tiles and the app draws them,
   and the same view serves H&E slides later (Juanjose's choice, question 471).
10. **Apple's graphics chip on a Mac, the processor on servers,** NVIDIA's
    cards only on request (Juanjose's choice, question 473).
11. **QuPath:** Sandhill reads its GeoJSON and measurement tables and writes
    GeoJSON back; it doesn't replace it (Juanjose's choice, question 474).
    A missed cell is drawn in Sandhill itself (question 507, which changed
    questions 470 and 474).
12. **Sandhill itself never sends an image anywhere.** An AI helper the
    person uses in the project can read its files, as in any project, so
    its conversation is told to leave microscope files alone (Juanjose's choice, question 478).
13. **Five phases:** images in and checked; cells and markers; areas and
    vessels; then brightfield DAB and H&E whole slides, each with its own
    plan. The first three end with Juanjose opening public human images
    against marks written in advance (section 13).

## 1. Who it is for, and what they get

**For** a person with a folder of immunofluorescence images and a few
groups of samples who isn't an image analyst. For example:
- tissue sections from 4 control and 4 treated animals, 6 fields each,
  stained for DAPI, CD31 and αSMA: how dense and how big the vessels are,
  and how many have muscle cells around them;
- tumour and nearby normal tissue from 6 patients, stained for DAPI, CD8 and
  Ki67: what share of the cells are CD8-positive, and what share of those
  are dividing;
- human endothelial cells (HUVECs) given three treatments in 3 independent
  experiments, stained for DAPI and a marker: the share of positive cells
  and how bright they are.

**What they get:**
- a Guide that checks the images before measuring anything, and says in
  plain words what each check found;
- tables per cell, per field and per sample, saved as CSV files they can
  open anywhere, and the per-sample table laid out for Prism (one column per
  group) for people who finish there;
- figures in Sandhill's style: one plot per measure showing every sample and
  every field (section 6), the thresholds on their histograms, a quadrant
  plot for double-positive cells, vessel sizes, and an overview of image
  quality;
- pictures for the paper: chosen fields with the same brightness settings
  for every group, each channel and the merge, with a scale bar in µm;
- a report: what was measured and how, the microscope settings read from
  the files, the cell finder with its version and settings, each threshold
  and how it was set, the unit of analysis, the tests, the package versions
  and the citations.

**Not in these phases** (section 15): live imaging over time, measuring in
3D, panels of more than about six markers (multiplexed imaging such as CODEX
or CyCIF), counting small spots such as FISH dots, colocalisation
coefficients, training a cell finder on the person's own corrections, and
whole slides (they come with H&E, section 12).

## 2. The Guide's steps

**Start an Analysis** gains a fourth kind, **Immunofluorescence images**:
"Stained cells or tissue from a confocal or widefield microscope". Its two
pages are reworded for every kind, the sequencing ones included: "Data from
my own experiment" says "Files from sequencing or a microscope", and "What
did you sequence?" becomes "What kind of data?" over the four kinds
(Juanjose's choice, question 480). Set-up asks for the folder of images on
the device that holds them, with a "Find cells on:" row built like FASTQ's
"Count on:" (section 9), then Name and place as today. Create makes the
usual folder: `data/` with links to the images, `results/`, the record, and
later `report.qmd`. Set-up only finds the files by their names; nothing is
installed or read yet.

The Guide has ten steps (names: Juanjose's choice, question 476). A step whose measure wasn't
chosen says so in one line and is skipped.

1. **Your images.**
   - Finds the microscope files in the folder and below it (section 3) by
     their names. The first time, when `sandhill-imaging` isn't there yet,
     its review is shown here, after the files are found and before any is
     read, as FASTQ's Count the reads shows `sandhill-rnaseq`'s (Juanjose's
     choice, question 485).
   - Then reads them and lists each with its format, size, series (the
     scenes or positions inside one file), channels, z-slices, pixel size
     and bit depth: "48 files, 4 channels, 1024 × 1024 at 0.31 µm per pixel,
     12 to 18 slices; 3 files set aside."
   - Sets aside, with reasons: thumbnails, fields whose channels differ from
     the rest, and:
     - **pictures saved for display** when the microscope's own file for
       the same field is there; when they are the only copy they are kept
       with a warning, for counts and areas only (Juanjose's choice,
       question 481);
     - **files no reader opens in phase 1** (Imaris `.ims`, Olympus `.vsi`,
       compressed `.oir`), each with the reason and how to export it as
       OME-TIFF from the microscope's software; Bio-Formats stays in phase
       3, on request (Juanjose's choice, question 482).
   - **Z-stacks:** a card here says how the stacks are projected and warns
     about stacks thicker than about 10 µm, with Use the Sharpest Slice
     (section 3; Juanjose's choice, question 483).
   - **Which field belongs to which sample:** guessed from sub-folders or
     names (`WT1_field03.czi` gives WT1), or read from a sheet, and always
     confirmed in a table, as Your reads does for FASTQ files.
   - **Channels in separate files,** the usual layout of high-content
     microscopes and of Fiji's image sequences (BBBC006 ships `w1` and `w2`
     files): joined into one field by their names' endings (`_w1`, `_ch00`,
     `_c1`), guessed and confirmed in the same table.
   - **Controls** (no-primary, isotype, single-stained) are marked in the
     same table: measured, never counted as samples.
   - **How the fields were chosen,** for the methods: at random or by a
     fixed pattern; by eye on the nuclei only; by eye on the staining (one
     quiet line says this can favour a group); not recorded. Optional: it
     starts at "Not recorded", never stops the step, and the methods then
     say it wasn't recorded (Juanjose's choice, question 484).
   - Stops when nothing is readable. A missing pixel size (plain TIFFs often
     lose it) is asked once, and the report says it was typed in.
   - Writes `results/images/fields.tsv` (one row per field: file, series,
     sample, role, SHA-256, sizes, channels, settings) and the display
     copies (section 8).
2. **Channels.** One row per channel: the file's name for it ("AF488"), its
   wavelengths, a colour (from the wavelength), the marker the person types
   ("CD31") and its use: Nuclei, Cell edge (optional, for whole cells in
   cultures), Marker or Not used. For each marker, what to measure:
   **Positive cells** (in the nucleus or the whole cell), **Positive area**,
   and for a vessel marker **Vessels**, with a **coverage** marker (section
   5). That choice joins the same table in phases 2 and 3, with the steps
   that use it; phase 1 asks only what each channel is for (Juanjose's
   choice, question 487). Phase 2's menu offers only what is built (Whole
   cell, Nucleus only, Not measured; question 501), and a marker known to
   sit in the nucleus (Ki67, PCNA, EdU and the like) starts at Nucleus
   only, marked Guess (question 502). Checked: the same channels in the
   same order in every field (matched by name and wavelength, else asked),
   and a Nuclei channel when cells are counted.
3. **Your samples.** The existing step, with each sample's number of fields
   beside it. It asks once what one sample is (an animal, a person, or an
   independent experiment: cells grown and stained on another day), for
   the later steps' words and the methods. Today's checks (at least 2
   samples per group; a batch the same as the groups), plus a warning for a
   sample left with no usable field.
4. **Image quality.** Section 7's checks on every field before anything is
   measured; Leave Out a Field… with a reason; the microscope settings by
   group.
5. **Find the cells.** Section 4, as a job with a row per sample and the
   settled top line ("Sample 3 of 12 · finding cells · 4m so far").
6. **Check the cells.** The outlines over the images, a check sheet of
   random patches from every sample, and the fixes (section 4).
7. **Positive cells.** One threshold per marker, double-positive cells, and
   the per-field and per-sample shares (section 5).
8. **Positive areas.** Positive area fraction, and the vessel measures when
   chosen (section 5).
9. **Compare groups.** Per-sample values, tests and plots (section 6).
10. **Report.** As in the other Guides, plus the pictures for the paper
    (section 8). Its methods, written from the record, cover what the
    community checklists for publishing images and image analyses ask for
    (Schmied and others, Nature Methods 2024): the microscope and its
    settings, every processing step, the software and versions, and the
    display settings of every picture shown.

Changing a step's settings puts the steps after it out of date, as in every
Guide.

## 3. Files: formats, settings, z-stacks and tiles

### The formats, and how each is read

The readers run in `sandhill-imaging` on the device holding the images, and
only read the originals.

| Format | Usually from | Read with (**read**) | Settings it gives | Limits |
|---|---|---|---|---|
| OME-TIFF (`.ome.tif`) | any microscope's export, QuPath | tifffile 2026.11.26 (BSD-3) | the full OME description: channels, wavelengths, exposure, objective, real bit depth | pyramids read level by level |
| TIFF stacks, ImageJ hyperstacks | Fiji, cameras | tifffile | channels, slices and pixel size when ImageJ saved them | the pixel size is often missing |
| Zeiss `.czi` | ZEN | czifile 2026.11.26 (BSD-3), with imagecodecs 2026.11.11 (BSD-3) for its compression | ZEN's description: channels, wavelengths, exposure, laser attenuation, gain, objective | multi-file and topography pictures |
| Leica `.lif`, `.lof`, `.xlef` | LAS X | liffile 2026.11.12 (BSD-3) | channels, pixel size, tile positions, Leica's settings | tile scans come as separate tiles, as the tiles rule below wants |
| Nikon `.nd2` | NIS-Elements | nd2 0.12 (BSD-3), without Nikon's software | channels, wavelengths, objective, pinhole, real bit depth, z-step, stage positions; exposure and binning as text | gain and laser power only as text |
| Olympus/Evident `.oir` | FluoView FV3000, FV4000 | oirfile 2026.10.22 (BSD-3) | channels and wavelength ranges, pixel size, z-step, bit depth; laser and detector settings in its description | young (first release March 2026), made without Olympus's specification and tried on few files; no compressed pictures; Bio-Formats is the fallback from phase 3 (Juanjose's choice, question 472); until then a compressed file is set aside with how to export it as OME-TIFF (question 482) |
| Olympus `.oib`, `.oif` | FluoView FV1000 | oiffile 2026.10.15 (BSD-3) | the settings files | tried on FV1000 files only |
| OME-Zarr | conversions, public archives | zarr 3.4.2 (MIT), ome-zarr 0.21.0 (BSD-2) | the OME description | versions up to 0.5; 0.6 (2026-09-14) later |

All are on conda-forge for Apple silicon and x86-64 Linux (**read**).
Sandhill's own small layer puts what each reader gives into one form.
Olympus `.vsi` slide-scanner files waited for the slides (section 12);
since question 547 (2026-12-02), fluorescence `.vsi` files are read through
Bio-Formats in phase 3, on request, and brightfield `.vsi` waits.
Pictures saved for display (JPEG, PNG, 8-bit colour TIFF) are set aside
when the microscope's own file is there, and read for counts and areas
only, with a warning, when they are the only copy (section 7; Juanjose's
choice, question 481). A **field** is one series, scene or
position of a file at one time point, or several single-channel files
joined by name (section 2); a file with time points uses the first and says
so.

### The settings kept

Per field, read from the file and never written back: the pixel size in x,
y and z (µm); the size, slices, positions, channels and real bit depth (a
12-bit camera stored in 16 bits counts as 12); per channel the name, dye,
wavelengths, exposure, laser power, gain, offset, pinhole and averaging
where the format has them; the objective, binning, microscope and date;
the reader's version and the file's SHA-256. They feed `fields.tsv`, the
settings check (section 7) and the methods ("Images were acquired with a
20×/0.8 objective at 0.31 µm per pixel"). A setting the file lacks shows as
unknown, never as zero.

### Z-stacks (Juanjose's choice, question 467)

- Cells and areas are found on the **maximum projection**, which shows each
  cell at its sharpest.
- Brightness is measured on the **sum projection**, which keeps all the
  light; the maximum keeps only the brightest slice, noise included, so it
  isn't proportional to the stain.
- Stacks with different numbers of slices or steps can't be summed alike:
  Your images offers the same number of slices around each stack's
  sharpest, as many as the thinnest stack has, as drawn (Juanjose's
  choice, question 483). The image view names the slices summed.
- A stack thicker than about 10 µm (one and a half nuclei) gets a warning
  that projecting merges cells lying at different depths and enlarges
  vessels, with the sharpest single slice offered instead, in Your images;
  the image view repeats the warning for such a field.
- Measuring in 3D is left for later.

### Tiles and positions (Juanjose's choice, question 468)

A picture the microscope's software stitched (ZEN, LAS X and NIS-Elements
all can) is one field, read part by part. Separate tiles or positions in one
file are separate fields. Sandhill stitches nothing; tiles that overlap (by
their recorded stage positions) would count the overlap twice, so the step
warns and offers only the tiles that don't overlap, or stitching in the
microscope's software first.

## 4. Finding nuclei and cells

### Four ways, and when each fits

Juanjose named Cellpose, StarDist and the classical way; InstanSeg joins
them because of the licences below.

| | Classical | InstanSeg | Cellpose | StarDist |
|---|---|---|---|---|
| **How** | smooths the nuclei channel, sets a brightness line (Otsu's method) and splits touching nuclei at their waists (a watershed) | a trained network from QuPath's team for nuclei and whole cells, with any number of channels | a trained network for nuclei and cells of almost any shape, built on Meta's SAM | a trained network that outlines each nucleus as a star shape |
| **Best for** | well-separated nuclei on a clean background: most cultures | crowded nuclei in tissue; whole cells in cultures | the hardest pictures | crowded round nuclei |
| **Weak at** | crowding, uneven brightness | newer (2024), fewer published comparisons | slow without a graphics chip | whole cells; needs TensorFlow |
| **Speed** | under a second a field (**estimate**) | 199 images in 9.4 s against StarDist's 26.6 s and an older Cellpose's 103.2 s on one graphics card, in its authors' test (**read**) | "CPU execution is slow. We encourage users to use GPU/MPS" (**read**) | fast on a processor (**estimate**) |
| **Size** | nothing more | PyTorch and a 19 MB model | PyTorch and a 1.23 GB model | TensorFlow and a 6 MB model |
| **Licence** (**read**) | SciPy, BSD-3 | code and model Apache-2.0, CPDMI training images CC BY 4.0 | code and model BSD-3, training data CC BY-NC | code and model BSD-3, 2018 Data Science Bowl training images CC0 |
| **In Sandhill** | a choice, suggested when it matches InstanSeg on the trial fields, being simpler to explain | the default (Juanjose's choice, question 465) | on request only, its review saying why | the fallback if InstanSeg's licence check fails |

**Why Cellpose isn't the default.** Its code and model files are BSD-3, but
its README says "All Cellpose models are trained on data that is licensed
under CC-BY-NC", and so is its dataset. By the rule that nothing under
non-commercial terms installs by default, it is offered on request only,
its review saying so in one line: fine for academic research, not for
commercial work. Its `cpdino` models carry DINOv3's own licence (a required
credit, banned uses, termination by Meta) and are never offered.

**InstanSeg's licence check.** Before building phase 2, the README and
model metadata inside the fluorescence 0.1.1 download confirmed
Apache-2.0 for the weights and identified CPDMI 2023 (CC BY 4.0) as the
training source. The notice preserves the attribution. See the
[training-data check](#11-test-images-human-only) for the exact release.

### Cells around the nuclei

- **In tissue,** a cell is its nucleus grown outwards by 5 µm, stopping at a
  neighbour's (**proposal**; QuPath's cell detection uses 5 µm by default,
  **read** in its source). A nuclear marker (Ki67) is measured in the
  nucleus only.
- **In cultures with a cell-edge channel,** InstanSeg finds whole cells from
  the nuclei and cell-edge channels (Cellpose too, on request).
- **Settings in µm:** the expected nucleus diameter (measured on the first
  fields when left empty), the smallest nucleus (µm²) and the growth. The
  finder gets the diameter in pixels from the pixel size, so 20× and 40×
  pictures of the same tissue are treated alike.
- **Try on a Few Fields** shows the outlines on three fields from different
  samples before the whole run. It is optional, beside the main action,
  and suggests the classical way when it finds about 95% of InstanSeg's
  nuclei (question 504). Cellpose is a third choice in Change…, its review
  shown in the step (question 505). When the graphics chip fails during a
  run, the run stops and offers the processor for every sample or the chip
  again, so every sample is found on one device (question 506).

### How it runs

- As a job, a row per sample. Each field's outlines are saved as a
  compressed outline picture (`results/cells/`) and its cells go into the
  per-cell table; pictures larger than about 4,000 pixels a side go through
  in overlapping blocks.
- **On this Mac,** on Apple's graphics chip through PyTorch's "MPS".
  PyTorch 2.15 (2026-10-28) "requires macOS 15 or newer for MPS (Apple
  Silicon GPU) acceleration" (**read**); Sandhill supports macOS 14, so the
  pin stays on PyTorch 2.14 until Sandhill's own floor moves. **On a
  server,** the processor; an NVIDIA card only when the person agrees
  (Juanjose's choice, question 473).
- **No network during a run.** Cellpose fetches a model by itself on first
  use, even for a name it doesn't know (**read**, its code), and the others
  fetch theirs by name (**estimate**). So Sandhill fetches each model once,
  after a review line giving its size and source, into its own folder
  (never `~/.cellpose`), checks its SHA-256, and points the library at that
  copy. A server without internet gets it through Download on This Mac and
  Send, as references do.
- The methods name the model, its checksum, the device and every setting.
  The same device gives the same outlines; phase 2 measures how much
  devices differ.

### Checking and correcting

- **The image view** draws the outlines over every field, beside the check
  sheet of random patches from every sample (section 8).
- **Fixes,** kept in the record and the report: Leave Out a Field…, Exclude
  a Region, removing a wrong cell with a click, merging two halves into one
  cell, splitting one outline in two, drawing a missed cell, and Find Again
  with changed settings (question 507).
- **Find Again** asks first, then drops the cell fixes (they stay listed in
  the record) and keeps excluded regions and left-out fields, which aren't
  about cells (question 508).
- **Count a Few by Hand** (optional): the person clicks every nucleus in
  three random patches about 100 µm across, with Sandhill's outlines hidden
  until they finish (question 509); the report gets the share of
  hand-marked nuclei Sandhill found and the share of its nuclei that were
  real ("found 97% of hand-marked nuclei; 95% of its nuclei were real").
- **Drawing a missing cell** was first sent to QuPath through its GeoJSON
  files (questions 470 and 474). Juanjose's answer to question 507
  (2026-12-01) changed that: Merge, Split and Draw are in Sandhill from
  phase 2, Draw using Exclude a Region's tool, and QuPath stays for those
  who use it.

## 5. Measures

Sizes and distances are in µm; every setting is recorded and goes into the
methods. The defaults are **proposals**, measured on human data in phases
2 and 3 before Juanjose approves them.

### Per cell

For each cell and channel: the mean and median brightness in its
compartment (the nucleus for a nuclear marker such as Ki67, else the whole
cell), after background; its area (µm²) and roundness; and whether it
touches the field's edge (counted, but left out of size measures).
**Background** is one value per field and channel: the median of the
pixels outside every cell (cultures) or of the darkest tenth of the tissue
(sections), shown and kept in the table; rolling-ball subtraction, with its
radius in µm, is behind Change….

### Positive and negative

**One threshold per marker for the whole experiment** (Juanjose's choice, question 466), in the
channel's units after background. A threshold set again on each field
follows that field's brightness and hides real differences; Sandhill never
does that. It is set in this order:
1. **From a control** (no-primary or isotype fields): the level below which
   99% of control cells stay, so about 1 cell in 100 is called positive by
   mistake; fewer than 200 control cells is a warning.
2. **From all cells together,** without a control: the line between a dim
   and a bright group (Otsu's method on the logarithm of brightness), or,
   when there aren't two groups, a weak suggestion and a request to set the
   line by eye.
3. **By eye,** always possible: dragging the line on the histogram, with
   example cells from several samples just below and above it, and **the
   group names hidden** (a switch, on at first), so the line can't lean
   towards the expected answer.

**Shown:** the histogram on a log scale with the line in PubOmixR's dashed
grey and the share above it in bold; the same per group once set; positive
cells outlined in the marker's colour on the images, negative in grey.
**Recorded:** the value, how it was set, the control cells behind it, and
whether the names were hidden.

### Double-positive cells

With two lines, each cell falls into one of four quarters, shown as a
scatter of one marker against the other on log scales, as flow cytometry
does. The share is given out of all cells ("4% of cells are CD8+ Ki67+")
or out of one marker's positive cells ("21% of CD8+ cells are Ki67+"), as
the person picks; out of the first marker's positive cells at first
(question 513). A cell's brightness compared with a line is its mean; the
median stays in the table (question 512).

### Positive area

Per field: the **tissue area** (from the nuclei and the overall signal, with
holes, folds and excluded regions taken out; the whole field for a culture
that covers it) and the **positive area** (pixels above the channel's
threshold after 1 µm of smoothing, with specks under 5 µm² removed). The
fraction is one divided by the other. The threshold is set as for cells,
once for the experiment, but it is a line of its own for each marker, set
on pixels rather than the cell line, from the control first (question
537). On the image view a positive area shows as its edge in the marker's
colour, never a tint (question 538).

### Vessels, the worked example (CD31 with αSMA)

- **CD31-positive area,** as a share of the tissue.
- **Vessels:** each separate CD31-positive piece, after closing gaps under
  1 µm and filling small holes, is one vessel profile; pieces under 20 µm²
  are dropped. A vessel cut twice counts twice, as "microvessel density" in
  papers counts profiles. **Density:** vessels per mm² of tissue. At a
  field's edge, a counting frame decides (question 539): pieces touching
  the top and left edges count, those touching the bottom and right edges
  are left out and their number is shown. A whole section has no field
  edges, so it doesn't apply there.
- **Sizes:** each vessel's area (µm²), the diameter of a circle of that
  area, its longest width, and its lumen when one is visible; shown per
  group, with each sample's median as a dot.
- **αSMA coverage:** a ring from each vessel's edge out to 3 µm; the vessel
  is covered when at least 20% of its ring is αSMA-positive. Per sample: the
  share of vessels covered and the median ring coverage. αSMA away from
  vessels (scar-forming cells in tumours and fibrosis) doesn't count.
- **Cautions the step states:** CD31 also marks platelets and some white
  blood cells, which the 20 µm² floor removes only in part; red blood cells
  inside vessels shine in every channel (section 7); projections of thick
  sections enlarge vessels (section 3).
- **Later:** vessel length per mm² from the vessels' centre lines, for
  whole-mount networks rather than sections.

## 6. Statistics

**The unit is the sample.** One animal, person or independent experiment
gives one number per measure. Cells and fields aren't replicates: 300 cells
from one animal are one animal's answer measured 300 times, and testing
them as 300 answers turns any small difference into a tiny p-value
(pseudoreplication: Lazic, BMC Neuroscience 2010; Aarts and others, Nature
Neuroscience 2014). Single-cell's Compare conditions already follows this
rule.

**Fields into one value per sample:** shares and densities are pooled (all
positive cells over all cells of the kept fields; positive area over tissue
area, each added over the fields; vessels over the tissue's mm²), so a
nearly empty field weighs less than a full one; brightness is the median
over the sample's cells; sizes the median over its vessels or cells. Every
field's own value is kept for the plots and the mixed model. A sample with
fewer than 2 usable fields, or fewer than 100 cells for a share of cells,
gets a warning (**proposal**).

**Tests on the per-sample values** (Juanjose's choice, question 469):
- two groups: Welch's t-test, which doesn't assume both groups vary alike;
- more groups: one-way ANOVA, then each group against the reference
  (Dunnett's test) or chosen pairs (Tukey's), as Find changed genes offers;
- two factors: two-way ANOVA with the chosen comparisons; pairs (tumour and
  normal tissue of one person, marked in Your samples): the paired t-test;
- **why not Mann–Whitney first:** with 3 samples against 3, its smallest
  two-sided p-value is 0.1, so it can never reach 0.05 (at 4 against 4 it
  is 0.029); it stays behind Change…, which says so for small groups;
- **every field, with the sample as a grouping** (a mixed model), behind
  Change…; with similar numbers of fields per sample it gives nearly the
  same answer, and the step says which ran;
- several measures in one step: each p-value also adjusted across them
  (Holm's method);
- one sentence per measure: the group means, the difference with its 95%
  confidence interval, the test and its p-value, and n as samples (fields
  and cells in brackets). With 2 samples in a group the test runs, with a
  line that only a large difference can show; with 1 it doesn't;
- three or more groups from matched experiments (the treatments repeated
  together in each experiment, marked in Your samples): ANOVA with the
  experiment as a block, then Dunnett's test (question 515);
- brightness measures, when the microscope settings followed the groups,
  are offered unticked with the reason; Test Anyway… keeps the choice, and
  its result carries the warning (question 516). The same marker's positive
  cells, positive area and vessels are still tested, but carry the warning
  too, since a higher gain lifts more cells and pixels over the same line
  (question 548, 2026-12-02; this replaces phases 1 and 2's line that
  counts and areas "are still fair"). A bleed-through warning
  is carried beside that pair's results here, in Positive cells and in the
  report (question 510).

**Plots,** in PubOmixR's style with D3 group colours: **a SuperPlot per
measure** (Lord and others, Journal of Cell Biology 2020): each field a
small faint dot coloured by its sample, each sample a large dot outlined in
black, the group mean as a line with the samples' standard deviation, n
under each group and the p-value over a bracket, so it shows at a glance
that the test used the samples. Also the thresholds' histograms, the
double-positive quarters, vessel sizes, and image quality per field.

**Tables:** per cell, per field and per sample in `results/tables/`, and the
per-sample table laid out for Prism.

## 7. Quality checks a beginner would miss

Run in Image quality on every field before anything is measured, from the
pixels and from the settings the files carry. Each flag names the fields,
shows them beside a typical one, and offers Leave Out a Field…; none stops
the analysis except where said. The marks are **proposals**, tried on human
data in phase 1.

| Check | How | Mark | What Sandhill offers |
|---|---|---|---|
| Pictures saved for display | 8-bit colour (three colours in one picture), JPEG compression, a display colour table baked in, no microscope settings | any | Set aside in Your images when the microscope's own file is there. When they are the only copy: stops intensity measures for those files with the reason ("These look like pictures saved for display; brightness measures need the microscope's own files"); counts and areas go on with a warning (Juanjose's choice, question 481) |
| Saturated pixels | share of a channel's pixels, inside the tissue, on the top step of its real bit depth (4,095 for a 12-bit camera stored in 16 bits) | more than 1 in 1,000 pixels | Says that channel's intensities are underestimated in those fields; positive counts are usually still fair |
| Dim pictures | the brightest 0.1% of pixels use less than a sixteenth of the range | — | A note only: noise weighs more |
| Out of focus | a blur score per field on the nuclei channel: the slope of its power spectrum (CellProfiler's PowerLogLogSlope, which its manual recommends "for blur detection in most cases", **read**), compared with the experiment's other fields | well below the rest (the median minus 3 median absolute deviations) | Shows the blurred field beside the sharpest; Leave Out a Field… |
| Uneven illumination | the smoothed background of the corners against the middle | a corner under 70% of the middle | Phases 1 and 2: a warning naming the fields, with Leave Out a Field…, saying the correction comes with Positive areas (Juanjose's choice, question 492). Phase 3: Correct All Fields the Same Way (a flat-field estimated from the experiment's own fields) |
| Background | each field's background level per channel | above twice the experiment's median, or groups differing by more than half | Says intensities may differ for that reason; shows the values per group |
| Bleed-through | with single-stained controls: the share of a dye's light seen in the other channels; without: cells whose brightness in two channels rises and falls together everywhere | above 5%; or a correlation above 0.8 | Says which pair; without controls it says the controls would settle it (correction: phase 3). Not in phase 1: without controls it needs cells, so it runs in Check the cells, phase 2 (Juanjose's choice, question 493); with controls, phase 3 |
| Autofluorescence | objects bright in every marker channel at once, and in an unstained channel when one was imaged (red blood cells, lipofuscin, elastin) | at least 1% of a sample's objects | Leave Out Objects Bright in Every Channel, a switch, off at first and suggested above the mark, as single-cell's Remove red blood cells is; the step shows examples first, since a cell can truly carry every marker. Flagged with examples from phase 1, and the switch is set there too; it acts once cells are found, in phase 2 (Juanjose's choice, question 494) |
| Same settings across groups | per channel: objective, pixel size, bit depth, binning, exposure, laser power, gain, offset, pinhole, averaging, z-step, from the files | any difference | Lists them; a difference that follows the groups is a strong warning ("Every treated field used 200 ms for CD31 and every control 100 ms; their brightness can't be compared, and the same line is a lower bar at the longer exposure"), and that marker's brightness, positive cells, positive area and vessels carry it in Compare groups and the report (question 548, which replaced "counts and areas are still fair"). Plain TIFFs without settings ask for a tick: "I used the same settings for every field" |
| Channel order | channel names and wavelengths per file | any mismatch | Asks which channel is which, file by file |
| Balance | fields and cells per sample | one sample with under a third of the median | A note; the per-sample pooling (section 6) weighs it fairly |

## 8. On screen

This section says what the screens must do; phase 1's screens are drawn in
`docs/design/ui/immunofluorescence/screens-page.html` and were approved by
Juanjose on 2026-12-01, with his answers to its questions 480 to 494.
**Today's preview** (`app/src/media/`) shows one
picture, fitted or zoomed, from a whole-file copy on the Mac. **New:**

- **An image view with channels,** in the Guide's pages and as a tab of its
  own: a small view in the step pages where it helps (Channels and Image
  quality in phase 1), with Open in a Tab for the full view (Juanjose's
  choice, question 488):
  - each channel in its colour, switched on and off, with its own
    brightness range, draggable, under a line saying "Brightness here is
    for looking only; it never changes the numbers". In an analysis the
    range is the same for every field, set from all fields' darkest and
    brightest 0.1%, so a dim field looks dim; Auto fits one field when
    wanted, and a file opened from Files outside an analysis starts from
    its own range (Juanjose's choice, question 489);
  - the raw value of every channel under the pointer, the field's name,
    sample and group (hidden while thresholds are set), and a scale bar in
    µm;
  - a slider through a stack's z-slices, beside the projection used, the
    slices summed for brightness, and the thickness warning when it
    applies (section 3);
  - the outlines: positive cells in the marker's colour, negative in grey,
    left-out ones dashed; vessels and their coverage rings;
  - colours from the wavelength at first, with green and magenta suggested
    for two-colour pictures so that colour-blind readers can tell them
    apart; they are data colours, never the accent.
- **Moving between images:** a strip of the fields grouped by sample; ← and
  → for the next field, ↑ and ↓ for the next sample, Next Flagged, and a
  filter (all, flagged, left out, one sample, one group).
- **From Files, outside an analysis** (Juanjose's choice, question 477):
  `.czi`, `.lif`, `.nd2`, `.oir`, OME-TIFF, ImageJ hyperstacks and 12- or
  16-bit or multi-channel TIFFs open in the image view; 8-bit colour TIFFs
  and other plain pictures keep today's preview (Juanjose's choice,
  question 490). Without `sandhill-imaging`, the file's tab says so and
  offers Make sandhill-imaging…, whose review is shown in that same tab;
  the picture opens there once it is made (Juanjose's choice, question
  491).
- **The check sheet:** random patches from every sample with their
  outlines, side by side, so a few minutes of looking covers the whole
  experiment.
- **Fixing:** Leave Out a Field…, Exclude a Region (drawn around a fold, a
  tear, a bubble or an edge), removing a wrong cell with a click, and
  Merge, Split and Draw (question 507).
- **Thresholds:** the histogram with its draggable line, example cells
  beside it, and a field below whose outlines follow the line as it moves.
- **Pictures for the paper:** chosen fields (one per group at first), each
  channel in grey and the merge, with the same brightness range per channel
  across groups, a scale bar and the channel names; saved as TIFF and PNG at
  full resolution and as PDF; the ranges go into the report, as journals
  ask. The field closest to each group's median of the first measure is
  chosen at first; choosing by hand is recorded as by eye (question 517).
- **The autofluorescence switch** is one switch, shown in Image quality and
  in Check the cells (question 511).

**Reading only what is on screen:** when Your images reads a field, the
daemon writes a display copy beside the results: each channel's projection
as 16-bit pictures, and for pictures larger than about 4,000 pixels a side a
pyramid of tiles. The app fetches the visible tiles at the zoom shown,
through the page server as small whole files, and mixes the channels and
their brightness itself, so a brightness change redraws at once. The
microscope file never travels to the Mac. The same view serves H&E slides
later (section 12; Juanjose's choice, question 471). For a large image,
display copies are made only for the channels in use, the others when they
are turned on (question 544); a big file that isn't tiled asks first,
showing the display pyramid's estimated size and time, and the real ones
are recorded (question 545).

## 9. Where it runs, and how big the images are

**On the device that holds the images,** This Mac or a connected server,
chosen in set-up's "Find cells on:" row (plain words when this Mac is the
only device). Nothing is copied between devices: the app receives display
tiles, tables and figures, and the statistics, plots and report run in the
analysis's R on that device, as in every Guide.

**This Mac:** Apple silicon and macOS 14 or later, the app's own floor; the
networks run on Apple's graphics chip (section 4), the rest on the
processor. 16 GB of memory is comfortable; 8 GB works for fields up to
about 2,000 pixels a side (**estimate**).

**A server:** Intel or AMD Linux, as settled, on the processor; an NVIDIA
card only when the person agrees, the review then adding NVIDIA's PyTorch
with its licence and size (Juanjose's choice, question 473). No administrator, containers or
scheduler; a cluster's login node gets the settled tick ("I'm allowed to
run this here").

**How big** (**estimates**, measured in phase 1):

| Picture | Pixels | Size, 4 channels at 16 bits |
|---|---|---:|
| One confocal field | 1024 × 1024 | 8 MB |
| The same field as a stack of 15 slices | 1024 × 1024 × 15 | 126 MB |
| One widefield camera field | 2048 × 2048 | 34 MB |
| A tile scan of a whole section, stitched | 20,000 × 15,000 | 2.4 GB |
| A typical study: 8 samples × 6 stacks | | about 6 GB |

The display copies take about a third to a half of the projected pictures'
size, the outlines a few MB per field, and the per-cell table a few hundred
bytes per cell (**estimates**). Pictures larger than about 4,000 pixels a
side are read and measured in overlapping blocks, so memory stays bounded.

**Time per 2048 × 2048 field** (**estimates**, measured in phases 1 and
2): reading and the display copy, a few seconds; the quality checks, a
second or two; the classical finder, under a second; InstanSeg, a few
seconds on Apple's chip or a server's processor; Cellpose, roughly a minute
on a processor and about a fifth of that on Apple's chip (one user's
report, **read**). A study of 50 fields takes minutes with InstanSeg and up
to an hour with Cellpose on a processor, as a job that carries on with the
app closed.

## 10. Tools and licences, and QuPath

Sandhill ships none of these. Each is installed on request after the
review, recorded, with Check and Repair. Versions and licences were
**read** on 2026-12-01 (section 16); the pin fixes the exact versions and
builds when phase 1 is built.

### `sandhill-imaging`, made on request as `sandhill-omicverse` is

Exact conda-forge builds for Apple silicon and x86-64 Linux (PyPI where
conda-forge lacks a version), with Python 3.12. It is made in two steps
(Juanjose's choice, question 486): phase 1 installs everything above
PyTorch in the table, the readers and the tools for checking the pictures;
Find the cells adds PyTorch, instanseg-torch and InstanSeg's model in phase
2, after a review of its own, as scCODA is added to `sandhill-omicverse`.

| Part | Version | Licence | For |
|---|---|---|---|
| numpy, scipy, pandas | 2.5.5, 1.18.1, 3.1.2 | BSD-3 | arrays and tables |
| scikit-image | 0.26.0 | BSD-3 | the classical finder, measures, thresholds; later DAB's colour separation |
| shapely | 2.2.0 | BSD-3 | outlines, regions, QuPath's GeoJSON |
| tifffile, imagecodecs | 2026.11.26, 2026.11.11 | BSD-3 | TIFF, OME-TIFF, display tiles |
| czifile, liffile, nd2, oirfile, oiffile | 2026.11.26, 2026.11.12, 0.12, 2026.10.22, 2026.10.15 | BSD-3 | the microscopes' formats |
| zarr, ome-zarr | 3.4.2, 0.21.0 | MIT, BSD-2 | OME-Zarr |
| PyTorch | 2.14 (section 4) | BSD-3 style | the networks; conda-forge's plain builds, not those with Intel's proprietary MKL |
| instanseg-torch | 0.1.2 | Apache-2.0 (with fastremap, LGPL-3.0) | finding cells |
| InstanSeg's fluorescence model | 0.1.1, 19.2 MB | Apache-2.0 | fetched once after its review line |

imagecodecs bundles codecs under their own licences (**read**): CZI's JPEG
XR decoder is Microsoft's jxrlib (BSD-2 style); a JPEG decoder from dcm2niix
says it "has been developed for research purposes only and is not a
clinical tool", which disclaims medical use and doesn't limit research. The
size is measured with the pin (**estimates**: about 240 MB for phase 1's
part, about 1.4 GB once Find the cells has added its part, most of it
PyTorch).

Phase 2 measured the incremental InstanSeg install in a disposable
Apple-silicon environment with the reader pins already present. The
archives, wheel and model total 123.84 MB. They add 868.23 MB of
allocated space and installed in 20.32 seconds on that Mac. The
x86-64 Linux archives and wheel total 170.03 MB with the model.
The Linux disk and time estimates are 1.19 GB and 27.9 seconds,
scaled from the Mac measurement using the conda-forge archive sizes.
The Linux pins switch two existing builds, OpenBLAS and the OpenMP mutex,
to their LLVM-compatible variants for generic PyTorch. The Cellpose
review is separate and its figures use archive metadata.

The InstanSeg add-on pins scikit-image 0.26.0 and shapely 2.2.0.
The classical finder and the current region tool use SciPy and Pillow
from the reader environment. InstanSeg itself is pinned to the PyPI
wheel with its SHA-256 because conda-forge has no `instanseg-torch`
package. Its dependencies come from the conda pins.

The phase 2 background work was built on the drawings' recommended
choices, which Juanjose then chose for every question (Q501 to Q517,
2026-12-01): a finder-specific review, optional side-by-side trials,
one device per run, recorded removals and separate excluded regions,
mean brightness for classification, the first marker as the default
double-positive denominator, blocked ANOVA for matched experiments,
confirmation for brightness tests with group-linked settings, and
group-median paper fields. Merge, split and drawing come with Q507's
answer (C), added after the rest.

### Only when the person asks

- **Cellpose** 4.2.1.1 from PyPI, with its `cpsam_v2` model (1.23 GB), for
  the reason in section 4.
- **NVIDIA's PyTorch and CUDA libraries,** on a server with an NVIDIA card.
  NVIDIA's licence forbids changes and sublicensing and says the software
  must not be made "subject to an open source software license" (**read**):
  never by default, never shipped.
- **Bio-Formats** 8.5.0 (GPL-2.0-or-later) with conda-forge's OpenJDK 21,
  as `sandhill-nextflow` has, for files the Python readers can't open
  (Juanjose's choice, question 472). Sandhill pins and supplies it: its Python route otherwise
  fetches a Java and "the newest release" of Bio-Formats on first use,
  today the release candidate 9.0.0-rc2 (**read**). The licences of the
  Java libraries inside it are checked before it is offered.

### In the analysis's R

On request, as for every Guide: ggplot2 4.0.4 (MIT) and PubOmixR for the
plots, emmeans 2.0.5 (GPL-2 | GPL-3) and multcomp 1.4-32 (GPL-2) for the
comparisons, and lme4 2.1-0 (GPL-2 | GPL-3) for the mixed model.

### Never installed by default

- Cellpose's models (non-commercial training images; on request only), and
  its `cpdino` models (DINOv3's licence; never).
- StarDist's H&E model (MoNuSeg's "CC BY-NC-SA 4.0"; matters for phase 5).
- DeepCell, Mesmer and the TissueNet images ("non-commercial, academic"
  use only).
- NVIDIA's CUDA libraries and Intel's MKL (proprietary).
- bioformats2raw and raw2ometiff (GPL-2.0 without "or later", which doesn't
  combine with GPL-3.0).
- BaSiCPy, the usual flat-field tool (MIT, but it pins SciPy below 1.13,
  which can't live beside the rest; Sandhill estimates the flat-field
  itself).

### Where QuPath fits

QuPath 0.7.0 (2026-03-02, GPL-3.0-or-later) is where many labs already
draw regions, count cells and score DAB. Sandhill works beside it
(Juanjose's choice, question 474):
- **From QuPath:** its GeoJSON exports (annotations become regions to
  include or exclude, matched to fields by image name; cells become cells,
  with their class and measurements) and its measurement tables (one TSV or
  CSV per project, a row per cell, joined to the outlines by Object ID).
  Sandhill adds the samples and groups, the sample as the unit, the tests,
  the figures and the report. QuPath's objects are measured again with
  Sandhill's own lines; QuPath's values and classes are kept as extra
  columns, with a warning when the two disagree by more than 5% (question
  542).
- **To QuPath:** Sandhill's cells and excluded regions as GeoJSON, which
  QuPath takes by drag and drop, so missing cells can be drawn there and
  brought back by those who work in QuPath. Since question 507 they can
  also be drawn in Sandhill. Changes made in QuPath come back as fixes
  whose source is "in QuPath", each one undoable (question 543).
- **Not read:** `data.qpdata`, which is Java object serialisation, readable
  only by QuPath's own code.
- **The format** has no formal specification; QuPath 0.7.0's source is the
  reference (**read**), so Sandhill reads it loosely (measurements may hold
  "NaN" as text) and checks it on files QuPath writes.
- QuPath's InstanSeg and StarDist extensions, and BIOP's Cellpose one, are
  Apache-2.0, so a lab can run the same finder in both.

## 11. Test images (human only)

Real-data checks use human images only (Juanjose, 2026-11-28: never other
species; he tests mouse himself), from public sources whose licence allows
it, each **read** on its landing or licence page. Juanjose downloads them by
hand when a phase ends (Juanjose's choice, question 475); the automatic checks use made-up
pictures (section 13), and nothing here enters Sandhill's repository.

| Set | What it is | Format and size | Licence | For |
|---|---|---|---|---|
| [BBBC039](https://bbbc.broadinstitute.org/BBBC039) | human U2OS cells, Hoechst; 200 fields, about 23,000 nuclei outlined by hand, split for training and testing | 16-bit TIFF; 81 MB | CC0 | phase 2's nuclei gate |
| [Kromp and others 2020, S-BSST265](https://www.ebi.ac.uk/biostudies/studies/S-BSST265) | human tumour sections, imprints, cytospins and cell lines, DAPI; 7,813 nuclei, outlined by a program and corrected by experts | TIFF; 76 MB | EMBL-EBI's terms, "no restrictions on use or redistribution" | phase 2: nuclei in tissue |
| [BBBC006](https://bbbc.broadinstitute.org/BBBC006) | human U2OS cells, Hoechst and phalloidin; focal planes 2 µm apart, plane 16 in focus and 11 to 23 counted in focus (the text says 32 planes; 34 are offered) | 16-bit TIFF; about 0.8 GB a plane | CC0 | phase 1's focus gate |
| [S-BIAD4046](https://www.ebi.ac.uk/biostudies/BioImages/studies/S-BIAD4046) | human LNCaP cells, Hoechst and C11-BODIPY; three treatments × three biological replicates | `.czi`, 9 files of 21 MB | CC0 | phase 1; phase 2 through to the report |
| [S-BIAD1501](https://www.ebi.ac.uk/biostudies/BioImages/studies/S-BIAD1501) | human Hs578T and MDA-MB-231 cells, SRSF7-GFP and Hoechst | `.nd2`, 11 files of about 19 MB | CC0 | phase 1 |
| [idr0164](https://idr.openmicroscopy.org/study/idr0164/) | human embryonic and fetal tissue; a `.lif` with DAPI, ARX and ZIC1 | `.lif`, about 690 MB | CC BY 4.0 | phase 1; double-positive cells, judged by eye, in phase 2 |
| [S-BIAD1362](https://www.ebi.ac.uk/biostudies/BioImages/studies/S-BIAD1362) | human dermal fibroblasts, HEK and BEAS-2B cells (the record names only Homo sapiens), some infected with Sendai virus | `.oir`, 7 files (one of 44 MB) | CC BY 4.0 | phase 1; each file's cell line checked first |
| [idr0161](https://idr.openmicroscopy.org/study/idr0161/), IBEX_05 | human thymus section imaged in many cycles: Hoechst, CD31 (cycle 2) and αSMA (cycle 9) among many channels; one Hoechst, CD31 and αSMA are used, the rest marked Not used | OME-TIFF, the smallest of 8 (7.3 to 29 GB) | CC BY 4.0 (the BioImage Archive's copy says CC0) | phase 3's vessel gate, and a large file read part by part |

About 12 GB in all (**estimate**), most of it BBBC006's planes and the
thymus file.

**Gates need images the finder never learned from.** The phase 2 check
read the README and `rdf.yaml` inside the pinned
[`fluorescence_nuclei_and_cells` 0.1.1 download](https://github.com/instanseg/instanseg/releases/tag/instanseg_models_v0.1.1).
The weights carry Apache-2.0. The README names CPDMI 2023 (CC BY 4.0) as
the source dataset and asks users to follow the dataset's terms.
The [fluorescence paper](https://doi.org/10.1101/2024.09.04.611150)
identifies CPDMI as the source of the public model. It also describes
separate research runs on TissueNet. Neither BBBC039 nor Kromp's
S-BSST265 is listed for the pinned model. Kromp's set appears in the
authors' [training notebook](https://github.com/instanseg/instanseg/blob/v0.1.2/notebooks/load_datasets.ipynb)
and in the archived notes for
[`single_channel_nuclei` 0.1.2](https://github.com/instanseg/instanseg/releases/tag/instanseg_models_v0.1.2).
That other model is ineligible for a Kromp gate. The pinned model's
documented training allows both proposed gates. Recheck on every model
change. A gate set used in training needs a held-out human replacement.

**Set aside:** the Human Protein Atlas's multiplexed arrays,
[S-BIAD2132](https://www.ebi.ac.uk/biostudies/BioImages/studies/S-BIAD2132)
(about 45 normal human tissues with CD31, SMA and DAPI among 46 markers, at
0.5 µm per pixel, CC BY 4.0): each slide is a whole tissue array stored as
one untiled PNG per marker (92 to 335 MB), so it needs arrays split into
cores, which these phases don't build; a candidate for later. Also OME's
own sample folders (CC BY 4.0, but none confirmed human); the MCMICRO
exemplars, the ORION images and the 2018 t-CyCIF images
(no image licence found; t-CyCIF also holds a mouse xenograft); human lymph
node IBEX images (Imaris `.ims`, which no reader here opens); the Human
Protein Atlas's cell images (JPEG only, useless for brightness);
S-BIAD1725 (bacteria in some fields); NuInsSeg (human and mouse); and nd2's
own test files (no licence).

**For the later stages:** DAB, the Human Protein Atlas's tissue images (CC
BY 4.0) and [S-BIAD1031](https://www.ebi.ac.uk/biostudies/BioImages/studies/S-BIAD1031)
(129 Aperio `.svs` slides of human tissue arrays, CC BY 4.0); H&E,
[CAMELYON16/17](https://registry.opendata.aws/camelyon/) (1,399 human lymph
node slides with outlined metastases, CC0) and
[OpenSlide's test slides](https://openslide.cs.cmu.edu/download/openslide-testdata/)
that say human (Philips-1, 327 MB; Hamamatsu-1, 6.9 GB; CC0-1.0).
OpenSlide's CMU-1 states no species, so it isn't used.

## 12. Later: brightfield DAB, then H&E whole slides

Sketched, not designed; each gets a plan of its own. Both reuse Your images
and Your samples, the image view and its tiles, Check the cells,
thresholds set once for the experiment, the sample as the unit, Compare
groups and the report.

### Brightfield DAB (phase 4)

- **The pictures:** colour pictures from a brightfield camera: brown DAB
  where the antibody is, blue haematoxylin on every nucleus.
- **Separating the stains** (colour deconvolution, Ruifrok and Johnston's
  method, in scikit-image): each pixel becomes an amount of haematoxylin and
  of DAB, with the stain colours taken from the person's own slides (a patch
  of each and a white patch) or standard values, and recorded.
- **Cells:** nuclei found on the haematoxylin and grown by a few µm.
  InstanSeg's brightfield model is Apache-2.0 and, by a copy of its notes,
  trained on CC BY and Apache images (to be confirmed); StarDist's H&E
  model is out (section 10).
- **Measures:** the share of DAB-positive cells; weak, moderate and strong,
  with three lines set once; the **H-score**, 1 × % weak + 2 × % moderate +
  3 × % strong, from 0 to 300 (McCarty and others, 1985; as QuPath computes
  it, **read**); the Allred score for hormone receptors; and the
  DAB-positive area. The step states its formula, since tools differ.
- **What the step must say:** DAB's brown doesn't grow in step with the
  protein (dark brown saturates), so its intensity ranks cells roughly;
  counts of positive cells are firmer.
- **Checks:** a background that isn't white, uneven light, blur, folds, and
  staining runs that follow the groups.

### H&E whole slides (phase 5)

- **The new viewer:** slides are gigapixel pyramids (2 × 2 cm of tissue at
  40× is about 80,000 × 80,000 pixels, **estimate**); the view reads only
  the visible tiles of the slide's own pyramid, on the device holding it,
  through section 8's tile path.
- **Reading:** OpenSlide 4.0.1 with openslide-python 1.4.7 (LGPL-2.1, on
  conda-forge for Apple silicon) reads Aperio, Hamamatsu, 3DHISTECH, Leica,
  Philips, Ventana and DICOM slides (**read**); not the `openslide-bin`
  wheel, which bundles a part under an advertising-clause BSD licence that
  doesn't combine with the GPL. tiffslide (BSD-3) is the alternative; its
  home moved in 2026.
- **Regions first** (tumour, stroma, normal), drawn or brought from QuPath;
  then nuclei per mm², nuclear size and shape, and region areas. Telling
  tissue types apart by machine learning needs models with fitting
  licences, in a plan of its own.
- **Privacy:** slides often carry a label picture, an overview picture, a
  barcode and comments that can name the patient (**read**, OpenSlide's
  pages). Sandhill never shows, copies or reports them unless asked, and
  sends no part of a slide anywhere.
- **Where:** usually a server, where labs keep their slides. DAB on whole
  slides comes with this viewer.

## 13. How it is built, the phases, the gates and the checks

### How it is built

- **Daemon:** `crates/daemon/src/quick/images/` (new), shaped like
  `quick/reads/`: finding files and series, the environment and its review
  (the pin in `assets/quick/sandhill-imaging.json`), the device check, the
  jobs and their failures; the jobs' Python scripts in
  `assets/quick/images/`; the R actions for per-sample values, tests, plots
  and the report in `assets/quick/quick.R`. The page server keeps answering
  whole files: tiles are small files.
- **Proto** (`crates/proto`, `docs/protocol.md`): a kind `Immunofluorescence`
  with its steps, the field table, the channel map, thresholds and tile
  requests.
- **Record:** `analysis.json` gains the field table (path and SHA-256), the
  channel map, controls, excluded regions and removed cells, each threshold
  and how it was set, and the finder's model, version and device.
- **App:** the new kind in Start an Analysis; the steps' pages in
  `app/src/quick/guided/`; the image view (new, `app/src/images/`), which
  Files also opens for microscope files.
- It touches more than eight files and adds modules to the daemon and the
  app, hence the phases.

### Phases

Each of the first three is useful without the next and ends with Juanjose
opening public human images (section 11) against marks written now, so the
results can't move them.

1. **Images in and checked.** First the pin: `sandhill-imaging`'s phase 1
   part (the readers, without PyTorch; question 486) made and measured on
   both platforms (download, disk, time), with its review, Check and
   Repair and the install record. Then the new kind, with Start an
   Analysis's reworded pages (question 480); Your images (every format of
   section 3, channels in separate files joined by name, samples guessed
   and confirmed, controls, how the fields were chosen, the z-stacks card,
   and the review shown there the first time); Channels; Your samples; the
   display copies and the image view (channels, brightness, z, moving
   between images, scale bar, raw values), small in Channels and Image
   quality and as a tab; Image quality, every check of section 7 except
   bleed-through (question 493) and the flat-field correction, with
   uneven light as a warning (question 492) and the autofluorescence switch
   set for phase 2 (question 494); and microscope files opening from Files
   (Juanjose's choice, question 477; questions 490 and 491). The screens
   were drawn and approved first, separately (Juanjose, 2026-12-01,
   questions 480 to 494).
   *Juanjose opens:* the `.czi`, `.nd2`, `.lif` and `.oir` sets, and five
   of BBBC006's planes.
2. **Cells and markers.** First, InstanSeg's model notes read (section 4).
   Then Find the cells (InstanSeg, the classical way, Cellpose on request),
   which adds PyTorch, instanseg-torch and InstanSeg's model to
   `sandhill-imaging` after their review (question 486), Check the cells
   (outlines, check sheet, fixes, Count a Few by Hand, bleed-through
   without controls; question 493), the autofluorescence switch acting
   on the cells (question 494),
   Positive cells (thresholds, double-positive; chosen per marker in
   Channels, question 487), Compare groups in R, and
   the Report with its methods and pictures for the paper.
   *Juanjose opens:* BBBC039 and Kromp's set for the nuclei, and S-BIAD4046
   through to the report.
3. **Areas and vessels.** Tissue area, positive areas, the vessel measures
   and coverage (chosen per marker in Channels, question 487), the uneven
   light warning becoming Correct All Fields the Same Way (question 492),
   regions drawn in Sandhill or brought from QuPath and
   measured each on its own, the flat-field correction, bleed-through from
   single-stained controls, QuPath's GeoJSON and tables in and out, and
   NVIDIA cards and Bio-Formats on request.
   *Juanjose opens:* the thymus OME-TIFF (idr0161).
4. **Brightfield DAB,** after a plan of its own (section 12).
5. **H&E whole slides,** after a plan of its own (section 12).

### The gates

Proposals, written before anything runs; if a gate fails, building stops
and the numbers go to Juanjose.

**Phase 1**
- Every field of the four vendor sets opens, with the channels, pixel size,
  z-step and bit depth that the file's own description gives. One case is
  known already: the archive's table gives S-BIAD4046's pixel size as "0",
  which Sandhill must read correctly from the file or show as unknown,
  never as zero.
- Focus: Juanjose downloads BBBC006's planes 0, 15, 16, 17 and 33. Of 40
  sites made into one experiment, 36 from planes 15 to 17 and 4 from planes
  0 and 33, all 4 are flagged and none of the 36.
- Each set's settings table lists only what its files carry, the rest
  marked unknown.

**Phase 2**
- Juanjose passed the phase 2 hand check on 2026-12-02 (question 527).
- First, the finder's training data is checked for BBBC039 and Kromp's set
  (section 11); a set found there doesn't count for the gate.
- Nuclei, on BBBC039's test fields: InstanSeg finds at least 90% of the
  hand-drawn nuclei, and at least 90% of its nuclei match one, a match
  being an overlap of at least half (IoU 0.5). For reference,
  [Caicedo et al. (2019)](https://doi.org/10.1002/cyto.a.23863) report
  mean F1 across IoU thresholds 0.50–0.90 of 0.898 (U-Net), 0.858
  (DeepCell), 0.840 (random forest), 0.811 (advanced CellProfiler) and
  0.790 (basic CellProfiler). Sandhill's gate has separate precision
  and recall cut-offs at IoU 0.5. The classical way's numbers are
  recorded, with no pass line, to learn when it is enough.
- On Kromp's set: recorded with no pass line, since tissue nuclei are
  harder; a large gap from BBBC039 goes to Juanjose.
- The same fields on Apple's chip and on the processor: at least 99% of
  nuclei match between the two runs.
- S-BIAD4046 runs from Your images to the report, the three replicates as
  samples; Juanjose judges the result against the study's own description.

**Phase 3**
- Vessels, in five squares of 0.5 × 0.5 mm drawn on the thymus file, which
  Juanjose counts by hand before seeing Sandhill's numbers: Sandhill's count
  within 15% of his in each square; coverage judged by eye in the same
  squares.
- The thymus OME-TIFF opens, pans and zooms through its tiles on a 16 GB
  Mac, and its measures run in blocks without running out of memory. If the
  file turns out not to be tiled, the display copy's pyramid is made from
  it once, and the time and space that takes are recorded.
- A QuPath round trip on a BBBC039 field: Sandhill's cells exported, opened
  in QuPath 0.7.0 and read back, with no cell lost or moved.

### Checks

Following `CLAUDE.md`: real tools where possible, skipped with a message
when `sandhill-imaging` or a model is missing, temporary folders from
`tests/common`. The image checks use generated pictures and local
tools. The opt-in setup test downloads the pinned packages and InstanSeg
model to exercise Make and Repair in a temporary home.

- **Made-up images,** written by the tests as OME-TIFF: round "nuclei" of
  known sizes and places, cells planted at known brightness, a saturated
  patch, blurred and darker-cornered copies, one dye leaking into another
  channel, a stack with different cells per slice, and a field in tiles. The
  checks compare what Sandhill finds with what was planted (counts,
  positive shares, area fractions, vessel rings) and that each quality flag
  lands on the right field only. Made-up pictures carry no species, so the
  human-only rule for real data is untouched.
- **Readers:** TIFF and OME-TIFF written by the tests; `.lif`, `.nd2` and
  `.oir`, which have no open writer, on the public human files at each
  phase's end.
- **Statistics:** small per-sample tables with answers worked out
  beforehand: pooling, Welch's t-test, ANOVA with Dunnett's test, the paired
  test, Holm's adjustment and the Mann–Whitney line for 3 against 3.
- **The record and the report:** steps going out of date, a changed report
  never written over, every setting in the methods.
- **App tests without a window:** the new kind, the pages' states, the
  sample guesses, the hidden group names and the texts.

## 14. Settled decisions this touches

Written into the decision files, with the date, once approved.

- **`docs/decisions/window.md`, Start an Analysis:** a fourth kind,
  Immunofluorescence images, from a folder of microscope files on the
  device that holds them, with its ten steps; the pages reworded for every
  kind ("Files from sequencing or a microscope", "What kind of data?";
  question 480); Your samples asks what one sample is; the image view in
  the Guide, small in the step pages with Open in a Tab (question 488).
- **`docs/decisions/files.md`:** microscope files (`.czi`, `.lif`, `.nd2`,
  `.oir`, OME-TIFF, ImageJ hyperstacks, 12- or 16-bit or multi-channel
  TIFF; question 490) open in Sandhill's image view, read-only and without
  a kernel, instead of offering the default app, once the environment that
  reads them is there; without it, the file's tab offers to make it, with
  the review in that tab (question 491); 8-bit colour TIFFs and other
  plain pictures keep today's preview.
- **`docs/decisions/licences.md`:** the tools, readers and models that
  `sandhill-imaging` installs at the person's request, each with its
  licence (section 10); none ships inside Sandhill; test data stays outside
  the repository unless its licence allows redistribution.
- **`docs/decisions/devices.md`:** `sandhill-imaging` as Sandhill's own
  environment, recorded, with Check and Repair; models kept in Sandhill's
  folder; the display copies inside the analysis, listed with their size
  and Delete asked in their row; NVIDIA's libraries on servers only when
  asked.
- **`docs/decisions/agents.md`:** a conversation in an imaging analysis
  starts with the per-sample and per-field tables as @ chips, and is told to
  leave microscope files and their display copies alone unless the person
  asks; Sandhill's own tools for agents never hand them over (Juanjose's choice, question 478).
  Sandhill itself never sends an image anywhere.
- **`docs/decisions/look.md`:** channel colours are data colours, never the
  accent (settled with the drawings).
- **Unchanged:** inputs linked, never copied; folder trust and the lock;
  asking before installing; the free-space reserve; jobs outliving the app;
  human data for every real-data check, Juanjose testing mouse himself.

## 15. Risks and what is left out

**Risks**
- **Models and their terms move.** A cell finder's weights can change
  licence or place between releases. Sandhill pins each model by version and
  checksum, keeps it in its own folder, and reads its terms again whenever
  the pin moves.
- **Graphics chips change answers slightly.** The same model can draw a
  few outlines differently on Apple's chip, NVIDIA's or the processor alone.
  The device goes into the methods, phase 2's gate measures the difference
  on human images, and CPU only stays a choice for exact repeats.
- **Microscope files vary.** Settings are missing or misnamed in some files
  (plain TIFFs lose the pixel size; some files store it in the wrong unit);
  tile scans are stored several ways. The settings table shows what was
  read, and phase 1 compares it with the microscopes' own numbers.
- **Thresholds are judgement.** Setting them once, from controls where
  possible, with the names hidden and every choice recorded, makes them
  honest; it doesn't make them right. The report says how each was set.
- **Human tissue glows by itself** (red blood cells, lipofuscin, elastin),
  most in older tissue. The check finds bright-in-every-channel objects; it
  can't find autofluorescence in one channel only.
- **Big images and memory:** tile scans of several GB are read and measured
  part by part; phase 3 measures memory on the thymus file.
- **Privacy:** human images and their names can identify people. Sandhill
  sends nothing anywhere, and the report uses the sample names from Your
  samples; but an AI helper working in the project can open its files, as
  in any project, so its conversation is told to leave microscope files
  alone (Juanjose's choice, question 478).
- **The explanations and marks must be right:** Juanjose reads every step
  text, What to look at and warning before each phase ships.

**Left out**
- Measuring in 3D (z-stacks are projected, section 3), live imaging and
  tracking, and stitching tiles.
- More than about six markers (CODEX, CyCIF and other multiplexed panels).
- Spots inside cells (FISH dots, puncta) and colocalisation coefficients
  (Pearson's, Manders').
- Training a cell finder on the person's corrections (Cellpose can, later).
- Telling cell types apart by machine learning, and the cells' neighbours
  (spatial analysis).
- Whole-slide immunofluorescence, which comes with the H&E viewer.

## 16. What was read, and what wasn't

Read on 2026-12-01, through documentation pages, package records, LICENSE
files at the versions given, and archive records. No image, model, dataset
or package was downloaded, nothing was installed and no browser was
started.

- **Sandhill:** `CLAUDE.md`, `docs/design.md`, every decision file, the
  guided analysis, Your samples, ATAC-seq, single-cell Python and plot style
  plans; `crates/proto/src/guided.rs`, `crates/daemon/src/quick/` (the reads
  module, the Python Guide's pin, environments), the pins and scripts in
  `crates/daemon/assets/quick/`, `system_hardware.rs`, `pages.rs` and
  `app/src/media/`.
- **Cell finders:** Cellpose 4.2.1.1 (LICENSE, README, code, models page,
  issues, Hugging Face card and sizes, preprint, dataset page; the
  CC-BY-NC sentence re-read directly); DINOv3's licence; StarDist 0.9.2 and
  CSBDeep 0.8.2 (LICENSEs, README, model registry, issues, and the pages of
  BBBC038, MoNuSeg and TNBC); InstanSeg 0.1.2 (LICENSE, model index re-read
  directly, dataset table, issues, preprint); DeepCell 0.12.10's LICENSE;
  PyTorch's licence, its 2.14 and 2.15 notes (the macOS 14 sentence re-read
  directly), MPS notes and conda-forge records; NVIDIA's CUDA EULA;
  ilastik's and CellProfiler's licences.
- **Python libraries and readers:** records and LICENSE files of
  scikit-image, numpy, scipy, pandas, statsmodels, scikit-learn,
  matplotlib, seaborn, skan, shapely, zarr, dask, BaSiCPy, tifffile,
  imagecodecs (with its bundled licences), czifile, pylibCZIrw,
  aicspylibczi, liffile, readlif, nd2, oirfile, oiffile, ome-zarr, the bioio
  packages, bffile, scyjava, jgo and cjdk; Bio-Formats 8.5.0 (LICENSE,
  headers, format and metadata pages, Maven records); bioformats2raw's and
  raw2ometiff's licences; conda-forge's OpenJDK; the OME-TIFF specification,
  the OME 2016-06 schema and the OME-NGFF versions.
- **R packages** on CRAN: emmeans 2.0.5, multcomp 1.4-32, lme4 2.1-0,
  lmerTest 3.2-1, ggplot2 4.0.4.
- **QuPath 0.7.0:** its LICENSE; the source of its GeoJSON, drag and drop,
  measurement export, projects, `.qpdata`, cell detection (5 µm), positive
  cells, H-score and Allred; its documentation; the StarDist, InstanSeg and
  BIOP Cellpose extensions; QuBaLab and paquo.
- **Viewers and slides:** Viv, vizarr, OpenSeadragon, deck.gl and napari
  (licences, releases, Viv's tutorial on range requests); OpenSlide 4.0.1,
  openslide-python 1.4.7, openslide-bin and tiffslide; HistomicsTK;
  scikit-image's `rgb2hed` and Ruifrok and Johnston (2001); the H-score
  review by Fedchenko and Reifenrath (2014), citing McCarty and others
  (1985); the GNU project's licence list.
- **Test images:** the pages and records named in section 11, and those set
  aside there; the licence, organism and cell lines of S-BIAD4046,
  S-BIAD1501, S-BIAD1362 and S-BIAD2132 re-read directly.
- **Methods:** Lord and others 2020 (SuperPlots); Lazic 2010; Aarts and
  others 2014; Jonkman and others 2020 (quantitative confocal microscopy);
  Lee and Kitaoka 2018 (rigour in fluorescence imaging); Schmied and others
  2024 (checklists); Caicedo and others 2019 (nuclei on BBBC039);
  CellProfiler 4.2.8's MeasureImageQuality.

**Not read, or not settled:**
- the notes inside InstanSeg's model downloads (read first in phase 2);
- measured speeds of InstanSeg and Cellpose on a Mac (one user's report
  only);
- whether PyTorch 2.14 works fully with macOS 14's graphics chip, and
  whether conda-forge has 2.14 for both platforms (2.15.0 was read);
- whether every part of `sandhill-imaging` solves into one environment,
  and its size;
- Bio-Formats run fully offline, and the licences of the Java libraries
  inside it;
- oirfile on FV4000 files, and liffile's coordinate units;
- cuDNN's and MKL's full terms, and QuPath 0.7.0's release notes;
- the images themselves: bit depths their pages don't state, and
  S-BIAD4046's real pixel size, until phase 1;
- Caicedo and others' numbers on BBBC039 (read before phase 2's gate), and
  whether InstanSeg learned from BBBC039 or Kromp's set (its dataset table
  lists Kromp's);
- whether the thymus OME-TIFF is tiled, so that it can be read part by
  part;
- another human `.oir` set, and data licences for the MCMICRO, ORION and
  2018 t-CyCIF images (none found).

## Questions for Juanjose

Each with its choices, what each costs, and a recommendation. Juanjose
answered all 15 on 2026-12-01 (questions 464 to 478), each with the
recommended choice; his answer follows each question.

1. **Where are the pictures and the numbers worked out?**
   - **Recommended: the pictures in Python, as jobs in `sandhill-imaging`;
     the tables, statistics, figures and report in the analysis's R with
     PubOmixR's style,** as bulk RNA-seq from FASTQ runs Salmon in
     `sandhill-rnaseq` and then its R Guide. Costs: R and PubOmixR are
     needed too. Gives: Sandhill's usual plots as they are, and R's standard
     tools for the tests.
   - Python throughout. Costs: PubOmixR's look rebuilt for Matplotlib, which
     the plot style plan left as "a separate choice for Juanjose", and kept
     in step with R's. Gives: no R needed.
   - **Juanjose, 2026-12-01, question 464:** the recommended choice.

2. **Which cell finder by default?**
   - **Recommended: InstanSeg for nuclei and cells, the classical way as a
     choice, and Cellpose on request only, its review saying its models were
     trained on non-commercial images.** Costs: InstanSeg is newer, with
     fewer published comparisons, and its training data's licence is
     confirmed before phase 2 ships (else StarDist). Gives: Apache-2.0
     throughout, one framework (PyTorch) for both networks, Apple's chip,
     whole cells, and the same finder QuPath offers.
   - StarDist by default for nuclei. Costs: TensorFlow, the processor only
     on a Mac, an open bug with newer TensorFlow, nuclei only. Gives: the
     clearest licence and a long record.
   - Cellpose by default. Costs: against the rule that nothing under
     non-commercial terms installs by default; a 1.2 GB model; slow without
     a graphics chip. Gives: the best-known name.
   - **Juanjose, 2026-12-01, question 465:** the recommended choice.

3. **How is each marker's threshold set?**
   - **Recommended: one line per marker for the whole experiment, from a
     control when there is one, else suggested from all cells, always
     movable by eye on examples, with group names hidden while it is set.**
     Costs: without a control, the line is a judgement the report records.
   - The same, without hiding the names. Costs: the line can lean towards
     the expected answer.
   - Also a line set automatically on each field. Costs: it follows each
     field's brightness and can hide or invent a difference. Not
     recommended.
   - **Juanjose, 2026-12-01, question 466:** the recommended choice.

4. **What happens with z-stacks?**
   - **Recommended: find cells on the maximum projection and measure
     brightness on the sum; a stack thicker than about 10 µm gets a warning,
     with the sharpest slice offered.** Costs: no 3D yet. Gives: what most
     papers do, with its trap said out loud.
   - The sharpest slice by default. Costs: cells above and below it are
     missed.
   - Measure in 3D now. Costs: a much larger phase.
   - **Juanjose, 2026-12-01, question 467:** the recommended choice.

5. **What happens with tiles?**
   - **Recommended: stitched pictures as they are, separate tiles as
     separate fields, no stitching by Sandhill, and a warning when tiles
     overlap.** Costs: unstitched scans are stitched in the microscope's
     software first.
   - Place tiles by their stage positions. Costs: seams, and doubled cells
     where the stage was off.
   - **Juanjose, 2026-12-01, question 468:** the recommended choice.

6. **Which statistics by default?**
   - **Recommended: one value per sample; Welch's t-test for two groups,
     ANOVA with Dunnett's or Tukey's test for more, the paired test for
     pairs; SuperPlots; the mixed model and Mann–Whitney behind Change…;
     Holm's adjustment across a step's measures.** Costs: the tests assume
     roughly bell-shaped per-sample values, hard to check with 3 to 6
     samples. Gives: tests reviewers know, which can reach significance with
     3 samples a group.
   - The mixed model by default. Costs: harder to explain, can fail with few
     samples; nearly the same answer.
   - Mann–Whitney by default. Costs: with 3 against 3 it can never give p
     below 0.05.
   - **Juanjose, 2026-12-01, question 469:** the recommended choice.

7. **How does a person correct the cells found?**
   - **Recommended: in Sandhill, leave out fields, exclude regions, remove
     cells with a click and find again; draw missing cells in QuPath,
     through GeoJSON.** Costs: adding a cell means a trip to QuPath.
   - Also drawing outlines in Sandhill (phase 3). Costs: a drawing tool to
     build and test; most fixes are removals anyway.
   - napari (BSD-3) on request. Costs: another large program with its own
     window and habits.
   - **Juanjose, 2026-12-01, question 470:** the recommended choice.
   - **Changed by question 507 (Juanjose, 2026-12-01):** Merge, Split and
     Draw are in Sandhill from phase 2, Draw using Exclude a Region's tool;
     QuPath stays for those who use it.

8. **How is the image view drawn?**
   - **Recommended: natively in the app, from display tiles the daemon cuts,
     the app mixing the channels.** Costs: a tiled, multi-channel view to
     build. Gives: the app's own look, instant brightness changes, servers
     without new connections, and the same view for H&E later.
   - A web viewer (Viv, MIT) in a WebKit view. Costs: a JavaScript viewer
     with its own look and controls, and partial reads from the page server
     for OME-TIFF. Gives: a working viewer sooner.
   - **Juanjose, 2026-12-01, question 471:** the recommended choice.

9. **Which readers for microscope files?**
   - **Recommended: the permissive Python readers (tifffile, czifile,
     liffile, nd2, oirfile) by default; Bio-Formats on request for a file
     they can't read, pinned to 8.5.0 with conda-forge's Java and fetching
     nothing by itself.** Costs: oirfile is young and tried on few files;
     Sandhill keeps a small layer of its own over the readers. Gives: no
     Java for most people, every licence permissive.
   - Bio-Formats for every format. Costs: Java everywhere; unpinned, it
     fetches a Java and a release candidate; it rates its own `.oir` and
     `.nd2` settings 3 out of 5.
   - bioio as the common layer. Costs: its CZI part is on PyPI only,
     conda-forge's bioio lags (3.7.1 against 4.0.0), and its shared settings
     lack exposure, laser power and gain.
   - **Juanjose, 2026-12-01, question 472:** the recommended choice.

10. **Graphics chips?**
    - **Recommended: Apple's on a Mac (PyTorch 2.14 while Sandhill supports
      macOS 14); the processor on servers; NVIDIA's cards only when the
      person asks, the review naming NVIDIA's licence.** Costs: Cellpose is
      slow on servers without the add-on.
    - The processor everywhere. Costs: Cellpose slow on a Mac too. Gives:
      the same answer on every machine.
    - NVIDIA's build whenever a card is found. Costs: against the rule that
      nothing restricted installs by default.
    - **Juanjose, 2026-12-01, question 473:** the recommended choice.

11. **How does Sandhill work with QuPath?**
    - **Recommended: read its GeoJSON and measurement tables, write GeoJSON
      back, never read `.qpdata`.** Costs: exporting from QuPath first.
      Gives: QuPath users keep their way of working and get samples,
      statistics and a report.
    - Also open QuPath projects. Costs: their format changes between
      versions.
    - No QuPath link. Costs: no route for drawing missing cells.
    - **Juanjose, 2026-12-01, question 474:** the recommended choice.
    - **Changed by question 507 (Juanjose, 2026-12-01):** missing cells are
      drawn in Sandhill; the GeoJSON round trip stays, in phase 3, for those
      who draw in QuPath.

12. **Which public human images do you open?**
    - **Recommended: the eight sets of section 11, about 12 GB by hand:
      four small vendor sets and five BBBC006 planes for phase 1; BBBC039,
      Kromp's set and S-BIAD4046 for phase 2; the thymus OME-TIFF for phase
      3.** Costs: your hand counts in five squares for the vessel gate; the
      only public human `.oir` files found are from one virus study; a
      second vessel tissue waits until tissue arrays are supported
      (S-BIAD2132).
    - The same without the `.oir` set, checking `.oir` on human files of
      your own.
    - Also the HTAN colon adenocarcinoma (CD31 and smooth muscle actin,
      CC BY 4.0). Costs: it is DICOM, which needs another reader.
    - **Juanjose, 2026-12-01, question 475:** the recommended choice.

13. **The names:** the kind "Immunofluorescence images"; the steps "Your
    images", "Channels", "Your samples", "Image quality", "Find the cells",
    "Check the cells", "Positive cells", "Positive areas", "Compare groups",
    "Report".
    - **Recommended: these.** Costs: "Positive areas" holds the vessel
      measures, which its name doesn't say.
    - One "Measure" step in place of the two Positive steps. Costs: one long
      step.
    - **Juanjose, 2026-12-01, question 476:** the recommended choice.

14. **Microscope files in Files, outside an analysis?**
    - **Recommended: yes, from phase 1: double-clicking a `.czi`, `.lif`,
      `.nd2`, `.oir` or OME-TIFF opens the image view once
      `sandhill-imaging` is there; without it, one line offers to make it.**
      Costs: files.md's rule for these kinds changes.
    - Only inside an analysis. Costs: no look at a file before starting one.
    - **Juanjose, 2026-12-01, question 477:** the recommended choice.

15. **What may an AI helper see in an imaging analysis?**
    - **Recommended: the tables and figures, as @ chips; its conversation is
      told not to open microscope files or their display copies unless the
      person asks, and Sandhill's own tools for agents never return them;
      the person can still attach a picture.** Costs: an instruction, not a
      lock: Claude Code or Codex could still open a file when asked to.
      Gives: help with the numbers without a patient's image leaving by
      accident, which matters most for H&E later, whose label pictures can
      name patients.
    - Also block the helpers from reading microscope files at all. Costs:
      more machinery, and a person who wants a helper to look at a picture
      can't.
    - No special rule, as in any project. Costs: a helper may open and send
      a patient's image while answering something else.
    - **Juanjose, 2026-12-01, question 478:** the recommended choice.

## Juanjose's answers on the phase 1 screens (2026-12-01)

Questions 480 to 494, on `docs/design/ui/immunofluorescence/screens-page.html`;
every recommended answer, and the drawings approved as drawn:
- **Start an Analysis is reworded for every kind:** "Files from sequencing
  or a microscope" under Data from my own experiment, and "What kind of
  data?" over the four kinds (Q480).
- **Pictures saved for display** are set aside when the microscope's own
  file is there; when they are the only copy they are kept with a warning,
  for counts and areas only (Q481).
- **Files no reader opens in phase 1** (`.ims`, `.vsi`, compressed `.oir`)
  are set aside with the reason and how to export them as OME-TIFF;
  Bio-Formats stays in phase 3 (Q482).
- **The z-stack choice** (projection or the sharpest slice) is a card in
  Your images (Q483).
- **How the fields were chosen** is optional: it starts at "Not recorded"
  and never stops the step (Q484).
- **`sandhill-imaging`'s review** is shown the first time in Your images,
  after the files are found by name (Q485).
- **Phase 1 installs the readers only** (about 240 MB, estimate); Find the
  cells adds PyTorch and InstanSeg in phase 2, after their own review
  (Q486).
- **Channels' "what to measure"** comes with phases 2 and 3, in the same
  table (Q487).
- **The image view** is small in the step pages where it helps (Channels,
  Image quality), with Open in a Tab for the full view (Q488).
- **Brightness is the same range for every field in an analysis,** from all
  fields' darkest and brightest 0.1%, with Auto for one field; a file opened
  from Files uses its own (Q489).
- **From Files, the image view opens** OME-TIFF, ImageJ hyperstacks and 12-
  or 16-bit or multi-channel TIFFs; 8-bit colour TIFFs keep today's preview
  (Q490).
- **Make sandhill-imaging… from Files** shows its review in the file's own
  tab (Q491).
- **Uneven light** is a warning in phase 1, with Leave Out a Field…, saying
  the correction comes with Positive areas (Q492).
- **Bleed-through without controls** waits for the cells: Check the cells,
  phase 2 (Q493).
- **The autofluorescence switch** is flagged with examples and set in phase
  1, and acts once cells are found (Q494).

The image view's z card was corrected the same day, before building: it
names the slices summed for brightness (the same number around each
stack's sharpest, as many as the thinnest stack has) and shows the warning
for a stack thicker than 10 µm, which the drawing of an 11 µm stack had
left out.

## Juanjose's answers on the phase 2 screens (2026-12-01)

Questions 501 to 517, on
`docs/design/ui/immunofluorescence/phase2-screens-page.html`; every
recommended answer, and the drawings approved as drawn:
- **Channels' Measure menu** offers only what is built: Whole cell,
  Nucleus only and Not measured; the line under the table says positive
  area and vessels come later (Q501).
- **Nucleus or whole cell is guessed from the marker's name:** a short
  list of markers that sit in the nucleus (Ki67, PCNA, phospho-histone H3,
  EdU, BrdU, p53 and common transcription factors) starts at Nucleus only,
  marked Guess until changed or continued (Q502).
- **The review before cell finding follows the finder:** InstanSeg adds
  PyTorch, InstanSeg and its model; the classical way adds only what it
  needs; Try on a Few Fields compares with InstanSeg, so trying adds the
  full add-on (Q503).
- **Try on a Few Fields is optional,** beside the main action; it suggests
  the classical way when it finds about 95% of InstanSeg's nuclei (Q504).
- **Cellpose is a third choice in Find the cells' Change…,** its review,
  licence line first, shown in the step (Q505).
- **When the graphics chip fails during a run,** the run stops and offers
  Find All Again on the Processor or Try the Graphics Chip Again, so every
  sample is found on one device (Q506).
- **Check the cells has Remove, Merge, Split and Draw** in Sandhill, Draw
  using Exclude a Region's tool. This changes questions 470 and 474, which
  had sent drawing a missed cell to QuPath in phase 3; QuPath's GeoJSON
  stays for those who use it (Q507).
- **Find Again asks first,** then drops the cell fixes, which stay listed
  in the record, and keeps excluded regions and left-out fields (Q508).
- **Count a Few by Hand hides Sandhill's outlines** until you finish (Q509).
- **A bleed-through warning is carried** beside that pair's results in
  Positive cells, Compare groups and the report (Q510).
- **The autofluorescence switch is one switch** shown in Image quality and
  in Check the cells; changing it never finds cells again, and puts
  Positive cells and the steps after it out of date (Q511).
- **A cell's brightness is its mean** for the line; the median stays in
  the table (Q512).
- **The double-positive share is given at first out of the first marker's
  positive cells** ("15% of CD31+ cells are αSMA+"); out of all cells stays
  a choice (Q513).
- **Outlines with two markers** follow an "Outlines by" menu: one marker,
  the other, or both, with double-positive cells in white (Q514).
- **Three or more groups from matched experiments** get ANOVA with the
  experiment as a block, then Dunnett's test (Q515).
- **Brightness measures, when the microscope settings followed the
  groups,** are offered unticked with the reason; Test Anyway… keeps the
  choice, and its result carries the warning (Q516). Changed by question
  548 (2026-12-02): that marker's positive cells, positive area and
  vessels carry the warning too; counts and areas are no longer called
  "still fair".
- **The pictures for the paper start from the field closest to each
  group's median** of the first measure; choosing by hand is one click away
  and recorded as by eye (Q517).

Two more, asked once the screens were built, answered as built:
- **While the names are hidden, the no-primary control is called
  "Control"** in the image view's strip, tab, bar and read row, as
  Positive cells calls it. The stand-in letters go only to the samples in
  the sample table (Q520).
- **The names stay hidden while lines are loaded but not saved,** whether
  or not the Positive cells page is open. That includes after a cell fix
  puts saved lines out of date, until they are saved again (Q521).

On the page of the built screens (2026-12-01), every recommended answer:
- **The parts of the drawings not yet built are built before the hand
  check** at the end of phase 2 (Q522). They are:
  - in Find the cells: Download on This Mac and Send, the Nucleus sizes
    plot and the Cells table;
  - in the image view: the Cell / Nucleus outline switch, a cell's area
    and brightness beside the pointer, and ⌘Z for Undo the Last Fix;
  - in Check the cells: Show the List undoing any fix;
  - in Positive cells: dragging the line on the histogram and the table of
    each sample's shares;
  - in Compare groups' Change…: Adjust across measures (Holm or none) and
    the fields and cells a sample needs;
  - in the Report: the grey single-channel pictures beside the merge.
  ⌘Z, dragging the line and the grey pictures are the app's alone; the
  others need the daemon too.
- **The shortcut-folder bug is fixed:** a project folder reached through
  a symbolic link (on a Mac, `/tmp` is `/private/tmp`) no longer stops
  Find the cells with "The saved result has moved outside its analysis"
  (Q523).
- **The other changes from the drawings stay as built** (Q524): Find the
  Cells Again, the trial's switch, the nuclei channel shown in Change…,
  every channel in Count a Few by Hand, "Picked", the count of fixes,
  Merge and Draw finished from a bar, the lines saved together, and the
  methods opened as a file.

## Phase 3 background (2026-12-02)

Juanjose chose to draw the screens while the background was built (Q530).
The background uses sections 5 and 7's proposed physical distances and
areas. The small-hole floor for vessel lumens is 5 µm². Coverage uses the
external ring inside the kept tissue, with the vessel and its lumen
excluded. Each included region is measured independently and whole
fields are pooled for sample comparisons (question 541 changes this:
regions are compared within the same samples, paired). The tissue default uses the
nuclei and active channels; a culture that covers the field can use the
whole field. Flat-field correction and single-stain unmixing are separate
choices, off at first. The quality check records the leakage before any
unmixing.

Area measures reuse the pinned numerical and TIFF packages. The Bio-Formats
add-on uses conda-forge OpenJDK 21 and the unmodified upstream 8.5.0 jar.
On Apple silicon the runtime download is about 234 MB and the resulting
files are about 404 MB. Installing Java from local archives took 1.10 s.
The jar took 25.00 s to download on the test Mac. The Linux archives total
about 300 MB and contain about 642 MB of files. The NVIDIA InstanSeg
profile's conda archives total about 4.04 GB and contain 10.29 GB of files.
The Linux install times in the reviews are estimates. The archive sizes
come from the pinned package records and each archive's file inventory.
The public image and QuPath hand gates remain in section 13.

## What is taken as tissue (2026-12-27)

The approved drawing of Positive areas says the tissue is smoothed by
10 µm, that holes over 1,000 µm² are not tissue and that a vessel's lumen
is, and lists the two numbers as proposals for the build to confirm or
change. Until 2026-12-27 the measurement did neither. It took a pixel as
tissue where any channel in use, smoothed by 1 µm, was above its background
in that field (its 10th percentile plus 3% of the way to the 99th). Where
nuclei lie apart, that is little more than the nuclei. Juanjose chose the
drawing's rule (Q1853).

**The rule** (`tissue.py`; the lumens in `areas.py`), on bins of about 1 µm
and one mask for a whole field:

- The picture smoothed by 10 µm (the Gaussian's σ) says where there is
  tissue. In a field with no glass, where that picture has no background
  to go by, a place counts too when over 70% of what is around it is above
  the background without the large smoothing.
- Above the background means above the field's 10th percentile by 3% of the
  way to the 99th, in any channel in use, and in pictures of whole numbers
  by a quarter of a grey level at least. Without that least rise, a channel
  with next to no signal made whole tiles of a stitched slide's bare glass
  tissue: a tenth of a grey level was enough.
- By itself the large smoothing moves the tissue's edge out by about 17 µm.
  So within 20 µm of that edge the picture smoothed by 1 µm says where the
  tissue ends: where most places within a σ of 3 µm are above the
  background, so that specks on the glass don't carry the edge out.
- Dark gaps and holes up to 50 µm wide between such places are tissue.
- A dark place that one vessel's profile closes round is a lumen, the same
  one that the vessel's table gives. It is tissue whatever its size, and is
  added when the vessels are measured. Nothing else tells a lumen from a
  tear, so without a vessel marker a wide lumen is left out.

**Why a width and not 1,000 µm²** (proposed 2026-12-27; Juanjose has yet to
say). Counted on the smoothed picture, as
drawn, a hole looks smaller than it is: on a made picture the drawing's rule
fills round holes of up to 4,000 µm² and leaves a third of one of 6,000.
A width of 50 µm fills round holes of up to about 2,000 µm², and a tear
69 µm wide stays out. At 36 µm, which is 1,000 µm² for a round hole, the
rule finds 95% of the tissue in the median core below instead of 97%, and
under 80% of it in ten cores instead of five.

**What it does** on DAPI and CD31 of a public human tissue array
(S-BIAD2132, one slide, 8 bits), with Sandhill's own programs before and
after:

- The middle 0.75 mm of 55 cores: 17% more tissue in the median core (half
  of them between 5% and 35%), up to four times as much where nuclei lie
  far apart. Eight have less, down to 21% less in a core that is tissue all
  over. The field that was found to 24% is now found to 94%.
- 52 fields of 1.5 mm with glass in them: 4% less in the median (half of
  them between 12% less and 7% more). The dim tissue is added and the
  glass, specks and whole tiles of it, is taken away: down to 64% less.
- With the marker's line kept, the CD31-positive area and the number of
  vessels stay as they were (at most 1% and 5% less). The CD31 share is 15%
  lower in the median core and down to a quarter in the worst; in the
  fields with glass it is 4% higher in the median, between 31% lower and
  2.7 times as high. Vessels per mm² move alike.
- The line that Sandhill suggests is read from the tissue, so it can move
  too (in the cores from 1.35 to 1.27 of 255, in the fields with glass not
  at all): with it the share is 9% lower in the median core, and higher in
  18 of the 55.
- Against a rough outline of the tissue (DAPI alone, smoothed by 3 µm), it
  finds 97% in the median core, before 86%.
- The edge, against the same outline, in 51 of the fields with glass: 1.7 µm
  out in the median and 8 µm in the worst tenth, before 4.5 and 22 µm. Of
  the glass more than 60 µm away, none counts in the median field and 2% or
  more in the worst tenth, before 8% and 32%.
- On made pictures with a known edge and pixels of up to 5 µm, the edge is
  0 to 5 µm out. With pixels of 20 µm it is about four pixels out.
- The same fields as 16-bit pictures (the values times 16), where the least
  rise does next to nothing: the tissue found is the same or more (99% in
  the median core), but the edge is 8 µm out in the median and 26 µm in the
  worst tenth, more than before (4.5 and 22 µm). Glass counts as before: 5%
  in the median and 29% in the worst tenth, before 8% and 32%. It goes with
  a nearly empty channel: in the 25 fields where CD31, smoothed by 10 µm,
  rises by under 2 of 255 levels, the edge is 15 µm out in the median
  (before 12), and in the other 26 it is 1.4 µm out (before 0.7).
- With αSMA as a third channel, in the 25 fields that its picture holds:
  the vessels it covers go from 23.0% to 22.1% in the 13 cores and from
  23.8% to 23.6% in the 12 fields with glass, by 3.4 points at most in one
  field (a vessel counts as covered from 20% of its ring). Its ring too is
  measured only where there is tissue.

**What it doesn't do.** Cracks narrower than 50 µm count as tissue. In a
field that is tissue all over, the background is read from its dimmest
tenth, and evenly dim tissue can be left out: in the four worst cores 56 to
72% of it is found, before 37 to 91%. At 12 or 16 bits a channel with next
to no signal still makes glass tissue where tiles are uneven, and the edge
is then further out than before. Two rules that don't depend on the bits
were tried and left: a least rise measured in the picture's own noise kept
the glass and lost dim tissue, and asking for some places above the
background without the large smoothing kept the glass too. No real picture
of 12 or 16 bits was at hand. How Image quality and Find the cells find
their tissue (`tissue_mask`) is another rule and stays as it was. Nothing in
the app changes these settings; what a person can set is which channels are
in use, the regions left out and the fields left out.

## Juanjose's answers on the phase 3 screens (2026-12-02)

Questions 532 to 548, on
`docs/design/ui/immunofluorescence/phase3-screens-page.html`; every
recommended answer, and the drawings approved as drawn:
- **Channels' Measure menu has ticks:** positive cells (whole cell or
  nucleus), positive area and vessels, with the coverage marker under
  Vessels; Channels keeps one column, as phase 2 built it (Q532).
- **Vessel and coverage markers are guessed from the marker's name:**
  CD31, CD34, vWF, podocalyxin and lectin start at Vessels; αSMA, desmin,
  NG2 and PDGFRβ as the coverage marker; each is marked Guess until
  changed or continued, as question 502 did for nuclear markers (Q533).
- **Correct All Fields the Same Way changes brightness, areas and
  vessels;** the cells and their fixes stay. Positive cells and the steps
  after it go out of date. Find Again… stays for a field whose dim corner
  lost nuclei. The built uneven-light row ("Correction comes with Positive
  areas") becomes the Correct… row (Q534).
- **The flat-field is estimated from the experiment's own fields,** with
  the lab's own pictures of a fluorescent slide offered under Change….
  BaSiCPy stays ruled out (Q535).
- **Bleed-through correction is offered but off at first:** the measured
  share is shown on the single-stained control, and the correction is
  suggested when it is above 5%. Single-stained controls get a role of
  their own in Your samples, with the channel they stain (Q536).
- **Each marker's area line is its own,** set on pixels rather than the
  cell line, from the control first; every marker used for vessels or
  coverage gets one, even when its Positive area isn't ticked (Q537).
- **A positive area shows on the image view as its edge** in the marker's
  colour, with no tint over the stain (Q538).
- **Vessels at a field's edge follow a counting frame:** pieces touching
  the top and left edges count; those touching the bottom and right edges
  are left out, and their number is shown (Q539).
- **Regions are named in Image quality,** before anything is measured:
  drawn in Sandhill (freehand, polygon or a square of exact size) or
  brought from QuPath. Every measure is given per region and for the whole
  tissue, and regions stay apart from excluded regions (Q540).
- **Regions are compared within the same samples, paired by sample;**
  groups are compared within a region only when every group has it (only
  tumour samples have a Tumour region, for example), and otherwise on the
  whole tissue (Q541).
- **QuPath's objects are measured again** with Sandhill's own lines;
  QuPath's values and classes are kept as extra columns, with a warning
  when the two disagree by more than 5% (Q542).
- **Changes made in QuPath come back as fixes** whose source is "in
  QuPath", each one undoable (Q543).
- **A large image gets display copies only for the channels in use;** the
  others are made when they are turned on (Q544).
- **A big file that isn't tiled asks first,** showing the display
  pyramid's estimated size and time; the real ones are recorded (Q545).
- **An NVIDIA card is offered in Find the cells,** on a server with a
  card, with its review, and listed in Settings (Q546).
- **Olympus `.vsi` through Bio-Formats:** fluorescence `.vsi` now, in
  phase 3; brightfield `.vsi` later (Q547).
- **A gain that follows the groups marks counts and areas too:** that
  marker's positive cells, positive area and vessels all carry the warning
  in Compare groups and the report, and are still tested (Q548). This
  replaces phases 1 and 2's line that counts and areas "are still fair",
  which passed the phase 2 hand check. It was changed on 2026-12-02 in
  section 6 (the bullet on brightness measures), section 7 (the Same
  settings across groups row), the phase 2 answers above (Q516), the
  Image quality rows drawn on `phase2-screens-page.html` and
  `screens-page.html` (each with a note under its answers); the app's
  wording follows with the phase 3 screens.

On the built phase 3 screens, Juanjose chose all four recommendations
(2026-12-02).

- **Q563.** Build the missing daemon pieces before the phase 3 hand check.
- **Q564.** Start marker names without the dye. “CD31 AF532” starts as
  “CD31”. New analyses use these names in phase 2 result columns as well,
  and the nucleus guess recognizes “FOXP3 eF570” as FOXP3.
- **Q565.** Add endomucin (EMCN) and VE-cadherin (CDH5, CD144) to the
  shared vessel guesses. Recognize VE-cadherin with or without its hyphen.
- **Q566.** Rebuild the app after the daemon pieces and their screen
  wiring are complete.
