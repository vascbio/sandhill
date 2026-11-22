# A simpler R and Python page

Juanjose, 2026-11-22. Status: approved by Juanjose (2026-11-22) with the
recommended answer to each question at the end: where R and Python come
from as one line with Change…, an opened card starting with "Ready for",
the kits and Explore a Table's package groups joined into that list, and
What Sandhill installed as one closed row with its count.

Juanjose (2026-11-22): "redesign the R and Python page in welcome, too many
contents and overwhelming."

## What the page shows today

Welcome → Start → R and Python (`Page::Ready`), on a Mac with one R and
one Python, nothing opened, draws about 22 separate lines and controls:

1. The title and a sentence.
2. "Sandhill's R and Python come from", with two large buttons.
3. "Install tools": mamba, conda, uv and Homebrew with versions and
   folders.
4. "Environments", Check Again and New Environment….
5. A card per environment, four lines each: its kernel's name; what it
   is ready for; "Used by Explore a Table"; its size and folder.
6. "What Sandhill Installed", always open: every recorded install with
   its version, folder, tool, date and a tick box, then Select All,
   Select None and Remove Selected….
7. Advanced, closed.

Opening a card adds, before anything is asked: the kernel, every package
folder with Show in Finder, the kits installed, four buttons, an Undo
row, and the Add Packages search (the first panel). The R that Explore a
Table uses then lists every package Sandhill checks, one per line, in
four groups (reading and plotting tables, changed genes, pathways,
single-cell), which repeats the kits and the card's own status.

Most of this is for someone who already knows what mamba or a package
library is. A beginner comes here to answer one question, "are R and
Python ready for my analysis, and if not, what do I click?", and has to
find the answer among folders, tool versions and install records.

## The idea

The page answers that question first and keeps the rest one click away.
Nothing is removed: every action and every fact on the page today stays
reachable, and every install still shows its plan and command before it
runs (`docs/decisions/window.md`, Asking before installing).

### The page, nothing opened

```
R and Python
Check that R and Python are ready for your analyses.
Using R and Python on this Mac · Change…

┌ R 4.6.2                                                     ›
│ Ready for Explore a Table and 4 kits
├ Python 3.12 · omicverse                                     ›
│ Ready for notebooks
└
New Environment…    Check Again

What Sandhill installed · 12 items                            ›
Advanced                                                      ›
```

- **Where R and Python come from** becomes one line under the title:
  "Using R and Python on this Mac" or "Using Sandhill's own R and
  Python", with Change…. Change… opens today's two choices in place.
- **A card is two lines:** the environment's name (R 4.6.2; Python 3.12
  with the environment's name) and one status line. "Used by Explore a
  Table" folds into the status. Size and folder move into the opened
  card.
- **A problem shows on the card with its fix.** When something is
  missing or broken, the status line turns amber and says so in plain
  words, with one button beside it: "2 packages missing for Explore a
  Table · Install…", "Needs repair · Repair…", "R was upgraded · Reinstall
  Packages…". A card that is ready has no button.
- **What Sandhill installed** is one row with its count, closed. Opened,
  it is today's list.
- **Install tools** moves into Advanced, which then holds: where R and
  Python come from (also reachable by Change…), install tools, where
  packages come from, the suggested tool, Bioconductor releases and
  Install Without Asking.

### A card, opened

```
R 4.6.2                                                       ⌄
Ready for Explore a Table and 4 kits

Ready for
  ✓ Explore a Table
  ✓ Bulk RNA-seq
  ✓ Single-cell in R
    Pathways and gene sets                               Add…
  ✓ Plots and reports

Add Packages…   Updates   Check and Repair   More ⌄

Details                                                       ›
```

- **"Ready for" comes first:** one row per thing the user does, ticked
  or with Add…. It joins today's two lists that say the same thing in
  different words: the kits, and the Explore R's groups (reading and
  plotting tables, changed genes, pathways, single-cell). A row opens to
  show its packages, each with its version and whether Sandhill
  installed it, so today's package-by-package list is still there, one
  click down.
