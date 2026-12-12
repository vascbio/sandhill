# Making Sandhill faster: the measurements and a plan

Status: written on 2026-12-11 for Juanjose's request to make Sandhill
100 times faster. He chose to measure everything first (Q1257). Nothing
in the product was changed for the plan itself. Juanjose answered
Q1260–Q1265 on 2026-12-12 (the answers are under each question at the
end): phase 0 and then phase 1 are built first; phases 2 to 4 wait.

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
  in, and Q1265 asks for a time to repeat them.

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
which is the locked screen's pace, not Sandhill's.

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
   and the cell map, 30 for the metro map.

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
  and the frame rates (waiting for the time Juanjose names, Q1265).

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
  before he has named it.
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
