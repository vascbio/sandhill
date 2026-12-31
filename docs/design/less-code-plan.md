# Less code: what can go without breaking anything

Juanjose, 2026-12-04. Status: **approved by Juanjose on 2026-12-04 (Q635 approve, Q636 B, Q637 not now)**.
Juanjose asked to "delete half the codebase without breaking anything"
and chose to start with a plan.

## In short

- **Half of Sandhill's own code can't go.** Sandhill's own code (Rust,
  R and Python, tests included) is 433,135 lines. Careful work could
  remove about 1% of it (3,000 to 7,100 lines):
  - code nothing reaches;
  - logic written twice;
  - set-up code repeated across tests.
  There is no large pile of dead code. No two of its 1,671 tests check
  the same thing.
- **Half is reachable only through the copies of nsh.** Sandhill keeps
  whole copies of three nsh crates in `app/vendor/`. They are 412,391
  lines, 43% of all text in the project. Sandhill's changes in them
  are about 1,500 lines.
- **What can go now, with nothing breaking and the build unchanged:
  about 15% of the code** (14% of all text in the project).
  - Most of it is the copies' own test folders and lock files. Sandhill
    never runs or reads them: 127,590 lines.
  - The rest is the clean-ups in Sandhill's own code above.
- **The rest of the copies goes once nsh offers the same behaviour.**
  What can go then reaches about half of the code (49%). That waits on
  nsh's makers. Offering them the changes (Q637) is the way there.
- **One shortcut would reach half sooner, and isn't recommended.**
  Keeping only Sandhill's changes as patch files would get there now,
  but it changes how every build starts (Q636 C).

## 1. Where the lines are

**How this counts.**
- Every line of text in the files git tracks, as `wc -l` counts them.
- Pictures, compressed files and other binary files are left out: 96
  files, about 22 MB, mostly design screenshots and test reads.
- Tests are the `#[cfg(test)]` blocks inside code files, plus test
  files and test folders.

The brief's rough counts (`app/src` about 213,000, `app/vendor` about
397,000) are Rust files only. That is why `app/vendor` is 412,391 here: its
lock files, manifests, read-me files and test scripts come on top.

### All text in the project: 958,778 lines

| Group | Lines | Share |
| --- | ---: | ---: |
| Sandhill's own Rust code (not tests) | 305,273 | 31.8% |
| Sandhill's own Rust tests | 116,191 | 12.1% |
| R and Python the daemon carries | 11,671 | 1.2% |
| The daemon's data files (pins, reference regions, JSON) | 6,824 | 0.7% |
| Test data and fixtures (text) | 16,626 | 1.7% |
| nsh copies: code | 222,943 | 23.3% |
| nsh copies: tests inside their code files | 56,696 | 5.9% |
| nsh copies: their own `tests/` folders | 118,266 | 12.3% |
| nsh copies: their `Cargo.lock` files | 9,324 | 1.0% |
| nsh copies: manifests, read-me files, licences, notes | 5,162 | 0.5% |
| Docs and drawings | 73,144 | 7.6% |
| Icons (SVG made by `build.py`) | 2,927 | 0.3% |
| Lock files (`Cargo.lock`, `app/Cargo.lock`) | 8,378 | 0.9% |
| Build files, scripts, notices, licences | 5,353 | 0.6% |

### Sandhill's own Rust, by area

| Area | Code | Tests | Last changed |
| --- | ---: | ---: | --- |
| `app/src` | 178,807 | 34,595 | 2026-12-04 |
| `app/tests` (screen tests) | — | 15,682 | 2026-12-04 |
| `app/terminal` | 2,045 | 661 | 2026-12-04 (nsh 0.8.1) |
| `crates/daemon/src` | 108,904 | 21,842 | 2026-12-04 |
| `crates/daemon/tests` (real-kernel tests) | — | 41,380 | 2026-12-04 |
| `crates/proto` | 13,478 | 558 | 2026-12-04 |
| `crates/link` | 1,685 | 1,456 | 2026-11-29 |
| `crates/cli` | 354 | 17 | 2026-11-20 |

Inside `app/src`, the guided analyses (`quick/`) hold 76,000 lines. The
Settings window and Start page (`welcome/`) hold 34,600, the panes
30,000, the image view 12,900 and the conversations 16,300. In the
daemon, the guided analyses' background work (`quick/`) holds 75,000
lines.

Around them:
- **R and Python the daemon carries:** 11,671 lines, in 9 R files and 29
  Python files under `crates/daemon/assets` and `crates/daemon/src`.
  `quick.R` alone is 3,702.
- **Test data:**
  - `tests/fixtures` has 11,377 text lines and 48 binary files (2.8 MB,
    mostly small FASTQ reads).
  - `crates/daemon/tests` holds 4,984 more lines of fixtures beside its
    Rust.
- **Docs and drawings:**
  - 26,867 lines of plans in `docs/design`;
  - 38,671 lines in `docs/design/ui`, the mockups and drawings, plus
    14.9 MB of screenshots;
  - 10,533 lines elsewhere in `docs`.
- **Comments and blank lines:** about 11% of Sandhill's own Rust; about
  20% of the copies' Rust.

### The three copies of nsh

| Copy | All text | Its `tests/` | Its `Cargo.lock` | Sandhill's changes |
| --- | ---: | ---: | ---: | --- |
| `nsh-base` | 249,074 | 52,173 | 2,402 | 10 files: +1,097 / −204 lines |
| `nsh-platform-macos` | 96,700 | 25,317 | — | 8 files and `output_wheel.js`: +395 / −64 |
| `nsh-engine` | 66,617 | 40,776 | 6,922 | 1 file: +4 / −3 |

**How they compare with the crates.io releases.**
- Each copy was compared file by file with the crates.io release
  `0.8.1`. Every other file is the release's, unchanged.
- The `tests/` folders are identical to the releases'.
- As patch files, Sandhill's changes would be 1,946 + 744 + 17 = 2,707
  lines.

