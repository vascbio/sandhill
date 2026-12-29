# Western blot and RT-qPCR

Juanjose asked on 2026-12-08: "添加western blotting 以及realtime qpcr的分析"
(add Western blot and real-time qPCR analysis). This is the plan, with
drawings. **Status: approved on 2026-12-08** (Q1016 to Q1034, answers at
the end); phase 0, a measured trial, was done the same day, and its report
follows them. Phase 1's changed screens were drawn and approved the same
day (Q1052 to Q1056), and phase 1 was built (the last section).

Drawings, light and dark, in [`ui/western-qpcr/`](ui/western-qpcr/):
`drawings.html` (every mockup at its real size; `build.py` makes it), a
picture of each as `-light.png` and `-dark.png`, and the page for
Juanjose, [`western-qpcr-page.html`](ui/western-qpcr/western-qpcr-page.html).
The data in the mockups is made up, on a human study (LNCaP cells given
Vehicle, the androgen R1881, or R1881 with enzalutamide); the blots are
drawn, not photographed.

**Read** marks what was read on 2026-12-08, on the web or in Sandhill's
code (section 23 lists every source and says which were read in full,
which as an abstract, and which could not be opened). Numbers called
**proposals** (marks, cut-offs, defaults) are for Juanjose to approve
before the phase that uses them ships, and phase 0 tries them on public
human data first. Sizes and times not marked are **estimates**.

## Why

Two bench methods sit beside almost every sequencing experiment, and both
end in the same kind of figure: a few groups, a handful of samples in
each, one value for each sample.

- **A Western blot** shows how much of one protein each sample holds.
  Proteins are spread by size in a gel, moved onto a membrane, and found
  with an antibody; an imager photographs the bands. The darker the band,
  the more protein.
- **RT-qPCR** shows how much of one gene's RNA each sample holds. The RNA
  is copied into DNA, and a machine doubles that DNA cycle after cycle
  while watching it glow. The sooner a well glows, the more there was.

Today a person measures the bands by hand in ImageJ or in the imager's
software, copies numbers into Excel, divides by GAPDH, and tests in
Prism; for qPCR they copy Ct values into a spreadsheet that works out
2^−ΔΔCt. The usual ways this goes wrong are the ones this plan is built
against:

- **Blots:** bands measured on a picture saved for a figure (8-bit, the
  contrast already changed); bands brighter than the camera could record;
  a background taken away differently for each band, or not said at all
  (a survey of 100 papers found none that documented it [W15]); a
  housekeeping protein that changes with the treatment or has run out of
  range; values compared between blots as if they were one; every lane
  counted as a replicate; a figure with lanes joined or brightened and no
  uncropped blot to go with it.
- **qPCR:** one reference gene, never checked; primers assumed to double
  the DNA exactly each cycle; a well dropped quietly because it looked
  wrong; a blank that amplified and was ignored; "Undetermined" typed in
  as cycle 40; wells counted as replicates; the control drawn as a bar of
  exactly 1 with no spread; nothing a reviewer could check against the
  MIQE guidelines.

Sandhill's manners stay: every step shown before it runs and explained on
the person's own files, asked before anything installs, working without
an AI account, and leaving a report the person owns.

## A few words used below

- A **lane** is one sample's track down the gel. A **band** is one
  protein's mark in a lane. The **marker** (ladder) is a lane of proteins
  of known sizes, in kDa (kilodaltons, the unit of a protein's size).
- A **membrane** is what the gel's proteins were moved onto; one membrane
  can be photographed several times, once for each antibody or stain.
- **Densitometry:** turning a band's darkness into a number.
  **Background:** the membrane's own darkness, to be taken away first.
- A **loading control** shows how much protein went into each lane: one
  **housekeeping protein** (GAPDH, β-actin, tubulin) or a **total-protein
  stain** of everything in the lane. **Normalising** is dividing each
  band by its lane's loading control.
- **Saturated:** brighter than the camera can record, so the true
  brightness is lost. **Bit depth:** how many steps of brightness a
  picture holds (8-bit 256, 16-bit 65,536). The **linear range** is the
  range in which twice the protein gives twice the signal.
- A **plate** has 96 or 384 **wells**; each well holds one reaction: one
  sample with the primers for one gene.
- **Cq** (also written Ct or Cp): the cycle at which a well's glow
  crosses a line. One cycle earlier means twice as much to start with.
- A **target** is one gene's assay. A **gene of interest** is what the
  experiment asks about; a **reference gene** (often called a
  housekeeping gene) is measured to show how much RNA each sample gave.
- **Efficiency:** how close each cycle comes to doubling. 100% is exact
  doubling.
- **Technical replicates** are the same sample measured again (three
  wells; two lanes). **Biological replicates** are different samples: an
  independent culture, an animal, a person. Only these count in a test.
- **Blanks:** **NTC** (no-template control), a well with water in place
  of the sample, to catch contamination; **No-RT**, RNA that was never
  copied into DNA, to catch leftover DNA.
- A **melt curve** warms the finished wells and watches the glow fall;
  one product gives one peak.
- **MIQE:** the guidelines for publishing qPCR experiments (2009; MIQE
  2.0 in 2025).
- **Fold change:** how many times higher one group is than another.

## What exists today that this builds on

Read in the code and the decision files on 2026-12-08.

- **Guided analyses** (`crates/proto/src/guided.rs`): four kinds built
  (Bulk RNA-seq, Bulk ATAC-seq, Immunofluorescence images, Single-cell
  RNA-seq) and a fifth approved and begun (ChIP-seq, CUT&RUN or CUT&Tag).
  `.sandhill/analysis.json` records the inputs with their SHA-256 and each
  step's settings, checks, outputs and package versions; inputs are linked
  into `data/`, never copied; changing a step puts the later ones out of
  date.
- **The immunofluorescence Guide** is the nearest relative and is built
  through phase 3:
  - `sandhill-imaging`, Sandhill's own Python environment, made on
    request after a review. Its first part (the readers: tifffile,
    imagecodecs, numpy, scipy, pandas, pillow) is 192 MB to download and
    948 MB on disk on Apple silicon, made in 24 seconds (**measured**,
    `assets/quick/sandhill-imaging.json`). Bio-Formats is an on-request
    part of it (`sandhill-imaging-bioformats.json`).
  - **The image view** (`app/src/images/`): 16-bit pictures with a
    brightness range "for looking only", the raw value under the pointer,
    shapes drawn over the picture, small in the step and as a tab.
  - **Compare groups** (`assets/quick/images/compare.R`): one value per
    sample, Welch's t-test, ANOVA with Dunnett's or Tukey's comparisons,
    the paired test, the experiment as a block, Holm's adjustment, and
    plots that show every field and every sample.
  - The notes column at 30% of the step, warnings first.
- **Your samples** (groups, factors, Levels…, what one sample is),
  **Leave Out a Sample…** with a reason, and **the report** (`report.qmd`
  written from the record, placing the figures the steps saved, never
  written over once changed).
- **For the Bulk RNA-seq and ATAC-seq Guides only, so far:** Experiment
  design as a first step (suggestions with their sources, and a sheet for
  the facility); figure options (the project's colours, each figure's
  labels, text size, axes and titles); the Report's slides and scripts.
- **Group colours:** ggsci's NPG for up to ten groups since 2026-12-08,
  with Colour-blind safe as a choice.
- **Reading spreadsheets and zipped XML in the daemon:** `calamine`
  (`.xls`, `.xlsx`), `zip` and `roxmltree` are already dependencies
  (`crates/daemon/Cargo.toml`); `recognise.rs` already tells kinds of
  tables apart.
- **Not there at all:** anything about lanes, bands, plates, wells, Cq or
  reference genes; a view of a plate; a reader for any qPCR machine's
  export.

## The short answer

1. **Two Guides, one for each method,** each a kind in Start an Analysis:
   **Western blot** and **RT-qPCR**. They share parts but not steps, and
   one analysis is one experiment of one method (question 1 is how seven
   kinds fit on the page).
2. **Both run on This Mac, with no server.** RT-qPCR needs only R.
   Western blot reads its pictures in `sandhill-imaging`'s first part,
   as immunofluorescence does, and does the rest in R (question 5).
3. **RT-qPCR first,** then Western blot (question 2). It has no pictures
   and no new view beyond a plate, and gives a whole Guide two phases
   sooner.
4. **Western blot, seven steps:** Your blots, Lanes, Your samples, Bands,
   Normalise, Compare groups, Report.
   - It measures only the imager's own 16-bit pictures, sets aside
     pictures saved for a figure, and counts saturated pixels.
   - Lanes and bands are found automatically and corrected by hand; each
     band's number is its light above the background under the lane's
     profile (question 7).
   - It suggests total protein as the loading control when it is there,
     and shows why (question 8).
   - It compares blots only through the experiment, never raw (question
     9).
   - It draws the blot for a figure by the journals' rules and writes the
     uncropped blots they ask for.
5. **RT-qPCR, seven steps:** Your plates, Targets, Your samples,
   Replicates and blanks, Reference genes, Compare groups, Report.
   - It reads the exports of Applied Biosystems, Bio-Rad and Roche
     machines, RDML, and any plain table, with readers of Sandhill's own.
   - It checks the wells, the blanks and the melt curves before working
     anything out, suggests but never drops a well (question 14), and
     never invents a Cq (question 15).
   - It checks the reference genes against each other and across the
     groups.
   - It works out each sample's relative expression with each target's
     efficiency, the way MIQE 2.0 asks, and tests samples on the log
     scale. With 100% efficiency this is the familiar 2^−ΔΔCt, and the
     report says so.
   - The report carries a MIQE list filled in from the record.
6. **No new R package is needed.** The arithmetic of both is small and is
   Sandhill's own R code, checked against published answers (Livak and
   Schmittgen's worked example; the geNorm paper's data). No maintained
   R package measures blots, and the best-known ΔΔCt package left CRAN in
   2025 (section 18).
7. **Shared with the other Guides:** Your samples, Compare groups, the
   notes column, the report with its slides and scripts, the project's
   colours and the figures' options, and, in the last phase, Experiment
   design: a loading order for the gel and a layout for the plate, which
   the analysis then reads back (section 17).
8. **Six phases.** Phase 0 has no screen: it tries the readers and the
   measures on public human files and reports. Then two phases for
   RT-qPCR, two for Western blot, one for Experiment design and what was
   left. Each ends with Juanjose opening public human data against gates
   written here (section 19).

## 1. Two Guides, and where they sit in Start an Analysis

**Why not one "bench assays" Guide.** The two methods share a sentence
("a few groups, one value per sample") and nothing before it: one starts
from pictures, lanes and bands, the other from plates, wells and cycles.
A single Guide would be two Guides behind one name, with a first step
that asks which. ChIP-seq, CUT&RUN and CUT&Tag are one Guide because
their steps are the same; these aren't. A lab that measured the same
samples both ways makes two analyses with the same sample names; putting
RNA and protein side by side in one figure is left for later (section
22).

**The page is full.** "What kind of data?" shows five rows once ChIP-seq,
CUT&RUN or CUT&Tag is in, which is what Welcome's window holds without
scrolling (`chip-cut-plan.md`, question Q973). Two more make seven.

