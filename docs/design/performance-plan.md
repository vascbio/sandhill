# Making Sandhill faster: the measurements and a plan

Status: written on 2026-12-11 for Juanjose's request to make Sandhill
100 times faster. He chose to measure everything first (Q1257). Nothing
in the product was changed for the plan itself. Juanjose answered
Q1260–Q1265 on 2026-12-12 (the answers are under each question at the
end): phase 0 and then phase 1 are built first; phases 2 to 4 wait.
Phase 2 was chosen next (Q1278) and built by 2026-12-13, and its one
question answered the same day (Q1279: the alignments' first ask stays
at 36 GB). Phases 3 and 4 were both chosen (Q1281) and built on
2026-12-13, but for two things that change what Juanjose sees, which
were asked and turned down the same day (Q1282: the kernel stays as it
is, started by the first Run; Q1283: each figure is still drawn for the
Console and again for its file). The last of the plan, the frame-rate
check on an unlocked screen, was done on the evening of 2026-12-13 at
the time Juanjose named (Q1265): the Signal tab drags eight tracks at
59.4 to 59.8 frames a second and the cell map zooms 2 million cells at
58.7 to 59.4, and the metro map's moving dots are gone (Q1295). See
"Measured: the frame rates on an unlocked screen" below.

The same plan as a page for Juanjose, in Chinese, with the chart of the
measurements and the questions:
`docs/design/ui/performance/measurements-page.html`.

## The short answer

Sandhill as a whole cannot become 100 times faster, and the measurements
say why: most of what Juanjose waits for is either already close to as
fast as a Mac can show it (starting, opening a project, tables, the
Console answer in 2–3 ms) or is other people's science running at its
own speed (aligning reads, DESeq2's fit).

A few places are far slower than they need to be, and those are worth
the work:

| Where | Today | Reachable | Times faster |
|---|---|---|---|
| Everything else waits while a long step runs and a new window connects | 296.6 s | under 0.05 s | over 1,000 |
| Single-cell Quality check, 16 samples (Kang 2018) | 6 min 14 s | 40–75 s | 5–9 |
| Single-cell Quality check, one sample (PBMC3k) | 63.5 s | 10–15 s | 4–6 |
| Each small request of a Guide or of Explore a Table | 100 ms | 10–15 ms | 7–10 |
| A long output drawn (39,000 lines) | 0.32 s stall, +83 MB | 0.03 s, +30 MB | about 10 |
| The quick count's adding up of genes | 71 s | under 10 s | 7 or more |
| Server pipeline runs | 3–11 hours | 1.3–1.6 times shorter | 1.3–1.6 |
| The first run in a new Python session | 1.7 s | 0.3 s | 5 |

So the honest goal is not one number. It is to remove each measured
wait in the order Juanjose feels it, with a measured gate for each.

## How the numbers were measured

- The Mac: an M1 Ultra with 20 cores and 64 GB, macOS 27.2.1.
- The program: a release build (`cargo build --release`) of commit
  `bc8b5501`, the app and sandhilld. No Mac app bundle was made.
- Every run used a throwaway home folder with its own test sandhilld.
  The installed Sandhill and its own folder were never used.
- Data: human only. GSE52778 (airway smooth muscle cells, 39,376 genes,
  8 samples: dexamethasone against untreated), 10x's PBMC3k (2,700
  cells) and Kang 2018 (GSE96583, 16 samples, 24,679 cells).
- The scripts are in `tools/perf/` (its README says how to run each).
  They talk to the test sandhilld the way the app does, or start the
  release app and record every message between it and sandhilld.
- Each number was repeated (the count is given). Where a number is one
  run only, it says so.
- The lab server's numbers are the ones already written in the plans
  under `docs/design/`. The only new thing run there was a 2 GB write
  and read on its data disk, three times, in a fresh folder that was
  deleted afterwards.
- The Mac's screen was locked during the session. macOS then draws
  windows about 17 times a second whatever the program does, so frame
  rates could not be measured again; the plans' own measurements stand
  in, and Q1265 asks for a time to repeat them (repeated on 2026-12-13,
  "Measured: the frame rates on an unlocked screen").

One mistake to own: my first timing script read sandhilld's answers one
byte at a time and made 100,000 printed lines look 4.5 s slow. A profile
showed sandhilld idle, the script was fixed, and the real figure is 0.5 s.
Every number below was taken after that fix.

## The measurements, ranked by what Juanjose would feel most

### 1. Pipeline runs on the lab server: hours

