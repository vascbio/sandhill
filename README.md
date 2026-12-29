# Sandhill

A fast, light editor for R and Python bioinformatics on Apple silicon Macs.
Work in notebooks and scripts, follow a guided analysis of sequencing reads,
microscope images, Western blots or qPCR plates, or use Claude Code and
Codex with your live R and Python sessions. Open a project on your Mac or
on a Linux server over SSH. Work on the server carries on when your Mac
disconnects.

> **Early preview.** Sandhill is at version 0.1.0. Expect rough edges.
> [Report a problem](https://github.com/vascbio/sandhill/issues/new/choose)

![A Sandhill window in the light theme. The notebook shows UMAP plots and a marker table. An AnnData object is open in Variables, a dot plot is in the Console, and the AI pane shows Claude Code's start page.](docs/readme/screenshot-light.png)

![The same window in the dark theme.](docs/readme/screenshot-dark.png)

*A single-cell notebook in Sandhill, in light and dark.*

## Why Sandhill

**Built for large notebooks and tables.** Sandhill is a native Mac app
written in Rust. The Data Explorer draws the rows and columns you can see
and fetches more from your session as you scroll.

**More memory for your data.** In the measurements below, Positron used
about 7 to 23 times as much memory as the earlier Sandhill build.

**Work keeps running when you leave.** R and Python sessions, long jobs,
terminals and AI agents run in a background program on your Mac or server.
Choose **Keep Running and Quit** and come back to your results later. A
Guide's step also runs to its end with the project closed. A server can
keep working while your Mac is asleep or offline.

**AI agents in your live sessions.** Claude Code and Codex can see the
variables, tables and plots you have in memory. They can run code in the
same R and Python sessions you use.

**Guides from the bench to the sequencer.** Guided analyses take you
from your own files to figures and a report with your methods, one step
at a time. They cover RNA-seq, ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag
reads, microscope images, Western blots and RT-qPCR.

### Measured against Positron

These measurements used the previous Sandhill interface and Positron on
the same Mac, with the same files and steps.

![Time and memory for Sandhill and Positron. For a 2,002-cell notebook, Sandhill took 0.64 s and used 195 MB. Positron took 180 s and used 4.5 GB. For a 32,738-column table, Sandhill took 1.05 s and used 137 MB. Positron took 0.57 s and used 1.6 GB. For a 30,005-line R script, Sandhill took 0.76 s and used 155 MB. Positron took 0.58 s and used 1.0 GB. At start-up, Sandhill took 2.05 s and used 137 MB. Positron took 3.49 s and used 955 MB. While scrolling the notebook and the script, Sandhill used 0.34 and 0.22 cores. Positron used 1.12 and 0.40 cores.](docs/readme/performance.svg)

In those tests, Positron opened the R script and the wide table faster. It
scrolled the large notebook a little more steadily, at 60 frames a second
to Sandhill's 57.
[How we measured, and the full results](docs/comparison/positron.md).

Positron also runs on Windows and Linux and supports many VS Code extensions.

## Start an analysis

Sandhill opens on Welcome. Choose **Start an Analysis** and say what you
have: an experiment you are planning, data from your own experiment, a
table, a project folder or a study in GEO. For your own data, the
**Guide** tab takes you through each step. It saves tables and figures in
the project, shows which step is running and for how long, and writes a
report with your methods. Sandhill asks before installing tools or
downloading a reference. An AI account is optional.

**Before the experiment**

- **Plan sample size.** Work out how many animals or independent samples
  a new study needs, from the way it will be done: two groups, before and
  after, two factors, time to an event and others. Sandhill gives the
  number with a paragraph for your methods and the R code.
- **An experiment I’m planning.** For bulk RNA-seq, ATAC-seq, ChIP-seq,
  CUT&RUN and CUT&Tag, **Experiment design** suggests how to prepare the
  samples and what to ask the sequencing facility for, each suggestion
  with its source, and writes the facility's sheet. When the reads
  arrive, the Guide compares them with the plan. For a Western blot or
  RT-qPCR, it plans the gel's lanes or the plates, and the Guide reads
  that layout back.

**Sequencing**

- **Bulk RNA-seq.** Start with a gene count table or with FASTQ files on
  your Mac or a connected Linux server. The quick count uses Salmon, and
  can count a folder of several experiments once and make an analysis for
  each. On a server, the full pipeline, nf-core/rnaseq, also keeps the
  alignments. The Guide uses the counts to check sample quality, find
  genes that differ between groups, and look for enriched pathways.
- **Single-cell RNA-seq.** Start with filtered 10x data from Cell Ranger,
  one output per sample, or count reads from a 10x Chromium 3′ library's
  FASTQ files. Choose R with Seurat and scop or Python with OmicVerse. The
  Guide checks cell quality, finds clusters and marker genes, and helps
  you name the clusters. It can compare conditions when you have enough
  samples.
- **Bulk ATAC-seq.** Start with FASTQ files on a Linux server, where
  nf-core/atacseq finds the peaks. The Guide then checks read quality,
  finds regions that open or close between groups, names the genes near
  them and looks for enriched pathways. **Motifs** finds the factors
  whose DNA motifs mark the regions that changed most, and those more
  common in the open regions than in the rest of the genome.
- **ChIP-seq, CUT&RUN and CUT&Tag.** Start with FASTQ files on a Linux
  server, where nf-core/chipseq or nf-core/cutandrun finds the peaks.
  ChIP-seq needs each sample's input control. CUT&RUN and CUT&Tag can use
  IgG, input DNA or no control. The Guide finds peaks gained and lost
  between groups, and looks for motifs when the antibody is for a
  transcription factor.
- **The Pipeline map tab.** While an nf-core pipeline runs, a metro map
  shows each step. Each station shows its samples' state, time and log.
- **The Signal tab.** In the ATAC-seq Guide and the one for ChIP-seq,
  CUT&RUN and CUT&Tag, see the coverage tracks with the genes below them,
  step through the changed regions, save a view as a figure, and copy the
  tracks to your Mac.

**Images, blots and qPCR**

- **Immunofluorescence images.** Start with the microscope's own files
  (Zeiss `.czi`, Leica `.lif`, Nikon `.nd2`, Olympus `.oir`, OME-TIFF or
  TIFF). Sandhill shows them in its own image view and checks every
  picture before anything is measured, correcting uneven light and
  bleed-through. It finds the cells with InstanSeg, or Cellpose if you
  ask, lets you check and fix them, and measures positive cells and
  positive areas, including vessels. Regions can be drawn in QuPath and
  brought back.
- **Western blot.** Start with the imager's own pictures (Bio-Rad,
  iBright, Amersham, Azure, LI-COR or a film scan). Sandhill finds the
  lanes and bands, evens out the loading with total protein or a
  housekeeping protein, and compares the groups. It cuts the blot for a
  figure and keeps the uncropped blots that journals ask for.
- **RT-qPCR.** Start with the machine's export (Bio-Rad CFX, Applied
  Biosystems and QuantStudio, LightCycler, RDML or a plain table).
  Sandhill checks the replicates, the blanks and the melt curves, checks
  that the reference genes are steady, and works out the fold changes.
  The report includes the MIQE checklist.

