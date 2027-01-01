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
- Beyond the checks and tests Conventions requires, run no tests, timings,
  before-and-after comparisons or experiments that weren't asked for, and
  don't repeat a passing run unless the code has changed since. When Juanjose
  is only asking or exploring, answer from what you know instead of running
  things.
- Checks and test runs on real data use human data only; never test other
  species, your own reference files or mouse (Juanjose tests mouse himself)
  (Juanjose, 2026-11-28).
- Before a big change, write a plan and wait for Juanjose to approve it (Juanjose
  may change it). Small fixes Juanjose asked for need no plan.
- Do what Juanjose asked. If you notice other work worth doing, list it at the
  end and leave it alone.
- Don't read `TODOS.md` or suggest work from it: it holds Juanjose's own
  reminders (Juanjose, 2026-11-24).
- Design and building are separate steps; design answers go into the
  design docs below.
- Commit as work is done. Push to GitHub only when Juanjose says so, for
  that push: every push runs about 45 minutes of checks (Juanjose,
  2026-11-26).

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
  The second click of a double click never lands on a red button: make one with
  `widgets::red_button` or `window::danger_button`, which see to it.
  The row keeps its height, one line says what will happen, and Escape is Cancel.
  Keep a card for actions that affect a whole file, project or the app.
  Cards use the floating surface; one that stops the window dims what is behind it a little.
- To tune a number of `look.rs` (a colour, corner, gap, size, shadow or glass
  tint), don't build for each try: `tools/live-look.sh` shows it in the open
  test window as the file is saved ([how](docs/live-look.md)).

