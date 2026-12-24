# Sandhill icons

Sandhill's 191 shared interface, file, folder, language and integration icons
use [Gruvbox Material Icons](https://github.com/navernoedenis/gruvbox-material-icons),
[Lucide](https://github.com/lucide-icons/lucide) and
[Developer Icons](https://github.com/xandemon/developer-icons), selected by
Juanjose on 2026-11-06, file icons drawn for Sandhill in Gruvbox's
document style (Juanjose, 2026-11-14; R and R Markdown redrawn and four
bioinformatics folders added on 2026-11-16; Jupyter, Quarto, Word,
PowerPoint and Snakemake drawn without their owners' logos on 2026-11-26). The look refresh (Juanjose,
2026-11-26) adds the new pane buttons, a down arrow, a gauge and a page
with lines from Lucide, and draws the title bar's three layout toggles
(each with an "on" version, its column filled; replaced on 2026-12-06,
below) and a filled stop in Lucide's style; the 2026-11-14 pane-height drawings and the old sidebar
toggles are retired, and `stop` is the filled square
(`../../look-refresh-plan.md`, step 27). This replaces Atom Material.
The title bar uses Simple Icons' Tux for Linux and Lucide's monitor on a
stand for macOS, without using Apple's logo.
The project window's Plots tab was Lucide's chart (a line on two axes),
added with Juanjose's design for the window (2026-11-28,
`../../xcode-layout-plan.md`); it went with the Plots pane (2026-12-07,
`../../done/remove-plots-pane-plan.md`). His picture's chip, box and eye stay on the
Kernels, Packages and Viewer tabs (`cpu`, `package`, `viewer`, which was
`context.show`), so what else they meant got drawings of its own from
Lucide (his answer after stage 1): Manage resources and storage is a
monitor with a cog (`resources`), R and Python building blocks
(`languages`), Codex's Read Only mode an open book (`read.only`) and the
folder chooser's hidden files a folder with a dot (`files.hidden`); the
crossed-out eye went. The title bar's buttons that show and hide columns
follow Apple's look (Juanjose, 2026-12-06), drawn for Sandhill in
Lucide's line and not copied from Apple's symbols: the left panes' a
window with a narrow sidebar on the left and three short list lines in
it (`layout.left`), the right panes' its mirror (`layout.right`), and the
Console's the same window with a panel along the bottom and a short line
of text in it (`layout.bottom`). Each is one icon whether its column is
shown or hidden; the "on" versions and the middle column's icons are
gone.
The cell map (2026-12-04, `../../done/cell-map-plan.md`) takes Lucide's scatter
chart for its button in Variables (`cellmap`) and its four corners for Fit
(`fit`), its tag for writing names on the map (`cellmap.names`), its
lasso for picking cells (`cellmap.lasso`) and its picture with an arrow down
for Save as Figure (`cellmap.figure`).
The Signal tab (2026-12-07, `../../done/genome-browser-plan.md`) takes the wave
of the bigWig file icon, drawn for Sandhill as a line in Lucide's stroke
(`signal`).
The Pipeline map tab (2026-12-09, `../../metro-map-plan.md`) takes the
drawing `tab`'s mark, two metro lines with their stations, drawn for
Sandhill in Lucide's stroke (`pipeline.map`).
Running (`step.running`, `../../static-running-mark-plan.md`) is the
circle of a done or failed step (`step.done`, `step.failed`), hollow and
drawn as six dashes in Lucide's stroke, the still mark in the done mark's
green that stands where the working spinner turned (Juanjose, 2026-12-18;
from 2026-12-13, Q1292, its left half was filled, in the busy colour).
Six dashes still read as dashes at the 7-point size of a status dot.
Sandhill's crane and macOS app icon remain separate in
[`../brand/`](../brand/README.md). Code is in SF Mono and the interface in
the system font (2026-11-18).

Open [`preview.html`](preview.html) for every current icon in light and dark themes.

| Output folder | Purpose | Count |
|---|---|---|
| `system/` | Window, toolbar, editor, run, resources, Git and agent controls | 127 |
| `bio/` | File types, including bioinformatics formats | 43 |
| `folders/` | Project, data, results, figures, notebooks, QC, FASTQ, BAM, 10x output and other folders: one quiet folder, the emblem in its family's colour | 14 |
| `agents/` | Claude Code, Codex and saved conversation history | 3 |
| `lang/` | R, Python, Nextflow and shell runtimes | 4 |

## Logos kept, and their owners' terms

Sandhill draws its own icons for Jupyter notebooks, Word, PowerPoint,
Quarto and Snakemake files (and the notebooks folder), using no part of
their owners' logos; Python, R, Git and Markdown keep their marks with the
credit their owners ask for (Juanjose, 2026-11-26, after reading each owner's
published rules). The credits are in `vendor/NOTICE.txt`, which the app
ships.
- **Python**: the PSF's trademark policy
  (https://www.python.org/psf/trademarks/) allows "freely distributable
  derived logos as icons for files and executables" that refer to the
  Python language, and says modifications that keep the shape, "but not
  necessarily the colors", are likely to be approved. A commercial use
  would need the PSF's permission (Sandhill is free and non-commercial).
- **R**: CC-BY-SA 4.0, © The R Foundation; Sandhill's adapted R artwork is
  shared under the same license.
- **Git**: by Jason Long, CC BY 3.0.
- **Markdown**: the mark by Dustin Curtis, CC0.

## Source of truth

```sh
python3 docs/design/ui/icons/build.py
```

The generator is offline and uses only Python's standard library. No npm
package, icon font or network connection is needed to rebuild the assets.

- `catalog.json`: stable Sandhill IDs, labels, categories, legacy mockup IDs,
  and file/folder association rules.
- `system-sources.json` and `content-sources.json`: the selected upstream SVG
  for each ID, including notes for generic substitutes. `backplate` controls
  the light logo backing; `recolor` maps source paint colours to replacements
  in fill/stroke attributes and inline styles.
- `vendor/`: pinned library originals and Sandhill's own drawings
  (`vendor/sandhill/`).
- `vendor/libraries.json`: repository URLs, pinned revisions and provenance.
- Generated output: the SVG folders (file and folder icons with a
  `*.light.svg` beside each), `registry.json`, `MAPPING.md`, `preview.html`,
  and the icon sprite/generated block in the UI mockup.

Each control icon's entry in `registry.json` says how it is painted:
`"paint": "stroke"` (one line width, set once on the icon's group, so the
app can write the line for each size) or `"fill"` (no line; only Tux,
marked in `system-sources.json`). The build fails on a stroked icon with a
line width on a part, or a filled icon with a line.

Change the catalog or source maps, not generated SVGs. When adding an upstream
asset, retain its original path below `vendor/<library>/`, preserve its
license comments, and update the pinned revision if necessary. The generator
requires an explicit source for every catalog ID; it never falls back to the
retired hand-drawn icon set. Raw vendor assets are excluded from the app's
embedded asset set; only normalized output SVGs and the registry are embedded.

## Rendering

- Original geometry is proportionally fitted into a 16px viewBox, including
  source files with negative viewBox origins.
- Lucide supplies 108 of the 112 interface icons, and Simple Icons supplies
  Tux. Sandhill draws the pane height controls (collapse to the title row,
  fill the column, restore the split) in the same stroke style. They use
  `currentColor` and follow
  the control's normal, hovered, selected and disabled text colours. The
  selected favourite star fills the same upstream star geometry via the
  source map's `filled` flag. No new interaction or animation is introduced.
- Gruvbox supplies 27 file and folder icons and Sandhill's drawings the other
  30. Their shapes are kept and their colour says their family (Juanjose,
  2026-11-26; `docs/design/look-refresh-plan.md`, "File and folder
  colours"): code and workflows blue, documents and notebooks lavender,
  tables green, reads and sequences amber, variants and annotations rose,
  matrices and single-cell teal, figures and images pink; settings,
  archives and everything else grey. `build.py` (`FAMILIES`) holds each
  family's colour as a designed pair for dark and light, one OKLCH chroma
  (0.10) and a lightness within 0.06 of a base; each icon's `family` is in
  `catalog.json`. An icon's main colour becomes its family's, a second
  colour a shade of it (the source map's `shades`, at most 0.08 lighter or
  darker), greys the grey. Every folder has one quiet body (`#494d54`
  dark, `#d6dbe3` light) and its emblem in the family's colour. Each file
  and folder icon has a `*.light.svg` painted from the light colours; the
  app picks it while the light theme is on (`icons::picture`). The build
  fails on an icon without a family, a colour under 4.5:1 on the side pane
  or 3:1 on any row it may sit on, two families closer than 4.5 (OKLab ×
  100) with protan, deutan or tritan vision (the grey's floor is 3.0), or
  an emblem under 3:1 on its folder. Vendored originals are untouched.
- Sandhill's drawings use Gruvbox's filled document with a folded corner,
  its palette, and a glyph cut out of the document with a mask (strokes of
  1.6 on its 24px grid): FASTA a helix, FASTQ a helix over quality bars,
  BAM/SAM/CRAM a pileup of reads, VCF a variant pinned on a sequence,
  GFF/GTF a gene model, BED bounded intervals, h5ad an annotated matrix, mtx
  a sparse matrix, HDF5/Loom a tree of groups, Parquet columns, RDS/RData a
  box, Nextflow, WDL and CWL workflows that join, chain and fan out, index
  files (BAI, FAI, TBI…) a list of entries, signal tracks (bigWig,
  wiggle) a coverage curve, phylogenetic trees a rooted tree, Excel a
  spreadsheet grid, and (2026-11-26, in place of their owners' logos)
  Jupyter notebooks two cells, Quarto documents the letter Q, Word lines of
  text, PowerPoint a slide with a small chart, and Snakemake a step taking
  an input to an output; and the shell's language mark a prompt, >_. One icon
  covers a family of extensions (`catalog.json`): PAF, PSL and BLAST use the
  alignment icon, gVCF and MAF the variant one, peaks and BEDPE the interval
  one, h5mu AnnData's, cool/mcool HDF5's, PLINK's `.bim`, `.fam`, `.pgen`,
  `.pvar` and `.psam` the variant one.
- Two rules look beyond a file's own name. A folder whose extension is in
  `resolve.folderExtensions` (`.zarr`) is one data set and shows that
  format's file icon instead of a folder. PLINK's binary genotypes are
  `.bed` files, as BED intervals are: a `.bed` with a `.bim` or `.fam` of
  the same name beside it shows the variant icon (`look::file_icon_beside`,
  in the Files pane, where the neighbours are known).
- Developer logos keep a small white rounded backplate by default so dark
  artwork stays visible on dark panes. Claude and Codex are transparent:
  Claude retains its source orange, and Codex uses blue `#2F80ED` instead of
  the upstream dark green. Runtime logos retain their source colours.
- Three generic content icons use Lucide with neutral grey ink, because
  standalone image assets cannot inherit the surrounding control's text colour.
- SVG definition IDs are namespaced to avoid gradient collisions in the mockup.
- Accessible labels and titles are retained for standalone content icons.

## Selection and substitutions

All existing icon IDs and file/folder matching rules remain unchanged.
Compressed suffixes are stripped before extension matching: `reads.fastq.gz`
still uses the FASTQ icon. Changing a folder icon does not change its behavior.

Gruvbox includes dedicated Jupyter, Quarto, Snakemake, PDF, SVG and agent
artwork (the last for CLAUDE.md and AGENTS.md). Formats Gruvbox has no
artwork for are drawn for Sandhill; only unknown files keep the generic
document. A project's own icon is the project folder unless one is chosen.

Word (`doc`, `docx`, `docm`, `dot`, `dotx`) and PowerPoint (`ppt`, `pptx`,
`pptm`, `pps`, `ppsx`, `potx`) use Gruvbox's dedicated drawings. Excel
(`xls`, `xlsx`, `xlsm`, `xlsb`, `xltx`) uses Sandhill's green spreadsheet
document, not Microsoft's logo; Gruvbox's table drawing stays with CSV/TSV.
All these Office files open only with the default app, not in Sandhill.

Developer Icons supplies the R, Python, Claude and OpenAI integration
and runtime logos; OpenAI's logo identifies Codex. The shell's language
mark is Sandhill's own drawing, a prompt (>_) in its document style in the
code family's blue, in place of Bash's logo (Juanjose, 2026-11-26); it has a
`*.light.svg` like the file icons. Agent marks are drawn without a
background (Juanjose). The one-colour Codex mark takes the text colour.
Lucide supplies generic symbols for saved conversation history and Nextflow.
Every choice is listed in [`MAPPING.md`](MAPPING.md).

## Licenses and attribution

Gruvbox and Developer Icons are MIT-licensed. Lucide uses ISC and includes
MIT terms for Feather-derived icons. Their artwork retains those licenses,
not Sandhill's GPL license; Sandhill's own drawings are GPL-3.0-or-later.
Original SVG license comments and upstream
acknowledgements are kept:

- [`vendor/gruvbox/LICENSE`](vendor/gruvbox/LICENSE)
- [`vendor/lucide/LICENSE`](vendor/lucide/LICENSE)
- [`vendor/developer/LICENSE`](vendor/developer/LICENSE)
- [`vendor/simple-icons/LICENSE`](vendor/simple-icons/LICENSE) and
  [`vendor/simple-icons/NOTICE.txt`](vendor/simple-icons/NOTICE.txt)
- [`vendor/NOTICE.txt`](vendor/NOTICE.txt)

The Mac packaging workflow includes these notices in
`Contents/Resources/licenses/icons/`. Logos may be trademarks; the upstream
licenses do not grant trademark rights or imply the vendors endorse Sandhill.
The crane and app icon are Sandhill's own and are not replaced.
