# A metro map of the pipeline as the run's progress

Written on 2026-12-09 for Juanjose. Status: **approved on 2026-12-09**
(Q1090–Q1096, his answers at the end). **Phase 0 ran and ended on 2026-12-09**
("Phase 0, 2026-12-09" at the end): the converter, the map file and the
pin's list of steps are made, the map draws on nsh's canvas in place,
and the dots, as nsh views at 30 frames a second, cost Sandhill 1.6% of
one core and stop while the window isn't seen (Q1119–Q1121, Q1138,
Q1144, Q1154). The real run's steps are recorded in phase 1's real run.

Drawings, light and dark, in [`ui/metro-map/`](ui/metro-map/):
`drawings.html` (every mockup at its real size; `build.py` makes it), the
pictures `run`, `run-wide`, `failed`, `resumed`, `tab`, `atac`, `states`,
`picture` and `narrow`, each as `-light.png` and `-dark.png`, and the page
for Juanjose, [`metro-map-page.html`](ui/metro-map/metro-map-page.html)
(Chinese, with a map whose dots move). Every run in them is made up: a
human Bulk RNA-seq analysis of lung fibroblasts, control and TGF-β, four
samples each, and a human Bulk ATAC-seq analysis of LNCaP cells, Vehicle
and R1881.

**Read** marks what was read on 2026-12-09, on the web or in Sandhill's
code (sources at the end). Nothing here was run: no pipeline, no Nextflow,
no build. Sizes and times not marked read are **estimates** until phase 0
measures them.

## What Juanjose asked

> 能否用下面的动图显示分析进度

Can Sandhill show an analysis's progress with nf-core's animated metro
map, `docs/images/nf-core-rnaseq_metro_map_animated.svg` of
nf-core/rnaseq? He then asked for a plan (Q1081).

**Words used below.**
- **Metro map:** nf-core's picture of a pipeline as an underground map.
  Each tool is a **station**; each way through the pipeline (STAR then
  Salmon, HISAT2, Salmon alone…) is a coloured **line**; the stations sit
  in boxes named **sections** (Pre-processing, Genome alignment…).
- **Route:** the line a run takes. Sandhill's Bulk RNA-seq runs take one:
  STAR then Salmon, nf-core's default.
- **Step** (Nextflow says *process*): one tool run by the pipeline. A step
  runs once for each sample, or once for the whole study. One such run is
  a **task**.
- **Full name:** a step's name with the path to it, as Nextflow prints it:
  `NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN`.
- **Manifest:** a list written inside the map's file that says where each
  station is and which steps belong to it.
- **nf-metro:** the program nf-core's map was drawn with.
- **Pin:** the exact release of a pipeline that Sandhill runs
  (nf-core/rnaseq 3.28.0).
- **Daemon:** Sandhill's background program (`sandhilld`). It runs where
  the analysis is: on the server for a pipeline.

## In short

1. **Yes, and nf-core's file was made for it.** The map carries a list of
   its 43 stations with their places and the steps that belong to each,
   and the tool that drew it documents that list for programs "that
   already own the task state", which is Sandhill's case (**read**).
   Sandhill already records every task's full name and state on the
   server; it only never sends them to the window (section 1).
2. **The map goes on the run page, between the top line and the rows, and
   opens large in its own tab.** The rows stay: they hold each sample's
   state and numbers (section 2, drawings `run`, `tab`).
3. **Sandhill draws the map itself** from nf-core's stations and lines,
   in its own colours, and does not show nf-core's picture. That is what
   lets the routes a run doesn't take go grey, the map read in Light and
   Dark, the names stay readable when it is small, and a station answer
   a click (section 5, drawing `picture` for the other way).
4. **A station fills as its samples finish; a dot travels into each
   station that is working now.** Grey for the routes and steps this run
   doesn't use, red with a ring for a failure, paler green for steps
   kept from an earlier run (section 3, drawing `states`).
5. **The moving dot needs Juanjose's yes:** the settled motion rule says
   nothing loops but the working spinner (question Q1092).
6. **nf-core's list covers the tools it pictures, not every step.** Of
   the 179 steps the pinned release can run, 67 match a station and 112
   don't (reference preparation, sorting and indexing, small helper
   steps). Sandhill adds its own short table for those, and a check that
   fails when the pin moves and a step is left without a place
   (section 6).
7. **Only nf-core/rnaseq ships such a map.** nf-core/atacseq and
   nf-core/chipseq ship a grey picture drawn by hand with no list in it,
   and nf-core/cutandrun ships no metro map (**read**). I recommend
   Sandhill writes the three maps itself with nf-core's own tool, so one
   piece of drawing code serves every pipeline (section 7, drawing
   `atac`).
8. **Built in phases, Bulk RNA-seq first,** phase 0 a measured trial
   (section 10).

---

## 1. What exists today

### nf-core's file (**read**, checked)

The coordinator's findings hold, with four additions.

- **The file.** `docs/images/nf-core-rnaseq_metro_map_animated.svg` is in
  nf-core/rnaseq at the pinned commit
  (`f24c6c0e9469d04975d87c3a8bf9020800978782`, release 3.28.0): 248 KB,
  2,028 by 708 units. The release's `nextflow.config` names it as the
  pipeline's diagram (`manifest.diagram`), added by nf-core's PR 1915
  "wire up process names for nf-metro serve live-progress tracking".
