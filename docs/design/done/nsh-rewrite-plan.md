# Sandhill's Mac app on nsh

Juanjose, 2026-11-24. Status: switched on 2026-11-26. This plan and the
[switch checklist](switch-checklist/) record the rewrite as it happened,
using the old names and paths where the work still had them.

## The switch (2026-11-26)

Juanjose tested Sandhill Next, found no big issues, and said “do the switch
now.” He chose to switch without the planned week of everyday use.

The nsh app moved into `app/` as Sandhill.app. It uses the existing
`dev.sandhill.ide` bundle ID and requires macOS 14 (Sonoma) or later.
The previous app stays in git history. The GPUI terminal code and editor
queries that Sandhill still uses keep their licences. Both nsh patches
still in use at the switch keep their notes in `app/vendor/`. The editor
uses tree-sitter, so the earlier plan to ship syntect's bundled syntaxes
no longer applies. The Linux desktop app remains on hold.

The small and full Mac downloads keep their x86-64 Linux server support.
The first release notes after the switch are drafted in
`docs/releases/v0.1.0-preview.2.md`.

## Why

Juanjose, 2026-11-24: rewrite the Sandhill Mac app on nsh (Native Shell,
<https://github.com/longbridge/nsh>), with no GPUI and no gpui-kit.

nsh draws with the Mac's own views (AppKit and Core Text), not with a
graphics engine of its own as GPUI does. The things that bring:

- Real frosted glass where Sandhill wants it, including per pane and per bar.
  `docs/decisions/look.md` says GPUI can't do this.
- Text, menus and accessibility that come from the Mac itself.
- Web views and PDF views are ordinary views in the window. Today they have
  to be clipped by hand over GPUI's drawing.
- On Linux, GTK 4 instead of xwayland and Vulkan, when Linux comes back.

The risks, written here so they shape the plan:

- **nsh is new.** It started on 2026-10-14, was at 0.6.1 when this plan
  was written (0.7.0 since 2026-11-25), has had six releases in five weeks, and its contributing guide keeps a "Breaking Changes" list.
  Its new window model (several windows from one app) is marked as not yet
  checked on a real Mac by its own authors.
- **The rewrite is large.** About 100,000 of the app's 127,000 lines draw
  screens and must be written again (a rough count).
- **No known apps use it yet.** It is made by Longbridge, who also make
  gpui-kit, and its code editor is a port of gpui-kit's. Longbridge is still
  releasing gpui-kit (0.11.0 on 2026-11-23).
- **The oldest macOS goes up.** nsh needs macOS 14 or later; Sandhill today
  runs on macOS 12. After the switch, nothing is offered for macOS 12 and 13
  (Juanjose, 2026-11-24).

## Before phase 1: every dependency upgraded

Juanjose asked (2026-11-24) for every dependency to be upgraded before the
rewrite starts. Another agent is doing that now, including Kit 0.11, in
CLAUDE.md, `docs/decisions/licences.md` and the Cargo files. Phase 1 starts
only after that work has landed, and it starts on the newest nsh release of
that day (0.6.1 on 2026-11-24). Where this plan quotes versions or lines of
CLAUDE.md as they were on 2026-11-24 (Kit 0.10, tree-sitter 0.26), phase 1
uses them as they are after the upgrade.

## Today

- `app/` is the GPUI app: 127,000 lines in `app/src/`. By folder:
  - Welcome: 25,300.
  - Editor: 22,400.
  - Panes: 17,700.
  - Agents: 16,800.
  - Quick and Guided: 9,700.
  - View: 9,900.
  - Workbench: 7,500.
  - Shell: 5,600.
  - Git: 4,900.
  - Look: 2,400.
  - The rest: settings, storage, daemon link.
- About 23,000 of those lines draw nothing (talking to the daemon, settings,
  storage, Git, parsing). They carry over with small changes.
- `app/vendor/` holds three things:
  - `gpui-cn` (68,500 lines): the terminal on Ghostty's libghostty-vt.
  - `gpui-component` (118,000 lines): Kit's components, with Sandhill's
    changes to the completion list, its docs panel and the hover popup
    (`app/vendor/gpui-component/SANDHILL.md`).
  - `pdfjs`: pdf.js, used for PDFs on Linux only.
- `crates/` (137,000 lines) holds the daemon, the protocol (`proto`), the
  link to devices (`link`) and the `cli`. None of it uses GPUI.
- On the Mac, PDFs show in Apple's PDFKit as a native view
  (`app/src/editor/media/macos.rs`). HTML outputs, the Viewer and rendered
  pages are WebKit views through wry and gpui-webview.
- Code colouring is Kit's, on tree-sitter, with R added by Sandhill
  (`tree-sitter-r`). tree-sitter is held at Kit's own version (0.26 on
  2026-11-24) only because of Kit.
- The Ubuntu version is on hold (Juanjose, 2026-11-18). Its code sits in the app
  behind platform checks.

## What nsh gives, and what Sandhill builds

Read in nsh's code on its `main` branch of 2026-11-24. The parts this plan
relies on (`register_highlighter`, the terminal's emulator interface, URL
schemes answered from any thread, `open_window`) are also in the 0.6.1
release; phase 1 confirms each one works:

| Need | nsh | Sandhill's part |
|---|---|---|
| Glass window and panes | Mac blur views (`NSVisualEffectView`), and Liquid Glass (`NSGlassEffectView`) on macOS 26 | Choose the materials to match today's look |
| Title bar, several windows, menus | Hidden title bar with the traffic lights placed by nsh; `open_window`; the app menu and context menus | Welcome, the main windows, quitting |
| Three columns, resizable panes, tabs | `resizable`, `split_view`, `dock`, `tabs` | The layout and pane rules in `window.md` |
| Code editor | `Editor` (several carets, folding, find, diagnostics, completion, hover and go-to-definition hooks) | Colouring, completion docs, hover popup (see below) |
| Terminal | `Terminal` view; its own emulator on `vte`, or any emulator the app gives it | The Ghostty emulator behind it |
| Web views | `WebView` on WKWebView: HTML or a URL, the app's own URL schemes answered from any thread, injected scripts, messages from the page | Blocking a page's own navigation, which isn't found yet |
| PDFs | Native views the app registers (`native(name)`) | Sandhill's PDFKit view, already written |
| Big tables | `DataTable` (scrolls both ways over any number of rows and columns) | Paging from the daemon |
| Rendered Markdown | `TextView` (Markdown, code blocks coloured with syntect) | Guide, chat replies, docs |
| Chat input with mentions | `RichEditor` (supports mentions) | @ and # mentions, slash commands |
| Notebooks, Console, Plots, Welcome, Guide, quick tools | Nothing like them | All of it, as today |

## What changes

**A straight port first.** The new app looks and behaves as today's does,
screen for screen, until the old one is removed. Changes to the look
(such as real blur behind the bars) come after the switch, one by one, at
Juanjose's choice. Redesigning while rewriting would make the work open-ended.

**Where it lives.** A new folder, `app-next/`, is its own Cargo project
(its own `[workspace]` and `Cargo.lock`), as `app/` is today. Builds stay in
one place: `app-next/.cargo/config.toml` sets its target folder to
`app/target`, so its program is built as `app/target/release/sandhill-next`.
The rule (CLAUDE.md, Juanjose, 2026-11-21) is that a build Juanjose asks for is put
together in place as `app/target/release/Sandhill.app`, with no other build
folders. The new app's program is built in that same folder, so no new
build folder appears. A build of the new app that Juanjose asks for is put
together beside the old one as `app/target/release/Sandhill Next.app`
(bundle id `dev.sandhill.ide.next`), so both can be installed and compared:
an exception to the rule that Juanjose approved (2026-11-24) and that phase 1
writes into CLAUDE.md. The new app reads and writes the old app's settings
(servers, projects, General), so devices and projects appear in both, and
each app warns when the other is open.

While the rewrite runs, the GPUI app gets bug fixes only (Juanjose,
2026-11-24). Daemon features (`crates/`) go on, and their screens are built
once, in the new app.

`app/` keeps working, and keeps shipping, until the switch.

**The switch.** When every screen and action on the checklist (see Checks)
works in the new app, and Juanjose has used it day to day for a week:

- The new app's files move into `app/` in one commit, so paths in the docs
  and CLAUDE.md stay `app/...`.
- The GPUI code and `app/vendor/gpui-cn` and `app/vendor/gpui-component` are
  deleted. They stay in the git history.
- The new app becomes `Sandhill.app` with the bundle id `dev.sandhill.ide`.
- From then on only the new app is offered, and it needs macOS 14 or later.
  No download is kept for macOS 12 and 13.
- The notes of the first release after the switch
  (`docs/releases/<tag>.md`) say that Sandhill is now drawn with the Mac's
  own views, that it needs macOS 14 (Sonoma) or later, and that macOS 12
  and 13 are no longer supported.

**nsh's version.** nsh is pinned to exact versions from crates.io, as
Kit is today: `nsh-core`, `nsh-base` and `nsh-platform-macos` at the newest
release (`=0.6.1` when phase 1 started on 2026-11-24, `=0.7.0` and then
`=0.7.1` since 2026-11-25):

- Never its nightly builds or its `main` branch.
- Only the parts Sandhill uses (`default-features = false`):
  - Used: `editor`, `rich-editor`, `term`, `highlight` and `svg`.
  - Not used: no JavaScript engine (`js`), no `shader`, no `updater`.
- nsh needs Rust 1.97 or later. It suggests a fork of Cargo for builds;
  Sandhill uses the normal Cargo.

Sandhill stays on nsh's newest release, moving as soon as a new release is
out; releases only, never nightly builds (Juanjose, 2026-11-24, replacing
"at the start of each phase"). Each move is its own commits:

- Read its "Breaking Changes" notes.
- Run the app checks.
- Note the move in `docs/design.md`.

When nsh needs a fix Sandhill can't wait for, a copy of the affected crate
goes in `app-next/vendor/` through `[patch.crates-io]`, with a `SANDHILL.md`
listing the changes (as `gpui-component` has today), and the fix is offered
to nsh.

**The oldest macOS.** It goes from 12 to 14 (`LSMinimumSystemVersion` in
the bundle). Today's glass is the window blur macOS 12 already has; the
straight port uses the same (`NSVisualEffectView`). Liquid Glass
(`NSGlassEffectView`, macOS 26 and later) is not used today and is not
added by the port. After the switch nothing is offered for macOS 12 and 13
(Juanjose, 2026-11-24).

**Linux.** It stays on hold until after the switch (Juanjose, 2026-11-24). The new app is written for
the Mac, with Linux-only parts left out instead of ported. When Linux comes
back, it is a plan of its own on nsh's GTK 4 backend (GTK 4.14 or later,
which Ubuntu 24.04 has, and WebKitGTK 6.0).

