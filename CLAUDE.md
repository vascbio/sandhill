# Working on Sandhill

Sandhill is a Mac-native IDE for R/Python bioinformatics. Read `docs/design.md`
before making architectural changes; it records the decisions and why.

## Who you work for, and how
Juanjose owns Sandhill and decides what gets built. Juanjose is new to GitHub words
like PR and CI.
- Talk plainly, with no jargon; explain a term when you must use one.
  Reply in the language Juanjose writes in (sometimes Chinese).
- No builds of the Mac app unless Juanjose asks for one. A build Juanjose asks for
  is put together in place as `app/target/release/Sandhill.app`, beside
  the program it is made from; make no other build folders (Juanjose,
  2026-11-21).
- No tests or experiments that weren't asked for. When Juanjose is only asking
  or exploring, answer from what you know instead of running things.
- Checks and test runs on real data use human data only; never test other
  species, your own reference files or mouse (Juanjose tests mouse himself)
  (Juanjose, 2026-11-28).
- Before a big change, write a plan and wait for Juanjose to approve it (Juanjose
  may change it). Small fixes Juanjose asked for need no plan.
- Design and building are separate steps; design answers go into the
  design docs below.
- Commit as work is done, but push to GitHub only when Juanjose asks or a
  batch of changes has built up, not after each small change: every push
  runs about 45 minutes of checks (Juanjose, 2026-11-14).

## Design docs
- `docs/design.md`: architecture decisions and why (read before changing it).
- `docs/design/bioinfo-ide-framework.md`: the original design for the whole
  IDE: goals, server and kernels, Projects, panes.
- `docs/design/agents-v2-plan.md`: the AI agents plan (chat pane, Claude
  Code and Codex, @ and # mentions).
- `docs/design/gpui-plan.md`: the plan for the move to GPUI.
- `docs/design/done/nsh-rewrite-plan.md`: the rewrite of the Mac app on nsh,
  switched over on 2026-11-26.
- `docs/design/done/welcome-back-plan.md`: Welcome back as the window
  Sandhill starts on, with Recent and Start an Analysis, undoing the move
  of 2026-12-01 into the main window; approved by Juanjose and built on
  2026-12-06. Drawings in `docs/design/ui/welcome-back/`.
- `docs/design/look-refresh-plan.md`: the look and feel refresh (calmer
  conversations, message box, panes, popups and motion), answered by Juanjose
  on 2026-11-26; next to be built. Drawings in
  `docs/design/ui/look-refresh/`.
- `docs/design/quarto-page-plan.md`: Quarto documents as one page with
  results under each chunk, approved by Juanjose on 2026-12-04; built in
  phases. Drawings in `docs/design/ui/quarto-page/`.
- `docs/design/cell-map-plan.md`: the cell map, a UMAP of the object in a
  session drawn by the Mac's graphics card, in a tab beside the documents,
  approved by Juanjose on 2026-12-04; built in steps, step 0 a measured
  trial. Drawings in `docs/design/ui/cell-map/`.
- `docs/design/less-code-plan.md`: the plan to remove code and files that
  Sandhill does not use, approved by Juanjose on 2026-12-04.
- `docs/design/property-tests-plan.md`: property tests for past bugs
  and the rules the code relies on, approved by Juanjose on
  2026-12-05; built in phases.
- `docs/design/report-slides-plan.md`: the Report step's slides and
  scripts, and the report placing the figures the steps saved instead of
  running them again, for the Bulk RNA-seq and ATAC-seq Guides; approved
  by Juanjose on 2026-12-06 (Q807–Q812). Drawings in
  `docs/design/ui/report-slides/`.
- `docs/design/done/remove-plots-pane-plan.md`: taking the Plots pane
  out of the right column, each plot staying where it was drawn and
  opening in the plot window; approved by Juanjose on 2026-12-07
  (question 847, with Q821–Q826) and built the same day. Drawings in
  `docs/design/ui/remove-plots-pane/`.
- `docs/design/done/experiment-design-plan.md`: Experiment design, a first
  step of the Bulk RNA-seq and ATAC-seq Guides, used before sequencing:
  it suggests how to prepare the samples and what to ask the sequencing
  facility for, each suggestion with its source, and writes the
  facility's sheet; approved by Juanjose on 2026-12-07 (Q840–Q845);
  built in three phases the same day, Bulk RNA-seq first, then the
  answers carried into the later steps and Bulk ATAC-seq (Q878, Q882).
  Drawings in `docs/design/ui/experiment-design/`.
- `docs/design/figure-options-plan.md`: options for the figures of the
  Bulk RNA-seq and ATAC-seq Guides (colours for the whole project, with a
  colour-blind safe choice, and each figure's labels, text size, axes and
  titles), set in the step and carried into the report, slides and
  scripts; approved by Juanjose on 2026-12-07 (Q831–Q835, question 864);
  built in phases. Drawings in `docs/design/ui/figure-options/`.
- `docs/design/motifs-against-the-genome-plan.md`: the Bulk ATAC-seq
  Guide's Motifs step also tests every motif in 20,000 open regions
  against the rest of the genome, with its own figure and table, so a
  factor open everywhere (FOXA1 in LNCaP) shows; approved by Juanjose on
  2026-12-07 (Q903–Q908). Drawing in
  `docs/design/ui/motifs-against-the-genome/`.
- `docs/design/done/genome-browser-plan.md`: a genome browser inside Sandhill
  for the Bulk ATAC-seq Guide's phase 3, in place of Open in IGV: a
  Signal tab drawn by Sandhill, the daemon reading the bigWig tracks;
  approved by Juanjose on 2026-12-07 (Q940–Q947) and built on
  2026-12-08 in five phases: a measured trial (phase 0 on 2026-12-07),
  the Signal tab, the changed regions, the figure, and Copy the Tracks
  to This Mac with the gene file's row, Recent and the notification.
  Drawings in `docs/design/ui/genome-browser/`.
- `docs/design/done/guide-side-columns-plan.md`: more room for the
  Guide's open step: the right column (a finished step's checks and
  What to look at) narrowed from 40% to 30% of the step and starting
  at the step's title, so the middle column's text no longer runs into
  it, and figures that grow with the middle column, two to a row, each
  at most 560 points; approved by Juanjose on 2026-12-07 (Q919, Q920),
  after he turned down the first round's four layouts the same day,
  with the immunofluorescence Guide's notes column moved to the same
  30% rule, and built the same day. Drawings in
  `docs/design/ui/guide-side-columns/`.