- **The manifest.** A JSON block in `<metadata id="diagram-manifest">`:
  43 stations (`nodes`), each with its centre, width, height, label,
  section and lines; 6 lines (`groups`); 5 sections (`regions`); and
  patterns on 39 stations, matched without regard to case against the
  step's full name (`"match": {"target": "fqProcessName", "type":
  "regex", "flags": "i"}`). The four stations without patterns are the
  file marks at the ends (the FASTQ files and the three reports).
- **Its own animation** is CSS: 27 dots that loop along the lines for
  ever, unrelated to any run. Its colours are CSS `light-dark()` pairs
  behind `var()` names.
- **Addition 1: the tool.** The map is made by **nf-metro**
  (`seqeralabs/nf-metro`, MIT, Copyright (c) 2025 Jonathan Manning;
  newest release 3.3.0 of 2026-12-03; a Python program, 3.11 or later).
  It lays a map out from a short text file (`assets/metro_map.mmd` in the
  release: the stations, the lines between them and the steps of each
  station) and writes the SVG. The pinned release's pictures say
  "created with nf-metro v2.1.0".
- **Addition 2: the manifest is a documented, stable format.** nf-metro's
  "Data manifest" page calls it stable since its version 1.0, says
  readers must ignore fields they don't know, and names Sandhill's case:
  "A consumer that already owns authoritative task state, such as a
  platform that tracks a run's tasks directly, needs only layer 1: the
  manifest and this state vocabulary. It needs neither the weblog server
  nor the plugin." The same page defines the states (`pending`, `queued`,
  `running`, `done`, `failed`), their order when several hold (failed,
  then running, queued, done, pending), and a count of tasks done out of
  tasks seen.
- **Addition 3: the manifest has no lines.** It lists the stations, not
  what joins them. The lines are the SVG's 197 `<path>` pieces (straight
  runs and simple curves: only `M`, `L` and `Q`), each tagged with its
  line (`data-line-id`). Each piece starts and ends at a station or at a
  section's edge, so the pieces can be joined into the stretch from one
  station to the next; the drawings in this plan are made that way.
- **Addition 4: nf-core's own live view isn't for Sandhill.** nf-metro
  has `nf-metro serve`: a small web server that Nextflow posts its events
  to (`-with-weblog`), and a web page that lights the stations up. It
  would mean a Python program and an open port on the server, a web view
  in Sandhill, and a second record of the run beside Sandhill's own. It
  has no state for a step reused from an earlier run.

### What Sandhill knows about a run (**read**)

- **Every task's full name and state, on the server.** The pipeline's
  worker reads Nextflow's plain log lines and its trace file and writes
  each as an event into the analysis's progress file
  (`.sandhill/pipeline/progress.tsv`): a step handed out (`Submitted
  process > NFCORE_RNASEQ:RNASEQ:ALIGN_STAR:STAR_ALIGN (KO_2)`), a step
  reused (`Cached process > …`), a retry, and each finished row of the
  trace (COMPLETED, CACHED, FAILED, ABORTED) with its sample, its
  attempt, its time and its work folder
  (`crates/daemon/src/quick/reads/pipeline/events.rs`: `read_log_line`,
  `TraceReader`, `read_progress`). So for each task the daemon holds
  `process` (the full name), `tag` (the sample), and one of Running,
  Completed, Cached, Failed, Aborted, with `retried`.
- **"Waiting" is the absence of a task.** Nextflow writes nothing for a
  step that hasn't been handed out, so a waiting station is one with no
  task yet. Nextflow also doesn't say "queued" apart from "running" in
  those lines; Sandhill treats handed out as running, as today.
- **The window gets only the folded rows.** The daemon folds the tasks
  into what the page shows (`state.rs`): a stage for each sample
  (Checking, Trimming, Aligning, Counting, Measuring quality…), the
  study's three or four rows and the setting-up lines, sent as
  `PipelineRunState` (`crates/proto/src/pipeline.rs`). No step name or
  station reaches the app. **The map needs one new list in that
  message**: each station's state and counts.
- **The state is rebuilt from the progress file** on every ask, so the
  page is right after a reconnect, an app restart or a daemon restart.
  The map gets the same for free.
- **One record for each pinned pipeline**
  (`crates/daemon/src/quick/reads/pipeline/nf_core.rs`): nf-core/rnaseq
  3.28.0 and nf-core/atacseq 2.2.0dev here, and nf-core/chipseq 2.2.0dev
  in the ChIP-seq phase being built now. Each has its step table
  (`classify`), which says which row a step belongs to. The map's table
  sits beside it.
- **Pipelines run on servers only.** The full pipeline and Find the peaks
  need an Intel or AMD Linux server (`needs_linux`); on this Mac, Count
  the reads is the quick count, Sandhill's own script with fastp and
  Salmon, with no Nextflow and no nf-core map.

### The run page today (**read**)

`app/src/quick/guided/reads/pipeline/view.rs`, `running`: the title, the
explanation, the top line ("2 of 8 samples done · 2 aligning · 1h 12m so
far · about 1h 40m left") with the thin bar of the samples done, the
setting-up lines while they matter or the reference's line, then the
rows: one for each sample and the study's. The footer has the spinner,
the line, Show Log and Stop. All of it is settled
(`docs/decisions/window.md`; Q925–Q927 in
`docs/design/done/running-indicator-plan.md`).

### What nsh can draw (**read**)

- **`svg`**: a still picture of an SVG file or text, drawn through resvg
  (the spinner is one, turned by a Rotate motion). resvg plays no CSS
  animation and no `offset-path`, so nf-core's dots would not move. I
  did not try whether resvg accepts the file's `light-dark()` colours;
  nf-metro's own notes say some readers "abort outright" on them and
  offer `--mode light`, `--mode dark` and `--no-chrome-css` for those.
- **`canvas`**: Sandhill's own drawing, with the web canvas's operations:
  lines, curves, rounded boxes, text, clipping, dashes, and
  `stroke_svg`, which strokes an SVG path's text as it is. It tells
  whether a point is on a shape (`path_contains`, `stroke_contains`), so
  a station can be clicked. Its numbers can be animated values, which
  the canvas follows natively. The Signal tab and the microscope image
  view are drawn this way.

---

## 2. Where the map sits

**On the run page, and large in its own tab** (question Q1090).

**On the page** (drawings `run`, `run-wide`):

- Under the top line, its bar and the setting-up or reference line, and
  above the rows. A heading "Map" with a chevron folds it away; Sandhill
  remembers the choice.
- As wide as the column, up to 1,100 points. At 1512 with the AI shown
  that is 800 points wide and 262 high; with the AI hidden, 1,100 by 361.
- A line under the map: the legend (Done, Running, Waiting, and Reused or
  Failed when the run has them, Not in this run), the pipeline and the
  route ("nf-core/rnaseq 3.28.0 · STAR and Salmon"), and Open the Map.
- **It replaces nothing.** The top line and its bar (Q927), the rows and
  the footer stay as settled. The rows hold what the map can't: each
  sample's own state, its read pairs and share aligned, and a failure's
  reason. They are also the map in words for VoiceOver.
- **While setting up** (installing Nextflow, the genome download, waiting
  for or building the index) the setting-up lines say what is happening,
  as today; the map shows from the moment Nextflow starts, all waiting.
- **Stopped or failed** (drawing `failed`): the map stays, under the
  failure's lines, with the failed station red.
- **Finished:** the page shows what the run made, as today, and no map; a
  "Show the Map" line opens the tab with the finished run.

**In its own tab** (drawing `tab`): a tab "Pipeline map" beside the
Guide, as the Signal tab is. Every station's name, Sandhill's legend in
the bottom-left corner where nf-core's own sits, − + and Fit, drag to
move. The top line's words stand in its bar. Under the map, the same
rows.

**How it fits Q925–Q927.**
- The **one working spinner** stays where it is: the step list, the
  footer, a running row. No spinner is drawn on the map.
- The **step list's line and time** and the **footer** don't change.
- The **thin bar** stays the page's count of samples done. The map is not
  a second bar: it never shows a percentage, only which stations have
  work done, working or waiting.
- New motion: the travelling dot (section 3, question Q1092).

## 3. Each station's look

Drawing `states` shows each, enlarged. Sandhill's colours for states are
used as everywhere: ok green for done, the busy colour for working now,
red for failed, grey for not yet.

| State | When | Look |
| --- | --- | --- |
| Waiting | on this run's route, no task yet | hollow, grey outline; the line into it faint |
| Running | a task of it is running now | busy-colour outline; inside, a green fill as high as the share of samples done; **a dot travels along the stretch of line that leads into it** |
| Part done | some samples done, none running here now | green outline, the same fill |
| Done | every sample's task finished | filled green; the line into it solid |
| Reused | every task was kept from an earlier run | filled paler green |
| Failed | a task failed for good (not one being tried again) | filled red, a red ring around it, its name always shown, in red |
| Not in this run | a station of another route, or one this run's settings skip | faint grey outline; its line grey |

- **The fill is the count.** A station stands for one task per sample, so
  STAR with 5 of 8 samples done is five-eighths full. Its name carries
  the count while it is part done: "STAR 5/8". A station of the whole
  study (tximport, MultiQC) is empty or full.
- **A sample being tried again** (out of memory, nf-core's retry) counts
  as running; the station's popup says "Trying again with more memory",
  the rows' words.
- **Failed wins**, then running, then part done, done, waiting, the order
  nf-metro's page gives.
- **This run's line** keeps nf-core's colour for it (green for STAR and
  Salmon). It is faint where nothing has finished yet and solid behind
  finished work.
- **The routes this run doesn't take** (HISAT2, Bowtie2, RSEM, the two
  pseudo-aligners) are thin grey lines, their stations faint outlines,
  their sections dashed boxes. They are not in nf-core's colours: on a
  progress map colour means this run.
- **Steps on this run's line that its settings skip.** nf-core's map
  draws every station of a line, used or not. With nf-core's defaults,
  which Sandhill runs, these are skipped (**read** in the release's
  `nextflow.config`): UMI-tools Extract and Dedup (`with_umi = false`),
  fastp (`trimmer = 'trimgalore'`), BBSplit (`skip_bbsplit = true`),
  SortMeRNA, RiboDetector and Bowtie2 (`remove_ribo_rna = false`), the
  two FastQC stations after them, Preseq (`skip_preseq = true`), and
  Kraken2 and Sylph (`contaminant_screening = null`). The line passes
  through them in colour; the station itself is drawn as "Not in this
  run". Where the line splits around skipped stations, one branch stays
  in colour and the others go grey.
- **The stopped run**: nothing travels; a station that was running shows
  as part done or waiting.

**The dot.** One dot for each running station, on the stretch from the
station before it on this run's route, taking 1.6 seconds and starting
again, all on the one clock the spinners use. At most as many dots as
stations working at once: 6 in the drawing, rarely more than 10. It is
drawn on its own thin layer above the map, so the map itself is not drawn
again for each frame.

**Clicking a station** (drawing `tab`, question Q1095):
- The pointer over it shows its name and count in the settled hover box:
  "STAR · 5 of 8 done · 2 running".
- A click opens a popup at the station: its name, one plain line on what
  it does ("Aligns each sample's reads to the genome"), then a row for
  each sample: its state and time, and **Log**, which opens that task's
  own log in the Viewer, the file Show the Step's Log opens today. A
  waiting sample has no Log. After the work folder is deleted the popup
  says the steps' logs went with it.
- Escape or a click elsewhere closes it. On the page and in the tab
  alike.

## 4. Reduce Motion, Light and Dark, small windows

- **Reduce Motion.** No dot moves. A running station keeps its outline
  and its fill, and its dot stands still part of the way along its
  stretch, as the spinner stands still. Nothing else on the map moves in
  any case.
- **Light and Dark.** Sandhill draws the map with its own palette
  (`look::palette`): the panel behind, the hairline for the sections,
  the text and muted colours for names, ok, busy and err for states.
  The lines' colours get a Light and a Dark value each, as the Signal
  tab's group colours have. nf-core's `light-dark()` colours aren't
  used.
- **Colour-blind readers.** No state is told by colour alone: waiting is
  hollow, done is full, running has the dot and a different outline,
  failed has the ring and its name. The lines of a map with two (ATAC-seq)
  differ in place as well as colour.
- **Names when the map is small.** At 800 points a station is 24 points
  from the next, so not every name fits at the small text size
  (`look::small()`). Names are placed in order: failed stations, then
  running, part done, done, waiting; a name that would cover one already
  placed is left out, and the pointer still gives it. Stations that
  aren't in this run are named only in the tab. Stations are never
  drawn smaller than 6 by 8 points.
- **Small windows** (drawing `narrow`). When the column leaves the map
  under 640 points, the page shows one line instead, "The map needs a
  wider window to be read here." with Open the Map, and keeps its rows.
  The tab can always be scrolled and zoomed.
- **Text size.** The names follow General's Interface size, as all text
  does; the map's shapes follow the column's width.

## 5. How the map is drawn

**Recommended: Sandhill draws the whole map on nsh's canvas, from data
made from nf-core's file** (question Q1091).

- **A small converter, run when a pin moves, not in the app.** It reads
  the release's SVG and its `metro_map.mmd` and writes one compact file
  for Sandhill: the stations with their places and sizes, the pieces of
  line with their line and the two stations they join, the sections, the
  names and where they stand, and each station's steps. The app and the
  daemon carry that file; they never read an SVG and never run a regular
  expression engine for it. nf-core's patterns all have one shape (the
  pipeline's prefix, anything, then a fixed ending), so the converter
  writes each as its prefix and ending and stops if one is of another
  shape. The file names the pipeline, its release and its commit.
- **The app draws it**: the sections, the grey routes, this run's lines,
  the stations by state, the names, and the dots on their own layer.
  `stroke_svg` strokes nf-core's path text as it is.
- **What is left out**: nf-core's logo and its legend (the lines' names
  matter less when only one is in colour). The legend line names the
  pipeline and release, so the source is said.

**The other way: nf-core's picture, with marks on top** (drawing
`picture`). The release ships the map as a light and a dark PNG; Sandhill
would show the one for the appearance and draw a ring on each station
from the manifest's places.
- For: about a third of the work; it is nf-core's map to the pixel, with
  its logo.
- Against, all visible in the drawing:
  - Every route stays in full colour, so the run's own route doesn't
    stand out, and a ring is the only sign of state.
  - Its text is part of the picture: at 800 points the names are 5 points
    high, and they can't follow the Interface size.
  - The steps this run skips look the same as the ones it runs.
  - A picture has no stretch of line to send a dot along; the dot would
    need the SVG's paths anyway.
  - Sandhill's own maps for the other pipelines (section 7) would need
    pictures made in two appearances each.

**Why not nf-core's SVG as a still picture under Sandhill's marks.** The
same as the picture, plus the open question of its `light-dark()`
colours in resvg. Phase 0 tries it once, to know.

## 6. Which steps belong to which station

### What I found (**read**; the release's source, not a run)

I listed every step the pinned release can run by reading its source
(`main.nf`, the workflows and subworkflows and what each includes and
calls, all routes and all switches at once), then tried nf-core's 39
stations' patterns on the list.

- **179 steps; 67 match a station; 112 match none.**
- **The 112 are of three kinds:**
  - 39 prepare the reference (`PREPARE_GENOME_REFERENCES:…` and
    `PREPARE_GENOME_INDICES:…`: unpacking, the STAR and Salmon indexes,
    the filtered annotation).
  - 46 are sorting, indexing and counting an alignment after an
    aligner, after Picard or after UMI-tools
    (`…:ALIGN_STAR:BAM_SORT_STATS_SAMTOOLS:SAMTOOLS_SORT`…).
  - The other 27 are helpers beside a pictured tool: the file check
    (`FQ_LINT`), the small sample taken to tell the strandedness
    (`FQ_SUBSAMPLE`, its `SALMON_INDEX`), `UCSC_BEDCLIP` before
    bedGraphToBigWig, `SAMTOOLS_SORT_QUALIMAP` before Qualimap,
    `CUSTOM_TX2GENE` before tximport, `CUSTOM_MULTIQCCUSTOMBIOTYPE`
    after featureCounts, `STRINGTIE_MERGE`, `BRACKEN`, `RUSTQC`,
    `SAMPLE_CHECK_FAILED`.
- **One step matches three stations**: MultiQC
  (`…:MULTIQC_RNASEQ:MULTIQC`), which the map draws once for each family
  of routes. nf-metro's page leaves that to the reader: "How to resolve
  that is a consumer-side policy decision".
- **One pattern matches no step** (`ALIGN_BOWTIE2:BOWTIE2_ALIGN_PE`, on a
  route Sandhill doesn't run).
- The reading takes no switch into account, so it lists a few steps that
  can't happen together. It is a list of every name that can appear, not
  of what one run does.

**A possible gap in today's rows, found on the way** (to check apart from
this plan): the pinned source names two steps that Sandhill's step table
for the rows (`state.rs`, `classify`) and its tests don't:
`SAMTOOLS_SORT_QUALIMAP` (once per sample, on the default route) and
`SE_GENE_UNIFIED` / `SE_TRANSCRIPT_UNIFIED` (the study's
SummarizedExperiment step, under its new name). I read this in the
source only; no run was looked at.

### Sandhill's table

Beside each pipeline's record, a short table written by hand and
reviewed, in the map file's own terms:

1. **The route**: which line this run takes (`star_salmon`), and for
   each of its stations whether the run **stops** there or **passes**
   (the settings skip it). Where a line splits, which branch the run
   takes.
2. **Helper steps**: each joins the station it serves. Sorting and
   indexing after STAR count with STAR; `UCSC_BEDCLIP` with
   bedGraphToBigWig; `SAMTOOLS_SORT_QUALIMAP` with Qualimap;
   `FQ_SUBSAMPLE` with Infer Strand.; `CUSTOM_TX2GENE` with tximport;
   the file check lights the FASTQ mark at the line's start. A station is
   done when its helpers are done too.
3. **A step on several stations** goes to the one on this run's route
   (MultiQC to the last station of the STAR and Salmon line).
4. **Reference preparation** has no station on nf-core's map. It stays
   where it is today: the setting-up lines above the map ("Preparing the
   reference", "Building the STAR index", with the download's size).
   Question Q1094 offers a station for it instead.

### The check

- **A recorded list for each pin**: `tests/fixtures/pipeline/` gets, for
  each pinned release, every step name it can run (made by the same
  reading as above, a script kept with the converter) and the names one
  real default run had (from the trace file of a real run on the lab
  server, human data; phase 0 records it). Both name the commit they
  were made from.
- **A test that fails when a pin moves**: the lists' commit must be the
  pin's; every recorded name must have exactly one place (a station, or
  reference preparation); every station the route stops at must have at
  least one name of the real run; no pattern of a station on Sandhill's
  route may match nothing. Moving a pin without making the lists again
  fails the test, and making them again shows every new or renamed
  step.
- **A property test** (the rule of `docs/design/property-tests-plan.md`):
  for any mix of tasks and states, a station's state follows the order
  above, its done count never passes its total, and a name outside the
  table changes no station.
- **A step with no place at run time** (a later Sandhill with an older
  list, a setting nobody foresaw) never breaks the page: the rows count
  it as today, the map leaves it out, and a muted line under the map
  says "1 step isn't on the map: NAME · running". The daemon's rule for
  unknown steps reports it in test builds.

### How the states travel

- The daemon folds the tasks into stations (the table above) and adds to
  `PipelineRunState` an optional list: for each station its id, its
  state, tasks done, tasks seen, tasks reused, and the samples failed;
  with the map's pipeline and commit. About 2 KB for 43 stations.
- The app joins it to its own copy of the map by station id, and draws
  the map only when the commit is its own; otherwise it shows the rows
  alone. An older daemon sends no list: rows alone.
- The popup's per-sample rows and each task's log path come from a
  second ask, made when a station is clicked.

## 7. The other pipelines

**Read:** at their pinned commits nf-core/atacseq (`73155d2b…`) and
nf-core/chipseq (`fa365ecb…`) ship `docs/images/…_metro_map_grey.svg`
and `.png`: drawn by hand in Inkscape (1.2.1), with no manifest, no
`.mmd` file and no step names; the picture is marked CC0. Their `dev`
branches have nothing newer. nf-core/cutandrun ships no metro map, only
`cutandrun-flow-diagram-v3.0.png`.

**nf-metro** (**read**): MIT; its input is a short text file of stations
and lines, with `%%metro process:` lines that give each station its
steps; its output carries the same manifest for any map; it can check a
map against a pipeline's own graph (`nf-metro check-mapping --dag`,
from `nextflow … -preview -with-dag`). It can turn Nextflow's graph into
a first draft, with the warning that "for complex pipelines such as
those in nf-core, it is unlikely to produce a good diagram, and you need
to hand-write or heavily edit" the file.

**Three ways** (question Q1093):

- **A. Only where nf-core ships one.** Bulk RNA-seq gets the map; Find
  the peaks and the ChIP-seq, CUT&RUN and CUT&Tag runs keep their rows
  until nf-core draws theirs. Nothing says when that will be.
- **B (recommended). Sandhill writes the missing maps for nf-metro.** One
  `.mmd` file for each of nf-core/atacseq, nf-core/chipseq and
  nf-core/cutandrun, written from the pipeline's own steps and Sandhill's
  step table, following the order of nf-core's grey picture where there
  is one, and laid out by nf-metro. The result goes through the same
  converter and the same drawing code as nf-core's own. Each file is a
  day or two of writing and checking. They could be offered to nf-core
  afterwards, if Juanjose wants.
  - nf-metro runs **only when a map is made or a pin moves**, by the
    developer, on the lab server in the container nf-metro publishes or
    in the checks on GitHub; never in Sandhill, never on a user's
    machine, and nothing is installed on this Mac. Its version is
    written in the map file.
  - Drawing `atac` shows how a Find the peaks run would look. That map
    is placed by hand in the drawings' script, not laid out by nf-metro:
    the samples' line in green and the groups' line (merged replicates)
    in blue, the three aligners Sandhill doesn't use in grey.
- **C. Sandhill places every map by hand** in its own format, without
  nf-metro. No outside tool at all, but placing 20 to 40 stations and
  their curves by hand is the slow part, and each map would look a
  little different from nf-core's.

**Later pipelines** (single-cell with nf-core/scrnaseq, should it come)
follow the same rule: nf-core's map when the release ships one with a
manifest, Sandhill's own `.mmd` when not.

## 8. Servers, this Mac, and runs continued

- **On a server.** Every nf-core run. The daemon there folds the
  progress file into stations with each ask for the state, as it folds
  the rows. One message, about 2 KB more.
- **Connection lost.** The page keeps its last state under the settled
  notice, and the dots stop: nothing is known to be running. On
  reconnect the state is read again and the map is right at once, with
  no replay.
- **On this Mac.** No nf-core pipeline runs here, so there is no nf-core
  map to show. The quick count keeps its rows and its bar. Question
  Q1096 offers a small map of Sandhill's own for it (fastp, Salmon,
  tximport, MultiQC); I don't recommend it now.
- **A run continued** (Continue Counting, Nextflow's `-resume`; drawing
  `resumed`). Nextflow prints "Cached process" for every task it keeps,
  in the first minute. Those stations turn to Reused (paler green) at
  once, the failed station becomes waiting and then running, and the
  sub-line says "Continued: 78 finished steps were reused." as today. A
  station with some tasks reused and some run now is drawn as done or
  part done; its popup says which samples were reused. The failed mark
  of the attempt before is gone, as the rows' is: the progress file
  starts each attempt afresh.
- **Before Nextflow's first line** (the first 30 to 60 seconds): every
  station waiting, and the top line says the pipeline is starting.

## 9. The licence and the notice

- **nf-core/rnaseq is MIT** ("Copyright (c) The nf-core/rnaseq team";
  **read** in the release's `LICENSE`). Today Sandhill ships nothing of
  it: Nextflow fetches it (`docs/decisions/licences.md`, 2026-11-27).
  With this plan Sandhill **ships a file made from two of its files**
  (`docs/images/nf-core-rnaseq_metro_map_animated.svg` and
  `assets/metro_map.mmd`): the stations' places, the lines' paths, the
  names and the step patterns. MIT asks that its copyright and
  permission notice go with copies and "substantial portions". So:
  - `notices/nf-core-rnaseq-MIT.txt`, added to the app's notices by
    `notices/make.sh` (as `libdeflate-MIT.txt` is);
  - a `NOTICE` beside the map file in the daemon's assets: the source,
    the release and commit, the two files, and what was changed
    (converted; the logo and the legend left out; colours, marks and
    text are Sandhill's);
  - a new dated line in `docs/decisions/licences.md`, replacing "Sandhill
    ships none of them" for the map.
- **nf-core's name and logo are not shipped or drawn.** The legend names
  the pipeline in words, as the page's explanation already does.
- **nf-metro is MIT** (Copyright (c) 2025 Jonathan Manning). It is a tool
  used to make maps, never shipped. The `NOTICE` credits it and names
  the version that laid each map out.
- **Sandhill's own `.mmd` files** (section 7, B) are Sandhill's, under
  its licence. They copy no file of nf-core/atacseq, nf-core/chipseq or
  nf-core/cutandrun; tool names and their order are facts.
- **The drawings folder** already holds nf-core's two pictures, made
  smaller, and map data in `drawings.html`; its `NOTICE` carries the MIT
  text.

## 10. Phases, each with its check

**Phase 0: a measured trial** (no change to what people see).
- The converter, run on the pinned rnaseq map; the map file.
- The two recorded lists: every step of the pin, and the steps of one
  real default run on the lab server (human data, an analysis already
  counted there).
- The map drawn on nsh's canvas in the check aid, from the recorded run
  replayed, in Light and Dark at 800, 1,100 and 1,500 points.
- **Checks:** the drawn map beside nf-core's own picture, station by
  station (every station and stretch within a point of its place); the
  route's stop and pass table against the real run's names (the
  defaults read in section 3 are confirmed or corrected); every name of
  the real run has a place; a page with eight dots moving for ten
  minutes costs under 2% of one core and leaves the rest of the window
  at 60 frames a second, and nothing is drawn while the window is
  hidden; nf-core's SVG through nsh's `svg`, tried once, with what it
  does with the colours written down.
- If the canvas can't do it at that cost, the plan comes back to
  Juanjose with the numbers before anything else is built.

**Phase 1: the map on the Bulk RNA-seq run page.**
- The daemon's station list in the state; the table; the test that
  fails when the pin moves; the property test.
- The page: the map, its legend line, the fold, running, stopped,
  failed and continued, Reduce Motion, the narrow window's line.
- The notices and `docs/decisions/` (window, look, licences).
- **Checks:** the tests; pictures from the check aid of each state in
  Light and Dark; one real run on the lab server watched from start to
  end, with a stop and a Continue Counting (human data, only if Juanjose
  asks for the run).

**Phase 2: the tab and the stations' popup.**
- Open the Map, the tab with zoom and drag, the hover box, the popup
  with each sample's state, time and Log; Show the Map on a finished
  run.
- **Checks:** screen tests for the click, the popup's rows and a log
  opening; the tab at 1512 and 2560.

**Phase 3: Find the peaks (Bulk ATAC-seq).**
- Sandhill's `.mmd` for nf-core/atacseq, laid out by nf-metro and checked
  with `check-mapping` against the pipeline's own graph; its table (two
  lines: the samples and the groups); its lists and tests.
- **Checks:** as phase 1, on one real ATAC-seq run (human data).

**Phase 4: ChIP-seq, CUT&RUN and CUT&Tag,** each when its Guide's phase
is built (`docs/design/chip-cut-plan.md`), the same way.

## 11. What this changes in settled decisions

Each would be written, dated, in its file once Juanjose has answered.

- `docs/decisions/look.md`, Motion: "nothing loops but a working
  spinner" gains the map's dot, on the spinner's clock and still under
  Reduce Motion (Q1092), or stays as it is.
- `docs/decisions/window.md`, the full pipeline's page "While it runs":
  the map between the setting-up lines and the rows, its fold and its
  tab (Q1090). The top line, the bar, the rows and the footer are
  unchanged.
- `docs/decisions/licences.md`: the map file made from nf-core/rnaseq's
  files, with its notice (section 9).

## 12. Questions for Juanjose

Each has the choice I recommend first, and why. A note with any answer
is welcome.

### Q1090. Where does the map go?

- **A (recommended): on the run page, above the rows, and large in its
  own tab.** You see it without doing anything, and one click makes it
  big enough to read every name. The rows stay, with each sample's
  numbers. Drawings `run`, `run-wide`, `tab`.
- **B: only in its own tab.** The run page stays as it is today, with a
  Show the Map button. Nothing new on the page, but you have to ask for
  the map each time.
- **C: on the run page instead of the rows.** More room for the map, but
  the page loses each sample's state, its read pairs and share aligned,
  and a failure's reason, which the map can't show.

### Q1091. Who draws the map?

- **A (recommended): Sandhill draws it, from nf-core's stations and
  lines.** The routes your run doesn't take go grey, names stay
  readable when the map is small, it follows Light and Dark, and a
  station can be clicked. It looks like nf-core's map in Sandhill's
  colours, without nf-core's logo. More work. Drawing `run`.
- **B: nf-core's own picture, with a ring on each station.** Exactly
  nf-core's map, logo and all, for about a third of the work. But every
  route stays in full colour, the names are tiny at the page's size,
  skipped steps look like used ones, and no dot can travel. Drawing
  `picture`.

### Q1092. May a dot travel on the map?

The settled rule (2026-11-26) is that nothing in Sandhill loops except
the working spinner. A travelling dot is a second thing that loops.

- **A (recommended): yes, one dot into each station that is working
  now.** It is what the picture you sent does, and it is the clearest
  sign of where the work is. The dots move on the spinners' clock and
  stand still with Reduce Motion. The rule gains this one exception.
- **B: no moving dot.** A running station has the busy colour's outline
  only, and the spinner stays in the rows. The rule stays as it is, and
  the map is a still picture that changes as steps finish.
- **C: dots on every line all the time,** as nf-core's own animation.
  I don't recommend it: it would move whether or not anything is
  running.

### Q1093. The pipelines nf-core has drawn no such map for

nf-core/atacseq and nf-core/chipseq ship only a grey picture drawn by
hand; nf-core/cutandrun ships none.

- **A (recommended): Sandhill writes their maps with nf-core's own
  tool** (nf-metro), a day or two each, so Find the peaks and the
  ChIP-seq and CUT&RUN runs get the same map, drawn by the same code.
  The tool is used only when a map is made, never inside Sandhill.
  Drawing `atac`.
- **B: only where nf-core ships one.** Bulk RNA-seq alone has a map
  until nf-core draws the others; nobody knows when.
- **C: Sandhill places each map by hand,** with no outside tool. Slower
  to make, and each would look a little different.

### Q1094. The steps nf-core's map doesn't show

nf-core's map shows the tools, not the preparation of the reference
(unpacking, building the STAR index) or small helper steps.

- **A (recommended): helpers join the station they serve; the reference
  stays in the setting-up lines above the map,** as today. The map stays
  nf-core's map, and "Building the STAR index" keeps its own line with
  its time.
- **B: add a "Reference" station of Sandhill's own at the start of the
  line.** Everything is on the map, but the map is no longer just
  nf-core's, and a first station that takes an hour once and nothing
  afterwards reads oddly.
- **C: show only what nf-core's list names.** Simplest, but a station
  would look done while its sorting and indexing still run.

### Q1095. What does a click on a station do?

- **A (recommended): a small popup at the station** with each sample's
  state and time, and Log for that sample's step. The answer is where
  you clicked. Drawing `tab`.
- **B: it scrolls to the rows** and marks the samples at that station.
  Less to build, but the rows don't say which step of "Measuring
  quality" a sample is in, and there is no way to a log.
- **C: nothing; the pointer over a station shows its name and count
  only.**

### Q1096. The quick count on this Mac

The quick count is Sandhill's own short script, not an nf-core pipeline,
so nf-core has no map of it.

- **A (recommended): no map for the quick count.** It has four steps a
  sample, and its rows and bar already say them.
- **B: a small map of Sandhill's own** (fastp, Salmon, tximport,
  MultiQC), so both ways of counting look alike. A day's work, for
  little new information.

## Drawings

In `docs/design/ui/metro-map/`, each as `-light.png` and `-dark.png`, at
Interface size 14, Glass off:

- `run`: Count the reads while nf-core/rnaseq runs, at 1512 with the AI
  shown (the map 800 points wide).
- `run-wide`: the same with the AI hidden (the map 1,100 points wide).
- `failed`: the run stopped, STAR failed for one sample.
- `resumed`: after Continue Counting: the steps kept from the run before.
- `tab`: the map in its own tab at 1512, STAR clicked.
- `atac`: Find the peaks with a map placed by hand for the drawing.
- `states`: each station's look, enlarged.
- `picture`: nf-core's own picture with rings on it (Q1091's B).
- `narrow`: the line shown when the map has under 640 points of room.

`drawings.html` is their source; open it with `#run-light` (or any
drawing's name and `-light` or `-dark`) to see one alone. `live-map.html`
is the map alone with dots that move. `build.py` makes both from
nf-core's SVG, which is not kept in the repository: download it from the
pinned commit and pass its path (the script prints whether it is the
pinned file, by its SHA-256). `NOTICE` carries nf-core/rnaseq's licence.