From the plans (Nextflow's own trace for each run):

| Run | Data | Time |
|---|---|---|
| ChIP-seq, LNCaP androgen receptor | 4 samples + 4 inputs, 25.3 GB | 11 h 22 min |
| ChIP-seq, ENCODE H3K27me3 | 5 samples + 4 controls, 11.5 GB | 4 h 52 min (before the profiles were turned off) |
| ATAC-seq, ENCODE GM12878 and K562 | 4 samples, 18.6 GB | 4 h 12 min (3 h 34 min without the index) |
| CUT&RUN, K562 CTCF | 3 samples + 3 IgG, 3.29 GB | 4 h 10 min (before the heat maps were turned off) |
| CUT&RUN, LNCaP androgen receptor | 4 samples + 4 inputs | 2 h 42 min to 2 h 56 min |
| ChIP-seq, GM12878 H3K27me3 again | 2.8 GB, profiles off | 41 min |
| CUT&Tag, H3K27me3 | 0.41 GB, heat maps off | 21 min 24 s (10 min 19 s of it the index) |
| Indexes, once per genome | human | BWA 38 min, STAR 39 min, Salmon 22 min, Bowtie2 10 min |

No full-size Bulk RNA-seq run and no quick count on the server has been
timed yet.

What dominates:

- **The drawing steps Sandhill never shows.** deepTools' profiles and
  heat maps took about two of CTCF's three hours. This is already
  fixed: ChIP-seq skips the profiles (Q1107) and CUT&RUN the heat maps
  (Q1205). ATAC-seq still runs its profile matrix (13 minutes a
  sample, 16 GB).
- **One alignment at a time.** nf-core's aligner step asks for 12
  processors. Sandhill gives a run at most 16 of the server's 32, so
  only one alignment fits at once: LNCaP's ran one sample at a time, 32
  to 48 minutes each, about 5 hours in all. In the ATAC-seq run the
  steps' own times add up to about 6.8 hours inside 4.2 hours of clock,
  so on average fewer than two steps were running.
- **HOMER's annotation**: 9 minutes on one processor, each time, ten
  times in the ATAC-seq run.
- **The data disk is a spinning disk.** Measured on 2026-12-11: 131, 135
  and 140 MB/s writing and 143, 146 and 152 MB/s reading (2 GB, three
  times). A run's work folder is 56 to 461 GB. The server's other disk
  is a solid-state one with 1.7 TB free. How much of a run's time is
  disk is not known: no trace with the disk's share exists.

What is realistic: 1.3 to 1.6 times shorter runs, from letting two
alignments run side by side (30 of the 32 processors), skipping
ATAC-seq's profile matrix, and, if a trial shows it helps, keeping
Nextflow's work folder on the fast disk. Not 100 times: aligning 75
million read pairs is arithmetic that takes the processors it takes.
The 100-fold route for RNA-seq already exists and is the quick count
(Salmon: 1 million pairs in 32–45 s on This Mac).

### 2. The single-cell Quality check on This Mac: one to six minutes

Measured through sandhilld, with the requests the Guide sends (one run
each; PBMC3k's Quality check twice, 63.5 and 63.4 s):

| Step | PBMC3k, 1 sample, 2,700 cells | Kang 2018, 16 samples, 24,679 cells |
|---|---|---|
| Your samples (reading) | 3.2 s | 7.0 s |
| Quality check | 63.5 s | 373.7 s (6 min 14 s) |
| Clusters | 8.6 s and 9.0 s | 76.7 s and 73.3 s |

Kang's Quality check is 62% of the way to the 10-minute limit after
which Sandhill gives a step up.

What dominates (R's own profiler, PBMC3k): 84% of the Quality check is
the doublet finder, and 73% (45 of 62 s) is one step inside it, a
principal component analysis that runs through a slow path: the counts
reach it in a form that makes every multiplication read the matrix again
in blocks and normalise it again. On 2,700 cells that analysis should
take about a second.

What is realistic: 4 to 9 times, by handing the doublet finder the
matrix in the form it is fast with. The doublet finder's training (4 s)
and loading the packages (4 s) stay. With the samples checked side by
side on the Mac's processors, 16 samples could come down further, at
the price of memory. The risk is the science: the same cells must be
kept and the same doublets found, so the gate compares them one by one.

Clusters has not been profiled yet (phase 0).

### 3. Everything waits when a window connects during a long step

While Kang's Quality check was running, I opened the test project in
the app. The app could not connect, and from that moment sandhilld
answered nothing to anyone: a plain "are you there?" on a new connection
waited **296.6 seconds**, until the step ended. Without a step running
the same question takes 0.4 ms.

Why: every connection starts by asking sandhilld to make ready, and that
request waits until no other request is in progress. Every ordinary
request, a ten-minute Guide step included, counts as in progress for as
long as it runs. And once the newcomer is waiting, new ordinary requests
queue behind it. So a second window, Welcome, or a reconnect during a
long step stops the file list, the tables, the Console and every other
window until the step ends.

What is realistic: from minutes to a few milliseconds. This is the one
place where far more than 100 times is true. The work is to hold that
lock only where sandhilld really is being replaced or cleaned up, not
across a step's whole run. The risk is in exactly those cases
(updating sandhilld, cleaning up storage), which have tests today and
need more.

### 4. A 100 ms floor under every Guide and Explore request

Reading a nine-line sample sheet takes 100 ms (60 runs: median 100.8,
fastest 94.9). R's own work for it is 5.2 ms. Of the rest, 34 ms is
Sandhill sending its whole R engine (606 KB of text) to R again before
every request, for R to read and set aside; about 60 ms is elsewhere in
sandhilld and is not yet located (sandhilld is waiting, not working,
during it).

A Guide step sends 5 to 15 requests, so this is 0.5 to 1.5 s a step.
It is felt most in Explore a Table, where a figure is drawn again 0.5 s
after each keystroke: the plans measured 0.20 to 0.35 s for the test
and the figure, and this floor is a third to a half of that.

What is realistic: 10 to 15 ms a request (7 to 10 times), by sending the
engine once per session and finding the other 60 ms in phase 0.

### 5. Find changed genes and its figures: seconds

Bulk RNA-seq on the airway counts, three rounds:

| Request | New R session | Same session (two runs) |
|---|---|---|
| Load the counts | 372 ms | 173, 167 ms |
| Quality checks | 110 ms | 139, 113 ms |
| The four quality figures | 2.8 s together | 0.96, 0.92 s |
| Find changed genes (DESeq2) | 7.3 s | 4.70, 4.73 s |
| The same with shrunken fold changes | 8.5 s | 8.04, 8.04 s |
| Volcano, MA plot, heat map | 1.5 s together | 1.29, 1.28 s |

What dominates: 81% of Find changed genes is DESeq2's own fit (3.8 of
4.6 s), and the first run's extra 2.6 s is R loading DESeq2. This is the
statistics itself. It can't honestly be made much faster without
changing the method, and the method is not Sandhill's to change. Each
figure is drawn twice (once for the Console, once for its file), which
is worth halving but is tenths of a second.

### 6. The quick count's last step: 71 s to add up genes

From the plans (This Mac, 1 million read pairs): trimming and counting
take 32 to 45 s, and then adding the transcripts up into genes takes
70.8 s. The slow part is not the counting. It could not be timed again
here: the quick count's tools are not installed in a throwaway home, and
nothing was installed for this plan. Phase 0 profiles it; adding up
180,000 numbers should take a second or two.

### 7. Long outputs: a stall that grows with the output

In the release app, a notebook cell printed the airway table:

| Lines printed | Time for the output to arrive | Longest stall of the window's engine |
|---|---|---|
| 1,000 | 7 ms | 9 ms |
| 10,000 | 36 ms | 84 ms |
| 39,377 | 126 ms | 318 ms |

The app's memory went from 90 MB to 242 MB over the three cells (2 MB
of text; 83 MB of it for the last one). In the
Console, 20,000 lines from R arrived in 176 ms and one piece of them
held the engine for 407 ms. The stall grows in step with the output:
400,000 lines would freeze the window for about three seconds. Nothing
limits how much of an output is laid out; every line is, visible or not.

What is realistic: lay out what is on screen and a little around it,
whatever the output's length: about 10 times at 39,000 lines and more
beyond. The daemon and the kernel are not the problem here: 100,000
lines reach the app's door in 0.5 s (Python) and 0.8 s (R), which is the
kernel's own printing speed.

### 8. Starting a Python session: 1.7 s

Starting a kernel through sandhilld, three times each: Python 1.62,
1.70, 1.71 s; R (Ark) 0.42, 0.41, 0.41 s. Of Python's time, 1.0 s is the
kernel's own start (measured alone, three times). After that a run of
`1+1` takes 3–4 ms in either. Starting the kernel when the notebook
opens, not at the first Run, would hide this wait.

### 9. Starting Sandhill and opening a project: already fast

| What | Time | Runs |
|---|---|---|
| Launch to the Welcome window on screen | 0.29 s (0.27–0.30) | 15 |
| The same, the very first launch after building | 1.75 s | 1 |
| sandhilld ready when the app must start it | 0.33 s after launch | 5 |
| Launch with a project: window on screen | 0.32–0.37 s | 5 |
| ... its file list answered | 0.37–0.50 s | 5 |
| ... every first request answered | 0.45–0.59 s | 5 |

The app builds its window first and only then starts to connect, 0.33 s
after launch; connecting in step with the window would bring a project
to about 0.3 s. That is a third faster, not 100 times, and the screen
itself cannot show anything in under 0.02 s. The design's own target is
0.5 s, and Sandhill meets it.

### 10. Tables, the Console's answer: already fast

- A page of rows from the airway table (39,376 rows) or its long form
  (315,008 rows): 8–10 ms (ten calls each). Sorted: 9 and 16 ms.
  Searched: 59 and 189 ms. Column summaries: 30 and 70 ms.
- Enter in the Console to the answer back: 2–3 ms (five lines).

### 11. The Signal tab, the cell map, the metro map: not measured again

With the screen locked these could not be judged. The plans' own
measurements, on an unlocked screen: the Signal tab reads a view of 8
tracks in 0.0015 s and drags at 60 frames a second; the cell map zooms
2 million cells at 60.0; the metro map's dots run at 30 by decision
(Q1154) and cost 1.6% of one processor. Tonight the cell map's sweep
gave 16.7 frames a second three times with every gap exactly 60 ms,
which is the locked screen's pace, not Sandhill's. (Measured again
unlocked on 2026-12-13: "Measured: the frame rates on an unlocked
screen" below.)

### Things read in the code but not yet measured

These are suspicions until phase 0 puts a number on them:

- The single-cell report runs the whole analysis again when it is made
  (the bulk reports only place the saved figures, 3.4 s). If so, that
  report is minutes where it could be seconds.
- The Guide's page is built again in full on every change, and every 2 s
  while a run is followed.
- Every notebook cell wakes once a second, running or not.
- Copying tracks from the server: 13.3 MB/s where a plain copy gave 22.1
  (from the genome browser plan).
- The release build uses the compiler's plain settings; link-time
  optimisation may give a few percent everywhere.

## The plan

Sizes: S is about a day's work, M a few days, L a week or more.

### Phase 0: meters (S to M)

Sandhill gets its own record of where time goes, so that every later
phase is judged by the same meter and Juanjose can see it too:

- each Guide request's stages (waiting, sending, R's work, reading back,
  recording), each step's total, and the window's stalls over 50 ms;
- a check command that writes them out;
- Nextflow's own timeline kept with every run's results, which adds the
  disk's and the processors' share;
- `tools/perf/` runs the whole table above with one command.

It also fills the gaps: the missing 60 ms, Clusters' profile, the quick
count's adding up, the single-cell report, the Guide page, and, with
the screen unlocked, the frame rates.

Gate: the table above reproduced by the one command within a fifth of
each number, and a number beside each line of "not yet measured".

Risk: low. The meters cost nothing when off.

### Phase 1: This Mac's Guides (M)

1. The lock (section 3). Gate: with Kang's Quality check running, a new
   window connects and a question to sandhilld is answered in under
   50 ms (today 296.6 s); updating sandhilld and cleaning up storage
   still wait for running work as today.
2. The Quality check (section 2). Gate: PBMC3k in 15 s or less (today
   63.5), Kang in 75 s or less (today 373.7), with the same cells kept
   and the same doublets found, cell by cell, as today's build.
3. The request floor (section 4). Gate: the sample sheet's request at a
   median of 15 ms or less over 60 runs (today 100.8).
4. The single-cell report places its saved figures, if phase 0 confirms
   it runs the analysis again. Gate: set from phase 0's number.

Risk: item 1 touches how sandhilld is replaced, which is easy to get
subtly wrong; item 2 touches results, which is why its gate compares
cells and not only seconds.

### Phase 2: the lab server (M to L)

1. Two alignments side by side: use all but two of the server's
   processors, with memory still the limit (Q1262).
2. ATAC-seq without its profile matrix, as ChIP-seq and CUT&RUN already
   are.
3. The work folder on the fast disk, only if a trial with phase 0's
   timeline shows the disk is what a run waits for (Q1263).
4. The quick count's adding up (section 6).

Gate: ENCODE's GM12878 and K562 ATAC-seq run in 3 h or less with its
index built (today 4 h 12 min), with the same peaks; the quick count's
adding up in 10 s or less for 1 million pairs (today 70.8 s), with the
same gene table.

Risk: more work at once needs more memory (two alignments took up to
22.8 GB each; the server has 132 GB). The gate run shows it.

### Phase 3: the window (M)

1. Long outputs laid out only where they show (section 7). Gate: the
   39,377-line cell's longest stall 30 ms or less (today 318) and 30 MB
   or less added (today 83); the Console's 20,000 lines 30 ms or
   less (today 407).
2. The kernel started when its notebook opens (section 8). Gate: the
   first run answers within 0.3 s of pressing Run (today 1.7 s).
3. Whatever phase 0 found in the Guide page and the cells' clocks.
4. The frame rates checked on an unlocked screen: 60 for the Signal tab
   and the cell map, 30 for the metro map. (Done on 2026-12-13: the
   Signal tab 59.4 to 59.8, the cell map 58.7 to 59.4; the metro map no
   longer moves, Q1295.)

Risk: item 1 changes how every output is drawn (selection, search and
copy across a long output must still work); it needs its screen tests.

### Phase 4: small things (S)

Connecting while the window is built (project ready in 0.35 s or less,
today 0.45–0.59 s); each figure drawn once; the compiler's settings.
Only if Juanjose wants them after the rest.

## Built: phases 0 and 1 (2026-12-12)

Measured the way the plan says, on a release build, with human data.
"Before" is the daemon built from the code before these changes, run
again on 2026-12-12; "after" the daemon with them.

| Gate | Before | After | The gate | Passed |
|---|---|---|---|---|
| A new connection answered while the Quality check runs | 63.3 s on PBMC3k (the whole step); 296.6 s on Kang on 2026-12-11 | 0.5 ms at most, 281 connections, through Kang's 374.7 s step | under 50 ms | yes |
| The sample sheet's request, median of 60 | 98.4 ms | 9.5 ms (three runs of 60: 9.5, 9.4, 9.5) | 15 ms or less | yes |
| Quality check, PBMC3k | 63.3 s | 18.5 s | 15 s or less | **no** |
| Quality check, Kang 2018 (16 samples) | 374.7 s | 104.4 s | 75 s or less | **no** |
| The same answer for every cell | | every column of scop's per-cell table identical (doublet score and class, each pass and fail), the same cells kept: 2,700 and 24,679 cells | identical | yes |

**The Quality check's time gate was missed, and that is reported, not
argued away.** The slow step itself is gone: the PCA went from 45 s to
1.6 s of PBMC3k's check. What is left of the 18.5 s is the doublet
finder's own training (4.3 s), loading the packages the first time in a
session (3.1 s), the rest of the doublet finder (about 2 s, and the PCA
itself 1.6 s), reading the matrix (1.3 s), the figures (1.1 s) and
saving (0.9 s). None of that can
go without changing the method, which Q1264 rules out. The plan's 10 to
15 s was an estimate made before the fix existed, and it was too
hopeful. The real gain is 3.4 times (PBMC3k) and 3.6 times (Kang). Going
further means checking the samples side by side, which Juanjose turned
down for now, or a new question.

Juanjose accepted today's numbers as the Quality check's gate on
2026-12-12 (Q1269): 18.5 s for PBMC3k and 104.4 s for Kang 2018, with
every cell's result the same.

What was built:

- **The lock.** A connection's first request shares the daemon's gate
  unless it replaces the daemon (`crates/daemon/src/server/connections.rs`,
  `lifecycle.rs`); a test holds running work and checks that the same
  build's connection and a ping after it are answered, and that a
  different build still waits and then replaces.
- **The Quality check.** `sc_pca_once` in `quick.R` gives scDblFinder's
  PCA the normalised matrix worked out once, only while the check runs.
  The lazy matrix comes from scuttle 1.22 (through scrapper), not from
  Sandhill or scop; nothing in Juanjose's R library was changed. A test
  with a real R session runs PBMC3k both ways and compares.
- **The request floor.** R is asked whether it has this version of the
  templates before they are sent. The missing 60 ms were there too: the
  whole 606 KB went through the daemon's journal with every request.
- **The meters.** `Call::Timings` in sandhilld (each Guide request's
  stages: checked, set up, ran, read back, recorded); the app's stall
  watch and the check aid's `timings` command (`app/src/meters.rs`); five
  more columns in each pipeline run's Nextflow trace (`%cpu`, `rchar`,
  `wchar`, `read_bytes`, `write_bytes`); `tools/perf/run_all.sh`, the one
  command for the table, and the two gate scripts.