## 2. Is half reachable without breaking anything?

Counted three ways.
- The lines that can go now are phases 1 to 4 (section 6): 130,590 to
  134,690. Phases 2 to 4 alone are 3,000 to 7,100.
- "Later" adds phase 5: the copies go when nsh has Sandhill's changes.

| Counted against | Lines | Can go now | Later, with nsh's help |
| --- | ---: | ---: | ---: |
| Sandhill's own code only (Rust, R, Python, tests included) | 433,135 | 0.7% to 1.6% | same |
| With the copies of nsh | 845,526 | 15.4% to 15.9% | 49.1% to 49.6% |
| Tests left out (Sandhill's code and the copies' code, no tests) | 539,887 | 0.4% to 0.9% | 41.7% to 42.2% |
| All text in the project | 958,778 | 13.6% to 14.0% | 43.3% to 43.8% |

**The honest answer.**
- Half of Sandhill's own code can't go without deleting features or
  tests, and that is not the goal.
- Half of the code including the nsh copies can go, but only when the
  copies leave the project. Two ways lead there:
  - nsh's own releases take Sandhill's changes, so the copies are no
    longer needed (phase 5, which waits on nsh);
  - the copies become patch files applied before each build (Q636 C),
    which changes how Sandhill is built.
- Today, without breaking anything or changing the build, about 15% of
  the code can go.

## 3. What can go, by kind

### 3.1 Code nothing reaches

**Why the compiler doesn't catch it.**
- `cargo clippy -D warnings` rejects unused private code.
- It can't see public items, because `app` and `sandhill-daemon` are
  libraries whose modules are public (`pub mod` in `lib.rs`). That is
  where unused code hides.

**How it was found.**
- Every function, type and constant of Sandhill's own Rust was traced
  by name, from `main`, the tests and trait impls.
- Each item that no other name reaches was then searched for across
  `app/src`, `app/tests`, `crates`, `tools` and `docs/protocol.md`.

**Found, with nothing reaching them:** 29 items, about 260 lines.

| Item | Lines | Note |
| --- | ---: | --- |
| `app/src/agents/cell_ai.rs:680` `suggest_button`, `:764` `notebook_button` | 47 + 16 | Older entry points to notebook Explain/Improve |
| `app/src/notebook/mod.rs:168` `source_location`, `:289` `restore_cell`, `:457` `can_open`; `notebook/quarto_cells.rs:231` `cell_source_line` | 43 | In `notebook`, whose `#[allow(dead_code)]` hides them |
| `app/src/editor/language/doc.rs:184` `uri_path`; `editor/language/mod.rs:99` `open_is_code` | 24 | |
| `app/src/welcome/widgets.rs:627` `popup_shadow` | 13 | |
| `app/src/shell.rs:202` `open_devices`; `app/src/devices.rs:219` `hosts_untracked` | 15 | |
| `app/src/images/mod.rs:733` `remember_record`; `images/cells.rs:358` `cell_under` | 15 | |
| `app/src/quick/guided/reads/pipeline/words.rs:1009` `at_work`; `quick/guided/run.rs:33` `guided_left_out`; `quick/session.rs:1442` `quick_add`; `quick/guided/images/cells.rs:249` `find_running`; `quick/guided/images/mod.rs:292` `ready_tools` | 25 | |
| `app/src/quarto_page/mod.rs:232` `is_open`; `app/src/editor/colour.rs:780` `type Shared` | 7 | |
| `crates/proto/src/client.rs`: `answer_terminal` (:846), `tell_terminal` (:860), `stat_files` (:763), `list_agents` (:767), `next_lsp_message` (:231) | 29 | Only the wrappers. The app sends these four requests itself (`Call::TellTerminal` and the others), so the daemon's handlers stay. |
| `crates/proto/src/lib.rs:62` `DAEMON_EVENT_PREFIX` | 2 | |
| `crates/daemon/src/mcp/mod.rs:781` `tool_names`; `quick/reads/tools.rs:499` `_installed` | 16 | |
| `crates/link/src/lib.rs:104` `tidy_downloads` | 8 | |

**Reached only from tests:** 48 items, about 480 lines. Most stay.
- **They stay: they are how the real-kernel tests drive the daemon.**
  21 `proto` client calls (`git_diff`, `subscribe_chat`, `resize_terminal`
  and others) and `crates/daemon/src/test_runtime.rs`.
- **Removed separately on 2026-12-27** (Q1663). The old Quarto cell
  view went with `as_quarto_notebook` and `restore_quarto_cell`. This
  plan does not count them.
- **To read one by one.** About 160 lines:
  - `app/src/notebook/mod.rs` `set_kind`, `move_cell`,
    `can_restructure`;
  - `images/mix.rs` `hex_of`;
  - `quit.rs` `key_answer`;
  - `quarto_page/chunks.rs` `at_line`;
  - `panes/viewer.rs` `is_previewable`;
  - `images/strip.rs` `from_imaging`;
  - `crates/daemon/src/quick/guided.rs` `report_text`;
  - `server.rs` `detach_all`;
  - `mcp/mod.rs` `with_terminal`, `read_only_tools`;
  - `crates/link/src/lib.rs` `matches_daemon_build`;
  - `downloads.rs` `tidy`.

  A test that only tests unused code protects nothing, so such an item
  goes with its test. An item kept on purpose as test support stays.

**Requests to the daemon that no app or tool sends.**
- **How it was checked.** Each of the 340 kinds of request in
  `crates/proto/src/lib.rs` (`enum Call`) was searched for a sender in
  `app/src`, `crates/cli`, `crates/link` and the daemon itself. The
  daemon's own dispatch was left out.
- **Nothing sends these:**
  - `SetFileHistoryLimits`: its handler is in
    `crates/daemon/src/server/file_history.rs` (added 2026-11-18);
  - `AgentAccountsQuery`: only the unused client call
    `agent_accounts_query` would send it.