## Sources

Read on the web on 2026-12-09:

- nf-core/rnaseq at commit `f24c6c0e9469d04975d87c3a8bf9020800978782`
  (release 3.28.0): `docs/images/nf-core-rnaseq_metro_map_animated.svg`
  and the folder's list, `assets/metro_map.mmd`, `docs/dev/metro_map.md`,
  `nextflow.config`, `CHANGELOG.md`, `LICENSE`, and `main.nf`,
  `workflows/` and `subworkflows/` for the steps' names.
  <https://github.com/nf-core/rnaseq/tree/f24c6c0e9469d04975d87c3a8bf9020800978782>
- nf-metro: its `README.md`, `LICENSE`, `docs/manifest.md`,
  `docs/live.mdx`, `docs/nextflow.mdx`, `docs/light-dark.mdx` and its
  release list, on the `main` branch.
  <https://github.com/seqeralabs/nf-metro>
- nf-core/atacseq at `73155d2b59d37f521e3f00228d559031d2e7847f` and its
  `dev` branch; nf-core/chipseq at
  `fa365ecb616c651435211a39d9c4815468e9021f` (its `dev` branch's head);
  nf-core/cutandrun's `master` and `dev` branches: the lists of
  `docs/images/`, and nf-core/atacseq's grey map.

Read in Sandhill: `crates/daemon/src/quick/reads/pipeline/` (`events.rs`,
`state.rs`, `nf_core.rs`, `atac.rs`, the pins in
`crates/daemon/assets/quick/`), `crates/proto/src/pipeline.rs`,
`app/src/quick/guided/reads/pipeline/` (`view.rs`, `words.rs`),
`app/src/look.rs` and `app/src/look/motion.rs`, nsh-core 0.8.1's canvas
and `svg`, `docs/decisions/` (look, window, licences),
`docs/design/done/running-indicator-plan.md`, and the ChIP-seq phase's
pipeline record in its own worktree (read only).

## Juanjose's answers (2026-12-09)

Asked on one page as Q1090–Q1096. He took the recommendation in six and
chose B in the last:
1. (Q1090) On the run page above the rows, and large in its own tab.
2. (Q1091) Sandhill draws the map from nf-core's stations and lines.
3. (Q1092) One dot travels into each station working now, on the
   spinners' clock, still under Reduce Motion; the motion rule gains this
   one exception.
4. (Q1093) Sandhill writes the maps nf-core hasn't drawn (ATAC-seq,
   ChIP-seq, CUT&RUN) with nf-metro.
5. (Q1094) Helper steps join the station they serve; the reference stays
   in the setting-up lines above the map.
6. (Q1095) A click on a station opens a small popup with each sample's
   state, time and Log.
7. (Q1096) **B:** the quick count on this Mac gets a small map of
   Sandhill's own (fastp, Salmon, tximport, MultiQC), so both ways of
   counting look alike. It joins phase 1, beside the Bulk RNA-seq map.

## Phase 0, 2026-12-09

**Status: done but for two checks that need Juanjose.** The dots' cost
could not be measured, because the Mac's screen was locked the whole
time (Q1120), and the lab server has no Bulk RNA-seq run whose steps
could be recorded (Q1119). Everything else in section 10's phase 0 ran.
Nothing people see changed: the map file is read by no part of the app
or the daemon yet.

### What was made

Kept, on the plan's branch:
- `tools/metro-map/pin_steps.py`: lists every step the pin can run, by
  its full name, by reading the release's source (from `main.nf`'s
  workflow down through every `include` and call). Its output is
  `tests/fixtures/pipeline/nf-core-rnaseq-3.28.0-steps.txt`.
- `tools/metro-map/convert.py`: turns the release's map (its SVG and
  `assets/metro_map.mmd`) into Sandhill's map file,
  `crates/daemon/assets/quick/metro/nf-core-rnaseq.json` (49 KB), with
  a `NOTICE` beside it (nf-core/rnaseq's MIT licence, the two files and
  their SHA-256, what was changed, nf-metro 2.1.0). How to run both is
  in `tools/metro-map/README.md`.