Phase 0's own gate: `zsh tools/perf/run_all.sh` measured the table again
in one go on the new build, and every number it covers came within a
fifth of the plan's (launch 0.29–0.30 s; Python and R sessions 1.63 and
0.41 s; DESeq2 4.62 and 4.67 s; a page of rows 8 ms; 100,000 printed
lines 0.50 and 0.80 s). It does not cover the server's rows, the quick
count or the frame rates. The app's stall watch was checked against
nsh's own record on the notebook's long outputs: 74 ms beside nsh's 82
for 10,000 lines, 314 ms beside 311 for 39,377.

Tests: `cargo test --workspace` and the app's `cargo test`, 2,792 passed
and none failed (15 are marked to be left out); clippy clean on both.

Not built, and why:

- **The single-cell report placing its saved figures** (phase 1, item
  4). It was to follow phase 0's number, and the report was not timed:
  timing it needs a whole Guide run to its Report step. Placing the
  figures is also a change to what that report shows, like the one
  Juanjose answered for the bulk reports (Q807–Q812), so it needs its own
  drawing and answers first. Timed and drawn since, on 2026-12-12: see
  "The single-cell report, timed" below.
- **Still not measured**: Clusters' profile, the quick count's adding up
  (its tools are not in a throwaway home), the Guide page's rebuilds,
  and the frame rates (measured on 2026-12-13 at the time Juanjose
  named, Q1265: "Measured: the frame rates on an unlocked screen").

The before-and-after page for Juanjose, in Chinese, with the two
questions this leaves (Q1269: the Quality check's missed time gate;
Q1270: the single-cell report):
`docs/design/ui/performance/phase-0-1-page.html`.

## The single-cell report, timed (2026-12-12)

Juanjose asked for the report to be timed before any change, and the
change drawn for his approval (Q1270). Nothing is built for it yet.

Measured on the release build of the merged code, in a throwaway home,
with `tools/perf/single_cell_report.py`: the whole Guide run as the app
runs it, with the app's defaults, its record saved, then Write the
Report and Make the HTML.

| | PBMC3k (1 sample, 2,700 cells) | Kang 2018 (16 samples, 24,679 cells, 2 conditions) |
|---|---|---|
| Steps done, figures saved | 5 steps, 6 figures | 7 steps, 26 figures |
| All the steps in the Guide, a new R session | 37.7 s | 318.6 s |
| Write the Report (`report.qmd` alone) | 0.01 s | 0.01 s |
| Make the HTML today | 38.6, 37.6, 37.6 s | 261.0, 260.3 s |
| A hand-made trial that places the saved figures | 2.52, 2.46, 2.45 s | 4.08, 4.08, 4.06 s |

What the timing showed:

- Making the page costs about what running every step again costs,
  because that is what it does: each step's recorded request is a chunk
  that Quarto runs.
