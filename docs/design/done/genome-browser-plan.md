# A genome browser inside Sandhill (Bulk ATAC-seq, phase 3)

Written on 2026-12-07 for Juanjose. Status: **approved on 2026-12-07
(his answers are at the end); phase 0, the measured trial, built and
passed the same day** (Phase 0 measured, after the answers); **phase 1,
the Signal tab, built on 2026-12-08** (Phase 1 built); **phase 2, the
changed regions, built the same day** (Phase 2 built); **phase 3, the
figure, built the same day** (Phase 3 built); **phase 4, the rest of
phase 3, built the same day** (Phase 4 built). Phase 0 changed
no app code; the app's `Cargo.lock` gained the reader's libraries, since
the app uses the daemon's library.

Drawings, light and dark, in [`../ui/genome-browser/`](../ui/genome-browser/):
`drawings.html` (every mockup at its real size; `build.py` makes it), the
pictures `gene`, `step`, `guide`, `figure` and `igvjs`, each as
`-light.png` and `-dark.png`, and the page for Juanjose,
[`genome-browser-page.html`](../ui/genome-browser/genome-browser-page.html).
The signal in the mockups is made-up human data (LNCaP cells, Vehicle
against R1881); the gene positions are GRCh38's to a few hundred bases.
`igvjs-capture.png` is a real picture of igv.js drawing two public human
tracks from ENCODE.

**Read** marks what was read on 2026-12-07, on the web or in Sandhill's
code (sources at the end). Sizes and times not marked read or measured
are **estimates** until the trial in phase 0 measures them.

## What Juanjose asked (2026-12-07)

> 为什么要在igv里看，能不能写一个自带的。IGV太难用了。

Why look in IGV? Can Sandhill have a browser of its own? IGV is too hard
to use.

Phase 3 of the [Bulk ATAC-seq plan](../atacseq-plan.md) ("Seeing the signal,
and the rest") isn't built. As approved on 2026-11-29 (question 10) it
says: Sandhill writes an IGV session, Open in IGV, Copy the Tracks to This
Mac, a region figure, and the Storage rows, the Recent entry and the
notification's words. That plan set a browser inside Sandhill aside as "a
plan of its own". This is that plan.

**This plan replaces answer 10 of the ATAC-seq plan.** The signal is
looked at inside Sandhill. IGV stops being the way to see it and becomes,
at most, an extra (section 8). Nothing else in the ATAC-seq plan changes.

**Words used below.**
- **Signal:** how many reads cover each place of the genome, drawn as a
  line of hills. A hill is an open place.
- **Track:** one row of the picture: one sample's or one group's signal,
  or a row of regions or genes.
- **bigWig:** the file a track's signal is kept in. nf-core/atacseq writes
  one for each sample and one for each group. It holds the signal several
  times over, from every base to coarse summaries, with an index, so a
  reader can fetch only the stretch on screen at the detail the screen can
  show (**read**, Kent and others 2010).
- **BED:** a plain list of regions: chromosome, start, end.
- **Gene model:** a gene drawn along the genome: a line for its length,
  boxes for its exons, an arrow for its direction.
- **Daemon:** Sandhill's background program (`sandhilld`). It runs where
  the analysis is: on the server for ATAC-seq.
- **Web view:** a small web browser inside a window, the kind the Viewer
  uses to show HTML reports.
- **igv.js:** the IGV team's browser written for web pages.

## In short

1. **Yes, Sandhill can have its own, and I recommend drawing it natively,**
   not putting igv.js in a web view. The daemon reads the bigWig beside
   the file and sends the window the few thousand numbers the screen can
   show; the app draws them in Sandhill's own look (section 2).
2. **It is a tab named Signal, beside the Guide.** Type a gene and it goes
   there. Each group's track is already coloured and in order, on one
   scale. Under them: the open regions, the changed regions (opened red,
   closed blue) and the genes. Below the tracks is the list of changed
   regions, biggest first: click a row, or press ↓, and the view goes to
   that region (section 5).
3. **The graphics card isn't needed.** The cell map needed it for millions
   of dots. A track has at most one bar for every point of the window's
   width, so eight tracks are a few thousand bars (section 2).
4. **One message per view, not hundreds.** For the LNCaP study a view of
   eight tracks should be 20 to 120 KB and well under a second
   (**estimate**; phase 0 measures it before any screen is built).
5. **Genes come from the GENCODE file the run already used,** made once per
   server into a small gene file kept with the reference, as Nearby genes'
   gene table is (section 4). No new download.
6. **Figures for a paper are drawn by R,** as every Guide figure is: Save as
   Figure draws the stretch on screen with the project's colours and opens
   it in the plot window, where Save draws it at any size (section 6).
   This is the "region figure" of phase 3.
7. **Of the rest of phase 3:** the region figure, the Storage row, Recent
   and the notification's words stay. Copy the Tracks to This Mac stays as
   an extra and carries the IGV session. The Open in IGV button goes
   (sections 7 and 8, question GB6).
8. **One new library:** bigtools (MIT), a Rust reader for bigWig files, in
   the daemon. Nothing is installed on the Mac or the server.
9. **Five phases,** the first a measured trial with no screen that can end
   the work cheaply, as the cell map's step 0 did (section 10).
10. **Found on the way, worth its own check:** the Viewer's pages and the
    PDF and picture previews look unreachable when the project is on a
    server (section 1). Read in the code, not tried.

## 1. What exists today

Read in the code on 2026-12-07, not assumed.

**How the app and the daemon talk.** The app starts `sandhilld attach` (on
a server through ssh) and exchanges one line of JSON per message over that
one connection (`crates/link`, `crates/proto/src/lib.rs`). Each request
runs on its own, so many small ones can be in flight together. A reply
carries at most 4 MiB of file data (`MAX_READ_BYTES`).

**Reading part of a file already works, but not over HTTP.**
- `ReadBytes{path, offset, limit}` returns up to 4 MiB from any place in a
  file, as base64 text (`crates/daemon/src/fileops.rs`). The text previews,
  the Guide's thumbnails and Download to this Mac use it.
- The daemon also has a small web server of its own for the Viewer
  (`crates/daemon/src/pages.rs`), listening on its machine's `127.0.0.1`.
  It only ever sends a whole file: it never reads a `Range` request and
  never answers with a part. igv.js needs exactly that ("the data web
  server must support HTTP Range requests", **read**).

**The app no longer reaches a server's ports.** The code that carries a
server's port over the daemon's connection is still in `crates/link`,
`crates/proto` and `crates/daemon` (`open_tunnel`, `tunnels.rs`), but
nothing in `app/src` calls it since the move to nsh on 2026-11-26. The
app turns the daemon's page address into `http://127.0.0.1:<port>` and
connects to that on the Mac (`panes/viewer.rs`, `media/mod.rs`). With the
daemon on a server, that port is on the server, not the Mac. So the
Viewer's pages (MultiQC, ataqv), the PDF and picture previews and the
microscope tiles seem to work only for projects on this Mac. **Not tried:**
I only read the code. It deserves a check of its own, whatever is decided
here, and it matters for igv.js (section 2).

**Web views.** nsh's `web_view` (the system's WebKit) shows the Viewer's
pages in the right column and pages under notebook cells. There is none
in the middle column. nsh can hand a web view its files through a private
address (`url_scheme`), but that hand-over gives Sandhill no request
headers and takes no status code back (`nsh-core/src/web_resource.rs`), so
it cannot answer "bytes 4,000 to 8,000 of this file" as a web server does.

**Drawing shapes natively.** The microscope image view (`app/src/images/`)
already paints its own shapes over a picture, zooms about the pointer,
pans, and reads a large image from the daemon in parts. The cell map
(`app/src/panes/side/cellmap/`) draws with the graphics card; steps 0 and 1
of its plan are built.

**The ATAC-seq analysis.** Phases 1 and 2 are built; phase 3 isn't (no
session file, no Open in IGV, no Copy the Tracks, no region figure).
- The daemon already lists the tracks: `AtacOutputs.tracks`, each with its
  path, label, sample, group and size (`crates/proto/src/atac.rs`). They
  are nf-core's bigWigs, per sample
  (`bwa/merged_library/bigwig/<sample>.mLb.clN.bigWig`) and per group
  (`bwa/merged_replicate/bigwig/<group>.mRp.clN.bigWig`), "scaled to 1
  million mapped reads". The ENCODE study's six total 1.579 GB
  (**measured**, phase 1): 188 to 395 MB each.
- A region's id is its place, `chr:start-end`, so a row of the
  changed-regions table already says where to go.
- Find changed regions shows its tiles, its figures and two rows with an
  Open Table button each (All results, Changed regions). The Guide has no
  table whose rows can be clicked.
- The project's colours are `figure_colours` in `.sandhill/analysis.json`:
  red `#E41A1C` for opened, blue `#1F78B4` for closed, the D3 colours for
  groups, or the colour-blind safe set.
- rtracklayer is already in the analysis's R (Nearby genes uses it), so R
  can read a stretch of a bigWig with nothing new installed.

**Missing for any browser:** a reader of bigWig files, gene models to
draw, and a place in the window for tracks.

## 2. The ways to build it

Four ways, weighed on the same points.

| | A. igv.js in a web view | **B. Sandhill draws it (recommended)** | C. R draws a still picture per view | D. JBrowse 2 in a web view |
|---|---|---|---|---|
| What it is | The IGV team's web browser, its bar switched off, Sandhill's bar above | The daemon reads the files; the app draws tracks, regions and genes itself | Each look is a figure R draws; Previous and Next walk the regions | A larger web genome browser, built on React |
| Licence, newest, kept up (**read**) | MIT; 3.8.10 (2026-10-14); last change 2026-12-06 | bigtools, the one library: MIT; 0.5.8 (2026-06-06); last change 2026-08-14; one main author | rtracklayer, already installed: Artistic-2.0, Bioconductor 3.24 | Apache-2.0; 4.3.0 (2026-05-21), 5.0 in beta; very active |
| Looks like Sandhill | No. A white web page in Light and Dark, its own labels, gear buttons, grips, fonts and blue genes (`igvjs` drawing) | Yes: the look rules, both themes, the project's colours | The figure does; no zooming or dragging | No, and more of its own menus than igv.js |
| Speed over the network | Several requests a track for each view, each a trip to the server and back; first needs the missing pieces below | One message for all tracks; 20 to 120 KB (**estimate**) | 2 to 5 seconds a picture (**estimate**), and R is busy meanwhile | As A |
| Work | Medium, but in four places that aren't a browser: part-file answers, the tunnel, indexed genes, a web view in the middle | Medium in the daemon, large in the app | Small | Larger than A |
| What can break | WebKit, the tunnel, igv.js's unlisted settings, its calls to igv.org | bigtools has one author; drawing speed with many tracks | Nothing new | As A, plus React |
| Keeping it up | A web program to re-pin and re-test at each release (two in four days in October 2026) | Little: the bigWig format is from 2010 and doesn't change | None | More than A |
| Paper figure | Its own SVG of the page, not in the project's colours or sizes; R would still be needed | R draws it (section 6) | The same figure | As A |

