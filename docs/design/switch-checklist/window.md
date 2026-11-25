# Switch checklist: window.md

Every screen and action named in `docs/decisions/window.md`, ticked in
Sandhill Next (`app-next/`) before the switch (`docs/design/nsh-rewrite-plan.md`,
"Checks"). Checked on 2026-11-25 by Agent K1 against `main` with nsh 0.7.0; the second round of fixes on nsh 0.7.1.

**Count** (after the fourth round of fixes, 2026-11-25): 91 ✅, 0 ⚠️, 0 ❌, 2 ⏸ (and 4 more ⏸ checks with real keys and clicks at the end), 3 ➖. For Juanjose's hand checks: `app/target/release/Sandhill Next.app`, built from `1318d3d` (before the Suggest switch's live link, `55938961`).

Marks: ✅ works as the decision says. ⚠️ works but differs (how is said).
❌ missing or broken. ⏸ only Juanjose can check (steps given). ➖ not for the
Mac app (Linux, left out on purpose by the plan).

How each was checked:
- **live**: the debug Sandhill Next in a test home
  (`~/Library/Caches/sandhill-next-k1`, its own test daemon, the throwaway R
  reused read-only), driven by the check aid (`SANDHILL_NEXT_CHECKS`), with
  a picture where it shows something. The Mac's screen was locked for most
  of the run, so no real clicks or keys could be sent, and most pictures
  are the views drawn by themselves (no glass behind them).
- **code**: Sandhill Next's code compared with today's app (`app/`), file
  and line named.
- **test**: a headless test in `app-next/tests/`.
- **daemon**: the work is done by the daemon and its R templates, shared by
  both apps unchanged; the guided analyses ran end to end with real R on
  2026-11-25 (the projects in `~/Library/Caches/sandhill-next-test/projects`).

## Layout and pane sizes

- ✅ **Three columns, 1:2:1; left groups Variables/Help/Packages/Kernels and
  Files/Git/Plots/Viewer split 1:1; editor with Console, Terminal and Jobs
  under it; AI pane on the right** (2026-11-02). live (pictures `main3`,
  `panes`). The left top tabs read Variables, Kernels, Help, Packages, as in
  today's app (the decision lists Kernels last; both apps put it second).
- ✅ **No status bar; the panes reach the bottom** (2026-11-23). live.
- ✅ **A popup stack over the bottom right: problems until ×, notices for a
  few seconds, compress or extract progress until done, newest at the
  bottom** (2026-11-23). Sandhill Next had one notice card at the bottom
  centre, cleared only by ×. Ported from `app/src/view/notices.rs` in
  `e15891e` (`app-next/src/notices.rs`: 340 wide, notices go after 5 s,
  problems stay until ×, archive progress in the same stack; every message
  sorted into problem or notice as today's sorts it); test (`files.rs`: a
  problem and a notice, newest at the bottom, the notice goes by itself, ×
  dismisses the problem, the stack only as tall as its cards).
- ✅ **The device menu starts with resource rings (CPU and memory first);
  selecting a ring opens its details; then the device and connection, its
  running kernels and the files using them, and the connection actions;
  usage measured only while open** (2026-11-23). Sandhill Next's menu had
  none of these; ported from `app/src/connection.rs` and
  `app/src/panes/machine.rs` in `dd35769c`..`b994f227`
  (`app-next/src/device_menu.rs`): USAGE rings (CPU, Memory, GPU, Disk),
  each opening its details; the device header (system, user@address over
  ssh, sandhilld version, uptime, state); KERNELS with the files using
  them; Restart sandhilld (this Mac), Connect, or Reconnect and Disconnect
  (servers); Manage resources and storage…; the sandhilld log; usage polled
  every 5 s only while the menu or details are open. The rings come first,
  as decided (`6d320387`; today's app put them after the devices, and the
  decision wins), and Disconnect empties the window as today's, Connect
  bringing the project and its documents back (`a332d29c`, K2's
  `2e83d624` for every open tab). test (`device_menu.rs`: the rings above
  the devices, header, kernels, details, log, Disconnect emptying and
  Connect restoring, Restart sandhilld, all against its own test daemon);
  live (pictures `k1-device-menu`, `k1-device-cpu`, before the order
  change).
