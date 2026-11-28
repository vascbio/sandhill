# Single-cell FASTQ screens and wording for Juanjose

The screens use the existing bulk FASTQ pages, controls and spacing. The
letters in square brackets stand for values from the current library, device
or reference. Existing button labels are included where they take on a new
single-cell action.

## 1. Start an Analysis

- **What did you sequence?** — “Cells and their genes, starting from Cell
  Ranger output or FASTQ files.”
- **What do you start from?** — “Cell Ranger output (one folder per sample)”
  with “Choose a filtered gene expression matrix for each sample.” The
  second choice is “FASTQ files (reads from the sequencer)” with “Choose the
  paired reads from a 10x Chromium 3′ library.”
- **Work in R or Python?** — “Count the reads, then use Seurat and scop.
  Eleven steps, saving .rds files.” Adds “Ready.” when R is ready.
  “Count the reads, then use OmicVerse. Twelve steps, saving .h5ad files.”
- **Your reads** — “Choose the folder holding read 1 and read 2 for each
  library. A sample sheet can supply the files or name the conditions.”
  “Looking for paired FASTQ files in [folder] and up to four folders down…”
  “No complete read pairs found in [folder]. Each library needs read 1
  and read 2.” “[N] libraries, paired reads, [size], in [folder].”
- **Name and place** uses the existing FASTQ page, including the device.

## 2. Your reads

- “Check that each library has read 1 and read 2. Sandhill joins lanes and
  runs with the same library name.”
- “Each library has paired reads.”
- “Library,” “Runs and lanes,” “[N] runs · [N] lanes,” “Kit,”
  “Find from reads,” and “[kit] · [N]% valid.”
- The menu adds “Split Runs” and “Change Kit…”. The kit menu offers
  “Find the Kit from the Reads,” “10x 3′ v2,” “10x 3′ v3 / v3.1,” and
  “10x 3′ v4.”
- “A single-cell library needs matching R1 and R2 files.” Index reads and
  files without a mate keep the existing set-aside wording. A library
  left out during the quick check appears in “Set aside” with the same
  reason shown in Count the reads.
- Directly choosing files on a server asks “Choose Read 1,” then
  “Choose Read 2.”

## 3. Setup review

- “Count [N] libraries on [device]” with the existing setup ending when
  something needs to be downloaded or built.
- “[Memory] of memory. Counting single-cell reads needs at least 16 GB.”
  “Building the single-cell index needs at least 24 GB.” The disk row
  can show “Analysis and mapping files,” “Single-cell read-counting tools,”
  and “Single-cell index and GENCODE reference.”
- “Add simpleaf to sandhill-rnaseq for single-cell reads. About [size] once
  installed.” or “Single-cell add-on ready · [package versions].”
- “[Reference] · Genome and annotation from GENCODE, [size] to download.”
  “The single-cell index includes exons and introns. It is built once on
  this device in [time].”
- “10x barcode lists,” “[kit] · [list] · Ready · [size]” and
  “[kit] · [list] · Download · [size].”
- The existing lines show total download, free space and time. The
  refusal offers “Use a Server…,” “Free Up Space,” or
  “Choose Another Folder…” using the device or disk results.
- A memory refusal says “[Device] has [memory] of memory; building the
  single-cell index needs 24 GB.” With an existing index it says “[Device]
  has [memory] of memory; counting [organism] reads needs 16 GB.”
- The review can also say “Choose human or mouse for counting single-cell
  reads,” “Single-cell reads use the exon and intron index,” or “Enter
  between 1 and 100,000 cells loaded.”

## 4. Count the reads

- “Simpleaf counts molecules from exons and introns. Sandhill finds the kit
  from the reads and calls cells using the same two steps as Cell Ranger.”
- “Each library gives you its filtered cell counts and a raw matrix with
  all counted droplets.”
- **Change…** adds “Cells loaded,” “Leave blank to start from 3,000 cells
  per library,” “Keep the mapping files,” and “Allow up to [size] for
  mapping files from all libraries.”
- “Enter a whole number between 1 and 100,000 for Cells loaded.”
- “Setting up the single-cell add-on,” “Building the single-cell index
  (once on [device]) · [time] so far,” and “Getting the barcode list for
  [kit] · [received] of [total].”