- **Only the daemon's tests send these:**
  - `RemoveOwnEnvironment` (`crates/daemon/tests/own_environment.rs`);
  - `AgentAccounts` (`tests/codex.rs`);
  - `DeleteVariables` (`tests/variables.rs`);
  - `FindVariables` (`tests/variables.rs`; the agents' tools reach the
    same search inside the daemon).
- **Each is read before it goes.** A request kept for the agents, for an
  older app, or for a feature Juanjose decided stays. The rest go with
  their handler and test, and `docs/protocol.md` loses their rows.

**Commands, files and scripts are all used.**
- Every `sandhilld` command is started by the app or by the daemon
  itself (the workers, `terminal-host`, `describe-h5ad`).
- `crates/cli` is the documented command-line client (`README.md`).
- Every file under `crates/daemon/assets`, `app/assets`, `tools`,
  `packaging`, `notices` and every `app/*.sh` is named by code, a
  script, a workflow or a doc. The icons folder is built in whole
  (`rust-embed` in `app/src/icons.rs`).

**False alarms, checked and kept.**
- **macOS calls them by name.** Methods of Sandhill's own AppKit views:
  `media/native.rs`, `glass.rs`, `screens.rs`, and the terminal's
  `app/terminal/src/native.rs` (`draw_rect`, `mouse_dragged` and the
  rest).
- **Named in `#[serde(...)]`.** `notebook_source`, `read_factors`,
  `default_true`, the `default_sc_*` functions, `area_selected`,
  `other_source`.

**Markers left from the move to nsh.** "Used as screens are ported",
from the move to nsh, which ended on 2026-11-26.
- `app/src/lib.rs` keeps `#[allow(dead_code)]` on `look` and
  `notebook`.
- `app/src/media/mod.rs` keeps it on `cache`.
- Taking the three markers away lets the compiler list what in them is
  unused.

**Leftovers from the GPUI and Tauri apps.** No GPUI or Tauri code is
left.
- What remains are comments naming the file a piece was ported from.
- `gpui.json` and `gpui-windows.json` look like leftovers but are live
  settings files with old names (`docs/design.md:567`).
- One stale script stays, because the Ubuntu app is on hold:
  `packaging/linux/build-deb.sh`.
  - It copies licences from `app/vendor/gpui-cn` and
    `app/vendor/gpui-component`, which no longer exist.
  - It looks for a package `sandhill-app`; the package is `sandhill`.
  - It gets fixed with the Linux plan, not deleted.

**Dependencies.**
- `md-5` is used (as `md5::`).
- No use was found of `libc` in `sandhill-link`'s test dependencies, or
  of `objc2` itself in the daemon (only `objc2-foundation`).
- Both are to confirm when building.

**Estimate:** 400 lines found so far, before the requests above are
read. The compiler check (section 5) may find more: 400 to 2,000 in
all.

### 3.2 Repeated code

**How it was measured.**
- A detector compared every run of consecutive lines in Sandhill's own
  Rust.
- "Exact" means the same tokens. "Same shape" means the same code with
  other names and values.

| Kind | Not tests | Tests |
| --- | ---: | --- |
| Exact repeats, 8 lines or more: second copies | 1,273 lines (0.4%) | 3,378 lines (2.9%) |
| Same shape, 12 lines or more: second copies | 4,344 lines (1.4%) | 3,386 lines (2.9%) |

**About 1,900 of the same-shape lines can't be shared.** They are the
protocol's type declarations in `crates/proto` (`lib.rs` alone, 1,440):
each request and reply declares its own fields, and that is not
repeated logic.

**The R and Python files repeat almost nothing.**
- 14 of 3,776 R lines and 13 of 6,102 Python lines.
- One pair to look at: `pipeline-read-quality.R` and `read-quality.R`.
- R and Python versions of the same step are different languages, not
  repeats.

**Where sharing pays, with the functions.**
- **Start an Analysis, images vs reads.** `choose_folder`,
  `choose_sheet`, `to_place` and `create` in
  `app/src/welcome/start_analysis/images.rs` and `reads.rs` share 16
  blocks, about 330 lines. One set of page steps, given the analysis
  kind, would save about 200.
- **The guided image steps.** `controls` and the footers
  (`areas_footer`, `positive_footer`) in
  `app/src/quick/guided/images/view/areas.rs` and `positive.rs` share
  about 150 lines. Saves about 100.
- **The two FASTQ starts.** In `app/src/quick/guided/reads/run.rs` and
  `reads/pipeline/run.rs`, two pairs share about 200 lines:
  - `reads_start` with `pipeline_start`;
  - `reads_reference_folder` with `pipeline_work_folder`.

  Saves about 120.
- **The two quality reviews.** `make_quality` in
  `crates/daemon/src/quick/reads/summary.rs` and
  `quick/reads/pipeline/quality.rs` runs the same per-sample checks:
  - aligned or counted under 50%;
  - depth under a third of the median;
  - a different library type.

  Only the wording and the measure differ. About 170 shared lines; a
  table of checks saves about 100.
- **The two tool planners.** `plan_reads_tools` and
  `plan_pipeline_tools`, with their neighbours, in
  `crates/daemon/src/server/reads_calls.rs` and `pipeline_calls.rs`
  share about 180 lines. Saves about 100.
- **Small helpers written several times.**
  - `strip_ansi`, four times with slightly different rules:
    `crates/daemon/src/mcp/text.rs:130`, `app/src/notebook/shown.rs:240`,
    `app/src/device_menu.rs:111` and
    `app/src/editor/language/signature.rs:295`. The daemon's handles the
    most cases; the app already depends on the daemon crate.
  - `shell_quote`, three times: `crates/daemon/src/agents.rs:723`,
    `git/action_helpers.rs:174` and `crates/link/src/ssh.rs:549`.
  - `duration`, twice and identical: `quick/reads/run.rs:2130` and
    `reads/pipeline/state.rs:803`.
  - `hex(u32)`, three times: `look.rs`, `welcome/widgets.rs`,
    `panes/git/mod.rs`.
  - `write_atomic`, twice: `files.rs` and `quick/guided.rs`. The second
    doesn't flush to disk or keep the file's permissions, so sharing it
    is a small behaviour change, for the better.

  About 90 lines.