- Making the page rewrites the result files (`sc_filtered.rds`,
  `sc_clustered.rds`, `sc_named.rds`, the marker and name tables, and on
  Kang `sc_compared.rds` and the comparison's tables). The figures the
  steps saved in `results/figures/` are left alone and not used.
- The report's figures are drawn again at knitr's own size, smaller
  than the Guide's. PBMC3k's Quality check violins come out flattened;
  with Kang's 16 samples that figure shows only the sample names and no
  violins at all.
- The other way round for Pathways: the figure the Guide saves (both
  directions in one wide picture) is cramped, with words over one
  another, and today's report draws each direction on its own, which
  reads well. Today's Kang report holds 33 figures, the trial 26: the
  seven fewer are Pathways'.

The trial is not Sandhill's code: today's `report.qmd` rewritten by
hand so that each figure is the file its step saved, with the code
shown and not run, as the Bulk RNA-seq and ATAC-seq reports do
(`report-slides-plan.md`), then rendered with the same Quarto and R.

Proposed gate, if Juanjose approves the change: Make the HTML in 5 s or
less on PBMC3k and 10 s or less on Kang 2018; every figure in the page
the same bytes as the file its step saved; the result files untouched
by making the report.

Not measured: the Python Guide's report, which also replays its steps
(`python_report.rs`); its Python environment is not in a throwaway home
and nothing may be installed. Also not measured: the time from the
button in the window to the page opening (the numbers are the daemon's,
from the request to its answer). In these whole-Guide runs the Quality
check took 20.0 s (PBMC3k) and 107.1 s (Kang), the first request of a
new R session; Q1269's 18.5 s and 104.4 s are `quality_gate.py`'s and
were not measured again.

The page for Juanjose, in Chinese, with both reports side by side and
the questions below (Q1271–Q1274):
`docs/design/ui/performance/single-cell-report-page.html`.

## Built: the single-cell report places its saved figures (2026-12-12)

Juanjose approved the change as drawn (Q1271–Q1274, every
recommendation), and it is built for the R Guide.

- **The report** (`sc_placed_step` in `crates/daemon/src/quick/guided.rs`):
  each step shows the figures it saved, each the file itself with its
  name under it, then the step's code folded and not run, then its
  tables read from the files the step saved. Compare conditions puts
  each volcano under its cell type; Pathways puts each figure under its
  comparison and direction. A note near the top says the code is not
  run and that `steps.R` runs the analysis again. A figure or table that
  has gone is named in its place with the step to run again, and a step
  last run before figures were saved says so.
- **Pathways' figures** (`sc_pathways` in `quick.R`): one figure for the
  genes higher and one for the genes lower in each comparison, each
  named for its direction first ("Pathway enrichment, higher in stim:
  CD14+ Monocytes: stim vs ctrl"). An analysis whose Pathways ran before
  keeps its one figure in the report until the step runs again. The
  terms and their tables are as before.
- Not built, as answered: slides and scripts (Q1272), and the Python
  Guide's report, which still replays its steps (Q1273).

Measured as before, with `tools/perf/single_cell_report.py`; "before" is
the daemon built from the code before the change, run again the same
day.

| Gate or check | Before | After | Passed |
|---|---|---|---|
| Make the HTML, PBMC3k (about 5 s) | 37.8, 37.5, 37.5 s | 2.83, 2.48, 2.48 s | yes |
| Make the HTML, Kang 2018 (about 10 s) | 261.3, 260.3 s | 4.45, 4.12, 4.13 s | yes |
| Files under `results/` whose bytes making the page changed | 2 of 11 (PBMC3k); 35 of 70 (Kang) | 0 of 11; 0 of 77 | yes |
| Figures in the page that are the saved file, byte for byte | 0 of 6; 0 of 26 | 6 of 6; 33 of 33 | yes |
| Kang's Quality check figure shows its violins | no | yes | yes |
| What each step of the Guide found (its numbers, checks, methods) | | the same for every step of both datasets, Pathways' terms and tables included | yes |
| The report's words, numbers and tables, PBMC3k (`report_same.py`) | | 28 pieces of text and 77 table cells, all the same | yes |
| The report's words, numbers and tables, Kang 2018 | | 73 pieces of text the same; 854 of 2,108 table cells differ | **not as written** |

**Kang's tables differ from the old report's, and that is reported, not
argued away.** The old report's words came from the Guide's run and its
tables from the report's own second run of every step, and on Kang that
second run of Clusters (16 samples, integrated) grouped the cells
slightly differently: the first three clusters hold 2,011, 2,063 and
5,265 cells in the Guide and 2,003, 2,068 and 5,336 in the old report's
tables, and CD14+ Monocytes have 1,143 genes higher and 986 lower in the
Guide (and in the old report's own sentence) against 1,145 and 1,000 in
the old report's table. The new report shows the Guide's saved tables,
so its words and tables now agree. Each way repeats itself exactly (two
Guide runs agree, two old reports agree); they differ only from each
other, from Clusters on (the Quality check's saved file is the same
bytes). PBMC3k, one sample and no integration, shows no difference. The
cause is not found; it was there before this change, and it also means
`steps.R` run outside the Guide may give the second set of numbers.
Asked as Q1275 (accept the report's tables being the Guide's own) and
Q1276 (find out why a second run outside the Guide differs).

Tests: `cargo test --workspace` and the app's `cargo test`, 2,793 passed
and none failed (15 are marked to be left out); the format check and
clippy clean on both. New and changed tests: the report's layout (a
unit test), and the two real-R tests of the single-cell Guide, which now
check that making the report leaves every saved file the same bytes and
that each figure in the page is the saved file. Looked at in a test
copy of the app: the Guide's Pathways step shows the figures two to a
row, each caption starting with its direction (a first-run card covered
the right half). Not tried: the Write the Report and Make the HTML
buttons in the window.

The page for Juanjose, in Chinese, with pictures of both reports before
and after: `docs/design/ui/performance/single-cell-report-built-page.html`.

## Why a second run of Clusters differs (2026-12-12)

Juanjose asked for the cause to be found by measuring only (Q1276). No
product code was changed. It is found, and shown both ways round.

**The cause.** The Guide's R session and a plain run of the same R do
their matrix arithmetic with different libraries. Inside Ark (the
program the Guide's R session runs in), R finds Apple's Accelerate
first; the same R started on its own (`Rscript`, which is how the old
report and `steps.R` run) finds Homebrew's OpenBLAS, the one that R was
built with. Both are correct, and they round the last digits of large
sums differently. In Clusters on integrated samples that is enough: the
PCA comes out different in the eleventh decimal place, Harmony's
integration magnifies that to the fourth, the neighbours of some cells
change, and 191 of Kang 2018's 22,928 cells (0.8%) land in another
cluster. Everything after Clusters (markers, compared genes, pathways)
follows the clusters.

The evidence, all on Kang 2018's saved Quality check result (the same
bytes in every run), each run the Guide's recorded Clusters request:

| Run | Matrix library R finds first | Result |
|---|---|---|
| The Guide, four whole runs | Accelerate | 2,011, 2,063, 5,265, … cells: "the Guide's answer", the same every time |
| The old report's second run, twice | OpenBLAS | 2,003, 2,068, 5,336, …: "the second answer", the same every time; 191 cells differ from the Guide's |
| Clusters alone in a new Guide session, no step before it | Accelerate | the Guide's answer, bit for bit |
| Clusters alone with plain `Rscript`, twice | OpenBLAS | the second answer, bit for bit, both times |
| Plain R with Accelerate put first | Accelerate | the Guide's clusters, every cell |
| A Guide session with OpenBLAS put first | OpenBLAS | the second answer, bit for bit |
| Plain `Rscript`, OpenBLAS held to one thread | OpenBLAS | a third answer: 242 cells differ from the Guide's, 256 from the second |
| Plain `Rscript`, OpenBLAS held to eight threads | OpenBLAS | the second answer's clusters, every cell |
| The project's `steps.R` on its own, plain R | OpenBLAS | the second answer; 7 of the 39 saved tables the same bytes as the Guide's; CD14+ Monocytes 1,145 higher and 1,000 lower |
| The project's `steps.R` with Accelerate put first | Accelerate | the Guide's answer; all 39 tables the same bytes; 1,143 and 986 |

Where the two answers first part, stage by stage
(`tools/perf/compare_clustered.R`): the counts, the normalised data, the
scaled data and the 2,000 variable genes are identical; the PCA differs
by at most 4.7e-11; Harmony's result by 1.1e-4; then the neighbour
graphs and the clusters.

What each place the brief named turned out to be:

- **Seeds and their order**: not the cause. Every setting repeats
  itself exactly, run after run.
- **Threads or the matrix library**: the cause. The library decides
  between the two answers, and the number of threads alone gives a
  third.
- **State the Guide carries between steps**: not the cause. Clusters
  alone in a new session gives the Guide's answer.
- **The integration's inputs**: identical up to the PCA; the PCA is
  where they part, and the integration is what magnifies it. PBMC3k,
  one sample and no integration, gives the same PCA and the same
  clusters either way.
- **`steps.R` on its own**: on this Mac it gives the second answer, not
  the Guide's.

This is not a fault in one line of Sandhill. Clustering after
integration is sensitive to the last digits of its arithmetic, so the
same analysis on another computer, another R, or another number of
threads can move about one cell in a hundred. The lab server will not
match this Mac to the last cell either.

**Proposed, nothing built** (asked as Q1277):

1. Recommended: say it and record it. Each single-cell step's methods
   name the matrix library and the threads its session used, so the
   report says what made its numbers. The report's note and the top of
   `steps.R` say that, on integrated samples, a run elsewhere can move
   about one cell in a hundred, and that the saved results are the
   record. No number changes.
2. Also possible: start the Guide's R session with R's own library put
   first, as the trial did. Then the Guide, `steps.R` and an IRkernel
   session agree on one Mac. But the numbers of an existing analysis
   move to the second answer when its steps run again; it is tried only
   with Homebrew's R, not with Sandhill's own; the thread count still
   matters; and another computer still differs.

Not measured: Sandhill's own R (not in a throwaway home, and nothing
may be installed), an IRkernel session, and the lab server.

The page for Juanjose, in Chinese:
`docs/design/ui/performance/clusters-second-run-page.html`.

## Built: the matrix library said and recorded (2026-12-12)

Juanjose chose to say it and record it, and to change no number
(Q1277). Built for the R Guide:

- **Each step's methods** end with one sentence from the session itself
  (`sc_matrix_library` in `quick.R`): "This R session found Apple's
  Accelerate first as its matrix library, with threads not limited (20
  processor cores)." A plain R of the same installation says OpenBLAS
  and its version; a limit says which setting made it
  ("threads limited by OMP_NUM_THREADS=4"). It only reads: nothing is
  set.
- **The report's note** gains a second paragraph when the analysis
  integrated its samples: a run on another computer, with another R or
  with another number of threads can put about one cell in a hundred in
  another cluster, the numbers after it follow, and the numbers in the
  report are the ones the analysis saved. An analysis of one sample, or
  one not integrated, keeps the short note.
- **`steps.R`** says the same in a comment above a Clusters step that
  integrates.

What R can know about threads is whether a setting limits them
(`OMP_NUM_THREADS`, `OPENBLAS_NUM_THREADS`, `VECLIB_MAXIMUM_THREADS`,
`MKL_NUM_THREADS`) and how many processor cores there are; the library
chooses for itself when nothing limits it. The usual query for the
library's own count gave 1 on this Mac while the arithmetic ran on 17
cores, so it is not used. On this Homebrew R only `OMP_NUM_THREADS`
changed the arithmetic.

Checked on Kang 2018, the whole Guide run again on the new build
against the run from before it: every step's numbers, sentence, checks
and figure names the same, the methods longer by that one sentence
only; all 40 saved tables the same bytes; the report's 2,108 table
cells the same, and of its 73 pieces of text only the six methods
paragraphs differ.

Tests: `cargo test --workspace` and the app's `cargo test`, 2,794 passed and none failed (15 are marked to be left out);
the format check and clippy clean on both. New tests: the comment in
`steps.R` and the note (unit tests), and in the real-R test of the
single-cell Guide the sentence in each step's methods and its wording
for each library and thread setting.

Not done: the Python Guide's methods (its clustering is likely as
sensitive, but it was not measured). A step run before this keeps its
old methods until it runs again.

The page for Juanjose, in Chinese, with pictures of the note and the
methods: `docs/design/ui/performance/matrix-library-note-page.html`.

## Built: phase 2, the lab server and the quick count (2026-12-13)

Juanjose chose phase 2 next (Q1278). The four items, as built and as
measured.

| Gate | Before | After | The gate | Passed |
|---|---|---|---|---|
| ENCODE's GM12878 and K562 ATAC-seq, its index built, Nextflow's start to its end | 4 h 40 min | 2 h 56 min | 3 h or less | yes |
| The same peaks | | all 23 peak files the same bytes | the same | yes |
| The quick count's adding up, 1 million pairs | 65.9 s | 8.0 s | 10 s or less | yes |
| The same gene table | | the three tables the same bytes | the same | yes |

### The server runs

