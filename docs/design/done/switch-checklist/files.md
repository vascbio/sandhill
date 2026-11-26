# Switch checklist: files

Every screen and action named in `docs/decisions/files.md`, and every kind
of file it names, checked in Sandhill Next (`app-next/`) before the switch
(`docs/design/done/nsh-rewrite-plan.md`, "Checks"). Checked on 2026-11-25 by
Agent K2 with the check aid (`SANDHILL_NEXT_CHECKS`) in a test home of its
own with a test daemon, on a test project holding one file of each kind
(notebooks, Quarto, R Markdown, the four Markdown endings, shell scripts
and a shebang file, JSON, YAML, TOML, `.gitignore`, text, CSV, TSV, a
tab-separated `.txt`, a 17 MB CSV, an 8 MB log, FASTA, FASTQ, VCF, BED,
GFF, SAM, PAF, Newick, Nexus, Nextflow, WDL, BibTeX, PDF, SVG, PNG, JPEG,
GIF, WebP, BMP, TIFF, ICO, Word, Excel, PowerPoint, `.h5ad`, `.zip`,
`.tar.gz`, `.gz`, an unknown text file and an unknown binary one).

- ✅ works as the decision says.
- ⚠️ works, but differs (how is said).
- ❌ missing or broken.
- ⏸ only Juanjose can check it (what to do is said).

Pictures: `~/.local/share/ghostex/i/k2-switch-*.png`.

## Opening files

- ✅ **Notebook formats: Jupyter `.ipynb`, Quarto `.qmd` and `.Rmd`; no
  marimo.** Picture `notebook-run`.
- ✅ **Markdown (`.md`, `.markdown`, `.mdown`, `.mkd`) has source and
  rendered views (2026-11-07).**
- ✅ **Shell (`.sh`, `.bash`, `.zsh`, shell shebangs), JSON, YAML, TOML and
  `.gitignore` are highlighted; plain `.txt`; text up to 5,000,000 bytes
  (2026-11-13).** Picture `script`.
- ✅ **Nothing starts a kernel or runs on opening.** After opening every
  kind, the Console still read "Choose Kernel".
- ✅ **CSV and TSV first ask: View as text, or Import into a live session
  (2026-11-14).** The file's icon, name, then folder (for files in a
  subfolder, as today), size and kind; one primary button named for the
  choice ("Open Text"); above 5 MB with a live session, Import is picked.
  Picture `csv-dialog`.
- ✅ **Under Import: the sessions, then Copy Code and Insert into Document
  as links.** Fixed (second run): Insert into Document puts the import
  code on lines of its own at the caret of the shown script or the
  notebook's current code cell, in the CSV question and the import card,
  dimmed where there is none (checked into `script.R`).
- ✅ **CSV and TSV as text: coloured columns and a pinned header row.**
  Columns coloured, the header bold; fixed (second run): once the text
  scrolls down the header row stays over it, following the sideways
  scroll and clipped to the text's side of the line numbers. Pictures
  `csv-pinned-header`, `csv-pinned-sideways`.
- ✅ **A colouring menu beside Wrap (Automatic, Plain text, comma and
  tab-separated, JSON, YAML, TOML, Shell, Python, R, FASTA, FASTQ, genomics
  table, tree, Nextflow, WDL, BibTeX), remembered per file on this Mac;
  colour only (2026-11-14).** Fixed (it was missing): the menu, the saved
  choice per file, and a file coloured as R or Python gets no Run line or
  ⌘↵. Pictures `colouring-tsv`, `colouring-python`.
- ✅ **A `.txt` whose first lines (2–20) share their tab count opens
  tab-separated.** Picture `tsv-columns`.
- ✅ **File reads are the daemon's; bounded reads use the chunked
  `read_bytes` protocol.** The 17 MB CSV showed its first 5 MB, read-only.
- ✅ **Import choices never show internal IDs.**
- ✅ **Every file row shows its size after the name, empty files too
  ("0 B").** Fixed: a file row's size didn't change after a save.
- ✅ **PDF, SVG, PNG, JPEG, GIF, WebP, BMP, TIFF and ICO open as read-only
  previews with fit, zoom and PDF pages; SVG drawn without outside
  references (2026-11-14).** Toolbar: pages, −, Fit, the zoom, Actual
  Size, +, the hand. Pictures `pdf-preview`, `svg-preview`.
- ✅ **`.h5ad` opens a read-only AnnData summary without a kernel: matrix
  storage and size, layers, the first 50 rows of obs and var, what else is
  inside; Load into Python opens the AnnData import with the file chosen
  (2026-11-18).** Fixed (it offered the default app instead). Pictures
  `h5ad-summary`, `h5ad-load-into-python`.
- ✅ **Every file type in the icon catalog has a way to open: grammar,
  bioinformatics or keyword highlighting (2026-11-13).** Fixed: FASTA,
  FASTQ, genomics tables (VCF, BED, GFF, SAM, PAF…), trees, Nextflow, WDL
  and BibTeX were plain; today's colouring is ported. Pictures `fasta`,
  `vcf`, `nextflow`.