- **A (recommended): two short lists.** Two pills above the rows:
  **Sequencing** (Bulk RNA-seq, Single-cell RNA-seq, Bulk ATAC-seq,
  ChIP-seq, CUT&RUN or CUT&Tag) and **Images, blots and qPCR**
  (Immunofluorescence images, Western blot, RT-qPCR). Drawing
  `start-groups`. The page opens on Sequencing, or on the pill last
  used.
  - Why: four rows and three, both inside the window; the three kinds
    that start from a bench instrument sit together; room for brightfield
    DAB and H&E later (the image plan's phases 4 and 5) without another
    change.
  - Costs: the bench kinds are one click away when the page opens on
    Sequencing. The second pill names all three so that none is hidden
    behind a vague word.
- **B: one list of seven.** Drawing `start-seven`. No pill. Costs: the
  list no longer fits; RT-qPCR and Back are under the fold.
- **C: one row, "Western blot or RT-qPCR", then a page that asks
  which,** as ChIP-seq, CUT&RUN or CUT&Tag does. Six rows. Costs: an
  extra page between two things that share nothing, and still one row too
  many.

The page before it, "What do you have?", says "Files from sequencing or a
microscope" under "Data from my own experiment" (question 480); it
becomes "Files from sequencing, a microscope, a gel imager or a qPCR
machine". Set-up then asks for the folder, as the image Guide's does.

**In the code:** two kinds, `WesternBlot` and `Rtqpcr`, each with its own
steps; Your samples, Compare groups and Report are the shared step ids.

## 2. Where they run

**On the device that holds the files,** as every Guide. For these two
that is nearly always This Mac: a blot is 2 to 25 MB, a plate's export
under 10 MB, and nothing takes more than seconds (**estimates**). A
connected server works the same way when the files are kept there. There
is no pipeline, no reference and no job that outlives the app.

- **RT-qPCR** needs R on that device, as Bulk RNA-seq from a count table
  does, and the packages the Guides already ask for (section 18). The
  daemon reads the exports itself.
- **Western blot** needs R, and `sandhill-imaging`'s first part to read
  the pictures and find the lanes and bands (question 5). A person who
  has used the image Guide has it already; otherwise its review is shown
  in Your blots once the files are found, before any is read, as Your
  images shows it (question 485).

**Question 5's choices,** since 948 MB is a lot for a few TIFFs:

- **A (recommended): `sandhill-imaging`'s first part, and the image
  view.** What is built is used again: the readers (tifffile opens every
  TIFF in section 3's table, LI-COR's floating-point channels and the
  square-root `.gel` included), the 16-bit view with its looking-only
  brightness, the shapes over a picture, Check and Repair. Costs: 192 MB
  to fetch and 948 MB on disk the first time, for people who never used
  the image Guide; the measuring is in Python, so the Report's R scripts
  start from the table of bands, not from the pictures.
- **B: R alone.** The pictures are read with the small `tiff` package and
  measured in Sandhill's own R. Nothing big to install; the whole
  analysis is one R script. Costs: a second way of reading and showing
  16-bit pictures to build and keep (a view of its own, since today's
  preview likely shows 12-bit pictures nearly black: the image plan's
  estimate); `tiff` reads plain 8- and
  16-bit TIFFs, and whether it reads LI-COR's and the `.gel` kind isn't
  known (not tried).
- **C: in the daemon itself,** in Rust. Nothing to install at all.
  Costs: the most new code, the fewest formats.

Phase 0 reads the public blots with tifffile and with R's `tiff` in a
test home and says whether they give the same numbers, so B stays open
if A's size turns out to bother people.

## 3. Western blot: the pictures

### What a person brings

One folder for one experiment: the pictures an imager took of one or more
membranes. Typically one membrane, 10 to 15 lanes, two to four pictures:
the protein of interest, perhaps a second protein, and a loading control
(one housekeeping protein, a total-protein stain, or both). Three to five
biological replicates, either side by side on one gel or one gel for each
experiment.

### What each imager saves, and what Sandhill reads

| Imager and software | Its own file | What to bring into Sandhill | Read with |
|---|---|---|---|
| Bio-Rad ChemiDoc, Image Lab | `.scn` (`.sscn`) | **Export for Analysis**: "exports the raw data only as a 16-bit .tif file", one file for each channel, its application's name added to the file name [W1] | tifffile |
| LI-COR Odyssey, Image Studio, Empiria Studio | acquisition folders in a zip | the TIFFs in the zip export, or the OME-TIFF that Image Studio 6 writes with every channel in one file [W2, W3] | tifffile |
| Azure imagers | TIFF or JPEG | the TIFF: "Adjusting these settings will not affect the raw data when saved as a .tiff file" [W4] | tifffile |
| Thermo iBright | `.g2i` | **Analysis** export as TIFF: "16-bit raw image files… no image adjustments" [W5] | tifffile |
| Cytiva Amersham ImageQuant 800 | a 16-bit TIF and a JPEG for each capture | the TIF; the JPEG holds the on-screen contrast and is set aside [W6, W7] | tifffile |
| Cytiva Typhoon and older scanners | `.gel` | the `.gel` itself: its values are stored as square roots, which tifffile undoes ("Molecular Dynamics GEL") [W7, W8] | tifffile |
| Film, scanned on a flatbed | TIFF from the scanner | an uncompressed grey TIFF, 16-bit when the scanner offers it | tifffile |

**Read** on 2026-12-08 in each maker's manual or help page. Two things were
not found: the bit depth of Azure's TIFF, and whether ImageQuant 800 saves
the marker's white-light picture as its own file. Phase 0 settles both on
real files. Nothing was found for Syngene's or Analytik Jena's exports
beyond "TIFF, JPEG or BMP".

**Not read, and what the step says instead.**
- **Bio-Rad `.scn` and `.1sc`.** Only Bio-Formats opens them, under the
  GPL, in Java [W9]. No permissive reader was found (tifffile's "SCN" is
  Leica's). The file is set aside with one line: "Image Lab's own file.
  In Image Lab choose File, Export, Export for Analysis, and add the
  .tif files it writes." LI-COR also uses `.scn` for another format, so
  the line is chosen by what is inside the file. Bio-Formats is already
  an on-request part of `sandhill-imaging` (question 472); reading `.scn`
  through it is question 6's choice B.
- **iBright `.g2i`, Syngene `.sgd`:** no open reader. Set aside with how
  to export a TIFF.
- **Pictures saved for a figure** (below).

### Pictures saved for a figure

Every imager also writes a picture for slides and figures: Image Lab's
Export for Publication ("a displayed image", with the lanes and notes
drawn on it, or an 8-bit TIFF), iBright's "24-bit RGB image files as they
appear on the instrument with any image adjustments", LI-COR's TIFF, PNG
or JPEG "at 150, 300, or 600 dots per inch" [W1, W5, W3]. Their brightness
was changed when they were saved. Cytiva says of its own: "these files
should not be used for further analysis" [W7]; the Journal of Biological
Chemistry: "A loss of tonal range is a loss of data" [W10].

Sandhill tells them by what the file is: colour (three values a pixel),
JPEG or PNG, 8 bits when the same blot's 16-bit picture is in the folder,
or drawings baked into the pixels.
- **When the imager's own picture of the same blot is there,** the
  display copy is set aside with its reason, as the drawing shows.
- **When it is the only picture** (an old imager, a figure from a
  colleague), it can be measured only after the person ticks "This is
  the only picture I have." A warning then stays on every number, in
  Compare groups and in the report: "Measured on a picture saved for
  display. Its brightness was changed, so these numbers are rough."
- **A grey 8-bit TIFF from a film scanner** is that blot's original and
  is read as it is, with a note that film runs out of range quickly:
  "quantitative analysis is virtually impossible" with film at high
  signal, in Janes's words [W11].

### What Your blots checks

Drawn in `blots`. For each picture: the format, the pixels, the real bit
depth and the brightest pixel.

- **Saturation.** Pixels on the top value: 65,535 for 16 bits, 4,095 for a
  12-bit camera stored in 16, 255 for 8. LI-COR stores its fluorescent and
  luminescent channels as 16-bit floating point, where older versions
  wrote values above 65,504 as infinity [W2]; both count. Imagers show
  these pixels in red or pink on their own screens [W1, W4, W6]; the
  exported TIFF carries no such mark, so Sandhill counts them. A picture
  with saturated pixels gets a warning here; whether they sit in a band is
  checked in Bands, where it matters.
- **Dim pictures.** The brightest pixel under about 2,000 of 65,535
  (**proposal**): a note that the bands are close to the noise.
- **Which pictures share a membrane.** Pictures of the same size from one
  multichannel capture share their lanes. A membrane imaged again after
  another antibody (moved in between) is the same membrane with its own
  lanes, matched lane for lane. Pictures of another gel are another
  membrane. Guessed from the names, sizes and times; confirmed in the
  table.
- **What each picture shows:** the protein, guessed from the file name
  and marked Guess, and what it is for: Protein of interest; Loading
  control, one protein; Loading control, total protein; Marker picture
  (the white-light picture of the ladder that some imagers take); Not
  used.
- **Bright bands or dark bands.** Chemiluminescence and fluorescence give
  bright bands on a dark ground; film and colour stains give dark bands on
  a light one. Sandhill works out which from the picture (the ground is
  what most pixels are) and measures signal as "away from the ground"
  either way. On screen every blot is shown with dark bands on light, as
  papers print them, with "As the imager saved them" one click away
  (question 10).
- **Several exposures of one blot:** the longest one without a saturated
  pixel in a band is suggested; the others are kept, not measured.
- **Antibodies,** optional: the maker, catalogue number, lot, RRID and
  dilution, for the methods. Journals ask: "catalog, lot and RRID numbers
  where appropriate" [W10].

The step stops only when no picture can be read. It writes
`results/blots/pictures.tsv` (file, SHA-256, membrane, what it shows,
sizes, bit depth, brightest pixel, saturated pixels).

## 4. Western blot: lanes

Drawn in `lanes`.

### Finding them

- **On which picture.** The total-protein picture when there is one,
  since every lane shows in it from top to bottom; else all the
  membrane's pictures added together.
- **How.** The picture is added up down its columns, which gives one curve
  across the membrane: a hill for each lane, a dip between lanes. Lanes
  are the hills; their edges are the dips. A gel that ran at a slant is
  found by comparing the top third of the picture with the bottom third,
  and the lanes lean with it.
- **When it fails.** Automatic lane finding is the weak part of every
  tool: one lab reported that Image Lab's own satisfied them "about 50%
  of the time" [W12]. So the hand route is a first choice, not a
  fallback: "How many lanes?" with the usual well counts (10, 12, 15 and
  17 for small gels, 20 and 26 for wide ones [W13]) places that many even
  lanes between two dragged ends; each edge can then be moved.
- **By hand, always:** drag an edge, Add a Lane, remove one, Straighten…
  (turns the picture; the methods say by how much).

### What each lane holds

Under the picture, a column for each lane: **Holds** (Sample, Marker,
Empty, Not used), the **Sample** name, and the group and experiment
guessed from the name, to be confirmed in Your samples.

- **Paste the Loading Order…** takes one name per lane from a
  spreadsheet or a notebook. An analysis that began in Experiment design
  (section 17) already has it.
- **The marker.** Lane 1 is guessed to be the marker when its bands are
  sharp and evenly spread with no smear. Its sizes are typed in or picked
  from a short list of common ladders, and give every band its size in
  kDa. When the marker shows only in the white-light picture, it is read
  from that one.
- **The same sample in two lanes,** or on two blots, has one name: its
  lanes are averaged before anything is compared (section 7).
- **Not used** lanes stay on the uncropped picture marked with an X, as
  PLOS ONE asks [W14].
- **A dilution series,** when one was loaded (the same sample at 1, ½,
  ¼…): marked here, used in Normalise to find the range in which signal
  follows the amount loaded.

The same lanes serve every picture of the membrane. The step writes
`results/blots/lanes.tsv`.

## 5. Western blot: bands and their numbers

Drawn in `bands`.

### Finding a band

The person clicks the band in one lane, or types its size when there is a
marker. Sandhill reads each lane's **profile** (its brightness from the
top of the picture to the bottom, averaged across the middle four fifths
of the lane's width) and takes the peak nearest that height in every
lane. The band's box runs from the dip above the peak to the dip below
it. A second band in the same picture is another click.

### The number

A band's number is its **volume**: its brightness above the background,
added up over the box. The same definition every tool uses under other
names ("Adjusted Volume" in Image Lab [W1]).

### The background (question 7)

Where the background is taken from changes the answer more than anything
else in densitometry. Gassmann and colleagues found that different
procedures on one blot gave p-values from 0.000013 to 0.76, and that none
of 100 papers they read said which they had used [W15].

| Way | How it works | Used by | Weakness |
|---|---|---|---|
| **Under the lane's profile** | a ball rolled along under the lane's profile draws the baseline; the band is what stands above it | ImageJ's gel tool with a drawn baseline, IOCBIO Gel [W16, W17] | the ball's size matters: too small eats the band [W12] |
| **Around each box** | the median of a thin border above and below the box | LI-COR ("Median… to reduce the impact of outlier pixel intensities") and Image Lab's local background [W18, W1] | a neighbour band or a smear in the border lifts it |
| **One patch for the whole blot** | a box drawn on an empty part | Image Lab's global background [W1] | ignores a ground that changes across the membrane |
| **Rolling ball over the whole picture** | ImageJ's Subtract Background | much hand-made analysis | "such as found in ImageJ should be avoided" [W12]; never offered |

**Recommended default: under the lane's profile,** with the ball's
radius set from the bands themselves (twice the tallest box, shown in
pixels and in the methods), and **Around each box** as the other choice
under Change…. Reasons: it follows a ground that changes down the lane,
it needs nothing drawn, and the profile shows the person exactly what was
taken away, which no box can. Phase 0 runs both on the public blots
against their authors' numbers before the default is fixed.

### Total protein

The whole lane, from the top marker to the bottom one (ends that can be
dragged, the same for every lane), above the ground measured in the gaps
between lanes and in empty lanes.

### Checks, in the notes

- **A saturated pixel inside a band:** its number is too low, and
  saturation "can substantially underestimate" a change [W11]. The band is
  marked, kept out of tests unless the person chooses Test Anyway, and
  Normalise is told when it is a loading control.
- **A faint band:** under three times its background's noise
  (**proposal**).
- **Two peaks where one was asked for,** a band at the picture's edge, a
  band wider than its lane, a box much wider or narrower than the others.
- **By hand:** drag a box or its edges on the profile; Add a Band; Find
  the Bands Again. Every hand fix is kept in the record and listed in the
  report, as the image Guide's fixes are.

The step writes `results/blots/bands.tsv`: one row for each lane and
band, with the volume, the raw sum, the background, the pixels, the size
in kDa, the saturated pixels and whether it was fixed by hand.

### Why not a trained model

GelGenie (2025) finds bands with a neural network and is open (code
Apache-2.0), but it was trained on DNA gels (438 of its 524 training
pictures are agarose gels) and its paper doesn't mention Western blots;
its model's licence could not be read [W19]. Blots also differ from gels
in what matters here: the bands are known to sit in lanes at one height.
So Sandhill uses lane profiles, which a person can check by eye. A model
can be looked at again when one is trained on blots under a licence that
fits.

## 6. Western blot: evening out the loading

Drawn in `normalise`.

### One protein or the whole lane

A loading control answers "how much protein went into this lane?". There
are two kinds.

- **One housekeeping protein** (GAPDH, β-actin, tubulin), found with its
  own antibody. Long the habit. Its troubles, each **read** as the paper's
  abstract or text on 2026-12-08:
  - it can change with the treatment or the state of the cells: β-actin
    fell by 19% in one disease model [W20]; confluence changes tubulin
    and GAPDH [W21];
  - it is so abundant that its band runs out of range at loads far below
    what the protein of interest needs: GAPDH plateaus "above 0.5 μg of
    HeLa lysate" [W22]; housekeeping proteins "fail to show loading
    differences above small loading amounts of 0.5-10 μg" [W23]; at
    higher loads β-actin antibodies "failed to distinguish differences"
    [W24].
- **Total protein:** a stain of everything on the membrane (Ponceau S,
  Stain-Free, Revert, Coomassie). Stain-Free was "superior to β-actin"
  [W25] and more reliable than GAPDH for a 20% change [W26]; Revert had a
  wider linear range than tubulin, actin or GAPDH [W27].
- **Total protein is not magic.** In one group's heart samples both
  stains were linear only between 40 and 60 μg [W12], and Janes holds
  that "Ponceau S cannot be used for relative protein quantification" and
  suggests several loading controls together [W11].
- **Journals.** The Journal of Biological Chemistry: "Normalize signal
  intensity to total protein loading (assessed by staining membranes for
  total protein) whenever possible", and "“House-keeping” proteins should
  not be used for normalization without evidence that the experimental
  manipulations do not affect expression" [W10]. Nature: "Loading controls
  (e.g. GAPDH, actin) must be run on the same blot" [W28].

**Recommended (question 8):** total protein when its picture is in the
folder and passes the checks; else the housekeeping protein, with the
checks below shown beside it. Either can be chosen. A modified protein
(phospho-AKT) is divided by the same protein's total (AKT), as JBC asks:
"Antibodies that recognize post-translationally modified proteins should
be normalized to total levels of the target protein" [W10].

### What Normalise checks

- **Even loading:** the loading control across lanes. A lane with less
  than half or more than twice the average is a warning, since dividing
  only helps while the bands stay in range (**proposal**).
- **Does the loading control follow the groups?** When its lanes differ
  between groups by more than 20% (**proposal**), a strong warning for a
  housekeeping protein ("GAPDH is 1.4 times higher in the treated lanes:
  either they were loaded more, or GAPDH answers to the treatment"), with
  total protein suggested when it is there to tell the two apart.
- **Housekeeping against total protein,** when both are there: the second
  figure of the drawing. Lanes where the housekeeping band stops rising
  while total protein goes on are named.
- **Saturated loading-control bands** (from Bands): that control is not
  suggested.
- **The linear range,** when a dilution series was loaded: signal against
  amount for each antibody, the range in which they keep step, and a
  warning for any band outside it. JBC asks authors to record "whether
  signal intensity was linear with antigen loading" [W10]; Butler and
  colleagues show how wrong the numbers go without it [W29]. Without a
  series the report says the range wasn't measured. No fixed "safe load"
  is offered, since the published numbers run from 0.5 to 50 μg depending
  on the protein and the antibody [W11, W22, W30].

It writes `results/blots/normalised.tsv`.

## 7. Western blot: replicates, several blots, and the tests

**The unit is the sample:** one independent experiment (cells grown and
treated on another day), one animal or one person. Lanes are not
replicates. EMBO's words: "the number (n) of independent experiments
underlying each data point (not replicate measures of one sample)" [W31].
The same sample loaded twice is averaged first. This is the image Guide's
rule (question 469) and single-cell's.

**On a log scale.** Blot noise is "multiplicative and log-normally
distributed" [W32], so values are compared as log2, and a result is said
as a fold change with its interval.

**Tests,** the image Guide's Compare groups as built
(`assets/quick/images/compare.R`): Welch's t-test for two groups; ANOVA
then each group against the reference (Dunnett's) for more; the paired
t-test or ANOVA with the experiment as a block when the experiments are
matched; Holm's adjustment across proteins. With 2 samples in a group the
test runs with a caution; with 1 it doesn't.

### More than one blot (question 9)

Brightness can't be compared between blots: transfer, antibody and
exposure differ each time. Nature: "Quantitative comparisons between
samples on different gels/blots are strongly discouraged" [W28]. Yet the
commonest design is one blot for each experiment, each holding every
group. Three ways are in use; Degasperi and colleagues compared them and
recommend none outright [W33]:

| Way | What it does | Cost |
|---|---|---|
| **Fixed point** | divide every lane of a blot by that blot's control lane, so control is 1 on every blot | control then "assumes value 1 with probability 1": it has no spread, and its noise is pushed into every other group [W33]. The right test becomes a one-sample test of the log ratios against 0 [W34] |
| **By the blot's own average** | divide every lane by the average of that blot's lanes ("by sum") | every blot must hold the same samples; each value then leans a little on the others |
| **The experiment as a block** | leave the values as they are on the log scale and let the test take out each blot's own level | needs every compared group on every blot |

**Recommended:** the experiment as a block, which is the paired t-test
for two groups and blocked ANOVA for more, and the image Guide already has
both (question 515). It uses no arbitrary lane as its yardstick. For
looking at, the plot shows each experiment's values divided by that
blot's own average (the second way), so the three blots sit on one
scale and control keeps its spread. Fixed point stays a choice under
Change…, with the one-sample test and one line saying why control has no
error bar. A group missing from a blot can't be compared through that
blot unless both blots carry a shared reference lane; the step says so.

## 8. Western blot: the figures

Drawn in `western-figure`.

- **The blot for a figure.** One strip for each protein, cut from its
  picture: the treatments or groups over the lanes, the protein's name at
  the left, sizes in kDa at the right.
  - **Cropping** keeps room above and below the band: "Figure panels
    should include some background area above and below bands" (PLOS ONE
    [W14]); "Cropped gels in the paper must retain all important bands"
    (Nature [W28]). A taller cut that takes in a marker above and below
    the band is one tick, for the journals that ask for it ("positions of
    molecular weight markers above and below the band(s) of interest",
    JBC [W10]).
  - **Brightness:** one linear range for a whole strip, never for a lane;
    no gamma. The range is written into the methods. "Adjusting the
    intensity of a single band in a blot constitutes a violation" [W35];
    changes are acceptable "if they are applied to every pixel in the
    image" [W10]. Sandhill offers nothing else.
  - **Lanes left out or moved:** allowed, and then a dividing line is
    drawn between lanes that didn't sit side by side on the gel, and the
    legend's sentence says so. Nature: vertical splices "must be clearly
    marked with separation or a line" [W28]. The person can't take the
    line away. Strips from different gels are never joined in one strip:
    "Splicing between different blots or gels is not allowed" [W10].
  - Saved as TIFF, PNG or PDF at the picture's own resolution.
- **Each protein by group:** every sample a dot, the mean a line, its 95%
  interval a bar, on a doubling scale, in the project's colours (NPG for
  up to ten groups since 2026-12-08). EMBO asks for the individual points
  when n is under 5 [W31]. Bars with their error are a choice in the
  figure's options (question 16).
- **The uncropped blots.** Every journal read asks for them: Nature
  ("unprocessed original images of gels and western blots… published in
  the Supplementary Information" [W28]), PLOS ONE ("original, uncropped
  and minimally adjusted images", in one PDF named `S1_raw_images`, with
  the markers shown and unused lanes marked X [W14]), JCB ("fully
  uncropped and unprocessed images", the cropping "marked (with a box)"
  [W36]), eLife (the raw files, and "the uncropped gels or blots with the
  relevant bands clearly labelled" [W37]), EMBO (source data at revision
  [W31]). Sandhill writes, for each figure, one PDF with every whole
  picture, its lanes numbered and named, the marker's sizes, and the cuts
  drawn as boxes; and beside it a list of the original files with their
  SHA-256. Science's and Cell Press's pages could not be opened on
  2026-12-08 and are not quoted.

## 9. Western blot: the report

As in the other Guides, written from the record and never written over
once changed:

- **Methods:** the imager and its settings where the file carries them;
  the bit depth; how the lanes and bands were found and which were fixed
  by hand; the background and its setting; the loading control and why;
  the linear range, or that it wasn't measured; the antibodies; what one
  sample is and how many; the tests; the display range of every strip;
  Sandhill's and the packages' versions.
- **The figures and tables,** placed as the steps saved them
  (`report-slides-plan.md`), the per-sample table also laid out for
  Prism.
- **The uncropped blots.**
- **What journals ask, and where it is:** a short table that ticks each
  rule above against this analysis ("Loading control on the same blot:
  yes, GAPDH and total protein, membrane 1").

## 10. RT-qPCR: the plates

### What a person brings

One folder for one experiment: the files a real-time PCR machine exported,
one for each plate. Typically one to four 96-well plates (384 wells in
bigger labs), 6 to 24 samples in two to four groups, two to six genes of
interest, one to three reference genes, each sample in three wells for
each gene, and a few blank wells.

### What each machine exports, and what Sandhill reads

Sandhill reads the **export**, not the machine's own run file. The run
files (`.eds`, `.pcrd`, `.ixo`) have no public description; what could be
found about their insides came from file-type sites and is not relied on.

| Machine and software | Bring into Sandhill | What it holds (**read** in the maker's guide) |
|---|---|---|
| Applied Biosystems QuantStudio 1, 3 and 5 (Design & Analysis 1.x), and the 7500, StepOne and ViiA 7 that share its layout | the export as `.xlsx`, `.xls` or `.txt` | header lines `* name = value`; a Results table with `Well`, `Well Position`, `Sample Name`, `Target Name`, `Task` (UNKNOWN, NTC, STANDARD), `CT`, `Ct Mean`, `Ct SD`, the threshold and baseline, `Tm1`… and a true/false column for each of the machine's flags; amplification and melt tables when they were ticked [P1, P2] |
| QuantStudio 6 and 7 Pro (Design & Analysis 2.x) | the same three kinds | a different layout: `# name: value`; `Well`, `Well Position`, `Omit`, `Sample`, `Target`, `Task`, `Amp Status`, `Cq`, `Cq Confidence`, `Tm1`…; melt and amplification tables [P3] |
| Bio-Rad CFX (CFX Maestro, CFX Manager) | the Cq results as `.csv`, `.xlsx` or `.txt`, with the melt and amplification files beside it when wanted | `Well`, `Fluor`, `Target`, `Content` (Unkn, Std, NTC, NRT, Pos, Neg), `Sample`, `Biological Set Name`, `Cq`… [P4]. Its Custom Export lets a person rename columns, so the names can't be trusted blindly |
| Roche LightCycler 480 | the Cp table saved as text | two lines, then `Include`, `Color`, `Pos`, `Name`, `Cp`, `Concentration`, `Standard`, `Status` [P5]. It has no target column: the target is set on the plate in Sandhill |
| Any machine that writes **RDML** (CFX, QuantStudio, StepOne, LightCycler 96, Rotor-Gene Q, AriaMx) | the `.rdml` file | the open format for qPCR data: a zipped XML with samples, targets, Cq and the raw curves, version 1.3 since 2022 [P6]. Makers fill it in differently, and Thermo writes it for three kinds of experiment only [P3, P7] |
| Anything else | a table: `.csv`, `.tsv` or `.xlsx` | Sandhill asks which column is the well, the sample, the target and the Cq, as Explore a Table asks for columns |

- **The Cq column has many names:** `CT`, `Ct`, `Cq`, `Cp`, `Crt`, and in
  some QuantStudio files a "т" that is not a Latin T [P8]. MIQE's word is
  **Cq** ("quantification cycle, previously known as the threshold cycle
  (Ct), crossing point (Cp)" [P9]); Sandhill says Cq everywhere and the
  first mention explains it.
- **No Cq** is written "Undetermined" (QuantStudio), `N/A` or `NaN`, an
  empty cell, or `-1.0`. All are read as "no Cq", never as a number.
- **Decimal commas** occur: the machine's software follows the computer's
  settings [P2].
- **Wells the person omitted on the machine** (`Omit`) arrive left out,
  with the reason "omitted on the machine", and can be brought back.
- **The Cq is the machine's** (question 11): Sandhill uses the number
  the machine worked out and says in the methods how and with which
  threshold. The curves, when the export has them, are shown and used
  for the melt check only.
- **The machine's own flags** (too wide a spread, no amplification, a
  blank that amplified, two melt peaks [P10]) are shown beside Sandhill's
  checks; they don't replace them.
- **Not read:** `.eds`, `.pcrd`, `.ixo`, `.lc96p`, `.rex`, `.amxd`. Each
  is set aside with one line on how to export from that machine's
  software.

The readers are Sandhill's own code in the daemon (section 18). Exactly
what real files look like is phase 0's first job, since the guides
disagree with real files in small ways (allotropy, an open parser kept by
Benchling, was read for those [P8]).

### The plate on screen

Drawn in `plates`. The files, then each plate as its grid: every well
with its sample and its Cq, coloured by target, by sample or by group;
blanks dashed; empty wells empty. Selecting wells shows what they hold
and lets the person change the sample, the target and what the well is
(Sample, NTC, No-RT, Standard with its amount, Calibrator, Not used).
The Cq itself can't be edited.

- **No names in the file** is common (many people never fill in the
  plate on the machine): select wells and type, or **Paste a Layout…**
  from a spreadsheet, 8 rows of 12 or 16 of 24. An analysis that began in
  Experiment design already has its layout (section 17).
- **The same sample spelled two ways** across plates ("R1881-2",
  "R1881_2") is read as one and flagged for a look, as drawn.
- **Checked here:** every sample has the same number of wells for each
  target; each target has blanks; and how targets are spread over plates
  (below).

**Several plates.** The safest design puts every sample of one gene on
one plate ("as many samples as possible are analyzed in the same run"
[P11]), because differences between plates then never fall between the
samples being compared. Sandhill says which design it sees. A gene split
over plates needs samples that are on both plates to tie them together
(calibrators); Hellemans and colleagues advise more than one [P11].
Without them the step warns; with plates that follow the groups it
warns strongly. Calibrating between plates comes in phase 2.

It writes `results/qpcr/wells.tsv` (plate, well, sample, target, what it
holds, Cq, the machine's flags, left out and why).

## 11. RT-qPCR: targets and efficiency

The 2026-12-29 decision in `docs/decisions/window.md` (Q1671–Q1673)
limits automatic use to 90–110% and R² ≥ 0.99 and keeps a warning on
old results until the comparison runs again.

A **target** is one gene's assay. The step lists the targets found and
asks two things.

**Gene of interest or reference gene.** Guessed from the name against
the reference genes in common use (the ten of the geNorm paper: ACTB,
B2M, GAPDH, HMBS, HPRT1, RPL13A, SDHA, TBP, UBC, YWHAZ [P12]; and 18S,
PPIA, GUSB, RPLP0, PGK1), marked Guess until confirmed.

**Efficiency:** how close each cycle comes to doubling the DNA. 100%
means exactly doubling. Three choices for each target (question 12):
- **100%,** when nothing was measured. It is what most labs assume, and
  it is what the common 2^−ΔΔCt sum assumes. MIQE 2.0 says plainly that
  "assuming a 100% PCR efficiency introduces a Cq-dependent bias" [P13],
  so the step warns, and the warning stays on the results and in the
  report.
- **From my standards,** when the plate carries a dilution series (wells
  marked Standard with their amounts): Sandhill fits Cq against the log
  of the amount and reports the slope, the efficiency (100 × (10^(−1/slope)
  − 1)) with its interval, and R². Shown beside the maker's guidance: a
  slope near −3.3 is 100%; "An R2 value > 0.99 is desirable"; standards
  over "5 to 6 logs" [P2]; three wells for each step [P13].
- **Typed in,** when the primers were tested another day or came with a
  number, with a line for where it came from.

The often-quoted "90 to 110% is acceptable" could not be traced to a
source read on 2026-12-08, so Sandhill shows the number and its interval
and draws no pass line (**proposal**: a note outside 90 to 110%).

## 12. RT-qPCR: replicates and blanks

Drawn in `replicates`. Everything here runs before any gene is compared.
The marks are **proposals** and settings; where a maker's default could
not be read, that is said.

| Check | How | Mark | What Sandhill offers |
|---|---|---|---|
| A sample's wells agree | the spread (SD) of the wells of one sample and target | above 0.3 cycles | lists them. The makers' own limits (0.2, 0.3 and 0.5 are all quoted) could not be confirmed, so this one is a setting |
| One well is the odd one out | of three wells, one is more than 0.5 cycles from the middle one while the other two agree within 0.3 | — | **suggests** leaving that well out; the person ticks it and the reason is kept (question 14). Thermo's software drops such wells itself by "a modified Grubb's test" [P10]; MIQE asks that the method "must be specified" [P9] |
| Two wells that disagree | a sample with two wells more than 0.5 apart | — | says it can't tell which is right; the sample keeps both, with a warning |
| Late wells | Cq above 35 | a note | "A Ct value > 8 and < 35 is desirable" [P2]; near 35 the number of starting copies is so small that spreads widen [P13] |
| Wells with no Cq | a sample well without a Cq | any | left out and counted, never given a made-up cycle (question 15). A target with no Cq in any well of a sample is "not detected" in that sample |
| Blanks without sample (NTC) | the blank's Cq against the samples' | within 5 cycles of the latest sample | a strong warning on that target, carried to the results. MIQE 2.0: a sample counts as positive "only if its Cq precedes that of the negative control by at least 5 cycles" [P13]. A later blank is a note; no Cq is a pass |
| Blanks without the RNA-to-DNA step (No-RT) | the same | the same | the same warning, worded for DNA left in the RNA. Having none is not a warning: MIQE 2.0 calls it "desirable, but no longer essential" [P13] |
| One product (melt curve) | when the file has melt data: one peak in each well, at the target's usual temperature | a second peak; a peak more than 1 °C from the target's median | names the wells and shows their curves. The 1 °C is web LinRegPCR's default [P14]. The note says what MIQE 2.0 says: one peak "does not guarantee identification of the intended amplicon" [P13] |
| The machine's flags | from the file | any | shown beside the well |

**Leave Out a Well…** always asks for a reason, as Leave Out a Sample…
does, and the report lists every well left out.

## 13. RT-qPCR: reference genes

Drawn in `reference-genes`. A reference gene stands for "how much RNA
went in", so it must not answer to the treatment. MIQE has said so since
2009: "Normalization against a single reference gene is not acceptable
unless the investigators present clear evidence… that confirms its
invariant expression under the experimental conditions" [P9]; MIQE 2.0
asks to "justify the selection and number of reference genes" by
"demonstrating the stability of their expression levels" [P13]. With one
unchecked gene the error was "up to 3.0- and 6.4-fold in 25% and 10% of
the cases" in the geNorm paper [P12].

What the step shows and checks:

- **Each reference gene's Cq in every sample, by group.** A group that
  sits higher in every reference gene only had less RNA, which is what
  the genes are there to correct.
- **Each one against the others.** For each reference gene, how far it
  moves between the groups when measured against the other reference
  genes. A gene that moves alone by more than 0.5 cycles (1.4-fold;
  **proposal**) is flagged: it answers to the treatment. This is the
  check that tells "less RNA" from "this gene changed", and it is
  Sandhill's own wording of what geNorm does.
- **geNorm's stability, M,** with three or more: for each gene, how much
  its ratio to each other gene varies across the samples, averaged
  [P12]. Under 0.5 is usual for steady genes in alike samples, up to 1
  across unlike tissues [P11].
- **Would one more help?** geNorm's V: how much the average changes when
  the next gene is added; under 0.15, "the inclusion of an additional
  control gene is not required" [P12].
- **With two reference genes:** the spread of their difference across
  samples, and the check against each other.
- **With one:** nothing can be checked against anything. Sandhill goes
  on, shows that gene's Cq by group so a shift can at least be seen, and
  carries a warning into Compare groups and the report (question 13).

The reference genes ticked are used together, as the average of their
Cq values weighted by efficiency, which is the geometric mean of their
amounts [P12, P13]. NormFinder, which also weighs the groups [P15],
is left for later.

## 14. RT-qPCR: relative expression and the tests

Drawn in `fold-change`.

### One number for each sample and target

1. A sample's wells are averaged for each target (after the wells left
   out).
2. Each average is weighted by the target's efficiency: Cq × log2(E),
   where E is 2 at 100%. This puts every target on the same scale of
   doublings (the "common base" way of Ganger and colleagues, and the
   heart of qBase [P16, P11]).
3. The sample's reference genes are averaged on that scale, and the
   target's value is taken from it. The result is the target's
   **relative expression** in that sample, on a log2 scale.

At 100% efficiency with one reference gene, step 3's number is the
familiar −ΔCt, and a difference between groups is 2^−ΔΔCt [P17]. The
report says so for readers who know those names. Sandhill doesn't lead
with them, because MIQE 2.0 does not: "we strongly recommend against
relying on the ΔΔCq approach in quantitative analysis", since as usually
done, "by averaging Cq values within experimental groups, the ΔΔCq
approach obscures biological variation" [P13]. What MIQE 2.0 asks for
instead is what the three steps do: efficiency-corrected amounts,
normalised sample by sample, and "statistical analysis… with the
normalized data per sample before averaging per group" [P13].

### The tests

- **The unit is the sample** (a culture, an animal, a person), never the
  well: "This technical variation should be distinguished from biological
  variation" [P9].
- **On the log scale,** where the spread is even: Ganger: "apply
  parametric statistical techniques in the logscale" [P16]; Bio-Rad's
  software does the same [P4].
- **Which test:** the image Guide's Compare groups, as built: Welch's
  t-test for two groups; ANOVA then each group against the reference
  group (Dunnett's) or chosen pairs (Tukey's) for more; the paired test or
  a block when the samples are matched "with a biological motive for the
  pairing" [P16]; Holm's adjustment across the targets. Dunnett's test is
  not named in the qPCR papers read; it is used because it is the settled
  test for "each group against control" in Sandhill (question 469).
- **Said as a fold change with its interval:** the difference of the
  group means on the log scale, turned back into a fold, with its 95%
  interval turned back the same way, so the interval is wider above than
  below, as it should be [P17].
- **The control group keeps its spread.** Its samples scatter around 1;
  it is never drawn as a bar of exactly 1 with no error.
- **Not detected** in a whole group: no fold change is given; the result
  says in which group the target wasn't detected.

It writes `results/qpcr/samples.tsv` (one row for each sample and
target) and `results/qpcr/fold-changes.tsv`.

## 15. RT-qPCR: the figures and the report

- **Each target by group:** every sample a dot, the mean a line, its 95%
  interval a bar, on a doubling scale, in the project's colours. "Univariate
  scatterplots are the best choice for showing the distribution of the
  data in these small samples" [P18].
- **Every fold change with its interval,** in one figure.
- **The checks' figures:** the spread of each sample's wells, the melt
  curves, each reference gene by group and their stability, and a picture
  of each plate.
- **The report,** from the record:
  - **Methods:** the machine and its software as the file names them; how
    the Cq was worked out, with the threshold of each plate (MIQE 2.0
    asks "Whether thresholds are consistent across runs" [P13]); the
    blanks and what they showed; the efficiency of each target and where
    it came from; the wells left out and why; the reference genes and how
    they were checked; how the relative expression was worked out; what
    one sample is; the tests.
  - **The MIQE list:** MIQE 2.0's own rows that an analysis can answer
    (the analysis program and version; the Cq method; the negative
    controls' number and Cq; the efficiency and its method; how amounts
    were worked out; the replicates; the repeatability; how the
    reference genes were validated; the normalisation; the statistics),
    each filled in from the record. The rows only the bench can answer
    (the RNA's quality, the primers' sequences, the kit) are listed as
    "to fill in by hand", never guessed.
  - **The tables,** the per-sample one also laid out for Prism.
- **The raw curves, for the journal.** MIQE 2.0 asks that "Raw
  fluorescence data should be collected and made available upon request"
  and names two formats, RDML and the simpler RDES table [P13, P6]. When
  the export carried the curves, a later phase writes them as an RDES
  table beside the report.

## 16. The screens

Drawn in [`ui/western-qpcr/drawings.html`](ui/western-qpcr/drawings.html),
each in Light and Dark, in Sandhill's look as of 2026-12-08 (half-point
lines, the filled plain button, the notes column at 30%).

| Drawing | What it shows |
|---|---|
| `blots` | Western blot, Your blots: four pictures of one membrane, what each shows, each one's brightest pixel; GAPDH out of range; a picture saved for a figure set aside |
| `lanes` | Lanes: the twelve lanes on the total-protein picture, numbered, with what each holds under it; the marker's sizes; Paste the Loading Order… |
| `bands` | Bands: a box around each PSA band with its number, every picture's numbers lane by lane, and one lane's profile with its background and the band's area |
| `normalise` | Normalise: each band divided by its lane's total protein, and the two figures that show why not GAPDH here |
| `western-figure` | Compare groups: the blot as a paper shows it, beside each protein by group, the table, Save the Blot Figure… and Show the Uncropped Blots |
| `plates` | RT-qPCR, Your plates: three exports, and plate 1 as it was pipetted, each well with its sample and Cq; one well selected |
| `replicates` | Replicates and blanks: how well each sample's wells agree, the melt curves, and the two wells that need a look |
| `reference-genes` | Reference genes: each one by group, how steady each is against the others, and which are used |
| `fold-change` | Compare groups: every sample as a dot on a doubling scale, every fold change with its interval, and the table |
| `start-groups` | Start an Analysis with two pills (question 1, choice A), both lists |
| `start-seven` | The same page as one list of seven (choice B) |

Not drawn: Targets (a table like the image Guide's Channels), Your
samples (the existing step), the two Reports (the existing step with the
parts sections 9 and 15 add), the review of `sandhill-imaging` (as
built), and Experiment design's two pages (drawn before the phase that
builds them, as ATAC-seq's were).

## 17. What is shared with the other Guides

| Part | Western blot | RT-qPCR |
|---|---|---|
| Start an Analysis, the Guide's steps, the record, out-of-date steps | as built | as built |
| Your samples; what one sample is; Leave Out…, with a reason | as built; a lane's sample comes from Lanes | as built; a well's sample comes from Your plates |
| The notes column (30%, warnings first), What to look at | as built | as built |
| Compare groups: one value per sample, the tests, the plots that show every replicate | `compare.R`, with lanes where it has fields | `compare.R`, with wells where it has fields |
| The image view and `sandhill-imaging` | yes: the blot view is the image view with lanes and boxes over it | no |
| The project's colours (NPG, Colour-blind safe, Your own) | yes | yes |
| A figure's Options… (text size, labels, axes, titles; dots or bars) | the plots; the blot figure has options of its own (which strips, their order, the labels, the taller cut) | the plots |
| The plot window's Save at any size | the plots | yes |
| The report: methods from the record, the steps' saved figures placed, never written over | yes, with the uncropped blots | yes, with the MIQE list |
| Slides and scripts | yes; the scripts start from the table of bands | yes; the scripts start from the table of wells |
| The per-sample table laid out for Prism | yes | yes |
| The AI pane's tables as @ chips | `bands.tsv`, `normalised.tsv` | `wells.tsv`, `samples.tsv`, `fold-changes.tsv` |

Figure options, slides and scripts are built for the two sequencing
Guides only (`figure-options-plan.md`, `report-slides-plan.md`). The
image Guide doesn't have them yet. These two Guides get them in their
second phases, through the same code.

### Experiment design, in the last phase (question 17)

"An experiment I'm planning" would offer Western blot and RT-qPCR beside
Bulk RNA-seq and Bulk ATAC-seq: a few questions on one page, suggestions
under them each with its reason and source, and a sheet. The difference
from sequencing is what the sheet is for. There it goes to the
facility. Here it goes to the bench, and **comes back**: the gel's
loading order and the plate's layout are exactly what Lanes and Your
plates otherwise ask the person to type.

- **Western blot.** Questions: cells or tissue; the groups and how many
  experiments; whether the protein is a modified form (phospho); the
  imager (film, camera, fluorescence); which loading control is at hand.
  Suggestions, each with its source from section 23: a total-protein
  stain on the same membrane [W10]; a dilution series first, to find the
  range in which each antibody follows the amount loaded [W29, W30]; three
  or more independent experiments, every group on each gel [W28, W31]; the
  loading control on the same blot [W28]; a marker lane; a camera rather
  than film [W11]; keep the imager's 16-bit file; write down each
  antibody's catalogue number, lot and RRID [W10]; a modified protein
  beside its total [W10]. The sheet: the loading order of each gel (lane,
  sample, amount).
- **RT-qPCR.** Questions: the samples and groups; the genes; the plate's
  size; the chemistry (a dye such as SYBR Green, or probes). Suggestions:
  two or three reference genes, to be checked on these samples [P9, P12];
  each primer pair's efficiency from a dilution series over five to six
  logs, three wells a step [P2, P13]; a blank without template for every
  target [P9]; a blank without the RNA-to-DNA step, "desirable" [P13];
  three wells for each sample and gene; every sample of a gene on one
  plate, and shared samples on each plate when they don't fit [P11]. The
  sheet: the plate layout, to print and to pipette from.

Both are drawn with their own questions before they are built.

## 18. Tools and licences

**Nothing new ships inside Sandhill, and no new environment is made.**

| Part | Version read | Licence | Used for | Installed |
|---|---|---|---|---|
| tifffile, imagecodecs | 2026.11.26, 2026.11.11 | BSD-3 | reading the blots | already in `sandhill-imaging`'s first part |
| numpy, scipy, pandas, pillow | as pinned | BSD-3; pillow's own permissive licence | profiles, the baseline, peaks, the display copy | the same |
| Sandhill's own Python (`assets/quick/blots/`) | — | Sandhill's | lanes, bands, the numbers | with Sandhill |
| Sandhill's own readers in the daemon (Rust) | — | Sandhill's | the qPCR exports and RDML | with Sandhill |
| `calamine`, `zip`, `roxmltree` | as locked | MIT, MIT, MIT or Apache-2.0 | `.xls` and `.xlsx`, RDML's zip and XML | already in the daemon |
| Sandhill's own R (`assets/quick/`) | — | Sandhill's | relative expression, geNorm's M and V, the loading checks | with Sandhill |
| ggplot2, ggsci, PubOmixR | as the Guides pin them | MIT, GPL-3, Juanjose's own | the plots | on request, as for every Guide |
| emmeans, multcomp | 2.0.5, 1.4-32 (read for the image plan, 2026-12-01) | GPL-2 or GPL-3, GPL-2 | Dunnett's and Tukey's comparisons | on request, as the image Guide asks |
| Bio-Formats, only if question 6 says so | 8.5.0 | GPL-2.0-or-later | Bio-Rad's `.scn` | the image Guide's on-request part |

**Why Sandhill's own code and not a package.**

- **Blots.** No R package on CRAN or in Bioconductor 3.24 measures blots
  or gels (lists **read** 2026-12-08). EBImage (LGPL) is a general image
  toolbox with no lanes or bands. blotIt (MIT) aligns tables of band
  values across blots; it is on GitHub only, last changed in June 2024.
  Outside R: IOCBIO Gel (GPL-3, lanes placed by hand, rolling ball on the
  profile) is the closest in method and was read as a description, not
  copied; GelAnalyzer is free but not open; GelGenie was trained on DNA
  gels (section 5).
- **qPCR.** The packages exist but fit badly:

  | Package | State (**read**) | Why not built on |
  |---|---|---|
  | `pcr` (the usual 2^−ΔΔCt package) | "Archived on 2025-11-07" from CRAN | gone |
  | `EasyqpcR` | removed from Bioconductor 3.14 | gone |
  | `NormqPCR`, `ReadqPCR` (Bioconductor 3.24, LGPL-3) | released each cycle | its own table layout; its geNorm is the answer key for Sandhill's (section 19), which needs no install to be |
  | `rtpcr` (CRAN 2.2.0, 2026-09-30, GPL-3) | active | the efficiency-weighted way Sandhill follows; brings lme4 and more for what is a few lines |
  | `HTqPCR` (Artistic-2.0) | released each cycle | for cards of hundreds of genes; sets "Undetermined" to 40 by default |
  | `ctrlGene` (CRAN, 2019) | no release since | geNorm, NormFinder and BestKeeper; unkept |
  | `RDML` (CRAN 1.1, 2025-07-23, MIT) | active | reads RDML 1.1 and 1.2; the daemon reads the XML itself, 1.3 included |
  | `qpcR` (CRAN, GPL) | active | fits raw curves, which these phases don't (question 11) |

  The sums are: an average, a weighted difference, a mean of logs, a
  standard deviation of ratios. Writing them keeps every number
  explainable in the step, needs nothing installed, and the published
  answers make them checkable to the last digit.
- **Readers.** allotropy (MIT, kept by Benchling) reads QuantStudio and
  CFX exports in Python and was read as the best account of real files'
  quirks [P8]. Sandhill's readers are its own, in the daemon, where
  spreadsheets are already read and where the parser rule applies: every
  fix to a reader gets a property test (`property-tests-plan.md`).

Under the rule in `docs/decisions/licences.md`, nothing here is copied
code. If a later step copied from allotropy or rdmlpython (both MIT),
the file would keep its header and its notice would ship.

## 19. Test data (human only), and the gates

Real-data checks use human data only (Juanjose, 2026-11-28). Each set
was **read** on its repository's page on 2026-12-08; what is inside the
archives is known only as far as the page says, and phase 0 opens them.
Nothing here enters Sandhill's repository.

### RT-qPCR

| Set | What it is | Format | Licence | For |
|---|---|---|---|---|
| **Livak and Schmittgen 2001, Table 1** [P17] | human brain and kidney RNA, c-myc against GAPDH, six wells each: 24 Cq values printed in the paper | typed into a table | a published table | the arithmetic, to the last digit |
| **Vandesompele 2002** (geNorm) [P12], as `data(geNorm)` in NormqPCR or the paper's own file | 85 human samples (neuroblastoma lines, fibroblasts, leukocytes, bone marrow, pooled tissues), 10 reference genes; relative amounts, not Cq | a table | LGPL-3 (the package); the paper's file is the publisher's | geNorm's M and V |
| **Kerwin 2020** [D1], the Reproducibility Project's repeat of a PTEN study | human DU145 cells after siRNA; four primer plates, technical triplicates, five experiments | Bio-Rad CFX Manager 3.1 `.xlsx` exports: Cq, amplification, melt, standards | CC BY 4.0 | a real CFX export from Your plates to the report |
| **Wang 2020** [D2], another repeat | human HCT116 cells; TaqMan; blanks included | StepOnePlus `.xls` exports | CC BY 4.0 | a real Applied Biosystems export |
| **Zenodo 11484200** [D3] | human patients' samples (tissue not stated); no paper linked | ViiA 7 `.xls` exports beside their `.eds` | CC BY 4.0 | a second Applied Biosystems layout; reading only |

Not found: a Roche LightCycler export from human samples, and a
QuantStudio-branded export from human samples with a paper. The
LightCycler reader is checked on files the tests write, and on Juanjose's
own if his lab has one (question 4). Set aside as not human or not
stated: Pfaffl's 2001 example (*E. coli*), `pcr`'s fourth table
(Arabidopsis), NormqPCR's TaqMan example (rat assays), and the Zenodo
`.pcrd` and `.eds` deposits found (chicken, plants, bee, zebrafish,
hamster cells, mouse).

**Gates** (proposals; if one fails, building stops and the numbers go to
Juanjose):

- **Livak's table:** the averages 30.49 and 23.63 (brain), 27.03 and
  22.66 (kidney); ΔCt 6.86 and 4.37; the difference −2.50; kidney 5.6
  times brain. Each to the printed digit.
- **geNorm:** on the bone-marrow samples, M for the ten genes as the
  NormqPCR vignette prints them (HPRT1 0.516 … ACTB 0.850; the last pair
  RPL13A and UBC at 0.349), to three decimals; and the same first pair in
  each of the five sample sets.
- **Kerwin's CFX files:** every well of every Cq file read, with the Cq
  the file shows (compared cell by cell: all equal); where a plate
  carries standards, their efficiency equal to the file's own Standard
  Curve Results to one decimal; and, worked the paper's way (one reference gene, β-actin,
  100%), PTEN and PTENP1 within 15% of each of the six published means
  (0.298, 0.317, 0.883; 0.287, 0.453, 0.797).
- **Wang's StepOnePlus files:** every well read as the file shows; the
  knockdown within 5 points of the paper's 81%.
- **The ViiA 7 files:** every well read as the file shows.

### Western blot

| Set | What it is | Format | Licence | For |
|---|---|---|---|---|
| **Starost 2026** [D4] | human HeLa, A549, U87, HUVEC and MDA-MB-231 cells; phospho and total pairs, GAPDH | "raw 16-bit TIFFs", an Excel sheet for each blot with the authors' intensity, background and relative values; 45.8 GB in all, so one figure's zip; **needs a hand download** (Q1048) | CC0 | Sandhill's numbers against the authors' |
| **Kerwin 2020**, Figure 3 [D1] | human DU145; PTEN against HSP90, five experiments; chemiluminescence | a TIFF for each exposure, a marker picture, Ponceau as JPEG; the authors' quantitation sheet | CC BY 4.0 | exposures, and three published ratios |
| **Lewis 2018** [D5], another repeat | human P493-6 B cells; c-Myc near the limit of detection; a Syngene camera | five TIFFs (5, 7 and 15 minutes), the authors' sheet | CC BY 4.0 | a faint band |
| **Radziwon 2026** [D6] | HEK293T cells (human, by the line's name); phospho-kinases in one colour, the loading control in the other | TIFF pairs (an Amersham Typhoon's, by their tags, though the README says LI-COR, 2026-12-09); **needs a hand download** (Q1048) | CC0 | two-colour LI-COR pictures; reading only |
| **Pillai-Kastoori 2020** [D7] | LI-COR's own study: total-protein stain, housekeeping proteins and dilution series; no archive names its cells (2026-12-09, Q1143) | Image Studio archives, about 5 MB; **needs a hand download** (Q1048) | CC BY 4.0 | the linear range, **only** for zips shown to be human |
| **Waschbüsch 2021** [D9] | HEK293 cells; LI-COR OdysseyClx blots, 700 and 800 channels | 8-bit grey stored as colour, saved by IrfanView with a display range applied: display copies | CC BY 4.0 | reading, and the display-copy rules |
| **SMA fibroblasts 2026** [D10] | fibroblasts from controls and from SMA type I patients | 8-bit grey stored as colour with a transparency layer, dark bands on light; a photographed total-protein membrane | CC BY 4.0 | reading, and the display-copy rules |
| **Hundley 2024** [D8] | human stem cells and neurons; three exposure series of eight steps, stain-free gel and blot | Bio-Rad `.scn` and `.mscn` | CC BY 4.0 | only if question 6 brings `.scn` in |

Not found: a dilution series of a human lysate with open pictures and the
authors' numbers (LI-COR's is the nearest); any iBright, Azure or
Amersham set; any set of blots with lanes and bands marked by hand.
Set aside: a `.scn` set whose blots may be hamster cells, one of mouse
cells, one of yeast, one with no species; LI-COR's sample downloads (no
terms stated).

**Gates** (proposals):

- **Reading:** every TIFF of the four sets opens with the size and bit
  depth its file states, and the saturated pixels Sandhill counts equal
  a plain count of pixels at the top value.
- **Kerwin's blots:** for the exposure the authors measured, PTEN ÷
  HSP90 against the control within 0.10 of each published mean (0.41,
  0.65, 0.17); and across the exposures, the longest one without a
  saturated band is the one Sandhill suggests.
- **Starost's blots,** one figure's worth: on each blot, Sandhill's
  relative values against the authors' with a correlation of 0.95 or
  more and a median difference of 15% or less; reported for both
  backgrounds (question 7), the default being the one that does better.
  How many blots needed a lane or a band fixed by hand is counted and
  told, with no pass line: it decides how much the hand tools matter.
- **Lewis's blots:** the 0-hour c-Myc band is flagged faint.
- **The linear range,** on a human zip of LI-COR's study: in the range
  its authors call linear, signal against amount has R² of 0.98 or more;
  outside it Sandhill's warning shows.
- **Made-up pictures,** written by the tests (they carry no species):
  bands of known light on a flat, a sloped and an uneven ground, a
  saturated band, lanes at a slant, a marker. Each planted band's number
  comes back within 2% on the flat ground and 5% on the others, each
  ratio within 2%, the saturated band is flagged and no other, and every
  lane is found.

### Who fetches the files (question 18)

For the image Guide Juanjose downloads the public sets by hand when a
phase ends (question 475). These are small (under 1 GB together, bar
Starost's), and phase 0 needs them before any screen exists. The
recommendation is that the building thread fetches them into a fresh
temporary folder, treats them as untrusted, runs the gates, reports, and
deletes them; Juanjose then opens the same sets in the app at each
phase's end.

## 20. How it is built, the phases and the checks

### How it is built

- **Proto** (`crates/proto`, `docs/protocol.md`): kinds `WesternBlot` and
  `Rtqpcr`; steps Blots, Lanes, Bands, Normalise, and Plates, Targets,
  WellChecks, ReferenceGenes, beside the shared Samples, CompareGroups
  and Report; the tables each step writes.
- **Daemon, RT-qPCR:** `crates/daemon/src/quick/qpcr/`: one reader for
  each layout (QuantStudio 1.x, QuantStudio 2.x, CFX, LightCycler, RDML,
  a plain table), all giving one list of wells; the record; the R actions
  in `assets/quick/qpcr.R`.
- **Daemon, Western blot:** `crates/daemon/src/quick/blots/`, shaped like
  `quick/images/`: finding the pictures, the environment's review, the
  jobs; their Python in `assets/quick/blots/` (reading, lanes, bands);
  the R actions in `assets/quick/blots.R`; the display copies through the
  image view's path.
- **App:** the two kinds in Start an Analysis with the pills; the steps'
  pages in `app/src/quick/guided/qpcr/` and `…/blots/`; a plate view (a
  grid, new and small); lanes and boxes over the image view
  (`app/src/images/`).
- **Record:** `analysis.json` gains, for RT-qPCR, each file's SHA-256 and
  layout, the wells changed by hand, each target's kind and efficiency,
  the wells left out with their reasons, the reference genes used; for
  Western blot, each picture, the membranes, the lanes and what they
  hold, the bands, every hand fix, the background, the loading control,
  and the display range of each strip.
- It touches far more than eight files and adds modules to the daemon
  and the app, hence the phases.

### Phases

0. **A measured trial, no screen.** The public files fetched (question
   18). For RT-qPCR: what each export really looks like, line by line,
   written down; a throwaway reader for each; Livak's and geNorm's
   answers reproduced. For Western blot: every picture read; lanes and
   bands found on them; both backgrounds against the authors' numbers;
   tifffile against R's `tiff`. Juanjose's own export and blot, if he
   gives one (questions 3 and 4). It ends with a short report: what the
   files held, the gates' first numbers, and any change to this plan.
   *Check:* the report, and Juanjose's go-ahead.
1. **RT-qPCR: plates in and checked.** The kind and the pills; Your
   plates (every reader, the plate view, changing wells, Paste a
   Layout…); Targets (kinds and efficiency, the standards' fit); Your
   samples; Replicates and blanks (every check of section 12, Leave Out a
   Well…). Its screens are drawn first where they differ from these
   drawings. *Juanjose opens:* Kerwin's, Wang's and the ViiA 7 files.
   *Gates:* the three reading gates.
2. **RT-qPCR: the answer.** Reference genes; relative expression; Compare
   groups; the figures with their options; the Report with its methods,
   MIQE list, slides and scripts. *Juanjose opens:* Kerwin's files
   through to the report. *Gates:* Livak, geNorm, Kerwin's six means,
   Wang's knockdown.
3. **Western blot: pictures, lanes and bands.** The kind; Your blots
   (reading, pictures saved for a figure, saturation, membranes, what
   each shows); the blot view; Lanes; Your samples; Bands with the
   profile and the hand fixes. *Juanjose opens:* Kerwin's blots and one
   figure of Starost's. *Gates:* reading, the made-up pictures, Lewis's
   faint band.
4. **Western blot: the answer.** Normalise with its checks; several
   blots; Compare groups; the blot for a figure and the uncropped blots;
   the Report with its methods, the journals' table, slides and scripts.
   *Juanjose opens:* Kerwin's and Starost's blots through to the report.
   *Gates:* Kerwin's ratios, Starost's correlation.
5. **Before the experiment, and what was left.** Experiment design for
   both, with the loading order and the plate layout read back (question
   17); calibrating between plates; the linear range from a dilution
   series; the raw curves written as an RDES table; `.scn` through
   Bio-Formats if question 6 says so. Each drawn first. *Gates:* the
   linear range; a plate layout written by Experiment design read back
   well for well.

Question 2's choice B swaps phases 1 and 2 with 3 and 4.

### Checks

Following `CLAUDE.md`:

- **Every daemon feature with a real kernel:** the R steps run in a real
  R kernel and skip with a message when it is missing; the Python jobs
  skip with a message when `sandhill-imaging` isn't made. Temporary
  folders from `tests/common`.
- **Made-up files, written by the tests:** exports in each maker's
  layout (with decimal commas, renamed columns, "Undetermined", omitted
  wells, a missing sheet), and the made-up blots of section 19.
- **Property tests** for the readers and the sums, each a rule the code
  relies on: a reader never panics on any bytes; a well's Cq is exactly
  the number its cell shows, with a comma or a point; no spelling of "no
  Cq" becomes a number; well names and well numbers map one to one on 96
  and 384 wells; adding the same amount to every Cq of a sample changes
  no relative expression; A against B is the inverse of B against A;
  M doesn't change when a sample's amounts are all doubled; a band's
  number doesn't change when a constant is added to the whole picture.
- **Statistics:** small tables with answers worked out beforehand, as the
  image Guide's.
- **The record and the report:** steps going out of date, a changed
  report never written over, every setting in the methods, every well
  and fix listed.
- **App tests without a window:** the kinds, the pills, the pages'
  states, the plate's selection, the words.

## 21. Settled decisions this touches

Written into the decision files, with the date, once approved.

- **`docs/decisions/window.md`, Start an Analysis:** two more kinds,
  Western blot and RT-qPCR, with their steps; "What kind of data?" in two
  lists (question 1); "Files from sequencing, a microscope, a gel imager
  or a qPCR machine"; Experiment design offering both, in phase 5.
- **`docs/decisions/editor-and-kernels.md`:** figure options and the
  project's colours reach these two Guides' plots; dots with the mean
  and its interval as their default (question 16).
- **`docs/decisions/files.md`:** qPCR exports open as tables, as today;
  16-bit blot TIFFs already open in the image view (question 490).
- **`docs/decisions/devices.md`:** Western blot uses `sandhill-imaging`'s
  first part (question 5); no new environment.
- **`docs/decisions/licences.md`:** nothing new ships; the readers and
  sums are Sandhill's own; test data stays outside the repository.

It goes against none. Two settled answers are reused as they stand: the
sample as the unit with Welch's test, ANOVA and Dunnett's (question 469),
and blocked ANOVA for matched experiments (question 515).

## 22. Risks, and what is left out

**Risks.**

- **Automatic lane finding fails on real blots** more often than on drawn
  ones: smiling gels, bubbles, smears, lanes that touch. The hand route
  is built first and phase 0 counts how often it is needed.
- **Real exports differ from their guides.** Column names change with
  the software's version and the person's settings. Hence the plain
  table with a column chooser as the way that always works, and phase
  0's line-by-line record.
- **The gates lean on other people's analyses.** The repeat studies
  measured their blots in ImageJ by hand; a 15% difference may be theirs.
  A miss goes to Juanjose with both workings, not to a looser gate.
- **No public dilution series of a human lysate** with numbers was
  found, so the linear-range check rests on LI-COR's own study and on
  made-up pictures.
- **MIQE 2.0 was read through a reader that summarises,** so its quoted
  sentences are checked against the paper before any is shown in the app.
- **Sizes of the first install** (948 MB) may put off people who only
  ever run blots; question 5's choice B stays open.

**Left out of these phases:**

- putting RNA and protein from the same samples in one figure;
- working out Cq again from the raw curves, and efficiency from each
  curve (LinRegPCR's way; question 11);
- amounts in copies from a standard curve; digital PCR; cards of
  hundreds of genes; genotyping and high-resolution melting;
- NormFinder and BestKeeper beside geNorm;
- designing primers;
- lanes that curve; gels with two rows of wells; two-dimensional gels;
  dot blots; capillary Westerns (their software gives a table, which
  Compare groups could take later);
- film's optical-density calibration with a grey scale;
- finding bands with a trained model (section 5);
- reading the machines' own run files (`.eds`, `.pcrd`, `.ixo`, `.g2i`).

## 23. What was read, and what wasn't

All on 2026-12-08, by three readers working for this plan, whose reports
mark each fact as read or not. **Read** below means the page or paper
was opened; "abstract" means only that much was. Some pages were read
through a tool that summarises, so short quotes may differ in a word
from the original; each is checked against its source before it is
shown in the app.

**Could not be opened, so not quoted:** Science's and Cell Press's
author pages, jbc.org itself (JBC's rules were read on the society's
page) and bio-rad.com (403); Fosang and Colbran 2015; Taylor 2019 and
Schmittgen and Livak 2008 beyond their abstracts; Rieu and Powers 2009;
Bio-Rad's Windows guide to CFX Maestro; the insides of `.eds`, `.pcrd`
and `.ixo`. **Not confirmed anywhere, and so called proposals here:** the
makers' default limits for the spread of replicate wells; where "90 to
110%" comes from; a limit for a blank without RT; a limit for a
reference gene's shift between groups.

### Western blot

- [W1] Bio-Rad, Image Lab Software User Guide 6.1 (2020), a university's copy: <https://cils.northeastern.edu/files/2024/01/Image-Lab-6.1-Guide-72816207bf789f91.pdf>. Read.
- [W2] LI-COR, Image Studio, Image Formats: <https://licorbio.com/help/image-studio/ImageFormats.html>. Read.
- [W3] LI-COR, Image Studio export options, and Empiria Studio best practices: <https://licorbio.com/help/image-studio/Export/ExportOverview.html>, <https://licorbio.com/empiria-studio/best-practices>. Read.
- [W4] Azure Imaging Systems User Manual (2019), a university's copy: <https://lscf.uta.edu/files/2023/10/User-Manual-Azure-600.pdf>. Read.
- [W5] Thermo Fisher, iBright CL750 Quick Reference, 100085110 Rev B (2020): <https://documents.thermofisher.com/TFS-Assets/LSG/manuals/100085110_iBr750_QR.pdf>. Read.
- [W6] Cytiva, Amersham ImageQuant 800 operation guide 2.0 (2021, Japanese): <https://www.cytivalifesciences.co.jp/tech_support/manual/pdf/amersham-imagequant-800-operation-manual-v2.pdf>. Read.
- [W7] Cytiva, "From photons to publications", CY34057 (2023): <https://cdn.cytivalifesciences.com/api/public/content/From-photons-to-publications-CY34057-23Mar23-WP>. Read.
- [W8] tifffile 2026.11.26 and its source (`series_mdgel`): <https://pypi.org/project/tifffile/>. Read.
- [W9] Bio-Formats, supported formats and licensing: <https://bio-formats.readthedocs.io/en/latest/supported-formats.html>, <https://www.openmicroscopy.org/licensing/>. Read.
- [W10] American Society for Biochemistry and Molecular Biology, "Collecting and presenting data" (the Journal of Biological Chemistry's rules): <https://www.asbmb.org/journals/author-resources/collecting-and-presenting-data>. Read.
- [W11] Janes 2015, Science Signaling, "An analysis of critical factors for quantitative immunoblotting": <https://doi.org/10.1126/scisignal.2005966>. Read.
- [W12] Ghosh, Gilda and Gomes 2014, Expert Review of Proteomics: <https://doi.org/10.1586/14789450.2014.939635>. Read.
- [W13] Thermo Fisher, the NuPAGE Bis-Tris gels page on thermofisher.com (well counts). Read. Bio-Rad's well counts were not confirmed.
- [W14] PLOS ONE, figures and blot requirements: <https://journals.plos.org/plosone/s/figures>. Read.
- [W15] Gassmann and others 2009, Electrophoresis, "Quantifying Western blots: pitfalls of densitometry": <https://doi.org/10.1002/elps.200800720>. Abstract.
- [W16] ImageJ's guide (gel tool, Subtract Background): <https://imagej.net/ij/docs/menus/analyze.html>. Read.
- [W17] IOCBIO Gel, BMC Biology 2023: <https://doi.org/10.1186/s12915-023-01734-8>. Read.
- [W18] LI-COR, background subtraction for blots and gels: <https://www.licorbio.com/bio/help/image-studio/Background/StandardMethodsForBlotsAndGels.html>. Read.
- [W19] GelGenie, Aquilina and others 2025, Nature Communications: <https://doi.org/10.1038/s41467-025-59189-0>; data <https://zenodo.org/records/14641949>. Read; the model's licence page could not be opened.
- [W20] Eaton and others 2013, PLoS One: <https://doi.org/10.1371/journal.pone.0072457>. Abstract.
- [W21] Greer and others 2010, Journal of Immunological Methods: <https://doi.org/10.1016/j.jim.2010.02.006>. Abstract.
- [W22] Taylor and others 2013, Molecular Biotechnology: <https://doi.org/10.1007/s12033-013-9672-6>. Read.
- [W23] Moritz 2017, Proteomics, "Tubulin or not tubulin": <https://doi.org/10.1002/pmic.201600189>. Abstract.
- [W24] Dittmer and Dittmer 2006, Electrophoresis: <https://doi.org/10.1002/elps.200500785>. Abstract.
- [W25] Gilda and Gomes 2013, Analytical Biochemistry: <https://doi.org/10.1016/j.ab.2013.05.027>. Abstract.
- [W26] Gürtler and others 2013, Analytical Biochemistry: <https://doi.org/10.1016/j.ab.2012.10.010>. Abstract.
- [W27] Kirshner and Gibbs 2018, Molecular and Cellular Endocrinology: <https://doi.org/10.1016/j.mce.2018.01.015>. Abstract.
- [W28] Nature Portfolio, image integrity: <https://www.nature.com/nature-portfolio/editorial-policies/image-integrity>. Read.
- [W29] Butler and others 2019, BioMed Research International, "Misleading Westerns": <https://doi.org/10.1155/2019/5214821>. Read.
- [W30] Taylor and Posch 2014, BioMed Research International: <https://doi.org/10.1155/2014/361590>. Read.
- [W31] The EMBO Journal, author guidelines: <https://link.springer.com/journal/44318/submission-guidelines>. Read.
- [W32] Kreutz and others 2007, Bioinformatics: <https://doi.org/10.1093/bioinformatics/btm397>. Abstract.
- [W33] Degasperi and others 2014, PLoS One: <https://doi.org/10.1371/journal.pone.0087293>. Read.
- [W34] GraphPad, the ratio paired t test: <https://www.graphpad.com/support/faq/the-ratio-paired-t-test/>. Read.
- [W35] Rossner and Yamada 2004, Journal of Cell Biology, "What's in a picture?": <https://doi.org/10.1083/jcb.200406019>. Read.
- [W36] Journal of Cell Biology, editorial policies: <https://rupress.org/jcb/pages/editorial-policies>. Read.
- [W37] eLife, author instructions: <https://elife-rp.msubmit.net/html/elife-rp_author_instructions.html>. Read.

Also read, for section 18: EBImage and the CRAN and Bioconductor lists;
blotIt (<https://github.com/JetiLab/blotIt>); GelAnalyzer
(<http://www.gelanalyzer.com/>); scikit-image and SciPy's pages.

### RT-qPCR

- [P1] Thermo Fisher, Command-Line Application for QuantStudio Design and Analysis desktop Software 1.2.x, MAN0010409 (2015): <https://documents.thermofisher.com/TFS-Assets/LSG/manuals/MAN0010409_QuantStudio_CLA_UG.pdf>. Read.
- [P2] Thermo Fisher, QuantStudio Design and Analysis Desktop Software User Guide 1.5.x, MAN0010408 (2018), a university's copy: <https://warwick.ac.uk/fac/sci/lifesci/tic/genomics/rtpcr/man0010408_quantstudiodesign_analysis_desktop_software_ug.pdf>. Read.
- [P3] Thermo Fisher, QuantStudio Design and Analysis Software v2 Command-Line Application User Guide, MAN0019142 (2021): <https://documents.thermofisher.com/TFS-Assets/LSG/manuals/MAN0019142_Command-LineApplication_UG.pdf>. Read.
- [P4] Bio-Rad, CFX Maestro Software for Mac User Guide 1.1 (2017), a college's copy: <https://biology.lafayette.edu/wp-content/uploads/sites/77/2021/11/CFX-Maestro-Mac-Software-User-Guide.pdf>. Read.
- [P5] tidyqpcr's and ReadqPCR's LightCycler readers: <https://github.com/ropensci/tidyqpcr>, <https://bioconductor.org/packages/release/bioc/html/ReadqPCR.html>. Read. Roche's own description was not found.
- [P6] The RDML consortium (RDML 1.3, RDES 1.0): <https://rdml.org/>. Read.
- [P7] The R package RDML 1.1: <https://cran.r-project.org/web/packages/RDML/index.html>. Read.
- [P8] allotropy (Benchling), its QuantStudio and CFX parsers: <https://github.com/Benchling-Open-Source/allotropy>. Read.
- [P9] Bustin and others 2009, Clinical Chemistry, "The MIQE Guidelines": <https://doi.org/10.1373/clinchem.2008.112797>. Read.
- [P10] Applied Biosystems analysis software help (the flags): <https://apps.thermofisher.com/apps/help/MAN0010505/suitehelp_topic_list.html>. Read.
- [P11] Hellemans and others 2007, Genome Biology (qBase): <https://doi.org/10.1186/gb-2007-8-2-r19>. Read.
- [P12] Vandesompele and others 2002, Genome Biology (geNorm): <https://doi.org/10.1186/gb-2002-3-7-research0034>. Read.
- [P13] Bustin and others 2025, Clinical Chemistry, "MIQE 2.0": <https://doi.org/10.1093/clinchem/hvaf043>. Read through a summarising reader.
- [P14] Untergasser and others 2021, BMC Bioinformatics (web LinRegPCR): <https://doi.org/10.1186/s12859-021-04306-1>. Read.
- [P15] Andersen, Jensen and Ørntoft 2004, Cancer Research (NormFinder): <https://doi.org/10.1158/0008-5472.CAN-04-0496>. Abstract.
- [P16] Ganger, Dietz and Ewing 2017, BMC Bioinformatics (the common base method): <https://doi.org/10.1186/s12859-017-1949-5>. Read.
- [P17] Livak and Schmittgen 2001, Methods: <https://doi.org/10.1006/meth.2001.1262>. Read.
- [P18] Weissgerber and others 2015, PLoS Biology, "Beyond Bar and Line Graphs": <https://doi.org/10.1371/journal.pbio.1002128>. Read.

Also read, for section 18: the CRAN pages of `pcr` (archived),
`rtpcr`, `qpcR`, `ctrlGene`, `qPCRtools` and `RQdeltaCT`; the
Bioconductor 3.24 pages of NormqPCR, ReadqPCR, HTqPCR, ddCt and SLqPCR;
the NormqPCR vignette dated 2026-11-24; Pfaffl 2001 (its example is
*E. coli*); Yuan and others 2006 (Arabidopsis).

### Test data

- [D1] Kerwin and others 2020, eLife 9:e51019; files at <https://osf.io/re87y> (blots) and <https://osf.io/4uard> (qPCR). Read.
- [D2] Wang, Radomska and Phelps 2020, eLife 9:e56651; files at <https://osf.io/drcbw>. Read.
- [D3] Zenodo, <https://doi.org/10.5281/zenodo.11484200>. Read.
- [D4] Starost and others 2026, Dryad, <https://doi.org/10.5061/dryad.jsxksn0pr>. Read.
- [D5] Lewis and others 2018, eLife 7:e30274; files at <https://osf.io/ujg7t>. Read.
- [D6] Radziwon and others 2026, Dryad, <https://doi.org/10.5061/dryad.95x69p8z0>. Read.
- [D7] Pillai-Kastoori, Schutz-Geschwender and Harford 2020, Mendeley Data, <https://doi.org/10.17632/vwcy56z5jh.1>. Read; the paper's full text could not be opened.
- [D8] Hundley, Gonzalez-Lozano and Cook 2024, Zenodo, <https://doi.org/10.5281/zenodo.13882568>. Read.

## Questions for Juanjose

Each with the choices, what each costs, and the one recommended. They
have the numbers Q1016 to Q1034 on the page; "question 7" in the text
above is Q1022, and so on in order.

1. **(Q1016) How do Western blot and RT-qPCR appear in Start an
   Analysis?** Drawings `start-groups` and `start-seven`.
   - **A (recommended): two short lists under two pills,** Sequencing
     and Images, blots and qPCR. Costs: one click to reach the second
     list. Gives: both lists fit the window; room for more kinds later.
   - B: one list of seven. Costs: the last rows are under the fold.
   - C: one row, "Western blot or RT-qPCR", then a page that asks
     which. Costs: an extra page, and still six rows.

2. **(Q1017) Which is built first?**
   - **A (recommended): RT-qPCR, then Western blot.** No pictures, no
     big install, the smaller build: a whole Guide two phases sooner.
   - B: Western blot first. Say so if your lab needs it sooner. Costs:
     the harder half first (pictures, lanes, the new view).
   - C: only one for now; the other waits for its own go-ahead.

3. **(Q1018) Which gel imager does your lab use?** So that its files are
   tried first, and so phase 0 can ask you for one real blot. More than
   one is fine: Bio-Rad ChemiDoc; LI-COR Odyssey; Azure; Thermo iBright;
   Amersham ImageQuant; film and a scanner; another (say which).

4. **(Q1019) Which real-time PCR machine does your lab use?** The same,
   for one real export: Applied Biosystems QuantStudio; StepOne or
   7500; Bio-Rad CFX; Roche LightCycler; another (say which).

5. **(Q1020) Where are the blot pictures read and measured?** Section 2.
   - **A (recommended): in `sandhill-imaging`'s first part, shown in the
     image view,** as immunofluorescence. Costs: 192 MB to fetch and 948
     MB on disk the first time, for someone who never used the image
     Guide. Gives: every TIFF kind read, the 16-bit view as built, the
     least new code.
   - B: in R alone, with the small `tiff` package. Costs: a second way
     of reading and showing pictures to build and keep; odd TIFFs may
     not open. Gives: nothing big to install; one R script for the whole
     analysis.
   - C: in Sandhill's own program. Costs: the most new code.

6. **(Q1021) Bio-Rad's own `.scn` files?** Section 3.
   - **A (recommended): not read; the step says how to export the
     16-bit TIFF from Image Lab** (two clicks). Costs: one export for
     ChemiDoc users.
   - B: read through Bio-Formats, the image Guide's on-request part
     (GPL, with Java), in phase 5. Costs: 180 MB more to fetch and 350
     MB on disk (measured) for one format.

7. **(Q1022) Which background is taken away from a band by default?**
   Section 5; drawing `bands`.
   - **A (recommended): the one under the lane's profile** (a ball
     rolled along under it). Follows a ground that changes down the
     lane; nothing to draw; the profile shows what was taken away.
   - B: the edge around each box (LI-COR's and Image Lab's way). Costs:
     a neighbour band or a smear in the edge lifts it.
   - C: whichever does better against the authors' numbers in phase 0,
     decided then.
   Either way the other stays a choice under Change….

8. **(Q1023) Which loading control does Normalise suggest?** Section 6;
   drawing `normalise`.
   - **A (recommended): total protein when its picture is there and
     passes the checks; else the housekeeping protein, with its checks
     beside it.** As the Journal of Biological Chemistry asks.
   - B: always the housekeeping protein when there is one, the habit of
     most labs. Costs: its two known faults go unsaid unless the checks
     catch them.
   - C: no suggestion; the person always picks.

9. **(Q1024) How are experiments on separate blots compared?** Section
   7.
   - **A (recommended): the experiment as a block in the test (a paired
     test), and each blot shown against its own average.** Control keeps
     its spread; no single lane is the yardstick. Costs: every compared
     group must be on every blot.
   - B: every lane divided by its blot's control lane, so control is 1
     everywhere, with a one-sample test. The habit of many labs. Costs:
     control has no error bar, and its noise goes into every other
     group.
   - C: both offered, no default.

10. **(Q1025) How are blots shown on screen?**
    - **A (recommended): dark bands on a light ground, as papers print
      them,** with "As the imager saved them" one click away. The
      numbers are the same.
    - B: as the imager saved them (bright bands on dark for most), with
      the other one click away.

11. **(Q1026) Whose Cq does Sandhill use?**
    - **A (recommended): the machine's,** with its threshold written
      into the methods. What every lab reports today; no curves needed.
    - B: Sandhill works the Cq out again from the raw curves (LinRegPCR's
      way), which also gives each well's efficiency. Costs: needs the
      curves in every export; a large piece of its own; numbers that
      differ from the machine's screen. Better as a later plan.

12. **(Q1027) What efficiency when none was measured?** Section 11.
    - **A (recommended): 100%, with a warning that stays on the results
      and in the report;** from the standards when the plate has them;
      or typed in.
    - B: stop until an efficiency is given for every target. Costs: most
      labs have none to give and couldn't use the Guide.
    - C: 100%, silently, as most spreadsheets do.

13. **(Q1028) An experiment with only one reference gene?** Section 13.
    - **A (recommended): go on, with a warning carried into Compare
      groups and the report, and that gene's Cq shown by group.**
    - B: stop: at least two. Costs: many past experiments couldn't be
      analysed at all.

14. **(Q1029) A well that disagrees with its two partners?** Section
    12; drawing `replicates`.
    - **A (recommended): Sandhill names it and suggests leaving it out;
      the person ticks, and the reason is kept.**
    - B: Sandhill leaves it out by its rule and says so. Costs: data
      dropped without a person looking.
    - C: Sandhill only lists the spread, and suggests nothing.

15. **(Q1030) A sample well with no Cq ("Undetermined")?**
    - **A (recommended): left out and counted; a target with no Cq in
      any well of a sample is "not detected" there, and no fold change
      is made up for it.**
    - B: given cycle 40 (or the run's last cycle), as some tools do.
      Costs: an invented number that shifts means and makes tests look
      better than they are.

16. **(Q1031) How do the figures of both Guides show a group?** Drawings
    `fold-change` and `western-figure`.
    - **A (recommended): every sample a dot, the mean a line, its 95%
      interval a bar, on a doubling scale;** bars are a choice in the
      figure's options.
    - B: bars with their error and the dots over them, the look of most
      papers; the dots-only figure a choice.

17. **(Q1032) Experiment design for both?** Section 17.
    - **A (recommended): yes, in the last phase:** suggestions with
      their sources, and a loading order and a plate layout that the
      analysis reads back.
    - B: not now; a plan of its own later.
    - C: before the two Guides. Costs: the sheets would have nothing to
      read them back yet.

18. **(Q1033) Who fetches the public test files?** Section 19.
    - **A (recommended): the building thread, into a temporary folder,
      deleted after each check;** you open the same sets in the app at
      each phase's end.
    - B: you download them by hand, as for the image Guide (question
      475). Costs: phase 0 waits for you.

19. **(Q1034) Is the plan approved?** Approve; approve with changes
    (say which); or not yet.

## Juanjose's answers (2026-12-08)

Asked on one page as Q1016–Q1034. He took every recommendation, named his
lab's instruments, and approved the plan:
1. (Q1016) Two short lists under two pills in Start an Analysis
   (Sequencing; Images, blots and qPCR).
2. (Q1017) RT-qPCR first, then Western blot.
3. (Q1018) His lab's imager: LI-COR Odyssey. Its files are tried first.
4. (Q1019) His lab's PCR machine: Bio-Rad CFX. Its exports are tried first.
5. (Q1020) Blot pictures are read in `sandhill-imaging`'s first part and
   shown in the existing image view.
6. (Q1021) Bio-Rad `.scn` files are not read; the step says how to export
   the 16-bit TIFF from Image Lab.
7. (Q1025) Blots are shown dark bands on light.
8. (Q1022) The default background is the one under the lane's profile.
9. (Q1023) Total protein first as the loading control, else the
   housekeeping protein with its checks shown.
10. (Q1024) Experiments on separate blots are compared with the
    experiment as a block in the test.
11. (Q1026) The machine's Cq, with its threshold in the methods.
12. (Q1027) Efficiency 100% when none was measured, with a warning that
    stays on the results and in the report.
13. (Q1029) A well that disagrees with its partners: Sandhill suggests
    leaving it out; the person ticks it.
14. (Q1030) A well with no Cq is left out and counted, never set to 40.
15. (Q1028) One reference gene: go on, with a warning carried into the
    results and report.
16. (Q1031) Every sample a dot with the mean and its 95% interval; bars as
    an option.
17. (Q1032) Experiment design for both in the last phase.
18. (Q1033) The building thread fetches the public test files into a
    temporary folder deleted after each check.
19. (Q1034) Approved, built in the phases of section 20, phase 0 first.

## Phase 0: the measured trial (2026-12-08)

Phase 0 of section 20, done on 2026-12-08 with no screen and no app
or daemon code. The public files were fetched into one temporary folder
and read as untrusted data. The throwaway readers and sums were kept in a
second temporary folder, and the throwaway Python and R in a third. All
three were deleted afterwards, and nothing of them is in the repository.
Python was a throwaway environment with the same pins as
`sandhill-imaging`'s first part (tifffile 2026.11.26, imagecodecs
2026.11.11, numpy 2.5.5, scipy 1.18.1), since the real environment was
not touched; R was the Mac's own R 4.6.2, read-only, with `tiff` 0.1.12
in a temporary library. Every set used is human.

### RT-qPCR: what the files held

**Bio-Rad CFX** (Kerwin [D1]; CFX Manager 3.1, six 96-well plates). Each
plate is twelve `.xlsx` files, one for each thing exported: Quantification
Cq Results, Quantification Summary, Quantification Plate View Results,
Quantification Amplification Results, Melt Curve Peak Results, Melt Curve
Summary, Melt Curve Derivative, Melt Curve RFU, Melt Curve Plate View,
End Point Results, Standard Curve Results, and Gene Expression Results.
Line by line:
- **The files are not quite Excel files.** Inside the zip every part
  name uses backslashes (`xl\workbook.xml`) and two names are in lower
  case (`[content_types].xml`, `sharedstrings.xml`). Python's openpyxl
  refuses them. **The daemon's own `calamine` 0.38 opens them as they
  are** (tried), so no workaround is needed in the daemon.
- Cq Results: an empty first column, then `Well` (zero-padded, `A01`),
  `Fluor`, `Target`, `Content`, `Sample`, `Biological Set Name`, `Cq`,
  `Cq Mean`, `Cq Std. Dev`, `Starting Quantity (SQ)`, `Log Starting
  Quantity`, `SQ Mean`, `SQ Std. Dev`, `Set Point`, `Well Note`. A second
  sheet, `Run Information`, holds the run file's name, the start and end
  time, the plate layout's file name, the machine's serial numbers and
  `CFX Manager Version`. The Cq is stored at full precision.
- The amplification file names wells without the zero (`A1`), one column
  for each well, one row for each of the 40 cycles.
- `Content` is `Unkn`, and `Unkn-1`, `Unkn-2`, `Unkn-3` where the
  software numbered a replicate group: the number after the dash must be
  read as a group, not as a kind.
- Melt Peak Results has one row for each peak (up to three were seen in a
  well); Melt Curve Summary keeps only two. A well with no peak is
  written as the text `None`. The melt check must read Peak Results.
- **The names were not what the columns say.** This lab typed the
  sample ("siLUC-rep5") into `Target` and the well's number ("Sample 1",
  "Sample 2", "Sample 3") into `Sample`; the gene is only in the file's
  name. The folders on OSF, where the authors shared them, are also swapped (the "PTEN" folder
  holds the PTENP1 plates). One plate carries three extra wells of one
  sample measured with another primer (their melt is β-actin's, 89.5 °C),
  under the same names as that sample's PTENP1 wells. Only a person can
  say so: this is what Your plates' "select wells and change the target"
  is for, and the reader must never take the target from a column name
  alone.
- **No plate has standards or blanks.** Standard Curve Results is `N/A`
  everywhere and every well is `Unkn`.
- Cross-checks inside each plate: Cq Results, Summary and Plate View give
  the same Cq in all 453 wells (exactly equal); Melt Peak and Melt Summary
  agree in every well that has two peaks or fewer.

**Applied Biosystems, Design & Analysis 1.x layout** (Wang [D2]:
StepOnePlus, three `.xls`; Zenodo 11484200 [D3]: three `.xls`):
- Header lines are two cells, name then value (`Block Type`, `Chemistry`,
  `Experiment File Name`, `Instrument Type`, `Passive Reference`, and on
  the 384-well machines about thirty calibration lines), then the table
  under a `Well` row, then footer lines (`Analysis Type`, `Endogenous
  Control`, `RQ Min/Max Confidence Level`, `Reference Sample`).
- **StepOnePlus heads its Cq column `Cт` with a Cyrillic т (U+0442)**;
  the 384-well files head it `CT`. Values are stored at 32-bit
  precision (21.84121322631836).
- In the 384-well files `Well` is a number (1 to 384) and `Well Position`
  holds `A1`; the reader must take the position.
- No Cq is the text `Undetermined`, in blanks and in sample wells.
- Each target has its own threshold, often set by hand (`Automatic Ct
  Threshold` 0): 0.4 to 1.5 on Wang's plates. The methods must say each
  target's threshold, not one for the plate.
- **"ViiA 7" was the file name, not always the machine:** two of
  Zenodo's three files say `QuantStudio(TM) 6 Flex System` inside, and
  the third holds **four plates as four sheets** (`Plate 1` to `Plate
  4`) of one workbook. Sheets are plates.
- The machine's own flags arrive as columns: `HIGHSD`, `MTP` (more than
  one melt peak), `AMPNC` (a blank that amplified), `NOAMP`, `EXPFAIL`,
  `NOISE`, `THOLDFAIL`, `OUTLIERRG`. The four plates of the true ViiA 7
  workbook round every well to three decimals, while the machine's `Ct
  Mean` keeps full precision; the QuantStudio 6 files don't round.
- The machine's `Endogenous Control` was set to a gene being knocked down
  on two of Wang's plates: the footer is not to be trusted for which gene
  is the reference.

**Plain tables** (both labs' own CSV files) are **wide**: one row for each
sample, the Cq spread over columns (one column per gene in Kerwin's, one
per experiment in Wang's), with no well column. Kerwin's has old Mac line
endings (a lone CR); Wang's starts with a byte-order mark. A column chooser
that asks for "the well, the sample, the target and the Cq" cannot read
either.

**QuantStudio Design & Analysis 2.x, LightCycler 480 and RDML: no human
file was found** (as section 19 said). Each reader was tried on files
written for the trial in the maker's layout from real values (Wang's plate
as a 2.x text export, with a decimal point and with a decimal comma;
Kerwin's 36B4 plate as LightCycler 480 text in UTF-16; Kerwin's actin
plate as RDML 1.3), and read back well for well (84, 84, 75 and 75 equal).
They are **not seen on a real file**. The trial found one thing worth
keeping: a decimal-comma export separates its columns with `;`.

### RT-qPCR: the gates' first numbers

| Gate | Result |
|---|---|
| **Livak's Table 1** | **Pass.** Every printed number reproduced from the 24 values: brain 30.49 ± 0.15 and 23.63 ± 0.09, kidney 27.03 ± 0.06 and 22.66 ± 0.08, ΔCt 6.86 ± 0.17 and 4.37 ± 0.10, ΔΔCt −2.50 ± 0.10, kidney 5.6 times brain (5.3 to 6.0), and the "calibrator as exactly 1" variant (−2.50 ± 0.20, 4.9 to 6.5). Four of the means are exact halves (30.485, 23.625, 27.025, 4.365): the paper rounds them up, while a computer's ordinary formatting rounds them down and shows 30.48. The difference −2.50 comes from the unrounded means (−2.495); from the printed ones it is −2.49. |
| **geNorm** | **Pass.** On the bone-marrow samples, all 54 values of M that the NormqPCR 1.60.0 vignette prints, step by step from ten genes to the last pair, equal Sandhill-style R to three decimals (largest difference 0.00000005), in the same order; the last pair RPL13A and UBC at 0.3492712. The whole ranking of all ten genes, not only the first pair, is the vignette's in all five sample sets. V was worked out too, but the vignette prints no V to check it against. |
| **Kerwin, every well read** | **Pass.** 453 wells, Cq equal across the three Cq files of each plate; 67 of 75 β-actin values and every 36B4, PTEN and PTENP1 value equal the authors' own table to its two decimals. |
| **Kerwin, the six means** | **Pass from the authors' table; fail from the machine's files as written** (2 of 12 numbers miss). Worked from the authors' Cq table, their way, all six are the paper's to the third decimal; Sandhill's way (log scale, 100%, β-actin) gives 0.299, 0.875, 0.308 and 0.805, 0.311, 0.459 against 0.298, 0.883, 0.317 and 0.797, 0.287, 0.453 (within 0.4 to 8.3%). From the CFX files, siPTENP1 is 15.4% off for PTEN the authors' way and 20.6% off for PTENP1 Sandhill's way; the other two siPTENP1 numbers are 10.4% (PTEN, Sandhill's way) and 14.4% (PTENP1, the authors' way) off, and the remaining eight are within 7.4%. The cause is not the reader: **8 of the authors' 75 β-actin values are not in the β-actin file deposited** (off by up to 1.2 cycles, from a run that was not shared). The authors also removed one failed well (Cq 38.27 among 14.07 and 15.58) by hand. |
| **Kerwin, efficiency from standards** | **Not run:** no plate carries standards. |
| **Wang, every well read** | **Pass.** 189 sample wells equal the authors' table to eight decimals; 27 blanks read as no Cq. |
| **Wang, the knockdown** | **Pass.** 81.0% Sandhill's way (three ceRNAs, both cell lines), 78.5% the authors' way; the paper says 81%. |
| **The ViiA 7 and QuantStudio 6 files** | **Pass.** 1,126 wells on six plates read; every sample's mean and SD equal the machine's own `Ct Mean` and `Ct SD` (within 0.002 where the wells were rounded). |

### Western blot: what the files held

**Four of the six sets could not be fetched or held no originals:**
- **Starost [D4] and Radziwon [D6], on Dryad, could not be fetched.**
  Dryad's programs' route now asks for a signed-in account's key, and its
  plain download link answers "forbidden" to a program. **Pillai-Kastoori
  [D7], LI-COR's own study on Mendeley Data, sits behind a robot check.**
  Neither was worked around. This took both LI-COR Odyssey sets of the
  plan, and the gates for Starost's correlation and for the linear range.
- Two human sets on Zenodo, which allows plain downloads, were added in
  their place:
  - [D9]: LI-COR OdysseyClx blots from HEK293 cells, 700 and 800 channels.
    The paper's only cells are HEK293, checked in its methods.
  - [D10]: blots of fibroblasts from controls and from SMA type I patients,
    with a total-protein stain and the authors' per-lane numbers.
- Hundley [D8] (`.scn`) was left out, as question 6 says.

What each picture really is (48 TIFFs and 15 JPEGs):

| Set | What the files are | By the plan's rule |
|---|---|---|
| Lewis [D5] | four **16-bit grey** TIFFs, 2047 × 2047, 30,000 to 45,000 distinct grey levels; the highest value, 62,258, is one pixel in each, so nothing is saturated. The fifth, "BLOT1 raw image 7min", is 8-bit grey beside the 16-bit picture of the same blot. The ImageJ folder repeats four of them **byte for byte**, beside ImageJ's "Plots of …" pictures (8-bit grey). The rest are JPEGs. | the four 16-bit pictures measured; the 8-bit one and the JPEGs set aside |
| Kerwin [D1] | every exposure is an **8-bit colour** TIFF saved by ImageJ (the three colours differ), each cropped to its own size; the marker pictures are 8-bit colour with a transparency layer; Ponceau is JPEG or 8-bit colour. None is the imager's own file. | all set aside: only "This is the only picture I have" reaches them |
| LI-COR Odyssey [D9] | **8-bit grey stored as colour** (the three colours equal), saved by IrfanView, brightest value 225: a display range was applied. Not LI-COR's floating-point or 16-bit file. | set aside |
| SMA fibroblasts [D10] | 8-bit grey stored as colour, **with a transparency layer**, dark bands on light. The "total protein" picture is a photograph of the whole membrane with pen marks on it. | set aside |

**Four searches of Zenodo for public LI-COR Odyssey blots found none from
human samples in LI-COR's own format.** The Odyssey reader (16-bit floating point, values above 65,504
stored as infinity) has been tried only on a file written for the trial.

**tifffile against R's `tiff`:**
- All 48 TIFFs opened in both with the size their tags state. Every one
  gave the same pixel sum, maximum and count at the top value in both.
- For colour pictures, R's `tiff` ignores `as.is = TRUE` and returns
  values scaled to 0 to 1; they match once multiplied by 255.
- On files written for the trial, R reads 32-bit floating point correctly
  (only without `as.is`). It reads **16-bit floating point, LI-COR's kind,
  silently wrong**: no error, values near 0.5 in place of up to 60,000,
  and an infinite pixel lost.
- **Question 5's choice B (R alone) would misread Odyssey pictures** unless
  Sandhill decoded them itself. Choice A stands.

### Western blot: lanes, bands and the two backgrounds

The throwaway measurer followed sections 4 and 5:
- The column curve finds the lanes.
- Each lane's profile is taken across its middle four fifths.
- The band nearest a "click" (the strongest row, standing in for a person)
  is found in each lane, and its box runs from base to base.
- Both backgrounds are worked out: a ball under the profile with radius
  twice the tallest box (164 to 184 pixels on Lewis's pictures), and the
  median of a 3-pixel border above and below the box.

The authors' numbers are their ImageJ or Fiji areas. Each comparison is
lane against lane within one blot: r is the correlation, and the median
difference is that of each lane's share of the blot.

| Blot | Lanes | Protein | Under the profile | Around each box |
|---|---|---|---|---|
| Lewis gel 1 (16-bit) | 8 found | β-actin, 8 lanes | r 0.990, 3.2% | r 0.981, 2.2% |
| | | c-Myc, 5 lanes | r 0.996, 5.4% | r 0.992, 4.6% |
| Lewis gel 2 | 8 found; bands lean 42 rows | β-actin | r 0.996, 3.7% | r 0.999, 1.7% |
| | | c-Myc, 4 lanes | r 0.979, 6.5% | r 0.967, 10.5% |
| Lewis gel 3 | 9 found; **lane 9 marked Not used by hand** | β-actin | r 0.948, 5.0% | r 0.957, 4.9% |
| | | c-Myc | r 0.996, 7.3% | r 0.996, 6.0% |
| Lewis gel 4 | 8 found; bands lean **131 rows** | β-actin | r 0.946, 4.2% | r 0.951, 6.1% |
| | | c-Myc | r 0.996, 11.5% | r 0.948, 8.0% |
| SMA rep 1 (8-bit copy) | **hand route** (9 even lanes, lane 5 blank): bands touch | SMN | r 0.974, 18.1% | r 0.977, 18.2% |
| SMA rep 1 | hand route | NQO1 | r 0.861, 35.3% | r 0.870, 31.6% |
| SMA rep 3 | hand route; **the strongest row was a stain**, so the band needed a click | SMN | r 0.987, 23.2% | r 0.988, 19.0% |

- **On the 16-bit pictures both backgrounds agree with the authors about
  equally**: β-actin within 1.7 to 6.1%, c-Myc within 4.6 to 11.5%, r 0.95
  or more in 13 of 16 rows and at least 0.946 in all. Nothing here argues
  against question 7's answer (under the profile).
- **On the 8-bit display copies the numbers are rough, as section 3
  says.** All eight SMN control-lane bands, and NQO1's lanes 3, 4, 7
  and 8, have pixels at the darkest value (161 to 2,535 in a band), the
  copy's own saturation. The median differences are 18 to 35%.
- **The measurer was tuned on these answers.** It was changed three times
  while its numbers were being compared with the authors': where the
  c-Myc click lands, following the band from lane to lane, and the height
  of the box. So the table shows that the method *can* match the authors,
  not that it does without help. Juanjose's own blot is the first test
  that was not seen beforehand.
- **Hand steps:**
  - 4 of 7 blots needed one on the lanes: 1 lane marked Not used, and 3
    used the "how many lanes" route.
  - 1 needed the band clicked away from a stain.
  - On 2, the bands leaned and had to be followed from lane to lane. The
    plan describes a slanting gel, but not bands that lean across lanes
    that stand straight.
- **Faint bands (Lewis):**
  - The plan's mark (a band under three times its background's noise,
    measured at the row where the band should be) flags 6 of the 8
    zero-hour c-Myc lanes.
  - Adding "or under a tenth of the same band in its strongest lane"
    flags all 8. Neither rule flags any 24-hour or tet-free band.
  - **The gate fails as written (6 of 8).** The second rule was made up
    after seeing these lanes: it is a proposal to try on other blots, not
    a pass.

| Gate (section 19) | Result |
|---|---|
| **Reading** | **Pass.** All 48 TIFFs open with the size and bit depth their tags state, in tifffile and in R's `tiff`, with equal pixel sums and equal counts at the top value; the 15 JPEGs are set aside as display copies. |
| **Kerwin's ratios** | **Not run** (below). |
| **Kerwin's exposures** | **Not run** (below). |
| **Starost's correlation** | **Not run:** not fetched. As a stand-in, Lewis's 16-bit blots reach r 0.946 to 0.999 and medians of 1.7 to 11.5% with both backgrounds, after the tuning said above; the SMA display copies reach r 0.86 to 0.99, with medians of 18 to 35%. |
| **Lewis's faint band** | **Fail as written:** 6 of the 8 zero-hour lanes flagged. |
| **The linear range** | **Not run:** LI-COR's study was not fetched. |
| **Made-up pictures** | **Not run:** the tests write them in phase 3. |

**Not run:**
- **Kerwin's ratios and exposures.** The pictures are 8-bit colour copies,
  each cropped differently. The authors measured mean grey levels (0 to
  255) in boxes and did not say which exposure. Their own sheet gives the
  published 0.41 only when repeat 5's zero is left out (0.33 with it), and
  0.65 with all five. The 0.17 matches neither (0.16 and 0.19).
- **Starost's correlation, and the linear range** (not fetched).
- **The made-up pictures**: the tests write them in phase 3.

### Changes the plan needs

Two gates fail as written: Kerwin's six means from the machine's files,
and Lewis's faint band. By section 19's rule, building stops there, so
**phase 1 waits for Juanjose's word** on the changes below.

For RT-qPCR (phases 1 and 2):
1. **Never take the target from the Target column alone.** Your plates
   should spot the Kerwin pattern, sample names in `Target` and well
   numbers in `Sample`, and offer one action that swaps them, with the
   target typed once for the plate. It also needs a quick "these wells are
   another target" for a few wells.
2. **Read the formats as they are:**
   - CFX: the replicate number in `Content` (`Unkn-1`); melt peaks from
     Peak Results, not Summary; `None` as no peak.
   - Applied Biosystems: `Well Position` over `Well`; one plate per sheet;
     the Cyrillic `Cт`; a threshold for each target; the machine's flags
     listed above; `Endogenous Control` in the footer ignored.
   - Text exports: `;` with decimal commas; UTF-16 text; files with only a
     CR at each line end.
3. **Plain tables are wide.** The column chooser must also take "one Cq
   column for each target" and "one Cq column for each replicate", not
   only one row per well.
4. **Show numbers rounded half up, as papers print them**, or with one more
   digit. Otherwise a table can differ from the paper by 0.01 on an exact
   half.
5. **A rule for three wells that all disagree.** Kerwin's failed well
   (38.27 beside 14.07 and 15.58) falls outside section 12's rules, since
   its two partners differ by 1.5 cycles. Proposal: a well more than 3
   cycles from both of the others is suggested for leaving out, whatever
   the others do.
6. **The Kerwin gate:**
   - Work the six means from the authors' Cq table and the machine's files
     both, and say that 8 β-actin values differ between them.
   - The efficiency gate needs another CFX export with standards: none of
     Kerwin's plates has them.

For Western blot (phases 3 and 4):

7. **Most shared "raw" blots are display copies.** Of the six sets, only
   Lewis's are an imager's originals, so the phase 3 and 4 gates rest on
   Lewis. Juanjose's own Odyssey export (the TIFFs of an Image Studio zip
   export) is needed before phase 3 (see the questions).
8. **Rules to add to Your blots:**
   - A colour picture whose three colours are equal is read as grey (and
     is still a display copy at 8 bits).
   - A transparency layer is never counted.
   - On a dark-band 8-bit copy the saturated value is 0, not 255.
   - Two files with one SHA-256 are one picture.
   - ImageJ's "Plots of …" pictures are not blots.
9. **Bands that lean:** Bands follows a band from lane to lane, not along
   one row.
10. **The faint mark** becomes "under three times the noise, or under a
    tenth of the same band in its strongest lane" (**proposal**, to be
    tried on other blots first, since it was found on these).
11. **Test data:** [D9] and [D10] join section 19's table, and Starost,
    Radziwon and Pillai-Kastoori are marked "needs a hand download". The
    linear-range gate waits for Pillai-Kastoori's zips or Juanjose's own
    dilution series.

### Questions from phase 0

1. **Juanjose's own files.** One Odyssey export from the lab (Image
   Studio's export of a human blot: the zip, or the TIFFs inside it), and
   one CFX export of a human plate that has standards and blanks. Phases 1
   and 3 then test the formats the lab really uses; no public file covers
   either.
2. **The three sets a program can't fetch** (Starost and Radziwon on
   Dryad, Pillai-Kastoori on Mendeley Data): download them by hand at
   phase 3's end, or leave them out and let Lewis's blots and Juanjose's
   own carry the Western gates.
3. **The changes above,** in particular the faint mark (10), the rule for
   three wells that all disagree (5), and swapping Sample and Target
   (1).

### Sizes

- Downloads at their peak: 348 MB, all in one temporary folder.
- The throwaway Python and R: 406 MB.
- The throwaway scripts, with a small Rust program built only to check
  that the daemon's `calamine` opens the CFX files: 100 MB.
- About 0.85 GB in all, deleted when the trial ended.

### Test data added for phase 0

- [D9] Waschbüsch and others 2021, EMBO Reports, "Structural basis for the specificity of PPM1H phosphatase for Rab GTPases": <https://doi.org/10.15252/embr.202152675>; blots at <https://doi.org/10.5281/zenodo.4744783> and <https://doi.org/10.5281/zenodo.4744788>. CC BY 4.0. Read (the methods name HEK293 as the only cells).
- [D10] Zenodo 19068621, "Western blot and MTT datasets supporting NRF2 activation by omaveloxolone in SMA type I human fibroblasts" (2026): <https://doi.org/10.5281/zenodo.19068621>. CC BY 4.0. Read.

## Juanjose's answers to phase 0 (2026-12-08)

Asked on one page as Q1043–Q1051:
1. (Q1043) The changes above that had no question of their own are
   approved: 2, 3, 4, 6, 7, 8, 9 and 11.
2. (Q1044) Change 1 is added: one action swaps Sample and Target, with the
   target typed once for the plate, and a few wells can be marked as
   another target.
3. (Q1045) Change 5 is adopted: a well more than 3 cycles from both of the
   others is suggested for leaving out, whatever the others do; the person
   still ticks it.
4. (Q1046) Change 10 is tried first: the Western blot screens use the new
   faint mark labelled as a trial until it has been tried on other blots
   (Juanjose's own Odyssey pictures and the hand-downloaded sets); the
   rule is settled after that.
5. (Q1047) His own Odyssey and CFX files come later. Phases 1 and 3 go on
   with the public files, and his files join the gates when they arrive.
6. (Q1048) Juanjose downloads Starost, Radziwon and Pillai-Kastoori by hand
   at phase 3's end.
7. (Q1049–Q1051) Phase 1 (RT-qPCR: the plates and their checks) starts
   now, on Claude.

## Phase 1's changed screens (2026-12-08)

Drawn before phase 1 is built, as section 20 asks, for the screens that
phase 0's answers change. `ui/western-qpcr/build.py` makes them beside
the approved drawings, which stay as they were; the page for Juanjose,
in Chinese, is
[`phase1-screens-page.html`](ui/western-qpcr/phase1-screens-page.html).
The made-up study is the approved one, on a Bio-Rad CFX: six plates, one
target each, as Kerwin's were. Every number is shown rounded half up
(change 4); the tables written to files keep every digit.

| Drawing | What it shows |
|---|---|
| `plates-swap` | Your plates on six CFX exports whose Target column holds the samples and Sample column the well's place in its group (change 1, Q1044): one box asks Swap Sample and Target or Keep Them as Read, with each plate's target typed once, guessed from the file's name and marked Guess; the CFX's replicate groups in `Content` agree |
| `plates-another` | After the swap: three wells on plate 1 that melt 2 °C from the plate's target and give one sample three wells too many, selected, and These Wells Are Another Target… with its name typed |
| `table-targets` | The plain table's column chooser on a wide table (change 3): Laid out as One row per well, One column per target or One column per replicate; each column's role and target; the first wells as Sandhill reads them; no plate drawn without a well column |
| `table-replicates` | One column per replicate: the step asks whether the columns are one sample's wells measured again or separate experiments, since that decides what one sample is, and waits for the answer |
| `replicates-far` | Replicates and blanks with change 5 (Q1045): a well 9.7 cycles or more from both partners, which differ by 1.51 themselves, suggested for leaving out; the two left keep section 12's warning for two wells that disagree |

Questions on the page, waiting for Juanjose:

1. (Q1052) Does Continue wait until Sample and Target are swapped or kept
   as read? Recommended: yes.
2. (Q1053) How are wells of another target pointed at? Recommended: by
   both clues, more wells than the other samples and a melt peak more
   than 1 °C from the target's median, with the target named (marked
   Guess) when the peak matches another plate's target.
3. (Q1054) Is a table's layout guessed from its headings and marked
   Guess, or always chosen by the person? Recommended: guessed.
4. (Q1055) With one Cq column per replicate, is the person always asked
   whether the columns are wells or experiments, or is it guessed from
   the headings? Recommended: always asked.
5. (Q1056) Are the screens approved, and phase 1 built?

### Juanjose's answers to phase 1's screens (2026-12-08)

He took every recommendation and approved the five screens:
1. (Q1052) Continue waits until Sample and Target are swapped or kept as
   read.
2. (Q1053) Wells of another target are pointed at by both clues: more
   wells than the other samples, and a melt peak more than 1 °C from the
   target's median; when the peak matches another plate's target, that
   target is filled in, marked Guess.
3. (Q1054) A table's layout is guessed from its headings, marked Guess,
   and confirmed by the person.
4. (Q1055) With one Cq column per replicate, the person is always asked
   whether the columns are one sample's wells or separate experiments.
5. (Q1056) Approved, with the line that tables written to files keep
   every digit and only what is shown is rounded. Phase 1 is built from
   these screens.

## Phase 1: built (2026-12-08)

RT-qPCR's first four steps, as section 20 and the approved screens say,
with phase 0's changes 1 to 6.

- **Proto:** the kind `Rtqpcr` with its seven steps (`Plates`, `Targets`,
  `Samples`, `WellChecks`, then `ReferenceGenes`, `CompareGroups` and
  `Report`, drawn faint until phase 2), the record `GuidedQpcr`, and the
  calls `FindQpcr` to `SaveQpcrWells` (`crates/proto/src/qpcr.rs`).
- **Daemon** (`crates/daemon/src/quick/qpcr/`): the readers (CFX first,
  Applied Biosystems 1.x, QuantStudio 2.x, LightCycler 480, RDML, plain
  tables), the record, Your plates' checks, the standard curve with its
  95% interval, and Replicates and blanks. The person's changes are kept
  apart from what was read and applied on top of it, keyed by plate and
  well, so reading the files again gives the same plates. No R runs.
- **App:** RT-qPCR under Images, blots and qPCR in Start an Analysis, and
  the four pages (`app/src/quick/guided/qpcr/`).
- **Checks:** 33 reader tests (7 of them property tests), 20 tests of the
  record, checks and standard curve (2 property tests), a test through
  the daemon's requests on made-up CFX files, and 11 app tests without a
  window (Start an Analysis and the four pages). Each fix the gates
  found has a test of its own on made-up files, so it is checked on
  every run, not only with the public files.

### The reading gates

Run on the public files fetched into one temporary folder, deleted after
each run (`crates/daemon/src/quick/qpcr/read/gates.rs`, off by default,
pointed at the folder by `SANDHILL_QPCR_GATES`). Each compares Sandhill's
reading with something it did not make. **All pass.**

| Gate | Result |
|---|---|
| **Kerwin's CFX files** | 453 wells on 6 plates, every Cq equal to the run's own Quantification Summary and Plate View in every well. Sample and Target swapped on all 6. The authors' table to two decimals: 36B4, PTEN and PTENP1 75 of 75, β-actin 67 of 75 (the 8 phase 0 found missing from the deposited file). The authors' own wide table read as 300 wells: 25 samples, 4 targets. |
| **Kerwin through Your plates** | An analysis made from the folder, each plate swapped with the gene its file's name gives: the three wells of one sample measured with another primer pair (H1 to H3, 89.5 °C) pointed at, with Actin guessed (Q1053). |
| **Wang's StepOnePlus files** | 189 of 189 sample wells equal to the authors' table to eight decimals; 27 of 27 blanks read as no Cq. The authors' table read with one Cq column per experiment, no wells until Q1055 is answered, then 234 wells and 30 samples. |
| **The ViiA 7 and QuantStudio 6 files** | 1,126 wells on 6 plates; every sample's mean and spread within 0.0005 of the machine's own Ct Mean and Ct SD (the gate allows 0.002). |
| **Juanjose's own CFX export** | Waits for his file (Q1047): a `juanjose-cfx/` folder beside the others runs it, every well against the run's Summary, the blanks read, and the standards' efficiency printed to compare with the file's own Standard Curve Results. |

**What the real files showed, and what was changed:**
- A gene guessed from a file's name took a machine's serial number
  (`20160711_122845_CT017641_PTEN` gave CT017641): a token with five
  digits or more is never a gene now.
- Neither lab's own wide table was recognised: Kerwin's columns are
  named `Cq_36B4`, `Cq_Actin`; Wang's `Repeat 1` to `Repeat 3`. A Cq
  column named for its gene, in any case, and "repeat" are read now.
- Both tables name a sample by two columns: a condition and the number
  of its experiment (Kerwin's), a cell line and a condition (Wang's). A
  table's columns can now be an experiment, and several can be the
  group.
- A gene's own wells can melt over several degrees (Kerwin's PTENP1, 76
  to 85 °C), which hid the extra wells: the clue now groups a sample's
  wells by their melt peaks and points at the group the size of the
  extra wells, apart from the gene's usual peak.
- A folder holds other spreadsheets (Kerwin's RNA concentrations, an
  early attempt): Not a Plate sets one aside, so it never stops
  Continue.
- Kerwin measured PTENP1 twice, on two plates; every sample then has 6
  PTENP1 wells, and Your plates says the gene is tied across its two
  plates by 25 samples.

**Not built in phase 1:**
- Add Plates…, to bring more exports into an analysis;
- the melt curves themselves (only their peaks are read);
- bringing back a well omitted on the machine (section 10): it stays
  left out, with that reason;
- typing a standard's amount, and the Calibrator role;
- the efficiency gate on a real file, which waits for Juanjose's CFX
  export with standards.

## Phase 2: built (2026-12-08)

RT-qPCR's answer, as section 20 and the approved drawings
(`reference-genes`, `fold-change`) say: Reference genes, relative
expression, Compare groups with its figures and their options, and the
Report with its methods, the MIQE list, slides and scripts. Juanjose
started it on 2026-12-08 (Q1060); the Mac app is built after ChIP-seq's
phase 1 lands (Q1059).

- **Proto:** the call `SaveQpcrReferences`; the request `QpcrCompare`
  with `QpcrCompareSettings` (the image Guide's `ImageComparison`); four
  figures (`QpcrReferenceCq`, `QpcrStability`, `QpcrByGroup`,
  `QpcrFoldChanges`) with their options, the new one being Bars
  (`QuickFigure.bars`, Q1031); the warnings that stay
  (`qpcr_lasting_warnings`, Q1027 and Q1028).
- **Daemon:** `quick/qpcr/expression.rs` (each sample's mean Cq,
  geNorm's M and V, the shift of each reference gene against the
  others, relative expression), `quick/qpcr/reference.rs` (the step,
  its checks and three tables: `reference-genes.tsv`, `stability.tsv`
  and, on Continue, `samples.tsv`), `quick/qpcr/report.rs` (the steps'
  explanations, the plates' methods, the wells left out, the MIQE
  list). The report, slides and scripts are the Bulk Guides' own,
  opened to RT-qPCR.
- **R:** `assets/quick/qpcr.R`, loaded beside `quick.R`: the tests and
  the four figures. Writes `fold-changes.tsv` and a Prism table for
  each target (`results/qpcr/prism/`).
- **App:** the Reference genes and Compare groups pages
  (`app/src/quick/guided/qpcr/answer*.rs`), the Bars choice in Options…,
  the Report step as the Bulk Guides'.
- **Checks:** 7 unit tests of the sums (2 property tests: loading
  changes no relative expression; M ignores how much each sample gave),
  1 of the control group's guess, 1 of the slides and scripts, the
  daemon's request test carried through Reference genes and the report,
  3 tests of the tests and figures in R (answers worked out
  beforehand), 1 of Compare groups through the daemon in a real R
  session, 6 app tests without a window. Since 2026-12-09 the R tests
  read packages only from a library of their own (`R_LIBS_USER` and
  `R_LIBS_SITE` both set): on a Mac whose R keeps Juanjose's packages in
  its own site library they skip, with a message, until a test library
  with ggplot2, emmeans and jsonlite is given.

### The gates

Run on the public files fetched into one temporary folder, deleted by
its path after each check (`crates/daemon/src/quick/qpcr/read/gates.rs`,
off by default, `SANDHILL_QPCR_GATES`). **All pass.**

| Gate | Result |
|---|---|
| **Livak's Table 1** | Every printed number from the 24 values: brain 30.49 and 23.63, kidney 27.03 and 22.66, their SDs, ΔCq 6.86 and 4.37 (± 0.17 and 0.10), ΔΔCq −2.50, kidney 5.6 times brain (5.3 to 6.0). |
| **geNorm** | On the bone marrow, all 54 values of M the NormqPCR 1.60.0 vignette prints, step by step, equal to three decimals and in its order (largest difference 0.00000005); the ranking of all ten genes the vignette's in all five sample sets; V for the bone marrow within 0.005 of the vignette's Figure 3(a), read by eye (V2/3 0.114 to V9/10 0.076). |
| **Kerwin's six means, from the authors' table** | Both ways within 15% of the paper: the authors' way (their `Study_1_Protocol_3_Analysis.R`: 2^−Cq averaged, the ratio to β-actin, the groups' mean ratios against siLuc) equal to the paper's third decimal; Sandhill's way 0.299, 0.875, 0.308 and 0.805, 0.311, 0.459 (0.4% to 8.3% off). |
| **Kerwin's six means, from the machine's files** | Walked through every saved step (each plate swapped, the three wells of another primer pair marked as β-actin, β-actin the only reference gene, the authors' one removal left out). The 8 β-actin wells whose Cq isn't the table's are listed: siPTENP1 in experiment 1 (D11, D12: 17.22 and 17.35 against 16.10 and 16.14), siPTEN/PTENP1 in experiment 1 (F1 to F3, 0.28 to 0.41 cycles) and untransfected in experiment 2 (A4 to A6, 0.05 cycles). With every Cq rounded to the table's two decimals and those 8 put in, the machine's files give the table's six means exactly, both ways: they are the whole difference. With the wells the table holds (the other runs and H1 to H3 left out), the files give 0.299, 0.975, 0.294 and 0.803, 0.346, 0.437 Sandhill's way (up to 20.6% off), as phase 0 found; with every well, 0.328, 0.998, 0.316 and 0.686, 0.322, 0.384. |
| **Wang's knockdown** | From the authors' table, which holds the StepOnePlus files' own numbers (phase 1's gate): 81.0% Sandhill's way over the three ceRNAs in both cell lines, 78.5% the authors' way; the paper says 81%. |
| **Efficiency from a real standard curve** | Waits for Juanjose's own CFX export with standards: `juanjose-cfx/` beside the others runs it. |

**What the files showed:**
- Kerwin measured PTEN and PTENP1 twice, on two runs each; the authors'
  table holds one run of each (`20160711…_PTEN` and `PTENP1 Primer
  Plate_Run2`). Sandhill averages every well it is given, so from the
  files as read both runs count: a person following the paper leaves
  the other run's wells out in Replicates and blanks, with a reason.
- The three wells of another primer pair on a PTENP1 plate (H1 to H3)
  are siLuc's β-actin in experiment 5 measured again (15.15 to 15.21),
  after its first measure failed (38.27). The authors kept the first
  measure's other two wells; Sandhill uses all five once they are
  marked as β-actin.
- Wang's wild-type cells' β-actin isn't among the StepOnePlus files
  shared, and both files name their samples alike (`R1SINC`) without
  the cell line, so the knockdown is worked from the authors' table.

### How it differs from the plan and the drawings

- **The sums are in the daemon, the tests and figures in R.** Section
  20 put relative expression and geNorm in `qpcr.R`; they are in Rust,
  where the gates check every digit without R. So `00-whole-analysis.R`
  runs Compare groups again from `samples.tsv`, and says Sandhill worked
  that table out from `wells.tsv`.
- **R starts once Replicates and blanks is done.** The first four steps
  need none; R reads no export as a table when it starts.
- **Holm's adjustment is across every comparison shown**, all targets
  together (the drawing's "adjusted for the 6"), where the image Guide
  adjusts each comparison across its measures.
- **The interval is the 95% interval of the mean**, never mean ± SD,
  and the reference group's samples keep their spread around 1.
- **Dunnett's comparisons use emmeans alone** (its multivariate t);
  multcomp isn't needed. Its p comes from mvtnorm's random method, so
  each target has a fixed seed made from its name, and the session's own
  random numbers are put back: the same table always gives the same p
  (2026-12-09, found by the statistics plan's phase 0; the exact method
  comes with that plan's engine in its phase 2).
- **The efficiency pills** in Compare groups say where each target's
  efficiency comes from; choosing another opens Targets, where it is
  changed.
- **Change…**, not drawn, is a card above the figures, built from the
  image Guide's settled tests: the reference group, matched samples
  (pairs or blocks, when Your samples names an experiment) and
  Dunnett's or every pair (Tukey's); the rank tests and the mixed model
  aren't offered for qPCR.
- **Gene names aren't in italics** in the pages' tables, as drawn:
  Sandhill's interface has no italic text yet. The figures and the
  report keep them plain too.
- **Each target's threshold (Q1026)** is in the methods when the export
  states it, as Applied Biosystems' do. Kerwin's CFX Manager 3.1
  exports state none (phase 0 read every sheet), so for a CFX the
  methods say the threshold isn't in the exports. Whether CFX Maestro's
  exports state it shows on Juanjose's own file (`juanjose-cfx/`).

### Not built in phase 2

- NormFinder (section 13 leaves it for later);
- the raw curves as an RDES table, and calibrating between plates
  (phase 5);
- an install kit naming emmeans (added on 2026-12-09: the Statistics
  kit, with emmeans, multcomp and mvtnorm);
- the efficiency gate on a real file (Juanjose's CFX export).

## Phase 3: built (2026-12-09)

Western blot's pictures, lanes and bands, as section 20 and the approved
drawings (`blots`, `lanes`, `bands`) say, with phase 0's changes 7 to
11. Juanjose started it on 2026-12-09 (Q1088). Normalise, Compare groups
and the Report come with the next phases: their rows in the step list
stay faint, and R doesn't start for a Western blot yet.

- **Proto:** `crates/proto/src/blots.rs` (the record `GuidedBlots`: the
  pictures read, the person's answers kept apart from what was guessed,
  the membranes and their lanes, Your samples, the bands asked for, the
  hand fixes, the bands and the total protein measured); the kind
  `WesternBlot` with its steps; the calls `FindBlots`, `CreateBlots`,
  `ReadBlots`, `AddBlotPictures`, `SaveBlots`, `FindBlotLanes`,
  `SaveBlotLanes`, `SaveBlotSamples`, `MeasureBlotBands` and
  `ReadBlotProfile`.
- **Daemon:** `assets/quick/blots/blots.py`, run with sandhill-imaging's
  Python (reading, the pictures shown, lanes, bands);
  `quick/blots/` (finding the pictures, the guesses from the names, the
  record and its checks in plain words). It writes
  `results/blots/pictures.tsv`, `lanes.tsv`, `sample-groups.tsv` and
  `bands.tsv` (every digit kept), and each lane's profile for the page.
- **App:** Western blot in Start an Analysis's "Images, blots and qPCR";
  the four pages (`app/src/quick/guided/blots/`); the check aid's
  `guide blots-…` commands.
- **Checks:** unit tests of the guesses from file names, the sizes from
  the marker and the words; 2 tests through the daemon's own requests on
  made-up pictures, read with the test's picture Python (a figure's copy
  set aside, a figure's copy measured only when ticked, the lanes found
  and placed by hand, Confirm, Your samples, the bands with both
  backgrounds and a hand fix, Straighten…, Add Pictures…); the made-up
  gate as a test; the public gates (below); 15 app tests without a
  window, and Start an Analysis's bench kinds test extended. The pages were also driven in a test window (a debug build
  with its own home folder and background program) and drawn in Light
  and Dark.

### The gates

The made-up pictures are written by the test itself; the public files
were fetched into one temporary folder and deleted by its path after
each check (`crates/daemon/tests/blot_gates.rs`; the public ones run
when `SANDHILL_BLOT_GATES` names the folder, and
`tests/blot_gates/fetch.py` fetches the sets that need no hand
download). **All pass.**

| Gate | Result |
|---|---|
| **Made-up pictures** | Every lane found (10 of 10 on each). Each band within 2% on the flat ground and 5% on the others, under the profile and around the box: flat 0.41% and 1.85%, sloped 0.57% and 2.49%, uneven 0.83% and 2.19%; each ratio within 0.7%. Lanes at a slant of 0.05 found leaning 0.040, the marker lane named, only the saturated band flagged, the others within 0.37%. Bands that lean followed lane to lane (0.38%). LI-COR's float16 with an infinity counted as 2 saturated pixels; a dark-band copy's 400 pixels at 0 counted; equal colours read as grey and the transparency layer dropped. |
| **Reading** | 143 TIFFs of the four sets (Lewis 15, Kerwin 83, [D9] 4, [D10] 41): each opens with the size and bit depth its file states, and the saturated pixels Sandhill counts equal a plain count of pixels at the top value in every one. |
| **Lewis's faint band** | With the trial rule (Q1046): the 0-hour c-Myc band flagged in all 8 zero-hour lanes, no 24-hour or tet-free band flagged; 8, 8, 9 and 8 lanes found, as phase 0 found. β-actin, clicked too, shows where c-Myc should be: every lane's c-Myc box sits 95 to 118 rows above it, missing band or not. |
| **Starost, Radziwon, Pillai-Kastoori** | Wait for the hand downloads (Q1048): `starost/`, `radziwon/` and `pillai-kastoori/` beside the others join the reading gate. |
| **Juanjose's Odyssey pictures** | Wait for his export (Q1047): `juanjose-odyssey/` beside the others joins the reading gate. |

**What the gates don't show:** the trial faint rule and the way a band
is followed were both tuned on Lewis's lanes (phase 0, and again here),
so the pass shows the rule can mark them, not that it is right on other
blots: Q1046 settles it once it is tried on others. Kerwin's ratios,
Starost's numbers and the linear range need Normalise: they are the next
phase's gates.

### How it differs from the plan and the drawings

- **The blot view draws the pictures Sandhill writes for looking** (at
  most 1,600 pixels across, dark bands on light or as saved), not the
  image view: every number comes from the imager's own pixels. A tall
  picture is drawn squeezed down its length, as the drawings show it,
  and the view scrolls across when the lanes need room for their names.
- **Lanes** are found as an evenly spaced comb fitted to the picture's
  column curve, not hill by hill, so a lane beside a saturated band or
  a marker isn't lost. A lane with nothing in it (the drawings' two
  empty lanes) has nothing to find: Add a Lane or How Many Lanes?
  places it. **How Many Lanes?…** is a button under the view, beside
  Paste the Loading Order… and Straighten…, which the drawing shows
  alone (section 4 makes it a first choice).
- **Under the lane's profile:** the bands are bridged over first (a line
  from dip to dip) before the ball rolls under the profile, its radius
  twice the tallest box; without the bridge a wide band lifted its own
  background on uneven ground.
- **A band is followed lane to lane** by each lane's lean against its
  neighbour, found by matching their profiles over every band near the
  row; so where the band is missing (the faint 0-hour c-Myc) its box
  still sits where the band would be.
- **The faint mark** is the trial rule (Q1046), and its warning says so.
- **"Confirm the Lanes and Samples"** settles Your samples too, one
  experiment counted as one sample until Your samples says otherwise.
- **Hand fixes** drag a box's edges on the lane's profile; each is kept
  and listed under "Fixed by hand" with Undo. A box isn't dragged on the
  picture.
- **Add Pictures…** links another folder's pictures (a picture already
  there by its SHA-256 is skipped; a name already taken goes under the
  folder's own name) and reads them all again.
- **Straighten…** turns the pictures shown as well, so the lanes drawn
  on them line up.
- **The header** says "Western blot · 1 membrane, 4 pictures": the
  drawings' "human" and "on This Mac" aren't in the record yet.

### Not built in phase 3

- Normalise, Compare groups, the figures and the Report (the next
  phases);
- section 5's other checks: two peaks where one was asked for, a band at
  the picture's edge, a band wider than its lane, a box much wider or
  narrower than the others;
- a dilution series marked in Lanes, and the marker read from the
  white-light picture;
- several exposures: the longest one without a saturated pixel anywhere
  in the picture is suggested, not "in a band";
- the gates on Starost, Radziwon and Pillai-Kastoori, and on Juanjose's
  Odyssey pictures.

## Phase 4: built (2026-12-09)

Western blot's answer, as section 20 and the approved drawings
(`normalise`, `western-figure`) say: Normalise with its checks, several
blots with the experiment as a block, Compare groups as RT-qPCR's, the
blot for a figure and the uncropped blots, and the Report with its
methods, the journals' table, slides and scripts. Juanjose started it on
2026-12-09 (Q1123); the Mac app is built after it (Q1124).

- **Proto:** the calls `SaveBlotNormalise` and `MakeBlotFigure`;
  `BlotNormalise` and `BlotFigure` in the record; `QpcrCompareSettings.blots`,
  `QpcrPlotSettings.measure` and `fixed`; the figures `BlotLoading` and
  `BlotHousekeeping`; the fixed point as a group test
  (`ImageGroupTest::Fixed`).
- **Daemon:** `quick/blots/normalise.rs` (each band against its lane's
  loading control, the checks, `normalised.tsv`, `loading.tsv`,
  `samples.tsv`), `quick/blots/figure.rs` (the strips, the lanes and
  the cuts) and `quick/blots/report.rs` (the explanations, the pictures'
  methods, the warnings that stay, the figure, the uncropped blots, the
  journals' table). The report, slides and scripts are the Bulk Guides',
  opened to Western blot as they were to RT-qPCR. A save of the whole
  record keeps the daemon's Western blot part.
- **R:** Compare groups is `assets/quick/qpcr.R` in a blot's words;
  `assets/quick/blots.R` draws Normalise's two figures.
- **Python:** `assets/quick/blots/blots.py` gains `figure` and
  `uncropped` (matplotlib, in sandhill-imaging).
- **App:** the Normalise and Compare groups pages
  (`app/src/quick/guided/blots/answer*.rs`); the Report is the Guide's
  own; R starts with Normalise; the check aid's `blots-divide`,
  `blots-show`, `blots-change` and `blots-figure-options`.
- **Test setups:** Sandhill's installer made its own R (r-base 4.5.3
  with the core and Statistics kits) and sandhill-imaging inside the
  build folder; `SANDHILL_TEST_RSCRIPT` names that R to the tests and,
  as `SANDHILL_TEST_ARK` names ark, to a test daemon. Juanjose's R and
  Python were never used. With it the R tests run on this Mac again:
  RT-qPCR's four, two for blots (blocks, the fixed point and the
  paired case against answers worked out beforehand; every figure), and
  two through a real R session (RT-qPCR's and a blot's).
- **Checks:** 3 unit tests (a modified protein's own total,
  housekeeping names, the numbers said), the daemon's made-up blot test
  carried through Normalise (ratios within 3%; total protein suggested
  because GAPDH ran out of range), the blot figure, the report and two
  rules of the record, and 4 app tests without a window (both pages as
  drawn, the requests in a blot's words, the figure's cache).
- **A test window** (a debug build with its own home and background
  program in the build folder, closed after its pictures) walked a
  made-up blot shaped like the drawings through Normalise, Compare
  groups and the Report, in Light and Dark. It found five faults, all
  fixed: a change sent before the record was read again; Normalise's
  Continue dropping its figures from its outputs; a whole-record save
  that could overwrite the blot record; Normalise's figures read only
  after Continue; R's progress and errors hidden by the blot footers.

### The gates

| Gate | Result |
|---|---|
| **Made-up blots, through Normalise** | Pass: every PSA ÷ total protein within 3% of the planted ratio; GAPDH's saturated lane 7 named, so total protein is suggested. |
| **Kerwin's ratios** | **Fails as written** (below). |
| **Starost's correlation** | **Not run:** the files aren't downloaded yet (Q1048). Its reader for the authors' Excel sheets waits for one look at a real file. Run later the same day: it fails as written ("The hand-downloaded gates", below). |
| **The faint mark on other blots (Q1046)** | **Not tried:** no new blot arrived. Lewis's lanes are where the rule was found, so they don't count. |

**Kerwin's ratios.** `tests/blot_gates.rs` runs the calls a person
makes on the 16 exposures of the five repeats: each picture is one of
ImageJ's 8-bit colour copies, cropped to its own size, so each is "the
only picture I have" and its own membrane; each holds HSP90 above PTEN
(named "HSP90, PTEN"); the lanes are found, or counted by hand when they
aren't; both bands are clicked in the siLUC lane; Normalise divides by
HSP90; then, as the authors did, each blot's lanes are divided by its
siLUC lane and the five repeats averaged. The measurer was not changed
for Kerwin.

| Exposures used | siPTEN (paper 0.41) | siPTENP1 (0.65) | both (0.17) |
|---|---|---|---|
| The rule's (the longest without a saturated band: 60 s in every repeat) | 0.56 | 153 | 10.4 |
| The middle one of each repeat (10 or 20 s) | 0.195 | 0.576 | 0.048 |

The experiment as a block gives 0.14, 0.47 and 0.03 on the middle
exposures. Why it fails:
- **Saturation can't be seen on a display copy:** ImageJ's copies put no
  pixel at the darkest value, so the 60-second pictures, black where the
  bands are, pass the rule; one of them gives 763 for siPTENP1.
- **Sandhill's lanes were found on only 4 of the 16 copies;** the other
  12 were counted by hand (How Many Lanes?).
- **PTEN is barely there at 5 seconds,** and the authors don't say
  which exposure they measured (phase 0).
- The authors' own sheet gives 0.41 only without repeat 5 (0.33 with
  it), and its 0.17 matches neither way (0.16, 0.19).

### How it differs from the plan and the drawings

- **Two proteins on one picture.** Kerwin's and Lewis's pictures each
  hold two proteins at different heights, so a picture's "shows" can
  name its bands from the top, separated by commas ("HSP90, PTEN"); each
  band then takes its own name, and a housekeeping protein's name makes
  it a loading control. The drawings show one protein per picture.
- **Normalise** shows its table one protein at a time ("Table of" pills)
  and, with more than one membrane, a Membrane column; its Change…
  chooses the group the folds are of. Each fold is of the reference
  group's geometric mean on the same membrane. Since 2026-12-23 (Juanjose)
  that group is Compare groups' control too, whichever page it is chosen on
  (`docs/decisions/window.md`).
- **Exposures:** among pictures of one protein on one membrane,
  Normalise uses the longest exposure whose bands of that protein hold
  no saturated pixel (phase 3 chose by the whole picture), and says so.
- **Compare groups** shows the blot figure beside "Each protein, by
  group" only; RT-qPCR's every-fold-change figure isn't drawn for blots.
  Its Change… offers independent samples, each blot or experiment as a
  block, and the fixed point. With more than one blot, blocks are
  Sandhill's choice.
- **The blot for a figure** puts each group's name over its lane and
  the experiments above them; the drawing's +/− rows for each treatment
  need treatments Your samples doesn't record yet. Its Options… choose
  the membrane, the strips, the lanes shown and the taller cut; a lane
  can be left out (with its line) but not moved. PNG, PDF and TIFF are
  all written; Save the Blot Figure… copies one where the person says.
- **Normalise's figures** are R's: the loading control in each lane as
  a share of the membrane's average, and the housekeeping protein
  against total protein with a dashed line through 0 at their usual
  step, its out-of-range lanes as open circles.

### Not built in phase 4

- moving lanes in the blot figure, and treatments as +/− rows;
- the linear range from a dilution series (phase 5);
- reading Starost's sheets, and the Starost, Radziwon and
  Pillai-Kastoori gates (their downloads);
- the exposure rule across copies of one blot cropped differently, as
  Kerwin's are: only pictures of one membrane share a frame.

### Questions from phase 4

On one page for Juanjose, in Chinese, with the test window's pictures in
Light and Dark:
[`phase4-questions-page.html`](ui/western-qpcr/phase4-questions-page.html).

1. (Q1133) Two proteins on one picture: name its bands from the top in
   Your blots' "shows" ("HSP90, PTEN"), as built; or name each band in
   Bands; or one protein per picture. Recommended: as built.
2. (Q1134) The blot for a figure's header: each group's name over its
   lane with the experiments above, as built; or the drawing's +/− row
   for each treatment, once Your samples records treatments.
   Recommended: as built.
3. (Q1135) Are phase 4's screens approved as built, so the Mac app is
   made (Q1124)?

### Juanjose's answers to phase 4 (2026-12-09)

1. (Q1133) Two proteins on one picture: its bands are named from the top in
   Your blots, as built ("HSP90, PTEN").
2. (Q1134) The blot for a figure's header: the group names with the
   experiments above them, as built.
3. (Q1135) Phase 4's screens are approved as built; the Mac app is built
   next (Q1124).
4. (Q1136) Kerwin's ratios gate, missed on his ImageJ display copies
   (siPTENP1 0.576 against 0.65; siPTEN 0.195 against 0.41; both 0.048
   against 0.17), is recorded as it is, with its reasons, and nothing is
   tuned on those pictures. Whether Western blot's numbers are right is
   judged on Starost's imager originals and the authors' Excel sheet,
   once Juanjose has downloaded them.

## The hand-downloaded gates (2026-12-09)

Juanjose downloaded the three sets (Q1122). They were copied into a
temporary folder, read as data, and the folder was deleted by its path
afterwards (twice: a second copy served the last checks); his downloads
were left as they were. Only what is shown to be human was used.

### What the downloads hold

- **Starost [D4], Figure 1** (`Figure_1.zip`, 108 TIFFs and three
  sheets): A549 cells (panel A-B) and HeLa cells (C-D and E-F), both
  human, named in the data set's own description.
  - **A-B:** 10 pictures, 8-bit grey with no tags: copies.
  - **C-D:** 67 pictures: 19 are 16-bit scans of film (VueScan), 48 are
    8-bit with no tags. Neither is an imager's picture.
  - **E-F:** 31 pictures from three experiments (13 April, 30 June and
    12 September 2024): 26 are the ChemiDoc MP's own 16-bit files (Image
    Lab Touch 2.3). The other 5 are copies: one 8-bit, and four 16-bit
    files that ImageJ saved after stretching the brightness (below).
  - **The E-F sheet:** for each experiment and protein (GAPDH, pEGFR
    Y1068, EGFR, pAKT S473, AKT; no GAPDH on 30 June), 13 lanes in the
    order they ran: one starved lane with the control siRNA (MedGC);
    then EGF with the control, GOLPH3's (G3-4) or MYO18A's (M18A-1)
    siRNA, two lanes each; then the same six with wortmannin. Each lane has one box's value from ImageJ and
    one background value for the whole blot. Each lane is then divided by
    the first EGF MedGC lane, and each phospho protein by its total.
  - So **only E-F's ChemiDoc files carry the gate**, as Q1136 says
    ("the imager's originals").
- **Radziwon [D6]**: 6 blots, each with its phospho kinase (ERK, p38 or
  JNK) in one channel and β-tubulin in the other: 12 16-bit TIFFs. They
  come from HEK293 Flp-In cells (human), with a layout PDF for each blot.
  The TIFF tags name an **Amersham Typhoon**, not a LI-COR as the README
  and section 19 say. Each blot has six lanes: WT OspF, dead OspF (K134A)
  and no enzyme, each without and with induction.
- **Pillai-Kastoori [D7]**: 10 Image Studio archives from an Odyssey CLx
  (700 and 800 TIFF pairs, and Image Studio's own lane and shape files).
  Two of them are dilution series: OCT4, and 40 µg down to 1.25 µg of an
  etoposide-treated lysate probed for cleaved PARP, β-actin, GAPDH and COX
  IV. **Nothing says which cells they came from.** The archives, the data
  set's page and its file list (Mendeley's own list, every description
  empty) don't, and the paper is behind a paywall. Section 19's "HEK293T
  for one series" has no source in the commit that wrote it. So **none of
  it was used**: no reading gate, no faint mark, no linear range (Q1143).

### The gates

| Gate | Result |
|---|---|
| **Reading** | **Pass.** Starost's 108 TIFFs and Radziwon's 12 open with the size and bit depth their files state, and the saturated pixels Sandhill counts equal a plain count. |
| **Starost's correlation** | **Fails as written:** 1 of 14 blots under the profile, 2 of 14 around the box. |
| **The trial faint mark (Q1046)** | Tried on Starost and Radziwon (below). |
| **The linear range** | **Not run:** LI-COR's dilution series aren't shown to be human (Q1143). |

**Starost's correlation.** `tests/blot_gates.rs` reads the authors'
sheet (calamine, in Rust) and runs the steps a person takes on each of
the 14 blots it measured (`tests/blot_gates/starost.py`):
- the lanes Sandhill finds or, where it finds another count, "How Many
  Lanes?" with 13 lanes, the ends read off each picture by eye;
- the band clicked in the EGF MedGC lane and followed into every lane;
- both backgrounds.

The gate asks r ≥ 0.95 and a median difference of each lane's share of
≤ 15% on each blot, over all 13 lanes. Nothing was changed after seeing
the authors' numbers.

| Experiment | Protein | Sandhill's lanes | Under the profile | Around the box |
|---|---|---|---|---|
| 13 April | GAPDH | 15 found; 13 by hand | r 0.933, 3.1% | r 0.924, 4.3% |
| | pEGFR | 12 found; 13 by hand | r 0.762, 17.5% | r 0.688, 18.2% |
| | EGFR | 13 found | r 0.368, 17.8% | r 0.102, 17.9% |
| | pAKT | 0 found; 13 by hand | r 0.998, 22.7% | r 0.998, 33.9% |
| | AKT | 13 found | r 0.869, 6.3% | r 0.861, 6.7% |
| 30 June | pEGFR | 12 found; 13 by hand | r 0.473, 28.3% | r 0.385, 30.6% |
| | EGFR | 13 found | r 0.860, 19.1% | r 0.856, 26.4% |
| | pAKT | 3 found; 13 by hand | r 0.992, 15.3% | r 0.983, 15.4% |
| | AKT | 14 found; 13 by hand | r 0.949, 4.8% | **r 0.952, 5.5%** |
| 12 September | GAPDH | 3 found; 13 by hand | r 0.890, 5.4% | r 0.898, 7.5% |
| | pEGFR (ImageJ's copy, the only one) | 11 found; 13 by hand | r 0.872, 13.9% | r 0.872, 13.9% |
| | EGFR | 13 found | r −0.264, 18.2% | r −0.230, 24.1% |
| | pAKT | 0 found; 13 by hand | r 0.996, 30.9% | r 0.996, 70.1% |
| | AKT | 15 found; 13 by hand | **r 0.964, 4.7%** | **r 0.964, 6.8%** |

**The paper's answer.** Here are the authors' numbers and Sandhill's,
each phospho protein divided by its total in each lane, against the EGF
MedGC lane, by group over the three experiments. Sandhill's are under the
profile; around the box in brackets.

| Group | pEGFR ÷ EGFR: Sandhill | the authors | pAKT ÷ AKT: Sandhill | the authors |
|---|---|---|---|---|
| Starved | 0.042 (0.049) | 0.008 | 0.089 (0.057) | 0.058 |
| EGF, control | 1.130 (1.081) | 1.045 | 1.101 (1.119) | 1.088 |
| EGF, siGOLPH3 | **1.024 (0.997)** | **0.450** | 0.357 (0.328) | 0.339 |
| EGF, siMYO18A | 0.585 (0.614) | 0.517 | 0.210 (0.166) | 0.175 |
| Wortmannin, control | 1.363 (1.266) | 1.190 | 0.081 (0.054) | 0.066 |
| Wortmannin, siGOLPH3 | 1.047 (1.122) | 0.480 | 0.034 (−0.003) | 0.050 |
| Wortmannin, siMYO18A | 0.704 (0.765) | 0.416 | 0.044 (0.017) | 0.050 |

**For pAKT, Sandhill reaches the paper's answer.** For pEGFR it doesn't:
the paper's main finding, that GOLPH3's knockdown halves EGFR's
phosphorylation, is lost (1.02 against 0.45).

Why it misses:
- **EGFR's band is broad, with several peaks.** Sandhill's box runs from
  the dip above the clicked peak to the dip below it, so on EGFR it can
  take one peak and leave the rest. On the six EGFR and pEGFR blots the
  boxes were 13 to 106 rows tall
  ([the profile](ui/western-qpcr/gates-egfr-band-light.png)).
  - A trial outside the gate was run after seeing the misses. In it,
    every EGFR and pEGFR lane's box was dragged by hand over the whole
    band (where it stands above a tenth of its height): 78 hand fixes.
  - With them, 13 April's pEGFR reaches r 0.970 and 8.8%, and 30 June's
    EGFR 7.0%. But 12 September's EGFR still gives r 0.669.
  - siGOLPH3's pEGFR ÷ EGFR becomes 0.69 against the authors' 0.45:
    closer, still not the paper's answer (Q1141).
- **r says little when the lanes hardly differ.** GAPDH and the totals
  vary only from 0.6 to 1.9 times the reference lane. So 13 April's GAPDH
  agrees lane by lane within a median 3.1%, yet r is only 0.933.
- **Near-empty lanes weigh on the median.** pAKT's lanes correlate at r
  0.99 or more, but 7 of its 13 lanes are starved or wortmannin lanes
  near the background, where a few counts make a large share. On the
  lanes that hold a band by the authors' own numbers, its medians are 1.7
  to 9.7% (a trial run). That view was chosen after seeing the result, so
  it isn't the gate.
- **The authors measured differently,** and on 12 September on copies.
  - They took one ImageJ box's mean in each lane, with one background
    value for the whole blot.
  - On 12 September their background for pEGFR and EGFR is 0, and their
    EGFR values reach 50,031, above the brightest pixel of the ChemiDoc's
    own file (21,507). They measured ImageJ's stretched copies.
  - Sandhill measured the ChemiDoc's file for EGFR. For pEGFR that day
    only the copy exists.
  - Measured on the copies instead (a trial run outside the gate), EGFR
    gives r 0.381 and 30 June's pEGFR r 0.712. The copies don't explain
    the miss.
- **Hand steps:** the lanes were counted by hand on 10 of the 14 blots.
  - On pEGFR the first lane is empty (no EGF).
  - pAKT's wortmannin lanes are faint.
  - GAPDH's bands touch.
  - No band was fixed by hand in the gate.
- The lane order was checked against the pictures: the empty pEGFR lane
  is the starved one, and pAKT is strongest in lanes 2 and 3 (EGF,
  control).

### The trial faint mark (Q1046)

The rule as built marks a band in two cases: it is under three times its
noise, or it is under a tenth of the same band in its strongest lane.

- On **Radziwon's** blots, what each lane held was written down from the
  pictures before measuring:
  - a clear band, faint but there, or nothing;
  - induced WT OspF strips the phosphate, so its lane is empty on the
    EGF-treated pERK and p38 blots;
  - the untreated pJNK blot holds no band at all. It was clicked where
    JNK's upper band sits by the ladder: row 343 on the anisomycin blot,
    and the two ladders match band for band, so row 366.
- On **Starost's** blots, the lanes were sorted by treatment:
  - starved (no EGF) for the phospho proteins;
  - wortmannin for pAKT;
  - and the rest.

| Lanes | How many | Under three times the noise | Under a tenth | Either |
|---|---|---|---|---|
| Radziwon: a clear band | 19 | 0 | 0 | 0 |
| Radziwon: faint but there | 3 | 1 | 3 | 3 |
| Radziwon: nothing | 8 | 7 | 8 | 8 |
| Radziwon: nothing on the whole blot (untreated pJNK) | 6 | 3 | 2 (3 around the box) | 3 |
| Starost: starved, pEGFR | 3 | 0 | 3 | 3 |
| Starost: starved, pAKT | 3 | 0 | 1 (2 around the box) | 1 (2) |
| Starost: wortmannin, pAKT | 18 | 0 | 17 | 17 |
| Starost: every other lane | 158 | 0 | 1 | 1 |
| Lewis: zero-hour c-Myc | 8 | 6 (phase 0's measurer) | 8 (phase 3) | 8 (phase 3) |

- **"Under a tenth" never marked a clear band.** The one Starost lane it
  marked among the rest (13 April, pAKT, EGF with siMYO18A) is at 0.088
  of the strongest by the authors' own numbers.
  - It marked every one of the 19 empty lanes: Radziwon's 8, Lewis's 8
    and Starost's 3 starved pEGFR lanes.
  - Of the 3 starved pAKT lanes it marked 1. These hold a small basal
    band, 0.04 to 0.08 of EGF's by the authors' numbers.
  - It also marks real lows that the authors measured and tested:
    wortmannin's pAKT, at 2 to 6% of EGF's. Sandhill's own numbers there
    are near the background too (0.03 to 0.08 under the profile, −0.003
    to 0.05 around the box), so "their numbers may be noise" is fair.
    But it falls on numbers that a paper's statistics use.
- **"Under the noise" marks only what isn't there,** but on
  chemiluminescence it misses: 0 of Starost's 24 starved and wortmannin
  lanes, and 6 of Lewis's 8 in phase 0. On Radziwon's fluorescent blots
  it found 7 of the 8 empty lanes.
- **Beside a band, the tenth half alone gave every mark:** on every lane
  of Radziwon, Starost and Lewis that shares a blot with a band, "either"
  equals "under a tenth". The noise half's own job is a blot with no band
  anywhere, where a tenth of the strongest lane is a tenth of noise. On
  Radziwon's untreated pJNK blot it marked 3 of the 6 lanes. The other 3
  stand 5 to 8 times their noise at JNK's row: maybe a trace of basal
  pJNK that the eye doesn't see, maybe not.

### Also found

- **Sandhill takes ImageJ's 16-bit copies for originals.** Four of
  Starost's 16-bit files were saved by ImageJ after a brightness stretch.
  Against the ChemiDoc's own file beside two of them, every pixel is the
  original × 5.0 or × 6.8, less a constant, then clipped at 0 and 65,535
  (r 1.000). 98 to 99.5% of three of them sit at 0, and all four have 39
  to 283 pixels at 65,535 that the imager never wrote. The reading rules
  catch 8-bit copies only (Q1142). A share of zeros alone wouldn't do:
  Radziwon's Typhoon files have 22 to 30% at 0 outside the membrane.
- `blot_gates.rs` gains two gates, run when `SANDHILL_BLOT_GATES` names
  the folder: `starost_lanes_are_told_against_the_authors_sheet` (told,
  not asserted, as Kerwin's; asserted: 13 lanes and 13 bands on every
  blot) and `radziwon_faint_marks_are_told_against_what_a_person_sees`
  (asserted: no clear band marked, every empty lane beside a band
  marked; the blank pJNK blot is told only). Both use the test's own
  picture Python, and the sheet is read in Rust.

### Questions from the hand-downloaded gates

On one page for Juanjose, in Chinese:
[`gates-questions-page.html`](ui/western-qpcr/gates-questions-page.html).

1. (Q1140) The faint mark: keep both halves and end the trial (it
   marked all 19 empty lanes beside a band, of Radziwon, Lewis and
   Starost, and no clear band; the noise half is kept for a blot with
   no band at all, where it marked 3 of 6); or two words, "faint" (under
   the noise) and "weak" (under a tenth), though the tenth half also
   catches empty lanes the noise half misses; or the noise half only,
   which missed all of Starost's. Recommended: keep both, end the
   trial.
2. (Q1141) Broad bands such as EGFR: keep the dip-to-dip box and add a
   "whole band" choice in Bands that widens every lane's box at once; or
   make the whole band the default; or leave it to the hand fix, lane by
   lane. Recommended: the "whole band" choice.
3. (Q1142) ImageJ's 16-bit copies: set aside as display copies (a 16-bit
   file saved by ImageJ, with pixels at 65,535, beside the imager's own
   file) as the 8-bit copies are; or only warn. Recommended: set aside.
4. (Q1143) LI-COR's dilution series: Juanjose looks up the paper's cells
   through his library, so the linear-range gate can run on a human
   series; or the gate waits for his own dilution series. Recommended:
   look it up.

### Juanjose's answers to the hand-downloaded gates (2026-12-09)

Every recommendation:

1. (Q1140) The faint mark is settled as built: a band under three times
   its noise, or under a tenth of the same band in its strongest lane.
   The "trial" label is gone from the warnings, the report and the
   methods (recorded in `docs/decisions/devices.md`).
2. (Q1141) The box rule stays (from the dip above the peak to the dip
   below it), and Bands gains a "whole band" choice that widens this
   band's box in every lane at once. It is drawn first for his approval;
   once built, Starost's EGFR and pEGFR rows are measured again with it
   and recorded, with nothing else tuned.
3. (Q1142) ImageJ's contrast-stretched 16-bit copies are set aside like
   the 8-bit copies: a 16-bit file ImageJ saved, with pixels at 65,535 or
   beside the imager's own pictures. Built the same day (below).
4. (Q1143) Juanjose looks up the cells of LI-COR's dilution series through
   his library; the linear-range gate waits for his answer.

### Built from the answers (2026-12-09)

- **The faint mark (Q1140):** the record's warning, the report's
  methods and its lasting warning no longer call the rule a trial; the
  record keeps which half marked each band (`below_noise`,
  `below_tenth`).
- **ImageJ's 16-bit copies (Q1142):**
  - The measurer names ImageJ as the program that saved a file when
    ImageJ wrote its version into the file's description, which is where
    ImageJ puts it (it writes no Software tag).
  - Your blots then takes a 16-bit file ImageJ saved as a copy "for a
    figure" when it holds pixels at 65,535 (ImageJ's contrast stretch
    clips there, as on Starost's four copies), or when the imager's own
    16-bit pictures sit beside it. Copies are set aside when an original
    is there, as before; a lone ImageJ copy still reaches "This is the
    only picture I have", and a 16-bit file ImageJ saved, alone and never
    stretched, is measured as it is.
  - Test: `imagej_16_bit_copies_are_set_aside_beside_the_imagers_own`
    (`tests/blots.rs`), on pictures the test makes.
- **The "whole band" choice (Q1141):** drawn, waiting for approval (Q1155,
  [`whole-band-page.html`](ui/western-qpcr/whole-band-page.html)).
  - In Bands, the profile's bar gains "AR's box, in every lane" with a
    menu: From dip to dip (as now) or The whole band (out to where the
    band falls back to a tenth of its height above the background). It is
    one band's choice, listed under Fixed by hand and in the report; a
    lane can still be dragged by hand after it.
  - A new warning, also put to Juanjose: when a second peak sits just
    beside the box in every lane, joined by a shallow dip, Sandhill says
    so and points at The whole band, without choosing it.
  - Drawn on the made-up LNCaP blot with AR as a doublet
    (`bands-whole-menu`, `bands-whole`, light and dark).

### The whole band, approved and built (2026-12-09)

Juanjose approved the drawing as drawn, with the warning of a second
peak (Q1155, A). Built the same day:

- **The record:** a band's click (`BlotAsk`) keeps `whole`; each band
  says whether a second peak sits just above or below its box, joined to
  it (`joined_above`, `joined_below`).
- **The measurer:** with `whole`, every lane's box runs out from the peak
  to where the band falls back to a tenth of its height above the
  background, through any dip that stays above that (never further than
  a quarter of the picture); without it, the box is as before. A second
  peak is "joined" when the box stopped at a dip still above a tenth of
  the band's height and a peak of at least a quarter of its height lies
  beyond: exactly what The whole band would take in.
- **Bands:**
  - The profile's title row says "AR's box, in every lane" with the menu
    From dip to dip or The whole band. A picture with several bands gets
    a row of its own, one menu each. The row wraps when the step is
    narrow.
  - The choice is listed under Fixed by hand with Undo. "How a band is
    measured" says what it does. A lane's box dragged by hand afterwards
    stays as it was.
  - The warning: when every lane that isn't faint (at least two) has a
    second peak joined on the same side, "AR: in every lane a second peak
    sits just below the box, joined to it by a shallow dip. If both are
    AR, as a doublet is, choose The whole band under the profile." Once
    it is chosen: "AR: the whole band in each of the 9 sample lanes, as
    you chose."
  - The report's methods name the bands measured whole.
- **Unlike the drawing,** the menu is the Mac's own popup, one line per
  item: the description under each item is in "How a band is measured"
  instead.
- **Tests:** `a_doublet_is_measured_whole_when_the_person_chooses`
  (`tests/blots.rs`, through the daemon, on a planted doublet: dip to dip
  takes the upper peak and the warning shows; The whole band takes both
  peaks in every lane, 1.45 to 1.9 times the volume, the lanes' ratios
  kept within 3%, the choice said); and two app tests without a window
  (the menu beside the profile; the choice under Fixed by hand with
  Undo).

**Starost's EGFR and pEGFR, measured again with The whole band** (the
same gate, `starost_lanes_are_told_against_the_authors_sheet`, with the
person's choice as the only change; his download copied into a temporary
folder and the folder deleted afterwards):

| Experiment | Protein | Under the profile (before) | Around the box (before) |
|---|---|---|---|
| 13 April | pEGFR | **r 0.969, 8.9%** (r 0.762, 17.5%) | r 0.945, 11.9% (r 0.688, 18.2%) |
| | EGFR | r 0.811, 15.7% (r 0.368, 17.8%) | r 0.751, 16.2% (r 0.102, 17.9%) |
| 30 June | pEGFR | r 0.883, 14.4% (r 0.473, 28.3%) | r 0.893, 14.5% (r 0.385, 30.6%) |
| | EGFR | r 0.861, 6.9% (r 0.860, 19.1%) | r 0.808, 8.3% (r 0.856, 26.4%) |
| 12 September | pEGFR (ImageJ's copy) | r 0.890, 22.2% (r 0.872, 13.9%) | r 0.890, 22.2% (r 0.872, 13.9%) |
| | EGFR | r 0.691, 10.6% (r −0.264, 18.2%) | r 0.684, 10.1% (r −0.230, 24.1%) |

- **The gate:**
  - Under the profile it now passes 2 of 14 blots (13 April's pEGFR
    joins 12 September's AKT); around the box, still 2 of 14.
  - Under the profile every row's r rises; around the box all but 30
    June's EGFR (0.856 to 0.808). By the median, all but 12 September's
    pEGFR come closer. That blot is ImageJ's clipped copy, so its whole
    band reaches into clipped ground.
- **The paper's answer** moves towards the authors', but doesn't reach
  it. pEGFR ÷ EGFR, under the profile (around the box in brackets):

  | Group | As found | The whole band | The authors |
  |---|---|---|---|
  | siGOLPH3 | 1.02 | 0.72 (0.74) | 0.45 |
  | siMYO18A | 0.59 | 0.52 (0.52) | 0.52 |
  | Wortmannin, siGOLPH3 | 1.05 | 0.68 (0.72) | 0.48 |
  | Wortmannin, siMYO18A | 0.70 | 0.65 (0.71) | 0.42 |

  The GOLPH3 knockdown's effect on EGFR now shows: 0.72 against the
  control's 1.08. It is still smaller than the paper's. The rest of the
  gap is the authors' way of measuring: one ImageJ box's mean in each
  lane, one background value for the whole blot, and ImageJ's stretched
  copies on 12 September.
- **The warning didn't show on any of the six.** It asks for a joined
  peak in every lane that isn't faint. On Starost's EGFR blots it found
  one on the same side in 3 to 12 of the 13 lanes, never in all of them,
  so a person would have had to choose The whole band without the hint.
  Nothing was changed for this (no tuning on these pictures).

### The second-peak warning on most lanes (2026-12-09)

Juanjose answered (Q1156): the warning shows when most lanes have a
joined second peak, not only when every lane does ("多数泳道就提醒").
"Most" is more than half of the band's lanes that aren't faint (at
least two of them), with the second peak on the same side. The warning
now says how many: "AR: in 7 of the 9 lanes a second peak sits just
below the box, joined to it by a shallow dip. …" ("in every lane" when
it is all of them, "that aren't faint" when some are).

- **Built:** the rule in the record (`joined_lanes`), with a unit test
  of its edges: every lane; 3 of 5; 2 of 5 and 2 of 4 not; faint lanes
  left out of the count; one lane that isn't faint, never. The planted
  doublet's test still sees it in every lane. The gate counts the same
  way.
- **Starost's six EGFR and pEGFR blots, as first measured** (nothing
  else changed; his download copied into a temporary folder, deleted
  afterwards). The warning now shows on 4 of the 6:

| Experiment | Protein | Joined below, above (of the lanes that aren't faint) | The warning |
|---|---|---|---|
| 13 April | pEGFR | 0, 10 of 12 | **shows** |
| | EGFR | 1, 4 of 13 | doesn't show |
| 30 June | pEGFR | 0, 9 of 12 | **shows** |
| | EGFR | 10, 0 of 13 | **shows** |
| 12 September | pEGFR (ImageJ's copy) | 3, 0 of 12 | doesn't show |
| | EGFR | 12, 5 of 13 | **shows** |

  It stays quiet on 13 April's EGFR, whose joined peaks sit on both
  sides and in few lanes (1 below, 4 above), though The whole band helped
  it most (r 0.368 to 0.811); and on 12 September's pEGFR, ImageJ's
  clipped copy, where the whole band made the median worse.

## Phase 5's changed screens (2026-12-09)

Juanjose answered Q1157 ("现在开始，先画图": start now, drawings first).
Drawn only where a screen differs from the approved ones, in light and
dark, in `ui/western-qpcr/` (`build.py`, the PHASE5 list), on the same
made-up LNCaP study; nothing is built until he approves them. Bio-Rad's
`.scn` files aren't drawn: question 6 (Q1021) said they aren't read.

- **Start an Analysis** (`plan-start`): An experiment I'm planning asks
  "What will you plan?" with two pills, Sequencing and Blots and qPCR,
  the second holding Western blot and RT-qPCR. Experiment design becomes
  step 1 of both Guides, skipped for analyses started from pictures or
  an export, as Bulk RNA-seq's is.
- **Western blot's Experiment design** (`design-western`,
  `design-western-sheet`): the questions on one page (samples, organism,
  groups and experiments, the protein and whether it is a modified form,
  the imager, the loading control, lanes on a gel, a dilution series),
  then the suggestions, each with its reason and source as section 17
  lists them; Make the Loading Order writes `design/loading-order.pdf`
  to print, `design/loading-order.tsv` for Lanes and `design/samples.tsv`.
  The drawn gel: a marker, the 9 samples at 20 µg, and a pooled lysate at
  40, 20, 10, 5 and 2.5 µg in lanes 11 to 15.
- **RT-qPCR's Experiment design** (`design-qpcr`, `design-qpcr-sheet`):
  organism, groups, genes of interest, reference genes, the plate, the
  chemistry and the efficiency; the suggestions (reference genes checked
  on these samples, 3 wells, NTC and No-RT for every gene, each gene's
  samples on one plate, an efficiency plate, a melt curve); Make the
  Plate Layout writes `design/plate-layout.pdf` and
  `design/plate-layout.tsv`, which Paste a Layout… also takes.
- **Read back** (`lanes-from-plan`, `plates-from-plan`): Lanes names
  every lane from the loading order (sample, group, experiment, load),
  the series marked and never compared; Your plates fills every well's
  sample and target from the layout, the Cq from the export, and marks
  where the two differ (a well the plan leaves empty with a Cq).
- **Calibrating between plates** (`plates-calibrate`): a gene split over
  two plates is tied by samples run on both; the plates' difference,
  gene by gene, is taken off the second plate's wells, with On and Off.
  Dividing by a reference gene on the same plate already takes out what
  the two genes share; calibrating takes out the rest.
- **The linear range** (`normalise-linear`): a third figure in Normalise,
  each antibody's signal against the amount loaded from the series, and
  a warning for a protein whose range ends below the samples' load (the
  drawn GAPDH, 2.5 to 10 µg); the report gives each range.
- **The raw curves as RDES** (`report-rdes`): the Report writes
  `results/qpcr/raw-curves.rdes.tsv` (one row a well, one column a cycle,
  with its sample, target, type and Cq) when the export carried the
  curves, and says how to export them when it didn't.

### Questions on phase 5's screens

On one page for Juanjose, in Chinese, with the drawings in light and dark:
[`phase5-screens-page.html`](ui/western-qpcr/phase5-screens-page.html).

1. (Q1158) The dilution series by default: ticked, 5 lanes of a pooled
   lysate from 40 to 2.5 µg on the first gel; or offered but not ticked;
   or a line in the suggestions only. Recommended: ticked.
2. (Q1159) The loading order: each experiment's groups side by side in a
   fixed order (as drawn); or each group together; or a random order.
   Recommended: as drawn.
3. (Q1160) The plate layout's files: the printable PDF and a plain table
   (as drawn), the machine's own setup file once Juanjose's CFX export
   (Q1047) is here to test it; or CFX Maestro's setup file now.
   Recommended: as drawn.
4. (Q1161) Calibrating between plates: automatic when 2 or more samples
   are on both plates, shown and with Off, warning when the shared
   samples disagree by more than 0.5 cycles; or off until turned on; or
   only the warning, as today. Recommended: automatic.
5. (Q1162) The linear range: in Normalise, a figure and a warning (as
   drawn); or a step of its own between Bands and Normalise.
   Recommended: in Normalise.
6. (Q1163) The RDES table: written whenever the export has the curves;
   or only when asked, with a button in the Report. Recommended:
   whenever.
7. (Q1164) Are phase 5's screens approved as drawn, so it is built?

The gates once built: the linear range (waiting on LI-COR's cell line,
Q1143, or Juanjose's own series) and a plate layout written by Experiment
design read back well for well.

### Juanjose's answers to phase 5's screens (2026-12-09)

Every recommendation:

1. (Q1158) The dilution series on the gel is ticked by default: 5 lanes of
   a pooled lysate, 40 to 2.5 µg, on the first gel.
2. (Q1159) The loading order puts each experiment's groups side by side,
   in a fixed order, as drawn.
3. (Q1160) The plate layout is written as a printable PDF and a plain
   table; CFX Maestro's own setup file waits for his CFX export (Q1047).
4. (Q1161) Calibrating between plates is automatic when 2 or more samples
   are on both plates, shown, and can be switched off.
5. (Q1162) The linear range goes inside Normalise.
6. (Q1163) The RDES table is written whenever the export has the curves.
7. (Q1164) Phase 5's screens are approved as drawn; phase 5 is built next.

## Phase 5: built (2026-12-09)

Built from the approved screens (Q1158–Q1164), in six steps, each
committed and rebased onto local main before the next; the statistics
thread's Compare groups (now on the shared engine) was left as it is.

- **Calibrating between plates (Q1161):** `quick/qpcr/calibrate.rs`.
  A gene on more than one plate is tied to the first plate holding it by
  the samples run on both, two at least: their mean Cq difference is
  taken off the later plate's wells of that gene in every sum behind
  Reference genes and the fold changes (one hook in `Measured::of`); the
  wells keep the machine's Cq. On by default, with On and Off in Your
  plates' "Calibrating between plates" (`edits.no_calibration`); shared
  samples that disagree by more than 0.5 cycles are warned about, a gene
  tied by one sample is warned about, `results/qpcr/calibration.tsv`
  lists them, and the methods say which plates moved and by how much.
- **Experiment design for both Guides (Q1158–Q1160):**
  `crates/proto/src/bench_design.rs` (the bench answers: the protein,
  modified or not, the imager, the loading control, the lanes, the
  dilution series ticked at first, each sample its own experiment; the
  genes, reference genes, plate, chemistry and efficiency) and
  `quick/design/bench.rs` (one layout worked out from the answers, which
  the suggestions' numbers, the checks and the files all read). The
  rules are in `design-rules.json` under the kinds `western-blot` and
  `rtqpcr`, checked on 2026-12-09, each source's quote a sentence read
  word for word: Butler 2019, Taylor and Posch 2014 and Janes 2015 from
  PubMed Central's full text, qBase 2007 likewise, MIQE 2.0's melt-curve
  sentence from the publisher's page, and the JBC, Nature, EMBO, MIQE
  2009 and QuantStudio quotes this plan records as read. Make the
  Loading Order or Make the Plate Layout writes `design/loading-order.tsv`
  or `design/plate-layout.tsv`, `design/samples.tsv`, `design/design.md`
  and the PDF (Quarto 1.4 or later; else a line says why).
- **Planned analyses (Q1164):** Start an Analysis asks "What will you
  plan?" with Sequencing and Blots and qPCR; a bench plan is kept on This
  Mac. Western blot and RT-qPCR now start with Experiment design, as Bulk
  RNA-seq does: answered in a plan, skipped (with Fill In) in an analysis
  made from pictures or an export; analyses made before phase 5 keep
  their steps. A plan waits for its data on Your blots or Your plates
  (`waits_for_bench_data`); `AddQpcrExports` gives a plan its exports, a
  blot plan its pictures through Add Pictures… as before.
- **Reading the plan back:** Your plates matches each export plate to a
  planned plate (by the names the export has, else the number in the
  file's name, else in order); an unnamed well takes its sample, target
  and role from the layout, the Cq from the export; a Cq in a well the
  plan leaves empty, and names that differ (the export's are kept), are
  marked in orange and warned about. Use the Plate Layout Again drops
  changes made by hand; Paste a Layout… takes `plate-layout.tsv` itself.
  Lanes names a membrane's lanes from its gel's loading order (what each
  holds, the sample, the load) when as many lanes are found as hold
  something there, and Your samples takes the groups and experiments from
  the plan; the series is a kind of lane of its own, never compared; Use
  the Loading Order Again puts the plan back.
- **The linear range in Normalise (Q1162):** the series lanes are
  measured with the samples', and for each antibody (and the total-protein
  stain) the range is the longest run of neighbouring loads whose log-log
  fit reaches R² 0.98, three steps at least, a rule fixed in code
  (`quick/blots/linear.rs`); since Q1203 its slope must also be 0.8 to
  1.25, the signal in proportion to the load (see Juanjose's answers to
  the real run, below). A warning when the samples' load is above
  the range (differences look smaller than they are), below it, or when
  no range is found; `results/blots/linear-range.tsv`; a third figure
  (`blot_linear`: each antibody against the amount loaded, log-log, the
  range's steps filled, the samples' load dashed); the methods give each
  range.
- **The raw curves as RDES (Q1163):** a CFX's Quantification
  Amplification Results beside its Cq Results is found and linked with
  it; an Applied Biosystems or QuantStudio workbook's Amplification Data
  sheet, or a StepOne text export's section, is read from the export
  (Rn). When Your plates is saved or continued, each plate's curves are
  written as an RDES 1.0 table (Well, Sample, Sample Type, Target, Target
  Type, Dye, Cq, then a column a cycle); a plate without curves says how
  to export them from its machine, and Read Again links a CFX's curves
  exported later; the methods say where the curves are and what the
  values are, and the Report's page lists each table with Open (drawing
  `report-rdes`), or how to export the curves.

### The gates

- **A plate layout read back well for well:** passed
  (`tests/bench_design.rs`, `the_plate_layout_is_read_back_well_for_well`).
  A layout written by Experiment design, two CFX exports with no sample or
  target in any well (a run started without a set-up file), added to the
  plan: every planned well read back with its role, sample and target; a
  stray Cq in C10 and a well the export names differently both marked.
- **The linear range on public data:** still waits for LI-COR's cell
  line (Q1143) or Juanjose's own series. Nothing was tuned; the rule is
  tested on a made-up series with a planted top-out (GAPDH's range ends at
  10 µg) and on a series in step over 40 to 2.5 µg. Drawn on
  Pillai-Kastoori's LI-COR series in the real run below, and again with
  the slope check (Q1203); the gate still waits on its cell line.

### How it differs from the plan and the drawings

- **Efficiency plates:** each primer pair's five tenfold steps take three
  rows by five columns, so a 96-well plate holds four pairs; the drawn
  six genes need two efficiency plates ("a 4th and a 5th"), not one.
- **RDES files:** one table for each plate when there are several
  (`raw-curves-plate-1.rdes.tsv`…), as RDES keeps one run to a table;
  `raw-curves.rdes.tsv` for one plate, as drawn. The columns are RDES's
  own. They are written with Your plates (and Read Again), not at the
  Report; the Report's page lists them without the drawn preview of the
  table's first rows.
- **Wording kept to what was read:** the blanks' reason no longer says
  MIQE 2.0 calls No-RT desirable, the experiments' reason no longer says
  three is what most journals ask for (neither sentence was read word for
  word); the load cites Taylor and Posch 2014 and Janes 2015 (the drawing
  said Taylor 2013); the melt curve cites MIQE 2.0's dye sentence, kept
  as the words read from the publisher's page (the drawing said MIQE
  2009); the picture's suggestion names the Odyssey as
  an example and its short form says "the imager's 16-bit file".
- **The dilution series** is on the first gel only (Q1158); Butler and
  colleagues put one on each membrane, so a plan of two gels or more is
  warned that the later gels are judged by gel 1's range. The series
  follows gel 1's samples rather than ending the gel.
- **Calibration** takes the shared samples' difference off on the Cq
  scale, gene by gene; qBase calibrates the normalised quantities. With a
  reference gene on the same plate the two agree.
- **Not read yet:** the curves in RDML, LightCycler and plain-table
  exports (a plate says so); CFX Maestro's own set-up file (Q1160 waits
  for Juanjose's CFX export, Q1047).

### The test window

A debug build with its own home and background program in the build
folder (`target/test-env/p5`), driven by the check aid and closed after
its pictures, opened six made-up human LNCaP projects: the planning page,
both plans before and after their sheets, a plan waiting for its export,
a plan read back from unnamed exports, and a gene split over two plates,
in Light and Dark. It found five faults, all fixed: samples run on both
plates were warned about as having twice the wells (now counted plate by
plate); a plan's line over the Guide said "0 tables, 0 wells"; the
"Each sample from its own experiment" line wrapped under its tick; the
notes' cards were wider than the column; the PDF was listed when none was
made. A last pass pictured the Report's raw curves and the sheets again.
Lanes from the plan and Normalise's linear range weren't pictured, and a
blot plan's Add the Pictures… wasn't tried: this build folder has no
sandhill-imaging and no test R (the R tests, the new linear-range figure's
among them, skip here with a message), so they rest on their tests
without a picture or a real R run (done in the real run below).

The full runs: the workspace passed (89 suites); the app passed except
`a_python_analysis_shows_its_later_steps_and_writes_its_report`, a known
failure unrelated to this phase.

### The real run (2026-12-09)

Juanjose asked for what phase 5 left untested to be run for real
(Q1190). Everything ran inside the build folder: Sandhill's own R
(Everything in one folder: R 4.5.3 with ggplot2 and the Statistics kit,
made by Sandhill's own set-up calls in `target/test-env/own`) and
sandhill-imaging (made by Sandhill's own Install in a test home). Nothing
was installed on the Mac, and no R library or Python of Juanjose's was
used. His downloads were copied into a folder of the run's own first and
never changed; every picture is of human cells.

**The R tests.** With that R, the seven R tests (`tests/qpcr_r.rs`) ran,
none skipped. The linear-range figure's failed: it loaded a samples
table the test never wrote (the statistics thread's run on main found the
same); the test now writes it, and all seven pass. The blot tests
(`tests/blots.rs`) ran with the picture Python for the first time since
phase 5: the made-up blots' test still expected no Experiment design step
(fixed), and all five pass, a new one among them.

**Normalise's linear range, on Pillai-Kastoori's LI-COR series.** The
Odyssey CLx's 32-bit scan, 800 nm channel, holds a marker, an empty lane
and seven steps, 40, 30, 20, 10, 5, 2.5 and 1.25 µg (the loads from the
scan's own lane labels). Lane finding put the lanes in the wrong places
(it took the gap after 40 µg for a lane and joined 2.5 and 1.25), so they
were placed by hand; the series was measured alone, with no samples.
The ranges: ACTB 1.25 to 5 µg (log–log R² 1.00), GAPDH 1.25 to 10 (0.98),
CPARP 1.25 to 30 (0.99), COXIV 1.25 to 30 (0.99). For the gate, nothing
tuned: every protein's 40 µg band reads lower than its 30 µg band; ACTB's
steps under 5 µg rise five- to eightfold for each doubling of the load, a
line far steeper than one, which the rule (R² alone) accepts; the lowest
loads are marked faint in Bands yet sit inside the ranges. Found and
fixed: a series alone drew no figure (Normalise asked for the loading
figure first, with no loading control to draw); the figure now has two
panels a row with each range in its panel's title (text placed inside a
panel was dropped on the log axes) and the loads as written (2.5, not
2.50); What to look at speaks of the figures drawn; Lanes' line counted
the series' steps as empty ("9 lanes: a marker, 0 samples and 8 empty",
now "…, 7 steps of the series and 1 empty").

**Lanes named from a plan, and a plan's Add the Pictures….** Kerwin's
pictures are cropped 8-bit copies without the marker lane, so Starost's
were used: the ChemiDoc's 16-bit PAN-AKT picture of 13 April, 13 lanes,
with a plan of 13 samples in 7 groups (Starved once, the rest twice) from
two experiments, a marker first. Add the Pictures… (the call its button
sends; the button itself wasn't clicked) read it into the plan, and the
protein was guessed "PAN" from the file's name (set to AKT by
hand). Found and fixed:
- The plan didn't name the lanes: it loads 14 (the marker first) and 13
  were found, as the marker isn't on a chemiluminescence picture. One lane
  fewer than loaded, the marker first, now names lane 1 from the first
  sample and says so, unless a lane found holds the marker (then a sample
  lane was missed, and naming would put every name one lane off); Use the
  Loading Order Again does the same. This goes beyond the approved rule
  (as many lanes as loaded).
- Groups and experiments showed "–" until Lanes was confirmed: confirming
  Your blots now fills the samples from the loading order.
- The lane view opened on the scan's empty left edge (its lanes sit in
  the middle of 2,750 pixels, drawn at full size for their names): a
  picture wider than the view now opens at its first lane and keeps its
  place when the page is built again.
- Experiment design said "1 experiments" for groups of different sizes:
  it now counts the experiments as the largest group's samples and says
  which group is missing from some ("Starved is in 1 of them").
The names follow the plan, which keeps each experiment's groups
together; Starost loaded each group's two lanes side by side, so this
gel's real order differs: the plan is what the person says they loaded.

**The sheets as PDF.** In Everything in one folder Sandhill looks for
Quarto only in its own R, which has none, so no PDF was made there, and
the sheet said to install Quarto on a Mac that has it: it now says
Sandhill's own R has no Quarto and names the Plots and reports kit. A
second test home, not in that mode, used the Quarto already on this Mac
(nothing installed) and made both PDFs. The loading order's was clean;
the printed plate layout's blank wells overlapped in their cells, fixed:
a row of one kind of blank is named by it ("G · NTC") and its wells hold
only the gene. "H · No-RT" still wraps a little in its row's label.

**Pictures.** In Light and Dark: Normalise with the series' linear range,
the series' Lanes, Starost's Lanes named from the plan, and Starost's
Experiment design.

**Not changed, for Juanjose:** the Holds menus under narrow lanes show
"…" rather than their word (a low-resolution scan isn't drawn larger than
its pixels); lane finding on the LI-COR series; the range rule accepting
a line much steeper than one; the protein guessed from a file named
PAN-AKT. (All but lane finding were changed after his answers, below.)

### Juanjose's answers to the real run (2026-12-09)

- **Q1202, naming the lanes when one fewer is found:** "可以，这样改"
  (yes, change it this way). The rule stays as built in the real run:
  the lanes found are named from the loading order when as many are
  found as it loads, or when exactly one lane fewer is found, the
  loading order's first lane is the marker and no lane found holds a
  marker; then lane 1 is the first sample, and the check says the marker
  isn't on the picture. A found marker with a sample lane missed is
  never named (every name would be one lane off). Use the Loading Order
  Again follows the same rule.
- **Q1203, the slope:** "加上斜率这一条" (add the slope rule): the
  linear range must follow the load in proportion, not only be straight.

### Built from the answers (2026-12-09)

**The slope check (Q1203).** A run of the series is the antibody's range
when its log–log line reaches R² 0.98, as before, and its slope is 0.8
to 1.25 (`BLOT_LINEAR_SLOPE`). The source is the principle, the window
is argued: Janes (2015) says a quantitative blot should aim for a signal
directly proportional to the input, y = bx, which on log–log axes is a
slope of exactly 1. No paper read gives a window for blots, so the one
Juanjose was offered was kept and argued: 0.8 to 1.25 is as far either
side of 1 on the log scale (1/1.25 = 0.8), and within it a twofold
difference in load reads as 1.74- to 2.38-fold (2^0.8 and 2^1.25), at
most 13% under or 19% over. A range's check now gives its slope
("COXIV follows the amount loaded in proportion from 5 to 20 µg (log–log
R² 1.00, slope 1.14)"); an antibody without one says where its steps
are straight and how much faster or slower than the load its signal
grows there, and that differences would look larger or smaller than
they are. The table (`linear-range.tsv`) has a slope column; the methods
give the window.

Pillai-Kastoori's series again, as measured in the real run (the lanes
placed by hand, nothing else tuned):

| Antibody | Before (R² only) | With the slope check |
|---|---|---|
| ACTB | 1.25 to 5 µg (R² 1.00) | none: straight from 1.25 to 5 µg with a slope of 2.70 |
| CPARP | 1.25 to 30 µg (R² 0.99) | none: straight from 1.25 to 30 µg with a slope of 1.96 |
| COXIV | 1.25 to 30 µg (R² 0.99) | 5 to 20 µg (R² 1.00, slope 1.14) |
| GAPDH | 1.25 to 10 µg (R² 0.98) | 1.25 to 10 µg (R² 0.98, slope 1.19) |

ACTB, which rose five- to eightfold for each doubling of the load, no
longer passes, as expected; CPARP, whose signal grows about four times
for each doubling, doesn't either. The figure's panels say "no range
found" for both. The gate still waits on the cell line (Q1143).

**The protein from PAN-AKT.** A standalone "PAN" in a picture's name is
read as every form of the protein, not a protein: PAN-AKT.raw16.tif is
AKT. PANX1 and PAN2 are one word each and stay as they are.

**The Holds menus under narrow lanes.** A menu too narrow for its arrow
drops it and shows the word, measured by the Mac's text engine; when the
word itself doesn't fit, a short form ("Samp.", "Mark.", "Ser.",
"Emp.", "Off"), the whole word in its tooltip and for VoiceOver. The
row's narrowest lane chooses the form for every lane, so a row doesn't
mix "Ser." and "Series". On Pillai-Kastoori's 40-point lanes the row reads
"Mark., Ser., Emp., Ser., …"; wider lanes get the words (tested, not
pictured this round).

The R tests (7) and the blot tests (5) ran again with the build folder's
own R and picture tools, none skipped, and passed; Normalise and Lanes
were pictured in Light and Dark.