Three runs on the lab server on 2026-12-12 and 13, one at a time, each
through a test sandhilld with its own home in one test folder on the
data disk (`tools/perf/server_run.py`): the same reads (4 samples, 18.6
GB, on the server's fast disk, where they already were), GENCODE 50, the
tools' images already there, BWA's index built by each run. The review
was approved as the Guide shows it, with nothing changed in Change….
"Before" is the daemon built from the code before this phase.

| | Before | After (the gate run) |
|---|---|---|
| Processors the run may use | 16 of 32 | 30 of 32 |
| Nextflow's start to its end | 4 h 40 min (279.9 min) | 2 h 56 min (176.4 min) |
| Steps finished, failed or tried again | 189, 0, 0 | 181, 0, 0 |
| BWA's index (one processor) | 38.2 min, ending at minute 42 | 38.9 min, ending at minute 42 |
| The four alignments | one at a time, 47.7 min (10.0 to 14.2 each) | two at a time, 31.0 min (13.0 to 18.0 each) |
| From the alignments to the last peaks and nearest genes | 134 min | 100 min |
| deepTools at the end | 56 min, the gene-body matrix one sample at a time | 4 min |
| Most steps at once; processors busy on average | 6; 5.0 | 8; 6.6 |
| Most memory in use on the server (132 GB) | 61 GB | 89 GB |
| The steps' own peaks added up, at most | 56 GB | 85 GB |
| Work folder; results | 181 GB; 42 GB | 170 GB; 30 GB |

The run is 1.59 times faster, 104 minutes shorter: about 52 from the
gene-body matrix, 17 from the alignments side by side, and the rest
from more of the later steps running at once. Two alignments at once
each took a third longer than one alone (twice 12 threads on 16 real
cores), so the pair saves 17 minutes, not 24.

**The same peaks.** Every peak file is the same, byte for byte, between
the two runs (`tools/perf/same_peaks.sh`): each sample's and each
group's narrow peaks and summits, the merged regions, which samples have
each, featureCounts's counts, and Sandhill's own regions, count table
and library sizes; 62,117 to 91,679 peaks a sample or group, 136,618
merged regions. Read quality is the same in every number and every
figure's points, the signal around gene starts included (600 points a
sample). HOMER's nearest-gene tables are counted apart: HOMER names
either gene when two start equally far from a peak, so they differ in
22 to 80 rows of each table (of 62,117 to 145,309) between any two runs,
the earlier run of 2026-12-06 and "before" included, which are the same
pipeline; the peaks in them are the same. Sandhill does not read those
tables.

**Memory.** Two alignments used 8.0 GB each here. The server's most
memory in use was 89 GB of 132 GB, 28 GB more than before: more steps
run at once, and the largest, Picard's duplicate marking (29.4 GB
each), can now run three at a time. Nextflow never let the steps' asks
pass 114 GB of the 116 GB Sandhill allows.

**What "before" says about the disk.** The same build ran this study on
2026-12-06 with its analysis and work folder on the fast disk in 4 h 12
min; on the data disk it took 4 h 40 min. Sorting the alignments is
where: 56 minutes of work for its twelve sorts on the data disk against
10 on the fast one, each sort waiting for the disk (0.9 of its 6
processors busy).

### The work folder on the fast disk: tried once, not adopted (Q1263)

The gate run again, the same build and settings, with Change…'s "Where
the work folder goes" set to a fresh folder on the server's fast disk
(170 GB of work there; the results still went to the data disk, 30 GB):

| | Work folder on the data disk (the gate run) | Work folder on the fast disk |
|---|---|---|
| Nextflow's start to its end | 2 h 56 min (176.4 min) | 2 h 32 min (151.6 min) |
| Sorting the alignments, twelve sorts in all | 80.9 min of work, the longest 10.3 | 11.3 min of work, the longest 1.2 |
| Most memory in use on the server | 89 GB | 83 GB |
| Peak files; Read quality | | the same bytes, 23 of 23; the same |

25 minutes shorter, 14%. Juanjose's line was a fifth, so it is **not
adopted**: the work folder stays inside the analysis unless Change… says
otherwise, as before. The setting is still there for a study where it
matters. What the disk slowed is one kind of step, the sorts; with them
fast, what the run waits for is BWA's index (38 minutes on one
processor, once for a server) and HOMER's nearest genes (75 minutes of
one-processor work in eight pieces, each asking for 6 processors and 36
GB, so three at a time).

### Tests, and what was not done

Tests: `cargo test --workspace`, 1,539 passed and none failed (14 are
marked to be left out), and the app's `cargo test`, 1,258 passed and
none failed (1 left out); the format check and clippy clean on both. The
workspace run passed on its second go: on the first,
`system::tests::measures_this_machine` failed once (it read this Mac's
processors as 0% busy over 0.4 s), a test of timing that this phase does
not touch. New tests: the processor rule; the settings file's two new
parts, for each pipeline; the map's deepTools stop; a run's methods with
and without the gene-body profile; the review's words in the app; and,
with a real R, the adding up read by Perl and by R on rows written to
trip one of them up.

Not done, and to know:

- Nothing was looked at in the app's window; the server runs went
  through a test sandhilld with the requests the Guide sends.
- Only this one ATAC-seq study was run. ChIP-seq gets the same ask for
  its alignments and all four pipelines the processors, unmeasured.
- A run now takes 30 of the server's 32 processors while it lasts.
- The review's time estimate was not touched; it divides by the
  processors and was already too long (it said 9.6 hours for the
  "before" run).
- The step's sentence about ATAC-seq ("without its gene-body profile
  figure") is the same for every analysis, also one whose run was
  earlier and has the figure; its methods are right, from its record.
- nf-core names these files the wrong way round, which is its own
  doing: what a run no longer writes is
  `*.reference_point.plotProfile.pdf` and `.tab` and
  `*.scale_regions.computeMatrix.*` under `deeptools/plotprofile`.
- The server's test folders were deleted by their paths, and the three
  test daemons stopped by their ids. Juanjose's Sandhill there was only
  read (its tools, images, reference sources and reads were copied or
  read; a Salmon in his `simpleaf` environment was run, never changed).

The page for Juanjose, in Chinese, with the numbers and one question
(Q1279, the alignments' memory ask, answered on 2026-12-13: keep it):
`docs/design/ui/performance/phase-2-page.html`.


### What was built

- **All but two processors.** A run's processors, unless Change… says
  otherwise, are all but two of the server's (`plan::default_cores`); the
  rule stopped at 16 before. The lab server's 32 give 30. Change…'s
  Cores to use still overrides it, and the quick count's own rule (up to
  16) is untouched.
- **Two alignments really side by side.** The processors alone would not
  have done it, and the plan was wrong to say so: nf-core asks 72 GB for
  each BWA alignment, Nextflow adds the asks up, and Sandhill gives a run
  the server's memory less 8 GB, 116 GB here, so the second alignment
  waited for the first whatever the processors. The most an alignment
  has used is 22.8 GB (ENCODE's H3K27me3 ChIP-seq; 7.9 GB in this
  ATAC-seq run). So for the two pipelines that align with BWA (ATAC-seq
  and ChIP-seq) the run's settings file now asks 36 GB for an
  alignment's first try, what nf-core gives its middle-sized steps, and
  nf-core's own amount for a second try (`files::ALIGNMENT_MEMORY`).
  Only the ask changes: Apptainer does not hold a step to it, and the
  command is nf-core's. Bulk RNA-seq's STAR and CUT&RUN's Bowtie2 keep
  nf-core's asks: no run of theirs has its alignment's memory on record.
  This is the one thing here Juanjose was not asked about in so many
  words; it is what Q1262's "so two alignments run at once" needs.
- **ATAC-seq without the gene-body matrix.** nf-core's own switch
  (`skip_plot_profile`, as ChIP-seq uses) would also have dropped the
  matrix at gene starts, and Read quality's figure of the signal around
  gene starts is read from that file. So only the slow step is switched
  off (`DEEPTOOLS_COMPUTEMATRIX_SCALE_REGIONS`, by `ext.when` in the
  settings file, `files::NO_GENE_BODY_MATRIX`); the profile figure that
  needs it then has nothing to draw. Kept: the matrix and heat map at
  gene starts, the fingerprint, everything Sandhill shows. Gone:
  nf-core's gene-body profile (its PDF under `deeptools/plotprofile` and
  its panel in nf-core's MultiQC report), as for ChIP-seq (Q1107). The
  review and the step's sentence say "narrow peaks, without its
  gene-body profile figure", and a run's methods say "leaving out
  deepTools' gene-body profile" when that run left it out (recorded with
  the run, so an earlier run's methods keep their words). A sample now
  counts as finished at the heat map, and the map's deepTools stop waits
  for the heat map and the fingerprint.
- **The quick count's adding up.** See below.

### The quick count's adding up

Where the 71 s went, on GENCODE 50's annotation (11.5 million lines, 4.8
GB as text, 670,670 transcript rows): R reading the lines 29 s, picking
the three values out of the transcript rows 20 s, tximport itself 7 s,
the rest putting tables together and writing them. Now:

- Perl, which every Mac and almost every Linux has, reads the file and
  takes the three values out: 4 s. macOS's own `grep` took 29 s for the
  rows alone, as slow as R; that was tried first and dropped.
- Without Perl, or with anything unexpected in the file (a carriage
  return inside a row, a nul byte, a file cut short), R reads every line
  as before, with a faster way of taking the values out (49 s in all).
  Both readers follow one rule, and a test holds them to the same tables
  on rows written to trip one of them up.
- tximport is given the transcript names as a factor in the file's own
  order. It only looks transcripts up in that column, and sorting
  670,670 names by the language's rules took 4 of its 7 s.

Measured on 1 million read pairs of GEUVADIS's ERR188297 (human, from
ENA; Salmon 1.11.4 placed 92.6% of them on GENCODE 50's 654,828
transcripts), with the exact command the counting script runs, three
times each:

| | Before | After | The gate |
|---|---|---|---|
| The adding up, whole command | 65.9, 65.9, 66.0 s | 8.0, 8.0, 8.0 s (again 8.6, 8.0, 8.2) | 10 s or less: passed |
| The same without Perl | | 48.9 s | |
| The three gene tables (counts, TPM, lengths; 82,323 genes) | | the same bytes, both ways | the same table: passed |

How it was measured, and what that leaves out: nothing was installed, so
it is not the counting job in a throwaway home. The reads were counted
by a Salmon already on the lab server (in a test folder there, at low
priority), and the adding up was run on this Mac with its Homebrew R
4.6.2 and Juanjose's tximport, not the counting environment's R 4.5.3.
The reads were not trimmed with fastp first. The script is
`tools/perf/adding_up.R`.

## Built: phases 3 and 4, the window and small things (2026-12-13)

