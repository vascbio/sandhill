# Files

Settled decisions about which files Sandhill opens and how. Moved here
unchanged from `CLAUDE.md` on 2026-11-15; where an older plan differs, this
wins.

- Notebook formats: Jupyter `.ipynb` and Quarto `.qmd`/`.Rmd`. No marimo.
- Quarto documents open as one page with results under each chunk
  (Juanjose, 2026-12-04); the plan is `docs/design/done/quarto-page-plan.md`.
  His rules for it (⌘↵ in a chunk, the text between chunks) are under
  "Notebook cells and outputs" in [Editor and kernels](editor-and-kernels.md).
  `.ipynb` keeps its cells.
- Standalone files (Juanjose, 2026-11-07): Markdown `.md`/`.markdown`/`.mdown`/
  `.mkd` has source and rendered views; Shell `.sh`/`.bash`/`.zsh` and
  recognised shell shebangs have syntax highlighting, as do JSON, YAML,
  TOML and `.gitignore` (shell-style comments) beside plain `.txt` (Juanjose,
  2026-11-13; text files up to 5,000,000 bytes). None auto-starts a
  kernel or executes on opening. CSV/TSV first offers text or import into an
  existing live R/Python session; text is limited to 5,000,000 bytes, with
  coloured columns and a pinned logical header. File reads remain daemon-only.
  That dialog (Juanjose, 2026-11-14; `docs/design/done/open-files-polish-plan.md`):
  the file's icon, name, then folder · size in KB/MB · kind; two choices,
  View as text and Import into a live session (sessions listed under it,
  Copy Code and Insert into Document as links there); one primary button
  named for the choice; above 5 MB with a live session, Import is picked.
  A plain or delimited text file's colouring is chosen from a menu beside
  Wrap (Automatic, Plain text, comma/tab-separated, JSON, YAML, TOML, Shell,
  Python, R, FASTA, FASTQ, genomics table, tree, Nextflow, WDL, BibTeX),
  remembered per file on this Mac; colour only. A `.txt` whose first lines
  (2–20) have the same number of tabs opens tab-separated.
  When the whole file was read, its last line counts even without a final
  line break. A cut-off preview leaves its partial last line out of
  detection. Detected tables get coloured columns and a pinned header
  (Juanjose, 2026-12-05).
  Bounded text reads use the established chunked `read_bytes` protocol for
  compatibility with older servers. Import choices never display internal IDs.
  Every file row shows its size after the name, including empty files.
  PDF, SVG, PNG, JPEG, GIF, WebP, BMP, TIFF and ICO open as read-only middle
  document tabs with fit/zoom and PDF pagination. Use daemon file streaming
  and the existing tunnel, PDFKit/AppKit on macOS, and inert SVG rasterization
  without external references (pictures embedded in the SVG are drawn).
  Opening previews never starts a kernel. Their toolbar reads Fit, the zoom,
  Actual Size, and a hand button that toggles dragging the page or picture
  (Juanjose, 2026-11-14). With the hand a drag in a PDF moves the page, as in a
  picture, and selects nothing; without it a drag selects its text (Juanjose,
  2027-01-01).
  A picture or a PDF in such a tab shows its file as it is now, within about
  a second or as its tab comes back, by the rule for the pictures of rendered
  Markdown (below): what shows stays until all of the new one is written, and
  when the file goes or can't be read (Juanjose, 2026-12-31).
  A picture as large as the one before it keeps its zoom and its place. One of
  another size fits the pane if that one did; else it keeps the zoom, and what
  is looked at is as far along its width and height as before. A PDF keeps its
  page, its zoom and its place, and shows its last page when it has fewer now.
  One that can't be shown says why in its tab, and what can be done, in place of
  an empty pane (Juanjose, 2027-01-01): it can't be read, it needs a password,
  it is too large (the picture's own size is said; a picture may have up to 67
  million points, so more pixels when its file says that there are more than 72
  to an inch), or it was not found. Sandhill reads each copy the way the tab
  will draw it before the tab gets it. A file that can't be read and changed
  within the last ten seconds is loading until then, since it may be being
  written; and what shows never gives way to why another one can't be shown. A
  PNG or a JPEG that is cut short shows the part that is there.
  The plot window goes on showing the plot it was opened with, and the image
  view and the Guides' image pages don't change by themselves: what is marked
  or measured there belongs to the picture it was done on.
  `.h5ad` opens a read-only AnnData summary on this Mac or a server,
  without starting a kernel or loading the expression matrix. It shows
  matrix storage and size, layers, the first 50 rows of obs and var, and
  what else the file contains. Load into Python opens the existing
  AnnData import dialog with the file already chosen (Juanjose, 2026-11-18).
  Every file type in the icon catalog has a defined way to open (Juanjose,
  2026-11-13; `docs/design/done/file-opening-plan.md`): text kinds open with
  grammar, bioinformatics (FASTA/FASTQ, tab-separated VCF/BED/GFF/SAM/PAF…,
  Newick and Nexus trees) or keyword (Nextflow, WDL, BibTeX) highlighting.
  Binary kinds without a preview ask to use the
  default app (servers: download a copy first), Microsoft Office files
  (Word, Excel, PowerPoint, with their own icons) among them. Unknown files under 5 MB that
  look like text open as plain text; text over 5 MB opens its first 5 MB
  read-only. The Files right-click menu offers "Open in Sandhill" and the
  default app for every file, Compress to .zip or .gz (.tar.gz for a
  folder) and, for files, .gz (bgzip), which tabix and samtools index; and
  Extract Here for .zip/.tar.gz/.tgz, Decompress Here for .gz/.bgz (plain or
  bgzip) (Juanjose, 2026-11-14). The daemon works beside the original, which
  stays; nothing is replaced, taken names are numbered ("results 2",
  "reads 2.fastq"); one item inside an archive comes out as itself,
  several in a folder named after it, without __MACOSX; entries reaching
  outside fail the whole extraction; links stay links; archives are
  offered extraction only. While one runs, the status bar shows its name, a
  progress bar of the input read, the percentage and Cancel, which stops it
  and leaves nothing half made (Juanjose, 2026-11-15). For compression,
  Cancel counts until the archive gets its final name. Before that point,
  discard the temporary archive and show “Stopped.” After it, keep the
  archive and show “Completed” (Juanjose, 2026-12-05).
  Rendered Markdown (files, notebook and Quarto
  text cells [Quarto text cells replaced on 2026-12-04: the Quarto page
  shows the text as typed, with its pictures under their lines
  (`editor-and-kernels.md`); `docs/design/done/quarto-page-plan.md`]) shows tables and images: project images through the daemon
  (none outside the project), `https://` images, notebook attachments. In
  Restricted Mode nothing is asked of the web: where such an image would be
  stands its description with "(Restricted Mode: trust this folder to load
  pictures from the web.)", and the project's own images and the attachments
  still show (Juanjose, 2026-12-25). A picture has its own size, up to the
  text's width, also among words; pictures with nothing, a space or one line
  break between them stand side by side where they fit (Juanjose, 2026-12-30,
  Q1717: as on GitHub. Before, only pictures that touched had their own size,
  one under another; the others were as small as the text). A picture of the
  project has its room before it comes, so that nothing below it moves (a PNG,
  JPEG or GIF; the size of another kind is known only once the file is there);
  one that isn't there or can't be read is its name (Juanjose, 2026-12-31).
  One drawn again shows as it is now in every text cell, page and tab that
  has it, within about a second, or as its tab comes back (Juanjose,
  2026-12-31; before, only once the project was opened anew). Only the files
  of the pictures in view are looked at, once a second. What was drawn stays
  until all of the new one is written: a PNG or an SVG tells that itself,
  another kind of file has to be the same for a second. It stays too when the
  file goes or gets another name, until there is one under the old name again.
  When the new one has another size, the cell that is typed in stays where it
  is, or, when none is in view, the line at the top of what is read. (Not
  where the view's top edge cuts a paragraph that has words around its
  picture.) A link to a heading of the same text
  (`[…](#qc-results)`) goes there with a plain click, as this text isn't
  edited; in a notebook also to a heading of another text cell (Juanjose,
  2026-12-25). A heading's id is the one it has on a Quarto page: one written
  after it (`{#sec-qc}`), else the one Pandoc gives it. A link to a website
  (`http://`, `https://`) opens in the Mac's browser with a plain click, in
  Restricted Mode too, as the click is the user's own and nothing loads by
  itself (Juanjose, 2026-12-25); an e-mail address (`mailto:`) opens in the
  Mac's mail program, as in Help. A link to a file of the project
  (`[methods](methods.md)`) opens it in a tab with a plain click, as a click
  on it in Files does, for a project on a server too; its path counts from
  the document's folder. One that isn't there, or is outside the project,
  says so and opens nothing (Juanjose, 2026-12-25). What follows a `#` is
  looked for only when the link names the document it stands in; another
  file opens as it does from Files. No other kind of address opens anything.