- **Repeated set-up in tests.** Screen tests that open a project, wait
  for a pane and read its text repeat the same blocks. Some pairs:
  - `data_copy.rs` with `edit_menu.rs`;
  - `missing_packages.rs` with `missing_project_setup.rs` and
    `packages.rs`;
  - `console.rs` with `console_prompt.rs`.

  The daemon's tests repeat blocks too: `imaging.rs`, `tables.rs` with
  `variables.rs`. Moving these blocks into `app/tests/support` and
  `crates/daemon/tests/common` keeps every check and removes about
  1,000 to 2,000 lines.

**What phase 3's full reading added (2026-12-04).** The parallel flows
were read side by side, file by file, for logic written twice in a
different order or under other names. The pairs above hold, with
these details:
- **The two quality reviews differ more than their shape.** The
  measure (share counted, or uniquely aligned), its rounding (one
  decimal, or whole percents), the wording ("at least" or "above"), and
  the pipeline's own checks (between genes, and RSeQC's library type)
  all differ. What is the same is the order of the checks, the depth
  and library type checks and five small helpers (`median`, `range`,
  `read_number`, `percent`, `across`).
- **The two tool planners** differ only in their wording and in reads
  keeping two reviews (bulk and single-cell) where the pipeline keeps
  one.
- **The two FASTQ starts** share their checks but not what they reset
  once started. No test and no screen reaches them without installing
  the counting tools and downloading a genome.
- **The guided image steps.** `controls` is the same layout with other
  words, test ids and actions. The footers share their middle (the
  saved lines' sentence, the line being set, Cancel, Next Marker and
  Save), not their beginnings.
- **Start an Analysis.** Besides the four functions above,
  `choose_parent` and `choose_host` are the same in `images.rs` and
  `reads.rs`, and `place_page` is written three times (also in
  `start_analysis/mod.rs`). Images' sample sheet doesn't check that the
  device is still the one chosen when a server answers; reads' does.

New pairs found:
- **The daemon's reads and pipeline workers** (`quick/reads/run.rs`,
  `quick/reads/pipeline/`): the stop signal handling, the progress file
  writer and reader, matching the record to the running job, the lock
  openers, and turning left-out samples into rows. About 200 lines in
  all. Each has a small difference that shows (a file's permissions,
  an apostrophe, a message), so each needs its own test first.