- `docs/design/done/running-indicator-plan.md`: showing that the Guide or
  the Console is at work: one working spinner (still under Reduce
  Motion); a running step turns in the step list and its footer shows
  the time so far, "last time" and Stop, never the warning triangle;
  the Console's prompt turns, with "running 48s" and "took 1m 56s", and
  so does its tab while the Terminal or Jobs is in front; thin bars for
  counted phases and on the counting pages; approved by Juanjose on
  2026-12-07 (Q925–Q927) and built the same day. Drawings in
  `docs/design/ui/running-indicator/`.
- `docs/design/done/look-shadcn-compare-plan.md`: Sandhill's look
  beside shadcn-nsh's Apple theme, part by part, and six changes picked
  from it (Dark's popups lighter, one focus ring, the arrow over
  controls, one labelled button with a pressed look, half-point lines,
  an off switch that shows); approved by Juanjose on 2026-12-08
  (Q960–Q966) and built the same day in that order. Drawings in
  `docs/design/ui/look-shadcn-compare/`.
- `docs/design/done/look-shadcn-compare-2-plan.md`: Sandhill's look beside
  shadcn-nsh's Apple theme again, at v0.20.0 (`ef7fe7f5`): what changed
  since `537c398b`, what nsh 0.10.0 can draw (Mac materials, macOS 26
  glass), and four candidates (A, lines as the Mac's own separator; B,
  one track for the slider; C, the old Kit edge colour retired; D, glass
  menus, not recommended); written on 2026-12-16, answered the same day
  (A, B and C adopted, D not) and built the same day in that order.
  Pictures, the questions page and the proof page (`built/`) in
  `docs/design/ui/look-shadcn-compare-2/`.
- `docs/design/chip-cut-plan.md`: ChIP-seq, CUT&RUN and CUT&Tag as one
  Guide with the method chosen up front, on nf-core/chipseq and
  nf-core/cutandrun, with controls, antibodies and the spike-in
  question; approved by Juanjose on 2026-12-08 (Q973–Q987, every
  recommendation); built in phases, ChIP-seq first; phase 0 (the
  runner's one record per pipeline, and both pipelines tried on the lab
  server) built on 2026-12-08; phase 1 (ChIP-seq's peaks on one server,
  to Read quality, with its screens approved as drawn, Q1006–Q1012)
  built on 2026-12-08 and run on ENCODE's CTCF and H3K27me3 by
  2026-12-09, passed with its answers (Q1106–Q1112); phase 2 (the
  Guide after Read quality: peaks gained and lost, Motifs for factors
  only, the changed peaks in the Signal, the report's methods) built on
  2026-12-09 and run on LNCaP's androgen receptor; phase 3's changed
  screens (CUT&RUN and CUT&Tag to Read quality) drawn on 2026-12-09 and
  asked as Q1187–Q1189. Drawings in `docs/design/ui/chip-cut/`.
- `docs/design/western-qpcr-plan.md`: Western blot and RT-qPCR as two
  Guides that run on This Mac: lanes, bands and loading controls from
  the imager's own pictures, and plates, blanks, reference genes and
  relative expression from the PCR machine's export; written on
  2026-12-08 and approved by Juanjose the same day (Q1016–Q1034, every
  recommendation; his lab uses a LI-COR Odyssey and a Bio-Rad CFX);
  built in phases, RT-qPCR first: phase 1 (the plates and their checks,
  Q1052–Q1056) and phase 2 (reference genes, Compare groups, the
  Report, Q1060) built on 2026-12-08; phase 3 (Western blot's
  pictures, lanes and bands, Q1088) and phase 4 (its answer: Normalise,
  Compare groups, the blot for a figure and the Report, Q1123) built on
  2026-12-09; the hand-downloaded sets' gates run the same day (Starost's
  correlation missed on EGFR's broad band; Q1140–Q1143), and Bands'
  "whole band" choice built for it (Q1155); phase 5 (Experiment design
  for both, calibrating between plates, the linear range, RDES) drawn on
  2026-12-09, approved as drawn (Q1158–Q1164) and built the same day (the
  layout read back well for well; the linear range's public gate waits
  for Q1143). Drawings in `docs/design/ui/western-qpcr/`.
- `docs/design/stats-graphs-plan.md`: statistics and graphs for bench
  data, the way GraphPad Prism is used (a small table typed or pasted,
  a test chosen from the design, a figure with its marks), in Explore a
  Table and on one engine with the Guides' Compare groups; written on
  2026-12-08 and approved by Juanjose the same day (Q1065–Q1078, every
  recommendation); built in phases: phase 0, a measured trial (the known
  answers, the engine's first piece, Q1078's words; its questions
  Q1084–Q1087, Q1097, Q1098), built on 2026-12-09; phase 1's changed
  screens drawn and approved on 2026-12-09 (Q1100–Q1105, every
  recommendation) and phase 1 (groups: New Table…, the grid, Compare
  Groups, TIFF and the journals' widths for every figure, the script)
  built the same day, waiting for Juanjose's test on a table of his
  lab's; the rest of phase 1 (Q1125, Q1126) built the same day, and
  several measures in one table, drawn, approved (Q1129–Q1132, every
  recommendation) and built the same day; phase 2 (the Guides on the
  engine, two things varied, the same subjects again, repeats inside
  samples) started on 2026-12-09 (Q1139), its screens drawn, approved
  (Q1146–Q1153, every recommendation) and built the same day: the
  image, RT-qPCR and Western blot Guides' Compare groups on the engine
  behind the gates, Explore This Table, two things varied, nlme's mixed
  model for gaps, wells and the same subjects; phase 3 (X and Y: a line
  and a correlation, dose and response, the other curves, a standard
  curve with unknowns read off) started on 2026-12-09 (Q1173), its
  screens drawn, approved (Q1174–Q1180, every recommendation) and built
  the same day: the curves fitted to each experiment and compared, a
  line and a correlation, a standard curve with its samples read off,
  on R's own nls, behind NIST's, Anscombe's and PC-3's known answers,
  and tried by Juanjose on a table of his lab's (Q1193); phase 4 (Time
  to an event, and Counts) started on 2026-12-09 (Q1191), its screens
  drawn, approved (Q1194–Q1200, every recommendation) and built the same
  day: Kaplan–Meier curves, the log-rank test and Cox's hazard ratio on
  R's survival, Fisher's exact test and chi-square with the shares first,
  each pair with Holm's, behind Freireich's, lung's, the tea's, the
  twins', Agresti's and Fleiss's known answers; phase 5 (panels, and
  what was left) started on 2026-12-10 (Q1204), its screens drawn,
  approved (Q1208–Q1215, every recommendation) and built the same day:
  the figure page (four panels at 183 mm, every word 7 pt as read back
  from the PDF), every layout back to Groups side by side, counts or
  measurements asked, survival in matched pairs, the Statistics kit's
  note beside the mixed model and the SuperPlots' words; an Explore
  session saved as one file to send, its folder kept (Q1217), drawn on
  2026-12-10, approved (Q1220–Q1225, every recommendation) and built the
  same day: Save as One File…, `.sandhill-session` declared in the
  bundle with its icon, a file opened as a copy in Sandhill's own storage,
  the same file opened again going back to its copy.
  Drawings in `docs/design/ui/stats-graphs/`.