### A. igv.js in a web view

**For it.** It exists, it is MIT, it is kept up, and it already knows
bigWig, BED and genes. A program can drive it: go to a place, load a
track, set a colour, put tracks on one scale (**read**: `browser.search`,
`loadTrack`, `color`, `autoscaleGroup`).

**Against it, as Sandhill is today.**
- **It needs four things Sandhill doesn't have** (section 1): the daemon's
  web server answering part-file requests; the app reaching that server on
  a remote machine again (the tunnel, or changes to Sandhill's copy of
  nsh, since nsh's private address can't answer in parts); gene files it
  can read in parts (compressed and indexed, or the whole file is read,
  **read**) plus the genome's sequence file, which a genome of one's own
  must name (**read**); and a web view in the middle column, which has
  none.
- **Typing a gene name needs more.** For a genome it doesn't know, igv.js
  finds a gene only in a track marked `searchable`, which is "memory
  intensive" and "will not work with indexed tracks" (**read**), or by
  asking a web service. Its own service is at igv.org and knows hg19, hg38
  and mm10 (**read**): it would send what he types to the internet, fail
  without it, and not know GENCODE's gene names for other genomes. So
  Sandhill would write its own gene search anyway.
- **It calls home.** Unless told not to, it loads its list of genomes from
  igv.org (**read**).
- **Its look can be reduced, not replaced.** `showControls: false` hides
  its bar, and that is how the `igvjs` drawing was made. The gear buttons,
  the grips, the boxed labels and its ruler remain. Some are hidden by
  settings that are in its code but not in its documentation
  (`showGearColumn`, `showTrackDragHandles`; **read**), which can change
  without notice. It has no dark setting among its documented options
  (**read**).
- **Speed.** Every track asks for its header, its index and its data
  separately. Through an ssh connection each ask is a round trip. On a
  slow link eight tracks are dozens of trips for a view (**estimate**).
- **The paper figure is still R's job,** or the saved figure wouldn't
  match the Guide's other figures or follow the figure options.

### B. Sandhill draws it (recommended)

**How.**
- The daemon opens the bigWig where it lies and reads the window the app
  asks for at the detail the app asks for (section 3). The app gets a
  short list of numbers for each track.
- The app draws each track as a filled outline, the regions as bars and
  the genes as lines and boxes, with nsh's ordinary drawing, the way the
  microscope view draws its overlays. The ruler, names, numbers and the
  list are ordinary Sandhill views.
- **No graphics card.** A track is as many bars as the window is points
  wide: about 1,360 in a 1512-point window, 10,900 for eight tracks. The
  cell map's trial stalled on 2 million dots; this is two hundred times
  fewer.

**For it.**
- It looks and behaves like the rest of Sandhill, in both themes, at any
  Interface size, with the project's colours.
- One round trip per view, and the work happens beside the file.
- Sandhill decides what is on screen, so it can stay as simple as he
  asked: no menus of track settings.
- The same reader serves the paper figure's checks, ChIP-seq, CUT&RUN and
  RNA-seq coverage later (section 9).
- No web technology to keep up, no calls to anyone's website.

**Against it.**
- The app part is new work: a ruler, tracks, dragging and zooming, the
  number under the pointer, the gene field.
- bigtools has one main author and its last release is six months old.
  Section 11 says what Sandhill does about that.
- It will do less than IGV: no alignments, no variants, no tracks from the
  internet. That is the point, but it should be said.

### C. R draws a still picture for each view

The cheapest: the phase 3 region figure, with Previous and Next. Each
step is a run of two to five seconds (**estimate**) during which the
analysis's R can do nothing else, and there is no dragging, no zooming and
no number under the pointer. It is not a browser. **It is what B falls
back to if phase 0's trial fails,** and the region figure is built in any
case (section 6).

### D. Other libraries

- **JBrowse 2** (**read**): Apache-2.0, very active. Larger than igv.js
  (26.5 MB unpacked against 20.1), built on React, with more interface of
  its own to hide. Every cost of A, more of some.
- **Gosling.js** (MIT) and **HiGlass** (MIT) (**read**): made for designed
  charts and for contact maps. Gosling's last release line is a year old;
  HiGlass reads bigWig through a server of its own.
- **pileup.js**: not kept up since 2021 (**read**).
- **A mix: the daemon summarises and a web page draws.** It keeps the web
  view's costs and loses igv.js's one advantage, that it is already
  written.

### Recommendation

**B.** The hard parts of A aren't the browser. They are four pieces of
plumbing that Sandhill would build only for igv.js, and what comes out
still doesn't look like Sandhill and still needs Sandhill's own gene
search and R's figure. B's hard part is drawing, which Sandhill already
does in two places, and its data path is one small call. Phase 0 tests
B's one real unknown, the reader's speed and correctness on the lab
server's files, before any screen is built.

## 3. Reading the signal from the server

### The three ways compared

| | The daemon summarises (**recommended**) | The app reads parts of the file itself | Part-file answers over HTTP |
|---|---|---|---|
| Who reads the bigWig | The daemon, beside the file | The app, through `ReadBytes` | igv.js, through the web server |
| Trips to the server for a view of 8 tracks | 1 | Dozens: each track's index, then its data (**estimate**) | Dozens |
| What crosses the network | 20 to 120 KB (**estimate**) | The compressed blocks, plus a third for base64 | The compressed blocks |
| New in the daemon | Four calls and the reader | Nothing | Part-file answers; the tunnel in the app |
| Works with an older daemon on a server | No, but the app updates the daemon with itself | Yes | No |

Recommended: the daemon summarises. It is the fastest on a slow link, and
it is the only one that never moves more than the screen can show.

### The calls (names are proposals; written into `docs/protocol.md` when built)