- “Checking the reads,” “Checking up to 100,000 read pairs from [library],”
  and “[library] · [kit or Kit unclear] · Read 1 is [N] letters · [N]%
  valid barcodes.”
- “Library [N] of [N] · [counting or finding cells] · [time] so far,”
  plus “about [time] left” after the first library. The table adds
  “Library,” “Finding cells,” “Cells,” and “Median genes per cell.”
- “Making Read quality,” “[N] of [N] libraries counted · [N] cells,”
  “Stopped. [N] of [N] libraries are done,” and
  “Stop counting? Finished libraries are kept.”
- “Clean Up…,” “Clean up [size] of unfinished mapping files?,”
  “Cancel,” and “Clean Up.” Failed libraries can offer “Leave Out” and
  “Continue Counting.” Failed setup can offer “Try Again.”

## 5. Read quality

- “Read quality checks each library and how its cells were found. The
  Quality check looks at the individual cells.”
- “Read quality shows the library measurements and the barcode rank plots.”
- “[N] libraries ([kits]), [N] cells in all. [Range] genes per cell and
  [range]% valid barcodes across libraries.”
- “Libraries,” “Cells found,” “Library,” “Kit,” “Read pairs,”
  “Valid barcodes,” “Placed on genes,” “Cells,” “Mean reads per cell,”
  “Median genes per cell,” “Median molecules per cell,” “Reads in cells,”
  and “Sequencing saturation.”
- “Cells found per library,” “Median genes per cell,” “Barcode rank for
  [library],” “Barcode rank,” “Molecules per barcode,” “Cells found,”
  and “Other droplets.”
- “Only [N]% of [library]’s barcodes match the kit’s list.” “Only [N]%
  of [library]’s placed reads are in cells.” “Sandhill found [N] cells
  in [library]. Check the library and its barcode rank plot.”
  “Cells and empty droplets don’t separate clearly in [library]. Look
  at its barcode rank plot.” The existing “Leave Out a Sample…” action
  sits beside the warning.
- **What to look at** — “a steep drop in the barcode rank plot, over 75%
  valid barcodes and at least 70% of placed reads in cells. Around 20,000
  read pairs per cell is a common starting depth. Median genes per cell
  depends on the tissue. High saturation means more sequencing may find
  few new molecules.”

## 6. The kit question and quick-check problems

- “Check these libraries.” Then the measured read length and valid barcode
  share shown above.
- “Only [N]% of [library]’s barcodes are on a 10x list. Is this a 10x
  Chromium library?” or “More than one 10x kit fits [library]’s reads.”
  “Choose the kit from the sequencing facility’s sample sheet.” The three
  kit buttons and “Leave Out” appear.
- “[Library]’s barcodes are in the file named R2.” “Swap read 1 and read 2
  for this library.” “Swap the Files” and “Leave Out.”
- “[Library]’s read [mate] has [length] letters. Counting needs at least
  [length].” “[Library] contains a read shorter than its kit needs.”
  “Ask the sequencing facility for the full reads.”
- “[Library] has cell barcodes, but only [N]% of its reads match genes.”
  “Check the organism and whether this is a gene expression library.”
  “Go On” and “Leave Out.”
- “[Library]’s reads match genes in the direction used by 10x 5′
  libraries.” “Check the kit with the sequencing facility.”
- “[Library] uses [kit]. This analysis has libraries from more than one
  kit.” “Continue to count each library with its own kit.”
- “Couldn’t get the [kit] barcode list.” “Try the download again.”
  “The [kit] barcode list has changed since the review.”
- “The tools have changed. Review the setup again.” “Couldn’t set up
  simpleaf for counting reads.”
- “No cells were found in [library].” “Sandhill found [N] cells in
  [library]. The Guide opens libraries of up to 100,000 cells.”
- “Install the read-counting tools to draw the barcode rank plots.”
  “R stopped while drawing the read quality figures. Open the job log for
  details.”

## 7–8. Guide rail and Your samples

- R has eleven steps and Python twelve. “Your reads,” “Count the reads”
  and “Read quality” come first. The header shows “[organism], [release]
  · [N] libraries.” The rail adds “count molecules and find cells” and
  “how the cells were found.” During a run it uses the live library lines.
- “You can name conditions now. Cell and gene numbers appear after
  counting.”
- **Quality check** — “This step checks each cell. Read quality checks how
  the reads were counted and the cells found.”