- ✅ **The AI pane and the right side pane show by default.** live.
- ✅ **Each pane's tab bar ends with a maximize button; the pane fills the
  space below the title bar until clicked again or Escape** (2026-11-13).
  live (picture `pane-max`): the button works both ways. Escape: fixed in
  `577be50` (it did nothing), test (`headless.rs` presses Escape on a
  maximized editor).
- ✅ **The middle-column toggle hides the editor, Console, Terminal and
  Jobs; the AI pane takes its width, else the left column; one column always
  stays; opening or running a document shows the middle again** (2026-11-13).
  live (pictures `col-*`): hiding, the widths and the last column are
  right. Opening a file left the middle hidden (picture `reveal`); fixed in
  `577be50` as today's `reveal_middle`, test (`headless.rs` opens a file
  with the middle hidden).
- ✅ **Pane size buttons: collapse to the title row, fill the column, restore
  the split; corners out/in maximize and restore; the two never match**
  (2026-11-13, 2026-11-14). live (picture `pane-collapse`), code (same icons,
  `app-next/src/window.rs:795-834`), test (`headless.rs` presses the
  Console's).
- ✅ **The left and middle toggles keep plain outline icons.** live, code.
- ✅ **The AI pane's header shows the conversation's name as plain text.**
  live, code (`agents/view.rs:97-126`).
- ✅ **AI replies colour code blocks in Python, R, shell, JSON, YAML, TOML,
  Markdown, SQL, diff, HTML, CSS and JavaScript.** code
  (`editor/colour.rs:221-237`), unit test `every_language_builds`.

## Title bar

- ✅ **One capsule per project; the active one shows the name, a divider and
  the open file tabs; inactive ones the name and file icons; labels not
  repeated in the editor pane** (2026-11-06). Sandhill Next held one open
  document per project; K2 ported several open files with title-bar tabs
  (`4c02bbfb`, merged into `main` in `b2345184`), checked in K2's list
  (`editor-and-kernels.md`, `files.md`) and its headless tests, which pass
  on the combined `main`.
- ✅ **Order: the traffic lights, the device capsule, Restricted when shown,
  the project capsules; at the right the theme switch, Home, left panes,
  middle column, AI pane, search and menu, without an enclosing capsule**
  (2026-11-06). live (pictures `trust`, `main3`). Search only says it comes
  later (`window.rs:118-122`), as K2's list notes.
- ➖ **Linux keeps its window controls at the far right** (2026-11-23). The
  plan leaves Linux out of the nsh app.
- ✅ **One device at a time: only the current device's project capsules
  show, after the device capsule, each with its chosen icon or a folder**
  (2026-11-23). code (`shell.rs:606-653`), test (`welcome.rs`, second
  capsule).
- ✅ **The device capsule: the system's logo (Tux for Linux, a drawn Mac),
  name, connection dot, and a dot when a project on another device needs
  attention** (2026-11-23). live: name and dot ✅ (picture `trust2`). The
  logo follows the system the daemon reports, a drawn Mac or Tux
  (`68c7939`, unit test). The attention dot was missing; added in
  `f72af0b6`/`dd35769c` (a problem showing or an agent waiting, as
  today's), unit test. Welcome draws devices as a laptop or a server, as
  today's Welcome does.
- ✅ **The device menu lists the devices with open projects (how many, a dot
  for attention); choosing one brings back its project used last; then Open
  on Another Device… (Welcome's Devices); then the connection** (2026-11-23).
  code and test: the devices with counts, a tick and the attention dot;
  choosing one; Open on Another Device… opens the device's page (`68c7939`);
  the connection's header and actions (`dd35769c`, see above).
- ✅ **Each daemon reports its system** (2026-11-23). code: the daemon does;
  Sandhill Next didn't read it, and now keeps it from the daemon's Ping
  for the capsule's logo (fixed in `68c7939`).

## Windows and Welcome

- ✅ **Exactly one maximized main window holds the projects as capsules**
  (2026-11-12). code (`shell.rs:264-273`, `:357-370`), live (`projects`).
  The check aid opens it unmaximized (`SANDHILL_MAIN_NORMAL`).
- ✅ **Welcome is its own window, 1036 wide and half the display high, at
  least 800×600, never drawn inside the main window** (2026-11-13). live
  (the check aid's `frames`: AppKit's frame 1036×720 on a fresh start on
  the 2560×1440 display),
  code (`welcome/mod.rs:52-58,881,926-952`), unit test.
- ⏸ **A new Sandhill window opens on the screen of the Sandhill window used
  last** (2026-11-22). Sandhill Next didn't remember it; built in `1a6a987`
  as today's `Windows.display` (`app-next/src/screens.rs`: the screen of
  the window in front is noted; the main window, Welcome and a Data
  Explorer of its own open there; Welcome is half that screen's height).
  Not checkable here (one screen allowed). Juanjose: open Sandhill Next.app on
  the Studio Display, move the main window to the U28H75x, press the house
  button: Welcome should open on the U28H75x.
- ✅ **Sandhill starts with the projects open at the last quit, else with
  Welcome alone** (2026-11-12). Sandhill Next never wrote or read the window
  list. Since `7184cef` it shares today's `~/.sandhill/app/gpui-windows.json`
  in the same shape, so whichever app quit last decides what reopens
  (decided by the coordinator for Juanjose, 2026-11-25). live: two projects
  open, Keep Running and Quit, start again: both reopened, the front one in
  front; closing both, then starting: Welcome alone. Unit test of today's
  file shape.
- ✅ **`+` and the house button bring Welcome up beside the main window; the
  project chosen opens there, closing Welcome** (2026-11-13). live (`welcome
  show`, `welcome open`), test (`welcome.rs`). Welcome hides rather than
  closes, as today's.
- ✅ **Closing the main window (or its last project) brings Welcome back.**
  live (`close` → Welcome alone), test.
- ✅ **Closing Welcome alone quits, with the background-work question.** code
  (`welcome/mod.rs:918-924`), live (the question, picture `quitv`).
- ✅ **Welcome's sidebar and content reach the window top.** live.
- ✅ **The sidebar: Start (Recent, Start an Analysis, R and Python), Devices,
  Manage (General, Resources and Storage, Trusted Folders, Agents); one row
  picked with its page; opens on Recent, or Start an Analysis when nothing
  is recent** (2026-11-19, 2026-11-21, 2026-11-22). live (pictures `wel-*`:
  a new home opened on Start an Analysis, later on Recent), test. Manage
  also has On This Computer, Skills, Connectors and Usage, as today's app.
- ✅ **No Explore a Table row; A table someone gave me opens that page with
  Start an Analysis picked** (2026-11-22). code (`start_analysis/mod.rs:630-651`).
- ✅ **A device has one name everywhere** (2026-11-15). code (`host_label`),
  test (`welcome.rs` renames a device). The trust card is the exception
  (see `devices.md`).
- ✅ **Recent: tables explored, Pinned, Open, Running, Opened before, each
  project once.** live (picture `recent-running`: "Open · 1 kernel"), code,
  test.
- ✅ **Rows show live kernels and agent conversations.** live.
- ✅ **Devices renamed and project icons are this Mac's settings, never
  written to the device or folder.** code (`settings.rs:202-256`), test.
- ✅ **Resources and Storage is a Welcome page, also from the device menu,
  never a dialog.** live (picture `wel-resources`), code.
- ✅ **A project row's ⋯ menu (also right-click): Save All Files, Stop All
  Kernels (confirmed), Close Project, Change Icon, Remove from Recent**
  (2026-11-14, 2026-11-21). live (picture `recent-menu`). Stop All Kernels'
  confirmation is a native alert the check aid can't answer.
- ✅ **Every Recent row has a × under the pointer (always when its folder is
  gone); it leaves the folder; a project with kernels running stays under
  Running** (2026-11-21). code (`projects.rs:383-387`, `quick/welcome.rs:470-481`).
  The pointer-only × needs a real hover: see the ⏸ below.
- ✅ **Delete Folder… asks in the row, "Delete gbm?", Cancel before the red
  Delete; to that device's Trash; an open project closed first; not offered
  while kernels run, nor for the home folder** (2026-11-21). code
  (`projects.rs:183-317,833-834`).
- ✅ **Closing a project with unsaved files or running kernels asks once:
  Save and Close (kernels keep running), Save, Stop Kernels and Close, or
  Cancel.** live: with an R kernel running, closing the project (its
  capsule's ×) closed it at once without asking. Fixed in `02c6044` and
  `e1d7c92` as
  today's `close_tab` ("Close x?", the same answers; Close and Stop Kernels
  and Close when nothing is unsaved); test (`headless.rs`: Cancel keeps the
  project, Close closes it); live (the question shows). Welcome's Close
  Project, Remove from Recent and Delete Folder… ask the same way and,
  since `eaf4a07`, carry on by themselves once it is answered, as today's
  (not covered by a test: the headless driver doesn't see an alert raised
  from Welcome). An explored table closing after "Keep the plots…?" isn't
  asked again, as today's.
- ✅ **Removing an open project from the list asks to close it first.** code
  (`projects.rs:117-142`, "Close and Remove").
- ✅ **On this Mac folders are chosen in the system's window; folders dragged
  from Finder onto Welcome open as projects** (2026-11-14). code
  (`checks::pick_paths`, `welcome/mod.rs:1336-1347`). The drag itself: ⏸
  below.
- ✅ **Servers use Sandhill's own chooser** (2026-11-14). code
  (`welcome/folder_dialog.rs`, a port), check aid commands `chooser-*`.
- ✅ **Variables' Import picks its file in the system's window on this Mac,
  in Sandhill's chooser (file mode) on servers** (2026-11-18). On servers
  the card took a typed path, as the chooser picked folders only. Since
  `09df9361` the chooser has today's file mode (the files the import reads
  can be picked, the rest faded; a 10x folder still allowed where the
  import reads one; no New Folder) and Import and the import card's
  Choose Another… use it on servers. The same mode serves Locate… for a
  single file and R and Python's file choices on a server, as today's.
  live: the chooser in file mode for `.md` against the test daemon (a `.R`
  couldn't be picked, `notes.md` could, Open handed back its path; picture
  `k1-chooser-file-mode`). Not checked on a real server (⏸ below).

## Settings

- ✅ **General: theme, notebooks' runs in the Console and plots in Plots,
  suggesting the next cell, following the AI's edits, wrapping per kind of
  file, Files sort, the plot windows' settings column, the Data Explorer's
  column panel** (2026-11-15). live (picture `wel-general`): every choice is
  listed. Runs in the Console, wrapping and the sizes and font now take
  effect (`9d62126`, `28de1cf`, `6b544a2`), and "Follow the AI's edits"
  scrolls to and lights up a cell an agent changed (`9d62126`). "Suggest
  the next cell after each run" and the notebook bar's Suggest switch (K3's
  port of today's next-cell suggestions, `agents/cell_ai.rs`) are one live
  choice since `55938961`, as today's `choices.rs`: a change on General
  shows in every open notebook's switch at once, and turning it off takes
  a shown suggestion away. live: `welcome flag ghostCells off`, then `on`,
  with a notebook open (the switch followed each time).
- ✅ **⌘, and Sandhill → Settings… open General; no settings window.** code
  (`menus.rs:176-182`). The key itself: ⏸ below.
- ✅ **Each choice also beside what it changes; changing it anywhere applies
  to every open project at once.** Settings now announce every change
  (`settings::changed`, `6b544a2`) and what shows a choice follows it: the
  sizes, code font and Glass, the Files sort (`9d62126`; live: sorting by
  size in one project re-sorted the other), Console runs, wrapping
  (`28de1cf`; the Wrap button sits beside the editor). Notebook plots are
  read on each plot; the plot window's settings column and the Data
  Explorer's panel are "at first" choices, read when one opens, and each
  has its toggle beside it.
- ✅ **Project settings card: Kernels, Running and AI groups, the round
  kernel picker, capsule tabs, a Save button** (2026-11-15). live (shown on
  the first trust, picture `main1`).
- ✅ **File history: days, versions, largest file, space per computer; sent
  on connect and on change** (2026-11-18). live (picture `wel-general`): the
  four rows ✅. code: they were sent only on change; now also on every
  connect, as `app/src/daemon.rs:177-182` (fixed in `292e0e4`; not observed
  in the daemon).

## Explore a Table and guided analyses

- ✅ **Explore a Table takes tables, R and Python checks R, its kernel and
  packages and installs what's missing; Recent lists the tables explored**
  (2026-11-19). code (`quick/welcome.rs`, a port), daemon. On this Mac only,
  as in today's app (`quick_open` there uses this Mac's daemon too); the R
  and Python page itself works for servers.
- ✅ **Make Plots, Find Changed Genes, Find Enriched Pathways from the Guide,
  with Sandhill's R templates, no AI account needed, an AI suggestion takes
  a click** (2026-11-21). code, daemon.
- ✅ **An explored table and a Start an Analysis analysis open as projects in
  the main window, in the guided layout** (2026-11-21). test (`guided.rs`,
  `geo.rs`).
- ✅ **The Guide is the first editor tab, only in guided projects, with no ×;
  Close Guide and Show Guide in the project's menu** (2026-11-22,
  2026-11-23). test (`guided.rs`).