- `docs/design/metro-map-plan.md`: a metro map of the pipeline as the
  run's progress, from nf-core's own map, on the run page and in a tab;
  written on 2026-12-09 and approved by Juanjose the same day
  (Q1090–Q1096; a small map for the quick count too); built in phases:
  phase 0, a measured trial, ended on 2026-12-09 (the dots as nsh views
  at 30 frames a second, Q1154); phase 1, the map on the Bulk RNA-seq
  run pages, built on 2026-12-09 and checked on a real human run on the
  lab server; phase 2, the Pipeline map tab and the stations' hover box
  and popup with each sample's state, time and Log (Q1095), built on
  2026-12-09 (Q1166), with the popup on the quick count's small map too
  (Q1181); phase 3, the Bulk ATAC-seq map (Sandhill's own map of
  nf-core/atacseq laid out by nf-metro, each sample's and each group's
  line), built on 2026-12-09 (Q1182) and checked on a real human run on
  the lab server; phase 4, the ChIP-seq map (each sample's and each
  control's line), built on 2026-12-09 (Q1201) and checked on a real
  human run on the lab server; phase 5, the CUT&RUN and CUT&Tag map (one
  map for both methods, its legend naming which; SEACR or MACS2 by the
  controls), built on 2026-12-11 (Q1243) and checked on a real human run
  on the lab server; the maps' empty space measured, drawn and asked on
  2026-12-13 (Q1308–Q1312, every recommendation) and built the same day:
  Sandhill's three maps three boxes in a row and packed round their
  stations by `tools/metro-map/pack.py`, Bulk RNA-seq's as nf-core drew it,
  the map filling the page's column (at most 2 points per unit, 560 tall,
  names growing to 16 points), the tab's map across the top with its
  legend line and the rows under it, − + and Fit always in the bar.
  Drawings in `docs/design/ui/metro-map/`.