- Reload in the Viewer (Juanjose, 2026-12-31) reads a web page of the project
  again, with the pictures, styles, scripts and data it names, and the reader
  stays where they were in it. After a link was followed it reads the page
  they are at. When the file is gone the page stays as it was, and one quiet
  line over it says so. Such a line also tells that the file was written again
  just as it was read, that the page could not be loaded, or that it stopped,
  as a very large one may. No page reloads by itself. A result of R or Python
  that is a page has no file to read again: Reload leaves it as it is.
- File history (Juanjose, 2026-11-18): Files and the command palette open a
  tab with saved and opened versions on the left and a diff against the
  current file on the right. Restore is one undoable editor edit, not a
  save. Jupyter versions contain cell code and text, not outputs. Their
  diffs and copied text show numbered cell headings followed by the
  original source, not the notebook's JSON (Juanjose, 2026-11-18). Restoring
  clears outputs for cells whose code changes. History stays
  with the daemon, keyed by project and canonical path, and does not
  follow renames. The defaults are 30 days, 100 versions per file, 2 MB
  per version and 500 MB on each computer. Identical text is stored once.
  Uninstall removes history only when asked to delete backend data.
  Opening a history, looking around in it and closing it leaves the
  document as it was: its unsaved text, the caret and what is selected,
  the scrolling, folded code and undo. The document stays open behind the
  history, and no key typed over the history reaches it. Saving with the
  history in front writes the text last typed. Picking a file's tab closes
  the history and shows the file. A version restored over unsaved text is
  one step of undo, which brings that text back (Juanjose, 2026-12-23). In
  a notebook ⌘Z also gives the changed cells the results the restore cleared,
  but the result of a cell run since stays through ⌘Z and ⇧⌘Z, "edited since
  run" where the code differs, as after a change on disk (Juanjose,
  2026-12-25). Where a cell is known only by its place (a Quarto document
  shown as cells, a notebook without cell ids), a result shows only over the
  code it is of.