- ✅ **Guided layout: left column hidden, Console/Terminal/Jobs collapsed, AI
  on the right when an agent is signed in, 1:2:1** (2026-11-23). test, code
  (`guide/layout.rs:71`).
- ✅ **An explored table's Guide is a tab there too.** code.
- ✅ **Your samples: a summary line, rows that scroll on their own after
  about 8, Open as Table in the Data Explorer and Variables (`samples`).**
  code: summary and Open as Table ✅. The rows never scrolled (the box was
  always taller than its rows); since `2ea2734b` at least 3 and at most 8
  rows show and the rest scroll. Today's app instead lets the table fill
  the step; the decision's "about 8" is followed.
- ✅ **The Guide uses the editor's width: header with facts and inputs, the
  steps column with marks and results, the open step with its bottom bar
  (state, Change…, Continue)** (2026-11-22). test (`guided.rs`), code.
- ✅ **Your samples: a column per factor with its menu (Rename, Levels…,
  Remove), cards for the sample sheet, gene symbols and Open as Table.**
  test (`geo.rs`, with R), code.
- ✅ **A finished step shows number tiles, thumbnails of its plots (a click
  opens the plot's zoom window, 2026-11-23) and its tables.** A thumbnail
  opened the picture in the editor; since `92ba7501`/`e0d0f79e` it opens in
  the plot's zoom window, as today's `open_saved_plot_png`: named after the
  figure, "Saved as drawn. this figure is a saved PNG". live: a copy of the
  GSE159851 analysis, Quality check's first figure (picture
  `k1-thumbnail-zoom`).
