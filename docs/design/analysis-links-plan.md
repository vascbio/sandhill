# Start an Analysis links to your files instead of copying them

Juanjose, 2026-11-22. Status: approved by Juanjose (2026-11-22) with every
recommended answer: every input is linked, kept Explore a Table sessions
link their tables too, and a missing original gets Locate….

## Why

Juanjose, 2026-11-22: Start an Analysis copies the raw data into the analysis
folder. With big data, two copies of the same files would make people
unhappy.

Today `create` in `crates/daemon/src/quick/guided.rs` copies the count
table and the sample sheet into `data/`, and each Cell Ranger matrix into
`data/<sample>/` (`cell_ranger.rs`, `copy_to`), then records each input's
file, where it came from and its SHA-256 in `.sandhill/analysis.json`.

What the copies cost today (measured on this Mac, 2026-11-22): on the
Mac's own disk a copy is an APFS clone and takes no extra space at first,
though Finder still shows two full-size files. A copy to another disk
(raw data on an external drive) and every copy on a server takes the full
size again.

## What changes

**`data/` holds links, not copies.** Each input gets the same name in
`data/` as today, but as a link to the original file or folder (a
symbolic link, which macOS and Linux both have). Explore a Table already
works this way while a session is open (`docs/decisions/devices.md`).
- Bulk: `data/<count table>` and `data/<sample sheet>` link to the files
  chosen.
- Single-cell: `data/<sample>/filtered_feature_bc_matrix` links to the
  Cell Ranger matrix folder, or `data/<sample>/filtered_feature_bc_matrix.h5`
  to the `.h5` file. Raw matrices are still refused.

Nothing else changes for the steps: R reads `data/...` through the links,
so the templates, the Guide, Variables and the report stay as they are.
The record keeps each input's SHA-256, read through the link, so Sandhill
can tell when an original was changed.

**Words in Start an Analysis:** "Sandhill makes a folder for the
analysis, with links to your files in data/ (your files stay where they
are and aren't copied), the results in results/ and the report."

**In "Your samples"** a line says where the files are: "Your files stay
where they are: data/ links to them. Moving or deleting them stops this
analysis."

**When an original is moved, renamed or deleted,** the Guide says which
one and where it was, for example: "The count table isn't at
/Users/me/raw/counts.csv any more." with **Locate…**, which asks for
the file (or folder) where it is now and points the link there. Locate…
takes only the same data: if the SHA-256 differs, it says "This isn't the
same file the analysis started with." and leaves the link as it was.

**Deleting the analysis** (Delete Folder…) moves only the links to the
Trash; the original files stay.

**Analyses made before this** keep their copies and work as now.

**Small files Sandhill makes itself** (a GMT file chosen for Pathways,
which the report needs) are still kept in `data/` as now; they aren't raw
data.

## Questions for Juanjose

1. Link everything, or copy small files?
   - **Recommended:** link every input, one rule for all.
   - Or copy files under 50 MB (a sample sheet, most count tables), so
     the folder can be sent to someone with them, and link the rest.
2. Explore a Table: when a session is kept as a folder, its tables are
   copied into it today.
   - **Recommended:** link them too, the same rule as Start an Analysis.
   - Or keep copying there; only Start an Analysis changes.
3. When an original goes missing:
   - **Recommended:** the message with Locate…, taking only the same file.
   - Or only the message; the user puts the file back themselves.

## How it is built

- `crates/daemon/src/quick/guided.rs` (`create`) and
  `crates/daemon/src/quick/cell_ranger.rs` (`copy_to` becomes a link):
  links instead of copies; the SHA-256 is read through the link.
- A new daemon call to point an input's link somewhere else after
  checking its SHA-256 (`crates/proto`, `crates/daemon/src/quick/guided.rs`),
  used by Locate….
- `crates/daemon/src/quick/folder.rs` (`keep`, `mirror`), if question 2 is
  yes.
- The app: the Start an Analysis text
  (`app/src/welcome/start_screen/start_analysis.rs`), the line in "Your
  samples" and the missing-file message with Locate… (`app/src/quick/`,
  `app/src/view/quick/`).
- Docs: `docs/decisions/window.md` (it says Start an Analysis copies the
  filtered matrix into `data/<sample>/`), `docs/decisions/devices.md` if
  question 2 is yes, and `docs/design/guided-analysis-plan.md`.

## Checks

- Daemon tests: a bulk and a single-cell analysis are made with links
  whose targets are the chosen files, the record's SHA-256 matches, a
  moved original is reported, and Locate… accepts the same file and
  refuses a different one. The existing guided tests that run real R
  read the data through the links.
- Workspace and app checks as in `AGENTS.md`.