- Renaming a file or folder in Files takes its open tabs along: they show
  the new name, keep their place and undo, and save under it. A file or
  folder with unsaved changes in any tab, the one shown or one behind it,
  is not renamed or deleted: Files says to save or close it first
  (Juanjose, 2026-12-23). A file renamed to another kind (`.txt` to `.md`)
  opens anew.
- A file or folder renamed in Files keeps its results (Juanjose,
  2026-12-24): its runs and, for Quarto and R Markdown, the results folder
  beside it, whether it is open, closed or running, also from `.qmd` to
  `.Rmd` and back. The kernel it used last and what an agent changed in it
  go with it. A new file given the old name later has none of them. Where
  an earlier file had left results under the new name, those are kept apart
  as "name (earlier)", and Files says so when there is a folder of them.
  If the results can't go along, the file keeps its name.
- A document renamed by another program (Finder, the Terminal) gets its
  results when it is next opened, only when it is certain to be the same
  file: its number on the disk and the moment it was made are those of the
  document last read or written under the old name, nothing is there any
  more, no window has it open, and the new name has no results of its own.
  A copy, a file that another program saved by writing a new one, and one
  moved to another disk are not: their results stay with the old name
  (2026-12-24).

- Microscope files (Juanjose, 2026-12-01, questions 477, 490 and 491):
  `.czi`, `.lif`, `.nd2`, `.oir`, OME-TIFF, ImageJ hyperstacks, and
  12- or 16-bit or multi-channel TIFFs open read-only in the image view
  without a kernel. If the readers are missing, the tab offers Make
  sandhill-imaging… with its review. Plain pictures, including 8-bit colour
  TIFFs, use the regular preview. For guided imaging the inputs are linked
  on their device. Display copies are set aside when an original is present.
  On their own they can be used for counts and areas (481). If a reader
  cannot open a file, show the reason and how to export as OME-TIFF (482).

- Immunofluorescence cell outlines (Juanjose, 2026-12-01, Q507–Q508,
  replacing part of Q470 and Q474). Sandhill records removals, merges,
  splits and drawn cells in phase 2. Undo takes back the last fix. Show
  the List also takes back a chosen fix and its dependent fixes, with
  both recorded (Q522, 2026-12-01). This
  replaces drawing missed cells through QuPath in phase 3. QuPath
  GeoJSON interchange still comes in phase 3. Cell fixes, excluded
  regions and left-out fields have separate records. A confirmed
  Find Again archives the fixes and keeps regions and field exclusions.
  Paper panels use the field chosen in Report (Q517) and are written
  as TIFF, PNG and PDF.

