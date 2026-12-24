# Devices, the daemon and background work

Settled decisions about the daemon, devices, quitting and closing, folder
trust and journaling. Moved here unchanged from `CLAUDE.md` on 2026-11-15;
where an older plan differs, this wins.

## The daemon
- The app reaches the daemon only through the wire protocol, by running
  `sandhilld attach --start` (later through ssh). It never opens notebooks
  or kernels itself, so local and remote work the same way.
  The connections to This Mac that a start needs (the project's window
  and the devices' list) are begun as the program starts, not when the
  window is built, and taken when asked for; one nobody took is closed
  after 30 seconds (Juanjose, 2026-12-13, Q1281;
  `docs/design/performance-plan.md`, phase 4; `Daemon::connect_early`).
- Daemon (`sandhilld`): Rust, tokio. Runs on Linux (systemd user service) and
  macOS (launchd agent). Kernels speak the Jupyter protocol (ipykernel for
  Python, Ark for R; IRkernel also works).
- Every kernel output is journaled by the daemon so clients can disconnect and
  replay. Never make output delivery depend on a client being connected.
- The daemon carries a Guide's step (Juanjose, 2026-12-23, Q1801 A,
  [the background plan](../design/done/guide-background-plan.md); every step since
  that plan's phase 4, built the same day). The window hands the whole run
  over. The daemon sends its requests to the project's own R or Python one by one and
  writes the result, History and `steps.R` itself, with or without a window;
  an update replaces the daemon at once, and the run goes on. One run per
  project, no queue and no time limit. Nothing saved changes until all of the
  new results are there: they are made in a folder of their own in the project
  and put in place together with the record (Juanjose, 2026-12-23, the same
  plan, "Old results stay whole"); where `results` is on another disk, or a
  link to one, that folder is on that disk. Find changed genes or regions,
  Pathways and new cutoffs do it twice, first their tables and then all the
  figures from them, so that no figure is ever beside tables that it doesn't
  show. An analysis is
  known by its real folder, whichever path opened it, and by a number kept in
  it: where the two don't match, a result is written nowhere, and that is said
  (2 and 3 there); an image job and what a window saves of its choices keep to
  it too. A step that a newer Sandhill began is left to it: an older one says
  which it takes, and changes nothing of it (2026-12-24, the same plan, "Seven
  rarer faults of phase 4", with the names every version keeps). The Mac is kept
  awake meanwhile, as for jobs. Explore a Table's own runs stay with the
  window. Since that plan's phase 6 (2026-12-24) the daemon also keeps an
  agent's card until the analyst answers it, and starts the steps after an
  approved one with no window open, only those that Run settled (`agents.md`).
  It begins no step in an agent's name without the card that the analyst
  pressed Run on. An R it starts for that is the Guide's own, with the same
  folders, choices and guards as a window's, and ends by the same rule
  (Q1802 B).
- A new connection never waits for work in progress unless it replaces
  the daemon (Juanjose, 2026-12-12, `docs/design/performance-plan.md`,
  phase 1): its first request (`PrepareAttach`) holds the daemon's
  lifecycle gate shared, like any request, when the build is the same and
  nothing was stopped, and alone only when the daemon must be replaced.
  It still waits for a cleanup or an uninstall. Before, it always asked
  to be alone: a new window waited for a ten-minute Guide step, and every
  other request queued behind it (296.6 s measured; 0.5 ms now).
- The daemon keeps where its latest Guide and Explore requests' time went
  (`Call::Timings`, in memory only), and each pipeline run's Nextflow
  trace also has each step's processor share and what it read and wrote
  (the same plan, phase 0). The app watches for its own stalls only for
  the check aid or with `SANDHILL_METERS` set.
- A Guide or Explore request first asks R whether it already has this
  version of Sandhill's R templates, and sends them only when it hasn't
  (the same plan, phase 1): sending all 606 KB each time cost 90 of each
  request's 100 ms. The Python Guide asks Python the same way before
  sending its 150 KB (phase 3, 2026-12-13): a request's floor went from
  49 to 6 ms.
- The app requires the same protocol version from the daemon and a readable
  `sandhilld` bridge. A manually installed server daemon can connect without an
  app build if it meets both checks. A protocol mismatch gives an update
  message, and an unreadable bridge gives a file permissions message
  (Juanjose, 2026-12-05).
- Sandhill keeps the Mac awake while it sends files to a server, as for
  jobs; closing the lid still puts it to sleep (Juanjose, 2026-12-06,
  [the reference from This Mac](../design/reference-from-mac-plan.md)).

## Quitting and closing
- Quitting defaults to keeping background work. The alternate choice stops all
  Sandhill kernels, terminals, jobs and agents on connected devices before
  stopping their daemons (Juanjose, 2026-11-08). Save edits first; failures keep the
  app open. Never force-kill remaining processes without a separate confirmation.
  Ordinary Disconnect/Reconnect and daemon upgrades retain independent processes.
  Disconnect, Reconnect and restarting the daemon save every tab's unsaved
  changes first. What can't be saved then (the connection is gone) stays in
  its tab with its text, caret and undo, and is there once the project is
  open again; a notebook keeps its running kernel (Juanjose, 2026-12-23).
  For a Guide (Juanjose, 2026-12-23,
  [the background plan](../design/done/guide-background-plan.md)): from that
  plan's phase 1 on, quitting ends the idle R or Python that a Guide or a
  kept explored table started, when only Sandhill has used it, also with
  Keep Running and Quit (Q1802 B; `window.md`, "The Guide's own R or
  Python"). A step that runs is background work like any other: the daemon
  carries it (every one since that plan's phase 4, 2026-12-23).
  Closing a project alone still returns to Welcome when it is the last;
  closing the main window (its red button, File → Close Window ⇧⌘W)
  closes its projects one by one, asking as each one's × does, and brings
  Welcome back (Juanjose, 2026-12-06,
  `docs/design/done/welcome-back-plan.md`; from 2026-12-01 to 2026-12-06
  closing the last project showed the Start page and closing the main
  window asked the quit question at once). The quit question shows in the
  main window while it is open, else in Welcome; closing Welcome while
  the main window is open only hides it. The quit question (Juanjose,
  2026-11-13) is a 380px card: the crane and "Quit Sandhill?" on one row,
  one sentence naming the connected devices [and, from phase 1 of the
  background plan on, a second short one while a Guide's step runs
  (Juanjose, 2026-12-23, Q1804 A): "Quality check in PBMC goes on too."; for
  what an explored table runs, or a step that still waits for R to start,
  "… can't: it stops, and will need to run again."], then full-width buttons stacked:
  Keep Running and Quit (default), Stop All and Quit, Cancel. A stop failure
  shows one red line, per-device reasons behind "Show details", and Force
  Stop and Quit in place of Stop All. No paragraph or keyboard hint.
  Closing a file (Juanjose, 2026-11-15; `docs/design/done/close-file-plan.md`)
  whose kernel or AI conversations still run shows a card in the same
  style: "Close x?", one sentence, a box to shut the kernel down (naming a
  busy kernel and its other files/Console) and one box per running
  conversation pinned to, given, working in or @-mentioning the file. All
  start unticked; stopped conversations stay resumable in history. Unsaved
  edits fold in (Save and Close, Don't Save, Cancel; else Close, Cancel).
  Files with nothing running ask only about unsaved edits, as before.

## Device management
- Device management lists resources, affected projects, storage paths/sizes and
  per-device results. Default to the current device only. Offline is not success.
  Cleanup/uninstall preserves history by default and project `.sandhill` data.
  Only checksum/provenance-owned components may be removed; never user Python/R,
  conda environments or standalone agent CLIs. Trash the current app last, only
  after selected devices succeeded. Unverifiable leftovers must be reported.
- What Sandhill installed (Juanjose, 2026-11-19; `docs/design/explore-next-plan.md`):
  Getting Ready writes each R package, IRkernel file and agent it installs
  into a record in the daemon's state folder (`installed-by-sandhill.tsv`).
  Remove What Sandhill Installed… (asked in its row) removes only those
  still at the recorded version and place; anything updated or reinstalled
  since is the user's and stays. This is the one exception to "never
  standalone agent CLIs": Claude Code and Codex are removed only when the
  record says Sandhill installed them, and their settings and sign-ins
  (`~/.claude`, `~/.codex`) always stay.
  Python (Juanjose, 2026-11-19; `docs/design/python-ready-plan.md`): the same
  exception covers conda environments Sandhill created, ipykernel it added
  (while still the recorded version) and Miniforge it installed (only
  while Miniforge holds nothing but Sandhill's environments and its base
  is as installed). Other conda environments and Pythons are never touched.
  Removing some (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`):
  What Sandhill Installed lists the record with ticks, and removes only
  the ticked items still as Sandhill left them, each with the tool that
  installed it (R's own installer, mamba/conda, pip, uv, Homebrew;
  CRAN's R through macOS's own password dialog). The record also keeps
  each install's tool, date and reason.
  Sandhill's own R and Python folder (Juanjose, 2026-11-20) is in the record
  too; removing it stops its kernels and deletes the whole folder, only
  one marked as Sandhill's.
- One folder (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`,
  section 6): Sandhill keeps its own files in `~/.sandhill` on a Mac, on
  Linux and on servers: `state` (history and the daemon's files), `bin`
  (the daemon on servers, ark, ruff, ty), `install`, `accounts`, `app`
  (the app's settings and servers list), `cache` and `environment`.
  The first start of a version with this layout moves the old folders
  there with one rename, only when nothing from before is running;
  until then, or if the move fails, Sandhill keeps using the old place
  and says so on Resources and Storage. XDG folders are no longer used.
  Sandhill writes no login item (no LaunchAgents plist, no systemd
  unit): the app starts the daemon when it connects. macOS's folders for
  the app id and a temporary socket folder live outside Sandhill's folder.
- FASTQ reference storage (Juanjose, 2026-11-27,
  [Bulk RNA-seq from FASTQ files](../design/fastq-bulk-plan.md)):
  downloaded GENCODE files and built indexes are shared by analyses on
  the same device, under `~/.sandhill/references`. Change… remembers a
  different folder for new references on that device. Previously built
  references stay listed and can be removed while idle if they are as
  Sandhill left them. The read-counting tools are owned by Sandhill in
  its separate `sandhill-rnaseq` environment. The review asks before
  installing the tools or downloading a reference.
- Bulk RNA-seq's quick count (Juanjose, 2026-12-14) pins Salmon
  1.12.1 on This Mac and servers. A full index passes one FASTA
  containing the transcripts and genome decoys. If an older count
  stopped before any sample finished, Review Count asks to replace the
  tools and build an index for the pinned version from the reference
  files already on that device. A count that has finished a sample
  keeps its results. The full nf-core pipeline supplies its own Salmon.
- The full pipeline's storage (Juanjose, 2026-11-27,
  [the nf-core plan](../design/fastq-nfcore-plan.md)): on servers only,
  with Apptainer, Singularity or Docker already there; Sandhill installs
  no container system and never asks for the `docker` group, `sudo` or
  modules. It installs only `sandhill-nextflow` (Nextflow and Java), asked
  first and recorded, with Check and Repair; never Conda for the
  pipeline's tools. A release folder also holds the STAR index the first
  full run builds, and the tools' images go in `images` beside the
  releases; a release's checked downloads stay while any of its indexes
  does. Nextflow's home is inside `~/.sandhill` and `~/.nextflow` is not
  used. The work folder is inside the analysis, or on another disk chosen
  with Change… and remembered per server: a second exception to One
  folder beside the reference folder, listed and deleted only when asked
  in its row. Docker's images stay in Docker's own store.
  On a cluster with Slurm only, one line for modules is allowed (Juanjose,
  2026-12-22, Q1645, [the Slurm plan](../design/slurm-plan.md); it takes
  effect when the cluster work is built): the cluster's settings have a
  field for a line such as `module load apptainer`, empty by default.
  Sandhill runs only what is typed there, at the start of its jobs, and
  never fills it in itself.
- Bulk ATAC-seq uses the same server rules and sandhill-nextflow (Juanjose,
  2026-11-29, [ATAC-seq plan](../design/atacseq-plan.md)). The first run
  keeps its BWA index in the reference release folder, alongside the
  filtered annotation and the problem-region and gene-start files for
  the assembly. Images share the existing cache. Delete the Work Folder
  keeps the results and the reference. Nearby genes' gene table, made from
  the release's annotation, is kept there too, beside BWA's index, made
  once with the same lock and receipt (Juanjose, 2026-12-06, question 788).
  JASPAR 2024's motif database is downloaded once into the analysis's
  `results/motifs`, after its line and the button that names the download,
  then used offline.
- FASTQ checksums for the nf-core Guides (Juanjose, 2026-12-14). The
  daemon reads the approved files on the device holding them while
  Nextflow runs. The run and report can finish while checksums are
  still being read. The daemon reuses the SHA-256 of the same file
  while its size and timestamps agree, and checks them again before
  saving the checksum and byte count to the analysis record. The report
  gives each FASTQ's full SHA-256 or says why it is unavailable, including
  when an older run never recorded one.
  On a cluster with Slurm only (Juanjose, 2026-12-22, Q1646,
  [the Slurm plan](../design/slurm-plan.md); it takes effect when the
  cluster work is built), the run's own job computes the checksums, not
  the daemon, which is on the login node there.
- What a pipeline run may use, and what it leaves out (Juanjose,
  2026-12-12, Q1262, Q1263 and Q1278; built 2026-12-13, `docs/design/performance-plan.md`, phase
  2; the alignments' 36 GB kept by Juanjose, 2026-12-13, Q1279). A run
  uses all but two of the server's processors unless Change…
  says otherwise (the rule stopped at 16 before), and the server's memory
  less 8 GB, as before. On a cluster with Slurm only (Juanjose,
  2026-12-22, Q1646, [the Slurm plan](../design/slurm-plan.md); it takes
  effect when the cluster work is built), each step asks Slurm for what
  it needs instead, within its partition's limits, since those numbers
  would be the login node's. For the two pipelines that align with BWA
  (ATAC-seq and ChIP-seq) the settings file asks 36 GB for an
  alignment's first try and nf-core's own 72 GB for a second, so that
  two alignments fit side by side; only the ask changes, never the
  command. Bulk RNA-seq's STAR and CUT&RUN's Bowtie2 keep nf-core's asks
  until a run of theirs has been measured. ATAC-seq leaves out deepTools'
  matrix over every gene body and the profile figure made from it, which
  Sandhill never shows, by switching that one step off: nf-core's own
  `skip_plot_profile`, which ChIP-seq uses (Q1107), would also drop the
  matrix at gene starts that Read quality's figure is read from. The
  review says "without its gene-body profile figure", and a run's
  methods say so when that run left it out. Measured on ENCODE's GM12878
  and K562: 4 h 40 min became 2 h 56 min with every peak file the same
  bytes, and the server's most memory in use went from 61 to 89 GB of
  132 GB. The work folder stays inside the analysis by default: on the
  lab server's fast disk the same run was 14% shorter (2 h 32 min), under
  the fifth Juanjose set for moving it (Q1263); Change… still offers it.
  ATAC-seq's HOMER steps (the gene nearest each peak) ask for 1
  processor and 24 GB for their first try, where nf-core asks 6 and
  36 GB, because each uses one processor and 17.8 GB (Juanjose,
  2026-12-13, Q1281; the same plan, phase 4): ENCODE's run took 2 h 45
  min where it took 2 h 56 min, with every peak file the same bytes and
  the same Read quality. ChIP-seq uses the same HOMER request for its
  sample and consensus annotations (Juanjose, 2026-12-14). In ENCODE's
  CTCF run, all five annotations used one processor and at most 17.5 GB.
  The review's time for ATAC-seq is set from these runs: on 14 cores, 950
  seconds for each GB of compressed reads, at least an hour, more cores
  than 30 promising nothing more, and 40 minutes for BWA's index, which
  measured 38 and 39 (ChIP-seq's review uses the same 40 minutes; an
  hour and a half was the first estimate). For ENCODE's run on 30 cores
  it works out 2 h 57 min ("about 3 hours" in the review), where it
  worked out 5.8 hours; on 16 it said 9.6.
- The quick count's adding up reads the annotation with Perl when the
  device has it, and with R otherwise (the same plan, phase 2): one rule
  for both, held to the same tables by a test. tximport's own summing is
  untouched.
- What Sandhill has put here, and uninstalling (Juanjose, 2026-11-20;
  `docs/design/clean-footprint-plan.md`, section 7): Sandhill's Files,
  the last row of Settings → Resources and Storage, opens What Sandhill
  Has Put on This Mac (or on the server's name) with Resources and
  Storage still selected, the device tabs of every page about one device
  and a Back button at its foot (Juanjose, 2026-11-27,
  `docs/design/ui/welcome-sidebar/sidebar-page.html`: it was the sidebar
  row On This Computer, whose title said This Computer on a server too).
  It shows the device chosen in Welcome, and lists, any time and per device,
  Sandhill's folder part by part with sizes, the places the system
  decides (macOS's folders for `dev.sandhill.ide` and the temporary socket
  folder), shared folders Sandhill created for agent accounts,
  old places, what it installed into the user's R and Python, and the
  agents it installed. Uninstall Sandhill is a card at its foot: what
  it installed into the user's R and Python is ticked, the agents it
  installed are not (sign-ins stay), history is kept unless the user
  ticks deleting it, this device is ticked and others are not. A review
  shows what goes, what stays and the commands; Uninstall stops the
  device's work, removes what it can, and a finisher removes the folder
  and macOS's folders once Sandhill has closed (leaving a list on the
  Desktop only if something couldn't go). Projects, their `.sandhill`
  folders, data and results are never touched. The app remembers
  servers it was uninstalled from, so they don't reinstall by themselves.
- Files for servers (Juanjose, 2026-11-21; `docs/design/server-files-plan.md`):
  a release has a small Mac download that leaves out the Linux builds of
  sandhilld, Ark, ty and ruff, and a full one with everything inside.
  The small app carries their names, sizes and checksums; the first time
  a server of a kind needs one, Connect downloads it from the release
  page into `~/.sandhill/cache/servers/<release>` without a separate
  question, saying what and how big on the connecting line. A download
  that doesn't match its checksum is thrown away. A newer app deletes
  the older versions' files. Builds of `main` and local builds stay full.
- A damaged helper download (Juanjose, 2026-12-06, Q707 B): when ty, ruff
  or Ark arrives damaged, Connect still installs sandhilld and connects;
  the damaged file is thrown away, and the server's page in Welcome says
  which helper is missing, why, and what it turns off until a later
  Connect brings it.
- ARM Linux servers are dropped for now (Juanjose, 2026-11-25). Sandhill keeps
  the Intel/AMD (x86-64) Linux server tools and the Apple-silicon Mac's
  Ruff and ty. Connect reports that ARM Linux is unsupported before
  downloading or installing anything. Bringing it back means restoring
  the ARM Linux targets for sandhilld, Ark, Ruff and ty in the build
  scripts, release download list and the connection's target selection.

## Folder trust
- Folder trust (Juanjose, 2026-11-12): the first open of a folder asks once;
  trust is kept by the daemon on that device (never in the folder) and covers
  the folders inside. Untrusted is Restricted Mode: files, saved outputs and
  previews only; no kernels, Terminal, Jobs, Git, language servers or agents,
  enforced by the daemon. Projects opened before it existed are trusted. Tell
  Codex about folder trust per run. Claude Code's trust question is
  answered by the user.
  The question is a card in the quit and close cards' style (Juanjose,
  2026-11-16): the project's icon and "Trust x?" on one row, under it the
  device and the folder it is in, one sentence, then full-width buttons
  stacked: Trust Folder (default, Enter) and Open in Restricted Mode
  (Escape, or a click outside the card).
  An Explore a Table session (Juanjose, 2026-11-19) makes nothing beside the
  tables when they open: it starts in Sandhill's own storage (the daemon's
  `explore/` folder, trusted, holding links to the tables), which a
  session not kept leaves when it closes. Sandhill asks "Keep the
  plots and steps from <table>?" on Save Session…, Export…, and closing
  after making a plot or export (Keep, Don't Keep, Cancel); the user may
  change the folder name ("<table> (Sandhill)" at first) and where it
  goes (the table's folder at first). Kept, it gets links to the tables,
  `results/` and `steps.R`, and is trusted alone, not the folder around
  it. A folder made by Start an Analysis (Juanjose, 2026-11-21;
  `docs/design/guided-analysis-plan.md`) is trusted the same way when
  Sandhill makes it, the folder around it not. Neither copies the user's
  files (Juanjose, 2026-11-22, `docs/design/analysis-links-plan.md`): `data/`
  and a kept session hold links to them; a moved or deleted original is
  named in the Guide with Locate…, which takes only the same file (same
  SHA-256). Analyses made before keep their copies. Saving an edit to a
  linked input shows the original’s location and offers Save Original or
  Cancel. Save Original writes to that file and keeps the link. Autosave
  leaves the edit pending (Juanjose, 2026-12-05). Quitting asks the same
  for each unsaved linked edit, one at a time: Save Original writes it and
  the quit goes on; Cancel stops the quit and keeps the edit (Juanjose,
  2026-12-05).

- Immunofluorescence (Juanjose, 2026-12-01, questions 464, 471, 485, 486
  and 491): sandhill-imaging is a dedicated environment made on request on
  the device holding the images. Its install is recorded and offers Check
  and Repair. Readers and quality checks run there. The connection carries
  only display tiles and results for the image view. Project display copies
  live inside the analysis, with their storage size and a confirmed Delete.
  Originals remain linked on their device. Image jobs continue when the app
  closes.

- Immunofluorescence cells (Juanjose, 2026-12-01, questions 464,
  473 and 486). Find the cells adds its software and checksum-pinned
  model to sandhill-imaging after its own review. Cellpose has a separate
  review. Check and Repair restores the tools the person chose. The
  model is kept in Sandhill's environment and jobs use that copy
  offline. A reviewed archive or its exact weights can be supplied
  from a file copied to the device. Download on This Mac and Send also
  bundles the reviewed software and models for the server's platform
  and checks the copy against the pins before installing offline
  (Q522, 2026-12-01). The networks use Apple's chip on
  a Mac and the processor on a Linux server by default. The device is
  recorded in the analysis.

- Immunofluorescence cell-finder setup and retry (Juanjose, 2026-12-01,
  Q503–Q506). The classical review adds the pinned scikit-image and
  Shapely packages and their dependencies. InstanSeg adds PyTorch and
  its model. The comparison trial is optional and uses InstanSeg and
  the classical finder. Cellpose has a separate review in the step.
  A graphics-chip error stops the whole run. Retry uses one device
  for every sample, with a choice of the processor or the chip.

- Immunofluorescence areas and vessels (Juanjose, 2026-12-02, Q530,
  building Q464, Q468, Q471 and Q473). Pixel measurements run in blocks
  on the image's device. A large untiled original gets a display pyramid
  with its time and size recorded. A tiled TIFF can serve its native
  levels. NVIDIA has a separate reviewed runtime for InstanSeg on
  x86-64 Linux with a supported card. Processor remains the Linux
  default. Bio-Formats has its own reviewed runtime on Apple silicon
  and x86-64 Linux. Both are Sandhill-managed; they have independent
  Check and Repair, and image jobs run with the app closed.

- Immunofluorescence large images and optional tools (Juanjose, 2026-12-02,
  Q544–Q547). Read native tiles when present and prepare copies only
  for channels in use. Ask before creating a large untiled copy. Area
  work keeps completed mask blocks when stopped and can reuse them with
  the same inputs. Detect the NVIDIA card, driver and compute capability
  on the server and offer the pinned CUDA runtime with its review in
  Find the cells and list it in Welcome's R and Python. Bio-Formats is a separate
  reviewed addition and reads fluorescence VSI by window on the
  measuring device.

## RT-qPCR

- RT-qPCR's phase 1 runs in the daemon itself on the device that holds
  the exports (Juanjose, 2026-12-08, `docs/design/western-qpcr-plan.md`):
  no environment is made. Western blot will use `sandhill-imaging`'s
  first part (Q1020).
- RT-qPCR's phase 2 (2026-12-08, Q1060): the project's R session starts
  once Replicates and blanks is done, for Compare groups' tests and the
  figures, and reads none of the machine's exports as a table; the
  reference genes and each sample's relative expression are still
  worked out by the daemon.
- Selecting wells on Your plates (Juanjose, 2026-12-14, Q1347, "A 加上"):
  a drag across the wells selects the rectangle it spans in place of the
  selection, and a ⌘-drag adds the rectangle to it; a click on a well
  still puts that one well in or out. A column number, a row letter or the
  empty corner above A1 adds that column, row or the whole plate to the
  selection, and takes it out again when all of it was already selected;
  the rest of the selection stays, as with a click on one well. The
  headers answer the pointer as rows do, with the hover wash and the
  Mac's arrow (the pointing hand stays for links, Q962). Only the wells
  the export lists, those that hold something, are ever selected; a drag
  may start on an empty well. 96- and 384-well plates work alike. The
  selection's line names a whole rectangle by its corners ("B2–D5 · 12
  wells"); past six wells it gives the Cqs as their range, and past four
  samples it names the first three and how many more.

## Western blot

- The faint mark (Juanjose, 2026-12-09, Q1140, settling Q1046's trial;
  `docs/design/western-qpcr-plan.md`): a band is marked faint when it is
  under three times its lane's noise, or under a tenth of the same band
  in its strongest lane. Its words say its number may be noise. It was
  tried on Lewis's, Radziwon's and Starost's blots: it marked every empty
  lane beside a band and no clear band.
- Copies saved for a figure are set aside when the imager's own pictures
  are there, and measured only through "This is the only picture I
  have": JPEGs and PNGs, colour, 8 bits beside 16-bit pictures, and
  (Juanjose, 2026-12-09, Q1142) a 16-bit file ImageJ saved, with pixels
  at 65,535 or beside the imager's own pictures.