- **Small helpers written several times.**
  - In the daemon: `thousands` (three times), the plain R command
    (`Rscript --vanilla` without the user's settings, four times), the
    jobs' lookup by project (three times), and the `{:02x}` loops in
    `pipeline/outputs.rs` and `pipeline/files.rs`, which are
    `sandhill_proto::hex`.
  - In the app: thousands grouping (about six times), a capital first
    letter (about 13 times, several inline), `base_name` and
    `parent_of` (three times each), colours written as `#rrggbb` (four
    times), `pct` and `number` in the image steps, `drafts_of` in
    `areas_run.rs` and `cells_run.rs`, and the "What this step makes"
    list (three times in the reads steps).
  - Some look alike but read differently on screen and stay apart:
    `listed` ("a, b and c") and `list_and` ("a, b, c"); `parent_folder`
    (two folders up) and `parent_of` (one); the organism and release
    words of reads and the pipeline.
- **The device's folder chooser.** About 18 places open the Mac's
  chooser on this Mac and Sandhill's own on a server. Two half-helpers
  exist (`reads_pick_on_server`, `images_pick_files`). Some sites check
  the connection first and some don't, so sharing it needs care.

**Two things that look like mistakes, left as they are** (behaviour
fixes, not clean-ups):
- The pipeline's quality review says "above 50%" and "above 70%" where
  its test is "at least".
- The pipeline's finished notice (`pipeline/state.rs`) names the
  RNA-seq release even for an ATAC run.

**Estimate.**
- Code: 1,600 to 3,100 lines. The detector only sees code written in
  the same order; reading phase 3's files may find more.
- Tests: 1,000 to 2,000 lines.

### 3.3 Code a library already provides

**Little to gain.** Sandhill already uses libraries for the larger
generic jobs:
- `base64`, `similar` (diffs), `flate2`, `zip`, `tar`, `noodles-bgzf`;
- `calamine` (Excel), `hdf5-pure` (AnnData), `roxmltree`, `scraper`;
- `toml_edit`, `serde_yaml_ng`, `lsp-types`, tree-sitter.

**What a spot check found.** The hand-written generic helpers are a few
lines each (`strip_ansi`, `shell_quote`, `hex`, `duration`). Each is
better shared once (section 3.2) than replaced by a new dependency:
- `strip-ansi-escapes` (MIT or Apache-2.0) would replace about 30 lines
  and add a parser.
- `shell-escape` would replace 3.

**What phase 3's full sweep found (2026-12-04).** Every crate and the
app were read for hand-written code that a library Sandhill already
depends on provides (the standard library, nsh and the daemon crate
included). Any library proposed must be GPL-3.0-compatible
(`docs/decisions/licences.md`) and pure Rust, for the static Linux
daemon.

Exact swaps, nothing changes:
- **nsh already has them** (the app):
  - `AdaptiveColor::rgb(light, dark)` is `look::both`, and what
    `hex(…)` builds in `welcome/widgets.rs` and `panes/git`;
  - `nsh_core::text_edit::utf16_to_byte` for two hand-written UTF-16
    walks in the editor's completion and signature hints;
  - `nsh_core::platform::clipboard::data_uri` for three `data:` image
    links (`guide/figures.rs`, `welcome/mod.rs`, ATAC figures);
  - `clipboard::file_url` for the editor's `file_uri`.
- **The standard library:** `str::floor_char_boundary` and
  `ceil_char_boundary` for three hand-written loops; `Path::extension`
  and `file_stem` in a few places in the daemon.
- **The daemon crate, from the app:** `journal::now_ms` (three copies)
  and `mcp::text::strip_ansi`.
- **`sha2`'s `DynDigest`** for the `Checksum` enum in
  `quick/reads/reference.rs`.

About 120 lines in all.

Swaps that change something, so not clean-ups:
- **`calamine` for the hand-written Excel reader** in
  `quick/geo/counts.rs` (about 110 lines). True and false would read
  as `true`/`false` rather than 1/0, long numbers would be written
  differently, and the guard against a huge sheet would need rewriting.
- **`scraper` for `html_to_text`** in `mcp/text.rs` (about 75 lines).
  Every HTML entity would be read, and non-breaking spaces kept: better
  text for R's help, but different.
- **`tempfile` for six temporary-file-then-rename copies.** Different
  permissions and names unless each is set by hand; better to use the
  daemon's `files::write_atomic` where it fits.
- **`toml_edit` and `serde_yaml_ng` for the hand-written TOML strings,
  YAML values and Quarto front matter.** Same values, different text,
  or a different answer for broken YAML.
- **`similar`'s grouped changes for the diff view's folding.** It
  differs when nothing changed.

Kept on purpose: the HTML splicing in `inline.rs`, the small web
server in `pages.rs`, git's quoting in `patch.rs`, Python's
`splitlines` in `notebook.rs`, the R and conda version comparisons (not
semver), the cell map's colour maths, the many "… ago" wordings, and
the file sizes, which differ on purpose.

**New libraries worth a decision** (`percent-encoding` and `chrono` are
already built into Sandhill through other libraries; `csv` would be new):
- **Done 2026-12-05:** `percent-encoding` 2.3.2 (MIT or Apache-2.0)
  replaces hand-written encoding and decoding in the daemon and app.
  Small wrappers preserve how each site reads broken escapes, the
  plus sign and invalid UTF-8.
- `csv` (MIT or Unlicense), a new dependency: three CSV readers and five
  writers, about 110 lines. Not for the space-separated tables GEO gives.
- **Done 2026-12-05:** `chrono` 0.4.45 (MIT or Apache-2.0) replaces both
  copies of the daemon's UTC date maths. The shared helper keeps the
  full range of millisecond timestamps.
- Not `shlex`: it leaves plain words unquoted, so commands would read
  differently.

### 3.4 The copies of nsh

Each `SANDHILL.md` was read against the crates.io release 0.8.1. **Every
change listed is still needed:**
- The release has none of them. The diffs show the changes exist only in
  the copies.
- Every one has a caller in the app. The exception is
  `EditorApi::insert_snippet`, a 22-line part of the snippet calls that
  nothing in the app uses yet.

**`nsh-engine` (66,617 lines).**
- **The change:** four frame buffers per GPU view instead of three, so
  the cell map draws 60 frames a second, not 40 (Q629).
- **For the copy to go:** nsh keeps four IOSurfaces per GPU view on
  macOS, or one more when the window server still holds the others.
  This is nsh issue https://github.com/longbridge/nsh/issues/4415.

**`nsh-platform-macos` (96,700 lines).** Five changes:
1. A nested scroll view at its edge hands the rest of a scroll, and of
   a glide, to the scroll view around it.
2. Web views inside a notebook pass wheel steps they don't use out to
   the notebook (`output_wheel.js`).
3. The app follows macOS's appearance while its root window is hidden,
   and Light or Dark reaches windows opened later.
4. Ligatures can be turned off in code fonts: General's Ligatures
   switch, and the Terminal's grid.
5. The Edit menu's Copy and Select All work from a focused view inside
   the window.

For the copy to go, nsh needs these five.

**`nsh-base` (249,074 lines).** Ten changes:
1. A completion-list hook for Sandhill's kind badges, documentation
   panel and colours.
2. Completion ranges carried through typing.
3. The text's scroll, revision and completion-open state read
   reactively.
4. A text-field caret in every editor.
5. Snippet blanks the app can drive: the walk calls, the keys, and the
   rules for how a blank grows and ends.
6. The text view's body size, code font, line spacing, heading sizes
   and code size.
7. Typing in a read-only editor handed to the app (the Console).
8. Key handling for the conversation box.
9. Copy, Cut and Select All in the conversation box.
10. A focus event for the data table.

For the copy to go, nsh needs these ten.

**What the copies could hold, without changing what is built.**
- **Leave out the `tests/` folders and `Cargo.lock` files: 127,590
  lines.** Nothing Sandhill runs uses them:
  - CI runs `cargo test` in `app/` for the app alone;
  - the tests are identical to the release's, so anyone who wants them
    can fetch them from crates.io;
  - Cargo reads only `app/Cargo.lock`, never a dependency's lock file.
- **Edit each manifest to match.** Each copy's `Cargo.toml` names its
  test folders: one `[[test]]` entry in `nsh-base`, six in
  `nsh-platform-macos`, one in `nsh-engine`. Those entries go with the
  folders, or Cargo may refuse the manifest (to confirm when building).
  The `[dev-dependencies]` stay, so `app/Cargo.lock` doesn't change.
- **Not proposed: removing the tests inside the code files (56,696
  lines) or modules behind features Sandhill doesn't use.** Either would
  make most files differ from the release. Then Sandhill's changes can
  no longer be found and moved by comparing the copy with the release,
  which is how every nsh upgrade is done.
- **What stays in every copy:**
  - `LICENSE-APACHE`;
  - `fonts/katex.LICENSE.txt` beside `fonts/katex.pack.zst`, which
    `nsh-base` builds in;
  - `README.md`, `Cargo.toml.orig` and `SANDHILL.md`.

  These are 5,162 lines.

**The bigger step (Q636 C, not recommended): only Sandhill's changes,
as patch files.**
- **How it would work.**
  - The project would keep the 2,707 lines of patches, the licence
    files and `SANDHILL.md`.
  - A script would unpack the crates.io release and apply the patches
    before any build, check or test.
- **What it saves:** about 409,500 lines.
- **What it changes:**
  - A plain `cargo build` in a fresh copy of the project fails until the
    script has run.
  - So do rust-analyzer and `cargo metadata`, because Cargo needs the
    copies to exist.
  - Every CI job, `app/bundle-mac.sh` and the developer instructions
    gain a step.
  - The rule in `CLAUDE.md` ("the patched copies under `app/vendor/`…")
    changes.
- **Not recommended.** It doesn't change what Sandhill does, but it
  changes how it is built, so it is not "without breaking anything".

### 3.5 Tests that check the same thing twice

None found. This is low priority and nothing to do.
- **Identical:** none of Sandhill's 1,671 test functions has the same
  body as another.
- **Same shape:** one pair, two 5-line folding tests in
  `app/src/editor/outline.rs`, with different input.

Repeated set-up across tests is a different matter (section 3.2): it
can be shared without dropping a check.

### 3.6 Large generated or data files

- **Drop:** `docs/design/ui/icons/__pycache__/build.cpython-312.pyc`, a
  Python bytecode file tracked by mistake. Add `__pycache__/` to
  `.gitignore`.
- **Keep: the icons** (2,927 lines of SVG made by
  `docs/design/ui/icons/build.py`). The app builds them in. Making them
  at build time would put Python into every app build.
- **Keep: the lock files.** They pin every dependency.
- **Keep: the mockups and drawings** (`docs/design/ui`, 38,671 lines
  and 14.9 MB of screenshots).
  - `sandhill-layout.html` (6.6 MB) is the clickable mockup, which
    "wins" over the spec (`docs/design.md:512`).
  - The drawings are the record of what Juanjose approved.
- **Keep: the test fixtures** (`tests/fixtures`, 2.8 MB of small reads,
  cells and outputs). The tests use them, and `CLAUDE.md` asks for a
  fixture case with each output or chunk change.
- **Keep: the daemon's reference files.** These are the ENCODE and
  excluderanges regions and the imaging pins: shipped by decision
  (`docs/decisions/licences.md:59`, `:67`).

## 4. What must stay

A careless clean-up would hit these. They look unused, old or repeated,
but each is kept by a decision or by `CLAUDE.md`.

- **The Ubuntu app, on hold.**
  - Files: `packaging/linux/` and `.github/workflows/linux-app.yml`.
  - Code: the daemon's Linux code (50 `target_os = "linux"` lines),
    bubblewrap in `quick/own_lock.rs`.
  - Kept by: `CLAUDE.md` ("The Ubuntu app is on hold"),
    `docs/decisions/window.md:1105`.
- **Optional login services.** `packaging/launchd/` and
  `packaging/systemd/`; uninstall still looks for them.
  `docs/design.md:60`, `:75`.
- **Upgrades from older Sandhill builds.** These are promises in
  `docs/decisions/devices.md:79` and `docs/design.md:72`, `:103`, `:110`,
  `:137`, `:568`:
  - the move from the old state folders (`crates/daemon/src/paths/migration.rs`,
    1,113 lines);
  - old terminal hosts;
  - daemons from before 2026-11-11;
  - binaries installed before ownership records (`.legacy-sha256-`
    backups, in `crates/link/src/ssh.rs`);
  - window lists saved by host only.

  Retiring any of them is Juanjose's decision, not a clean-up.
- **Settings files with GPUI names:** `gpui.json`, `gpui-windows.json`.
  Live (`docs/design.md:567`).
- **Licence files and notices.**
  - `LICENSE`, `notices/`;
  - `app/terminal/LICENSE-APACHE` and `LICENSE-MUXY`;
  - `app/src/editor/queries/LICENSE-APACHE` and `README.md`;
  - each nsh copy's `LICENSE-APACHE`, `fonts/katex.LICENSE.txt`;
  - `docs/design/ui/icons/vendor/` (`NOTICE.txt` and the licences);
  - the ComBat-ref notice in `crates/daemon/assets/quick/combat_ref.R`;
  - `crates/daemon/assets/quick/atac/NOTICE`.

  Kept by `docs/decisions/licences.md:12`–`23`, `:30`, `:41`, `:63`.
- **Zebrafish, rat and Your Own Files in Your reads.** Kept as options
  but never tested (`docs/decisions/window.md:698`). Their tests use
  made-up entries only.
- **The old Quarto cell view** was removed on 2026-12-27 (Juanjose,
  Q1663), including `app/src/notebook/quarto_cells.rs` and both menu
  entries. See `docs/design/done/quarto-page-plan.md`.
- **Fallbacks:**
  - the generic mark for removed agents' conversations
    (`docs/decisions/look.md:399`);
  - the motion failsafe (`look.md:421`);
  - `app/assets/icon/icon.icns` for older macOS (`look.md:312`);
  - IRkernel beside Ark (`docs/decisions/devices.md:13`);
  - the ARM Linux refusal (`devices.md:149`).
- **Test conventions and support.**
  - `crates/daemon/tests/common` (`common::tempdir()`),
    `crates/daemon/src/test_runtime.rs`, and the client calls only tests
    use;
  - `tests/leftover/`, the uninstall check done by hand before a
    release;
  - `app/terminal/examples/`, the terminal's manual check named in its
    README.
- **History:** `docs/design/done/` (`CLAUDE.md`).

## 5. "Without breaking anything": how each removal is proven

**Every phase, before each commit: the checks in `CLAUDE.md`.**
- **Workspace:** `cargo fmt`, `cargo clippy --workspace --all-targets --
  -D warnings`, `cargo test --workspace`.
- **The daemon's tests with a real kernel:**
  - `SANDHILL_TEST_PYTHON` or `tests/.venv`, never a personal
    environment;
  - temporary folders from `common::tempdir()`;
  - real data, when any is needed, human only.
- **`app/`:** `cargo fmt --check`, `cargo clippy --all-targets -- -D
  warnings`, `cargo test` (the headless screen tests).
- **Push:** nothing is pushed until Juanjose says so; each push runs
  about 45 minutes of checks.
- **No Mac app build** unless Juanjose asks for one.

**Per kind of removal.**
- **The copies' tests and lock files (phase 1).**
  - The app checks pass with the trimmed manifests.
  - `git diff` shows `app/Cargo.lock` unchanged.
  - `notices/make.sh` lists the same libraries and licences.
  - The `.pyc` file: nothing reads it.
- **Code nothing reaches (phase 2), proven by the compiler.** On a
  scratch branch (to confirm when building):
  - turn the `pub mod` lines of `app/src/lib.rs` and
    `crates/daemon/src/lib.rs` into `pub(crate)`;
  - remove the three `#[allow(dead_code)]` markers;
  - run `cargo clippy --lib` (not `--all-targets`, so the integration
    tests don't stop the build).

  The compiler then lists every unused item. Each is still searched for
  in `app/tests`, `crates/*/tests`, `docs/protocol.md` and (for daemon
  items) `app/src` before it goes. The scratch branch is not kept.
- **Shared code (phases 3 and 4).** The same tests pass before and after.
  - **Screens.** For each screen a change touches, screenshots are taken
    before and after, in light and dark, with the check aid
    (`SANDHILL_CHECKS`, `app/src/checks.rs`). They must match pixel for
    pixel. Screenshots are taken of the test window by its id, on the
    main display only.
  - **Wording.** Its unit tests (`words.rs` tests) must pass unchanged.
  - **Test set-up moved into helpers.** Each test keeps the same
    assertions, counted before and after.

**Where tests are weak today.** Before code there is removed or
merged, a test comes first. Writing these tests is part of approving
this plan.

| Area | Code | Tests today |
| --- | ---: | --- |
| Image view (`app/src/images`) | 10,941 | Unit tests only; no screen test |
| Guided image steps (`app/src/quick/guided/images/view`) | (in `quick/guided`) | No screen test. The daemon's side is well covered (`crates/daemon/tests/imaging.rs`, 4,873 lines). |
| Cell map tab (`app/src/panes/side/cellmap`) | about 5,100 with its tests | No screen test (the daemon's side has `cell_map.rs`) |
| Git pane (`app/src/panes/git`) | 5,280 | 2% in-file tests, `app/tests/git.rs` 189 lines |
| Previews (`app/src/media`) | 1,209 | Two screen tests touch it |
| Jobs pane (`app/src/panes/bottom/jobs.rs`) | 700 | Few |
| Start an Analysis for images (`welcome/start_analysis/images.rs`) | — | The reads side has `app/tests/fastq_start.rs`; images has none |

Phase 3's image and start-page merges sit in these areas, so they get
their screen tests first.

## 6. Phases

Safest and largest first. Each phase is its own set of commits with
every check green.

| Phase | What | Lines removed (estimate) | Risk |
| --- | --- | ---: | --- |
| 1 | The nsh copies leave out their `tests/` folders and `Cargo.lock` files (if Q636 B); the stray `.pyc` goes | 127,590 | Low |
| 2 | Code nothing reaches, proven by the compiler | 400 to 2,000 | Low |
| 3 | Repeated code shared: small helpers first, then the parallel flows | 1,600 to 3,100 | Medium |
| 4 | Repeated set-up in tests shared (low priority) | 1,000 to 2,000 | Low to medium |
| 5 | A copy of nsh goes when nsh's release has Sandhill's changes (Q637 starts it) | up to 284,801 | Low per copy; waits on nsh |

**Phase 1.**
- Remove each copy's `tests/` folder and `Cargo.lock` and the
  `[[test]]` entries in its `Cargo.toml`.
- Update each `SANDHILL.md` (section 9) and the re-copy steps, so the
  next nsh upgrade leaves them out too.
- Delete the `.pyc` file and ignore `__pycache__/`.
- One commit per copy.

**Phase 2.**
- The compiler check above.
- One commit for the app, one for the daemon and the small crates, one
  for the client wrappers.
- Items that only tests reach are read one by one.

**Phase 3.** One commit per pair, with the new screen tests first where
section 5 says so:
- `strip_ansi`, `shell_quote`, `duration`, `hex`, `write_atomic`;
- the two quality reviews;
- the two tool planners;
- the two FASTQ starts;
- the guided image steps;
- the Start an Analysis pages.

**Phase 4.** Test helpers, one test file group per commit.

**Phase 5.** Not in Sandhill's hands.
- Once nsh releases a version with a copy's changes:
  - move to that release (Sandhill keeps nsh on its newest release);
  - check every changed behaviour on screen;
  - delete the copy and its `[patch.crates-io]` line.
- `nsh-engine` (18,919 lines after phase 1) is likely first: one
  constant, already reported in nsh issue #4415.
- Then `nsh-platform-macos` (71,383) and `nsh-base` (194,499).

*Where it stands (2026-12-31, nsh 0.12.0).* `nsh-engine`'s copy went with
0.9.0. The other two stay: 0.11.0 took over some of their changes, 0.11.1
none (it only mends and speeds up), 0.12.0 one (the Mac's appearance followed
while the window is hidden), and each `SANDHILL.md` says which (section 3.4 lists them as they were on 0.8.1).
Sandhill still waits for:
- in `nsh-platform-macos`, eight things: a nested scroll view that hands the
  rest of a scroll and a glide on at its edge; web views in a notebook that
  do the same;
  an app's own accent colour under Multicolor; ligatures off in code alone;
  one dialog for files and folders; a sideways scroll view that starts away
  from its left edge inside another; a key typed right behind a press that
  waits for what the press does; and texts a whole number of points tall, on
  whole points, as Sandhill's pages were made for (0.12.0 gave that up). The
  three clicks on a long output are a ninth, of five lines;
- in `nsh-base`: the completion list's look; the snippet blanks an app
  drives; the caret as a text field's; the text view's sizes; typing in
  read-only code and the composer's keys and clipboard calls; the editor's
  state and blocks (undo kept, blocks kept, their lines read); the
  table's focus event, the place it starts at, and four calls about its
  columns and rows. Two small ones came with 0.12.0: a line of a mouse's
  wheel is a table's row again, and pictures that share a line have round
  corners.

## 7. What couldn't be checked without a build

All of these are to confirm when building:
- **Phase 1 manifests.** Whether Cargo accepts the trimmed manifests
  and leaves `app/Cargo.lock` unchanged.
- **Workspace membership.** Whether the copies count as members of
  the app's workspace. Path dependencies inside a workspace folder can
  be. This changes nothing CI runs, which is the app package alone.
- **The full list of unused public items,** from the compiler check in
  section 5.
- **Dependencies with no use found:** `libc` in `sandhill-link`'s test
  dependencies, `objc2` in the daemon.
- **What the compiler finds** in `look`, `notebook` and `media::cache`
  once their `#[allow(dead_code)]` markers go.
- **The app itself after phase 1.** Whether the Mac app is byte for
  byte the same; only with a release build, if Juanjose asks.
- **The merged helpers.** Whether the four `strip_ansi` versions agree
  on every escape code the app meets; tests decide.

Not checked in depth, for lack of time rather than a build:
- **Hand-written code a library provides.** A full sweep, beyond the
  spot check in section 3.3.
- **Repeats written in a different order.** A full reading of the
  parallel flows for logic the repeat detector can't see.

Phase 3 does both before it starts.

## 8. Questions for Juanjose

- **Q635:** approve this plan, or change it (say what in a note).
- **Q636, the copies of nsh.**
  - A: keep them whole, as today.
  - B (recommended): leave out their own `tests/` folders and lock files,
    127,590 lines. The app is built exactly as before.
  - C: keep only Sandhill's changes as patch files, about 409,500 lines.
    A script unpacks and patches nsh before every build, so the way
    Sandhill is built changes.
- **Q637, offering the changes to nsh's makers.** Their releases taking
  the changes is the only way the copies (284,801 lines after phase 1)
  leave without changing the build.
  - a (recommended): yes. One issue per change on nsh's GitHub, written
    by Claude. Each is shown to Juanjose before anything is posted.
    - `nsh-engine`'s change is already #4415.
    - The `SANDHILL.md` files record no issue for the other 15 (in
      `nsh-base` and `nsh-platform-macos`). nsh's tracker is searched
      first, in case some were filed.
  - b: not now.

## 9. Decision to record once approved

For Q636 B and Q637 a, adjusted to Juanjose's answers. Nothing here is
written until he approves. The line numbers are those of 2026-12-04.

**`CLAUDE.md`, Conventions.**

The sentence "The patched copies under `app/vendor/nsh-base`,
`app/vendor/nsh-platform-macos` and `app/vendor/nsh-engine` describe their
changes in their `SANDHILL.md` files. Drop them when nsh offers the same
behaviour." becomes:

> The patched copies under `app/vendor/nsh-base`,
> `app/vendor/nsh-platform-macos` and `app/vendor/nsh-engine` describe
> their changes in their `SANDHILL.md` files. They hold the release's
> files without its own `tests/` folder and `Cargo.lock`, which Sandhill
> never runs; every licence file stays (Juanjose, 2026-12-04,
> `docs/design/less-code-plan.md`). Drop them when nsh offers the same
> behaviour.

`docs/design/less-code-plan.md` joins its list of design docs.

**`app/vendor/nsh-base/SANDHILL.md` and
`app/vendor/nsh-platform-macos/SANDHILL.md`.** After the line saying
where the copy came from, add:

> The release's `tests/` folder and `Cargo.lock` are left out, with the
> `[[test]]` entries of `Cargo.toml` that point into `tests/`
> (Juanjose, 2026-12-04, `docs/design/less-code-plan.md`). Leave them out
> again when the copy is made from a newer release.

`nsh-base` has the sentence "Every file is the release's, unchanged,
except the files below." It becomes "Every file is the release's,
unchanged, except the files below and those left out above."

**`app/vendor/nsh-engine/SANDHILL.md`.** "Every file is the release's,
unchanged (`.cargo-ok` left out), except the one below." becomes:

> Every file is the release's, unchanged, except the one below; left out
> are `.cargo-ok`, the `tests/` folder and `Cargo.lock`, with the
> `[[test]]` entry of `Cargo.toml` that points into `tests/` (Juanjose,
> 2026-12-04, `docs/design/less-code-plan.md`).

**`docs/decisions/licences.md`, a new item after "Open source and
non-commercial":**

> - Sandhill's copies of nsh (Juanjose, 2026-12-04, Q636 and Q637;
>   `docs/design/less-code-plan.md`): the copies in `app/vendor/` keep
>   only what building Sandhill needs, the release's code with Sandhill's
>   changes, and every licence file and notice (`LICENSE-APACHE`,
>   `fonts/katex.LICENSE.txt`); the releases' own tests and lock files
>   are left out. Each change is offered to nsh as an issue, shown to
>   Juanjose before it is posted, and a copy is dropped once nsh's
>   release offers the same behaviour.

If Juanjose picks **Q636 A**, only the line about offering changes is
recorded. If he picks **C**, the `CLAUDE.md` sentence instead says the
copies are patch files under `app/vendor/<crate>/patches/`, applied to the
crates.io release by a script that every build, check and CI job runs
first. That needs its own short plan for the script and CI.

## Method

The counts and searches used scratch scripts that are not part of the
project:
- a line counter that splits Rust into tests and code;
- a repeat detector over runs of 5, 8, 12 and 20 lines, exact and same
  shape;
- a name-based reachability trace;
- a test-body comparison;
- a repeat check for R and Python.

Plus `git ls-files`, `wc -l`, `rg`, `git log` and a file-by-file
comparison with the crates.io releases in Cargo's download cache.
Nothing was built, run or tested.