## The hard parts

**Terminal (Ghostty's libghostty-vt).** nsh's `Terminal` view takes any
emulator through its `TerminalEmulator` interface:

- The program's output goes in.
- Lines, the cursor and input modes come out.

Sandhill writes one on libghostty-vt (through `ghostty-vt-sys`, as today),
so the 2026-11-02 choice of Ghostty stands. nsh draws the lines with Core
Text. Keys are turned into the bytes programs expect by Ghostty's own key
encoder, as gpui-cn does now. Where gpui-cn's code is reused, its licences
(`LICENSE-APACHE`, `LICENSE-MUXY`) stay with that code.

Two things are checked first, and if they fail Juanjose is told before going on:

- Heavy output (a long `ls -R`, a progress bar redrawing) stays smooth.
- Full-screen programs (`htop`, `vim`) look right.

If nsh's row drawing is too slow, the fallback is a native view that draws
Ghostty's screen itself, registered as an nsh native component.

**Completion, hover and documentation popups.** The changes listed in
`app/vendor/gpui-component/SANDHILL.md` are:

- Lettered, coloured badges.
- A docs panel with one fixed size and a resizable corner, shown 3 s after
  typing stops, or at once on Tab, and filled by asking the editor after
  120 ms.
- Docs rendered as Markdown, in the interface font and code font.
- Popups that open above the caret when there is no room below, and stay
  clear of the title and status bars.
- A resizable hover popup.

In nsh:

- **Hover:** nsh only tells the app where the pointer rests and gives the
  word's box. Sandhill draws the popup itself, so its hover changes become
  ordinary Sandhill code with no patch.
- **Completion list:** nsh keeps the session (filtering, ranking, keys,
  accepting), and every part of the list can be restyled, so the badges are
  styling.
- **Completion docs:** nsh shows docs as plain text only. Sandhill turns
  nsh's docs panel off and shows its own, in a `TextView` placed beside the
  list. If nsh doesn't say where the list is, or doesn't keep popups clear
  of the bars, Sandhill patches `nsh-base` (as above) and offers the change
  upstream.
- **The Console's input:** an nsh `Editor` with the same completion.

**Colouring (tree-sitter).** nsh's editor colours with syntect, but it lets
an app register its own colouring for a language (`register_highlighter`,
which runs off the main thread and works incrementally, as tree-sitter
does). Sandhill writes one tree-sitter colourer:

- It is driven by each grammar's highlight queries.
- It covers today's languages: R, Python, Markdown, Bash, YAML, TOML, SQL,
  diff, HTML, CSS and JavaScript.
- Each grammar becomes a direct dependency with its licence.
- It uses Xcode's Default colours and italics, as today.

tree-sitter stops being tied to Kit: Sandhill moves to the newest version
all those grammars support, and the "0.26 until Kit moves" line in
CLAUDE.md goes.

Code blocks in rendered Markdown (chat replies, the Guide, docs) use nsh's
`TextView`, which only colours with syntect. So syntect stays for those, set
to the same Xcode colours.

**Web views and PDFs.**

- HTML outputs, the Viewer and rendered pages use nsh's `WebView`:
  - Content streamed from the daemon becomes an app URL scheme, which nsh
    lets the app answer from any thread.
  - Page-to-app messages use `on_message`.
  - Scripts go in through the injected scripts.
- Not found in nsh 0.6.1: stopping a page from navigating away (links open
  in the browser instead), and running a script on demand. If they are
  still missing in the first phase, Sandhill's existing wry code becomes an
  nsh native component for those views.
- PDFs on the Mac stay in PDFKit: Sandhill's existing native view
  (`editor/media/native.rs`) becomes an nsh native component. pdf.js stays
  only for Linux, so it goes with the Linux code until Linux comes back.

**Notebooks.** Each cell is an nsh `Editor` with its outputs below:

- Text, tables, images, web views and errors.
- The outputs come from the daemon's `outputs.rs`, unchanged.
- Long notebooks use nsh's list, which only makes the rows in view.
- `.ipynb`, Quarto and R Markdown work as today, with chunks found by the
  daemon's `qmd.rs`.

**Console.** An output list and the `Editor` input, with history, completion
and run-selection as today.

**Plots.** Images from the kernels (PNG, and SVG drawn with resvg as now),
the history strip, zoom and the save window.

**Data explorer.** nsh's `DataTable`, fed page by page from the daemon:

- Fixed columns.
- Sorting.
- Column resizing.
- Selection.

**The Guide.** The first tab of the editor, rendered with `TextView`, with
Sandhill's figures (`workbench/guide_figures.rs`).

**Welcome.** A settings-style window with a glass sidebar: devices,
projects, Resources and Storage, Trusted Folders, General, and the GEO and
quick-tool pages.

**Agents' chat.**

- Replies use `TextView`, streamed as they arrive.
- The composer is nsh's `RichEditor`, with @ and # mentions and slash
  commands.
- Accounts, quota and the model and effort pickers are Sandhill's own
  screens.

**The glass look.**

- The window is an nsh backdrop over the desktop.
- The side panes and the Console, Terminal and Jobs are translucent, and the
  editor is solid.
- Bars float at 82% opacity, as today (straight port).
- "Glass off" in General makes everything solid.

**Colours, fonts and sizes.**

- Kit's Default Light and Dark colour values are copied into an nsh theme,
  so nothing shifts.
- `look.rs` keeps its named values and size functions (`look::small()`,
  `look::row()`...).
- The interface uses the system font, and code uses SF Mono or the chosen
  font.

**Talking to the daemon.** The daemon link stays on tokio as today. Its
messages reach the screen through channels that nsh tasks wait on (checked
in phase 1). All windows share one
nsh app (one engine), so Welcome, the main windows and quitting share state
as they do now.

## Phases

Each phase ends with something Juanjose can open and use. Sizes are given as
the lines of today's app each phase replaces (a guide, not a promise of
time).