- ✅ **"+ Factor": sheet columns, then Combine Factors…, then New Factor…**
  (2026-11-23). test (`geo.rs`), code.
- ✅ **Levels…: reference button, ↑ ↓, Add Level, Remove for unused levels**
  (2026-11-23). test (`geo.rs`).
- ✅ **Keep ticks, with an optional reason the report gives** (2026-11-23).
  test (`geo.rs`), daemon.
- ✅ **Combine Factors… joins two or more, the parts' references first,
  originals kept** (2026-11-23). code (shared `QuickFactor::combine`), test.
- ✅ **Quality check: count distribution per sample, PubOmixR's blue-to-red
  correlation heatmap; Add Gene Symbols puts gene_symbol first** (2026-11-23).
  daemon.
- ✅ **Controls keep their natural width; a narrow editor folds the steps
  into chips.** code (fold at 760 in both apps).
- ✅ **The View menu switches Guided Layout and Full Layout, opening or
  collapsing panes, never widths; the Guide tab stays in both.** code: the
  switch was only in the project's ☰ menu; the Mac's View menu has Guided
  Layout and Full Layout now, as today's (fixed in `c16b3f1`).
- ✅ **Close Guide / Show Guide; only that choice is remembered; older
  "closed" settings ignored** (2026-11-23). test, unit test.