- **`signal_describe`** for an analysis: the tracks (from
  `AtacOutputs.tracks`: path, sample, group, size), each chromosome with
  its length (from the bigWigs' own headers), which region lists exist,
  the gene file's state and the reference's release.
- **`signal_read{tracks, chromosome, start, end, columns}`**: for each
  track, `columns` numbers: the mean signal in each column and the highest.
  The daemon picks the bigWig's own summary level that is at least as fine
  as a column, and the base-by-base data when zoomed in close.
- **`signal_regions{chromosome, start, end}`**: the open regions and the
  changed regions in the window, each with its direction and fold change.
  More than a few thousand in view come back as counts per column.
- **`signal_genes{chromosome, start, end}`** and
  **`signal_find_gene{text}`**: section 4.

**How big.** A column's two numbers are 8 bytes. A 1512-point window has
about 1,360 columns: 11 KB a track, 87 KB for eight, about 116 KB as
base64. Stored as two 16-bit numbers against the view's scale it is a
quarter of that (**estimates**). On a 1 megabit link that is under a
second; on the lab's network it is nothing.

**How fast on the server.** A bigWig's index leads straight to the blocks
for a stretch, and its summary levels mean a whole chromosome costs about
as much to read as a gene. I expect a few milliseconds a track once the
file has been read before (**estimate**). Phase 0 measures the first
read, the later reads, and the worst case.

**When group tracks were skipped.** A run continued with "Continue Without
Group Tracks" has no group bigWigs. The group's row then shows the mean
of its samples' tracks, worked out by the daemon, and says "mean of 3
samples" under the name. Both are per million reads, so the two agree
closely but not exactly.

### Keeping what was read

- **In memory, on the Mac.** The app keeps what it has read in pieces of
  1,024 columns at fixed steps of detail (1 base a column, 2, 4, 8…), per
  track. Dragging sideways asks only for the piece that comes into view,
  and one screen to each side is fetched ahead. Going back to a place
  seen before asks for nothing. A cap (64 MB, **estimate**: thousands of
  views) drops the oldest.
- **Checked against the file.** Each answer carries the file's size and
  date. If a run was done again, the pieces are dropped.
- **Nothing on disk in the first build.** A copy on disk would need its own
  Storage row and its own rule for when it is stale. Copy the Tracks to
  This Mac is the way to keep the signal on the Mac (section 7).

### A slow connection, or none

- **Slow.** What is drawn stays and moves with the drag at once; zooming
  stretches the picture already there and the sharper one replaces it
  when it arrives. After a third of a second of waiting, the working
  spinner turns beside the place in the bar (the one spinner of the
  running-indicator plan). A fast drag asks only for where it ends.
- **The server is down or the connection is lost.** The picture stays.
  The footer says "Not connected to lab-server. Showing what was read
  before." Places already read can still be looked at; a new place shows
  its rows empty with "Not read yet". When the connection returns the tab
  fetches what is in view by itself.
- **A track's file is gone** (the results were deleted or moved): its row
  says "This track's file isn't there any more", and the others draw.

### Projects on this Mac

The daemon on the Mac is the same program, so the same calls read the same
files from the Mac's disk, with no network in between. ATAC-seq analyses
run on servers only (settled), so this matters for three later things,
none in the first build: a folder made by Copy the Tracks to This Mac, a
bigWig opened from Files (section 9), and a Mac way if one is ever built.

## 4. Genes

### Where the gene models come from

| | From the run's own GENCODE file (**recommended**) | A small file shipped inside Sandhill | nf-core's gene BED | NCBI's MANE file |
|---|---|---|---|---|
| Matches the run's reference | Always: it is the same file | Only for the release shipped | Yes | No: RefSeq's names, one release |
| Same gene names as Nearby genes | Yes | If the release matches | Ids only | Mostly |
| New download | None | None, but about 5 MB in the app for each species (**estimate**) | None | Yes |
| Own reference files, other species | Works if the file is a GTF | No | Yes | No |

**Recommended: the reference's own annotation.** Sandhill's reference
folder on the server already holds GENCODE 50's annotation, the one the
run used and the one Nearby genes' gene table was made from. So a gene is
drawn where the analysis thinks it is, under the name the tables use.

### The gene file

- **Made once per server and release,** by the daemon, in one pass over
  the annotation (about a minute, **estimate**; phase 0 measures it). It is
  kept with the reference beside Nearby genes' gene table, with the same
  lock and receipt (question 788's answer), and has its row in Sandhill's
  Files.
- **What it holds for each gene:** its name, id, kind (protein-coding,
  long non-coding…), chromosome, start, end, direction, and **one
  transcript to draw**: its exons and which part is coding.
- **Which transcript.** GENCODE tags the agreed main transcript of each
  protein-coding gene (`MANE_Select`, "one transcript at each locus",
  **read**) and one for every other gene (`Ensembl_canonical`). The gene
  file takes the first, else the second, else the longest. One line a
  gene keeps the row readable; IGV's stacks of transcripts are part of why
  it is hard to read.
- **Finding a place in it** needs no outside index tool: the genes are
  sorted by chromosome and start, and the daemon searches the sorted list.
  A second list sorted by name answers typing.
- **Size:** about 78,000 genes; 10 to 20 MB (**estimate**).
- **Its reader is a parser,** so it gets a property test of its rules
  (the project's rule for parsers), on made-up lines and on a small piece
  of the real human file.

### Typing a gene

- The field takes a **gene name** (`KLK3`, any case), a **gene id**
  (`ENSG00000142515`), or a **place** (`chr19:50,840,000-50,884,000`,
  `chr19:50850700`, or a region's id from the table).
- While typing, a dropdown lists the genes that start with what was typed,
  each with its place; ↵ goes to the first.
- Going to a gene shows the whole gene with a fifth of its length on each
  side, never less than 10,000 bases.
- A name that isn't found says "No gene named KLK33" under the field and
  the view stays.

### Zoomed far out

Past about 2 million bases in view, names would pile up. The row then
shows genes as plain bars, protein-coding ones only, and names appear
again on zooming in. The exact line is set by eye in phase 1.

## 5. What Juanjose sees and does

Drawings: `gene`, `step` and `guide`.

### Where it lives (question GB2)

- **A. A tab of its own, and a way in from the Guide (recommended).**
  - The tab is named **Signal** and sits beside the Guide's tab in the
    title bar, with its own mark. It belongs to the analysis as the Guide
    does. Its ⋯ menu has Open in a New Window, as a table's and a cell
    map's tabs have.
  - The Guide gets **Show the Signal** in Read quality and in Find changed
    regions. Find changed regions also gets a still picture, "Signal at
    the most changed regions" (section 6), and a short table of the most
    changed regions; the mark at the end of a row opens the Signal at
    that region.
  - Why: tracks need the window's full width, and the Guide's open step
    gives its figures a column a third as wide.
- **B. Only the tab.** Cheaper by the Guide's small table. The step would
  have no picture of the signal.
- **C. Inside the Guide's step only.** No new tab, but the tracks would be
  430 points wide in a 1512-point window with the AI shown, and gone when
  another step is open.

### The tab, top to bottom

- **The bar.**
  - The field, "Gene or place".
  - The place in view and its width ("chr19:50,840,000–50,884,000 · 44
    kb").
  - − and +, as the picture previews have.
  - **Groups | Every sample.**
  - Save as Figure…
  - ⋯ for the few things used rarely: Open in a New Window, Copy the
    Place, Copy the Tracks to This Mac…
- **The ruler,** with the chromosome's name at the left.
- **One track for each group,** in the order of Your samples' Levels, in
  the group's colour from the project's colours. Under the name: "3
  samples together".
- **One scale for every track,** fitted to the highest point in view and
  rounded up, written at the left of each track (10 at the top, 0 at the
  bottom). The tracks are per million reads, so equal heights mean equal
  signal. There is no setting for each track's own scale: with separate
  scales a weak sample looks like a strong one.
- **Every sample** shows each sample's track under its group, thinner and
  a little lighter. This is the check that matters: a region called
  opened should be higher in every R1881 sample, not in one alone.
- **Open regions:** the consensus regions as grey bars.
- **Changed regions:** opened in the project's red with a small arrow up,
  closed in its blue with a small arrow down. The arrows are there because
  the first group's colour is also a blue; the row's name and the arrows
  keep the two apart, and for colour-blind readers too.
- **Genes:** section 4.
- **Under the pointer:** a thin line down all the tracks and a small
  floating label with the place and each group's height there.
- **The list of changed regions,** in the rest of the tab's height:
  - Columns: Change, Fold change, Adjusted p, Region, Width, Nearest gene,
    Where (from Nearby genes: Promoter, Inside the gene, 4 kb before the
    gene…).
  - **All | Opened | Closed**, and the order (question GB4).
  - Clicking a row, or ↑ and ↓, or the two arrow buttons, goes to that
    region: the view shows the region in the middle with room on both
    sides (twenty times its width, never less than 10,000 bases) and
    marks it with a light band down every track. The count says "3 of
    24,316".
  - The line between the tracks and the list drags, as a pane's edge does.
- **The footer:** the comparison and its counts at the left; what the
  heights mean, the genome and where the files are at the right.

### Moving

- **Drag** the tracks sideways, or two fingers on the trackpad.
- **Zoom** by pinch, ⌘-scroll, or − and +, about the pointer.
- **Keys:** ← and → move a third of a screen; ↑ and ↓ step through the
  list; ⌘F goes to the field; Escape leaves the field.
- **Limits:** no closer than 40 bases in view, no farther than a whole
  chromosome. There is no view of every chromosome at once.

### Before and after the steps

- **After Find the peaks,** before Find changed regions has run: the
  tracks, the open regions and the genes show. In place of the list:
  "Find changed regions hasn't run yet. When it has, its regions are
  listed here."
- **After Find changed regions runs again** (other cut-offs, a sample left
  out): the list and the Changed regions row follow by themselves.
- **A sample left out** in Read quality keeps its bigWig; its track is
  drawn faint in Every sample, with "left out" under its name.

### What it doesn't have, on purpose

No track menus, no colour pickers, no loading of other files, no
alignments, no bookmarks, no sessions. The tab opens where it was last
left for this analysis, and that is all it remembers.

### The look

- The middle column's own surface. Names, numbers and the list at the
  label and small sizes through `look::label()` and `look::small()`. The
  list's rows at `look::dense_row()`.
- The bar is as high as the Guide's header; Save as Figure… is Sandhill's
  Button; − and + and ⋯ are icon buttons.
- The accent only for what is picked: the picked row and the band.
- The floating label is the floating surface.
- Group colours come from the project's colours and follow Colour-blind
  safe. In Dark, each is drawn a step lighter, as the data explorer's
  colours are, so they read on the dark surface.
- A new icon in the catalog for the tab: the wave of the bigWig file
  icon, drawn as a line (`docs/design/ui/icons/catalog.json`).
- Motion only for going to a place: about 0.2 seconds, no bounce, none
  under Reduce Motion.
- Spoken labels for the tracks ("Vehicle, signal track"), and the list is
  an ordinary table to VoiceOver.

## 6. Saving a figure

Drawing: `figure`.

**R draws it,** as the cell map's saved figure is drawn by R or Python
(question 620) and as every figure of the two Guides is (questions 835 and
874). A picture of the screen would be in the screen's size and colours,
not a paper's.

- **Save as Figure…** in the tab's bar. The daemon runs a new action of
  `quick.R` in the analysis's R:
  - rtracklayer reads the stretch in view from the same bigWigs;
  - it draws the tracks that are showing (Groups or Every sample) on one
    scale, the changed regions, and the genes from the gene file;
  - in the project's colours, with PubOmixR's style like the step's other
    figures.
- **It opens in the plot window,** like any figure a button made. There,
  Save draws it again at the size, resolution and format picked (PNG, SVG
  or PDF), as for every Guide figure.
- **It is kept with Find changed regions** as "Signal at KLK3" (the gene in
  view, or the place), in `results/figures/`, with its script, so the
  report, the slides and the scripts can place it (question GB5).
- **Its options** are a figure's options like the others': title, text
  size, which tracks, the height of the scale (fitted, or a number so two
  figures compare), gene names on or off. They open in the step, as
  question 831 settled.
- **The step's own picture,** "Signal at the most changed regions": six
  small panels, the six most changed regions with each group's signal,
  drawn when Find changed regions finishes. This is the region figure
  phase 3 promised, and it goes into the report like the volcano.
- **No new R package.** rtracklayer is installed with Nearby genes. Gviz
  and the like would each be a large install for one figure.
- **Not offered:** copying the tab's own picture. If he wants a quick
  picture for a message, macOS's screenshot does it. Question GB5 has it
  as a choice.

## 7. The rest of phase 3

| Phase 3 as approved | In this plan |
|---|---|
| Sandhill's IGV session | **Stays, smaller:** written only into the folder Copy the Tracks makes (section 8) |
| Open in IGV | **Goes** (question GB6) |
| Copy the Tracks to This Mac | **Stays, as an extra,** in the Signal's ⋯ menu. It is no longer needed to look at the signal |
| The region figure | **Stays, and grows:** the step's picture and Save as Figure (section 6) |
| Storage rows | **One row, for the gene file** (BWA's index has no row yet; see Storage below) |
| Recent's entry | **Stays** as approved |
| The notification's words | **Stay** as approved |

**Copy the Tracks to This Mac (1.6 GB)…**
- For someone who wants the tracks in another program, to send them to a
  colleague, or to keep them when the server's results are deleted.
- Asked first with the size: a review naming what is copied (each bigWig
  with its size, the open regions and the changed regions as BED files,
  the IGV session) and the folder, picked with the system's folder
  picker.
- Copied with the mechanism Download to this Mac already uses (4 MiB
  pieces, a temporary name until whole), as a job with a progress bar and
  Stop. The alignments stay on the server.
- Phase 4 measures the time for the ENCODE study's 1.579 GB.

**Storage.** Sandhill's Files on the server lists neither BWA's index nor
the three small files: it lists only kept STAR indexes (corrected on
2026-12-08; this said the BWA index was listed since phase 1). BWA's
index's row is Juanjose's open question Q1011, on the ChIP-seq phase 1
page, not this plan's. It gains "Gene file, GENCODE 50" (10 to 20 MB,
**estimate**), with Remove asked in its row and refused while a Signal
tab uses it. Nothing new is kept on the Mac: no
cache on disk (section 3). A folder made by Copy the Tracks is his own
folder, not Sandhill's.

**Recent and the notification.** Today Recent says nothing for an ATAC-seq
analysis. As approved: Recent says "Finding peaks: 4 of 6 samples", "Peaks
ready" or "Stopped: no space left", and the macOS notification names the
analysis and the server.

## 8. Open in IGV

Question GB6.

- **A. No button; the session comes with Copy the Tracks (recommended).**
  The copied folder holds `igv_session.xml` with paths relative to itself,
  the group tracks first in their colours and the changed regions. Someone
  who uses IGV opens that file; Sandhill never starts IGV, checks for it
  or links to its download page. Costs: a session writer of about a
  hundred lines and one check in phase 4.
- **B. As approved on 2026-11-29:** an Open in IGV button too. Costs:
  finding IGV on the Mac, the line and link when it isn't there, and a
  second way to do what the Signal tab does, in the Guide's main path.
- **C. Nothing for IGV.** Costs: a colleague who wants IGV builds the
  session by hand. nf-core's own session only works where the results
  were made (**read**, ATAC-seq plan).

GENCODE's scaffold names differ from IGV's (ATAC-seq plan, section 8).
The check stays in phase 4 if A or B is chosen. It doesn't touch the
Signal tab, which uses the run's own names throughout.

## 9. Reuse later

What the tab needs is not about ATAC-seq: **a list of signal tracks with
their groups, lists of regions, the gene file, and a table to step
through.** Each use below is a small plan of its own; none is in these
phases.

| | Tracks | The list to step through | New |
|---|---|---|---|
| ChIP-seq, CUT&RUN, CUT&Tag (ATAC-seq plan, section 9) | nf-core's bigWigs, the same kind | Changed regions, the same | The control (input DNA or IgG) as a grey track under its sample |
| Bulk RNA-seq, the full pipeline | nf-core/rnaseq's bigWigs, which the runner already knows (`star_salmon/bigwig`) | Changed genes: a row goes to the gene | Two tracks a sample when the library is stranded; exons matter more, so the Genes row may want every transcript |
| Any bigWig or BED in Files | The file itself | None | "Open in Sandhill" for these kinds, which today offer only the default app; genes shown when the project has a reference with the same chromosome names |
| The DNA letters and where a motif sits | The genome's sequence file, read in parts with its index | Motifs' table | A letters row when fewer than about 200 bases are in view |

The daemon's reader and the app's track view are written once. Each
pipeline adds only its list of tracks.

## 10. How it is built, and the phases

### How it is built

- **Daemon:** a `signal` module (`crates/daemon/src/signal/`): the bigWig
  reader on bigtools, the region lists (read from the BED files and the
  step's saved table, kept sorted in memory), the gene file's maker and
  reader, and the calls of section 3. A new R action in `quick.R` for the
  figure. bigtools without its `remote` and `cli` features, so it brings
  no web client.
- **Proto** (`crates/proto/src/signal.rs`, `docs/protocol.md`): the calls
  and their answers.
- **App:** a `signal` module beside the cell map's: the tab's state, the
  pieces kept in memory, the track view (ruler, tracks, regions, genes,
  the band, the pointer's label), the field with its dropdown, and the
  list, built on the data explorer's table. The Guide's two buttons and
  small table.
- **Tests.**
  - Daemon, on a real file: a small human bigWig kept with the tests (a
    few MB: one stretch of a public ENCODE human track), read at several
    details and checked against numbers worked out from the same file's
    base-by-base data.
  - Property tests (the project's rule): for any window and any number of
    columns, the columns cover the window with no gap or overlap, and each
    mean lies between that stretch's lowest and highest value; the gene
    file read back equals what was written; a typed place parses to
    itself.
  - App: zooming about a point, dragging, the pieces asked for, the list's
    stepping, each state's words, in nsh's test driver; the pictures in
    light and dark.
  - The integration test that every daemon feature gets, here with a real
    R for the figure.
- **Licences:** bigtools is MIT, already an accepted licence in
  `notices/about.toml`; cargo-about lists it in the app's notices.
- **Nothing installed** on the Mac or the server. No new R package.

### Phases

Each ends with something checked on real human data: the LNCaP androgen
study (GSE247591, phase 2's study) and ENCODE's GM12878 against K562
(phase 1's), both already on the lab server. Never mouse or another
species.

**Phase 0. The trial: is the reader right and fast? (small; no screen)**
- Built: the bigWig reader and `signal_read` in the daemon, the gene
  file's maker, and a timing test that isn't run by default.
- Measured on the lab server's LNCaP results (six sample tracks and two
  group tracks), read-only:
  - 1,000 windows picked the same way every time, from 2,000 bases to a
    whole chromosome, at 1,360 columns: the daemon's means against
    rtracklayer's `summary()` on the same files, in the analysis's R;
  - the time of a view of eight tracks: the first read after the files
    have been left alone, later reads, and the slowest of the 1,000;
  - the size of an answer;
  - the gene file from GENCODE 50: time, size, and that KLK3, TMPRSS2,
    FKBP5 and NKX3-1 come back at the places the annotation gives.
- **The lines, written now:** every mean within 1% of rtracklayer's, or
  the difference explained; a later view of eight tracks answered in
  under 0.3 seconds and a first one in under 2; an answer under 200 KB;
  the gene file made in under 3 minutes.
- **Stop and ask if** any line fails. The numbers go into this plan. If
  the reader can't be trusted, the choice goes back to Juanjose: way C
  (stills) or way A.

**Phase 1. See the signal (large).**
- Built: the Signal tab with the bar, the ruler, the group tracks, Every
  sample, Open regions, Genes, the field, dragging and zooming, the
  pointer's label, the states of section 3, Show the Signal in Read
  quality.
- *Juanjose opens:* the LNCaP study, types KLK3, FKBP5 and TMPRSS2, and
  sees R1881 higher than Vehicle at the known androgen-responsive places,
  in every sample.
- *Checked beside ENCODE:* the ENCODE study at GATA1
  (chrX:48,762,000–48,806,000). Sandhill's K562 track should show the
  hills ENCODE's own K562 track shows there and GM12878 shouldn't, as in
  `igvjs-capture.png`.
- *Measured:* dragging eight tracks stays smooth (60 pictures a second on
  his Mac). **Stop and ask** if it doesn't; the fix would be drawing each
  track once into a picture and moving that.

**Phase 2. Step through the changed regions (medium).**
- Built: the Changed regions row, the list with its order and filter, ↑
  and ↓, the band, Show the Signal and the small table in Find changed
  regions.
- *Juanjose opens:* LNCaP's changed regions and walks the first twenty.
- *Checked, with its line written now:* for the 200 most changed regions,
  the group whose track is higher in the region is the group the table
  says, in at least 95%. The tracks are per million mapped reads and the
  table is normalised by usable fragments, so a few may differ; each one
  that does is listed.

**Phase 3. The figure (medium).**
- Built: Save as Figure, its options, "Signal at the most changed
  regions" in the step, both in the report, the slides and the scripts.
- *Juanjose opens:* the saved figure at KLK3 from the LNCaP study in the
  plot window, saves it as a PDF at 7 by 4.5 inches, and writes the
  report.
- *Checked:* at 20 places the figure's heights equal the tab's; Colour-blind
  safe changes both.

**Phase 4. The rest of phase 3 (small to medium).**
- Built: Copy the Tracks to This Mac with its review and the IGV session;
  the gene file's row in Sandhill's Files; Recent's words and the
  notification's.
- *Juanjose opens:* the ENCODE study's copied folder on his Mac.
- *Measured:* the time to copy its 1.579 GB. *Checked:* every copied file
  has the size and checksum of the server's; the session opens in IGV
  2.19.9 with the tracks at GATA1 as in the Signal tab.

**Later, each its own decision:** section 9's four, and looking at copied
tracks with the server away.

## 11. What can go wrong

- **bigtools is one author's work.** MIT; its last release is from June
  2026 and its last change from August (**read**).
  - The bigWig format hasn't changed since 2010, so a pinned version keeps
    reading the files nf-core writes.
  - Sandhill's own tests compare it with rtracklayer on real human files,
    so a wrong number shows.
  - If it is ever abandoned and breaks: a second MIT reader exists
    (`bigwig` 0.1.0, October 2026, one release, **read**), and what
    Sandhill uses of the format (the header, the index, the summary
    levels) is a few hundred lines it could own.
- **A bigWig without summary levels.** nf-core's have them. One made by
  another tool might not; far out, reading it would be slow. The daemon
  stops after a set time and the row says "This track is too slow to draw
  this far out. Zoom in." Only section 9's "any bigWig" can meet this.
- **Drawing speed with many samples.** Twenty-four samples and their
  groups are about 40,000 bars. Phase 1 measures eight tracks; if large
  studies stutter, tracks out of sight aren't drawn, and each track is
  drawn once into a picture.
- **A very large list.** 100,000 changed regions: the list is the data
  explorer's table, which already shows only the rows in sight.
- **The numbers differ from IGV's.** IGV shows the mean of each column by
  default, as this plan does (**read**: igv.js's `windowFunction`), so
  they should agree. A hill narrower than a column is lower than its true
  top in both; the daemon also sends each column's highest value, and the
  pointer's label gives it when the two differ.
- **nsh changes.** The tab uses only ordinary views and drawing, not the
  graphics card's box, so it is no more exposed than the rest of the app.

## 12. Settled lines this touches, and what to record once approved

- **ATAC-seq plan, answer 10** ("Seeing the signal: Sandhill's own IGV
  session, Open in IGV, Copy the Tracks to This Mac, the region figure;
  the person installs IGV") is replaced by this plan's answers.
- **`docs/decisions/window.md`,** the Bulk ATAC-seq paragraph: the Signal
  tab, its two ways in, and what phase 3 became.
- **`docs/decisions/editor-and-kernels.md`:** a section "Signal" after
  "Cell map": what is drawn, where the numbers come from, one scale, no
  track settings, the saved figure drawn by R.
- **`docs/decisions/files.md`:** nothing yet. A bigWig opened from Files
  is section 9's, later.
- **`docs/decisions/licences.md`:** bigtools (MIT) in the daemon; the IGV
  session written for IGV (MIT) without shipping or starting it.
- **`docs/design.md` and `docs/protocol.md`:** the calls, when built.
- **`CLAUDE.md`:** this plan is in its list of design docs (done with this
  plan).

## Questions for Juanjose

Each with its choices, the one I recommend and why. They get their
numbers when asked.

**GB1. How should the browser be built?**
- **A (recommended): Sandhill draws it itself.** It looks like Sandhill,
  needs one message a view, and adds one small library. Costs: the most
  new work in the app; it does less than IGV.
- B: igv.js inside Sandhill. Costs: four pieces of plumbing Sandhill lacks,
  a white web page with IGV's own buttons in both themes, and Sandhill's
  own gene search and R figure anyway.
- C: only still pictures drawn by R, with Previous and Next. Costs: no
  dragging or zooming, seconds a step.

**GB2. Where does it live?**
- **A (recommended): a Signal tab beside the Guide, and Show the Signal in
  the Guide's steps,** with a still picture and a short table in Find
  changed regions. Tracks get the window's full width.
- B: only the tab.
- C: only inside the Guide's step. Costs: tracks a third as wide.

**GB3. What shows first?**
- **A (recommended): one track for each group,** with Every sample one
  click away. Two rows read at a glance; six or twelve don't.
- B: every sample from the start. Costs: a long page for large studies;
  shows a bad sample sooner.

**GB4. In what order does the list of changed regions start?**
- **A (recommended): biggest change first** (by fold change). The first
  regions are the ones the eye can confirm.
- B: most certain first (smallest adjusted p), as the tables are sorted.
  Costs: the top is often strong, wide regions that changed only a
  little.
Either way the other order is one click away.

**GB5. What happens to a figure saved from the Signal?**
- **A (recommended): R draws it; it is kept with Find changed regions and
  goes into the report, the slides and the scripts,** where it can be
  removed. A figure for a paper should be made by code that can be run
  again.
- B: R draws it and it is only a file in `results/figures/`.
- C: A, and also Copy Picture for the tab as it looks. Costs: a second
  kind of picture that doesn't follow the figure options.

**GB6. What stays for IGV, and Copy the Tracks to This Mac?**
- **A (recommended): Copy the Tracks to This Mac stays as an extra and
  puts an IGV session in the folder; no Open in IGV button.** IGV users
  lose nothing, and the Guide has one way to see the signal.
- B: both, as approved on 2026-11-29.
- C: neither. Costs: tracks leave the server only file by file through
  Files.

**GB7. What is the tab called?**
- **A (recommended): Signal.** It is the ATAC-seq plan's own word
  ("Seeing the signal") and says what is shown.
- B: Genome browser. Costs: it promises more than this is.
- C: Tracks.

**GB8. Approve the plan?** Approve, or approve phase 0's trial only and
decide the rest on its numbers, or change it (say what).

## Juanjose's answers (2026-12-07)

Asked on one page as Q940–Q947 (GB1–GB8 above). He took every
recommendation and approved the plan:
- GB1 (Q940): A, Sandhill draws the browser itself; igv.js is not
  embedded.
- GB2 (Q941): A, a Signal tab beside the Guide, with Show the Signal, a
  still picture and a short table in Find changed regions.
- GB3 (Q942): A, one track for each group first; Every sample one click
  away.
- GB4 (Q943): A, the list of changed regions starts with the biggest
  change.
- GB5 (Q944): A, R draws a saved figure; it is kept with Find changed
  regions and goes into the report, the slides and the scripts.
- GB6 (Q945): A, Copy the Tracks to This Mac stays as an extra with an IGV
  session in its folder; no Open in IGV button.
- GB7 (Q946): A, the tab is called Signal.
- GB8 (Q947): approved, built in the phases of section 10, phase 0 first.

## Phase 0 measured (2026-12-07)

Built in the background program, with no screen: the bigWig reader on
bigtools 0.5.8 and the call `signal_read` (`crates/daemon/src/signal.rs`,
`crates/proto/src/signal.rs`, `docs/protocol.md`), the gene file's maker
(`signal/genes.rs`), their tests on a small human file, and the trial,
a test that runs only when asked (`crates/daemon/tests/signal_trial.rs`).

**Every line passed. Phase 1 can start.**

### How it was measured

- **Where:** the lab server, on the LNCaP study's results (GSE247591):
  the six sample tracks and the two group tracks, 342 MB to 1.28 GB each,
  5.6 GB in all, read only. The server has 32 processors and an NVMe
  disk.
- **What ran:** the trial program, built the way the server's
  `sandhilld` is built (optimised, for Linux, with Zig), from one
  temporary folder that was deleted afterwards. It times the daemon's own
  answer: reading the eight tracks and making the reply line it sends.
  The trip over ssh to the Mac isn't in the times.
- **Cold first view:** before the trial, none of the eight files was in
  the server's memory (`fincore`: 0 bytes of each), so the first view
  read everything from the disk.
- **The 1,000 windows:** a chromosome picked by its length (1 to 22, X,
  Y), a width spread evenly on a log scale from 2,000 bases to the whole
  chromosome, and every 25th window a whole chromosome; the same windows
  every time. Each at 1,360 columns, as in a 1512-point window. Read
  twice.
- **rtracklayer:** 1.72.0 in R 4.6.2, the analysis's own R and library,
  used read only, `summary(BigWigFile, which, size = 1360, type =
  "mean")` and `"max"` on the same 1,000 windows. It took 11.2 seconds
  for the eight tracks.
- **How each line was judged, written before the run:** a mean passes
  when it is within 1% of rtracklayer's and a column empty on one side
  must be empty on the other; a later view passes only if the slowest of
  the 1,000 is under 0.3 seconds; the answer is the whole reply line,
  under 200,000 bytes.

### The lines

| Line, written in advance | Measured | |
|---|---|---|
| Every mean within 1% of rtracklayer's `summary()` | 10,880,000 columns (8 tracks, 1,000 windows, 1,360 columns): 1,382,701 empty in both, **0 empty in one only, 0 over 1%**. The largest difference is 0.000006% (6.0 × 10⁻⁸, the rounding of a 32-bit number). The highest values are identical in every column | Pass |
| A first view of eight tracks under 2 seconds | **0.006 seconds** at KLK3 (chr19:50,840,000–50,884,000, 44 kb), nothing in memory | Pass |
| A later view of eight tracks under 0.3 seconds | First reading of the 1,000: median **0.0016 s**, 95% under 0.0026 s, slowest **0.0127 s** (chr2:167,714,746–167,717,115, its data read from the disk). Second reading: median 0.0015 s, slowest 0.0055 s. The same view again: 0.0013 s | Pass |
| An answer under 200 KB | **118,026 bytes** at most, the whole reply line (eight tracks, 1,360 columns, a mean and a highest value each) | Pass |
| The gene file made in under 3 minutes | **9.4 seconds** from GENCODE 50's annotation (232 MB, compressed): 78,941 genes, 20,131 of them protein-coding, **10.5 MB** | Pass |
| KLK3, TMPRSS2, FKBP5 and NKX3-1 at the places the annotation gives | All four at their `gene` lines' places, each drawn with the transcript the annotation tags MANE Select (table below) | Pass |

| Gene | Place in the annotation (1-based) | Strand | Transcript drawn | Exons |
|---|---|---|---|---:|
| KLK3 | chr19:50,854,915–50,860,767 | + | ENST00000326003.7 | 5 |
| TMPRSS2 | chr21:41,464,296–41,531,116 | − | ENST00000332149.10 | 14 |
| FKBP5 | chr6:35,572,945–35,728,622 | − | ENST00000357266.9 | 11 |
| NKX3-1 | chr8:23,678,697–23,682,953 | − | ENST00000380871.5 | 2 |

### Why the numbers agree so closely

The daemon follows the rules of UCSC's own code, which rtracklayer runs
(`bbiRead.c` in rtracklayer 1.72.0, read on 2026-12-07): the same
column edges, the same summary level (the coarsest whose records are no
longer than half a column), a mean over the bases with data, and a
record split between two columns counted in proportion. So the Signal
tab and a figure R draws will show the same heights.

### What else was seen

- **Each file has ten summary levels,** the finest 176 to 592 bases a
  record. So a view up to about 480 kb wide is read base by base; 491 of
  the 1,000 windows were, and still answered in milliseconds. The rest
  used 176, 704, 2,816, 11,264 or 45,056 bases a record.
- **Against the estimates in this plan:** the answer is 118 KB, at the
  top of the 20 to 120 KB guessed, because each column carries two
  32-bit numbers in base64; the gene file took 9 seconds, not about a
  minute, and is 10.5 MB, at the low end of 10 to 20.
- **bigtools' writer has a fault Sandhill doesn't meet.** Making the test
  file, bigtools' own `bedgraphtobigwig` gave the stretch after a gap the
  gap's bases in its summary records. Sandhill uses bigtools' reader
  only, and nf-core writes its tracks with UCSC's tool; the test file
  keeps no gap, and a test checks every summary record of it against its
  text (`crates/daemon/tests/fixtures/signal/README.md`).

### Not measured or not built in phase 0

- The trip over ssh to the Mac, and anything on screen: phase 1.
- The gene file's lock and receipt in the reference folder, and its
  Storage row: the maker writes where it is told; phase 1 keeps it with
  the reference when `signal_describe` reports it, and phase 4 adds the
  row. `signal_describe`, `signal_regions`, `signal_genes` and
  `signal_find_gene` are phase 1 and 2's.
- A bigWig without summary levels (section 11): nf-core's have ten; a
  time limit for such files waits for section 9's "any bigWig".
- The ENCODE study on the lab server: phase 0 measured LNCaP, as written.

## Phase 1 built (2026-12-08)

Built: the Signal tab (`app/src/panes/signal/`) and the daemon's
`signal_describe`, `signal_genes`, `signal_find_gene` and
`signal_regions` (`crates/daemon/src/signal/`, `docs/protocol.md`).

**What Juanjose sees.**
- **Show the Signal** in Read quality, under Open MultiQC's Report and
  Open ataqv's Report: "Each group's signal along the genome, in a tab
  beside the Guide."
- **The Signal tab** after the Guide's in the title bar, with the
  bigWig wave as its mark (a new icon, `signal`) and an ×. Close Tab
  closes it. Reopening the analysis brings it back where it was left,
  in Groups or Every sample.
- **The bar:** "Gene or place" (⌘F; the genes that start with what is
  typed drop down with their places; ↵ goes to the first; "No gene named
  KLK33" and the view stays), the place and its width, − and +, the
  spinner after a third of a second of waiting, Groups | Every sample,
  and ⋯ with Open in a New Window and Copy the Place.
- **The rows:** the ruler with the chromosome's name; one track per group
  in Your samples' order and the project's colours (a step lighter in
  Dark), each sample's under its group with Every sample; Open regions;
  Genes with "GENCODE 50" under the name. One scale, written at the left
  of each track. A line and a floating label follow the pointer.
- **Moving:** dragging, two fingers sideways, a pinch, ⌘-scroll and a
  mouse wheel, − and +, ← and → (a third of a screen).
- **The footer:** "6 samples in 2 groups · 205,757 open regions" and
  "Signal per million reads · GRCh38 · on lab-server". Before Find
  changed regions there is nothing to count, so phase 1 counts the
  samples, groups and open regions; phase 2 adds the comparison.

**How it was checked.** On the lab server, with copies of both studies
in one temporary folder (Sandhill's own files copied, nf-core's results
linked and only read), a test daemon installed in that folder, and the
gene file made in a release folder there; all of it deleted afterwards.
On this Mac, a test copy of the app with its own home and daemon, driven
by the check aid. Pictures in light and dark.

- **LNCaP at KLK3** (chr19:50,840,001–50,884,000, the drawing's view):
  R1881 is far higher than Vehicle at the enhancer 4 kb before KLK3, at
  its promoter and at KLK2's, and Every sample shows it in all three
  R1881 samples. At the enhancer the label reads Vehicle 0.31, R1881 1.1.
  Vehicle_REP3, the sample Read quality warns about (FRiP 17.6%), is
  visibly the faintest.
- **ENCODE at GATA1** (chrX:48,762,001–48,806,000): K562 has hills at
  about 48,783 kb, 48,786–48,787 kb (GATA1's start) and 48,795 kb, and
  GM12878 none there; both are open at HDAC6's promoter. This is what
  ENCODE's own tracks show in `igvjs-capture.png`. At GATA1's start the
  label reads GM12878 0.04, K562 0.82.
- **The gene file** was made once, on the first gene typed, 10.5 MB from
  GENCODE 50 (as phase 0 measured), with its receipt and lock; the
  second study found it kept.
- **The server away:** with the link cut, what was read before stays,
  the footer says "Not connected to lab-server. Showing what was read
  before.", and a place not read is empty. After Reconnect (the device
  menu's; Sandhill doesn't reconnect a lost link by itself) the tab read
  the rest by itself.

**Measured: dragging eight tracks** (LNCaP, Every sample, 44 kb, a
debug build, which is slower than the app as shipped). The line: smooth,
60 pictures a second.

| Drag, 5 s, three times | Frames a second | Each track drawn a second | Gaps: median, 95%, longest |
|---|---:|---:|---|
| Mouse moves posted as the system posts them, one a display frame | 59.9, 60.0, 60.0 | 59.8 each time | 16.7 ms, 17.1 to 17.3 ms, 19 to 26 ms |
| The view moved once a display frame | 60.0 each time | 59.8 each time | 16.7 ms, 16.8 ms, 21 to 22 ms |

**Passed:** the tracks follow every frame. (A first try waited for each
posted move to be taken before the next frame and gave 57.7 to 58.7; that
was the posting, not the drawing.) No picture of each track was needed.

**Changed on the way.**
- A group without its own track (a run continued without group tracks)
  is averaged by the app from its samples' columns, not by the daemon:
  the same numbers, one call fewer.
- The gene file is made by the first `signal_genes` or `signal_find_gene`
  (about ten seconds, "Making the gene file from GENCODE 50…" in the
  Genes row), not when `signal_describe` reports it.
- Where the tab was left is kept in this Mac's settings with the
  project's other window state, not in the project.
- Gene names: where genes overlap, up to three lanes; a gene past them is
  drawn without its name.
- Going to a place moves the view there in 0.2 s, easing out with no
  bounce, along the same chromosome; at once under Reduce Motion or to
  another chromosome. Reads wait until it rests.

**Not built here:** the Changed regions row, the list, ↑ and ↓, the band
and Find changed regions' table (phase 2); Save as Figure (phase 3); Copy
the Tracks to This Mac (phase 4).

Also checked: − and + (44 to 88 kb and back), ← and → (a third of a
screen), Open in a New Window (the Signal in its own window, "The Signal
is open in its own window." and Show Here in the tab).

**Not tried:** a real trackpad's pinch and two fingers, ⌘-scroll, Copy
the Place by hand; VoiceOver; Interface sizes other
than the default; a study with more than eight tracks; a track whose file
is gone (its words are in place and the daemon's test covers the
answer); the spinner (the lab's network answered every read well under a
third of a second).

## Phase 2 built (2026-12-08)

Built: the Changed regions row, the list of changed regions under the
tracks with its order and filter, ↑ and ↓, the band on the region
chosen, and Find changed regions' way in (`app/src/panes/signal/changed.rs`
and `list.rs`; the daemon's `signal_changed` and `signal_changed_in`,
`crates/daemon/src/signal/changed.rs`, `docs/protocol.md`).

**What Juanjose sees.**
- **Find changed regions** gets, under its All results and Changed
  regions rows, "Most changed regions" with **Show the Signal** at its
  right and a short table of the five most changed regions, biggest
  change first: the change with its arrow, the fold change, the region
  and the nearest gene. The wave at the end of a row opens the Signal at
  that region, chosen in its list.
- **The Changed regions row,** under Open regions: opened in the
  project's red with a small arrow up, closed in its blue with one down;
  in Dark their light shades, as the step's tiles have them. Past 400 in
  view, the bars without arrows.
- **The list,** in the rest of the tab's height: "Changed regions",
  All | Opened | Closed, the order ("Biggest change first"; a click makes
  it "Most certain first" and back), "5 of 62,309" and ↑ ↓. Its columns:
  Change, Fold change, Adjusted p, Region, Width (bases), Nearest gene,
  Where. A click on a row, ↑ and ↓ (the keys or the two buttons) go to
  that region: in the middle, twenty times its width and never less than
  10 kb, with a band down every row in the accent. The list's top edge
  drags. The list is the data explorer's table, which makes only the
  rows in sight; the daemon sends the rows in pages.
- **Before Find changed regions has run:** in the list's place, "Find
  changed regions hasn't run yet. When it has, its regions are listed
  here.", and no Changed regions row.
- **The footer** says the comparison and its counts once the step has
  run: "R1881 against Vehicle · 55,400 opened · 6,909 closed".
- **When the step runs again,** the list, the row and the Guide's short
  table are read again by themselves.

**How it was checked.** As in phase 1: on the lab server, a copy of the
LNCaP study in one temporary folder (Sandhill's files copied, nf-core's
results linked and only read, the annotation linked into a release
folder there) with a test daemon in that folder; on this Mac, a test copy
of the app with its own home and daemon, driven by the check aid. All of
it deleted afterwards. Pictures in light and dark.

**The line, written in advance (section 10).** For the 200 most changed
regions, the group whose track is higher in the region is the group the
table says, in at least 95%.

| Line | Measured | |
|---|---|---|
| The 200 most changed regions, the list's own first 200 (biggest change first): the higher group track is the group the table says, in at least 95% | **200 of 200** (100%); no region differs. 193 are opened and 7 closed. In all 200, every sample of the higher group is above every sample of the other too, and the higher group's mean is at least 10.2 times the other's | Pass |
| The list counts what the step counted | 55,400 opened and 6,909 closed, the numbers the step recorded | Pass |

How it was measured: the daemon's own `signal_changed` and `signal_read`
(one column over the region: the mean over its bases with data, as the
tab reads it) in a test that runs only when asked
(`crates/daemon/tests/signal_changed_trial.rs`), built for Linux and run
on the server's copy. A tie, or a track with no data there, would have
counted as differing.

On screen, with LNCaP:
- From the Guide's FKBP5 row (the fifth), the Signal opened at
  chr6:35,715,933–35,729,233 with the region in a band and "5 of 62,309":
  R1881 far above Vehicle there, in each of the three R1881 samples with
  Every sample, and Vehicle flat.
- ↓ and ↑, pressed as the system presses keys, step one row each, also
  after a click on a row has given the table the keyboard; a click on
  SYT1's row goes there.
- Opened and Closed list 55,400 and 6,909 rows. Most certain first
  starts with FKBP5, NCAPD3 and KLK2, the regions the step's own sentence
  names as most significant.

**Changed on the way.**
- **The order** is switched by its own words: "Biggest change first", a
  click away from "Most certain first".
- **Where** is Nearby genes' place as its table writes it ("Promoter",
  "Other intron", "Between genes"…), not the drawing's "4 kb before the
  gene": the table has the place and the distance from the nearest
  gene's start, not which side of the gene a region between genes lies.
- **The fold change** is the fold, "48.7-fold" (2 to the size of the
  log2 change), the direction in the Change column; an adjusted p that R
  wrote as 0 is said "< 1 × 10⁻³⁰⁰".
- **The Guide's short table** has five rows (the drawing four) and no
  Open the Table of its own: the Changed regions row above it opens the
  same table.
- **↑ and ↓ are the tab's,** so one press is one step whether or not
  the list's table has the keyboard. They give way to a focused view's
  own arrows (the Terminal's, a tree's), and come before the table's own
  only while the table has the keyboard.
- **One comparison:** the list is the step's first comparison. A study
  of three or more groups would need a choice; not built.
- **What is kept:** the list starts with All, biggest change first, each
  time; besides the place and Groups | Every sample, the tab now keeps
  the list's height.
- A region asked for from the Guide decides where the tab first opens.

**Not built here:** Save as Figure and the step's still picture,
"Signal at the most changed regions" (phase 3); Copy the Tracks to This
Mac (phase 4).

**Not tried:** on screen, the list before Find changed regions has run
and after the step runs again (the daemon's test covers both answers);
dragging the list's edge and a real mouse or trackpad by hand; VoiceOver;
Interface sizes other than the default; a study of three or more groups;
the ENCODE study.

## Phase 3 built (2026-12-08)

Built: Save as Figure in the Signal tab with its options, "Signal at the
most changed regions" in Find changed regions, and both in the report, the
slides and the scripts (`app/src/quick/guided/signal_figures.rs`;
`signal_view_plot` and `signal_top_plot` in
`crates/daemon/assets/quick/quick.R`; `signal_plot` and
`most_changed_signal_plot` in `sandhill-figures.R`). Also fixed: a gene's
name drawn where its line isn't (FKBP5 at the left edge of its fifth
changed region in phase 2's picture). PubOmixR needed no change: the
figures take its theme. No new R package: rtracklayer, which Nearby genes
installs, is now also among the packages Find changed regions checks.

**What Juanjose sees.**
- **Save as Figure…** in the Signal's bar, before ⋯. R draws the stretch
  on screen, in the tab's own columns and rows (Groups or Every sample),
  in the project's colours, and the figure is kept with Find changed
  regions as "Signal at KLK3". It is named after the gene typed in the
  field while that gene's line is in view, else the protein-coding gene
  nearest the middle, else the place ("Signal at
  chr19:50,837,841-50,877,841"). Saving again under the same name
  replaces it. It opens in the plot window, titled "Signal at KLK3 · Find
  changed regions", where Save draws it again at the size, resolution
  and format picked (PNG, SVG or PDF). The button is dimmed, with a
  tooltip saying why, until Find changed regions has run; while R draws,
  the tab's footer says "Drawing Signal at KLK3 in R…", or that the
  figure waits for R to finish a step.
- **The figure** (drawing `figure`): the title and the place with the
  genome; one row for each group, each sample's under it with Every
  sample (lighter, a sample left out faint with "(left out)"); one scale,
  written at the left of every row, under "Signal (per million reads)";
  the Changed row, each region's extent with a triangle over it, up in
  the project's higher colour for opened, down in its lower colour for
  closed; the Genes row, one transcript each with its exons (taller where
  it codes), arrowheads the way it reads and its name under where its
  line comes into view; the ruler in Mb; the legend. No text is bold.
- **Find changed regions** draws "Signal at the most changed regions"
  with its other figures, beside the heatmap, with Options… (drawing
  `guide`): the list's first six regions, biggest change first, each in
  the tab's own view of it (twenty times its width, at least 10 kb); in
  each small panel every group's signal on the panel's one scale ("0-5"
  at its top right) and the region under it with its triangle; the
  nearest gene and the place above. A step run before phase 3 shows the
  button "Signal at the Most Changed Regions" in its place.
- **"Saved from the Signal"** under the step's short table: each saved
  figure with Options… and Remove. Remove is asked in its row ("Remove it
  from the step and the report?", Cancel, then the red Remove; Escape
  cancels) and takes the figure out of the step and so out of the next
  report; its picture stays in `results/figures/`.
- **Their options** open in the step (Q831): Colours (the project's), the
  tracks shown (Groups or Every sample), the scale (fitted, or up to a
  number typed, so two figures compare), gene names, text size and title;
  the step's own picture has colours, the scale, text size and title.
- **Kept with the step.** Each figure is a recorded request of Find changed
  regions with its picture in `results/figures/`
  (`find-changed-regions-signal-klk3-<comparison>.png`,
  `…-signal-most-changed-<comparison>.png`). Saving, keeping options or
  removing one puts the Report out of date. Change…'s new cutoffs draw
  them again with the cutoffs; the step run again (another method, a
  sample left out) draws the saved ones again with their comparison's
  fresh table, keeping their stretch and options.
- **The report, the slides and the scripts** place them as the step's
  other figures (Q944, `report-slides-plan.md`): a picture each in
  `report.qmd`, a slide each ("Signal at KLK3"; "R1881 against Vehicle:
  the signal at the most changed regions"), and a script each calling
  `signal_plot()` or `most_changed_signal_plot()` with every option named,
  the tracks as the project's own paths and the genes drawn written out.

**How it was checked.** On the lab server, a copy of the LNCaP study
(GSE247591) in one temporary folder: Sandhill's files copied, nf-core's
results linked and only read, the annotation linked into a reference
folder there, and a test daemon with its home in that folder. Its R was
the server's R 4.6.2 with the user's library only read, behind an empty
library of the folder's own, so nothing could be installed into it. On
this Mac, a test copy of the app with its own home and daemon, driven by
the check aid. All of it stopped and deleted afterwards. Pictures in light
and dark.

The plan's lines, written before the run:

| Line | Measured | |
|---|---|---|
| At 20 places, the figure's heights equal the tab's: every row's every column within 0.001% of the tab's (empty in both or neither), and the scale's top the tab's | The list's 20 most changed regions, each in the tab's view of it at a 1360-point track area, in Groups and Every sample, with Sandhill's colours and Colour-blind safe: 80 views, 400 rows, 920,440 columns. The largest difference is 6.3 × 10⁻⁸ (the rounding of 32-bit numbers); the scale's top is the tab's in 80 of 80 | Pass |
| Colour-blind safe changes both | In all 80 views every row is drawn in the tab's colour for its group, Sandhill's (D3's that day) and Okabe and Ito's. On screen, Keep with Colour-blind safe drew the step's picture and the project's other seven figures again in vermillion and blue, and the Signal tab took the same colours | Pass |
| The step's picture shows the list's first six regions | The same six, in the same order, each in the tab's view of it | Pass |
| The saved figure at KLK3 as a PDF at 7 by 4.5 inches | One page of 504 × 324 points (7 × 4.5 inches); its fonts Helvetica and Helvetica-Oblique only | Pass |
| The report with both figures | `report.qmd` places both pictures, the slides give them slides 7 and 8, and their scripts (07 and 08) draw them again in R from the project folder | Pass |

Sandhill's default group colours became NPG's for up to ten groups the
same day (`QuickColours::group` with the figure's group count, and
`default_group_colours` in `quick.R`); the Signal's tab and figures take
them through those same rules, so the checks above hold for them, and
the test on the K562 track checks the figure's colours against the tab's
with NPG's.

How it was measured: the trial `signal_figure_trial` in
`crates/daemon/tests/signal_figure.rs`, run only when asked, built for
Linux and run on the server's copy. It reads every column as the tab does
(the daemon's `signal_read`, in the tab's pieces of 1,024 columns), makes
the tab's rows and scale, and compares them with what R reports drawing.
The same checks run on every test of the daemon on the small human K562
track (`signal_figure_agrees_with_the_tab`).

On screen, with LNCaP:
- At KLK3 (chr19:50,837,841-50,877,841, 40 kb), R1881 is far above
  Vehicle at the regions before and inside KLK3, nine of them opened; with
  Every sample, in each of the three R1881 samples, Vehicle_REP3 (the
  sample Read quality warns about) the faintest.
- Find changed regions run again drew "Signal at the most changed regions"
  as it finished (the regions near ENSG00000295420, ENSG00000273445,
  MIR1343, ENSG00000304535, FKBP5 and SYT1) and drew Signal at KLK3 again
  with it, with the step's fresh table.
- At FKBP5's region (the list's fifth), FKBP5's transcript ends before the
  view, and no name stands at the left edge any more.

**Changed on the way.**
- **Triangles.** Opened and closed regions carry a triangle up or down in
  both figures, as the tab's arrows: Sandhill's closed blue is close to
  the first group's blue, and Colour-blind safe gives both the same blue.
- **Arrowheads, not "→".** A gene's direction is drawn as arrowheads along
  its line: R's PDF fonts have no arrow character. There is one every
  thirtieth of the view, and one in the middle of a gene that shows less
  than half of that, which stopped the whole figure until 2026-12-24.
- **The genes travel with the figure.** A saved figure's request holds the
  genes the tab drew, so neither the figure nor its script needs the gene
  file.
- **The plot window's title** for every Guide figure is its name and its
  step ("Signal at KLK3 · Find changed regions"), as the drawing has it,
  not its file's name.
- **The options panel's line** about what Keep draws again counts the
  figures when there are more than three ("Keep also draws 8 other
  figures again in these colours."): naming them all pushed Cancel and
  Keep off the card once the Signal's figures were added.
- **One set of rules.** The tab's scale, its columns' width and its view
  of a region now come from `sandhill_proto` (`signal_scale_top`,
  `signal_detail`, `signal_region_view`), which the figures' tests use;
  `quick.R` has its own copy, held to them by those tests.
- The step's own picture has no title unless one is typed, as the drawing.

**Not built here:** phase 4 (Copy the Tracks to This Mac, the Storage
row, Recent's words and the notification's), built the same day (Phase
4 built).

**Not tried:** Remove on screen (a test covers it); the scale up to a
typed number on screen; saving a Signal figure as SVG or PNG from the plot
window (PDF only); a figure saved more than 2 million bases wide; a study
of three or more groups; the ENCODE study; VoiceOver and other Interface
sizes; pictures of the whole screen (the Mac's screen was locked, so the
check aid drew the windows itself).

## Phase 4 built (2026-12-08)

Built: Copy the Tracks to This Mac with its review and the IGV session
(`app/src/panes/signal/copy.rs`; the daemon's `signal_copy`,
`crates/daemon/src/signal/copy.rs`), the gene file's row in Sandhill's
Files with Remove (`gene_files` in `pipeline_storage`,
`crates/daemon/src/quick/reads/pipeline/storage.rs`;
`app/src/welcome/footprint_reads.rs`), and Recent's and the
notification's words for Bulk ATAC-seq (`app/src/welcome/mod.rs`,
`app/src/quick/guided/reads/banners.rs`, the daemon's notice in
`pipeline/state.rs`). `docs/protocol.md` has the call.

**What Juanjose sees.**
- **⋯ in the Signal's bar** gains "Copy the Tracks to This Mac (1.6
  GB)…", the size being the tracks'.
- **The review,** a form card over the Signal that dims it (over its own
  window when the Signal is in one; Escape or a click outside is Cancel):
  "Copy the tracks to This Mac?", "GM12878 vs K562's tracks and regions,
  with an IGV session, go into a new folder on this Mac. The alignments
  stay on lab-server."; then "6 tracks", each with its size and its
  file's name under it ("K562, its samples together · K562.mRp.clN.bigWig
  · 395 MB", "K562_1 · K562_REP1.mLb.clN.bigWig · 234 MB", a sample left
  out with "(left out)"); "Regions": "Open regions, 136,618 regions"
  (`open-regions.bed`), and once Find changed regions has run "Opened in
  K562, … regions" and "Closed in K562, …" (`changed-regions-opened.bed`,
  `…-closed.bed`), else the line "The changed regions come once Find
  changed regions has run."; "IGV session, opening at
  chrX:48,762,001-48,806,000"; "Into a new folder" with the folder
  (`~/Downloads/GM12878 vs K562 tracks` at first) and Choose… (the
  system's folder picker); "1.6 GB in all · 12.9 GB free on this Mac";
  Cancel and Copy the Tracks. A copy that wouldn't fit is refused there
  ("This Mac has 1.2 GB free there; the copy needs 1.6 GB.").
- **The copy** runs in the window's stack of notices, bottom right, so it
  goes on when the tab is closed: "Copying the tracks to This Mac…", the
  share done, Stop, a thin bar, "134 MB of 1.6 GB · file 1 of 8:
  GM12878.mRp.clN.bigWig" and the folder. Each file comes in 4 MiB
  pieces under a temporary name (`….download`) until whole, two pieces
  asked ahead. Stop, a failure or a file that changes on the server
  mid-copy remove what the copy wrote and its folder: "Stopped copying
  the tracks. Nothing was kept." When done: "Copied the tracks to …: 8
  files, 1.6 GB, in 1m 59s.", and the folder is shown in Finder.
- **The folder** holds the tracks under the run's own names, the open
  regions, the changed regions when there are any, and `igv_session.xml`.
- **Sandhill's Files** on the server lists, under References and beside
  its release, "Gene file, GENCODE 50", its folder, "Genes the Signal tab
  draws · made 2026-12-08 · used by GM12878 vs K562", 10.5 MB and
  Remove…. While that analysis's Signal tab is open in a window on this
  Mac, Remove… is dimmed and the row says "GM12878 vs K562 has its
  Signal tab open. Remove it once the tab is closed."; while the file is
  being made, "Sandhill is making it now. Remove it once it is made."
  Remove… asks in the row: "Remove the gene file, GENCODE 50?", "10.5 MB
  on lab-server. The next Signal tab that shows genes makes it again, in
  about ten seconds.", Cancel, then the red Remove.
- **Recent** says, for a Bulk ATAC-seq analysis, "Finding peaks: 4 of 6
  samples" while Find the peaks runs, "Peaks ready" once its regions are
  handed over, "Stopped: no space left" or "Stopped: 4 of 6 done" with
  the waiting mark; Find the peaks counts as a running pipeline in its
  groups.
- **The notification** when Find the peaks ends: "GM12878 vs K562: peaks
  ready, 4 samples" with "Found the peaks with the full pipeline on
  lab-server in 6h 12m."; "GM12878 vs K562: the pipeline stopped" with
  the reason; "peaks found in 3 of 4 samples" with "Missing from the
  region counts: …" when the hand-over lacks one.

**How it was checked.** As in phases 1 to 3: on the lab server, a copy of
the ENCODE study (GM12878 against K562) in one temporary folder
(Sandhill's files copied, nf-core's results linked and only read, the
annotation linked into a reference folder there) with a test daemon whose
home was that folder; on this Mac, a test copy of the app with its own
home and daemon, driven by the check aid, the copies made into one fresh
temporary folder. All of it stopped and deleted afterwards, the copies by
their own paths. Pictures in light and dark (the Mac's screen was locked,
so the check aid drew the windows itself).

The plan's lines (section 10):

| Line | Measured | |
|---|---|---|
| The time to copy the ENCODE study's 1.579 GB | The 6 tracks (1,579,246,831 bytes) and the open regions (9,606,000): **1m 59s** (119.1 s), and 1m 58s (117.7 s) a second time, from Copy the Tracks to the session written, in a **debug build** of the app: 13.3 MB a second. The same link carried 22.1 MB a second for a plain `ssh … cat` of K562's track; the copy's pieces travel as base64, a third larger, so about 95 s is the most this way of copying could reach here | Measured |
| Every copied file has the size and checksum of the server's | **7 of 7** files, both copies: the same size and SHA-256 as `sha256sum` gave on the server (read only) | Pass |
| The session opens in IGV 2.19.9 with the tracks at GATA1 as in the Signal tab | **Not opened in IGV** (IGV is not installed on this Mac and wasn't installed). Checked instead against IGV 2.19.9's own source and test sessions (below) | Checked against the format |

**The session, against IGV 2.19.9's format** (its `SessionWriter`,
`IGVSessionReader`, `AbstractTrack`, `FileUtils`, `ColorUtilities` and
`test/data/sessions/`, tag v2.19.9, read on 2026-12-08):
- `<Session genome="hg38" locus="chrX:48762001-48806000"
  nextAutoscaleGroup="2" version="8">`: version 8 is what 2.19.9 writes;
  `hg38` is IGV's id for GRCh38; the locus is the Signal's place,
  1-based with the end included and no commas.
- Every `Resource` path is the file's name. IGV makes a resource's path
  absolute from "the parent directory of" the session file, and finds a
  `Track` whose `id` is relative the same way, so the colours, the order
  and the scale reach the tracks loaded from the folder. All seven paths
  are present in the copied folder and every `Track` id names one of
  them.
- The tracks: GM12878 and K562 first, then GM12878_1, GM12878_2, K562_1
  and K562_2, in their group's colour as `R,G,B` (230,75,53 and
  77,187,213: the tab's NPG colours), `autoScale="true"
  autoscaleGroup="1"` on all six (IGV's group autoscale, one scale as in
  the tab), `windowFunction="mean"` as the tab's columns, the bar chart
  IGV's own sessions use; the open regions in grey in the feature panel.
- GENCODE's scaffold names: 146 of the 170 sequences in K562's track
  carry GenBank names (`KI270302.1`, `GL000194.1`…). IGV's hg38 alias
  table lists them as aliases of its own names (`KI270302.1` of
  `chrUn_KI270302v1`), so tracks there should draw; not tried. The main
  chromosomes' names are IGV's.

Also checked on screen: Stop at 8% (the copy held there by the check
aid), after which nothing of the copy was left; the gene file's row held
while the Signal tab was open, free once closed, Remove asked in its row
and done (the file, its receipt and its folder gone from the server's
copy, the row gone after Read Again); Recent's "Peaks ready" for the
study.

**Changed on the way.**
- **The changed regions' BED files are written on the server,** into
  `results/browser/` of the analysis, when Copy the Tracks is pressed
  (`signal_copy` with `write`); the review only lists them with the sizes
  they will have, so Cancel leaves the analysis as it was (Juanjose's
  follow-up the same day). So every copied file is a server file the copy
  can be checked against; two
  files, opened and closed, so IGV and other programs show them in the
  project's two colours without reading BED colours. Their lines are the
  region's place (0-based) and the nearest gene, else the region's id.
- **The session is written on the Mac,** last, from the project's
  colours, Your samples' order and the Signal's place, all of which the
  app has; nothing of IGV's runs or is checked for.
- **The review is over the Signal, not the window,** so it shows where
  the Signal is when the Signal is in its own window; the copy's card is
  in the window's stack, as compress and extract's is.
- **The gene file's Remove is held by this Mac's windows.** The daemon
  lists which analyses read a gene file and refuses only while the file
  is being made; the app holds Remove while one of those analyses has its
  Signal tab open here. A tab open on another Mac isn't seen; removing
  under it costs only the ten seconds of making the file again on its
  next gene.
- **Recent and the notification** now know Bulk ATAC-seq's job, "Find the
  peaks", and its hand-over, which before said nothing or said "counts
  ready".

**Found on the way, not built.** Section 7 said Sandhill's Files already
listed BWA's index; it doesn't (it lists only kept STAR indexes), and the
ATAC-seq plan left BWA's index's row and Remove as later work (its
section 3). Section 7 is corrected; the row itself is Juanjose's open
question Q1011, on the ChIP-seq phase 1 page. The gene file's row is the
only ATAC-seq row today.

**Not tried:** opening the session in IGV; the macOS banner on screen
(the check aid never asks macOS for notifications; the words are held by
tests); Recent's "Finding peaks: 4 of 6 samples" and the stopped words on
screen (no run was going; tests hold them); the opened and closed
regions in a real study's copy (the ENCODE study hasn't run Find changed
regions; the daemon's test writes and reads them); ⋯'s item and Choose…
by hand (the check aid opened the review and gave the folder as Choose…
would); a link lost mid-copy; the time in a release build; VoiceOver and
other Interface sizes.

## Sources

Read on 2026-12-07.

- **igv.js:** licence, releases and activity,
  <https://registry.npmjs.org/igv> and
  <https://github.com/igvteam/igv.js>; what a data server must do,
  <https://igv.org/doc/igvjs/Data-Server-Requirements/>; settings,
  <https://igv.org/doc/igvjs/Browser-Creation/> and its
  `js/util/defaultOptions.js` and `js/browser.js`; the calls,
  <https://igv.org/doc/igvjs/Browser-API/>; signal tracks,
  <https://igv.org/doc/igvjs/tracks/Wig-Track/>; annotation tracks,
  <https://igv.org/doc/igvjs/tracks/Annotation-Track/>; gene search,
  `js/searchFeatures.js`; the genome list and a genome of one's own,
  `js/genome/genomeUtils.js` and
  <https://igv.org/doc/igvjs/Reference-Genome/>.
- **JBrowse 2:** <https://github.com/GMOD/jbrowse-components>,
  <https://jbrowse.org/jb2/docs/embedded_components/>. **Gosling.js:**
  <https://gosling-lang.org/docs/data/>. **HiGlass:**
  <https://docs.higlass.io/data_preparation.html>. **pileup.js:**
  <https://github.com/hammerlab/pileup.js>.
- **bigtools:** <https://crates.io/crates/bigtools>,
  <https://github.com/jackh726/bigtools>,
  <https://docs.rs/bigtools/latest/bigtools/struct.BigWigRead.html>.
  **noodles** has no bigWig reader:
  <https://github.com/zaeleus/noodles>. Other readers:
  <https://crates.io/search?q=bigwig>.
- **The bigWig format:** Kent and others, Bioinformatics 2010,
  doi:10.1093/bioinformatics/btq351,
  <https://pmc.ncbi.nlm.nih.gov/articles/PMC2922891/>; the summary levels
  and what each holds, UCSC's `src/inc/bbiFile.h`;
  <https://genome.ucsc.edu/goldenPath/help/bigWig.html>.
- **R:** Bioconductor 3.24, <https://bioconductor.org/packages/3.24/bioc/VIEWS>;
  rtracklayer's bigWig reading,
  <https://rdrr.io/bioc/rtracklayer/man/BigWigFile.html>.
- **IGV desktop:** 2.19.9, MIT,
  <https://igv.org/doc/desktop/ReleaseNotes/2.19.x/>; sessions,
  <https://igv.org/doc/desktop/UserGuide/sessions/>; read on 2026-12-08
  for phase 4, the session format in its source at tag v2.19.9
  (<https://github.com/igvteam/igv/tree/v2.19.9>:
  `session/SessionWriter.java`, `session/IGVSessionReader.java`,
  `track/AbstractTrack.java`, `util/FileUtils.java`,
  `ui/color/ColorUtilities.java`, `test/data/sessions/merged_tracks.xml`
  and `testBedsRelPath.xml`) and its hg38 alias table,
  <https://s3.amazonaws.com/igv.org.genomes/hg38/hg38_alias.tab>.
- **Genes:** GENCODE 50, <https://www.gencodegenes.org/human/>, open
  access, <https://www.gencodegenes.org/pages/data_access.html>; MANE,
  <https://www.ncbi.nlm.nih.gov/refseq/MANE/>.
- **nf-core/atacseq's output:**
  <https://nf-co.re/atacseq/2.1.2/docs/output/>.
- **The ENCODE tracks in `igvjs-capture.png`:** GM12878
  [ENCFF180ZAY](https://www.encodeproject.org/files/ENCFF180ZAY/) and K562
  [ENCFF600FDO](https://www.encodeproject.org/files/ENCFF600FDO/), signal
  p-value, GRCh38; ENCODE's data are free to use without restrictions
  (ATAC-seq plan, section 11).
- **Sandhill's code:** `crates/proto/src/lib.rs`, `files.rs`, `atac.rs`
  and `client.rs`; `crates/daemon/src/pages.rs`, `fileops.rs` and
  `tunnels.rs`; `crates/link/src/forward.rs`;
  `app/src/panes/viewer.rs`, `app/src/media/mod.rs`, `app/src/images/`,
  `app/src/panes/side/cellmap/` and `app/src/panes/side/data/ui.rs`;
  `app/src/quick/guided/view.rs`; nsh-core 0.8.1's `web_resource.rs`.