**Tables**

- **A study in GEO.** Enter the study's GSE number from the Gene Expression
  Omnibus. Sandhill looks for bulk counts or filtered 10x files it can use
  to set up the analysis.
- **A table someone gave you.** Open it in **Explore a Table** to look
  through it and make plots. With gene counts and sample groups, you can
  also compare gene expression and look for enriched pathways.
- **Your own measurements.** Choose **New Table…** in Explore a Table, or
  **Other measurements** under Images, blots and qPCR, to type numbers
  from any assay or paste them from Excel. **Compare Groups** picks the test
  from how the experiment was done: two groups or more, two things varied,
  the same subjects measured again, repeats inside each sample, or several
  measures in one table. It says the answer in a sentence, draws every
  value, and writes an R script and a methods paragraph. There are also
  tables for dose curves and correlations, for survival times and for
  counts. **Add to Page** puts several figures on one page, and **Save as
  One File…** packs the session to send to someone. The image, Western
  blot and RT-qPCR Guides compare their groups the same way, and
  **Explore This Table** opens their numbers here.

**Figures and the report**

- **Figure options.** In Explore a Table and every Guide but the
  single-cell one, **Options…** changes how a figure looks, such as its
  labels, text size, axes and title. One set of colours serves the whole
  project, with a colour-blind safe choice.