Juanjose chose both (Q1281), with two things he saw in the report of
phase 2: HOMER's ask, and the review's time estimate. Every item was
measured before and after, the way phase 0 measures: a release build, a
throwaway home with its own test sandhilld, human data (the airway
table, PBMC3k, ENCODE's GM12878 and K562). "Before" is the build of the
commit before this phase (`d76488fe`).

| Gate or item | Before | After | The gate | Passed |
|---|---|---|---|---|
| A cell printing 39,377 lines: the window's longest hold | 302, 303, 305 ms | 5, 5, 12 ms | 30 ms or less | yes |
| The same: memory the app gains | 104 MB | 17, 18, 18 MB | 30 MB or less | yes |
| The Console printing 20,000 lines from R: longest hold | 127, 129, 153 ms | 9, 9, 19 ms | 30 ms or less | yes |
| Selection and copy across a long output | | every gesture copies the printed file's text, to the byte | still work | yes |
| The first run of a notebook | 1.7 s (Python), 0.4 s (R) | not built: turned down, Q1282 | 0.3 s | no |
| The Python Guide's request (its sample sheet, median of 60) | 49.3 ms | 5.7 ms | none set | |
| A project at launch: every first request answered | 548 ms (446 to 560) | 315 ms (297 to 376) | 350 ms or less | yes |
| ENCODE's ATAC-seq on the lab server, with HOMER's smaller ask | 2 h 56 min | 2 h 45 min, the same peaks | none set | |
| The review's time for that run | 5.8 hours, shown as "about 6 hours" (9.6 on 16 cores) | 2 h 57 min, shown as "about 3 hours" | from the measured runs | |

### Long outputs

An output was one text, and macOS measured all of it at once on the
window's engine: a profile of the 39,377-line cell shows one call into
CoreText's line breaking for the whole 1.2 MB. Nothing else was slow:
the output arrives as one message.

A text output of more than 500 lines is now a list of pieces of 50 lines
(`app/src/long_output.rs`), in nsh's own list that makes views only near
the screen, lying at its full length in the scroll view around it (the
cell's output box, the Console's transcript). Shorter outputs are one
text, as before.

- **The look is the same, to the pixel.** Pictures of the "before" and
  the new build, taken with the check aid at the same places: the first
  screen of the 1,000-line output with a selection, and three places in a
  600-line Console output with empty lines on purpose at the pieces'
  ends, are the same files byte for byte. The first try was not: a piece
  that ended with an empty line lost it on screen (a text's last line end
  draws no line), so a piece now never ends with one.
- **The holds**, three runs each in a new home (`tools/perf/long_outputs.py`):
  1,000 lines 5 to 8 ms (none over 50 ms before), 10,000 lines 5 to 7 ms
  (74 to 76 before), 39,377 lines 5, 5 and 12 ms (302 to 305), the
  Console's 20,000 lines 9, 9 and 19 ms (127 to 153). Opening the
  notebook with the three outputs saved in it: 101 to 104 ms (415 before),
  which is what the window's own start costs.
- **The meter** now also says the longest hold under 50 ms, and a step's
  holds are read in the two seconds after it. The idle meter sometimes
  reported 20 to 40 ms (once in six 20-second stretches on 2026-12-13),
  which the first readings attributed to the output.

  **Idle follow-up (2026-12-14).** A release build of local main
  (`beb3222f`) ran with an empty project open and no kernel, in a home
  made by `tools/perf/testhome.sh` with its own test daemon. The display
  stayed locked. The original `timings` meter reported a peak above
  16.7 ms in 5 of 18 stretches of 20 seconds. Those peaks were 21, 26,
  38, 39 and 41 ms. In a second six-minute run, logging each tick over
  the same threshold gave four delays of 19.0, 30.1, 31.7 and 32.9 ms.
  The engine used 0.19 to 0.23 ms of CPU between ticks in those gaps.

  Stack snapshots during seven more delays (16.8 to 40.4 ms) put the
  engine in macOS's `swtch_pri` through `cthread_yield` every time.
  nsh 0.9.0 was waiting for a message in Crossbeam's receive loop,
  which yields the thread to the scheduler while retrying the empty
  queue. The engine could run the meter again when macOS resumed it.
  The stack snapshots and a separate `sample` covered only the test
  process. These are timer delays on the locked Mac.
- **Stream text is added in place.** A run's outputs are built again
  from all its events for each event that arrives, and each join copied
  everything so far (`crates/daemon/src/outputs.rs`). With one event for
  39,377 lines this was not the stall, but an output arriving in many
  pieces copied itself once for each.

**Selection and copy.** The pieces select together (nsh's selection
across the texts of a view). macOS copies from the views, and a piece off
screen has none, so the whole text is kept for the copy and each piece's
view says which piece it is: Sandhill's change to its copy of nsh's macOS
layer (`long_text.rs` and `selectable_view.rs`; since nsh 0.11.0,
2026-12-25, nsh's own selection does this, and the copy keeps only the
three clicks, see `app/vendor/nsh-platform-macos/SANDHILL.md`). Checked in the app
with the check aid, which now has `selected` (what Copy would take,
through a pasteboard of its own, never the clipboard), `select-all` and
`mouse-click`; each was compared with the printed file by length, lines
and a sum:

| Gesture | Where | Copied | The file's text |
|---|---|---|---|
| A drag over three lines | a cell's 1,000 lines; the Console's 20,000 | 81 and 68 characters | the same |
| The selection stretched by Shift+Cmd+Down, piece by piece | the cell | 49, 99 and 199 lines | the same |
| Two clicks | the cell | the word `100287102` | the same |
| Three clicks | the cell | 31,869 characters, 1,000 lines | the same |
| Select All (the Edit menu's) | the cell; the Console | 31,869 characters; 611,619 characters, 20,000 lines | the same |
| Shift+Cmd+Up from a press near the end | the Console | 611,501 characters, 19,996 lines | the same |
| Shift+Cmd+Down from a press near the start | the Console | 606,598 characters, 19,844 lines | the same |
| Three clicks | the Console | 611,619 characters, 20,000 lines | the same |
| A letter typed after a press in the output | the Console | it goes to the prompt | as before |

Search: Find searches the document's source and never searched outputs;
that is unchanged.

Tests: `app/tests/long_output.rs` on nsh's headless driver with a real
Python kernel (a saved 3,000-line output and the Console's 2,000 lines:
a few pieces have views, the output keeps its whole length, scrolling
brings later pieces in, the pieces are in one selectable view, the whole
text is kept for copies and a copy between two pieces is every row
between them; the Console still ends at the prompt and a typed letter
goes to it); the pieces' own tests and the copy's in `long_output.rs`,
the app's unit tests (the vendored copy's own tests are never run). The
driver has no selection of its own, so the gestures above are the app's
check, not a test that runs by itself. One of those unit tests found a
fault the first check in the app had missed: "to the end" took only what
was on screen when the end was far away (the check had started near the
end); it was fixed and checked again from near the start.

### The kernel as its notebook opens: not built, asked (Q1282)

Juanjose's answer on 2026-12-13: no, the kernel stays as it is.

Today the first Run starts the kernel: 1.62 to 1.71 s for Python (1.0 s
of it the kernel's own start), 0.41 s for R; after that a run answers in
3 to 4 ms. Started as the notebook opens, the first Run would answer in
those 3 to 4 ms, inside the gate's 0.3 s.

It was not built, because it changes what Juanjose sees and meets a
settled decision (`docs/decisions/editor-and-kernels.md`):

- The Console, Variables, Help and Packages follow a document's session
  when the document is activated or run, "so opening a file without one
  keeps them" (2026-11-13). With a kernel started on open, every
  notebook has a session, and either opening a notebook always moves the
  Console, or a new rule says it doesn't until the first Run.
- The kernel's capsule would say "Starting kernel…" and show its dot as
  a notebook opens, where it says "Kernel not started" until Run; the
  Files pane's dot beside the notebook would appear on open.
- The device menu's Kernels would list a running kernel for every
  notebook opened, each holding about 100 MB doing nothing (97 MB for
  Python, 101 MB for Ark, measured), until it is shut down: kernels
  outlive their tab and the daemon by design.

### The Guide's page, the cells' clocks, the Python Guide's code

- **The Guide's page is rebuilt in full, and it costs nothing to
  speak of.** With a finished PBMC3k analysis open (eight steps, its
  figures), switching steps, which rebuilds the page as a followed run
  does every two seconds, held the window for 4 to 5 ms each time, the
  meter's own floor. Nothing was changed.
- **The cells' clocks.** Every cell ticked each second, running or not,
  and each tick copied the cell's run with its outputs. With the
  44-cell notebook open and nothing running, the app used 0.06 s of a
  processor in a minute (0.10% of one) before and 0.05 s (0.08%) after:
  already next to nothing. A cell now ticks only while it runs
  (`app/src/cells.rs`).
- **The Python Guide sent its code with every request**: 150 KB, which
  Python read and set aside each time, 45.9 of a request's 49.3 ms. The
  session is now asked first whether it has this version, as R has been
  since phase 1, and the code and its digest are worked out once:
  5.7 ms (`tools/perf/python_floor.py`, the median of 60; the test Python
  has no pandas, so each request ends after the set-up with pandas
  missing, before and after alike).

### Phase 4 on This Mac

- **Connecting while the window is built.** The app asked for its
  connections to This Mac only when the window was there, 0.31 s after
  the program started, and then waited for `sandhilld attach` to start
  and answer. Both are now begun as the program starts
  (`Daemon::connect_early`) and taken when the project's window and the
  devices' list ask. With the airway project and no document open, seven
  launches each (`tools/perf/project_open.py`): the app's first message
  at 137 ms where it was 312, the folder's list answered at 228 ms where
  it was 462, and every first request answered at 315 ms (297 to 376)
  where it was 548 (446 to 560). With the 44-cell notebook reopening,
  403 ms where it was 629. At the time, it made 44 consecutive calls to
  start the language server, 2.5 ms each. The window itself came on screen
  a little later, at 350 ms where it was 331 (the medians of 24 launches each
  without the tap, 304 to 373 in all), drawing with its first answers
  already there.
- **Opening a notebook (2026-12-14).** The editor now sends one document
  per language, with the code cells in their original order. The same
  human airway notebook (GEO GSE52778, 44 code cells) reopened seven times
  per release build with `tools/perf/project_open.py`, using a fresh test
  home and daemon for each launch after warming each binary once. With
  the Python language server unavailable, each opening went from 44
  start requests to one. The median from the first language request to
  its last answer fell from 31.0 to 1.4 ms. The median for all first
  project requests was 352 ms (276 to 363) before and 350 ms (283 to
  371) after. Other startup requests often finished later than the
  notebook's language request. A test with a stand-in server checks the
  single document, diagnostic marks in all 44 cells, and a completion
  request from a cell.
- **Each figure drawn once: tried, not built, asked (Q1283; Juanjose's
  answer on 2026-12-13: no).** A Guide
  figure is built twice, for the Console and for its file. Built once
  and drawn in both places, PBMC3k's steps took 35.7 s where they took
  37.3 and 37.8, and five of its six saved figures changed: 0.9 to 6.3%
  of their pixels, the whole layout shifted a little, because a figure
  built for the Console's device measures its text for that device. Two
  runs of the unchanged build gave the same six files byte for byte. A
  saved figure is a result, so the change was taken out again.
- **The compiler's settings: tried, not changed.** The release build
  uses the compiler's plain settings. Built once with link-time
  optimisation across crates and one code unit (`lto = "thin"`,
  `codegen-units = 1`), the app is 105 MB where it is 134 and sandhilld
  52 MB where it is 69, and nothing measured is faster: the window on
  screen at 350 ms against 347 (two rounds of 12 launches each), a
  project ready at 313 ms against 317, a Guide request 9.7 ms against
  9.8, a page of a table's rows 8 ms both, a search of the table 57 ms
  both, the Python Guide's request 5.7 ms both. The waits that are left
  are R's, Python's and macOS's own work, not Sandhill's code. The app's
  whole build took 13 min 20 s where it takes 4 min 7 s, and sandhilld's
  8 min 50 s (its ordinary whole build was not timed by itself; its last
  step alone takes 2 min), and every push builds both. So the settings
  stay as they are; a smaller download is the one thing they would
  give.

### Phase 4 on the lab server

- **HOMER's ask.** In four runs of ENCODE's ATAC-seq its 32
  nearest-gene steps each used one processor (99 to 100% of one) and
  17.7 to 17.8 GB whatever the number of peaks, and nf-core asks 6
  processors and 36 GB for each, so three ran at a time. ATAC-seq's now
  ask for 1 and 24 GB for the first try and nf-core's 36 GB for a second
  (`files::HOMER_ASK`). HOMER's command gets `-cpu 1` where it had
  `-cpu 6`.

  The run of phase 2's gate again, the same way (a test sandhilld with
  its own home in a fresh folder on the data disk, the index built,
  `tools/perf/server_run.py`): Nextflow's start to its end 2 h 45 min
  (164.7 min) where it was 2 h 56 min (176.4), 181 steps, none failed
  or tried again. The eight HOMER steps asked 1 processor and 24 GB
  and used 17.5 to 17.7 GB, 9 to 10 minutes each as before; up to four
  ran at once, and the run's end now waits for the last peaks and one
  HOMER step after them. Not all 12 minutes are HOMER's: the twelve
  sorts took 58 minutes of work where they took 81, on a disk that had
  less to read that day (65 GB read against 181). From the alignments'
  end to the run's end it was 94 minutes where it was 104. The server's
  most memory in use was 89 GB of 132, as in the gate run.

  **The same peaks.** All 23 peak files are the same, byte for byte, as
  the analysis of 2026-12-06 that the runs of phase 2 matched
  (`tools/perf/same_peaks.sh`), and Read quality is the same bytes as
  the gate run's. HOMER's own tables differ from that analysis in 23 to
  51 rows of each (of 62,117 to 145,309), inside the 22 to 80 that any
  two runs differ by; the peaks in them are the same.
- **ChIP-seq's HOMER (2026-12-14).** ENCODE's human CTCF from the
  ChIP-seq Guide's phase 1: two replicates and two input controls each
  for GM12878 and K562. The Guide ran the pinned nf-core/chipseq on
  30 processors on the data disk, with the copied BWA index resealed
  and the container images ready.

  Each baseline annotation asked for 6 processors and 36 GiB and ran
  with `-cpu 6`. All five used 99.9% of one processor. ChIP-seq now
  shares `files::HOMER_ASK` with ATAC-seq. Each annotation asks for 1
  processor and 24 GiB and runs with `-cpu 1`. A retry uses nf-core's
  memory rule of 36 GiB times the attempt number. The pinned CUT&RUN
  pipeline has no HOMER annotation step.

  | Annotation | Peak memory before → after (GB) | Time before → after (min) | One processor used before → after (%) |
  |---|---:|---:|---:|
  | GM12878 replicate 1 | 16.8 → 16.7 | 9.7 → 10.1 | 99.9 → 100.1 |
  | GM12878 replicate 2 | 17.3 → 16.7 | 9.4 → 9.5 | 99.9 → 99.8 |
  | K562 replicate 1 | 17.4 → 17.4 | 9.3 → 9.7 | 99.9 → 100.0 |
  | K562 replicate 2 | 17.5 → 17.4 | 9.5 → 9.5 | 99.9 → 99.9 |
  | CTCF consensus | 17.5 → 17.5 | 9.4 → 9.3 | 99.9 → 99.9 |

  Nextflow's report went from **47 min 54 s to 44 min 11 s** (3 min
  43 s shorter). All 236 tasks in each run completed on their first
  attempt. The traces (`tools/perf/pipeline_trace.py`) show up to four
  HOMER annotations running together, up from three. The last alignment
  also finished 1.5 minutes earlier in the second run, before HOMER ran.

  **The same peaks.** The four samples' peaks and summits, the 58,610
  consensus regions and Sandhill's regions were identical by checksum
  (`tools/perf/same_peaks.sh` covered 15 files, of which 13 matched).
  The other two were the featureCounts and Sandhill count tables. The
  tables listed samples in a different order, and every count matched
  after lining up the columns by sample name. HOMER's tables had the
  same peaks, with 7 to 20 annotation rows differing per table.

