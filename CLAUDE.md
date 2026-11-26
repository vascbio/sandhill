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
  2026-11-21). During the move to nsh, a build of the new app (`app-next/`)
  Juanjose asks for is put together beside it as
  `app/target/release/Sandhill Next.app` (Juanjose, 2026-11-24); it goes at the
  switch.
- No tests or experiments that weren't asked for. When Juanjose is only asking
  or exploring, answer from what you know instead of running things.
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
  Code and Codex, @ and # mentions), modeled on Posit Assistant.
- `docs/design/gpui-plan.md`: the plan for the move to GPUI.
- `docs/design/nsh-rewrite-plan.md`: the plan for rewriting the Mac app on
  nsh, in `app-next/`, approved by Juanjose on 2026-11-24.
- `docs/design/look-refresh-plan.md`: the look and feel refresh (calmer
  conversations, message box, panes, popups and motion), answered by Juanjose
  on 2026-11-26; built after the switch. Drawings in
  `docs/design/ui/look-refresh/`.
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
  bar, windows, Welcome, choosing folders.
- `docs/decisions/editor-and-kernels.md`: the editor, notebook cells and
  outputs, kernels and the Console, Plots, completion, documentation and
  Help, the data explorer.
- `docs/decisions/files.md`: notebook formats, opening every kind of file,
  previews, compress and extract, rendered Markdown.
- `docs/decisions/agents.md`: conversations, the model and effort
  pickers, the agents, accounts and quota.
- `docs/decisions/devices.md`: the daemon, quitting and closing, device
  management, folder trust, journaling.
- `docs/decisions/licences.md`: Sandhill's licence, code from elsewhere,
  notices.

## UI rules
- Use the named values in `app/src/look.rs` for text, controls, rows,
  corners, icons, spacing and hover. Text sizes, the code font and the
  heights of rows, tabs and buttons are functions (`look::small()`,
  `look::mono()`, `look::row()`...) because General can change them; never
  copy their numbers. See the light and dark examples in
  [Sandhill UI rules](docs/design/ui/consistency.html).
- Use Kit's Button for labelled actions. For a destructive action on one
  item, ask “Verb name?” in its row, with Cancel before the red verb button.
  Keep a card for actions that affect a whole file, project or the app.

## Conventions
- `app/` is its own Cargo project (`[workspace]` of its own, own
  `Cargo.lock`, pinned `gpui-kit`/`gpui-webview` versions), so a root
  `cargo build` doesn't build it. Check it with `cargo fmt`, `cargo clippy
  --all-targets -- -D warnings` and `cargo test` inside `app/`. On Ubuntu
  build with `build-essential pkg-config libxkbcommon-dev
  libxkbcommon-x11-dev libwebkit2gtk-4.1-dev`. Running needs `libvulkan1`
  and a driver such as `mesa-vulkan-drivers`; file and folder choosers
  need `xdg-desktop-portal` and a backend such as `xdg-desktop-portal-gtk`.
  On Wayland the app uses `xwayland` because gpui-webview embeds
  WebKitGTK only on X11. See [app/README.md](app/README.md) for packaging.
  The terminal links Ghostty's libghostty-vt 1.0.1 through `ghostty-vt-sys`
  (0.9.0), built from source with Zig 0.17 (`ZIG=...` or `zig` on PATH).
  The shipped Mac app is built that way too: `mac-app.yml` sets
  `GHOSTTY_VT_FROM_SOURCE=1` (Juanjose, 2026-11-24). Without it, a Mac build
  links Ghostty's prebuilt library instead, checked against the fingerprint
  pinned in that crate. Both need access to release.files.ghostty.org. Where that host is blocked, `DOCS_RS=1 cargo
  clippy` still checks the code (it skips the library, so nothing links).
  Current stack: Kit/Base/Component/WebView 0.11.0, Fast 0.1.19, Pre 0.3.14
  (moved from 0.10.0 on 2026-11-24).
  `app/vendor/gpui-cn` is the latest terminal library release (0.9.0),
  adapted to Kit 0.11; keep its upstream licences and recorded provenance.
  `app/vendor/gpui-component` is Component 0.11.0 through
  `[patch.crates-io]` with Sandhill's changes to the caret menus, the
  completion list and the hover popup (listed in its `SANDHILL.md`); drop
  it when upstream has them.
  `tree-sitter` stays at 0.26, Kit's own version, until Kit moves (Juanjose,
  2026-11-13): Cargo allows only one copy of it. Kit 0.11 still uses 0.26
  (checked 2026-11-24), so it and the grammars stay.
- `app-next/` is the Mac app being rewritten on nsh
  (`docs/design/nsh-rewrite-plan.md`): its own Cargo project, built into
  `app/target`, with exact nsh versions (no `js` or `shader`), kept on
  nsh's newest release; moved when one is out, never nightly (Juanjose,
  2026-11-24). Check it as `app/` is:
  `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test` inside `app-next/`. Until the switch, the GPUI app in
  `app/` gets bug fixes only; new screens are built in `app-next/`
  (Juanjose, 2026-11-24).
- Rust workspace at the repo root; crates live in `crates/`. The app is not
  part of it (see `app/` above).
- Keep crates small and focused; prefer adding a module over growing `main.rs`.
- Errors: `anyhow` in binaries, `thiserror` in libraries.
- Every daemon feature gets an integration test that uses a real kernel.
  Tests skip (with a message) when a kernel isn't installed.
  Their temporary folders come from `tests/common` (`common::tempdir()`),
  which kills the kernels and test daemons started from a folder before
  deleting it: kernels outlive their daemon by design, and plain
  `tempfile` folders left 183 of them running (Juanjose, 2026-11-14).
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
  `app/Cargo.toml`, `app-next/Cargo.toml` and the bundle `Info.plist` in
  `.github/workflows/mac-app.yml`; change all four together.
