# Switch checklist: licences.md

Every rule in `docs/decisions/licences.md`, checked for Sandhill Next
(`app-next/`) and the notices its bundle carries, before the switch.
Checked on 2026-11-25 by Agent K3 with nsh 0.7.0, and the licence list
again on 0.7.1 after K1's move. Marks are as in [agents.md](agents.md). No `.app` bundle was built (none was asked for),
so `app-next/make-app.sh` was read and its licence steps were run into a
scratch folder, not into a bundle.

- ✅ **Positron and Kallichore (Elastic License 2.0): none of their code is
  copied** (2026-11-15). code: no mention of either, or of the Elastic
  License, in `app-next/` (its sources, the terminal crate and the nsh
  copy's `SANDHILL.md`).
- ✅ **Sandhill is GPL-3.0-or-later: `LICENSE`, and `license` in Sandhill's
  own `Cargo.toml` files** (2026-11-06). code: `app-next/Cargo.toml` and
  `app-next/terminal/Cargo.toml` say `GPL-3.0-or-later`, as the workspace,
  the crates and `app/` do. `make-app.sh` copies `LICENSE` into the bundle
  as `Sandhill-LICENSE`.
- ✅ **Code taken from elsewhere is under a GPL-compatible licence and
  keeps its own** (2026-11-06). code: the nsh copy
  (`app-next/vendor/nsh-base`; nsh 0.7.1 made the `nsh-platform-macos`
  copy unneeded) keeps `LICENSE-APACHE`; the terminal's code adapted from gpui-cn keeps
  `LICENSE-APACHE` and `LICENSE-MUXY` (`app-next/terminal/`); the editor's
  colouring queries from GPUI Component keep `LICENSE-APACHE`
  (`app-next/src/editor/queries/`). All Apache-2.0 or MIT.
- ✅ **cargo-about lists the Rust libraries of the app and the daemon, and a
  library under a licence not accepted in `notices/about.toml` fails the
  build** (2026-11-14). test: `cargo about generate --locked --fail` with
  `notices/about.toml`, as `make-app.sh` runs it, for `app-next/Cargo.toml`
  and the daemon's workspace: both passed, on 0.7.0 and again on 0.7.1.
  nsh's libraries (all at 0.7.1), the nsh copy,
  `ghostty-vt`, `ghostty-vt-sys` and the tree-sitter grammars are listed.
- ✅ **syntect's bundled syntaxes stay out, or keep their own licences**
  (the plan's phase 2, 2026-11-24). Was ❌: `app-next/terminal/Cargo.toml`
  asked nsh for `highlight`, which brought syntect and two-face's bundled
  syntaxes (with Sublime's licence and the WTFPL) back into the app with
  no notice for them. Fixed here: the terminal doesn't ask for it (it never
  used it), so neither library is built into Sandhill Next or listed. The
  Console's input and past runs, which had been coloured by syntect by
  accident, now use Sandhill's own colouring, as the editor does.
- ✅ **Sandhill.app carries every component's notices in
  `Resources/licenses`; `notices/libghostty-vt/` holds the terminal
  engine's C, C++ and Zig libraries' licences** (2026-11-14). Was ❌ for
  Sandhill Next: its terminal links libghostty-vt, but `make-app.sh` (which
  still said "no terminal yet") shipped neither `notices/libghostty-vt/`
  nor the two gpui-cn licences. Fixed here: both are copied, as
  `.github/workflows/mac-app.yml` does for today's app. 🧪 Not run inside
  a bundle; every source path exists and the script parses (`sh -n`).
- ⚠️ **Ark, ruff and ty keep their notices beside each bundled program
  (`daemons/*.notices`)** (2026-11-14). Sandhill Next.app bundles no server
  programs (`make-app.sh` leaves out `Resources/daemons`), so there is
  nothing to carry yet. At the switch, `mac-app.yml` builds the bundle
  again with them and their notices, as today.
- ⚠️ **`notices/make.sh` lists the app's libraries** (2026-11-14). It still
  reads `app/Cargo.toml` (today's app); Sandhill Next's list comes from
  `make-app.sh`. Nothing to change before the switch, when `app-next/`
  becomes `app/`.
- ✅ **ComBat-ref: Xiaoyu Zhang's MIT copyright and permission notice stay
  with the code, including in the copy `steps.R` uses** (2026-11-19).
  live: the GSE159851 session made with Sandhill Next has
  `.sandhill/quick.R` starting with the full notice and the pinned
  upstream revision, and its `steps.R` sources that file. The daemon writes
  it (`crates/daemon/src/quick/run.rs:26`), the same for both apps.