- **The review's time estimate.** ATAC-seq's was a first guess: half an
  hour for each GB of compressed reads on 14 cores, and an hour and a
  half for BWA's index. From the measured runs it is 950 seconds for
  each GB on 14 cores, more cores than 30 promising nothing more, and 40
  minutes for the index (38.2 and 38.9 measured, on one processor
  whatever the server has). For ENCODE's 18.6 GB the review said 9.6
  hours on 16 cores and, since phase 2, 5.8 hours on 30 ("about 6
  hours" in the review's words); it now works out 2 h 57 min ("about 3
  hours"; the run took 2 h 56 min) and, on 16 cores, 4 h 58 min (4 h 40
  min measured before the gene-body matrix was left out). The
  40 minutes also show where the index is named: the review's "…of it
  building the BWA index", the run page's "Building the BWA index…:
  about…" and "starts about… sooner" said an hour and a half, for
  ChIP-seq too, which builds the same index. ChIP-seq's, CUT&RUN's and
  Bulk RNA-seq's own estimates are unchanged.

### Tests, and what was not done

- **The full test runs**, once at the end, with the test daemon in
  place: the workspace's 1,540 tests, 1,539 passed and 14 are marked to
  be left out; the one that failed is `measures_this_machine`, which
  reads the processor's use over 0.4 s and read none while the other
  tests ran, as it did once in phase 2; alone it passed three times of
  three. The app's 1,264 tests all passed (1 marked to be left out).
  The format check and clippy are clean on both.
- **Not looked at in the window by a person.** The pictures and the
  selection checks were taken by the check aid from a test app with its
  own home, on the main display.
- **The frame rates on an unlocked screen** (phase 3, item 4) waited
  for the time Juanjose named (Q1265); measured on 2026-12-13, below.
- **One slip to own:** to compare the old build's selection I sent it
  the check aid's `copy`, which puts the selection on the Mac's own
  clipboard: 81 characters of the airway table replaced whatever was on
  it. The new `selected` command exists so that this isn't needed again.
- Phase 4's server runs covered ENCODE's ATAC-seq and human CTCF
  ChIP-seq. The ChIP-seq and CUT&RUN review estimates still scale with
  the cores past what was measured.
- The server's test folder was deleted by its path and the test daemon
  stopped by its id; Juanjose's Sandhill there was only read.

The page for Juanjose, in Chinese, with the numbers and two questions
(Q1282, the kernel as its notebook opens; Q1283, each figure drawn
once; both answered no on 2026-12-13):
`docs/design/ui/performance/phase-3-4-page.html`.

## Measured: the frame rates on an unlocked screen (2026-12-13, Q1265)

Juanjose named the time on the evening of 2026-12-13: the screen
unlocked and the U28H75x free. Right after the still marks' cost check
(`docs/design/static-running-mark-plan.md`, Q1296), in the same unlocked
time (19:33 to 19:35), on the release build of main at a0f55bfb (the
still marks in): a new throwaway home and its own test daemon, the
window 1,650 × 962 points in front on the U28H75x (60 Hz), Dark, Glass
off, the right column hidden. The screen's lock was read every 2
seconds and stayed unlocked throughout.