- The map file holds the 6 lines, the 5 sections, the 43 stations
  (place, size, section, lines, name and where it stands, and each
  station's steps as the endings it matches, or "FASTQ"/"HTML" for the
  file marks) and 164 stretches (one line from one station to the
  next, nf-core's path text joined). One line per item, so a pin
  moving reads as a short change.
- Pictures in [`ui/metro-map/phase-0/`](ui/metro-map/phase-0/) (its
  `NOTICE` is the folder's).

Not kept: the trial window and its measuring script, on the local branch
`metro-map-trial-phase0` (not pushed, never for `main`):
`app/src/metro_trial.rs` draws the map from the map file with a made-up
run of eight samples, in a window only the check aid opens (`metro
COMMAND`); `app/metro-trial/measure.sh` runs the cost check in one step
once the screen is unlocked.

### The numbers

| Check | Result |
| --- | --- |
| Steps the pin can run | 179: 39 prepare the reference, 140 run under `RNASEQ`. The plan's reading, confirmed |
| Steps that match a station | 67; 112 match none; MultiQC's one step matches 3 stations; 1 pattern matches nothing (`ALIGN_BOWTIE2:BOWTIE2_ALIGN_PE`). As the plan read |
| nf-core's step patterns | 39 of 39 of the one shape (the pipeline's prefix, anything, a fixed ending); each written as its ending. Sandhill's plain rule (no regular expression) gives nf-core's answer for all 179 names |
| The SVG against the `.mmd` | The same 6 lines, 43 stations, names and steps. The SVG's 197 pieces of line trace into 164 stretches, exactly the `.mmd`'s connections (three hidden helper points of the HISAT2 line passed through); every stretch starts and ends within a point of its two stations |
| nf-core's own picture against the map file | All 39 stations, and 479 of 492 points along the stretches, are within a point of where the map file puts them. The other 13 are where nf-core draws one line over another at a crossing |
| Sandhill's drawing against the map file | Along this run's line, 81 of 81 points within a point at 1,100 and 1,500 points wide, Light and Dark; at 800, 78 and 79 of 81, the rest covered by a name, a dot or a station drawn on top |
| Sandhill's map over nf-core's picture | Seen by eye: every station and stretch lies on nf-core's (pictures `overlay-1500-light`, `-dark`); only the names' and section titles' text differ, as planned. Sandhill's stations were compared by eye only; they are drawn from the same numbers as the line checked above |
| The map's height | 277 points at 800 wide, 377 at 1,100, 510 at 1,500, with an 8-point margin (the plan said 262 and 361, without it) |
| Eight dots for ten minutes, under 2% of one core, the window at 60 frames a second | **Not measured** (below) |
| Nothing drawn while the window is hidden | **Not measured** (below) |

**Why the cost is not measured.** The Mac's screen was locked from
before the trial began to its end. A locked Mac gives a window no
frames: nsh's own monitor read "0 frames shown" every second with eight
dots on the map, and the app used about 1% of a core, which measures
nothing drawn, not the dots' cost. Measuring that, or the hidden window
against it, would mean nothing. The script on the trial branch measures
the map with no dots for 10 minutes, eight dots for 10 minutes, the
window hidden and minimized for 2 minutes each, then a second run with
nsh's monitor for the frames: about 32 minutes, with a window on the
screen (Q1120).

**How the dots were made, for that measurement.** The map is one canvas,
drawn again only when the run's state, the width or the appearance
changes (9 times for the six pictures: three widths, Light and Dark).
The dots are a second canvas above it: all of them follow one animated
value going from 0 to 1 every 1.6 seconds; each dot's place is that
value looked up along its stretch. nsh says the platform then moves the
dots on its own and redraws only the small squares they cover, with
nothing drawn by Sandhill's code for each frame; that is what the cost
check will show. Not seen yet: the dots stood in different places in
pictures taken seconds apart, so their clock ran, but no frame reached
the locked screen.

### nf-core's SVG through nsh's `svg`

Tried once, in Light and Dark (pictures `nf-core-svg-light`, `-dark`).
nsh's `svg` (resvg) reads none of the file's 98 colours written as
`var(…, light-dark(…))`: each falls back to black, in both appearances.
So the background and the section boxes are black, and every station's
name, section title and legend word is black on black. Its font
("Helvetica Neue", 99 texts) is not found, and its two masks are not
drawn. Lines and stations, which have plain colours, draw in place.
nf-core's own dots do not move. Showing nf-core's picture (Q1091's B)
would need nf-metro's `--mode light`, `--mode dark` and
`--no-chrome-css` output or the release's PNGs, as section 5 expected;
Q1091 chose Sandhill's own drawing anyway.

### What the real run showed

**There is no real run to read.** Both of the lab server's disks were
searched, read only, for a Nextflow trace or a Sandhill progress file:
it holds two Bulk ATAC-seq and two ChIP-seq runs and no nf-core/rnaseq
run at all. Nothing was started. So the second recorded list (the steps
of one real default run) and the check of the route against a real
run's names are not done (Q1119). nf-core's own test record in the
release (`tests/default.nf.test.snap`) is no stand-in: it is a stub run
of a test profile that turns on BBSplit and a pseudo-aligner, and gives
short names only.

What could be checked from the release's source instead:
- **Every station the route stops at has steps in the pin**: cat FASTQ
  1, FastQC 2, Trim Galore! 1, Infer Strand. 1, STAR 3 (STAR, and the
  Sentieon and Parabricks ways), Salmon 1, tximport 2, Sum. Exp. 4,
  Picard 1, BEDTools 3, bedGraphToBigWig 3, StringTie 2, RSeQC 8,
  Qualimap 1, dupRadar 1, featureCounts 1, DESeq2 PCA 3, MultiQC 1; the
  FASTQ and HTML marks are files.
- **Each station the route passes has a default that skips it**, read
  in the release's `nextflow.config`: UMI-tools Extract and Dedup
  (`with_umi = false`), the FastQC after trimming (its one step belongs
  to the fastp way; `trimmer = 'trimgalore'`), BBSplit
  (`skip_bbsplit = true`), RiboDetector and the FastQC after it
  (`remove_ribo_rna = false`), Preseq (`skip_preseq = true`), Kraken2
  (`contaminant_screening = null`). Section 3's defaults hold.
- **cat FASTQ is a stop only sometimes**: its step runs only for a
  sample with more than one file per read (several lanes). In a run
  where no sample has, it would wait for ever on the map (Q1121).

### Found on the way

- **The playback fixtures use names the pin doesn't have.**
  `tests/fixtures/pipeline/playback/*.tsv` name 9 steps the pinned
  release never writes: the reference steps as
  `NFCORE_RNASEQ:RNASEQ:PREPARE_GENOME:…` (the pin has
  `NFCORE_RNASEQ:PREPARE_GENOME_REFERENCES:…` and
  `…:PREPARE_GENOME_INDICES:…`), and RSeQC, Qualimap and tximport
  without the subworkflow they sit in (`BAM_QC_RNASEQ`,
  `QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT`). The rows read only a name's
  last part, so nothing shows wrong today. The map's rule allows
  missing middle parts, so RSeQC's and Qualimap's old names would still
  match, but tximport's and the reference steps' would not; phase 1
  remakes these fixtures from the pin's names.
- **Section 6's possible gap in today's rows is real in the source**:
  `SAMTOOLS_SORT_QUALIMAP` (once per sample, on the default route),
  `SE_GENE_UNIFIED` and `SE_TRANSCRIPT_UNIFIED` (the study's
  SummarizedExperiment step) are not in the rows' step table
  (`state.rs`, `classify`), which counts them as unknown. And
  `CUSTOM_TX2GENE`, which the table calls preparing the reference, runs
  after Salmon in this release
  (`QUANTIFY_BAM_SALMON:QUANT_TXIMPORT_SUMMARIZEDEXPERIMENT:CUSTOM_TX2GENE`).
  Read in the source only; no run was looked at.
- **At 800 points** the "Post-processing" section title runs past the
  map's right edge (picture `map-800-light`); the station names fit.

### What the plan changes

- **Phase 1 waits for the cost check** (Q1120, answered A: it runs at a
  time Juanjose is away from the Mac with the screen unlocked, the
  display kept awake for it with `caffeinate -d -t 2100`, the "Metro
  map trial" window in front on the U28H75x): its page is not built
  until it passes, which needs both readings: eight dots under 2% of
  one core above the map with no dots, **and** nsh's monitor showing
  about 60 frames a second with the dots on (0 frames with the dots on
  means the dots never moved, and the check is void, not passed); while
  the window is hidden, 0 frames and the CPU back to the no-dots
  reading.
- **Section 6, the check** (Q1119, answered A): the real default run's
  list is recorded during phase 1's real run (human data, when
  Juanjose asks for that run). Until then the test checks the pin's
  list of every step: each name has one place, and every stop has at
  least one name.
- **Section 3, cat FASTQ** (Q1121, answered A): decided when the run
  starts, from the sample sheet Sandhill writes: a stop when a sample
  has more than one file per read, otherwise drawn as "Not in this
  run".
- **Section 5, the converter:** as built above. The map file sits in
  `crates/daemon/assets/quick/metro/`, named for the pipeline, its
  release and commit inside; the plain matching rule is written in it.
- **Phase 1** also remakes the playback fixtures with the pin's names
  and adds the three missing names to the rows' step table.

### Questions

**Q1119. No Bulk RNA-seq run on the lab server to record.**
- **A (recommended): record it during phase 1's real run**, the one
  section 10 already plans (watched from start to end, human data, only
  if Juanjose asks for it). Until then the test checks the pin's list
  of every step. No server time now, and nothing in phase 0's drawing
  depends on it.
- **B: run one small default human Bulk RNA-seq analysis now**, only to
  record its steps. It needs a GRCh38 STAR index on the server (about
  an hour to build if there is none: an **estimate**) and some hours of
  the server.

**Q1120. When may the 32-minute cost check run?** It needs the screen
unlocked and a window called "Metro map trial" shown in front, not
covered, for about 32 minutes; it takes no keyboard.
- **A (recommended): a time Juanjose names**, when he is away from the
  Mac with the screen left unlocked (lunch, a meeting).
- **B: while he works**, the window in a corner of the U28H75x. Less
  waiting, but his own windows over it would spoil the reading.
- **C: skip it** and measure the real page in phase 1 instead. The plan
  then risks building the page on dots that cost too much.

**Q1121. cat FASTQ, which runs only for samples with several lanes.**
- **A (recommended): decide at the start from Sandhill's own sample
  sheet.** Sandhill writes the sheet, so it knows: a stop when a sample
  has more than one file per read, otherwise drawn as "Not in this
  run".
- **B: keep it a stop, and draw it "Not in this run" once the stations
  after it start.** Works without the sheet, but the station waits for
  the first minutes.

### Juanjose's answers (2026-12-09)

Asked on the phase 0 page as Q1119–Q1121. He took the recommendation in
all three:
1. (Q1119) **A:** the real default run's list of steps is recorded
   during phase 1's real run; until then the test uses the pin's list of
   every step.
2. (Q1120) **A:** the 32-minute cost check runs at a time he is away
   from the Mac with the screen unlocked. The display is kept awake for
   it with `caffeinate -d -t 2100` (which stops by itself), the "Metro
   map trial" window in front on the main display, and the window is
   closed after it. Phase 1 starts only once it passes.
3. (Q1121) **A:** the cat FASTQ station is decided when the run starts,
   from the sample sheet Sandhill writes.

### The cost check, 2026-12-09: it fails

Run as Q1120 said, with Juanjose away: the screen unlocked, the display
kept awake (`caffeinate -d -t 2100`), the "Metro map trial" window
checked to be the front window on the U28H75x, the map 1,100 points
wide in Dark, the made-up run with eight stations working, the release
build of the trial branch (`app/metro-trial/measure.sh`). CPU is the
app's own, as a share of one core; frames from nsh's monitor in a
second run.

| Reading | Result | Needed | |
| --- | --- | --- | --- |
| The map shown, no dots, 10 minutes | 2.91% | | |
| Eight dots moving, 10 minutes | 10.12%: **7.21% for the dots** | under 2% | **Fails** |
| Frames a second with the dots | 59.2; each frame 1.4 to 1.6 ms of the main thread (the drawing itself about 0.1 ms); one second of 51 frames | about 60 | Passes |
| The window hidden, dots on, 2 minutes | 11.07%, 59.5 frames a second | back to 2.91%, 0 frames | **Fails** |
| The window minimized, dots on, 2 minutes | 11.20% | back to 2.91% | **Fails** |

- **The cost is in the frames, not in the drawing.** With a dot moving,
  nsh runs a frame on every refresh of the screen, 60 a second, and each
  costs about 1.5 ms of the main thread; drawing the dots is a small
  part of it. Fewer dots would hardly change it. This is a reading of
  the numbers, not tested.
- **A hidden or minimized window keeps its dots running**: the same CPU
  and the same frames as when shown. Whether `hide` really took the
  window off the screen was not seen (no picture was taken then); the
  minimized reading says the same.
- The 2.91% without dots includes the check aid itself, which reads its
  command file four times a second; the dots' 7.21% is the difference.

As section 10 says, phase 1 does not start: the plan comes back to
Juanjose with these numbers. Ways that might bring the dots under 2%,
none of them tried:
- the dots' clock at 20 or 30 frames a second instead of 60 (the trial
  can already ask for it, `metro rate`);
- each dot as its own small view moved by the system's animation, the
  way the working spinner turns, instead of a canvas redrawn each frame;
- Sandhill stopping the dots' clock itself while the window is hidden,
  minimized or covered;
- no moving dot (Q1092's B): the running station keeps its busy outline.

### Second try: the power-saving ways, 2026-12-09 (Q1138)

Juanjose chose (Q1138) to try the power-saving ways first and measure
again. Built on the local trial branch `metro-map-trial-phase0`
(`8a0a043d`, not pushed):

- **The dots stop when the window isn't seen.** Twice a second the trial
  asks macOS whether its window is seen (shown, not minimized, not
  fully covered: the window's occlusion state); the dots' clock stops
  when it isn't and starts again when it is. nsh says when a window is
  shown or minimized but not when it is covered, so the trial asks
  AppKit itself.
- **The clock also stops when no dots are drawn.** The first check left
  it running with the dots off, so its "no dots" 2.91% included a
  running clock. With it stopped, no dots costs about 0.4%: the first
  check's 7.21% understated the canvas dots' cost, which is about 10%.
- **Three ways to move the dots**, chosen in the check aid:
  - the canvas, as before, at the screen's rate, 30 or 20 frames a
    second;
  - small nsh views, moved through their stretch by nsh's animator, the
    way the working spinner turns. nsh moves both on the app's main
    thread for every frame, so this is not "moved by the system";
  - Core Animation layers: the system moves them along their stretch,
    with no work of the app's for each frame. It needs a small AppKit
    view of Sandhill's own over the map (as the glass is one) and the
    Core Animation crate nsh already uses.
- **A yardstick:** Sandhill's own working spinner, the one loop the
  motion rule allows, measured the same way.
- **The window server's CPU** is now read beside the app's: moving
  anything on screen also costs macOS's window server, and Core
  Animation moves its work there.

**Two dry runs**, the screen unlocked, each reading only 15 seconds
long, so these numbers are rough (the full check reads 3 minutes each):

| Way | The app, above no dots | Window server, above no dots | Frames a second |
| --- | --- | --- | --- |
| One working spinner (yardstick) | 4.4% | +46% | 56 |
| Canvas, 60 a second | 9.9 to 10.1% | +35 to +39% | 59 of 60 |
| Canvas, 30 a second | 5.2% | +17 to +20% | 28 to 30 of 30 |
| Canvas, 20 a second | 3.5 to 6.4% | +11 to +17% | 19 to 20 of 20 |
| nsh views, 30 a second | 2.7 to 2.8% | +19 to +23% | 28 to 29 of 30 |
| Core Animation layers | 0% | +24 to +39% | the system's own |

With the canvas at 30 a second: hidden 0.5%, minimized 0.6%, covered
0.5% (no dots 0.45%), and 0 frames while covered. **The stop works.**

Found on the way:
- **A window of the same size doesn't count as covering it.** Windows
  have round corners, so the corners of the one behind still show, and
  macOS calls it seen. The check covers the trial window with a larger
  one (the Welcome window, opaque with Glass off).
- **The working spinner already costs about 4.4% of one core** in the
  app, more than the 2% the dots must meet, and much of the window
  server. Sandhill shows it wherever something runs.
- **The window server's readings are large and vary a lot** between
  the two dry runs; people using the Mac during them may account for
  part of it. The full check, with Juanjose away, will tell.

**Ready:** the full check (`app/metro-trial/measure.sh`, about 32
minutes, `caffeinate -d -t 2100` inside it) measures each way for 3
minutes, the spinner, and hidden, minimized and covered for a minute
each, then the frames. Its pass rule is unchanged: a way passes when its
dots cost the app under 2% of one core and they move smoothly (frames
shown near what was asked); the stop passes when hidden, minimized and
covered cost no more than no dots, with 0 frames. It waits for a time
Juanjose is away (Q1120).

Open once it has run: whether the window server's share counts against
the 2% (Core Animation costs the app nothing and the window server the
most), and what the spinner's own cost means for that budget.

### The second cost check, 2026-12-09: two ways pass

Run as Q1144 said, with Juanjose away (11:05 to 11:38): the screen
unlocked, the display kept awake, the "Metro map trial" window checked
to be the front window on the U28H75x, the map 1,100 points wide, the
made-up run with eight stations working, Glass off, the release build of
the trial branch (`8a0a043d`). Each way read for 3 minutes; CPU as a
share of one core, above the map shown with no dots (the app 0.35%, the
window server 2.8%); frames from nsh's monitor in a second run.

| Way | The app | Window server | Frames a second | Under 2% and smooth |
| --- | --- | --- | --- | --- |
| One working spinner (yardstick) | 3.61% | +40.4% | 59.1 | (over) |
| Canvas, 60 a second | 10.10% | +33.4% | 59.1 of 60 | Fails |
| Canvas, 30 a second | 5.21% | +18.3% | 28.8 of 30 | Fails |
| Canvas, 20 a second | 3.44% | +11.6% | 19.3 of 20 | Fails |
| **nsh views, 30 a second** | **1.57%** | +19.9% | 28.9 of 30 | **Passes** |
| **Core Animation layers** | **0%** | +36.4% | the system's own | **Passes** |

Every way's dots were seen moving (two pictures of the window a quarter
second apart differ).

**The stop passes.** With the canvas at 30 a second: hidden 0.28%,
minimized 0.32%, covered 0.43% (no dots 0.35%), and 0 frames while
covered.

What the numbers say:
- **For the app, Core Animation is cheapest** (nothing per frame), then
  nsh views at 30 a second. The canvas costs too much at every rate.
- **The window server's cost follows the frame rate, not the way**: about
  +35 to +40% at 60 frames a second (the spinner, the canvas, Core
  Animation), about +18 to +20% at 30, about +12% at 20. It redraws the
  window's picture whenever anything in it moves. So counted with the
  window server, nothing passes 2%, Sandhill's own spinner least of all.
- **nsh views at 30 a second cost the least in all** (the app 1.6% and
  the window server +20%: about half of what the spinner costs) and look
  smooth (28.9 frames of 30). Core Animation costs the app nothing but
  the window server about twice as much, as it moves at 60. Core
  Animation can be asked for 30 frames a second too
  (`preferredFrameRateRange`); that was not tried.
- **The spinner** already costs the app 3.6% and the window server +40%.
- The nsh views read 2.7 to 2.8% in the 15-second dry runs and 1.57% over
  3 minutes; the 3-minute reading is the measurement, the dry runs'
  are rough.

Phase 1 is not started. What to build the dots with, and whether the
window server's share counts against the 2%, are Juanjose's to decide.

### Juanjose's answer and the end of phase 0 (2026-12-09, Q1154)

- **The dots are built as nsh views at 30 frames a second**, each moved
  by nsh's animator through its stretch's points, and they stop while
  the window isn't seen (hidden, minimized or covered).
- **The 2% budget counts Sandhill's own share only.** The window
  server's share is recorded, not counted: Sandhill's working spinner
  itself costs it about +40% of a core.

**Phase 0 is done.** Phase 1 builds the map with these dots.

## Phase 1, 2026-12-09

**Status: built and checked on a real run.** The map is on the Bulk
RNA-seq run pages: nf-core/rnaseq's on the full pipeline's, and a small
map of Sandhill's own on the quick count's (Q1096). Phase 2 (the tab,
Open the Map, the stations' popup, Show the Map on a finished run) is
built: see "Phase 2" below.

### What was built

**The daemon** (`crates/daemon/src/quick/reads/pipeline/map.rs`):
- Sandhill's table, in the map file's terms: the default route on
  nf-core's `star_salmon` line (each station stopped at or passed, the
  defaults read in section 3), the helper steps and the station each
  serves (sorting and indexing after STAR count with STAR,
  `SAMTOOLS_SORT_QUALIMAP` with Qualimap, `CUSTOM_TX2GENE` with tximport,
  the small sample for the strandedness with Infer Strand., the file
  check with the FASTQ mark…), reference preparation (no station), and
  a step on several stations (MultiQC) going to the one the route stops
  at.
- **cat FASTQ is decided from Sandhill's own sample sheet** (Q1121): a
  stop when a sample has more than one file for a read, else drawn "Not
  in this run".
- Each station's state folded from the run's tasks by sample: done,
  total, running, reused and failed samples, in the order failed,
  running, done or part done, waiting; a station of the whole study
  counts one; the report mark follows MultiQC. It goes to the app in
  `PipelineRunState.map` with the map's pipeline, release and commit,
  and the steps with no place.
- **The rows' step table** knows `SAMTOOLS_SORT_QUALIMAP`,
  `SE_GENE_UNIFIED`, `SE_TRANSCRIPT_UNIFIED`, `CUSTOM_TX2GENE` after
  Salmon (adding up the counts), the reads checked again after trimming,
  and every step of the release's two reference workflows.
- **The playback fixtures** use the pinned release's names.

**Tests** (`map_tests.rs`): the test that fails when the pin moves (the
map file and both lists are of the pin's commit; every one of the 179
steps the pin can run has one place; every rule of the table places a
step of the pin; every stop has steps and no pattern of the route
matches nothing; the real run's steps fit the route and the rows know
each); the fold's examples (filling, helpers, failed, tried again,
reused, cat FASTQ, the study's stations, reference and unknown steps);
**a property test** (for any mix of tasks and states a station follows
the order, its done count never passes its total, and a step outside
the table changes no station); the rows' new names; and the playback
fixtures against the pin's list.

**The app** (`app/src/quick/guided/reads/metro.rs`):
- The map between the top line (with its bar and the setting-up or
  reference lines) and the rows, from Nextflow's first step; under a
  stop's or failure's lines when stopped or failed; not on the finished
  page. A "Map" heading with a chevron folds it away, remembered
  (`runMapFolded`).
- As wide as the column, up to 1,100 points; under 640 points the line
  "The map needs a wider window to be read here." (360 for the quick
  count's small map).
- Drawn on nsh's canvas from the map file (the app carries the
  daemon's), only when the state's commit is the file's: this run's
  line in `look::METRO_LINE`, faint ahead of the work; the other routes
  and the sections they alone use grey and dashed; stations filled by
  samples done, the busy outline while working, red with a ring and the
  name in red when failed, a paler green when reused; names placed
  failed first, then running, part done, done, waiting, with "5/8" in
  the muted colour; the FASTQ and HTML pages at the lines' ends.
- The legend line inside the box: the states the run has, and
  "nf-core/rnaseq 3.28.0 · STAR and Salmon".
- A muted line under the map names a step with no place.
- **The dots** (`look::motion::travelling_dot`): one into each working
  station, an nsh view moved through 48 points spread evenly along the
  stretch from the stop before it, once every 1.6 seconds, asking for 30
  frames a second (Q1154); each starts where the spinners' one clock is,
  so a page drawn again for a new state doesn't make it jump; still 60%
  of the way along with Reduce Motion; none while the run is stopped or
  the window isn't seen.
- **The quick count's small map** (Q1096): the FASTQ page, fastp,
  Salmon, tximport, MultiQC and the HTML page on one line in a section
  "Sandhill's quick count", from the quick count's own state; a sample's
  failure marks fastp (damaged, mismatched or short reads), MultiQC, or
  Salmon (the rest). It had no drawing: Q1096 was answered in words, so
  its pictures are below for Juanjose to see. Juanjose looked at them on
  2026-12-09 and kept it as built (Q1165).

**The check aid**: `quick guided-pipeline running|stopped|failed|continued|unplaced|nomap`
(the drawings' states, made up), `quick guided-pipeline-file PATH` (a
state a real run sent), `reduce-motion on|off`, and `minimize` /
`unminimize`.

**Notices and decisions**: `notices/nf-core-rnaseq-MIT.txt`, added to both
programs' notices by `notices/make.sh`; the map file's `NOTICE`;
`docs/decisions/window.md` (the map on the run pages),
`docs/decisions/look.md` (the dot, the one loop beside the spinner, and
the line's colour) and `docs/decisions/licences.md` (the map file made
from nf-core/rnaseq's own).

### Different from the drawings

- **No "Open the Map"** on the legend line, nor on the narrow window's
  line: it opens the tab, which is phase 2.
- **The FASTQ and HTML pages show no word** at the page's sizes: at 800
  to 1,100 points the word would be under 5 points high. It shows when
  the page is drawn larger (the quick count's map).
- **The quick count's map** had no drawing (above); Juanjose kept it as
  built (Q1165).

### What the dots cost on the page, and when they stop

- **The run page already draws 60 frames a second** while anything
  works: its working spinners (the rows, the step list, the footer)
  turn at the screen's rate, whatever the dots ask. So the dots' 30
  frames a second don't lower the page's frames; what they cost is their
  share of those frames.
- **The map with six dots adds about 0.4% of one core** to the page
  (the made-up running page, one minute each: 3.93% and 4.02% without
  the map, 4.38% with it). The page's own 4% is its spinners'.
- **Stopping:** with every window minimized, 0 frames a second; back to
  60 when shown (nsh's monitor, a short check). The dots stop while nsh
  says the window isn't shown (minimized or hidden) or the whole app is
  out of sight (hidden, or all its windows covered). **Unlike phase 0's
  trial**, which asked macOS about each window, a project window covered
  while another Sandhill window still shows keeps its dots moving; nsh
  doesn't say a single window is covered.
- The map and its dots are drawn again with each new state (every few
  seconds); the dots don't jump, as they start where the one clock is.

### The real run on the lab server (Q1119)

- **How:** Sandhill's own background program from this branch, built for
  Linux, in one fresh folder on the server's data disk with a Sandhill
  home of its own, driven by its calls (find the reads, make the
  analysis, the review, start, the state, Stop, Continue Counting);
  deleted by its literal path afterwards. The human GENCODE 50 sources
  were copied in from the server's reference folder, which was only
  read; Juanjose's results, references and running Sandhill were not
  touched. Sandhill's defaults: nf-core's settings, 16 of the 32 cores.
- **The data (human):** ENCODE's polyA RNA-seq of K562 (ENCSR000CPS) and
  HepG2 (ENCSR000CPE), both from CSHL, two replicates each, paired
  76-base reads; the first 2 million read pairs of each file, streamed
  rather than downloaded whole; K562's first replicate as two lanes of
  1 million pairs, so that cat FASTQ runs (Q1121).
- **Times:** started at 11:59; Nextflow installed; the STAR index built
  in 39 minutes and nf-core's Salmon index (with the genome as decoys) in
  22; **stopped at 13:21:49**, when STAR had aligned K562_2 and was
  aligning K562_1, and stopped in about a minute and a half; **Continue
  Counting at 13:24**, which reused 34 finished steps (everything before
  STAR, both indexes and K562_2's alignment); STAR took 4.5 to 8 minutes a
  sample; **done at 14:03**. The work folder grew to 83 GB, the results to
  40 GB.
- **The steps:** 55 different steps, 210 tasks (175 completed, 34 reused,
  and the one Stop killed). They are recorded in
  `tests/fixtures/pipeline/nf-core-rnaseq-3.28.0-default-run.txt`, and
  the test now requires them.
- **The route, checked against a real run:** every step ran at a station
  the route stops at, at the FASTQ mark, or in the reference's
  preparation; every stop had steps (cat FASTQ too, for the sample with
  lanes); nothing ran at a station the route passes. Section 3's
  defaults hold. No step was without a place, so the line for such a
  step never showed. The rows know all 55; five of them only since this
  phase (`FQ_LINT_AFTER_TRIMMING`, `SAMTOOLS_SORT_QUALIMAP`,
  `SE_GENE_UNIFIED`, `SE_TRANSCRIPT_UNIFIED` and `CUSTOM_TX2GENE`, which
  ran after Salmon).
- **Watched from start to end:** the run's state once a minute, the
  whole state every ten minutes; and pictures of the real states drawn
  by the app (through the check aid, on the made-up fibroblast
  analysis's page, so the page's title and Guide around them are made
  up): before the stop, stopped, after Continue Counting, and mid-way
  (pictures `real-…` in [`ui/metro-map/phase-1/`](ui/metro-map/phase-1/)).
  The app was not connected to the server itself.

**What the real run found, fixed with a test each:**
1. **Infer Strand. showed done for half an hour too early.** The small
   sample for the strandedness was taken for every sample at once, but
   Salmon guessed the strandedness only after its index was built. A
   station is now done for a sample only once its own pictured step has
   run, not just a helper before it.
2. **Stop made a sample look failed.** Stop left STAR's running task
   FAILED with exit 129, so the rows said "K562_1 · Failed" and STAR
   turned red (the rows did so before the map). A stopped run's steps
   that ended by a signal are now stopped, not failed. The picture
   `real-stopped` was taken before this fix and shows it.

Both fixes were put in the running test's background program during the
run; the pipeline's own worker went on, and since the state is rebuilt
from the progress file the map was right from the next ask.

Also seen, not the map's: on the finished run the setting-up line for
the tools' images still says "4.9 GB of about 7 GB", waiting. Nextflow
fetches only the images the run's steps use, so the estimate's total is
never reached.

### Pictures

In [`ui/metro-map/phase-1/`](ui/metro-map/phase-1/), each Light and Dark,
taken by the check aid with the final build: `running`, `failed`,
`stopped`, `continued`, `unplaced` (a step with no place), `still`
(Reduce Motion), `wide` (the right column hidden: 1,100 points),
`narrow` (the files column shown: the line), `quick` (the quick count's
small map), and the real run's `real-before-stop`, `real-stopped`,
`real-continued` and `real-running`.

## Phase 2, 2026-12-09

**Status: built and checked on screen.** Juanjose said to start it on
2026-12-09 (Q1166). The stations answer the pointer and a click, on the
page and in the map's own tab, and the tab opens from the page and from
a finished run. No real run was needed: the pictures use the states the
phase 1 run sent.

### What was built

**The daemon** (`crates/daemon/src/quick/reads/pipeline/map.rs`,
`state.rs`; the second ask of section 6):
- A new request, `PipelineStation { project, station }`, answers one
  station's samples: a row for each sample it serves, in the sheet's
  order (the study's one row at tximport, MultiQC and the like; only the
  samples with several lanes at cat FASTQ), each with its state there
  (waiting, running, trying again with more memory, done, reused,
  failed, stopped), its time (the steps' own run time once ended, the
  time so far while one runs) and its log: the file Show the Step's Log
  opens (`.command.log`, else `.command.err`), from the station's own
  step's latest attempt, only while it is there. A waiting sample has no
  time and no Log; after Delete the Work Folder… the answer says the
  logs went with it.
- The map's counts and the popup's rows come from one rule for a
  sample's state at a station, so they can't disagree, and a station now
  counts the sheet's samples plus any other one a step ran for, as its
  popup lists them. The report's mark follows MultiQC's state for its
  count too (below).
- The page's state reading (the new job, the job that ended without
  saying so, Stop's killed steps) is one function both requests use.

**The app** (`app/src/quick/guided/reads/metro_stations.rs`,
`app/src/panes/pipeline_map.rs`):
- The hover box: "STAR · 5 of 8 done · 2 running", "Salmon · waiting",
  "STAR · failed for TGFb_3", "BBSplit · not in this run", and "· trying
  again with more memory" when nf-core tries a sample again.
- A click opens the popup under the station: its name and one plain
  line on what it does, with the count ("Aligns each sample's reads to
  the genome. 5 of 8 samples done, 2 running."), then a row per sample:
  its name, a mark and the state's word, the time, and Log. All 43
  stations have a name and a line. Escape or a press elsewhere closes
  it. While the run works the popup's rows are asked again with each
  new state, every 2 seconds, and the popup stays open as the page is
  drawn again.
- Open the Map at the end of the legend line and after the narrow
  window's line, and the finished page's "Show the Map" line, open the
  Pipeline map tab beside the Guide, as the Signal tab is: its mark (two
  metro lines with their stations, the drawing's, through the icon
  build as `pipeline.map`), every station named (the ones this run
  doesn't take faintly), the legend with what each state means in the
  bottom-left corner, − + and Fit, a drag or a trackpad's two fingers to
  move, a pinch, ⌘-scroll or a mouse wheel to zoom about the pointer,
  the pipeline and the top line in its bar, the rows under the map. The
  tab belongs to its project: another project closes it, and another
  document, the Guide or the Signal coming up puts it behind. Close Tab
  (⌘W) closes it while it is in front.
- Log, and Show the Step's Log, show the right column when it was
  hidden: the log opened out of sight before.
- The check aid: `quick guided-station-file PATH` (the popups' rows
  from a file), `quick guided-station ID [tab]`, `quick guided-map
  open|close|in|out|fit`.

### Different from the drawings

- **The popup opens under the station, starting at its left edge**, 340
  points wide; the drawing has it a little to the right of the station.
  It keeps inside the window, so near an edge it moves in.
- **A station these settings skip** opens a popup with its name, what
  it does and "Not in this run: its settings skip this step.", and no
  rows (the drawing shows only a station of this run).
- **While its rows are asked** the popup says "Reading the samples…";
  if the background program can't read them, it says so in their place.
- **Show the Map had no drawing**: it is a line under the gene counts,
  "Each step of the run, on the pipeline's map." with Show the Map, as
  the page's other lines with a button are.
- **The tab's legend stays in the area's corner** while the map moves
  under it; the station names keep General's small text size as the map
  zooms (the stations grow), so zooming in gives the names room.
- **The rows under the map** take at most 42% of the tab's height and
  scroll there.
- **The quick count's small map** has the hover box only: no popup and
  no Open the Map, as the tab is nf-core's map. Juanjose answered (Q1181,
  "也加上弹窗"): it gets the popup too; built with phase 3, below.

### Checks

- **The daemon:** the popup's rows for each state, a study station,
  stopped steps, a helper before the pictured step, cat FASTQ's lanes,
  and a property test that for any mix of steps a station's popup agrees
  with its place on the map (as many rows as it counts, its done,
  reused, running and failed rows the map's counts, a waiting row with no
  time and no Log). It found one counterexample, now fixed with its own
  test and proptest's record kept: a MultiQC step tagged with a sample
  made MultiQC part done, and the report's mark counted itself done
  while it said waiting. The request is also asked in the pipeline's
  integration test before a review.
- **Screen tests** (`metro_stations_tests.rs`, `pipeline_map_tests.rs`):
  the hover box; a click opening the popup just under its station; the
  popup's rows with their states and times, Log only where there is a
  log; Log opening that step's log; the popup kept, with its count
  changed, when the map is drawn again with a new state; Escape closing
  it; a skipped station's popup; Open the Map on the legend line and on
  the narrow window's line; and the tab at 1,512 and 2,560 points wide,
  where every station is whole inside the map at Fit, the bar, the
  legend and the rows are there, + zooms by a quarter about the middle,
  Fit comes back, a drag moves the map and a station opens its popup.
- **On screen** with the check aid: a window of 1,512 by 945 points and
  one of 2,560 by 1,409 on the main display, Light and Dark, from the
  phase 1 run's states (running, finished; ENCODE's human K562 and HepG2
  samples). The popups' rows were made by hand to match those states:
  the run's own logs went with its test folder. One row's log was a
  stand-in file in the test project, and pressing its Log opened it in
  the Viewer through the background program.

### Found on the way

- The first pictures showed the popup at the window's top-left corner:
  it was made before its station carried the popup's anchor. Each
  station of each map now has its own anchor, made with the workbench,
  and the screen test checks the popup's place.
- The tab's mark first didn't show: an icon's file is found by its id
  (`system/pipeline.map.svg`).
- On the page at 1,512 points the "Post-processing" section's title runs
  past the map's right edge and is cut; the tab has room for it. Not
  changed in this phase.

### Pictures

In [`ui/metro-map/phase-2/`](ui/metro-map/phase-2/), Light and Dark
unless said, taken by the check aid with the final build: `page-hover`
(the hover box on STAR), `page-popup` (STAR's popup on the run page),
`tab-1512` (Light), `tab-popup-1512`, `tab-2560`, `tab-popup-2560`
(featureCounts in Light, STAR in Dark), `tab-zoom-2560` (Light, zoomed
in twice), `log` (K562_1's Log open in the Viewer: in Dark pressed with
the right column hidden, which Log now shows; in Light, taken before that
fix, with the column shown by hand), `finished-page` (the Show the Map
line; cut to the page's top, as the rest names the test folders on the
lab server) and `finished-tab-popup` (STAR's rows as they read once the
work folder is deleted, made by hand).

### Juanjose's answer (2026-12-09, Q1181)

The quick count's small map gets the click popup too, as the full map
has it: each sample's fastp and Salmon state, time and Log. Built on
2026-12-09 with phase 3: the daemon's `ReadsStation` call reads the
quick count's progress file (each sample's trimming, counting and
finishing times) and its logs folder (`results/reads/logs/<sample>.fastp.log`
and `.salmon.log`, `tximport.log`, `multiqc.log`) and answers rows in the
full map's form; tximport and MultiQC have one row for the study; a
sample's failure shows at the step it stopped at; counts kept from an
earlier attempt are reused. The popup's rows are asked again as the count
is followed. Still no Open the Map: the tab is nf-core's map. Tests: the
rows from a progress file (times, logs, a failure, reused counts), the
call in the pipeline's integration test, and a screen test of the small
map's popup with a Log.

## Phase 3, 2026-12-09: Find the peaks (Bulk ATAC-seq)

**Status: built and checked on a real run.** Juanjose said to start it on
2026-12-09 (Q1182). The Bulk ATAC-seq run page and the tab have a map of
nf-core/atacseq, with the hover box and the popup as for Bulk RNA-seq.
Before it, on its own: the run page's section titles end at the map's
right edge ("Post-processing" ran past it at 1,512 points), with a screen
test that reads the drawn titles at three widths.

### What was built

**Sandhill's own map** (`tools/metro-map/nf-core-atacseq/`): nf-core ships
no metro map for nf-core/atacseq, so `metro_map.mmd` was written for it
from the pinned release's steps (2.2.0dev, `73155d2b`), following drawing
`atac`: six sections (Pre-processing, Alignment and filtering, Alignment
quality, Tracks; Peaks, shared regions and counts under the right two;
Report to their left), pinned to nf-metro's grid. Its lines: each
sample's (BWA, nf-core's default, green), each group's once its
replicates are merged (blue), and Bowtie2, Chromap and STAR as short
lines of their own from Trim Galore! to Picard. Each station's steps are
the release's step names under its scope, as in nf-core's own maps.

**nf-metro, run once on the lab server.** Phase 0 never ran nf-metro: it
converted the drawing nf-core ships, which nf-metro had laid out. Here,
with no drawing to convert, nf-metro ran for the first time, as section 7
settled: version 2.1.0 (the one that laid out nf-core/rnaseq's map), from
the container nf-metro publishes
(`quay.io/biocontainers/nf-metro:2.1.0--pyhdfd78af_0`), pulled into the
test folder with Apptainer and deleted with it; nothing was installed on
the server or this Mac. `nf-metro validate` passed; `nf-metro render
--validate` (nf-metro's own checks on the drawn picture) refused the first
two layouts: the groups' line shared a channel with the samples' line,
then ran through deepTools' name. The fix was the grid, and the groups'
line passing through deepTools (as nf-core's maps pass a line through a
station its settings skip). Its drawing is `metro_map.svg` beside the
`.mmd`, and `convert.py`, now naming its sources, made
`crates/daemon/assets/quick/metro/nf-core-atacseq.json` from both (23
stations, 38 stretches, 6 sections).

**The daemon's table, one per pipeline** (`map.rs`): each line's stations
stopped at or passed, the whole study's stations, helper steps, steps
under a subworkflow, reference preparation, and now the steps every unit
must finish at a station. For ATAC:
- The samples' line stops everywhere but Preseq (`skip_preseq = true`).
  The groups' line is taken only when a group has more than one sample
  (nf-core merges only those): it starts at Filtering and stops at Merge
  replicates, bigWig tracks, MACS3, HOMER and the three study stations;
  after Continue without the groups' tracks it passes bigWig tracks.
- A station counts its samples and, where the groups' line stops, its
  groups: MACS3 "4/6" for four samples in two groups (the drawing's "1/8"
  for six and two). A study station counts the study, and the groups
  together where both lines make it (Shared regions, featureCounts,
  DESeq2: "1 of 2" until the groups' are made too). A step of the whole
  study at a station of samples (the plot of every sample's peaks) shows
  when it works or fails but isn't counted. The FASTQ mark lights when
  nf-core has checked the sample sheet, once for the study.
- A station whose unit runs several steps one after another counts it
  done only once each has finished: deepTools (each sample's profile,
  heatmap and fingerprint), Picard (joining a sample's files, then marking
  copied reads), Merge replicates (joining a group's samples, then marking
  them), BWA (aligning, then sorting). Without it a unit looked done
  between its steps, and a count went down again.
- The groups' study steps' unit is "The groups"; the popup calls the
  study's "The samples" beside it.

**The app:** it carries the same map file and picks the map by the
run's pipeline; a run's second line is drawn in its own colour
(`look::METRO_GROUPS`, nf-core's blue, lighter in Dark); the ATAC
stations have names and plain lines (Picard "joins each sample's files
and marks reads that are copies of others", Merge replicates, Shared
regions…); the popup's count says "4 of 6 done" where groups count too;
the tab shows the ATAC rows, and its bar the peaks run's words ("Found
peaks in 4 of 4 samples in 1h 17m."); the finished ATAC page has Show the
Map. The check aid shows a real state on a made-up Bulk ATAC-seq analysis
(`quick guided-pipeline-file PATH atac`).

**Notices:** the map file names nf-core/atacseq's steps, so its MIT
licence is in the map folder's `NOTICE`, in `notices/nf-core-atacseq-MIT.txt`
and in both programs' notices (`notices/make.sh`), as nf-core/rnaseq's.

### Different from the drawing `atac`

- **Merge replicates**, a station of the groups' line alone, where nf-core
  merges each group's replicates and marks copied reads again; the drawing
  started the groups' line at Filtering with no station of its own.
- **The groups' line passes deepTools** in colour (nf-metro couldn't route
  around it cleanly), and bends under Alignment quality, as drawn.
- **The other aligners** are short lines of their own from Trim Galore! to
  Picard rather than grey branches off the samples' line; on the map they
  look the same: grey, beside the green.
- **nf-metro placed the stations** within each section, so names sit a
  little differently from the hand-placed drawing; "Shared regions" is
  left out on the page when MACS3's and HOMER's names need its room, as
  the naming rule says, and shows in the tab.
- **The legend line** doesn't say what the blue line is, as drawn; the
  hover box and the popup name the groups.
- **Show the Map on the finished ATAC page** stands under the run's
  results, after a gap the notes column beside them leaves.

### Checks

- **Tests:** the map file and the step list are the pin's; every one of
  the pin's 116 steps has a place; every rule of the table and every step
  a station needs is a step of the pin; each line's stops have steps of
  that line; the real run's 71 steps all have a place and none ran at a
  station the run passes; the two lines' counts (groups where they stop,
  none when each group has one sample, bigWig without the groups' tracks,
  the study's own step, Shared regions waiting for the groups, the FASTQ
  mark, deepTools' three plots); and a property test that for any mix of
  the two lines' steps a station's count stays within its total, its
  state follows its counts and its popup's rows agree; Picard, Merge
  replicates and BWA waiting for their second step; every step of
  Nextflow's own graph having a place. In the app: the map file is the
  daemon's, an ATAC run draws its groups' line, a screen test of the
  ATAC popup (the groups after the samples, "The samples" and "The
  groups" at Shared regions), and the tab fitting the whole ATAC map at
  1,512 and 2,560 points. The RNA-seq tests still pass. The property
  tests found no fault in the code this phase: the seeds in
  `proptest-regressions/…/map_atac_tests.txt` come from a check of mine
  that was too strict, since loosened.
- **`nf-metro check-mapping` against the pipeline's own graph did not
  work as asked.** Given Nextflow's preview of the run (`-preview
  -with-dag`, the run's own settings), it matched nothing either way: the
  graph names each step without the subworkflow it runs in
  (`HOMER_ANNOTATEPEAKS`), and the map's patterns hold the full path. Two
  stand-ins:
  - Against the real run's 71 full names (`--processes`): the only
    patterns matching nothing are Bowtie2, Chromap, STAR and Preseq, the
    stations a default run doesn't take; the 43 steps nf-metro alone
    can't place are the sorting, indexing and statistics steps, the
    plotting helpers and reference preparation, all of which Sandhill's
    table places.
  - The full names rebuilt from the graph itself (each step after its
    innermost subworkflow's id, which the graph does give): 75 steps,
    the run's 71 among them and four statistics steps under Filtering the
    run didn't need; a test checks every one has a place and none sits at
    a station the run passes
    (`tests/fixtures/pipeline/nf-core-atacseq-2.2.0dev-preview-graph.txt`).

### The real run on the lab server

- **How:** as phase 1: this branch's background program built for Linux,
  in one fresh test folder on the server's data disk with a home of its
  own, driven by its calls; the human GENCODE 50 sources, ATAC annotation
  and BWA index copied in from the server's reference folder (only read;
  the copied index's receipt resealed for its new place) and the tools'
  images copied too; deleted by its literal path afterwards, with the two
  setup scripts it used. Juanjose's folders and Sandhill were not touched.
- **The data (human):** ENCODE's ATAC-seq of K562 (ENCSR868FGK) and HepG2
  (ENCSR042AWH), Snyder lab, two replicates each, paired 100-base reads;
  the first 3 million read pairs of each, streamed; K562's first
  replicate as two lanes of 1.5 million, so that Picard joins a sample's
  files. Two groups of two: the groups' line is taken.
- **Times:** started at 16:55 (Nextflow installed, the copied BWA index
  kept); **stopped at 17:19:38**, during HOMER, in about 20 seconds;
  **Continue Finding Peaks at 17:20:23**, which reused 145 finished
  steps; **done at 18:38** (1h 17m by Sandhill's count from the
  continue). The background program was swapped three times during the
  run, as the fixes below came; the pipeline's own worker went on.
- **Watched from start to end:** the state once a minute, the whole state
  every ten minutes; the popups' rows asked of the real run while it
  worked and when it had finished. **But the map itself came late:** the
  background program with the ATAC map reached the server at about 17:08,
  when Pre-processing, BWA, Picard, Filtering, Merge replicates and Picard
  metrics had already finished. Those stations were only ever seen done,
  then reused after Continue, never working; phase 1's real-run bugs were
  in such early stations. The gap Picard and Merge replicates had between
  their two steps (above) was found in review afterwards, not on the run,
  and BWA's sorting was given the same rule then.

**What the real run found, fixed with a test each:**
1. **The FASTQ mark stayed waiting:** on ATAC-seq its only step checks the
   whole sample sheet once. It now counts the study.
2. **Shared regions said done** once the samples' shared regions were
   made, with the groups' still to come. A study station on both lines now
   counts the samples' and the groups' apart.
3. **deepTools went from 3 of 4 to 1 of 4:** a sample whose fingerprint
   was done looked done before its profile and heatmap were handed out. A
   station can now name the steps every unit must finish there.

Also seen: Stop left one HOMER step "FAILED" in Nextflow's trace (killed
with a signal); the map and the rows said stopped, as phase 1's rule has
it. While the groups' shared regions were being made, Sandhill's study rows
already said "Consensus regions and counts: Done" (the map said Shared
regions 1 of 2); fixed afterwards, below.

### The study rows read the map (2026-12-09)

The Bulk ATAC-seq page's study rows now read the map's own units, by the
rule the map and the popup use: each row names the stations it covers and
which of their units (One track per group: bigWig tracks' groups;
Consensus regions and counts: Shared regions and featureCounts, the
samples' and the groups'; Comparing the samples: Merge replicates, MACS3's
and HOMER's groups and DESeq2; Making the report: IGV, MultiQC and the
study's own plots at MACS3, HOMER and ataqv). A row is failed if one of
its units failed, running if one runs, done only when every one is done or
reused, else waiting; it reads only the stations this run stops at. Bulk
RNA-seq's and ChIP-seq's rows keep their own rule. Tests: the real run's
moment (the samples' shared regions made, the groups' not yet: the row
waits, as the map's 1 of 2), and a property test that for any mix of the
two lines' steps each row says what its units' popup rows say and is
never done while a station it covers whole isn't. That property test found
one counterexample in the new rule, fixed with its own test and kept in
proptest's record: a step at Shared regions tagged with a sample, running,
made the map's station work while the row, counting only the units Shared
regions expects, said waiting; the row now counts every unit the map
does.

### Pictures

In [`ui/metro-map/phase-3/`](ui/metro-map/phase-3/), Light and Dark
unless said, taken by the check aid with the final build from the real
run's states and popup rows (on a made-up analysis page around them):
`page-running`, `page-hover` (HOMER), `page-popup-macs3` (Light) and
`page-popup-shared-regions`, `stopped` (the work folder's path on the
server covered), `continued`, `tab-1512` (Light), `tab-popup-1512` (HOMER),
`tab-2560`, `tab-popup-2560` (bigWig tracks, Light), `finished-page` (Show
the Map; cut to the page's top, as the rest names the test folders),
`finished-tab-popup` (Merge replicates, deepTools), the quick count's
`quick-popup` (rows made by hand), and `nf-metro-layout-light`, nf-metro's
own drawing of the map source.


## Phase 4, 2026-12-09: ChIP-seq

**Status: built and checked on a real run.** Juanjose said to start
ChIP-seq's map on 2026-12-09 (Q1201: "现在开始 ChIP-seq 的"); CUT&RUN's and
CUT&Tag's wait until their Guide is built. The ChIP-seq run page and the
tab have a map of nf-core/chipseq, with the hover box and the popup as for
Bulk RNA-seq and ATAC-seq, and the page's study rows read it.

### What was built

**Sandhill's own map** (`tools/metro-map/nf-core-chipseq/`): nf-core/chipseq
ships only a grey picture drawn by hand, with no step names, so
`metro_map.mmd` was written for it from the pinned release's steps
(2.2.0dev, `fa365ecb`), in that picture's order: six sections
(Pre-processing, Alignment and filtering, Alignment quality, Tracks along
the top; Peaks, shared regions and counts under the right two; Report to
their left). Its lines: each sample's (BWA, green), each control's (input
DNA or IgG, blue), and Bowtie2, Chromap and STAR as short lines of their
own, as on the ATAC map. nf-metro 2.1.0 laid it out from its published
container in the server's test folder, `validate` and `render --validate`
passing on the first try (two notes: gaps widened by a few points).
`convert.py` made `crates/daemon/assets/quick/metro/nf-core-chipseq.json`
(22 stations, 41 stretches, 6 sections); all 88 of the pin's steps have a
place.

**The two lines.** Every library, sample or control, is trimmed, aligned,
filtered, measured, made a track and has its strand cross-correlation
measured; then MACS3 calls each sample's peaks against its control, and
the controls' line ends there. So a station counts the samples where
their line stops and the controls where theirs does: FastQC to
Cross-correlation "6" for four samples and two controls; deepTools,
MACS3 and HOMER "4". A line now has a kind (samples, groups, controls) in
the daemon's table, the ATAC map's groups' line one of them.

**One antibody, so the antibody's stations are the study's.** Sandhill
keeps one antibody to an analysis; nf-core merges the antibody's peaks,
counts reads in them and checks how the samples group, once (tagged with
the antibody): Shared regions, featureCounts and DESeq2 count "1".

**Stations nf-core runs only for some sheets.** nf-core/chipseq runs its
merged peaks only when the antibody has more than one sample (more than
one group, or a group with replicates: `MACS3_CONSENSUS`'s `ext.when`),
featureCounts counting in them, and DESeq2's check only with more than one
group and a group with replicates (`DESEQ2_QC`'s). Nextflow writes no step
for them otherwise, so the map passes them, read from Sandhill's own
sheet, rather than wait for ever. nf-core counts a group's replicates from
the samples that have peaks, so a sample with no peaks at all could make
the map expect a station nf-core then skips; the sheet's rule is a
prediction, as the review's line on one sample already says.

**Sandhill's settings, not nf-core's defaults:** `skip_preseq` (nf-core's
default) passes Preseq on both lines; Sandhill's `skip_plot_profile: true`
leaves deepTools only each sample's fingerprint against its control, so
the controls' line passes deepTools.

**Carried from the ATAC map from the start:** Picard waits for its marking
after joining a sample's files, BWA for its sorting; Filtering for the
filtered file's index (straight after the filter for single-end reads,
after leaving out orphans for paired-end ones); the shared regions' own
annotation and table join Shared regions, not HOMER; the plots of every
sample's peaks show at MACS3 and HOMER without counting; the FASTQ mark
follows the sheet's check.

**The study rows read the map,** as Bulk ATAC-seq's since phase 3:
Merging the peaks and counting (Shared regions and featureCounts),
Comparing the samples (DESeq2), Making the report (IGV, MultiQC and the
plots at MACS3 and HOMER). **New for both peaks maps:** a row none of whose
stations serves a unit in the run leaves the page instead of saying
Waiting for ever: Comparing the samples when DESeq2 won't run, Merging
the peaks and counting with one sample, and the ATAC page's One track per
group when no group has two samples.

**The app:** it carries the same map file and picks it by the run's
pipeline; the controls' line is drawn in the blue the ATAC map's groups
use (`look::METRO_SECOND_LINE`, renamed from `METRO_GROUPS`), and the
legend line names it: "nf-core/chipseq 2.2.0dev · BWA and MACS3 · controls
in blue". Each station has its name and plain line (Cross-correlation
"Measures the strand cross-correlation (NSC and RSC) of each sample and
each control."; MACS3 "Finds each sample's peaks against its control.").
The tab's finished line counts the samples without their controls. The
check aid shows a real state on a made-up ChIP-seq page
(`quick guided-pipeline-file PATH chip`).

**Notices:** the map file names nf-core/chipseq's steps, so its MIT licence
is in the map folder's `NOTICE`, in `notices/nf-core-chipseq-MIT.txt` and
in both programs' notices (`notices/make.sh`), as nf-core/atacseq's.

### Different from nf-core's grey picture

There is no Sandhill drawing of the ChIP-seq map; these differ from the
picture nf-core ships:
- **The lines are the samples and the controls,** not the four aligners
  (the other three are short lines from Trim Galore! to Picard, as on the
  ATAC map).
- **The controls' line ends at MACS3,** after the cross-correlation, which
  sits on both lines; the picture runs every line to the report.
- **Cross-correlation** is nf-core's phantompeakqualtools, named by what
  it measures; it stands at the start of the peaks section, as in the
  picture.
- **Shared regions** is the picture's second Bedtools (the merged peaks);
  its first Bedtools and BedgraphToBigWig are one station, bigWig tracks.
- **One FastQC**: the picture's second FastQC, after trimming, is part of
  Trim Galore!.
- **nf-metro placed the stations** within each section.

### Checks

- **Tests (the daemon):** the map file and the step list are the pin's (88
  steps), every one has a place, every rule of the table and every step a
  station needs is a step of the pin, every stop has steps of the pin; the
  two lines' counts (the controls at the six stations both lines stop at,
  the samples alone at deepTools, MACS3 and HOMER, a control's two files
  one unit); the stations nf-core skips for the sheet (two groups with
  replicates: all three; one group with replicates: no DESeq2; two groups
  of one: Shared regions, no DESeq2; one sample: neither; controls don't
  count as samples); Picard, BWA and Filtering waiting for their last
  step, single-end and paired-end; the antibody's steps being the study's;
  the study rows (Merging the peaks and counting waits for the counts) and
  the rows that leave the page. Four property tests, each also run with
  5,000 cases: for any mix of the two lines' steps a station's count stays
  within its total, its state follows its counts and its popup's rows
  agree; a control is never a unit of deepTools, MACS3 or HOMER unless a
  step there ran for it, and always one where both lines stop; for any
  sheet of one to three groups of one to three samples and one or two
  controls, Shared regions, featureCounts and DESeq2 stop exactly as
  nf-core's rule says in plain words, and the rows with them; each study
  row says what its units' popup rows say. None found a fault.
- **Tests (the app):** the map file is the daemon's, the legend names the
  controls' line, the controls' line runs as far as MACS3; a screen test
  of the popup (the controls where both lines stop, the samples alone at
  MACS3, the study's row at Shared regions, the hover box); the tab fits
  the whole ChIP-seq map at 1,512 and 2,560 points. The RNA-seq and ATAC
  tests still pass.

### The real run on the lab server

- **How:** as phases 1 and 3, in one fresh test folder on the server's data
  disk with a home of its own, driven by the background program's calls;
  the human GENCODE 50 sources and the BWA index copied in from the
  server's reference folder (only read; the copied index's receipt
  resealed for its new place, and the review called it kept) with the
  tools' images there; deleted by its literal path afterwards. Juanjose's
  folders and Sandhill were not touched. **This time the background
  program with the ChIP-seq map was on the server before the run started**
  (22:37:46), so every station was seen from its first state. The run
  was given 12 of the server's 32 cores (Change…), the server being shared
  with another thread's three runs.
- **The data (human):** ENCODE's CTCF ChIP-seq in K562 (ENCSR000AKO) and
  GM12878 (ENCSR000AKB), the Broad Institute's, two replicates each, with
  each cell line's input DNA (ENCSR000AKY, ENCSR000AKJ); single-end, 36 to
  51 bases; the first 6 million reads of each file, streamed; K562's input
  is one replicate sequenced as two files (ENCFF994FIB, ENCFF283HQV, 3
  million reads each), so Picard joins a library's files. Two groups with
  replicates and one antibody: every station of the samples' line stops.
  Sandhill guessed every sample's group, antibody, control and the target
  (a transcription factor) from the file names.
- **Times:** started at 22:37:46. FastQC was over before the watcher's
  summary worked; Trim Galore! was seen working (5 of 6), then BWA
  (22:47, one library at a time, "BWA 3/6" while the others were sorted),
  Picard (22:56, K562's input joining its two files), Filtering and Picard
  metrics (22:59), bigWig tracks and Cross-correlation, the controls' last
  stop (23:03).
- **A failure first, not the map's:** at 23:00 the server couldn't fetch
  MACS3's tool image ("conveyor failed to get: unexpected end of JSON
  input", a passing fault at Seqera's registry). The page said "couldn't
  fetch the image for MACS3" with Try Again; the map stopped at Filtering
  3 of 6, its popup three done, one stopped mid-step, two never started.
  No station was marked failed: no MACS3 step had run. **Try Again** at
  23:02:44: the stations came back reused and Filtering went on.
- **Stopped at 23:05:55,** with MACS3 working (0 of 4) and
  Cross-correlation 5 of 6; the stopped map said MACS3 2 of 4, its popup two done and two
  "stopped". **Continue Finding Peaks at 23:06:53**, which reused 158
  finished steps. **Done at 23:52** (45m 18s by Sandhill's count from the
  continue): 24,158 to 39,766 CTCF peaks a sample against its control,
  47,992 merged peaks. The two HOMER steps took 11 to 15 minutes each
  (parsing GENCODE's gene file on one core, about 10 GB of memory each),
  and the shared regions' own HOMER annotation 15 more; with 12 cores,
  two HOMER steps held all of them, so deepTools' fingerprints waited
  until the end.
- **Watched from start to end:** the state every 30 seconds, the whole
  state every ten minutes, and the popups' rows asked of the real run while
  it worked, when it failed, when it was stopped and when it had finished.
  The study rows agreed with the map throughout: Merging the peaks and
  counting running while Shared regions worked, Comparing the samples done
  with DESeq2.
- **Checked against the pipeline's steps:** all 45 steps the run ran have
  a place, none at a station the run passes
  (`tests/fixtures/pipeline/nf-core-chipseq-2.2.0dev-default-run.txt`, with
  a test). nf-metro's own `check-mapping --processes` against them: the
  only patterns matching nothing are the other aligners, Preseq,
  deepTools' profile and heatmap (off in Sandhill's settings) and the
  paired-end orphans step; the 27 steps nf-metro can't place alone are
  the statistics, indexing and sorting, the helpers and reference
  preparation, all of which Sandhill's table places. Nextflow's preview
  graph was not used this time (phase 3 found it names steps without
  their subworkflow).

**What the real run found, fixed with a test each:**
1. **The study's plots at MACS3 and HOMER never counted as done.** At the
   end the map said MultiQC and the report done while Making the report
   said waiting, and the popups' study rows at MACS3 and HOMER said
   waiting with no time or log, though Nextflow had finished both plots.
   A unit is done at a station once one of the station's own steps has
   finished; the study's plot at a station of samples is a helper there,
   with none, so it never was. It is now done once its steps have
   finished. Bulk ATAC-seq's rows shared the rule and the fault (phase 3's
   rows came after its real run). An example test for each peaks map and
   a property test that, once every step has finished, those rows and
   Making the report read done. With the fix switched off the property
   test fails, its shrunk counterexample one finished, untagged step at
   MACS3 (FRiP's) whose study row read waiting; that case has its own
   example test, and proptest's record of it is kept. The fixed program, swapped onto the
   server after the run, said Making the report done.
2. **Long sample names looked the same in the popup.** "GM12878_CTCF_rep1"
   and "…_rep2" were both cut to "GM12878_CTC…"; the popup now cuts a name
   in the middle ("GM128…F_rep1").

Also seen, not changed:
- **Just after Continue (and Try Again) the map is all waiting** for 15 to
  40 seconds, until Nextflow reports the steps it reuses; then they light
  up as reused. Continue has always started the run's record afresh.
- **The page's own table cuts the same names at their end**
  ("GM12878_CTCF…"), as the popup did; that table is the ChIP-seq page's.

### Pictures

In [`ui/metro-map/phase-4/`](ui/metro-map/phase-4/), taken by the check aid
with the final build from the real run's states and popup rows, on a
made-up ChIP-seq page around them (its header says "8 samples" and the
failure "This Mac", the made-up analysis's): `page-running-early`
(Light; BWA 3 of 6), `page-running-picard`, `page-running-late`,
`page-hover` (Cross-correlation), `page-popup-crosscorrelation` (the
controls), `page-popup-macs3` and `page-popup-shared-regions` (Light),
`failed` (Light), `stopped` and `stopped-popup-macs3`, `continued`,
`tab-1512`, `tab-popup-1512` (Light), `tab-2560`, `tab-popup-2560`,
`finished-page` (Show the Map; cut to the page's top), `finished-tab-popup`
(HOMER, with the study's plot done) and `finished-tab-popup-shared`
(Light), Light and Dark unless said; the work folder's path on the server
is covered on `failed` and `stopped`. `nf-metro-layout-light` is nf-metro's
own drawing of the map source, with nf-metro's styles.

### Two follow-ups from the real run (2026-12-10)

Asked for after the report (the map's code only; the ChIP-seq page's own
table and finished page are the CUT&RUN thread's words):
- **A failure naming a step that never started turns its station red.**
  The first attempt's failure (MACS3's image couldn't be fetched) named
  MACS3_CALLPEAK, but no MACS3 step ever started, so the map marked
  nothing. Now one rule (`map::failed_steps`) puts such a failure on the
  step's station, for the failure's sample or, when it names none, for
  every unit the station serves (the image is missing for all of them),
  and the map, its popups and the study rows read it alike: MACS3 failed
  for the four samples, their popup rows Failed with no time or log; on
  Bulk ATAC-seq, Comparing the samples fails with the groups' MACS3; a
  step of a study station (MultiQC) fails the study. A step that ran shows
  its own state. Tests: the example (with and without a sample, a step
  that ran, a study station), Bulk ATAC-seq's row, and a property test
  that for any mix of steps and failures a station is failed exactly when
  its popup has failed rows, for the same units, and a failure naming a
  step no task ran turns that station red. With the rule switched off the
  three fail.
- **After Continue (and Try Again) the map keeps its last known states.**
  Continue starts the run's record afresh, so for 15 to 40 seconds the
  map was all waiting until Nextflow reported the steps it reused. The
  record now keeps the earlier attempts' finished steps aside (`before`),
  and the map reads them for a unit, at a station that still serves it,
  until Nextflow reports anything for that unit in this attempt; a unit
  stopped mid-step waits, as it runs again. Tests: a progress file with a
  stop and a Continue (the last known count "1 of 6" before anything is
  reported, then reused and running as Nextflow says; a new start forgets
  them), a group's track not kept after Continue without the groups'
  tracks, and a property test that the kept steps never change a unit
  this attempt has reported. With the change switched off the example
  fails. The page's sample rows still start from waiting, as before.

## Phase 5, 2026-12-11: CUT&RUN and CUT&Tag

**Status: built and checked on a real run.** Juanjose said to start on
2026-12-11 (Q1243), once the CUT&RUN and CUT&Tag Guide was built through
its phase 4. The CUT&RUN and CUT&Tag run page and the tab have a map of
nf-core/cutandrun, with the hover box and the popup as for the other maps,
and the page's study rows read it.

### What was built

**Sandhill's own map** (`tools/metro-map/nf-core-cutandrun/`):
nf-core/cutandrun ships only a flow picture drawn by hand
(`docs/images/cutandrun-flow-diagram-v3.0.png`, no step names a program can
read), so `metro_map.mmd` was written for it from the pinned commit's steps
(3.3.0dev, `4dbdddb2`), in that picture's order: six sections
(Pre-processing, Alignment and filtering, Duplicates, Tracks along the top;
Peaks and merged peaks under the right two; Report to their left). Two
lines: each sample's (green) and each control's (IgG or input DNA, blue).
nf-metro 2.1.0 laid it out from its published container in the server's
test folder, `validate` and `render --validate` passing (the same two notes
as ChIP-seq's: gaps widened by a few points). One name had to change:
nf-metro wraps "Correlation and PCA" onto two lines, which the converter
can't carry, so the station is "Correlation". `convert.py` made
`crates/daemon/assets/quick/metro/nf-core-cutandrun.json` (22 stations, 35
stretches, 6 sections); all 110 of the pin's steps have a place, each
checked against the station written out for it by hand in the test (the
same tool names, `AWK`, `SAMTOOLS_SORT`, `PICARD_MARKDUPLICATES`, run in
many of its subworkflows).

**One map for CUT&RUN and CUT&Tag.** nf-core/cutandrun has no switch between
the two methods, and Sandhill's settings for it (`files::cut_params`) don't
read the method: the steps are the same. So the map is the same, and what
differs is said in its legend line, which names the method: "nf-core/
cutandrun 3.3.0dev · CUT&Tag · Bowtie2 and SEACR · IgG in blue" (the map
carries the method, `PipelineMap::method`).

**What the run's sheet and settings decide** (the daemon's table, `when`):
- **SEACR or MACS2.** SEACR against IgG, or each sample's strongest 5%
  without a control; MACS2 against input DNA (Q1229). Both are stations on
  the samples' line; the run stops at one and passes the other, and the
  controls' line runs to the one it stops at. The legend says which, and
  what the blue line's controls are ("IgG in blue", "input DNA in blue", "no
  control").
- **Spike-in**, a stop on both lines only when *E. coli* is named: every
  library is aligned to it too (`BOWTIE2_SPIKEIN_ALIGN`), and the tracks are
  scaled by it.
- **Remove duplicates**, the controls' alone: nf-core removes duplicates
  from the controls only (`dedup_target_reads: false`), so the samples'
  line passes it. Picard marks every library's before.
- **Correlation**, once for every library, controls counted, when there are
  two or more (deepTools' `multiBamSummary`, correlation and PCA run only
  then); **Merged peaks**, when two samples or more have peaks; **cat
  FASTQ**, for the libraries in more than one lane.

**Passed for Sandhill's settings:** the heat maps (Q1205), and FastQC: at the
pin, FastQC runs as a step of its own only when the reads aren't trimmed,
and Trim Galore! runs it before and after trimming (found by the real run,
below); Trim Galore!'s line says so.
**Preseq** runs on both lines, as nf-core's default; nf-core lets it fail
(it can on a small library) and carries on, so a failure shows red at Preseq
alone, and its line says so.

**The reads' mark.** nf-core/cutandrun checks its sample sheet with its
plugin before Nextflow starts any step, so no step lights the FASTQ mark:
it is done once a step has started (a new rule in the table, `start`).

**The study rows read the map,** as the other peaks maps': Merging the peaks
(Merged peaks and the merged peaks' count), Comparing the samples
(Correlation), Making the report (IGV, MultiQC, and the study's plots at
stations of samples: how the samples' peaks overlap, at Peak checks; every
sample's fragment lengths, at Fragment lengths). Each sample's fragments,
which nf-core takes from its alignment for FRiP as soon as it is ready,
belong to Fragment lengths too (found by the real run, below). Sandhill's own count after
nf-core has no station and keeps its rule. A row none of whose stations
serves a unit leaves the page (Merging the peaks with one sample, Comparing
the samples with one library). The rows' words are the CUT&RUN page's, not
changed.

**The app:** it carries the same map file and picks it by the run's
pipeline; each station has its name and plain line (Remove duplicates
"Removes the copies from each control. The samples keep theirs, as nf-core
advises for these methods."; SEACR "Finds each sample's peaks against its
control, or its strongest regions without one."). The check aid shows a
real state on a made-up CUT&Tag page (`quick guided-pipeline-file PATH
cut`).

**Notices:** the map file names nf-core/cutandrun's steps, so its MIT
licence is in the map folder's `NOTICE`, in
`notices/nf-core-cutandrun-MIT.txt` and in both programs' notices
(`notices/make.sh`).

### Different from nf-core's flow picture

- **The lines are the samples and the controls,** not nf-core's reporting,
  target, spike-in and reference lines.
- **The spike-in is a station on both lines,** passed unless one is named,
  not a line of its own: it is a step of every library.
- **FastQC is one station, passed:** nf-core's picture has FastQC before and
  after Trim Galore!, which runs both itself at the pin.
- **The duplicates are two stations,** Picard's marking for every library
  and the controls' removal.
- **Correlation, Peak checks and Fragment lengths** are nf-core's deepTools
  and peak QC steps, named by what they do; **Merged peaks** is its
  consensus peaks.
- **nf-metro placed the stations** within each section.

### Checks

- **Tests (the daemon):** the map file and the step list are the pin's (110
  steps), and each step lands at the station written out for it by hand in
  the test, not by the table's rules; every rule of the table, every step a
  station needs and every stop has steps of the pin; the real run's 78 steps
  all have a place, none ran at a station the run passes, and every station
  it stops at had one. The two lines' counts (the tutorial's sheet: both lines
  to deepTools, the IgG alone at Remove duplicates, the samples alone at
  SEACR, Peak checks and Fragment lengths, the study's stations once); input
  DNA taking MACS2, the controls' line running past SEACR to it; no control
  (one line, SEACR, nothing to remove); the spike-in a stop only when named,
  its sorting at the spike-in; the stations nf-core skips for the sheet (one
  library, one sample, lanes); each station waiting for the file the next
  reads (the alignment, marked and deduplicated files indexed, the track
  made, the comparison's plots, the merged peaks filtered); the reads' mark;
  an ignored Preseq failure staying at Preseq; a peak finder that never
  started turning red (the rule of 2026-12-10); FastQC passed; the
  fragments at Fragment lengths; the study rows and the rows that leave the
  page. Three property tests, each also run with 5,000 cases: for any mix of
  the two lines' steps, any of three sheets (IgG, input DNA, none) and either
  spike-in, a station's count stays within its total, its state follows its
  counts and its popup's rows agree; for any sheet of one to three groups of
  one to three samples and none, one or two controls of either kind, with or
  without a spike-in, SEACR, MACS2, Spike-in, Remove duplicates,
  Correlation and Merged peaks stop exactly as nf-core's rules say in plain
  words, and the rows with them; each study row says what its units' popup
  rows say. None found a fault. With two of the table's rules broken on
  purpose (the spike-in's sorting rule after Bowtie2's, MACS2's rule
  removed), 7 of the tests failed; with FastQC a stop again, the real run's
  test fails.
- **Tests (the app):** the map file is the daemon's; the legend line names
  the method, the peak finder and the controls ("… · CUT&Tag · Bowtie2 and
  SEACR · IgG in blue", "… · CUT&RUN · Bowtie2 and MACS2 · input DNA in
  blue", "… · Bowtie2 and SEACR · no control"); the controls' line runs as
  far as the peak finder; a screen test of the popup (the IgG alone at
  Remove duplicates, the samples at SEACR, the hover box); the tab fits the
  whole map at 1,512 and 2,560 points; the tab lifts a map clear of its
  legend (below). The RNA-seq, ATAC-seq and ChIP-seq tests still pass.

### The real run on the lab server

- **How:** as phase 4's, in one fresh test folder on the server's data disk
  with a home of its own, driven by the background program's calls; the
  human GENCODE 50 sources copied in from the server's reference folder
  (only read); the server keeps no Bowtie2 index, so the run built one and
  kept it in the test folder; deleted by its literal path afterwards.
  Juanjose's folders and Sandhill were not touched. The background program
  with the map was on the server before the run started (08:02:15), and
  was swapped twice for a fixed one (below), the run going on.
- **The data (human):** the CUT&Tag tutorial's K562 H3K27me3 (SRR12246717,
  SRR11074240) and IgG (SRR11923224, SRR8754611), paired-end 2×25, 2.1 to
  3.0 million read pairs each, 0.41 GB, fetched from ENA (over plain HTTP:
  ENA's HTTPS port didn't answer from the server) and each file checked
  against ENA's MD5. Sandhill guessed the method, the antibody (a wide
  mark), each sample's IgG and the groups from the file names. *E. coli*
  was named, so the spike-in is seen. The run had 16 of the server's 32
  cores, the server otherwise idle.
- **Times:** 21 min 24 s by Sandhill's count, the Bowtie2 index 10 min
  19 s of it. Trim Galore! was done within two minutes, then the index;
  Bowtie2 and the spike-in from 08:13, Filtering, Preseq and Picard by
  08:20, Remove duplicates, the tracks and the fingerprints by 08:21, SEACR,
  Peak checks and Merged peaks by 08:23, MultiQC at 08:23:36.
- **Watched from start to end:** the state every 30 seconds, the whole
  state and eleven stations' popups every ten minutes, and from 08:19 the
  busy stations' popups every minute. The study rows agreed with the map
  throughout (Comparing the samples done with Correlation, Merging the
  peaks working with Merged peaks), and every station but Preseq ended
  done.
- **Preseq failed for one sample** (K27me3 rep 2: "too many defects in the
  approximation", its known failure on a small library). nf-core carried on
  (it is marked to be ignored); the map showed it red at Preseq alone, 3 of
  4 done, its popup row Failed with its Log; no failure was recorded, every
  sample and study row ended done.
- **Checked against the pipeline's steps:** 198 tasks of 78 steps, all with a
  place, none at a station the run passes, every stop with one
  (`tests/fixtures/pipeline/nf-core-cutandrun-3.3.0dev-tutorial-run.txt`,
  with a test). nf-metro's own `check-mapping --processes` against them:
  the 13 patterns matching nothing are exactly the steps this run's
  settings or sheet skip (MACS2, the heat maps, FastQC on its own, joining
  lanes, SEACR without a control, linear duplicates, the track by size,
  FRiP, merging by group); the 58 steps nf-metro can't place alone are the
  sorting, statistics, helpers and reference preparation, all of which
  Sandhill's table places.
- **What the run gave:** Bowtie2 aligned 97.07% and 98.17% of the samples'
  pairs (as in the Guide's phase 3 run of the same files), 84.54% and
  92.58% of the IgG's; 2.48 and 2.24 million usable fragments; SEACR found
  204,983 and 304,875 peaks, merged into 316,286.

**What the real run found, fixed with a test each:**
1. **FastQC waited while Trim Galore! was done.** At the pin FastQC is a step
   of its own only when the reads aren't trimmed; Trim Galore! runs it
   itself. FastQC is now passed, and Trim Galore!'s line says it measures
   the reads' quality before and after. An example test, and the real run's
   test now also checks every stop had a step (it fails with FastQC a stop).
   The fixed program was swapped onto the server at 08:13, the run going on.
2. **Peak checks lit up before any peak was found.** nf-core takes each
   sample's fragments from its alignment as soon as it is ready (for FRiP,
   which it doesn't compute at its defaults); they now belong to Fragment
   lengths. An example test. The pictures of the run's middle are from
   08:19, before those steps started; the fixed program was swapped on after
   the run.
3. **The tab's legend ran into the Report box** at 1,512 points with the
   files shown: this map is wide and short, and the tab centred it with
   room to spare above. The tab now measures its legend and lifts a map as
   far as the room above allows when a section box would run under it; a
   map whose corner is clear keeps its place (ChIP-seq's at 2,560 points,
   tested). A test, which fails with the lift switched off.

Also seen, not changed (not the map's):
- **With *E. coli* named, SEACR found 36 and 171 times the peaks** of the
  Guide's phase 3 run of the same files by their own size (5,713 and
  1,779): the samples carry few *E. coli* reads (nf-core's scale factors
  44.6 and 21.1, against 0.13 for each IgG), so their tracks are scaled far
  above their IgG's. Read quality's warning under 1,000 spike-in reads
  (phase 3) is for this; the CUT&RUN Guide's thread may want to see it.
- **The setup line "The tools' images" read waiting** once the run had
  finished (14 of 24 during it): the images of steps that never run are
  never fetched.
- **A popup's sentence counts done steps only:** Preseq's says "3 of 4
  done", its failed row below it.

### Pictures

In [`ui/metro-map/phase-5/`](ui/metro-map/phase-5/), taken by the check aid
with the final build from the real run's states and popup rows (08:19:48,
Picard working and Preseq red; and the finished run), on a made-up CUT&Tag
page around them (its header says "8 samples and 0 controls", the made-up
analysis's): `page-running` (Light, Dark), `page-hover-spikein`,
`page-popup-preseq`, `tab-1512` (Light, Dark), `tab-popup-spikein-1512`,
`finished-page` (Light, Dark; cut to the page's top, as the rest names the
test folder), `finished-tab-1512-dark`, `finished-tab-popup-dedup-dark`,
`finished-tab-popup-seacr-light`, `tab-2560` (Light, Dark; the finished
run), `tab-popup-correlation-2560-light`, Light unless said. A popup and the
hover box are windows of their own since nsh 0.9; each is laid over the
window's picture where it stood on screen. `nf-metro-layout-light` is
nf-metro's own drawing of the map source.

### Juanjose's answer (2026-12-11, Q1253)

When Preseq fails for a sample, the map keeps it red on the finished run
(answer A), since nf-core lets Preseq fail on a small library and carries
on. Its popup already says so under its name: "Estimates how many new
fragments deeper sequencing would find. It can fail on a small library;
nf-core carries on without it.", with the failed sample's row and its Log
below. Nothing else changed. The other choice, a mark of its own for the
failures nf-core ignores, was not taken.

## The empty space, 2026-12-13 (drawn and asked, not built)

Juanjose, on the CUT&Tag tab's picture from phase 5: "地铁图有大量空白，能否优化"
(the metro map has a lot of empty space; can it be improved?). This step
measures where the space comes from on every map, in the run page and in
the Pipeline map tab at 1,512 and 2,560 points, and draws four ways of
giving it back. Nothing is built until he answers Q1308–Q1312.

### How it was measured

Today's app (local main of 2026-12-13, with the still ring of
`static-running-mark-plan.md`) was pictured on a temporary home at both
widths, Files shown and the right column shut, with each map's run: the
check aid's made-up Bulk RNA-seq run, its quick count, and the saved states
of the real ATAC-seq, ChIP-seq and CUT&Tag runs of phases 3 to 5. The
rooms were read off those pictures: the page's column is 954 points wide at
1,512 and 1,792 at 2,560; the tab's map area is 1,210 points wide at 1,512
and 2,048 at 2,560, 460 to 526 and 840 to 921 points tall (the rows under it
take the rest). The rest is worked out from the map files and the app's own
rules (`metro.rs` `fit` and `crop`, `pipeline_map.rs` `frame_in`), drawn by
`docs/design/ui/metro-map/space/build.py`, whose drawing of today's tab
matches the app's picture. One measure for every map and option: the share
of the room that stations and names cover, and the gaps in points.

### Today

| | Page 1,512 | Page 2,560 | Tab 1,512 | Tab 2,560 |
|---|---|---|---|---|
| Bulk RNA-seq | 954 wide, 0.48 pt per unit | 1,100 wide, 692 empty to its right | 0.61, 62 free down | 1.04, 163 free down |
| Bulk ATAC-seq | 954, 0.74 | 1,100, 692 empty | 0.94, 71 down | 1.60, 147 down |
| ChIP-seq | 954, 0.87 | 1,090, 702 empty | 1.00, 140 free across | 1.86, 51 across |
| CUT&RUN, CUT&Tag | 954, 0.76 | 1,100, 692 empty | 0.97, 188 down | 1.64, 365 down |
| The quick count | 640, 314 empty | 640, 1,152 empty | (no tab) | (no tab) |

Stations and names cover 5 to 10% of the map's box on the page, and 2 to 6%
of the tab's area (1.7% for CUT&Tag at 2,560). Inside the maps, the section
boxes cover 40 to 49% of the drawn part and the stations and names 42 to
57% of the boxes.

### Where the space comes from

- **nf-metro's boxes.** Each box is its stations and names plus 50 units
  of padding on every side (`SECTION_X_PADDING`, `SECTION_Y_PADDING`, fixed
  in nf-metro 2.1.0, not settings): margins of 10 to 75 units round the
  names, 205 in CUT&Tag's peaks box where its line turns down.
- **nf-metro's gaps.** 50 units between boxes, 82 between rows; 110 in
  CUT&Tag, where a column is as wide as its widest box (Report, under
  Alignment); 158 and 176 under ChIP-seq's and ATAC-seq's Alignment quality,
  as the row is as tall as its tallest box (Alignment, with its four
  aligners).
- **Sandhill's grids.** The three maps of Sandhill's own put four boxes in
  the first row and two in the second, under the right two (nf-core's
  pictures' order), so the second row's left half is empty.
- **Sandhill's fit.** The page draws a map at most 1,100 points wide and one
  point per unit, so at 2,560 points 39% of the column is empty (64% for the
  quick count, always 640 points). The crop keeps 32 units above the boxes
  for a 12-point title (19 to 40 points).
- **The tab's layout.** The map is fitted whole and set in the middle of its
  area; a wide map (CUT&Tag is 3.84 times as wide as tall) leaves the rest
  above and below it, 217 and 196 points at 2,560. The legend sits in the
  area's bottom-left corner, under that space.

### What was tried

nf-metro 2.1.0 was run from its container in a fresh folder on the lab
server (deleted afterwards, 981 MB), on copies of the four sources;
today's layout comes out the same, point for point. Sizes are in the map's
units, against today's:
- **A. nf-metro's gaps set to 16** (`--section-x-gap 16 --section-y-gap 16`):
  nf-metro widens them again to 44–60 across and 82 between rows to fit its
  lines' curves. CUT&Tag 97% of today's area, ATAC-seq 99%, ChIP-seq 100%;
  Bulk RNA-seq 90% (654 to 586 units tall). Not worth it.
- **B. Three boxes in each row**, laid out by nf-metro (the third box turns
  down, Tracks heads the second row right to left, then the peaks and the
  report): CUT&Tag 82%, ChIP-seq 94%, ATAC-seq 81%. The second row's empty
  half goes. ATAC-seq's first try broke nf-metro's routing; entering Tracks
  from the right works. The route keeps nf-core's order.
- **C. Packed by Sandhill**: each box drawn round its stations, names and
  bends with 14 units of margin, boxes 24 units apart and rows 30, the lines
  between boxes drawn again with rounded corners, made from nf-metro's
  layout the way the converter would: CUT&Tag 53%, ChIP-seq 63%, ATAC-seq
  69%; with B, 45%, 57% and 59%. Every name still fits at 1,512 points.
- **D. Fit and layout**: on the page, the map fills the column, at most 2
  points per unit and 560 points tall, its names and titles growing from 12
  to 16 points with it, 22 points above the boxes for the titles; the quick
  count's line across the column; in the tab, the map across the top at
  most 2 points per unit, its legend's line under it and the rows under
  that. The rows keep today's room (at most 42% of the tab, scrolling
  inside it) and the map fits what is left, by its width or, when that is
  tighter, its height: at 1,512 points ChIP-seq's map, with its 12 rows, is
  drawn at 1.18 points per unit (1.37 by its width) and reaches the tab's
  bottom; Bulk RNA-seq's rows scroll, as today. With B and C, at 2,560
  points the page's empty right goes from 692 points to 0 for CUT&Tag, 350
  for ATAC-seq, 358 for ChIP-seq and 96 for Bulk RNA-seq (the 560-point
  height stops them); in the tab the blank above the map goes from 217
  points to 12, and what is left is at the bottom, under the rows: 0 to 164
  points at 1,512, 116 to 421 at 2,560 (CUT&Tag the most). A map filling
  the tab's height can't be had at these sizes: packed CUT&Tag is about 4.8
  times as wide as tall and the tab's room for it about 2.3, so its width
  stops it first, and a taller fit would cut its sides, which + already
  does. A tab with the rows beside the map was drawn too: it leaves 634 to
  749 points blank under both.

### What each costs

- **B**: three grid changes in Sandhill's `.mmd` files, nf-metro on the
  server once, the converter, the pictures. A few hours.
- **C**: a packing step after the converter (about 250 lines of Python, run
  by the developer when a pin moves, never by Sandhill), with checks that
  every line still starts and ends at its stations and that no box covers
  another; the three map files again; the app's tests that name places on
  the map (the tab's fit, the lift, the stations' hit areas). Half a day.
  The daemon's tables don't change: they name stations, not places.
- **D**: the app only. `metro.rs`: the page's fit, the names' size with the
  scale, the margins in points, the quick count's line from the column's
  width. `pipeline_map.rs`: the map at the top fitted to the width, its
  legend line with each state's meaning on hover, the rows under it; the
  lift is no longer needed. Tests at both widths and the pictures. A day.
- **Bulk RNA-seq laid out again** (Q1309 B): nf-core's own source through
  nf-metro with gaps of 16, 10% smaller. Small, but the map is then no
  longer nf-core's own drawing (Q1091), and its NOTICE says so.

### Recommendation

B and C for the three maps of Sandhill's own, D everywhere, and Bulk
RNA-seq kept as nf-core drew it (only D's fit and margins). The map
shrinks to about half its area, every name stays, the page's column and the
tab's width are used, and the blank that is left is at the end, under the
rows. About a day and a half.

### Questions for Juanjose

- **Q1308. Sandhill's three maps (ATAC-seq, ChIP-seq, CUT&RUN).** A: packed
  by Sandhill with three boxes in each row (recommended). B: packed, four
  and two as now. C: three in each row by nf-metro only. D: as they are.
- **Q1309. Bulk RNA-seq's map.** A: as nf-core drew it; only the fit and
  margins change (recommended). B: laid out again by nf-metro with gaps of
  16 (10% smaller, no longer nf-core's own drawing). C: packed by Sandhill
  too (not drawn: its lines between boxes pass round other boxes, so the
  packing step would need to route them; about half a day more).
- **Q1310. The Pipeline map tab.** A: the map across the top, its names 12
  to 16 points, its legend's line under it (each state's meaning on hover),
  the rows under that with today's room, the map smaller when they are
  long (recommended). B: the map at the top, the legend and
  the rows beside it at wide windows. C: as now.
- **Q1311. The run page at a wide window.** A: the map fills the column, at
  most 2 points per unit and 560 points tall, its names growing to 16
  points (recommended). B: at most 1,100 points wide, as now (only the
  margins change).
- **Q1312. The quick count's small map.** A: its line across the column, at
  most 1,100 points (recommended). B: 640 points, as now.

### Also seen, not changed

- **The tab's bar runs past the window at 1,512 points** with CUT&Tag's
  long line: "+" is cut and Fit is off the edge.
- On the page at 1,512 points Bulk RNA-seq's map is drawn at 0.48 points per
  unit, and names that would cover others are left out (tximport, Qualimap
  and DESeq2 PCA in the check aid's run); none of the options changes that
  map's layout.

### Drawings

In [`ui/metro-map/space/`](ui/metro-map/space/), light and dark, at their
real size, made by its `build.py` (with `--measure`, the numbers above):
`today-tab-2560` and `today-tab-1512` (today, drawn), `a-gaps`, `b-three`,
`c-packed`, `d-page-2560`, `d-quick`, `d-tab-2560`, `d-tab-2560-side`,
`d-tab-2560-alone` (D with today's map), `d-tab-1512`, `d-tab-1512-chip`
(the longest rows), `rna-page`, `q1308-…` to `q1312-…` (one for each
answer; Q1308's all with D's fit, so only the map's layout differs) and
`all-1512` (every map with the recommendation). `maps/` holds nf-metro's
layouts (three in each row, and its tighter gaps) with their sources;
`runs/` the runs' states.

### Juanjose's answers (2026-12-13, Q1308–Q1312)

Every recommendation:
1. (Q1308) **A:** Sandhill's three maps (Bulk ATAC-seq, ChIP-seq,
   CUT&RUN and CUT&Tag) are laid out by nf-metro with three boxes in each
   row and then packed: each box drawn round its stations, names and bends,
   the boxes closer, the lines between them drawn again (B and C).
2. (Q1309) **A:** Bulk RNA-seq's map stays as nf-core drew it; only the fit
   and the margins change.
3. (Q1310) **A:** in the Pipeline map tab the map runs across the top, its
   names growing with it from 12 to 16 points, its legend's line under it
   with each state's meaning on hover, and the rows under that with
   today's room (at most 42% of the tab); the map is smaller when the rows
   are long.
4. (Q1311) **A:** on the run page the map fills the column, at most 2
   points per unit and 560 points tall, its names growing to 16 points.
5. (Q1312) **A:** the quick count's small map runs its line across the
   column, at most 1,100 points.

Asked with them: the tab's bar keeps − + and Fit in view at every width,
its long status line giving way instead (found at 1,512 points).

### Built (2026-12-13)

As drawn and answered, in the converter and the app:
- **The three maps of Sandhill's own** put three boxes in each row
  (`tools/metro-map/nf-core-*/metro_map.mmd`), laid out again by nf-metro
  2.1.0 from its container in a fresh folder on the lab server (deleted
  afterwards, 980 MB), converted, then packed by the new
  `tools/metro-map/pack.py`: each box round its stations, names and bends,
  the boxes 24 units apart and the rows 30, the lines between boxes drawn
  again. A line nf-metro routes through a box with no stop of its own
  (ATAC-seq's groups through Alignment quality) keeps its path there; the
  packer's first try dropped it, and its own check (no line crosses a box
  it doesn't pass through) stopped it. The drawn part is 59% of before for
  ATAC-seq, 57% for ChIP-seq and 45% for CUT&RUN. Every station keeps its
  name, section, steps and lines, and every stretch its two ends (checked
  against the files before), so the daemon's tables and what a run reports
  don't change: no real run was needed.
- **The page** (`metro.rs`): the map's crop is its boxes and every line,
  with 8 points at the sides and under it and room for the titles above
  (`map_top`); the map fills the column, at most 2 points per unit and 560
  points tall (`fit`, the height found by halving as the titles' room grows
  with the names); names and box titles are `look::small()` times
  `text_scale`, from 1 at one point per unit to 4/3. The quick count's
  small map is laid out across 1,100 points at one point per unit and, in
  a narrower column, spread across it at full size (`MapData::spread`: only
  its places across follow the room, the frame's `sx`), as drawn.
- **The tab** (`pipeline_map.rs`): the map's area is as tall as the map at
  Fit (at most 2 points per unit, or the room left by the rows and the
  legend line when that is tighter, never under 120 points), its corner the
  area's; the legend's line (each state's meaning on hover) and the rows
  (at most 42% of the tab) follow. Zoom keeps the map's place under the
  pointer (`unit_at`). The corner legend and the lift of phase 5 are gone.
- **The bar**: the route and the top line shrink and end in "…"; − + and
  Fit never do.

Different from the drawings:
- **CUT&RUN's narrowest page**: under 720 points of room (640 for the
  others) the page shows "The map needs a wider window to be read here."
  At 640 its scale is 0.68 and "Correlation" met "bigWig tracks", so one
  was left out; at 720 (0.75) every name fits. Before, at 640 the old map
  was at 0.50 and left names out too. Juanjose kept the 720-point line
  (2026-12-13, Q1331, answer A) rather than 640 with a name left out.
- **The window's default layout** (the right column open) leaves the page
  a column of about 732 points at 1,512: CUT&RUN's map is drawn there at
  0.77 with every name, just above its 720. The pictures were taken with
  the right column shut, as in phases 1 to 5, and one with it open.

Checks:
- New app tests: the page's fill rule for every map at 640, 954, 1,792 and
  3,000 points of room; the quick count's width; the names' size; every
  station name drawn on the three packed maps on the page at their
  narrowest, at 1,512 and 2,560 and in the tab at both widths (and Bulk
  RNA-seq's at 2,560), read from what the map draws; the quick count's map
  spread at full size at 360, 732, 954 and 1,792 points; the tab's map at the
  top with its legend and the rows under it at both widths; long rows
  keeping their room with the map fitted to what is left; − + and Fit
  inside the bar at 1,512, 900 and 700 points; zoom about a point; the
  legend's meanings on hover. The tab's old tests changed where they named
  the corner legend or the lift.
- The full runs: the workspace 1,540 passed, 14 ignored, format and lint
  clean; the app (with the test daemon) 1,292 passed, 1 ignored and 3
  failed, none the map's: two Console and editor kernel-menu tests need a
  test Python this Mac doesn't have (they fail the same on the code before
  this change), and the linked data file's save timed out under the full
  run's load (it passes alone, before and after this change).
- `pack.py` checks itself on every map it writes; the three maps pass.
- Bulk RNA-seq's map, as nf-core drew it (Q1309), still leaves out the names
  that would cover others on the page at 1,512 points and in the tab at
  1,512 (tximport, Qualimap, DESeq2 PCA and others), as before.

Pictures: before and after of each map on the run page and in the tab at
1,512 and 2,560 points, light and dark, taken by the check aid's
shot-views on a temporary home (the screen was not locked), with the
popups and the hover box at the new sizes laid over the window where they
stood. A compact set is in [`ui/metro-map/space/built/`](ui/metro-map/space/built/).

### The tab's bar when it is crowded (Juanjose, 2026-12-14)

At a window 1,512 points wide (the right column open) the Pipeline map
tab's bar cut the run's line, "0 of 4 samples done · 26m 39s since you
contin…", so its time was the part lost, while the pipeline's route still
showed. The rule now: when the bar is crowded, the pipeline and its route
give way first, the route before the name, each cut at its end with "…"
(the legend's line under the map says them again); the run's line, with
its time, and − + and Fit stay whole. Only a bar with room for nothing
else (near the middle column's narrowest, 360 points) cuts the run's line,
and − + and Fit stay in view even then. With room nothing changes.

Built in `pipeline_map.rs`: the name and the route in one group that
shrinks, the name kept whole while any of the route shows; the run's line
(with the spinner) in a group that does not shrink but is never wider than
the room left of −; − + and Fit as before. Checked by
`a_crowded_bar_shortens_the_pipeline_first_and_keeps_the_run_time_whole`
(CUT&Tag's long line, the tab from 2,560 down to 380 points: while any of
the pipeline's words shows the run's line is at its full width, the name is
whole while any of the route shows, − + and Fit inside the bar, the run's
line never under −; it fails with the old shrinking, "cut to 333 of 532 at
1000"). Pictures on ENCODE's HepG2 and K562 ATAC-seq run (human), at 1,512
points in light and dark and a window of 2,560, before and after, in
[`ui/metro-map/bar/built.html`](ui/metro-map/bar/built.html).