- ✅ **Layout, open panes and column widths are this Mac's, per project;
  ordinary projects have no Guide tab.** code, unit test, test.
- ✅ **Start an Analysis asks "What do you have?" with the four choices; bulk
  from a count table, single-cell from Cell Ranger** (2026-11-21). live
  (picture `wel-analysis`), test. Own data and a table are made on this
  Mac, and a study in GEO on any device (its device picker), as in today's
  app.

## GEO

- ✅ **Looked up by GSE number; GEO's ready counts, else the authors' files;
  Use the Authors' File Instead** (2026-11-22, 2026-11-23). test (`geo.rs`,
  ready counts), daemon, code. On a server too: live against a stand-in
  server ("lab", a fake `ssh` running commands in its own home in the test
  folder, as `crates/link/tests/ssh.rs` does): Connect installed sandhilld
  there; GSE159851 was looked up, its 13 samples read, the place started in
  lab's home, Create downloaded the counts there and opened the analysis on
  lab in the main window, the Guide saying "Set up R first." as lab has no
  R (picture `k1-geo-on-server`).
- ✅ **Names and sizes before downloading; the preview describes the counts;
  FPKM, TPM, CPM and log values refused with the reason.** daemon
  (`crates/daemon/src/quick/geo/counts.rs`).
- ✅ **Column matching: Confirm N Guesses, Use N AI Suggestions, guesses
  naming the same sample left to the user** (2026-11-23). code (identical to
  today's, `geo_authors.rs`).
- ✅ **A study with neither source offers its GEO page.** code.
- ✅ **Samples ticked, the group label, "Compare:" sentence, Also use,
  Combine Labels…** (2026-11-22, 2026-11-23). test (`geo.rs`).
- ⏸ **The sample table scrolls down and sideways, handing the wheel back to
  the page at its ends** (2026-11-23). code: nsh's nested scroll views hand
  the wheel on; not checked with a real wheel. Juanjose: Start an Analysis → A
  study in GEO → GSE159851 → on the samples page, scroll with the trackpad
  inside the table to its bottom and keep scrolling: the page should move on.
- ✅ **Samples named by GEO titles; sheet, series matrix, annotation and
  counts in `data/`; the report says where they came from; downloads retry
  once** (2026-11-23). daemon, test (`geo.rs`).
- ✅ **Single-cell studies from GEO: per-sample 10x files, raw refused,
  antibody rows set aside, sizes and free space, Create refused under 10%
  free** (2026-11-23). daemon, code.

## Single-cell analyses

- ✅ **One Cell Ranger output per sample, linked into `data/<sample>/`; Add
  Samples… picks several** (2026-11-22). code, daemon.
- ✅ **Its steps, each reading the step before's saved files** (2026-11-22).
  daemon (Kang 2018 and PBMC3k ran end to end on 2026-11-25), code.
- ✅ **scop does the work, pinned; harmony pinned to 7e21bd6 with scop**
  (2026-11-22, 2026-11-25). daemon (`crates/daemon/src/quick/setup.rs`).
- ✅ **Quality check: scop's outlier rule, mitochondrial, scDblFinder,
  hemoglobin and ribosomal shown, Remove red blood cells switch**
  (2026-11-22). daemon, code (the switch).
- ✅ **Compare conditions by pseudobulk; propeller** (2026-11-22). daemon.
- ✅ **Comparisons: the reference named, what Find Changed Genes compares,
  three or more groups against the reference, Pathways per comparison**
  (2026-11-21). code, daemon.

## R and Python

- ✅ **R and Python's simpler page: ready first, where-from line with
  Change…, Advanced, What Sandhill Installed as one closed row, two-line
  cards with one fix, Ready for, Add Packages…, Updates, Check and Repair,
  More, Details** (2026-11-22). code (`welcome/ready/`, the same strings).
- ✅ **R libraries asked every time; never creates one; renv.lock exception**
  (2026-11-19, 2026-11-20). code, daemon.
- ✅ **Python: Create a Python Environment…, Add ipykernel…, Install
  Miniforge… only without mamba/conda** (2026-11-19). code.
- ✅ **Asking before installing: what, which tool, which folder, the command,
  then Cancel or the verb; Install Without Asking** (2026-11-20). code,
  test (`packages.rs`).
- ✅ **Sandhill's own R and Python: the three first-run steps, Set up later**
  (2026-11-20). live (picture `w0`, then Set up later), code.
- ✅ **Switching to Sandhill's own (copy table, report); Project Settings
  Save/Set Up This Project's Packages; the missing-packages bar offers the
  set-up** (2026-11-20). code and live: the copy and the two Project
  Settings buttons ✅ (picture `main1`). The missing-packages bar was
  missing; ported in `9b6bf34`..`e8cb4c7` (`app-next/src/missing_packages.rs`:
  the bar over documents with today's texts, its project set-up offer,
  Install under a failed run, every install through today's review);
  tests (`missing_packages.rs`, `missing_project_setup.rs`, three ported
  unit tests). An install made from Welcome's R and Python page doesn't
  make an open bar look again (it does from the bar, errors, the Packages
  pane and a project's set-up).
- ✅ **The lock: kernels, Terminal, jobs and agents sandboxed while
  Sandhill's own R and Python are chosen; a refused write says so in plain
  words** (2026-11-20, 2026-11-21). daemon ✅. The note under a run error the
  lock caused was missing; ported in `9b6bf34`/`a473ed3`
  (`app-next/src/locked.rs`, today's `says_locked`: under cell and Console
  errors and over a failed job's log, with Open R and Python), unit test.
- ✅ **Advanced: sources, suggested tool, Bioconductor release, Install
  Without Asking, Open Terminal Here; finish or undo cut-off installs;
  reinstall after an R upgrade** (2026-11-20). code.
- ✅ **The AI pane follows a signed-in helper; the Guide points to setting
  one up when none is ready** (2026-11-19). code (both apps point to Manage →
  Agents, where the agents moved).

## Plots and analysis choices

- ✅ **PubOmixR's look, D3 colours, the heatmap scale, the volcano's limits
  and labels, the top-50 heatmap** (2026-11-19 to 2026-11-23). daemon.
- ✅ **Find Enriched Pathways' choices, gene sets saved as GMT** (2026-11-21).
  code, daemon.
- ✅ **Add Gene Symbols, first column, IDs kept when no symbol, Use IDs
  Instead** (2026-11-19, 2026-11-23). code, daemon.
- ✅ **Find Changed Genes: designs, chosen pairs, formula check, methods,
  batch handling, `steps.R`** (2026-11-19, 2026-11-23). code, daemon.
- ✅ **Compressed tables: gzipped, ZIP/TAR choice, Combine into One Counts
  Table** (2026-11-19). code, daemon.

## Linux

- ➖ **Linux's title-bar buttons** (2026-11-18).
- ➖ **Linux on hold** (2026-11-18, 2026-11-24).

## For Juanjose to check (real clicks and keys)

- ⏸ **Choosing a file on a server**: connect to a server, open a project
  there, Variables → Import → a CSV reader: Sandhill's chooser opens on the
  session's folder, CSV files can be picked and others are faded; Open
  fills the import card.

The screen was locked during this run, so these need a person (Sandhill
Next.app on the U28H75x, any project):

- ⏸ **The × on a Recent row under the pointer**: Welcome → Recent, move the
  pointer over a row: a × shows at its right; click it: the row goes, the
  folder stays.
- ⏸ **Dragging a folder from Finder onto Welcome opens it as a project.**
- ⏸ **⌘, opens Welcome on General.**