**The Signal tab, dragging eight tracks: 60.** A made-up Bulk ATAC-seq
analysis on record (laid out as `crates/daemon/tests/signal.rs` lays one
out) with eight sample tracks, each a copy of the daemon tests' piece of
ENCODE's K562 ATAC-seq (human, chrX 48–50 Mb), shown as Every sample at
GATA1 (chrX:48,762,001–48,806,000, 44 kb): nine rows with the group's
mean. The check aid's `signal drag 5` and `signal hand-drag 5 900 400`,
three times each, as the genome browser plan measured them on a debug
build (59.9 to 60.0, `docs/design/done/genome-browser-plan.md`).

| Drag, 5 s, three times | Frames a second | Each row drawn a second | Gaps: median, 95%, longest |
|---|---:|---:|---|
| The view moved once a display frame | 59.8, 59.6, 59.8 | 59.8, 59.6, 59.8 | 16.7 ms, 16.7 ms, 30 to 40 ms |
| The mouse held on the tracks, moved once a display frame as the system posts it | 59.4 each time | 59.2 each time (296 moves followed) | 16.7 ms, 16.8 ms, 36 to 47 ms |

**The cell map, zooming 2 million cells: just under 60.** The check
aid's `cellmap made-up 2000000` (two million made-up human blood cells,
1,996,000 with a position and drawn, read through the same code as a
session's), then `cellmap sweep`: zooming in and out over the middle as
a pinch does, counting the frames the graphics card drew.

| Sweep | Frames a second | Gaps: median, 95th, longest | Gaps over 25 ms |
|---|---:|---|---:|
| 5 s, three times | 58.8, 59.2, 59.4 | 16.6 to 16.7 ms, 19.1 to 19.7 ms, 33 to 50 ms | 5, 4, 3 |
| 6 s, twice | 58.7, 59.2 | 16.7 ms, 18.5 to 19.0 ms, 33 to 66 ms | 5, 5 |

About 3 to 5 frames in 300 came a refresh late. The cell map plan's
trial with four buffers (2026-12-04, nothing compiling, load about 2)
zoomed at 60.0 (and turned by itself at 59.5 and 60.0), every gap
16.7 ms but two as the first turn started. This time other programs were busy too: a WebKit GPU process
at about 12% of a core, Ghostex, and system services. They share the
graphics card and the window server, and that may be what took the odd
refresh, but the map wasn't measured again on a quiet Mac, so it isn't
known.

**The metro map: nothing to check.** Its travelling dots are gone
(Q1295), so there is no 30 a second left: in the still marks' check
just before, the run page and the Pipeline map tab drew 0 frames a
second.

The page for Juanjose, in Chinese, with these numbers and the still
marks': `docs/design/ui/static-running-mark/measured.html`.

## Questions for Juanjose

- **Q1260. The goal.** 100 times overall is not reachable. Aim instead
  at the measured waits above, each with its gate? Recommended: yes.
  **Answer (Juanjose, 2026-12-12):** yes, the measured slow spots one
  by one, each with its acceptance number.
- **Q1261. What first.** After phase 0, start with This Mac's Guides
  (phase 1), the lab server (phase 2) or the window (phase 3)?
  Recommended: This Mac's Guides, because it holds the largest wins
  (the lock and the Quality check) and the smallest risk to runs that
  take hours.
  **Answer (Juanjose, 2026-12-12):** This Mac's Guides (phase 1), after
  phase 0.
- **Q1262. The server's processors.** Let a pipeline use all but two of
  the server's processors (30 of 32) and no longer at most 16, so two
  alignments run at once? Recommended: yes, judged by phase 2's gate
  run. It leaves less of the server for other people while a run lasts.
  **Answer (Juanjose, 2026-12-12):** yes, 30 of the 32, judged by the
  acceptance run. It waits with phase 2.
- **Q1263. The server's fast disk.** May Sandhill try, in one test run,
  keeping Nextflow's work folder on the server's solid-state disk (1.7
  TB free) instead of beside the project on the spinning disk?
  Recommended: yes, as a trial only, and adopted only if the run is at
  least a fifth shorter. It means work files outside the project's
  folder, which Sandhill has avoided so far.
  **Answer (Juanjose, 2026-12-12):** yes, try it once, and adopt it
  only if the run is at least a fifth shorter. It waits with phase 2.
- **Q1264. The Quality check.** Keep the doublet finder and its results
  exactly, and only make its slow step fast (4 to 9 times)? Or also
  check the samples side by side, which is faster still on 16 samples
  but needs several GB of memory per sample at once? Recommended: the
  first, then look again with phase 0's numbers.
  **Answer (Juanjose, 2026-12-12):** only the slow step made faster,
  with the method and the results exactly unchanged.
- **Q1265. The screen.** The frame rates need the Mac's screen unlocked
  for about ten minutes while a test window draws on the main display.
  May phase 0 do that, at a time Juanjose names? Recommended: yes.
  **Answer (Juanjose, 2026-12-12):** yes, at a time he names; not
  before he has named it. **Done** on the evening of 2026-12-13, at the
  time he named: "Measured: the frame rates on an unlocked screen".
- **Q1269. The Quality check's time.** It runs 3.4 to 3.6 times faster
  with every cell's result the same, but short of the plan's 15 s and
  75 s, and what is left is the doublet finder's own work. Accept
  today's numbers as its gate, also check the samples side by side, or
  undo the change? Recommended: accept today's numbers.
  **Answer (Juanjose, 2026-12-12):** accept today's numbers as the
  Quality check's gate: 18.5 s for PBMC3k and 104.4 s for Kang 2018.
- **Q1270. The single-cell report.** Time the report and draw what it
  would look like placing the figures its steps saved, for his
  approval, or leave it as it is? Recommended: time it, then draw it.
  **Answer (Juanjose, 2026-12-12):** time the single-cell report first,
  then draw the change for him to approve. Nothing is built for the
  report before he approves.
- **Q1271. The single-cell report (the R Guide).** Keep it as today, or
  place the figures the steps saved, with the gate above? Recommended:
  place them.
  **Answer (Juanjose, 2026-12-12):** the R Guide's report places each
  step's saved figures instead of running the steps again.
- **Q1272. Slides and scripts.** The Bulk Guides' Report step also
  writes slides, the methods to paste and a script per figure. For the
  single-cell report, only the report this time, or those too (a much
  larger piece, with its own plan and drawings)? Recommended: only the
  report.
  **Answer (Juanjose, 2026-12-12):** only the report this time, no
  slides or per-figure scripts.
- **Q1273. The Python Guide's report.** The R Guide first and the
  Python one asked again once it can be timed, both at once, or the R
  Guide only? Recommended: the R Guide first.
  **Answer (Juanjose, 2026-12-12):** the R Guide first; ask about the
  Python Guide again once it can be timed.
- **Q1274. The single-cell Pathways figure.** Have the Guide save one
  figure for each direction, as today's report draws them, and place
  those; keep today's way for Pathways alone (that step would still be
  drawn again when the report is made); or place the cramped figure as
  it is? Recommended: the Guide saves one for each direction.
  **Answer (Juanjose, 2026-12-12):** the Guide also saves Pathways as
  one figure for up and one for down, and the report places those.
- **Q1275. Kang's report tables.** They are now the Guide's own saved
  numbers and differ from the old report's, which came from its second
  run. Accept that, hold the change until the cause is found, or undo
  it? Recommended: accept.
  **Answer (Juanjose, 2026-12-12):** yes, the report should show the
  numbers the Guide saved.
- **Q1276. A second run of Clusters outside the Guide.** With several
  samples integrated it groups the cells slightly differently from the
  Guide's run. Look into why, as its own small piece of measuring with
  no code changed, or leave it noted? Recommended: look into it.
  **Answer (Juanjose, 2026-12-12):** yes, find out why, as its own
  piece of work, by measuring only.
- **Q1277. Clusters and the matrix library.** Say it and record it
  (methods name the library and threads; the report and `steps.R` say a
  run elsewhere can move about one cell in a hundred), also start the
  Guide's session with R's own library, both, or leave it?
  Recommended: say it and record it.
  **Answer (Juanjose, 2026-12-12):** say it and record it; change no
  numbers.
- **Q1278.** Juanjose chose phase 2, the lab server, next (2026-12-12).
- **Q1279. The alignments' memory ask.** Two alignments only run side by
  side if each asks for less than nf-core's 72 GB; ATAC-seq and ChIP-seq
  now ask 36 GB for the first try. Keep it, or undo it and keep only the
  30 processors (about 17 minutes more on the gate run, which would then
  miss 3 hours)? Recommended: keep. Asked on 2026-12-13.
  **Answer (Juanjose, 2026-12-13):** keep the alignments' first ask at
  36 GB.
- **Q1281.** Juanjose chose both phase 3 (the window) and phase 4
  (small things), with HOMER's ask and the review's time estimate from
  the report of phase 2 (2026-12-13).
- **Q1282. The kernel as its notebook opens.** The first Run of a
  notebook waits for its kernel: 1.7 s for Python, 0.4 s for R. Started
  as the notebook opens, the first Run answers in milliseconds, but the
  kernel's capsule and the Files pane's dot light up on open, the
  Console's rule of 2026-11-13 needs a new answer (does the Console move
  to a notebook as it opens?), and every notebook opened keeps a kernel
  of about 100 MB until it is shut down. Leave it as it is; start it
  but keep the Console where it is until the first Run; or start it and
  move the Console too? Recommended: leave it as it is. Asked on
  2026-12-13.
  **Answer (Juanjose, 2026-12-13):** no, leave the kernel as it is now.
- **Q1283. Each figure drawn once.** Building a Guide figure once for
  both the Console and its file saves about 2 of PBMC3k's 37 s of steps,
  and one of the two then differs a little from today's (0.9 to 6.3% of
  the pixels, the layout shifted). Leave it; keep the saved files as they
  are and let the Console's picture differ; or keep the Console's and let
  the saved files differ? Recommended: leave it. Asked on 2026-12-13.
  **Answer (Juanjose, 2026-12-13):** no, don't draw each figure only
  once.