Phase 1 starts after the dependency upgrade has landed (see above), with
the CLAUDE.md and decisions changes listed under "What phase 1 changes at
its start".

1. **One window that runs a cell** (about 15,000 lines: shell, look, the
   window layout, the file tree, a first notebook). Juanjose can open a folder
   on this Mac from File → Open Folder, in a glass window with the three
   columns and the file tree, open a notebook, run a cell, and see text and
   a PNG plot.

   This phase also settles the stop points. If any one fails, the work
   stops and Juanjose decides:
   - The licence-notice tool (cargo-about) accepts every library nsh
     brings.
   - A web view inside a scrolling notebook clips and scrolls correctly.
   - The Ghostty terminal stays smooth with heavy output.
   - Several windows work on the Mac (nsh's newest part).
   - Daemon messages arriving on tokio's threads reach the screen without
     delay.
   - Start-up time and memory, measured against today's app, are no worse
     than today's (Juanjose judges).
2. **The middle column** (about 24,000 lines: the editor folder, cells).
   Juanjose can do everyday editing:
   - Scripts, notebooks, Quarto and R Markdown.
   - Colouring, completion with its docs, hover, find, the outline,
     diffs and history.
   - HTML outputs, tables, images and PDFs, rendered Markdown, and every
     kind of file in `files.md`.
3. **The right side and the bottom** (about 28,000 lines: panes, workbench,
   Git). Juanjose can run whole analyses:
   - Console, Terminal and Jobs.
   - Plots, Variables, the data explorer and Help.
   - Packages, the Viewer, the Files pane's actions, and Git.
4. **Agents** (about 17,000 lines). Juanjose can use the chat pane:
   - Every agent, accounts and quota, the pickers.
   - @ and # mentions.
   - Its MCP link to live kernels (which is daemon-side and unchanged).
5. **Welcome** (about 27,000 lines: Welcome, settings, install
   confirmation). The new app starts on Welcome:
   - Devices and servers over ssh, and projects.
   - Resources and Storage, Trusted Folders, General.
   - The server folder dialog.
6. **Guided work** (about 14,000 lines: quick tools, guided analyses, GEO
   pages, the Guide). Every start-analysis path works: Explore a Table, the
   GEO pages, and the guided bulk and single-cell analyses with the Guide
   tab.
7. **The switch** (small in code). The checklist is finished and Juanjose uses
   the new app day to day for a week. Then:
   - The move into `app/`, and the deletions (see "The switch" above).
   - The CI changes.
   - The decisions and CLAUDE.md changes below.

## What happens to `app/vendor/` and the notices

- **`gpui-component`:** deleted at the switch. Sandhill's changes are
  rewritten in Sandhill's own code (or in an nsh patch, if one is needed).
- **`gpui-cn`:** deleted at the switch. Any of its code reused in the new
  terminal keeps its two licence files beside it, and the bundle keeps
  shipping them.
- **`pdfjs`:** stays only with the Linux code. If Linux is still on hold at
  the switch, it goes with the GPUI app and comes back with the Linux plan.
- **nsh and its libraries** (Apache-2.0, MIT and similar) are listed by
  `notices/make.sh` (cargo-about), as Kit is today. If one isn't accepted in
  `notices/about.toml`, that stops phase 1.
- **syntect's bundled syntaxes** (two-face) carry their own licences. These
  are added to the notices if cargo-about doesn't list them.
- **libghostty-vt's notices** (`notices/libghostty-vt/`) stay.
- **tree-sitter grammars** are listed by cargo-about as Rust libraries.

## What phase 1 changes at its start

Another agent is editing CLAUDE.md and `docs/decisions/licences.md` for the
dependency upgrade now, so these are made by phase 1, after that lands, in
one commit with the date 2026-11-24 for Juanjose's answers.

CLAUDE.md:

- **The build rule** (under "Who you work for"): after "make no other build
  folders (Juanjose, 2026-11-21)", add:

  > "During the move to nsh, a build of the new app (`app-next/`) Juanjose asks
  > for is put together beside it as `app/target/release/Sandhill Next.app`
  > (Juanjose, 2026-11-24); it goes at the switch."
- **Conventions**, a new paragraph after the `app/` one:

  > "`app-next/` is the Mac app being rewritten on nsh
  > (`docs/design/nsh-rewrite-plan.md`): its own Cargo project, built into
  > `app/target`, with exact nsh versions (no `js` or `shader`), kept on
  > nsh's newest release; moved when one is out, never nightly (Juanjose,
  > 2026-11-24). Check it as `app/` is:
  > `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  > `cargo test` inside `app-next/`. Until the switch, the GPUI app in
  > `app/` gets bug fixes only; new screens are built in `app-next/`
  > (Juanjose, 2026-11-24)."
- **The version rule:** `app-next/Cargo.toml` is a fourth place the version
  is written; change all four together.
- **Design docs:** this plan is added to the list.

`docs/decisions/`:

- **`look.md`, "The Mac app"**: a new bullet after the first:

  > "Move to nsh (Juanjose, 2026-11-24; `docs/design/nsh-rewrite-plan.md`):
  > the Mac app is rewritten on nsh in `app-next/`, as a straight port that
  > looks as today; real blur comes afterwards as small separate changes.
  > Until the switch the GPUI app gets bug fixes only. Sandhill Next.app
  > shares the old app's settings and warns when the other is open. At the
  > switch, after the checklist and a week of everyday use, the GPUI app is
  > removed (its code stays in git history) and Sandhill needs macOS 14 or
  > later, with no download for macOS 12 and 13."
- **`window.md`, "Linux on hold"**: add at the end:

  > "It stays on hold until the Mac app has moved to nsh; Linux then gets a
  > plan of its own on nsh's GTK 4 backend (Juanjose, 2026-11-24)."

## CI and CLAUDE.md

"CI" means the automatic checks GitHub runs on each push.

**During the rewrite**, `.github/workflows/mac-app.yml` gets a second job
for `app-next/`, started only by changes under `app-next/**` (and
`crates/**`). It runs:

- `cargo fmt --check`.
- `cargo clippy --all-targets -- -D warnings`.
- `cargo test`, which includes nsh's headless screen tests.

Building and bundling the new app runs only when started by hand, so the
45-minute run doesn't grow. The GPUI job is unchanged.

**At the switch**, `mac-app.yml`:

- Builds the new program as `app/target/release/sandhill`.
- Sets `LSMinimumSystemVersion` to `14.0`.
- Drops the lines copying gpui-cn's and gpui-component's licences (unless
  reused gpui-cn code keeps them).
- Removes the second job.

`linux-app.yml` stays hand-started. When Linux resumes, its packages
change:

- Added: `libgtk-4-dev` and `libwebkitgtk-6.0-dev`.
- Removed: `libwebkit2gtk-4.1-dev`, the xkbcommon packages and Vulkan.
- The xwayland note goes.

**CLAUDE.md at the switch** (proposed wording; lines as they read after
the dependency upgrade):

- **UI rules.** "Use Kit's Button for labelled actions" becomes "Use
  Sandhill's Button (`look::button`, on nsh's) for labelled actions".
- **Stack line.** "Current stack: Kit/Base/Component/WebView 0.10.0, Fast
  0.1.16, Pre 0.3.12" becomes "Current stack: nsh 0.x.y (`nsh-core`,
  `nsh-base`, `nsh-platform-macos`, exact versions, no `js` or `shader`);
  Rust 1.97 or later".
- **Vendor lines.** The `app/vendor/gpui-cn` and `app/vendor/gpui-component`
  lines are removed. If an nsh patch exists, a line names it and its
  `SANDHILL.md`.
- **tree-sitter.** "`tree-sitter` stays at 0.26, Kit's own version, until
  Kit moves" becomes "tree-sitter and its grammars are Sandhill's own
  dependencies (the editor's colouring); move them together".
- **Ubuntu packages.** They change as in `linux-app.yml` above, and the
  Wayland/xwayland sentence is removed.
- **Checks.** The `app/` checks stay `cargo fmt`, `cargo clippy
  --all-targets -- -D warnings` and `cargo test` inside `app/`. The
  `app-next/` paragraph and the `Sandhill Next.app` exception added in
  phase 1 are removed.
- **The `app/` line.** "pinned `gpui-kit`/`gpui-webview` versions" becomes
  "pinned nsh versions".
- **The version rule.** Back to three places.
- **Design docs.** This plan moves to `docs/design/done/`.
- **The libghostty-vt paragraph** (Zig, hosts, `DOCS_RS=1`) stays.

`app/README.md` (packaging) is rewritten at the switch.

## Settled decisions that change at the switch

Each is changed at the switch, with its date. (The changes made at the
start of phase 1 are listed above.)

**Must change at the switch:**

- **`look.md` line 7.** "Mac app: GPUI (Rust, in `app/`; `gpui/` until
  2026-11-15), Sandhill.app with bundle id `dev.sandhill.ide`; its program
  is `sandhill`. It replaced the Tauri 2 app ..." becomes:

  > "Mac app: nsh (Native Shell; Rust, drawn with the Mac's own views, in
  > `app/`) since <switch date> (Juanjose, 2026-11-24;
  > `docs/design/nsh-rewrite-plan.md`), Sandhill.app with bundle id
  > `dev.sandhill.ide`; its program is `sandhill`. Before it, GPUI
  > (2026-11-02 to <switch date>) and the Tauri 2 app; both are in the git
  > history. macOS 14 or later; nothing is offered for macOS 12 and 13."
- **`look.md` line 24.** "Kit's Default Light/Dark themes supply neutral
  surfaces, semantic status, chart and terminal ANSI colours" becomes:

  > "Sandhill's theme supplies neutral surfaces, semantic status, chart and
  > terminal ANSI colours (the values of Kit's Default Light/Dark, kept
  > when the app moved to nsh)".
- **`look.md` line 31.** "Kit widgets and custom UI share the same brand
  palette" becomes "nsh's controls and Sandhill's own share the same brand
  palette".
- **`licences.md`** (the notices paragraph, as it reads after the upgrade).
  After "...holds the terminal engine's
  C/C++/Zig libraries' licences", add:

  > "nsh (Apache-2.0) and its libraries are listed by cargo-about; syntect's
  > bundled syntaxes keep their own licences in the notices; code reused
  > from gpui-cn keeps its `LICENSE-APACHE` and `LICENSE-MUXY`."
- **`look.md`, the "Move to nsh" bullet** added in phase 1 is shortened to
  its outcome (the date of the switch).
- **`window.md` "Linux on hold" (line 496).** "Its code stays in the app,
  behind platform checks that leave the Mac unchanged" becomes:

  > "The Ubuntu version was the GPUI app's; the nsh app is Mac-only until
  > Linux resumes on nsh's GTK 4 backend, in a plan of its own."
- **`docs/design.md`.** The Mac app row in §1's table and §3 ("Mac app
  choice") get an update note naming nsh and this plan.

**May change after the switch, at Juanjose's choice.** These rules were set
because of GPUI's limits. The straight port keeps the behaviour; only the
reason changes now.

- **`look.md` line 19.** "Pane tab bars and tool rows float over their
  scrolling content at 82% opacity ...; GPUI has no per-element blur"
  becomes "... at 82% opacity (kept from the GPUI app; nsh can blur behind
  each bar, Juanjose's choice)".
- **`look.md` line 20.** "Terminals, Plots, Viewer and code editors keep
  stacked headers (Juanjose kept this on 2026-11-13: Kit's Editor resets its
  own padding every frame, so a floating header would cover the first
  line)" becomes "... keep stacked headers (Juanjose, 2026-11-13; kept from the
  GPUI app, where Kit's Editor reset its padding every frame)".
- **`look.md` line 41.** "(hover cannot change GPUI layout, so hidden
  buttons reserve no room)" becomes "(hidden buttons reserve no room, as in
  the GPUI app)".

## Questions for Juanjose

1. Where the new app lives, and what its build is called:
   1. **Recommended:** the folder `app-next/`, built into
      `app/target/release/` as `Sandhill Next.app` (bundle id
      `dev.sandhill.ide.next`) beside `Sandhill.app`, so both can be
      installed and compared. This is an exception to the build rule
      (2026-11-21) that Juanjose would approve. It reads and writes the same
      settings (servers, projects, General), so your devices and projects
      appear in both, and it warns if the other app is open.
   2. The same folder, but following the rule exactly: one
      `app/target/release/Sandhill.app`, built from whichever app you ask
      for. You can't have both installed at once.
   3. As 1, but with its own separate settings, so nothing the new app does
      can touch the old app's.
   4. No second folder: a long-lived branch that rewrites `app/` in place,
      built as `Sandhill.app` only when you ask. Simpler folders, but the
      branch drifts from `main` while features land there.
2. New features in the old app during the rewrite:
   1. **Recommended:** the GPUI app gets bug fixes only. New features that
      are mostly daemon-side (`crates/`) go on, and their screens are built
      once, in the new app. Features added to the old app now are work done
      twice.
   2. New screens keep going into the GPUI app, and the new app ports them
      later. Each phase grows with them.
   3. A full pause: no feature work at all until the switch.
3. The look:
   1. **Recommended:** a straight port that looks as today. Real blur behind
      the bars and headers is offered afterwards as separate small changes.
   2. Real blur from the start: the bars blur what scrolls under them
      instead of being 82% opaque.
4. Users on macOS 12 and 13:
   1. **Recommended:** the new app needs macOS 14. The last GPUI release stays
      on the releases page for macOS 12 and 13, with a line in the release
      notes.
   2. **Chosen by Juanjose:** no download for macOS 12 and 13 after the switch.
5. Linux:
   1. **Recommended:** stays on hold. It comes back after the switch, in its
      own plan on nsh's GTK 4 backend (Ubuntu 24.04 and later).
   2. Plan it now: each phase also checks Ubuntu. Every phase grows, and
      nsh's Linux window handling is newer still.
6. Following nsh's updates:
   1. **Recommended:** move to its newest release at the start of each phase
      (about every two or three weeks), one commit each, and sooner only for
      a fix Sandhill needs. Never nightly builds.
   2. Move to every release as it comes (every few days): less to fix at
      once, but more often.
   3. Stay on 0.6.1 until the switch, then move once: calm during the
      rewrite, but one big move at the end.
7. When the old app is removed:
   1. **Recommended:** at the switch, after the checklist is done and you
      have used the new app day to day for a week. The GPUI code stays in
      the git history, and its last build stays on the releases page.
   2. Keep both apps building and shipping for a month after the switch.

## Juanjose's answers (2026-11-24)

1. `app-next/`, built as `Sandhill Next.app` beside `Sandhill.app` in
   `app/target/release/`, sharing the old app's settings and warning when
   the other app is open (recommended).
2. Bug fixes only in the GPUI app; daemon features go on, and their screens
   are built once, in the new app (recommended).
3. A straight port that looks as today; real blur comes afterwards as small
   separate changes (recommended).
4. Not the recommendation: no download for macOS 12 and 13 after the
   switch. Only the new app is offered, and it needs macOS 14 or later.
5. Linux stays on hold until after the switch, with its own plan then
   (recommended).
6. Move to the newest nsh release at the start of each phase, sooner only
   for a needed fix, never nightly builds (recommended). Changed later the
   same day: keep app-next on nsh's newest release at all times, moving as
   soon as a new release is out; releases only, never nightly builds. It
   replaces "move at the start of each phase".
7. The GPUI app is removed at the switch, after the checklist is done and a
   week of everyday use. Its code stays in git history (recommended, without
   keeping its last build for macOS 12 and 13, per answer 4).

Also: every dependency is upgraded before the rewrite starts (see "Before
phase 1").

## How it is built

- **`app-next/`**: its own Cargo project.
  - `Cargo.toml` pins nsh exactly. Its `.cargo/config.toml` sets the target
    folder to `app/target`.
  - It uses `sandhill-proto`, `sandhill-link` and `sandhill-daemon` from
    `crates/`, as `app/` does.
- **`app-next/src/main.rs`**: an AppKit app that opens nsh windows
  (`nsh-platform-macos`'s `AppView` and `open_window`), the app menu, and
  the tokio runtime for the daemon link.
- **Moved from `app/src` with small changes:**
  - `connection.rs`, `daemon.rs`, `app_storage.rs`, `prefs.rs` (the
    non-drawing parts).
  - The Git logic.
  - Parsing in `editor/` (statements, outline, delimited files, `h5ad`).
  - The quick tools' logic.
- **`app-next/src/look.rs`**: the same named values and size functions,
  plus the nsh theme with Kit's colour values and the glass materials.
- **`app-next/src/editor/colour.rs`**: the tree-sitter colourer registered
  with nsh's editor.
- **`app-next/src/editor/popups.rs`**: the hover popup and the completion
  docs panel.
- **`app-next/src/terminal/`**: the Ghostty emulator behind nsh's
  `Terminal`.
- **`app-next/src/native/`**:
  - The PDFKit view as an nsh native component.
  - The wry web view as a fallback native component, if needed.
- **The rest:** one module per screen, in the same folders as today
  (`welcome/`, `panes/`, `agents/`, `workbench/`, `view/`, `quick/`,
  `shell/`).
- **Unchanged:** the daemon's `outputs.rs` and `qmd.rs`, and their fixtures.
- **Docs:** this plan, and at the switch the decisions files, CLAUDE.md,
  `docs/design.md` and `app/README.md` (listed above).

## Checks

- **Every phase:**
  - `cargo fmt`, `clippy` and `cargo test` in `app-next/`, with nsh's
    headless screen tests for the phase's main actions (open, run, type,
    complete, switch tabs).
  - The workspace checks when `crates/` changed.
  - Then on Juanjose's screen: what the phase says Juanjose can do, in light and
    dark mode, with glass on and off.
- **Phase 1** adds the stop points above. Start-up time, memory with a
  large notebook open, and typing feel are measured against today's app, and the numbers are written into this plan.
- **Before the switch:** a checklist of every screen and action named in
  `docs/decisions/` (window, editor and kernels, files, agents, devices),
  ticked in the new app. Also:
  - A full guided analysis from a GSE number to the report.
  - An ssh server.
  - Every kind of file in `files.md`.
  - The zipped `Sandhill.app` opening on a clean Mac account with macOS 14.
  - The first release's notes saying it needs macOS 14 or later.

## Phase 1 results (2026-11-24)

Measured on Juanjose's Mac Studio (macOS 27.2.1) with nsh 0.6.1, against today's
`app/target/release/Sandhill.app` (built 2026-11-23 from `206b091`). Both
apps opened the same small project folder; the GPUI app was not rebuilt.

**Stop points**

- **Licences:** cargo-about (`--fail`, `notices/about.toml`) accepts every
  library nsh 0.6.1 brings. `nsh-engine` links `nsh-updater` even with the
  `updater` feature off. syntect's bundled syntaxes (two-face) are not
  listed by cargo-about; `app-next/make-app.sh` adds their own list, which
  includes Sublime's licence and the WTFPL.
- **A web view in a scrolling notebook:** an HTML page under a cell clips
  at the editor pane's top and bottom edges, under the 82% bar, as today's.
  While the window is fully covered by other windows, WebKit does not paint
  the part scrolled into view until the window shows again (macOS's own
  behaviour, seen in pictures taken while covered).
- **The Ghostty terminal:** passes with the plan's fallback, a native Mac
  view drawing Ghostty's screen (`app-next/terminal/`, built separately and
  not yet in the window): 60 frames a second, about 5.5 ms a frame, with
  heavy output. nsh's own row drawing managed 26–31 frames a second.
- **Several windows:** a second window ran an R notebook while the first ran
  Python; after the second closed, the first went on running cells; a third
  opened, and Quit ended the app cleanly. Not checked (no keyboard or mouse
  access on the test Mac): typing in two windows, and the menus acting on
  the window in front.
- **Daemon messages to the screen:** from an event reaching a tokio thread
  to the screen's state changing, 30 events: median 0.30 ms, 95% 1.0 ms,
  worst 4 ms, including a cell printing once a second while its window sat
  in the background untouched.
- **Start-up and memory** (Juanjose judges):

  | | Today's app (GPUI) | Sandhill Next (nsh) |
  |---|---|---|
  | First launch to a full-size window | 1.16 s | 0.66 s |
  | Later launches (median of 5) | 0.46 s | 0.23 s |
  | Memory, project open (physical footprint) | 283–298 MB | 27–29 MB |
  | Memory, 300-cell notebook with 15 plots open | not measured | 215 MB |
  | Program size | 88 MB | 34 MB |

  Start-up runs from launch to a full-size window on screen, not to the
  file tree filled in. Memory is the app's own process: an nsh window's layers are drawn by the
  window server, which this leaves out. Today's app could not be made to
  open the large notebook without a click. Typing feel was not measured.

## Phase 2: the code editor (2026-11-24)

What the editor's port settled, where it differs from the plan above:

- **Colouring is not `register_highlighter`.** nsh's highlighters give a
  few fixed kinds of token, each in nsh's own palette, so Xcode's colours,
  bold keywords and the italic variants (Python's import words, R's
  `library`, argument names) can't be given that way. Sandhill's
  tree-sitter colourer (`app-next/src/editor/colour.rs`) gives the editor
  decorations instead: one per coloured piece of a line, with light and
  dark classes. Brackets take colours by depth the same way.
- **syntect is out.** nsh's `highlight` feature is off, so syntect and its
  bundled syntaxes (two-face, with Sublime's licence and the WTFPL) leave
  the app and its notices. Code blocks in rendered Markdown use the same
  tree-sitter colours through nsh's `CodeHighlighter`.
- **tree-sitter stays at 0.26** with app/'s grammar versions, as CLAUDE.md
  says, until the switch.
- **nsh-base is patched** (`app-next/vendor/nsh-base`, its `SANDHILL.md`):
  nsh's completion list shows fixed kind words and plain-text
  documentation, and says nothing of where the list is, so one hook lets
  Sandhill draw the lettered badges and its own documentation panel
  beside the list. To be offered to nsh.
- **Hover** is Sandhill's own box (nsh only reports the word under the
  pointer), as planned.
- **The editor's keys** (Tab, Return inside a call, ⌥-, ⇧⌘M, ⌘↵) are
  bound while an editor has the keyboard, after the editor's own, so they
  win over nsh's and leave other fields' keys alone.
- **File history** shows in the editor pane in place of the document,
  opened from File → File History… and a file's right-click in the Files
  pane, until the command list and the Files pane's full menu are ported.
- **nsh's start-up crash, fixed in a copy (2026-11-25):** in about one
  launch in three, nsh aborted with "RefCell already borrowed"
  (`nsh-platform-macos` `surface.rs:779`). Maximizing the main window at
  start calls AppKit's `zoom:` while a batch holds nsh's mounter; AppKit
  animates the zoom in a nested run loop, the display link ticks inside it,
  and that tick applied the next batch. `app-next/vendor/nsh-platform-macos`
  (its `SANDHILL.md`) makes such a frame wait for the next one: 30 launches
  in a row started cleanly. nsh 0.7.0 and its `main` still have it; nsh's
  issue is <https://github.com/longbridge/nsh/issues/3175>. nsh 0.7.1 fixed
  it (a frame or wake-up inside a batch being applied waits), and the copy
  went with the move to 0.7.1.

## Moved to nsh 0.7.0 (2026-11-24)

nsh 0.7.0 came out on 2026-11-25 by its release date (the evening of
2026-11-24 here), and app-next moved to it at once under the new rule
(answer 6), with the same crates and features.

- **Sandhill's copies of nsh** (`app-next/vendor/`) were copied again from
  0.7.0 with their changes re-applied. Both are still needed: 0.7.0 has
  neither the completion-list and RichEditor hooks (`nsh-base`) nor the
  start-up crash fix (`nsh-platform-macos`; issue 3175 is still open).
- **What broke, from nsh's Breaking Changes list:**
  - Windows: nsh's root window never shows any more; an app opens its
    windows itself, and a Dock click only tells the app. Sandhill Next's
    first window (Welcome, or the main window with a folder) is opened the
    way later ones already were, with the glass the root window had, and a
    Dock click brings the main window forward, else Welcome. The check
    aid's reader starts from the root, so closing the last project no
    longer stops it, and its `front` leaves the hidden root window hidden.
  - One small look change comes with it: in 0.6.1 only the first window
    had the glass, and a Welcome or main window opened later did not. Now
    each opening of either has it, as the first window does.
  - Clipboard writes now answer whether they worked; Sandhill drops the
    answer (the write happens either way).
  - Small Rust changes: a new key modifier field (`alt_graph`) in the
    terminal's key list, and the headless tests' drags take options.
- **Checked:** the app-next checks (fmt, clippy, tests and the headless
  tests), the licence check (nine new libraries, all accepted), and 30
  launches in a row with a folder, all clean.

## Moved to nsh 0.7.1 (2026-11-25)

nsh 0.7.1 came out on 2026-11-25, and app-next moved to it at once under
the same rule, with the same crates and features.

- **Sandhill's copies of nsh** (`app-next/vendor/`):
  - `nsh-platform-macos` is gone: 0.7.1 has nsh's own fix for the start-up
    crash (issue 3175), with a test of a batch that runs a nested run loop
    (`tests/native/nested_run_loop.rs`).
  - `nsh-base` stays, now 0.7.1 with its four changed files carried over
    unchanged (0.7.1 changed none of them; it has neither the completion
    list's nor the composer's hook).
- **What broke:** nothing. 0.7.1 is a patch release (the data table, scroll
  indicators, canvas damage and the run-loop fix); Sandhill builds on it
  without changes.
- **Checked:** the app-next checks (fmt, clippy, tests and the headless
  tests), the licence check (`cargo about --fail`, accepted), and 30
  launches in a row with a folder, the main window maximizing at start,
  all clean.