- **An installed kit is a tick and a word, not a box.** Today's grey
  disabled tick boxes for installed kits (hard to read; fixed separately
  on 2026-11-22) go away from this page.
- **The search waits for Add Packages….** Today the search box and its
  help text open with the card. They open when the user clicks Add
  Packages….
- **Undo goes into More**, as "Undo Install GSVA (2026-11-22)", beside
  New Environment, Duplicate, Export, Import, Delete and Open Terminal
  Here. Today it is a row of its own on every card that has a change.
- **Details** (closed) holds the kernel, the package folders with Show in
  Finder, the size and folder, and Install IRkernel… when there is no
  kernel. An environment with no kernel says so on the card, with
  Install IRkernel… as its fix, so a beginner never needs Details.

### What stays as it is

- Every install, update and removal shows its plan (packages, tool,
  folder, exact command) before it runs, in the card's row.
- The device buttons (this Mac and connected servers) when there are two
  or more devices; interrupted installs with Finish It… and Undo It… at
  the top, since they need the user's attention.
- New Environment… and its choices (R from CRAN, Homebrew or conda;
  Python with mamba, conda or uv; Install Miniforge… when there is
  neither).
- The first-run set-up of Sandhill's own R and Python.

## Settled rules this changes

In `docs/decisions/window.md`, dated when approved:
- "Getting Ready shows the choice at its top": it stays at the top, as
  one line with Change….
- "Getting Ready lists the tools found": in Advanced.
- "R and Python ... shows the choice above, the tools and Install
  Without Asking, one card per environment ..., and What Sandhill
  Installed": the tools move into Advanced (Install Without Asking is
  already there), and What Sandhill Installed is closed with a count.
- A card's opened view: "Ready for" first, Add Packages opens the
  search, Undo Last Change moves into More, folders into Details.

## How it is built

All in `app/`, in the files that draw the page today:
- `app/src/welcome/start_screen/quick_tools.rs`: the page's order; the
  where-from line; What Sandhill installed closed with its count; the
  Explore R's package groups become "Ready for" rows.
- `app/src/welcome/start_screen/quick_tools/cards.rs`: two-line cards with
  a fix button; the opened card's "Ready for", actions, More (with Undo)
  and Details; the search shown only for Add Packages.
- `app/src/welcome/start_screen/quick_tools/environment.rs`: the
  where-from choice opened from Change….
- `app/src/welcome/start_screen/quick_tools/advanced.rs`: install tools
  and the where-from choice join Advanced.
- One small read-only addition outside `app/` (found while building,
  2026-11-22): the daemon already reads each environment's packages to
  say which kits it has, but sent only the kits' names. `EnvCard` (in
  `crates/proto`) now also carries, per kit, its packages installed or
  missing, with version and folder when the daemon already has them, so
  "Ready for" can list them for every environment, not only Explore a
  Table's R, and Add… installs only what is missing.

## Checks

- App tests without a window:
  - a ready card has no button, and a card with a missing package, a
    package needing repair, an upgraded R or no kernel shows that fix;
  - "Ready for" joins kits and the Explore R's groups without listing
    one twice;
  - Undo is in More when there is a change to undo, and not otherwise;
  - What Sandhill installed shows its count closed.
- A build for Juanjose to look at in light and dark, at Welcome's own size.
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test` in `app/`.

## Not included

- Changing what Sandhill checks, installs or records.
- Servers' R and Python: the same page and cards, unchanged in what they
  can do.
- The install plans' own layout.

## Questions for Juanjose

1. **Where R and Python come from:** one line at the top with Change…
   (recommended), or only in Advanced.
2. **An opened card starts with:** "Ready for" (recommended), or Add
   Packages as today.
3. **Join the kits and Explore a Table's package groups** into one
   "Ready for" list (recommended), or keep them as two lists.
4. **What Sandhill installed:** one closed row with its count on the page
   (recommended), or inside Advanced.