- Immunofluorescence areas (Juanjose, 2026-12-02, Q530, building
  Q468, Q471, Q472 and Q474 from 2026-12-01). Read stitched images
  in parts and keep separate fields separate. Read native OME-TIFF tiles
  when present. Keep a one-time display pyramid when the original has
  no usable levels. QuPath GeoJSON keeps full-resolution coordinates,
  cell and nucleus outlines and object IDs. Measurement TSV or CSV
  joins by Object ID. Annotations can be measured or used as
  exclusions. Drawn cell fixes from Q507 still happen in Sandhill.
  The optional Bio-Formats runtime reads originals on the device
  after its separate review.

- Immunofluorescence files (Juanjose, 2026-12-02, Q534–Q535, Q542–Q545,
  Q547). Corrections read originals and record reference file checksums.
  Large-image display copies are prepared per channel as needed. Show
  the estimated time and size for a large untiled image before making
  its copy and store the actual time and size. Export each QuPath field
  with stable Object IDs, full-resolution cell and nucleus coordinates,
  and a CSV alongside the GeoJSON and measurement TSV. QuPath inputs
  join by image and Object ID. Olympus fluorescence VSI uses the
  optional Bio-Formats reader by window. Brightfield VSI belongs to
  the whole-slide workflow.

- RT-qPCR exports (Juanjose, 2026-12-08, `docs/design/western-qpcr-plan.md`,
  phase 0's change 2): read by Sandhill's own readers in the daemon, as
  the files really are. A Bio-Rad CFX's Quantification Cq Results with
  its Melt Curve Peak Results beside it (a replicate group's number in
  Content); Applied Biosystems and QuantStudio results (Well Position
  over Well, one plate for each sheet, the Cyrillic Cт); LightCycler Cp
  tables; RDML; plain tables, wide ones included. Text in UTF-8 or
  UTF-16, with a lone CR at line ends, and `;` with decimal commas. A
  machine's own run file (`.pcrd`, `.eds`, `.ixo`…) is set aside with how
  to export from it. "Undetermined" and its other spellings are no Cq,
  never a number. The exports still open as tables in the editor.

- Tables for statistics (Juanjose, 2026-12-08, Q1065 and Q1075,
  `docs/design/stats-graphs-plan.md`). A table pasted from Excel arrives
  as text with tabs. Its reader takes decimal commas when the whole paste
  agrees on them, a `%` after a number, thousands marks, and blanks as
  missing. What it will not guess it marks in the cell and lists in the
  notes: text among numbers ("n.d.", "<0.1", ">100"), a number Excel
  turned into a date, two numbers in one cell. Nothing becomes a number
  silently. A file dropped or imported stays where it is and is read
  again when it changes; Edit a Copy makes a table of Sandhill's own.
  Prism's own files (`.prism`, `.pzfx`, `.pzf`) are not read at first:
  Prism's terms restrict parsing them, and copying a table in Prism and
  pasting it, or exporting it as text, brings the numbers and names.
  Sandhill never writes a Prism file; the Guides' table laid out for
  Prism is a plain CSV.

- What is left out of a table (2026-12-26, after Q1844). A value that
  Leave Out… leaves out belongs to its own cell, not to its names: What
  we know keeps its line and its column in the table's file, and its
  text, beside the names, and R finds it by these. So a new name, two
  names alike or none, a paste and an undo leave it left out. When a
  paste takes its row or column away, it goes with it; the page asks
  only when it may still be there under another name, or be back: its
  number in its row, its group or its measure, or a number where there
  was none under both its names. It asks about that cell until it is
  answered, whatever the cell is called or holds by then. Which rows
  have no name of their own is kept too: their numbers are never read as
  names, or as X, when the table is opened again. R stops rather than
  count a value that isn't where the request has it. Tables kept before
  this held names alone: a record that fits one value is that one; one
  that fits none or several is never guessed, the page says that a
  result counts it, and the person leaves it out again or counts it. The
  same for rows' numbers that an older Sandhill may have taken as X. An
  older result that used other values, or was against another control
  than the one picked, says Out of date, with one line why, and is
  worked out again only when asked for.
- What is chosen for a group of a table stays that group's (2026-12-26,
  after Q1844): the control, the pairs compared, the colours and the labels
  follow a new name, a name emptied and typed again, two groups named alike
  for a moment, names swapped, a paste that moves or renames columns, and
  undo. A group is known by the cells that name it and by its numbers: a
  column pasted elsewhere is found by all it holds first, then by its name.
  A control or a pair whose group is gone from the table is never exchanged
  silently: the page says which is gone and what the others are compared
  with now, and with no pair left to compare it waits for another choice. A
  control that Sandhill found itself stays the same group too, unless a
  name says better which one it is.