- **Slides and scripts.** **Write the Report** also makes PowerPoint
  slides of the figures the steps saved, a methods slide for each step,
  and the R script behind each figure, ready for a paper or a grant. The
  single-cell and image Guides write the report without these.

## What's in it

- **Welcome.** Sandhill opens here. **Start** has **Recent**, **Start an
  Analysis** and **R and Python**. **Devices** lists this Mac and your
  servers. **Settings** has **General**, **Agents**, **Resources and
  Storage** and **Trusted Folders**.
- **Notebooks and scripts.** Run R and Python scripts, Jupyter notebooks
  (`.ipynb`), Quarto documents (`.qmd`) and R Markdown (`.Rmd`). Notebook
  outputs appear under the cell. A Quarto or R Markdown document opens as
  one page, exactly as the file is, with each chunk's results under it,
  interactive tables and plots included. Outputs come back when you
  reopen the file. Quarto and R Markdown keep
  them in a folder beside the document, such as `.analysis.qmd.out/`. In
  R, completion offers templates whose blanks you fill in with Tab.
- **Familiar panes.** The left column has Files, Variables, Git and
  Packages. The middle has your documents, with the Console, Terminal and
  Jobs below them. The right column has the AI, the Viewer and Help. The
  Console shows how long a run has taken. The Data Explorer lets you sort,
  filter, inspect column statistics and copy a block of cells in a live R
  or Python session. The Viewer shows HTML widgets, Shiny apps and Quarto
  previews.
- **Plots.** A plot stays where it was drawn: under its Console run,
  notebook cell or Quarto chunk, in the AI's reply, or in its Guide step.
  Open it in the plot window to zoom in and save it as PNG, SVG, PDF or
  TIFF, at any size or at a journal's column width.
- **Cell map.** A Seurat object, AnnData or SingleCellExperiment in
  Variables gets a map button. It opens the object's UMAP in a tab, drawn
  by your Mac's graphics chip. Colour the cells by any column, zoom and
  pan, and see the cell under the pointer. The map follows each run.
- **Projects.** Open each analysis folder as a project in one shared
  window. Switch devices and projects in the title bar. Find pinned,
  running and recently opened projects under **Recent** in Welcome.

## Get Sandhill

Sandhill needs an Apple silicon Mac (M1 or newer) with macOS 14 (Sonoma)
or later. The Ubuntu desktop app is on hold. The Mac app can connect to
Linux servers.