## Conventions
- `app/` is its own Cargo project (`[workspace]` of its own, own
  `Cargo.lock`, pinned nsh versions), so a root
  `cargo build` doesn't build it. Check it with `cargo fmt`, `cargo clippy
  --all-targets -- -D warnings` and `../tools/test.sh` inside `app/`.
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
  Current stack: nsh 0.12.0 (`nsh-core`, `nsh-base`,
  `nsh-platform-macos`, `nsh-gpu`, exact versions, no `js`; `shader` is on
  for the cell map: Juanjose, 2026-12-04,
  `docs/design/done/cell-map-plan.md`);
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
  if the test interpreter or kernel is missing. They never
  use personal environments or write Python bytecode. Never install into
  or change Juanjose's R libraries or Python environments.
  A test that skips says so with `sandhill_proto::skips` (`skips::test`, or
  `skips::part` when the rest ran), never in words of its own; the shared
  checks in `crates/daemon/tests/common` and `app/tests/support` say it
  themselves. `tools/test.sh` takes `cargo test`'s arguments, runs each
  big test as a process of its own, 16 at once on this Mac, and ends with
  what failed and the line that runs only those again, the ten slowest,
  and how many were skipped, which and why, here and on GitHub's summary
  page (Juanjose, 2026-12-24 and 2026-12-25).
  Each side's big tests are one program, `tests/all.rs`: a new test file
  gets its `mod` line there, and `tools/test.sh --test all plots::` runs one
  file's tests (Juanjose, 2026-12-25).
  A test finds only the agents it makes itself, on the `PATH` it gives;
  the few that need a real one skip unless `SANDHILL_TEST_CODEX` or
  `SANDHILL_TEST_CLAUDE` names it (Juanjose, 2026-12-22).
  Their temporary folders come from `crates/daemon/tests/common`
  (`common::tempdir()`), which kills the kernels and test daemons started
  from a folder before deleting it: kernels outlive their daemon by design,
  and plain `tempfile` folders left 183 of them running (Juanjose,
  2026-11-14).
  No test writes into the real `~/.sandhill`: the app's unit tests start
  with a temporary `HOME` (`app/src/test_home.rs`), a screen test sets its
  own, and GitHub's app checks fail if one is left there (Juanjose,
  2026-12-22).
  A test that opens a terminal or runs a job from a daemon inside its own
  program gives that daemon `common::subprocess::sandhilld_with_own_home`,
  so that the login shell leaves no history in the real home folder
  (Juanjose, 2026-12-22).
- Property tests (Juanjose, 2026-12-05,
  `docs/design/property-tests-plan.md`): a fix to a function with a
  wide range of inputs (a parser, a format, a list of states) gets a
  property test of the rule it broke, written with proptest, a
  test-only dependency that never ships. Each passes on the code it is
  committed with, or comes with a fix. A counterexample is told to
  Juanjose, fixed with its own example test holding the shrunk input,
  and proptest's `proptest-regressions/` files are committed. Pushes
  run 256 cases; the weekly Deep checks workflow runs 10,000,
  Kani's proofs and the app's big tests on Liquid Glass. Fixes on
  screen, with a real kernel or about timing keep their screen and
  real-kernel tests instead.
- Output building (`crates/daemon/src/outputs.rs`) and finding Quarto chunks
  and their ids (`crates/daemon/src/qmd.rs`) live in the daemon crate, and
  the app uses them from there. A change gets a case in
  `tests/fixtures/outputs.json` or `tests/fixtures/chunks.json`.
- Icons are generated by `docs/design/ui/icons/build.py` from `catalog.json`,
  the two source maps and pinned original SVGs under `vendor/`. Change those
  inputs, not generated SVGs; the app embeds the output, and the mockup uses
  the same art. The crane and app icon sources remain in
  `docs/design/ui/brand/build.py`; then `node app/assets/icon/make.mjs`.
- Before committing, run `cargo fmt`, `cargo clippy --workspace
  --all-targets -- -D warnings` (in `app/` too when it changed) and the
  tests that the change touches. The full suites run once, on the final
  code before it is merged: `tools/test.sh --workspace`, or
  `tools/test.sh --both` when the app changed, which runs the app's too
  (Juanjose, 2026-12-24, Q1833). One full run at a time on this Mac: the
  script waits for its turn by itself, and a run of a few named tests
  doesn't wait (Juanjose, 2026-12-25). If main moves after it, run again
  only the tests that the new commits or your changes to meet them touch.
- Before a merge, when anything under `crates/` changed, check the final
  code for Linux too, on this Mac, in about a minute (Juanjose, 2026-12-25):
  `cargo-zigbuild clippy --target x86_64-unknown-linux-musl --workspace
  --all-targets -- -D warnings`. It finds what only Linux refuses, such as
  a parameter that only a Mac uses, before a push does. It runs no tests,
  and the app isn't part of it.
- Which test a change gets (Juanjose, 2026-12-25,
  `docs/design/done/slimmer-tests-plan.md`):
  - What code alone decides gets a small test beside it. A sentence or a
    state of a page is a row in that page's table test.
  - A big test (the daemon, R or Python, a window) is for what a small one
    can't show: that nothing is lost when something is closed, stopped or
    killed, that an agent does nothing without Run, that R and Sandhill
    agree on a number, that a key or a press reaches its place.
  - One big test for a rule: with each R kernel once, and in one Guide where
    the Guides share the code. Another Guide gets its own only for code of
    its own.
  - Look first for a big test that starts the same things, and add the check
    there, with a message that names it.
  - Wait for what should appear, never for a time. A fixed pause is right
    only where the pause is the check ("nothing happens for 5 seconds"). A
    test that must hit a moment has the program stop there (a file that it
    waits for), not a time to be quick enough in.
  - `tools/test.sh` ends with the ten slowest tests. A new one among them
    says in its comment why it has to be that slow.
- The version stays 0.1.0 until Juanjose judges Sandhill stable, with no
  obvious bugs (2026-11-13). It is written in `Cargo.toml`,
  `app/Cargo.toml` and the bundle `Info.plist` in
  `.github/workflows/mac-app.yml`; change all three together.

## Design docs
One line per plan, so that this file stays short: dates, question numbers,
results and pictures go in the plan, and decisions in `docs/decisions/`.
Read a plan before changing what it covers: some answers are only there.
The plans are history: where they differ from this file or
`docs/decisions/`, those win.
- `docs/design.md`: architecture decisions and why (read before changing it).
- `docs/design/bioinfo-ide-framework.md`: the original design for the whole IDE: goals, server and kernels, Projects, panes.
- `docs/design/agents-v2-plan.md`: the AI agents plan (chat pane, Claude Code and Codex, @ and # mentions).
- `docs/design/gpui-plan.md`: the trial of GPUI, which the Mac app was drawn with until it moved to nsh.
- `docs/design/done/nsh-rewrite-plan.md`: the rewrite of the Mac app on nsh, which it runs on now.
- `docs/design/done/welcome-back-plan.md`: Welcome as the window Sandhill starts on, with Recent and Start an Analysis.
- `docs/design/look-refresh-plan.md`: the look and feel refresh (conversations, message box, panes, popups, motion).
- `docs/design/done/quarto-page-plan.md`: Quarto documents as one page with results under each chunk, larger headings, and pictures in the text. The old cell view was removed on 2026-12-27.
- `docs/design/done/cell-map-plan.md`: the cell map, a UMAP drawn by the Mac's graphics card in a tab: colours by a column or a gene, picking cells, saving a figure.
- `docs/design/less-code-plan.md`: removing code and files that Sandhill does not use. Open: phase 5, which waits on nsh.
- `docs/design/property-tests-plan.md`: property tests for past bugs and the rules the code relies on.
- `docs/design/done/slimmer-tests-plan.md`: slimmer tests: the full run side by side, waste and repeats out, one test program for each side, and when a change needs a big test.
- `docs/design/report-slides-plan.md`: the Bulk Guides' Report step: slides and scripts, and figures placed as the steps saved them.
- `docs/design/done/remove-plots-pane-plan.md`: no Plots pane: a plot stays where it was drawn and opens in the plot window.
- `docs/design/done/experiment-design-plan.md`: Experiment design, the Bulk Guides' first step before sequencing, and the facility's sheet.
- `docs/design/figure-options-plan.md`: options for the Bulk Guides' figures: the project's colours, labels, text size, axes, titles.
- `docs/design/motifs-against-the-genome-plan.md`: the ATAC-seq Motifs step's test of every motif against the rest of the genome.
- `docs/design/done/genome-browser-plan.md`: the Signal tab, Sandhill's own genome browser, in place of Open in IGV.
- `docs/design/done/guide-side-columns-plan.md`: more room for the Guide's open step: a 30% right column, and figures that grow.
- `docs/design/done/running-indicator-plan.md`: showing that the Guide or the Console is at work: times, Stop, thin bars. Its spinner was replaced by `static-running-mark-plan.md`.
- `docs/design/done/look-shadcn-compare-plan.md`: Sandhill's look beside shadcn-nsh's Apple theme, and the six changes picked.
- `docs/design/done/look-shadcn-compare-2-plan.md`: the same at v0.20.0: three changes picked, glass menus turned down.
- `docs/design/chip-cut-plan.md`: ChIP-seq, CUT&RUN and CUT&Tag as one Guide, on nf-core/chipseq and nf-core/cutandrun.
- `docs/design/western-qpcr-plan.md`: the Western blot and RT-qPCR Guides, which run on This Mac. Open: the linear range's check on public data (Q1143).
- `docs/design/done/animal-numbers-plan.md`: planning animal surgery numbers and independent samples for RT-qPCR and Western blot. Start an Analysis → Plan sample size.
- `docs/design/stats-graphs-plan.md`: statistics and graphs for bench data, as in GraphPad Prism, and an Explore session saved as one file. Open: Juanjose's try of phase 5 (Q1226).
- `docs/design/metro-map-plan.md`: the pipeline as a metro map with the run's progress, on the run page and in a tab.
- `docs/design/performance-plan.md`: where Sandhill's time goes, what was made faster, and what was tried or turned down. Timing scripts: `tools/perf/`.
- `docs/design/agent-notifications-plan.md`: a macOS notification when an agent waits for you or a long turn ends.
- `docs/design/done/notification-buttons-plan.md`: why notifications get no buttons; a press on one opens what it is about.
- `docs/design/agent-stop-edit-plan.md`: after Stop in the AI pane: Edit and Resend, Remove, and editing an earlier message.
- `docs/design/static-running-mark-plan.md`: the still mark for "working now" (a green dashed circle), in place of the spinner.
- `docs/design/ai-guide-plan.md`: the AI and the Guide together: it sees the Guide, suggests changes, asks to run steps in the Bulk RNA-seq, ATAC-seq, ChIP-seq/CUT&RUN/CUT&Tag, single-cell, RT-qPCR, Western blot and Immunofluorescence Guides. Open: the Brightfield Guide, once it is built.
- `docs/design/guide-calm-plan.md`: a calmer step page in every Guide that uses the shared one.
- `docs/design/terminal-redesign-plan.md`: the Terminal's bars, tabs and empty space.
- `docs/design/find-changed-genes-plan.md`: Find Changed Genes: designs, batch effects, compressed tables, and the Guide's page.
- `docs/design/pathways-plan.md`: the Guide's Pathways page.
- `docs/design/title-bar-usage-plan.md`: the title bar: tabs kept inside the middle column, the AI usage over the right one.
- `docs/design/rho-ideas-plan.md`: project notes in `.sandhill/notes.md`, borrowed from Rho (AGPL-3.0: ideas only, in Sandhill's words).
- `docs/design/agents-page-plan.md`: Settings → Agents and its sign-in. The page's first plan has the same name in `docs/design/done/`.
- `docs/design/experiment-groups-plan.md`: several unrelated experiments in one reads folder (Bulk RNA-seq). Open: the full pipeline's counts on a real nf-core run.
- `docs/design/ai-pane-kokonut-plan.md`: the AI pane after KokonutUI's AI components (MIT; its paid Pro set not used).
- `docs/design/kokonut-app-wide-plan.md`: KokonutUI's controls, colours and motion in the rest of the app.
- `docs/design/ai-branches-plan.md`: conversation branches: an edited message or an answer asked again kept as a version (‹ 1/2 ›).
- `docs/design/ai-fork-plan.md`: Fork: from any reply, a new conversation of its own in History, the original unchanged. Decided, and tried with the real Claude Code and Codex; next is phase 1. None of it is built.
- `docs/design/ai-pane-start-plan.md`: the AI pane's new conversation page, and the Guided | Full capsule. Finished screens: `docs/design/ui/ai-pane-start/built/`.
- `docs/design/brightfield-manual-plan.md`: manual DAB grades and imported nuclear outlines, with scores by patient.
- `docs/design/brightfield-plan.md`: the Brightfield Guide for DAB and H&E. Paused at phase 1 until automatic nucleus finding improves.
- `docs/design/liquid-glass-plan.md`: Liquid Glass for the whole app in Sandhill's colours, the columns' widths, and the right column in the middle's style. Open: Juanjose's look at it with Reduce Transparency on.
- `docs/design/slurm-plan.md`: the nf-core pipelines on a cluster with Slurm: Nextflow in a small job of its own, each step a job. Put off until Juanjose asks for it (2026-12-26); none of it is built.
- `docs/design/done/guide-background-plan.md`: a Guide's step runs to its end in the background: the daemon carries the run and writes its result, Recent and a notification tell how it ended, and an agent's card waits for Run with the project closed.
- `docs/design/ui/`: the UI mockup, spec, icons and brand, and each plan's drawings.
- `docs/design/done/`: plans that have been built, kept as history.