- `docs/design/performance-plan.md`: where Sandhill's time goes,
  measured on a release build with human data, and what to make faster:
  100 times overall is not reachable, so each measured wait is removed
  in turn with its own measured gate; written on 2026-12-11 (Juanjose
  chose to measure first, Q1257) and answered on 2026-12-12
  (Q1260–Q1265): phase 0 (meters) and phase 1 (This Mac's Guides) built
  on 2026-12-12 and measured before and after: a new connection no
  longer waits for a running step, a Guide request's floor went from 98
  to 9.5 ms, and the single-cell Quality check runs 3.4 to 3.6 times
  faster with every cell's result the same, short of its time gate
  (accepted as its gate, Q1269); the single-cell report timed the same
  day (Q1270: making its page runs every step again, 38 s on PBMC3k and
  4 min 21 s on Kang 2018), its change drawn, approved (Q1271–Q1274,
  every recommendation) and built the same day: the R Guide's report
  places the figures its steps saved and runs no step (2.5 s and 4.1 s),
  and Pathways saves one figure for each direction; Kang's report tables
  are now the Guide's own numbers, which differ a little from the old
  report's second run (accepted, Q1275); the cause measured the same day
  (Q1276): inside Ark R finds Apple's Accelerate first and on its own
  Homebrew's OpenBLAS, and clustering after integration magnifies their
  last digits until about one cell in a hundred changes cluster;
  answered (Q1277: say it and record it, change no numbers) and built
  the same day: each single-cell step's methods name the matrix library
  and threads, and the report and `steps.R` say what a run elsewhere
  does after integration; phase 2 (the lab server, Q1278) built by
  2026-12-13: a pipeline run uses all but two of the server's processors,
  two BWA alignments fit side by side (each asks 36 GB at first, not
  nf-core's 72; kept by Juanjose, Q1279), ATAC-seq leaves out deepTools'
  gene-body matrix and keeps the one at gene starts, and the quick
  count's adding up reads the annotation with Perl: ENCODE's GM12878
  and K562 ATAC-seq went from 4 h 40 min to 2 h 56 min with the same
  peaks, the adding up
  from 65.9 to 8.0 s with the same tables; the work folder on the fast
  disk was tried and not adopted (14% shorter, under the fifth of Q1263);
  phases 3 and 4 (the window, small things; both chosen, Q1281) built on
  2026-12-13: a text output of more than 500 lines is drawn in pieces of
  50, only those near the screen laid out, looking the same and copying
  whole (39,377 lines held the window 303 ms and now 5, for 18 MB where
  it took 104); the Python Guide asks before sending its code (a request
  49 to 6 ms); the app begins its connections to This Mac as it starts
  (a project ready at 315 ms where it was 548); ATAC-seq's HOMER steps
  ask for the 1 processor and 24 GB they use (ENCODE's run 2 h 45 min
  where it took 2 h 56, the same peaks), and its review's time comes
  from the measured runs (2 h 57 min for a run of 2 h 56 min, where it
  said 5.8 hours); measured and found already cheap: the Guide page's
  rebuilds and the cells' clocks; tried and not adopted: the compiler's
  link-time optimisation (nothing faster, three times the build); asked
  and turned down by Juanjose on 2026-12-13: the kernel started as its
  notebook opens (Q1282: it stays as it is, started by the first Run)
  and each figure drawn once (Q1283: the saved figures would change);
  so phases 0 to 4 are built, and the frame-rate check on an unlocked
  screen was done on the evening of 2026-12-13 at the time he named
  (Q1265): the Signal tab drags eight tracks at 59.4 to 59.8 frames a
  second, the cell map zooms 2 million cells at 58.7 to 59.4, and the
  metro map no longer moves. The timing scripts are
  in `tools/perf/`. Its pages in `docs/design/ui/performance/`.
- `docs/design/agent-notifications-plan.md`: a macOS notification when an
  agent waits for you or a turn of a minute or more ends, only while you
  can't see its conversation, with a switch in Settings → General on by
  default; written on 2026-12-13 after Juanjose's answer to Q1302,
  answered (Q1305–Q1307, every recommendation) and built the same day.
  The AI pane's review, the fixes that followed (Q1298–Q1303) and the
  notifications' proof page (all 2026-12-13) are in
  `docs/design/ui/chat-review/`.
- `docs/design/agent-stop-edit-plan.md`: after Stop in the AI pane, taking
  the turn back, editing the message and sending it again, and editing an
  earlier message, after Juanjose's "已经发出去的信息强制打断后，能否回滚或者修改
  提示词重新提交" (2026-12-16): what Stop does today for Claude Code and Codex,
  what each allows at the installed versions (Claude Code's rewind and
  checkpoints, Codex's `thread/revert` and `thread/fork`), what happens to
  the files and to the R or Python session, and three behaviours; written on
  2026-12-16 and answered the same day (E1 B: the stopped turn stays, with
  Edit and Resend and Remove under it; E2 A: Edit under any of your
  messages; E3 A: no copy; E4 A: the files asked about, ticked; E5 A: a
  trial with the real agents first); Codex's trial run and passed the same
  day and Codex's part built the same day; Claude Code's trial (2.1.351)
  run that evening: its rewind menu can be driven by keys, but Claude Code
  forgets a rewind when it starts again unless a message was sent after
  it; he chose B the same day (Q1415: all three, the turn taken out again
  by keys whenever Sandhill starts Claude Code again); the message box stuck
  after Stop in a Claude Code conversation fixed first (his "先修",
  2026-12-16): its plan, section 16, written and approved the same day
  (S1 A, Q1417; S2 A, Q1418), built and run with the real Claude Code the
  same day (every Stop ended in under a second); then B built and run with the
  real Claude Code the same day (section 17): Edit and Resend, Remove and
  Edit by its rewind menu's keys, taken out again at each start, and a
  take-out after Claude Code has ended starting it again first.
  Drawings, today's pictures, the questions page and the proof page in
  `docs/design/ui/agent-stop-edit/`.
- `docs/design/static-running-mark-plan.md`: still marks for "working
  now" in place of the working spinner and the metro map's travelling
  dot, which made the window draw 60 and 30 times a second: the circle
  of a done step half filled in the busy colour (`step.running`), the
  running time from 1 second on one clock that ticks once a second, a
  still ring around a working station, nothing looping; approved by
  Juanjose on 2026-12-13 (Q1292–Q1296, every recommendation) and built
  the same day; measured that evening, unlocked, at the time he named
  (Q1296): on the Guide, the run page and the Pipeline map tab Sandhill
  went from 7.2–9.9% of one core to 1.2–1.4%, as with nothing on screen,
  and the window from 58–60 frames a second to one change a second
  where a time shows; on 2026-12-18 Juanjose made the mark a green dashed
  hollow circle, the done mark's colour and size, every cyan sign of work
  the same green, and the map's working stations solid green (its first
  section). Drawings, the
  measured page and the 2026-12-18 proof in
  `docs/design/ui/static-running-mark/`.
- `docs/design/ai-guide-plan.md`: the AI and the Guide together, after
  Juanjose's choice of A+B (Q1313), written and answered on 2026-12-13
  (Q1318–Q1330, every recommendation). Phase A, the AI sees the Guide,
  built the same day for the Bulk Guides: the agent's `guide_state` and
  `guide_suggest` tools, the Guide chip in the message box, Ask AI on
  each step, figure and warning (it fills the box and sends nothing),
  and a suggested change as a card in the Guide whose Apply changes the
  choices and runs nothing; the three faults found by reading were real
  and are fixed (the agent's Explore tools never reached the window, a
  guided analysis got Explore's instructions, a new conversation started
  with no chips). Checked on GEO's GSE52778 with a stand-in agent; no
  real agent was started in phase A. Juanjose started phase B on
  2026-12-16 and chose to measure Codex first. In Bulk RNA-seq, Codex
  now asks to run on the same Sandhill card in the Guide and the
  conversation. The Guide records the run in History and Methods.
  A notebook opens beside the Guide, and Add to Report… brings over
  one figure at a time. Claude Code's trial on 2026-12-17 found an
  additional permission question in Manual and Accept edits. Q1447
  chose Sandhill's Run card alone. Claude Code now has the same Bulk
  RNA-seq run, notebook and report controls. After
  Apply and before Run Again a step shows its choices and hides its old
  figures, as built (Q1334, 2026-12-14). Drawings, proof pictures and
  pages in
  `docs/design/ui/ai-guide/`.
- `docs/design/guide-calm-plan.md`: a calmer Bulk RNA-seq Guide page
  after Juanjose's "向导页面看起来有点乱" (2026-12-13): 19 things that
  make it look busy, each with its place in the code, and two options
  (A: each fact said once, fewer boxes, the explanation and passed checks
  folded; B: also a figure's buttons only under the pointer), with room
  for the AI entries of `docs/design/ai-guide-plan.md` (built); written on
  2026-12-14, answered the same day (Q1335–Q1340, all A: option A, in
  every Guide that uses the shared step page) and built the same day.
  Drawings, the questions' page and the proof page in
  `docs/design/ui/guide-calm/`.
- `docs/design/terminal-redesign-plan.md`: the Terminal's bars and tabs,
  after Juanjose's "第一行上面有大量空白区域，另外需不需要多标签？"
  (2026-12-14): the room above the first line measured in a test app
  (the Terminal's own tab row 28 points, padding 6, leftover height put
  above the first line 0 to 19.5, and 20 for a prompt's own blank line,
  which Sandhill never changes), three layouts (A: one bar, a tab only
  from two terminals on; B: one terminal and no tabs; C: two slimmer
  rows) and the rules each changes; written on 2026-12-14, answered the
  same day (Q1354–Q1358, every recommendation: A) and built the same
  day: "+" and, from two terminals on, their tabs in the Console,
  Terminal, Jobs bar, one terminal with no tab, tabs that don't fit
  folded into one capsule with a list, the lines drawn from the top so
  the leftover is under the last, and an ended shell's screen kept with
  New Terminal. Drawings, the measured pictures, the page and the
  before and after page in `docs/design/ui/terminal-redesign/`.
- `docs/design/find-changed-genes-plan.md`: Find Changed Genes' designs,
  batch handling and compressed files in Explore a Table (parts 1 and 2,
  approved by Juanjose on 2026-11-19), and part 3, the Guide's Find
  changed genes page redesigned after his "这个find changed genes页面有点乱"
  (2026-12-15): what makes it busy, pictured in a test app on GSE52778
  (the choices stay open while the step runs), and three options (A: the
  same page, each thing said once; B: four rows with menus; C: the choices
  at the left and their help at the right), answered the same day (F1–F7,
  every recommendation: option C) and built the same day in the Bulk
  Guides and Explore a Table. Drawings, the pictures before, the questions
  page and the proof page in `docs/design/ui/find-changed-genes/`.
- `docs/design/pathways-plan.md`: the Guide's Pathways step redesigned
  after Juanjose's "Pathways页面也太乱，按钮太多，需要重新设计"
  (2026-12-16): what makes it busy, the faults in his picture checked in a
  test app on GSE52778 (the choices shown are not what the results were
  found with; a dot plot with one side empty crowds its numbers; the bar
  plot's sides unnamed; the right column was the picture's edge), and three
  options (A: the same page, each thing said once; B: three rows with menus;
  C: the choices at the left and their help at the right, as Find changed
  genes); written on 2026-12-16, answered the same day (P1 C with Method a
  menu too, P2–P5 A) and built the same day, with PubOmixR 0.3.9's figures.
  Drawings, the pictures of today's page, the questions page and the proof
  page in `docs/design/ui/pathways/`.
- `docs/design/title-bar-usage-plan.md`: the title bar after Juanjose's
  "将AI面板里输入框下面的AI使用额度美化之后放到右边栏上面的标题工具栏里…所有胶囊保持在中间栏内"
  (2026-12-16): the projects and tabs kept inside the middle column, tabs
  that don't fit folded into one with a list (the Terminal's rule, kept
  as built, B1), and the AI usage moved from under the message box into
  the title bar over the right column, drawn in three looks in a test
  app, answered the same day (U1–U8, every first choice: A, a ring and
  the share left) and built the same day. Pictures, the questions page
  and the proof page in `docs/design/ui/title-tabs/` and
  `docs/design/ui/title-quota/`.
- `docs/design/rho-ideas-plan.md`: ideas borrowed from YuLab-SMU's Rho
  (AGPL-3.0: ideas only, in Sandhill's words), after Juanjose's
  "让线程把 Rho 的几个想法画出来给我挑" (2026-12-17): what Rho does, what
  Sandhill already has, and three ideas drawn in a test app with the Codex
  stand-in on GEO's GSE52778 (A, project notes in `.sandhill/notes.md`
  that the agent suggests sections for and every new conversation reads;
  B, a kept hand-over note; C, Sandhill's tools for agents he starts
  himself); written on 2026-12-17 and answered the same day (R1–R7 asked
  as Q1436–Q1442, A to every one): A, the project notes, with the agent's
  card and his Add to Notes, `notes_read` and the out-of-date marks;
  nothing for the hand-over note (Q1441 applied only if it was picked) or
  for outside agents (Q1442, not now); A built the same day and tested
  with the Codex stand-in (section 10). Drawings, the questions page and
  the proof page (`built/`) in `docs/design/ui/rho-ideas/`.
- `docs/design/agents-page-plan.md`: Settings → Agents and its sign-in
  again, after Juanjose's "登录界面也要重新设计" and "Claude登录为什么是terminal
  窗口" (2026-12-16): why Claude Code's sign-in stays its own screens
  (Anthropic's terms), what makes today's page and sheet unclear, each with
  its place in the code, a fault (changing Light/Dark during a sign-in loses
  it), and three options drawn in a test app with stand-in agents (A:
  today's boxes put right; B: rows, Sandhill's own pages around Claude
  Code's screens and Codex's sign-in through app-server, recommended; C: one
  list with the sign-in in the agent's row); written on 2026-12-16 and
  answered the same day (Q1420–Q1425, every recommendation: B, the sign-in
  state read when the page opens, Codex's sign-in through app-server,
  "Default" kept, the Light/Dark fault fixed first on its own); built in
  that order on 2026-12-16 and 2026-12-17 (saving any setting lost a
  sign-in, not only Light/Dark), with screen tests on stand-in agents; the
  finish at the folder question (Q1423 A) built in its own commit and
  passed his one real trial on his Mac on 2026-12-17 (Q1435).
  The page's first plan, of 2026-11-15, has the same name in
  `docs/design/done/`. Pictures, the questions page and the proof page
  (`built.html`) in `docs/design/ui/agents-page/`.
- `docs/design/experiment-groups-plan.md`: several unrelated experiments
  in one reads folder in the Bulk RNA-seq Guide, after Juanjose's question
  of 2026-12-17 and his choice of 按实验分组 (group by experiment): what
  happens today, why each experiment is analysed apart (tximport's adding
  up averages gene length over the samples imported together; DESeq2 fits
  one spread per gene from all its samples), the edge cases, and four
  options drawn in a test app (A: an Experiment column in Your reads,
  counted once, each experiment added up from its own samples and made
  into its own analysis beside the run; B: an Experiments step after Read
  quality; C: one analysis with the experiments as tabs; D: today's way);
  written on 2026-12-17 and answered the same day (Q1448–Q1455, A to every
  one); phases 1 and 2 built the same day (section 13) and checked on the
  lab server with GSE52778's airway and GSE147507's NHBE counted as one
  run: each experiment's table equal to tximport on its own samples, and
  the made airway analysis's changed genes 98 of 99 the same as airway
  counted alone; the experiments' analyses from the full pipeline's counts
  built too, tested on its file layout, not on a real nf-core run; phase 3
  (Into the Plan…, the "how alike" figure) drawn and approved on
  2026-12-21 (Q1551–Q1555, all A, section 14) and built the same day:
  the folded similarity figure, a choice of waiting plans and exact
  sample IDs, and Continue on… to the counting device. Checked on
  human airway counts: the existing plan opened on Your samples, and
  the counts and paired differential results matched the standalone
  experiment byte for byte.
  Drawings, questions and proof in `docs/design/ui/experiment-groups/`,
  with phase 3's drawings and questions in `phase-3/` and its finished
  screens in `phase-3/built/`.
- `docs/design/ai-pane-kokonut-plan.md`: the AI pane after KokonutUI's
  AI components (MIT; its paid Pro set not used), after Juanjose's
  "ai控件能否做成这个网站里的 https://kokonutui.com/docs/ai" and
  "希望外观尽量使用kokonutui，之前的UI不好看" (2026-12-18): every feature he
  chose kept, three options drawn in a test app with the Codex stand-in on
  GEO's GSE52778 (A, KokonutUI throughout, recommended; B, KokonutUI where
  no settled decision changes; C, only the new pieces), ten settled look
  decisions A changes each asked, the to-do list as a card and a failed
  command's last lines; answered the same day (Q1466–Q1479, A to every
  one) and built the same day in phases (section 16), checked with Glass,
  text sizes 12 and 18, a narrow pane and Reduce Motion; asked after
  building: the to-do card's not-started ring, made a solid grey ring
  beside the dashed running mark (Q1482, A); the timing before and after
  not run, by his choice (Q1481), its script
  `tools/perf/ai_pane_marks.sh` kept; Q1467's plain page withdrawn on
  2026-12-19 (the pane back on the right column's own background, glass
  as the left column's; section 17). Pictures, KokonutUI's own (with its
  licence), the questions page and the proof pages in
  `docs/design/ui/ai-pane-kokonut/`.
- `docs/design/kokonut-app-wide-plan.md`: KokonutUI's controls and motion
  across the rest of the app, after Juanjose's
  "能否增加动态效果。另外，其它地方的按钮开关等都用KodonutUI风格，不需要用天蓝或者海军蓝颜色"
  (2026-12-18): every place the navy accent shows (145 in 50 files) and
  what replaces it, four palettes drawn in a test app (A, ink with green
  for work, recommended; B, ink and green; C, ink and violet; D, today's
  navy), each control after KokonutUI with its contrast, what nsh 0.10.0
  can animate, the one-shot motions recorded as short videos, and a
  looping shimmer measured (2.3% to about 6% of a core, the window drawing
  60 times a second); written on 2026-12-18 and asked as Q1490–Q1509,
  answered the same day (A to every one except Q1496 B, the dark pill on
  every tab strip; Q1498 B, KokonutUI's text fields; Q1508 B, the shimmer
  while an agent works) and built in phases the same day (section 13);
  Q1496 put back to A on 2026-12-19 after he tried it (the white plate,
  sliding on KokonutUI's spring), and checked the same day against the
  app before the restyle: the tabs the same at rest, the model popup with
  no plate again. Pictures, videos, the questions page
  and the proof pages in `docs/design/ui/kokonut-app-wide/`.
- `docs/design/ai-branches-plan.md`: conversation branches in the AI
  pane after KokonutUI's "AI Conversation Branches", after Juanjose's
  "加入kokonutUI里面的AI Conversation Branches功能" (2026-12-18): an edited
  message or an answer asked again kept as a version with ‹ 1/2 › instead
  of taken out, each version its own agent conversation (Claude Code's
  `--fork-session`, Codex's `thread/fork` through a turn; read, not run),
  what a switch can't undo (the R or Python session, files written by
  code), and three options drawn in a test app with the Codex stand-in on
  GEO's GSE52778 (A, versions; B, the files the agent changed follow the
  version; C, B with KokonutUI's map, recommended); written on 2026-12-18
  and answered the same day (Q1510 C, A to Q1511–Q1517, every
  recommendation), a trial with the real Claude Code and Codex first
  (Q1517 A); C built in four phases on 2026-12-18 and 2026-12-19
  (section 16: the daemon's versions, the pane, the files that follow
  the version, the map) and checked with the stand-ins, before the
  trial; in the trial on 2026-12-19 Codex and Claude Code passed every
  rule (section 15); removing a conversation or a version also archives
  its Codex thread (Q1526, built the same day). Pictures,
  two clips,
  KokonutUI's own (with its licence), the questions page and the proof
  page (`built/`) in `docs/design/ui/ai-branches/`.
- `docs/design/ai-pane-start-plan.md`: the AI pane's new conversation
  page redesigned, after Juanjose's "AI面板消息输入框上面的内容放到中间的内容下面
  …整体看起来很乱" (2026-12-21): what makes it messy, each with its place
  in the code (the notes' open items run out of the pane because nsh
  never shrinks a text that isn't told it may; the page doesn't scroll),
  and three options drawn in a test app with the Codex stand-in on GEO's
  GSE52778 (A, one group of cards under the agent, recommended; B,
  sections with a list in each; C, fewer things, the notes and the
  notice folded); asked as Q1538–Q1541. Part two, the same day: a
  Guided | Full capsule in the title bar before the AI usage, after his
  "右边栏顶部工具栏添加一个布局切换胶囊…完整模式时，不自动加图中的GUIDE",
  drawn in three looks (A, words, recommended), when it shows, and what
  the AI pane does in the full layout (no automatic Guide chip, no Start
  with row for the step, Ask AI and the agent's Guide tools kept); asked
  as Q1542–Q1544. Answered the same day (every recommendation) and built
  the same day in two steps (section 20): the page as one group under
  the agent that scrolls, and the capsule with the full layout adding no
  Guide chip by itself. Pictures, the questions page and the proof page
  (`built/`) in `docs/design/ui/ai-pane-start/`.
- `docs/design/ui/`: the UI mockup, spec, icons and brand.
- `docs/design/done/`: plans that have been built, kept as history.
These plans are history: where they differ from this file or
`docs/decisions/`, those win.

## Decisions that are settled
Juanjose's settled decisions are in `docs/decisions/`, one file per subject
(moved there from this file on 2026-11-15). Before changing something,
read the file for its subject; a change that goes against one needs
Juanjose's approval, and a new decision is written into the right file with
its date.
- `docs/decisions/look.md`: glass, colours, tabs and capsules, popups and
  dropdowns, icons, the crane, fonts, agent marks.
- `docs/decisions/window.md`: the three columns, pane sizes, the title
  bar, windows, Welcome, the Settings group, choosing folders.
- `docs/decisions/editor-and-kernels.md`: the editor, notebook cells and
  outputs, kernels and the Console, plots and the plot window,
  completion, documentation and Help, the data explorer.
- `docs/decisions/files.md`: notebook formats, opening every kind of file,
  previews, compress and extract, rendered Markdown.
- `docs/decisions/agents.md`: conversations, the model and effort
  pickers, the agents, accounts and quota.
- `docs/decisions/devices.md`: the daemon, quitting and closing, device
  management, folder trust, journaling, and RT-qPCR's and Western blot's
  rules (where they run, the faint mark, copies set aside).
- `docs/decisions/licences.md`: Sandhill's licence, code from elsewhere,
  notices.

## UI rules
- Use the named values in `app/src/look.rs` for text, controls, rows,
  corners, icons, spacing and hover. Text sizes, the code font and the
  heights of rows, tabs and buttons are functions named by role
  (`look::body()`, `look::label()`, `look::small()`, `look::reading()`,
  `look::code()`, `look::row()`...) because General can change them; never
  copy their numbers. See the light and dark examples in
  [Sandhill UI rules](docs/design/ui/consistency.html).
- Use Sandhill's Button for labelled actions (`window::button` in the main
  window and `welcome::widgets::button` in Welcome). For a destructive
  action on one item, ask “Verb name?” in its row, with Cancel before the red verb button.
  The row keeps its height, one line says what will happen, and Escape is Cancel.
  Keep a card for actions that affect a whole file, project or the app.
  Cards use the floating surface; one that stops the window dims what is behind it a little.

## Conventions
- `app/` is its own Cargo project (`[workspace]` of its own, own
  `Cargo.lock`, pinned nsh versions), so a root
  `cargo build` doesn't build it. Check it with `cargo fmt`, `cargo clippy
  --all-targets -- -D warnings` and `cargo test` inside `app/`.
  The app needs macOS 14 or later. The Ubuntu app is on hold until its own
  plan on nsh's GTK 4. That build will use `libgtk-4-dev` and
  `libwebkitgtk-6.0-dev`.
  See [app/README.md](app/README.md) for packaging.
  The terminal links Ghostty's libghostty-vt 1.0.1 through `ghostty-vt-sys`
  (0.9.0), built from source with Zig 0.17 (`ZIG=...` or `zig` on PATH).
  The shipped Mac app is built that way too: `mac-app.yml` sets
  `GHOSTTY_VT_FROM_SOURCE=1` (Juanjose, 2026-11-24). Without it, a Mac build
  links Ghostty's prebuilt library instead, checked against the fingerprint
  pinned in that crate. Both need access to release.files.ghostty.org. Where that host is blocked, `DOCS_RS=1 cargo
  clippy` still checks the code (it skips the library, so nothing links).
  Current stack: nsh 0.10.0 (`nsh-core`, `nsh-base`,
  `nsh-platform-macos`, `nsh-gpu`, exact versions, no `js`; `shader` is on
  for the cell map: Juanjose, 2026-12-04,
  `docs/design/cell-map-plan.md`);
  Rust 1.97 or later. Keep nsh on its newest release, never nightly
  builds (Juanjose, 2026-11-24).
  The patched copies under `app/vendor/nsh-base` and
  `app/vendor/nsh-platform-macos` describe their changes in their
  `SANDHILL.md` files (the copy of nsh-engine was dropped with 0.9.0,
  which has its change: Juanjose, 2026-12-11, Q1239). They hold the
  release's files without its own `tests/` folder and `Cargo.lock`,
  which Sandhill never runs. Every licence file stays (Juanjose, 2026-12-04,
  `docs/design/less-code-plan.md`). Drop them when nsh offers the same
  behaviour.
  tree-sitter and its grammars are Sandhill's own dependencies (the
  editor's colouring); move them together.
- Rust workspace at the repo root; crates live in `crates/`. The app is not
  part of it (see `app/` above).
- Keep crates small and focused; prefer adding a module over growing `main.rs`.
- Errors: `anyhow` in binaries, `thiserror` in libraries.
- Every daemon feature gets an integration test that uses a real kernel.
  Tests use Python from `SANDHILL_TEST_PYTHON` or `tests/.venv` and skip
  with a message if the test interpreter or kernel is missing. They never
  use personal environments or write Python bytecode. Never install into
  or change Juanjose's R libraries or Python environments.
  Their temporary folders come from `tests/common` (`common::tempdir()`),
  which kills the kernels and test daemons started from a folder before
  deleting it: kernels outlive their daemon by design, and plain
  `tempfile` folders left 183 of them running (Juanjose, 2026-11-14).
- Property tests (Juanjose, 2026-12-05,
  `docs/design/property-tests-plan.md`): a fix to a function with a
  wide range of inputs (a parser, a format, a list of states) gets a
  property test of the rule it broke, written with proptest, a
  test-only dependency that never ships. Each passes on the code it is
  committed with, or comes with a fix. A counterexample is told to
  Juanjose, fixed with its own example test holding the shrunk input,
  and proptest's `proptest-regressions/` files are committed. Pushes
  run 256 cases; the weekly Deep checks workflow runs 10,000 and
  Kani's proofs. Fixes on screen, with a real kernel or about timing
  keep their screen and real-kernel tests instead.
- Output building (`crates/daemon/src/outputs.rs`) and finding Quarto chunks
  and their ids (`crates/daemon/src/qmd.rs`) live in the daemon crate, and
  the app uses them from there. A change gets a case in
  `tests/fixtures/outputs.json` or `tests/fixtures/chunks.json`.
- Icons are generated by `docs/design/ui/icons/build.py` from `catalog.json`,
  the two source maps and pinned original SVGs under `vendor/`. Change those
  inputs, not generated SVGs; the app embeds the output, and the mockup uses
  the same art. The crane and app icon sources remain in
  `docs/design/ui/brand/build.py`; then `node app/assets/icon/make.mjs`.
- Run `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` before committing, and the `app/` checks above
  when the app changed.
- The version stays 0.1.0 until Juanjose judges Sandhill stable, with no
  obvious bugs (2026-11-13). It is written in `Cargo.toml`,
  `app/Cargo.toml` and the bundle `Info.plist` in
  `.github/workflows/mac-app.yml`; change all three together.