**Download a build from GitHub Actions.** Sign in to GitHub and open a
recent successful **Mac app** run on `main`. Under **Artifacts**, download
**Sandhill-macos-arm64**. Unzip the download, then unzip the
`Sandhill-macos-arm64.zip` inside and move `Sandhill.app` to Applications.
These downloads are kept for a week and include the Linux server tools.
[Mac app builds](https://github.com/vascbio/sandhill/actions/workflows/mac-app.yml)

**Build from source.** You'll need Rust 1.97 or later and Zig 0.17. Run
these commands from the repository folder to open the app from source.
For a `Sandhill.app` you can keep in Applications, see the
[Mac build instructions](app/README.md).

```sh
cargo build --locked -p sandhill-daemon
cd app
GHOSTTY_VT_FROM_SOURCE=1 cargo run
```

**Preview releases.** The first preview release is still to come. Published
previews will have Mac disk images. [GitHub Releases](https://github.com/vascbio/sandhill/releases)

**The first time you open a downloaded build.** If macOS blocks the app,
open **System Settings → Privacy & Security** and look for **Open Anyway**.
[Apple's instructions](https://support.apple.com/en-us/102445)

**Set up R and Python.** In Welcome, open **R and Python** to use the
environments you already have or set up Sandhill's own. Sandhill finds
conda and mamba environments and project environments made with venv or
uv. To run code, Python uses `ipykernel`, and R uses Ark or IRkernel. The
page shows what is ready and helps install what is missing.

**What Sandhill connects to.** Sandhill sends no analytics, crash reports
or update checks. It goes online only for what you ask. Sandhill uses SSH for servers. It can
download packages, public studies from GEO, analysis references, nf-core
pipelines with their containers, and the tools that find cells in
microscope images. It also loads images linked in documents and the web
files an interactive plot needs, fetches skills you choose to install and
reaches the connectors you add. If you choose g:Profiler for pathways,
your gene lists go to its website. When you use Claude Code or Codex, your
messages and the data the agent reads can go to Anthropic or OpenAI under
your account.

## Work on a server

In Welcome, choose **Devices → Connect to Server…** and enter the same
SSH destination you use in Terminal. Then open a folder on the server.

- **SSH.** Sandhill uses your Mac's SSH settings, keys, SSH agent and jump
  hosts. Set up a key so it can sign in without a password prompt.
- **Linux.** Use an Intel or AMD server (x86-64). Sandhill installs its
  background program, `sandhilld`, on the first connection. No
  administrator access or extra firewall ports are needed. The background
  program is tested on Ubuntu 24.04. The bundled Ark kernel for servers
  with R needs glibc, which Ubuntu provides.
- **Your tools.** Sessions use the same search path as your login shell,
  so Sandhill can find conda and your other tools.
- **Pipelines.** The nf-core pipelines need Apptainer, Singularity or
  Docker on the server. Sandhill installs no container system. When the
  server can't download a pipeline's reference or the tools for finding
  cells, Sandhill can download them on your Mac and send them.
- **After a dropped connection.** Choose **Connect** from the device menu
  in your project window. Work keeps running on the server, where
  Sandhill saves the session's output for when you return.

## Removing Sandhill by hand

**From Welcome.** Open **Settings → Resources and Storage → Sandhill’s
Files**, then find **Uninstall Sandhill**. Review what it can remove from
the Mac and any servers you select. You can choose whether to remove
packages Sandhill added to your own R and Python or delete your history.
The review also lists what it keeps, including projects, data and results.

**By hand.** Open **R and Python → What Sandhill Installed** to review
packages and environments it added. Quit Sandhill. If asked what to do
with running work, choose **Stop All and Quit**. Move the app to the Trash.

1. In Finder, choose **Go → Home**. Show hidden files with `⌘⇧.` and
   remove the `.sandhill` folder. To save your conversations and run
   history, move its `state` folder somewhere safe first.
2. In Finder, hold Option while opening **Go**, then choose **Library**.
   Move these Sandhill files and folders to the Trash if you find them.

   - `Application Support/dev.sandhill.ide`
   - `Caches/dev.sandhill.ide`
   - `HTTPStorages/dev.sandhill.ide`
   - `HTTPStorages/dev.sandhill.ide.binarycookies`
   - `Preferences/dev.sandhill.ide.plist`
   - `Saved Application State/dev.sandhill.ide.savedState`
   - `WebKit/dev.sandhill.ide`

3. On each server you used, remove the `.sandhill` folder in your server
   account's home folder.

## Agents

The AI is the first tab in the right column. Show or hide that column
with its button in the title bar or press ⌘I. Sandhill runs Claude Code
and Codex in your project folder, on the Mac or server where the project
lives. Install them and sign in with your own account under **Welcome →
Settings → Agents**.

- **Model and effort.** Click the model name in the message box or type
  `/model`. Each agent has its own tab. Pick a model and how much effort
  it spends on a reply, from the levels that model offers.
- **Code and edits.** New conversations send code to the **Console**.
  Choose **Code File** in a notebook or script to put it in the document.
  Use **Review** to see the file changes the agent reports.
- **In a Guide.** The AI can see the step you have open. **Ask AI** puts a
  question about a step, a figure or a warning in the message box. A
  change the AI suggests waits for you to press **Apply**, and a step it
  wants to run waits for **Run**.
- **Skills, connectors and usage.** These are tabs under **Agents** in
  Welcome. Add skills (instructions an agent can follow) and connectors
  (such as Open Targets or BioMCP) on the device where you need them. Both
  agents can use them. The **Usage** tab shows activity from Sandhill
  conversations.
- **Conversations.** **Keep Running and Quit** lets an agent finish its
  work in the background. Open the project again to see the conversation.
  When you edit a message or choose **Ask Again**, the earlier version is
  kept. While Sandhill is open, a notification can tell you when an agent
  is waiting for you or a long turn has ended.

## How it fits together

The Mac app uses native views through nsh. It connects to `sandhilld`, the
background program, on the same Mac or over SSH to a server. On either
device, `sandhilld` runs R and Python sessions, jobs, terminals, language
tools and AI agents. It keeps a record of session output so the app can
show it when you return. Agents use its tools to reach live sessions,
skills and connectors.

The design, with the reasoning behind each choice, is in
[docs/design.md](docs/design.md).

| Path | What |
|---|---|
| `app/` | The Mac app and its separate Cargo project. [Building Sandhill](app/README.md) |
| `crates/daemon` | `sandhilld`, the background program |
| `crates/proto` | The messages and connection code shared by the app and terminal client |
| `crates/link` | Connects to `sandhilld` on the Mac or installs and reaches it over SSH |
| `crates/cli` | `sandhill`, the terminal client for scripting and testing |
| `packaging/` | Optional service files for Linux (systemd) and macOS (launchd) |
| `docs/` | [Design](docs/design.md), [protocol](docs/protocol.md) and [decisions](docs/decisions/) |

### Try the background program on its own

Start it from the repository folder in one Terminal window.

```sh
cargo build --release
./target/release/sandhilld serve
```

From the same folder in another Terminal window, run these commands with
a Python kernel named `python3`.

```sh
./target/release/sandhill kernels
id=$(./target/release/sandhill start python3)
./target/release/sandhill run "$id" 'print("hello")'
./target/release/sandhill history "$id"
```

Run `tools/test.sh --workspace` from the repository folder to check the
background program and its tools. The app has its own checks in `app/`
on macOS. Tests that need a kernel skip when it is missing, and the run
ends with which were skipped and why.
[Mac app checks](app/README.md#checks)

Automated checks use human data or synthetic fixtures. The mouse reference
and annotation checks are for manual runs.

- Set `SANDHILL_GEO_MOUSE=1` to run the
  [two mouse GEO checks](crates/daemon/tests/fixtures/geo/README.md#geo-bulk-rna-seq-fixtures).
- Set `SANDHILL_SCSA_DB` to a local `pySCSA_2023_v2_plus.db` to run the
  scoring checks that use the human and mouse marker database.
- Set `SANDHILL_PATHWAY_REFERENCE_DIR` to a local folder with
  `GO_Biological_Process_2021.txt` and `WikiPathways_2019_Mouse.txt`
  to run the offline mouse Pathways check.

The SCSA and Pathways checks also require `SANDHILL_TEST_OMICVERSE_ENV` to
point to a dedicated test environment.

## License

Sandhill is a non-commercial project and free, open-source software. You
can use, change and share it under the GNU General Public License, version
3 or any later version. If you share a changed version, use the same
license and make its source code available. [Full license](LICENSE)

Positron is a product of Posit. Sandhill is independent of Posit.

The libraries Sandhill builds on keep their own licenses. Some of the
artwork comes from Gruvbox Material Icons, Lucide and Developer Icons.
The notices give the terms for each source and logo. Vendor trademarks
remain their owners' property.
[Icon attribution notices](docs/design/ui/icons/vendor/NOTICE.txt) · [Icon sources](docs/design/ui/icons/MAPPING.md)