- ✅ **Binary kinds without a preview ask to use the default app (servers:
  download a copy first); Word, Excel and PowerPoint have their own
  icons.** Fixed for servers: the question opened the server's path on this
  Mac; it now downloads a copy first and says so.
- ✅ **Unknown files under 5 MB that look like text open as plain text;
  text over 5 MB opens its first 5 MB read-only.** Known text kinds over
  5 MB show their first 5 MB (the 17 MB CSV). An unknown kind over 5 MB
  is offered to the default app, as today. `.log` is now a known text
  kind (Juanjose, 2026-11-25): the 8 MB log shows its first 5 MB.

## The Files pane's menu, compressing and extracting

- ✅ **"Open in Sandhill" and the default app; Compress to .zip or .gz
  (.tar.gz for a folder) and .gz (bgzip) for files; Extract Here for
  .zip/.tar.gz/.tgz; Decompress Here for .gz/.bgz (2026-11-14).** As
  today, "Open in Sandhill" isn't offered for binary kinds.
- ✅ **The daemon works beside the original; taken names are numbered; one
  item comes out as itself, several in a folder named after the archive.**
  Decompressing `plain.txt.gz` beside `plain.txt` made `plain 2.txt`;
  `bundle.zip` came out as `bundle/`.
- ✅ **While one runs: its name, a progress bar, the percentage and Cancel
  (2026-11-15).** A card at the bottom right, as today. Picture
  `compressing`.
- ✅ **Cancel stops it and leaves nothing half made.** A 2 GB folder's
  Compress to .zip, cancelled at 0%, left no `.zip` beside it.

## Rendered Markdown

- ✅ **Rendered Markdown (files, notebook and Quarto text cells) shows
  tables and images: project images through the daemon (none outside the
  project), `https://` images, notebook attachments.** Fixed: project
  images and attachments didn't show (picture `markdown-before-fix`); now
  they come through the daemon as previews do, so servers work too, and an
  image outside the project shows its name and why. Pictures
  `markdown-pictures`, `notebook-picture`.
- ⚠️ **A Quarto file's YAML header (seen while checking).** It renders as
  a rule and a heading ("title: …"), as in today's app. Not a port gap;
  worth a decision later.

## File history

- ✅ **Files and the menus open a tab with versions on the left and a diff
  on the right (2026-11-18).** Picture `file-history`. Sandhill Next has no
  command palette yet: it opens from the Files pane's menu and File → File
  History… (the palette is a screen of its own, for Agent K1's window
  list).
- ✅ **Jupyter versions show numbered cell headings and their code, not the
  JSON; restoring clears outputs of cells whose code changes.**
- ✅ **Restore is one undoable editor edit, not a save.** Scripts and text
  take it as one editor edit. Fixed for notebooks (second run): ⌘Z takes
  a restored version back (outputs and unsaved state as they were) while
  nothing was typed since, ⇧⌘Z does it again. Picture
  `restore-undo-redo`.
- ✅ **History stays with the daemon, keyed by project and path, with its
  limits; uninstall removes it only when asked.** The daemon's, unchanged
  by the new app.

## Several open files (second run)

- ✅ **Several open files per project, as today's app (the coordinator's
  ask, 2026-11-25; window.md's subject).** Each open file has a title bar
  tab (the shown one's close after its name, others' over their icon;
  one icon per kind in the other projects), and its Files pane row an
  open ring (the shown one's kernel dot) and unsaved dot. Switching keeps
  a file's unsaved edits, kernel and outputs, and the Console moves to
  the shown tab's kernel (checked with two notebooks); a parked
  notebook's running cell goes on showing its output. Closing a file whose kernel or AI
  conversations run shows today's close card ("Close x?", a tick to shut
  the kernel down and one per conversation, Cancel, Don't Save, Save and
  Close or Close; what was ticked stops only once the file has closed).
  Closing a project, quitting and maintenance save every open file. Checked in the app and in the screen tests. Pictures
  `file-tabs`, `close-card`, `tab-background-run`.

## Fixed while checking

All in `app-next/`, each its own commit on this branch:

- Wrap and the colouring menu (`src/viewers.rs`, `src/settings.rs`,
  `src/workbench.rs`).
- Bioinformatics and keyword colouring, and CSV/TSV columns
  (`src/editor/bio_text.rs`, `src/editor/colour.rs`, `src/editor/mod.rs`).
- Pictures in rendered Markdown (`src/md_images.rs`, `src/viewers.rs`,
  `src/cells.rs`).
- The `.h5ad` summary (`src/h5ad.rs`, `src/workbench.rs`, `src/cells.rs`).
- A server's files go through a downloaded copy before the default app
  (`src/workbench.rs`, `src/viewers.rs`).
- File rows' sizes follow saves (`src/tree.rs`).