## 9–10. R and Python, and Sandhill’s Files

- “Single-cell add-on,” “Adds simpleaf to sandhill-rnaseq for single-cell
  FASTQ files,” “Add…,” “Add simpleaf and its dependencies to
  sandhill-rnaseq,” and “Add.”
- “Simpleaf counts molecules from paired reads. Sandhill finds the cells.”
  “Ready for counting single-cell reads” and “Counting single-cell reads
  (simpleaf [version]).” The existing package list gives the pins and
  the sizes line adds “About [size] installed.”
- “Add simpleaf to count single-cell reads,” “Setting up the single-cell
  add-on,” “Adding the single-cell tools,” and “The single-cell add-on is
  ready.” The repair review says “Repair the single-cell add-on for
  sandhill-rnaseq” and uses “Repair.”
- “Single-cell index (exons and introns), piscem [version],” then the
  existing date, uses, free size and Remove wording.
- “[Kit] barcode list,” “Checksum verified,” “Checksum needs checking,”
  and “A count is using the barcode lists. Remove it once counting ends.”
  “Remove the [kit] barcode list?” “[Size] on [device]. Sandhill downloads
  it again when a library needs it.”

## 11–13. Recent, report and Start Again

- Recent shows “Counting: library [N] of [N],” “Check the reads,”
  “Cells ready · [N] samples · [N] cells,” “Stopped: no space left,”
  or “Stopped · [N] of [N] libraries counted.” The completion notice
  uses “[Analysis]: cells ready, [N] samples, [N] cells.”
- **Methods** — “Single-cell reads were counted with [tools and
  versions] using [organism] GENCODE release [release] ([genome]).
  The annotation was restricted to the primary assembly and to the
  protein-coding, long noncoding and immune gene types used by 10x.
  Readthrough transcripts and duplicate human chrY pseudoautosomal gene
  models were excluded. Counts from exons, introns and ambiguous regions
  were added as whole molecules. Sandhill called cells with ordmag
  followed by EmptyDrops_CR when enough background barcodes were present.
  Raw droplet matrices were retained alongside filtered matrices.”
- Per library — “[Library] used [kit] and barcode list [list]. Sandhill
  found [N] cells from [N] read pairs.” An exclusion adds “[Library] was
  left out ([reason]).” The report links to simpleaf and alevin-fry,
  and EmptyDrops.
- **Start Again in R… / Python…** — “Sandhill makes a new analysis,
  [name], and copies the counted cells and raw droplet matrices. The new
  Guide starts at Your samples.” It can ask “Finish counting at least
  one library before starting again.” If a count has been moved, it says
  “A counted library folder has moved.”

## Phase 2 wording for approval

- **Start an Analysis:** “Choose the paired reads from a 10x Chromium 3′
  or 5′ gene expression library.”
- **Your reads:** “Sample” column and “Sample Name…” in the library menu.
  The field is labelled “Sample name for [library].” The help adds
  “Give libraries from the same sample the same sample name. Sandhill
  counts each library separately, then joins their cells.”
- **Kits and Storage:** “10x 5′ v1 / v2” and “10x 5′ v3.” The shared
  737K barcode list is labelled “10x 3′ v2 and 5′ v1 / v2.”
- **Mac setup review:** “Counting single-cell reads needs at least 8 GB.”
  “Building the single-cell index needs at least 16 GB.” The same limits
  appear with the device's memory if it cannot start.
- **Checking the reads:** “Change Organism…” and “Change Files…”. “[Library]
  carries cell barcodes, but almost none of its reads match genes. It looks
  like an antibody, hashtag, or other feature library.”
- **Read quality:** The summary adds “[Range] cells per library” when
  there is more than one counted library. If the step fails, “Read quality
  could not be made. The cell counts are ready.” “Continue counting to try
  Read quality again.”
- **Count the reads:** “No library finished counting.” “Check the library
  with the sequencing facility, or leave it out.” “Simpleaf ran out of
  memory while building the single-cell index.” The tools repair button
  says “R and Python.” The completion notice shows the number of samples
  after joining and reports progress and partial counts by library.
- **Methods:** “Libraries assigned to [sample] were counted separately,
  then joined with a different barcode suffix for each library.”
- **Start Again:** “A joined sample has an incomplete library list.”