- A file read as it is may have no names before its rows, or none over its
  columns (2026-12-26). R is told which of its own columns hold what; with
  none over its columns the table waits and says to Edit a Copy and name
  them, as R would take the first row of values for names.

- An Explore session saved as one file to send (Juanjose, 2026-12-10,
  Q1217 and Q1220-Q1225, `docs/design/stats-graphs-plan.md`). The session
  stays a folder; Save as One File… packs it into `NAME.sandhill-session`,
  a zip of its own plain files (the tables, the links' files included,
  What we know, the results, `steps.R` and the scripts) under Sandhill's
  own name ending, its card rewritten with no path of the sender's Mac;
  no data format of Sandhill's own. The Mac app declares the type (`dev.sandhill.session`,
  owner) and its icon, a white page with the crane and SESSION, in the
  bundle's `Info.plist`, written alike by `app/bundle-mac.sh` and
  `.github/workflows/mac-app.yml`. A double-click, a drop on any window,
  Choose a File… or the file named at launch opens a copy in Sandhill's
  own storage as a session not yet kept; the file is never changed. The
  same file opened again goes back to its copy, asking only when the copy
  changed (Go to the Copy, or Open the File Again beside it, "PSA ELISA
  2"). A file from a newer Sandhill opens what this one reads, with one
  line naming what was left out. Nothing is unpacked outside the copy, no
  link is made from a file, and only the session's own kinds of files
  are taken from one. Prism's files stay unread.
- The Files pane follows changes made outside Sandhill (agents, the
  Console, the Terminal, Finder) by checking the listed folders once a
  second while it shows, on This Mac and on servers. System change notices
  (FSEvents, inotify) were planned and not adopted: the check measured
  0.10% of one core for the app and 0.05% for the daemon at rest
  (Juanjose, 2026-12-18, Q1519; `docs/design/files-pane-notices-plan.md`).
- A script or text file keeps its line ends, byte for byte, as a Quarto
  page does (Juanjose, 2026-12-24; `crates/daemon/src/line_ends.rs`). One
  with Windows line ends, or a mixture, shows as any other; a save writes
  each line's own end again, and only new lines get one: the end most lines
  of the file have. The same holds after the file was changed on disk, an
  earlier version was restored, or an agent changed it, and for the code of
  a notebook's cell.
- An open script or text file (R, Python, shell, plain text, Markdown, CSV
  and TSV) follows changes made to it on disk (agents, a version switch,
  the Console, the Terminal, git), checked once a second through the daemon
  while it shows, on This Mac and on servers, as the Files pane is
  (Juanjose, 2026-12-19: "让已经打开的脚本在 AI 或切换版本改了文件后自动重新读取").
  With no unsaved edits it reloads by itself as one edit of the part that
  changed: the caret stays on its line, the scroll stays, and ⌘Z takes the
  change back. With unsaved edits it is not overwritten: one quiet line
  over the editor says "changed on disk", with Reload (⌘Z brings the edits
  back) and Keep Mine (the edits are unsaved against the disk's text, and the
  next save writes them over the change). A file
  gone at two checks in a row (git and editors delete and write again) says
  so the same way, with Close and Keep (kept, it is unsaved until a save
  writes it again). A save asked for over a change asks in the same line,
  Cancel then the red Save Over, and the question stays until it is
  answered: the notice of a change waits for it. Asked with a file's
  history or the Guide in front, the document comes forward (Juanjose,
  2026-12-23). A save Sandhill makes by itself (an
  agent's edit) still refuses.
- Quarto pages and notebooks (`.ipynb`) follow their files by the same rule
  and in the same words (Juanjose, 2026-12-24; until then they were left as
  they were, and said so only at saving). Each result stays with its own
  chunk or cell, "edited since run" where the code changed; an AI's chunk
  edits not saved yet (Q622) count as unsaved edits. As when a page is
  opened, a chunk is not known by its place alone: one with quite other code
  shows no result. That of the chunk that went waits for it, also after the
  page was closed: it shows again with ⌘Z or when the chunk is back (at the
  next opening, if the page was opened without it). A notebook's cells are
  taken up together: ⌘Z in a cell, before anything is typed, brings back all
  of what it was, and the next ⌘Z what was typed before; results of cells
  run since stay. A change to its outputs only counts too, as a save writes
  them. A file that is not a notebook any more (half written, a merge's
  marks) is said and not shown. The exception for Quarto cells ended
  when Juanjose removed that view (2026-12-27, Q1663).
