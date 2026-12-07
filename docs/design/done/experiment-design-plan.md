# Experiment design: a first step before sequencing

Plan for a new first step, **Experiment design**, in the Bulk RNA-seq and
Bulk ATAC-seq Guides (both in R). It is used before any data exists: it
asks a few questions about the samples and what the person wants to find,
then suggests how to prepare the samples and what to ask the sequencing
facility for, each suggestion with its reason and its source. Written on
2026-12-06; Juanjose answered Q840–Q845 on 2026-12-07 (below) and
approved the plan (question 845), with phase 1, Bulk RNA-seq, to be built
first. Its settled decisions (section 9) were written into
`docs/decisions/` that day. Phase 1 was built the same day; Juanjose's
answers on it (Q859–Q861) are below. Juanjose tried phase 1 in the app
(Q878) and chose to build phases 2 and 3 in one go (Q882); both were
built on 2026-12-07, and the plan moved to `docs/design/done/`.

Drawings, light and dark:
[`ui/experiment-design/experiment-design-page.html`](../ui/experiment-design/experiment-design-page.html).
The page still shows every choice as it was asked; where it differs from
this plan, this plan wins.

## What Juanjose asked (2026-12-06)

> 分析向导里面能否从实验设计开始？比如RNAseq里根据是细胞还是组织，有没有血液污染的问题，
> 种属是什么，是常规分析还是看低表达基因，是看mrna还是microRNA等等问题，
> 来为用户推荐测序前样品的准备以及基本测序参数

Can the analysis Guides start from experiment design? For example in
RNA-seq, depending on whether the samples are cells or tissue, whether
blood contamination is a problem, which species, routine analysis or
low-expressed genes, mRNA or microRNA and so on, recommend how to prepare
samples before sequencing and the basic sequencing settings.

Offered a plan, he chose to have it written now (question 837).

## Juanjose's answers (2026-12-07)

- **Q840:** a plan starts from a new first choice, **An experiment I'm
  planning**, on Start an Analysis's first page, "What do you have?".
- **Q841:** all the questions on one page, with the suggestions below
  them.
- **Q842:** samples per group: the rule, and Work It Out.
- **Q843:** the facility sheet as a PDF, made with Quarto 1.4 or later,
  and as plain text.
- **Q844:** analyses made from FASTQ files or a count table get
  Experiment design as a skipped first step that can be filled in later.
- **Q845:** the plan is approved; phase 1, Bulk RNA-seq, is built first.

## Juanjose's answers on phase 1 as built (2026-12-07)

Phase 1 was built on 2026-12-07. On its result page Juanjose answered:

- **Q859:** the nine choices made while building stay as built:
  1. The DV200 bands (over 55%, 30 to 55%, under 30%) are Illumina's
     [S13].
  2. An analysis made from a GEO study's count table gets the skipped
     step too, like one from the person's own count table.
  3. "What will you sequence?" offers Bulk RNA-seq only, with a line
     saying Bulk ATAC-seq comes later.
  4. The pills start unanswered, and the suggestions appear once every
     question is answered.
  5. An analysis made from data, filled in later, is done only once its
     sheet is made, as a plan is.
  6. A group's name is renamed in place and its samples set with − and
     +; the names for the tubes are Sandhill's, not edited.
  7. A plan for another organism ("Your own files") brings its reads in
     as Human, with a line saying the own files are chosen in Your reads.
  8. Use a Count Table Instead… is on This Mac only.
  9. "From your plan" sits above Your reads' title.
- **Q860:** two additions:
  1. **Batches:** beside In batches, "Batches − N +", not set at first.
     Once set, Sandhill fills in the Batch column of `samples.csv`, the
     sheet and `design.md`, spreading every group over the batches as
     evenly as it can: samples are dealt to the batches in turn, carrying
     on from one group to the next; when paired, the people are dealt, so
     a person's samples share a batch. A line under it says what each
     batch holds ("Batch 1: Control 2, Treated 1 · Batch 2: Control 1,
     Treated 2"). No suggestion depends on it.
  2. **Work It Out's number above the plan:** once Work It Out is used
     and its number is above the planned group size, the Samples
     suggestion says so in one plain line: "Your plan has 3 per group;
     Work It Out gives about 11 for a 2-fold change." (the smallest group
     by name when the groups differ, and ", though pairs need fewer" when
     paired). `design.md` repeats it under Work It Out.
- **Q861:** planning Bulk ATAC-seq waits until Juanjose has tried Bulk
  RNA-seq's himself.

## Juanjose's answers after trying phase 1 (2026-12-07)

- **Q878:** Juanjose tried phase 1 in the app: it works well.
- **Q882:** build the rest of the plan, in its order, in one thread:
  phase 2 (the answers carry forward), then phase 3 (Bulk ATAC-seq),
  then one report. This answers Q861: planning Bulk ATAC-seq no longer
  waits, and "What will you sequence?" offers it.

## Juanjose's answers on phases 2 and 3 as built (2026-12-07)

Phases 2 and 3 were built on 2026-12-07. On their report Juanjose
answered:

- **Q900:** the fourteen choices made while building stay as built
  ("14 处都同意"):
  1. Bulk ATAC-seq tissue has a tick, "Rich in mitochondria: heart,
     muscle", which brings the mitochondria suggestion.
  2. Nucleosome positions get 200 million reads per sample, marked as a
     rule of thumb ([S18]'s number is for footprints).
  3. Nothing extra is suggested for 5,000 to 50,000 cells; under 5,000
     has its own line.
  4. Bulk ATAC-seq has Work It Out under Replicates, with a line saying
     it is rougher still for regions.
  5. Bulk ATAC-seq has no Paired tick; Batches − N + is kept.
  6. Bulk ATAC-seq always shows a Batches suggestion ("Transpose, amplify
     and sequence all 6 together…") and one Before sequencing line on
     counting the cells or nuclei.
  7. The names for the tubes are Bulk RNA-seq's (`Vehicle_1`), not the
     drawing's `VEH_1`.
  8. The Bulk ATAC-seq sheet's columns are Sample, Group, Replicate,
     Batch and Cells counted.
  9. No Use a Count Table Instead… for Bulk ATAC-seq.
  10. The lines on the reads name the plan's range ("paired-end, 2×100
      or longer"), since a plan holds no single read length.
  11. The report's sentence reads "The reads arrived as paired-end 2×75
      (paired-end, 2×100 or longer was planned), and 11 of the 12 planned
      samples were sequenced (P4_T was not)."
  12. `design.md`'s As sequenced table has Samples, Reads, Strand and
      Reads per sample, the last two once Read quality has measured them.
  13. Continue on…'s name and place are asked on Your reads itself: the
      plan's name first; ~/Documents on This Mac, chosen on a server.
  14. Start an Analysis's line for a plan: "The reads can come to this
      Mac or a server later: Your reads asks where they are."
- **Q901:** [S28] is checked against its own page: nf-core/atacseq 2.1.2's
  Output documentation says "Certain cell types and tissues yield an
  enormous fraction (typically 20–80%) of unusable sequences of
  mitochondrial origin." Its quote and address in the rules file are
  that page's (read on 2026-12-07).
- **Q902:** a sample that is in the plan but didn't come no longer gets
  Your reads' "No sample matches … in the sheet." warning: the plan's
  plain line already says it is missing. A sheet name the plan doesn't
  explain still warns.

## In short

- **A new first step, Experiment design,** in both Guides. A project can
  start from it: Start an Analysis gets **An experiment I'm planning**
  (question Q840), which makes an analysis with no data yet. Its Guide
  opens on Experiment design; the steps after it wait for the reads.
  Analyses made from data get the step too, skipped, and it can be filled
  in later (question Q844).
- **Short questions with plain choices** (pills, as Organism is in Your
  reads): seven for RNA-seq, six for ATAC-seq, on one page (question
  Q841).
- **Suggestions appear under the answers:** the library, reads per sample,
  read length and single or paired reads, strandedness, samples per group,
  how to spread the work over batches, and spike-ins or UMIs when they
  matter. Each has a one-line reason, its source, and a **rule of thumb**
  mark when the number isn't one a source states.
- **How many samples per group:** a short rule from published work, and
  **Work It Out** (question Q842), a published formula worked out by
  Sandhill itself: no R package, nothing installed.
- **Make the Sheet** writes a one-page request for the sequencing facility
  (a PDF when Quarto 1.4 or later is there, and always plain text;
  question Q843), the list of samples
  that later becomes the analysis's sample sheet, and a design summary kept
  in the project.
- **The answers carry forward:** the organism, the groups and the sample
  names fill Your reads; the library, strandedness and read layout become
  what Sandhill expects, checked against what the reads turn out to be.
  The reads always win: the plan is kept as planned, and the report says
  both.
- **Kinds Sandhill can't analyse yet** (microRNA and other small RNA;
  splicing, isoforms and new transcripts; ATAC-seq footprints) still get
  the sequencing advice, with one plain line saying the analysis isn't in
  Sandhill yet.
- **Advice, never orders:** the sheet and the step say the facility's own
  advice comes first. Every rule lives in one file with its source and the
  date it was checked, so it can be reviewed and updated. 28 of the 29
  sources below were read on 2026-12-06; [S28], first quoted from the
  ATAC-seq plan, was read on its own page on 2026-12-07 (Q901).
- **Phases:** RNA-seq first (questions, suggestions, the sheet; question
  Q845), then the answers carrying into the later steps, then ATAC-seq.

Words used below, once:
- **Library:** the sample's RNA (or DNA) made ready for the sequencer.
- **Poly(A) selection:** keeping only RNAs with a poly(A) tail, which most
  protein-coding messages (mRNA) have.
- **rRNA depletion:** removing ribosomal RNA, most of a cell's RNA, and
  keeping everything else, with or without a tail.
- **RIN:** RNA integrity number, 1 (broken) to 10 (intact), from a
  Bioanalyzer or TapeStation. **DV200:** the share of RNA pieces longer
  than 200 bases, used for FFPE samples.
- **Stranded:** the reads say which DNA strand the RNA came from.
- **Single-end, paired-end:** one read per DNA piece, or one from each end
  ("2×150" is two reads of 150 bases).
- **Spike-ins:** a known amount of made-up RNA added to each sample.
  **UMIs:** a short random tag on each molecule, so copies made by PCR can
  be told apart from real molecules.

## 1. Where the step sits

### The first step of each Guide

- **Its name is Experiment design** (实验设计, Juanjose's words). In the
  rail its line reads "before sequencing: samples, library and reads"
  until it is answered, then a short summary of the suggestion, such as
  "Poly(A) · 2×150 · 20–30M pairs · 6 per group".
- **Bulk RNA-seq** becomes: 1 Experiment design, 2 Your reads, 3 Count the
  reads, 4 Read quality, 5 Your samples, 6 Quality check, 7 Find changed
  genes, 8 Pathways, 9 Report.
- **Bulk ATAC-seq** becomes: 1 Experiment design, 2 Your reads, 3 Find the
  peaks, 4 Read quality, 5 Your samples, 6 Quality check, 7 Nearby genes,
  8 Find changed regions, 9 Motifs, 10 Pathways, 11 Report.
- **The step never needs R, Python, a server or an AI helper.** Its rules
  are Sandhill's own file (section 10), worked out by the daemon, as the
  Guide's own steps and checks are.

### A project can start from it

Start an Analysis gets a new first choice under "What do you have?"
(question Q840):

- **An experiment I'm planning:** "Before sequencing: Sandhill suggests how
  to prepare the samples and what to ask the sequencing facility for."
- It then asks **What will you sequence?**: Bulk RNA-seq ("Genes across
  samples: mRNA, all RNA or small RNA.") or Bulk ATAC-seq ("Open chromatin
  across samples. Its peaks are found on a server, so the analysis
  continues there."). Single-cell RNA-seq and microscope images aren't
  offered for planning yet; one line says so.
- **Name and place,** as today, with a **Keep it on:** row built like
  "Count on:". This Mac is first. For ATAC-seq, a connected server is
  picked first, since its peaks are found only on a server; with none
  connected, the plan is kept on This Mac and the line says the analysis
  will continue on a server when the reads come. Its first line becomes:
  "Sandhill makes a folder for the analysis, with your plan in design/,
  links to the reads in data/ once they come, the results in results/ and
  the report."
- **Create** makes the project with no inputs (today Create needs a count
  table or reads) and opens it in the guided layout on Experiment design.
  The rail shows every step; Your reads says "waiting for the reads from
  the facility", and the steps after it open once the reads are counted,
  as they do today while counting runs.

### When the reads come

- **Your reads, in the Guide,** gets what Start an Analysis's Your reads
  has today: "Count on:" (or "Find the peaks on:"), the reads folder and
  the sample sheet, which is already filled in from the plan
  (`design/samples.csv`). Everything after that is today's Guide.
- **The facility sent a count table instead:** Your reads offers **Use a
  Count Table Instead…**, which switches the analysis to the count-table
  steps (Your samples first), keeping the plan.
- **The reads are on another device than the plan** (planned on This Mac,
  reads delivered to the lab server): **Continue on lab…** in Your reads
  makes the analysis there, with Name and place on that device, and copies
  the plan into it (`design/` and the plan in the record). The plan's own
  project then says where the analysis continued, with Open It. This is
  phase 2; until then the plan's project and the reads must be on the same
  device, and the line says so.

### Skipping it

Someone who already has FASTQ files or a count table is never held up
(question Q844):

- **Analyses made from data** get Experiment design as their step 1,
  drawn as a **skipped** step: a faint ring, "Skipped: started from
  the reads" (or "from a count table"), as the immunofluorescence Guide
  already draws its skipped steps ("Skipped: vessels only",
  `images::skipped_row`). The Guide opens where it opens today. A press on
  the step opens it with one line, "You started from the reads, so this
  step was skipped. Fill it in to have Sandhill check the reads against
  your plan and add the plan to the report.", and **Fill In**.
- **Analyses made before this change** keep their steps and numbers: a
  flag saved when an analysis is made says whether it has the step, so
  `add_missing_steps` never adds it to an old analysis.

## 2. The questions

Short and few, each answered with pills (Kit's small tabs, as Organism in
Your reads). A pill that doesn't apply is hidden, not greyed. "Not
measured yet" is always allowed: the suggestion then says what to measure.

### Bulk RNA-seq: seven questions

| # | Question | Choices | What it changes |
|---|---|---|---|
| 1 | **Samples** | Cells · Tissue · Whole blood. Tissue adds **Kept as:** Fresh · Frozen · FFPE (fixed in paraffin), and a tick **Rich in blood** (spleen, bone marrow, placenta). Cells add **Kept as:** Fresh · Frozen. Whole blood adds **Collected in:** RNA tubes (PAXgene, Tempus) · Ordinary tubes · Not collected yet | the library (FFPE, blood), how to collect and keep the samples, extra reads |
| 2 | **Organism** | Human · Mouse · Other… (Zebrafish, Rat, Your Own Files; the list Your reads has) | depletion is made for particular species; later, the reference |
| 3 | **To find** | Changed genes · Low-expressed genes too · Splicing and isoforms · New transcripts | reads per sample, read length, paired reads |
| 4 | **RNA** | mRNA · All RNA, with lncRNA · microRNA and small RNA | the library, read length, reads per sample |
| 5 | **RNA per sample** and **RNA quality** | Over 100 ng · 10 to 100 ng · Under 10 ng · Not measured yet; RIN over 7 · RIN 5 to 7 · Under 5 · Not measured yet (FFPE: DV200 instead of RIN) | poly(A) or rRNA depletion, low-input kits, UMIs |
| 6 | **Groups** | a small table: each group's name, how many samples (Control 3, Treated 3 at first) and the names suggested for the tubes, + Group; a tick **Paired: the same person or animal in each group** | samples per group, the sample sheet, the paired comparison |
| 7 | **Collected** | All at once · In batches (days, litters, plates) | how to spread the groups over batches; batch becomes a column of the sample sheet |

Dropped because no suggestion depends on them: the sequencer's model (the
facility's choice), the extraction kit's brand, and the person's budget
(the suggestions give ranges instead).

### Bulk ATAC-seq: six questions

| # | Question | Choices | What it changes |
|---|---|---|---|
| 1 | **Samples** | Cells · Tissue; **Kept as:** Fresh · Frozen (cells frozen alive, or tissue frozen in liquid nitrogen) | whole cells or nuclei, the protocol |
| 2 | **Cells or nuclei per sample** | 50,000 or more · 5,000 to 50,000 · Under 5,000 · Not counted yet | the protocol, extra reads |
| 3 | **Organism** | as for RNA-seq | the reference; mitochondrial reads |
| 4 | **To find** | Open regions and how they change · Transcription factor footprints · Nucleosome positions | reads per sample; only the first is in Sandhill's Guide |
| 5 | **Groups and replicates** | the groups table, each sample a replicate | the sample sheet's group and replicate (nf-core's `replicate`) |
| 6 | **Collected** | All at once · In batches | as for RNA-seq |

FFPE isn't offered for ATAC-seq: the method works on native, unfixed
chromatin [S15]; one line says so when Tissue is picked.

### One page, the suggestions below (question Q841)

All the questions on one page, the suggestions under them, changing as
the answers change, with a one-line summary at the top of the suggestions
("Poly(A), stranded · 20 to 30 million read pairs per sample · paired-end
2×150, or single-end 75 · 6 per group, in pairs"). It reads like the other
Guide steps, and an answer is changed in place.

## 3. The suggestions, their reasons and sources

Each suggestion on the page has: the setting, the suggestion, one line on
why, the source (a press opens it in the browser), and **rule of thumb**
when its number is Sandhill's reading of the sources rather than a number
a source states. The sources are listed in full, with the sentence each
was checked against and the day, in [Sources](#sources). Only what the
answers call for is shown.

The rules below are written for review; section 10 says where they live.

### Bulk RNA-seq

**The library**

| When | Suggest | Why | Source |
|---|---|---|---|
| mRNA, RIN over 7, not whole blood | Poly(A) selection, stranded | It keeps the protein-coding messages and leaves ribosomal RNA out; it pulls each message by its tail, so it needs intact RNA | [S5]; RIN over 7 is NEB's stated requirement [S24] |
| All RNA, with lncRNA | rRNA depletion, stranded | Poly(A) selection keeps only RNAs with a tail; rRNA depletion measures coding and non-coding RNA | [S23], [S11] |
| RIN under 7, or FFPE | rRNA depletion (or capture of the coding regions), stranded; not poly(A) | Poly(A) selection needs RNA with little breakage; it did worst on degraded RNA, and Illumina's poly(A) kit isn't made for FFPE | [S5], [S14], [S13], [S23] |
| FFPE | Measure DV200 as well; the facility decides whether it is enough | RIN isn't a sensitive measure for FFPE RNA; kits accept from about 20% to over 55% DV200 | [S13] |
| Whole blood | Remove the globin messages: globin depletion with poly(A), or rRNA depletion (which leaves less globin, and its counts can be dropped in the analysis) | In poly(A) libraries of whole blood about 81% of reads are globin's, 17% after depletion; rRNA-depleted libraries had 6 to 19% | [S10], [S11] |
| Whole blood, not collected yet | Draw it into RNA tubes (PAXgene or Tempus) | RNA in ordinary EDTA tubes changes after drawing; these tubes stop that | [S12], [S11] |
| Rich in blood (tissue) | Ask the facility whether removing globin helps | Globin messages crowd out other genes there too, less than in blood | [S10], **rule of thumb** |
| microRNA and small RNA | A small RNA library, from RNA extracted with a method that keeps RNA under 200 bases | ENCODE's microRNA libraries hold inserts under 30 bases; some extraction columns keep only RNA over 200 bases | [S3], [S26] |
| Under 10 ng | A low-input kit, and ask about UMIs | Standard kits go down to about 10 ng; less RNA means more PCR copies | [S24], [S23], [S21]; 10 ng is a **rule of thumb** from those kits |

**Strandedness**

| When | Suggest | Why | Source |
|---|---|---|---|
| Always | Stranded | About one gene in five overlaps another on the opposite strand; stranded reads count them apart and give more accurate numbers | [S5], [S22] |

**Reads per sample** (pairs, for paired-end)

| When | Suggest | Why | Source |
|---|---|---|---|
| Changed genes | 20 to 30 million | ENCODE asks for 30 million aligned reads per replicate (20 million in older projects); past about 10 million, adding samples helps more than adding reads | [S1], [S7]; the range is a **rule of thumb** |
| Low-expressed genes too | 50 to 100 million | Some sequence up to 100 million reads to measure lowly expressed genes precisely | [S5]; 50 is a **rule of thumb** |
| Splicing and isoforms | 50 to 100 million pairs | About 36 million 100-base pairs measure 80% of well-expressed transcripts; rarer forms need more | [S27], [S5]; **rule of thumb** |
| New transcripts | 100 million pairs or more | Finding transcripts needs paired, longer reads, and depth for the rare ones | [S5]; **rule of thumb** |
| microRNA and small RNA | 10 million | Small RNA libraries are usually read to 2 to 10 million; ENCODE's microRNA floor is 2 million aligned reads (its standard for all small RNAs under 200 bases asks 30 million) | [S5], [S3], [S2]; **rule of thumb** |
| FFPE or RIN under 7 | About a third more | rRNA-depleted libraries of degraded RNA need deeper sequencing to make up for leftover ribosomal RNA | [S14]; a third is a **rule of thumb** |
| Whole blood | About a fifth more | 6 to 19% of reads stay globin's after rRNA depletion | [S11]; a fifth is a **rule of thumb** |

**Read length, single or paired**

| When | Suggest | Why | Source |
|---|---|---|---|
| Changed genes, low-expressed genes | Single-end 50 to 75 is enough; paired-end 2×100 or 2×150 is fine when the facility charges the same | Short single-end reads are normally enough for gene levels in well-annotated organisms; ENCODE asks for at least 50 bases | [S5], [S1]; the price remark is a **rule of thumb** |
| Splicing, isoforms, new transcripts | Paired-end, 2×100 or longer | Paired reads are better for isoforms and finding transcripts, and longer reads place reads better | [S5] |
| microRNA and small RNA | Single-end 50 | ENCODE asks for single-end reads of at least 50 bases; one read covers the whole small RNA | [S2], [S25] |

**Samples per group**

| When | Suggest | Why | Source |
|---|---|---|---|
| Always | At least 3 | Three is the minimum for any test | [S5] |
| Recommended | 6 | At least six biological replicates per condition, for every experiment | [S6] |
| Small changes matter | 12 | At least 12 when finding most changed genes matters | [S6] |
| Paired (the same person in each group) | Keep the pairs; Find changed genes compares within each person | A block design takes known differences, here between people, out of the comparison | [S19] |
| How much the samples vary | Work It Out (section 4) | People vary more than cell lines or inbred animals | [S8], [S9] |

**Batches**

| When | Suggest | Why | Source |
|---|---|---|---|
| In batches | Put every group in each batch, and write the batch in the sample sheet | Otherwise a batch's effect can't be told from the groups'; block designs protect against it | [S19], [S5] |
| Always | Make the libraries of a batch together, and put every sample in each sequencing lane | It keeps lane and batch effects out of the comparison | [S5], [S19] |

**Spike-ins and UMIs**

| When | Suggest | Why | Source |
|---|---|---|---|
| Under 10 ng, or small RNA | UMIs | Small amounts and short RNAs are the most affected by PCR copies | [S21] |
| 10 ng or more, not small RNA | No UMIs | Copies depend on the starting amount and the depth | [S21]; **rule of thumb** |
| The treatment may change how much RNA each cell makes | ERCC spike-ins | Comparing samples assumes every cell makes about the same amount of RNA; cells with high c-Myc made 2 to 3 times more | [S20] |
| Otherwise | Spike-ins are the person's choice | Lovén et al. argue for them in every study, and ENCODE adds them to all its RNA-seq | [S20], [S1]; "the person's choice" is a **rule of thumb** |

Sandhill doesn't count spike-ins or use UMIs yet. When either is
suggested, the line says so: the facility's report covers them, and the
Guide counts the genes as today.

### Bulk ATAC-seq

| Setting | When | Suggest | Why | Source |
|---|---|---|---|---|
| Cells | Cells, fresh | 50,000 live cells per sample, counted just before | The ratio of enzyme to cells sets how the DNA is cut; roughly 25,000 to 75,000 still works | [S16], [S15] |
| Nuclei | Tissue, or frozen | Isolate nuclei; the Omni-ATAC protocol, 50,000 nuclei | It works on frozen tissue and gives 13 times fewer mitochondrial reads | [S17] |
| Few cells | Under 5,000 | Possible (the method was shown from 500 cells); ask the facility | Fewer cells give fewer distinct fragments | [S15]; 5,000 is a **rule of thumb** |
| Reads | Open regions | At least 25 million usable fragments per sample after duplicates and mitochondrial reads are removed; ask for about 50 million read pairs to get there | ENCODE's standard; Yan et al. suggest 50 million mapped reads; mitochondria and duplicates take a share | [S4], [S18]; the 50 million pairs is a **rule of thumb** |
| Reads | Footprints | 200 million or more | A footprint is a few bases inside a peak | [S18] |
| Layout | Always | Paired-end, 2×50 or longer | Read quality measures fragment sizes, the pattern ENCODE checks, and only paired reads give them; ENCODE itself allows single-end reads of at least 45 bases | [S4]; paired and 50 are a **rule of thumb** |
| Replicates | Always | At least 2, and 3 or more per group to find changed regions | ENCODE asks for two; three is the minimum for a test | [S4], [S5] |
| Batches | In batches | As for RNA-seq | | [S19] |
| Mitochondria | Heart, muscle and other mitochondria-rich tissue | Omni-ATAC; expect more reads lost | Some cell types and tissues give 20 to 80% mitochondrial reads | [S17], [S28] |

### Before sequencing: preparing the samples

A short list under the suggestions, only what the answers call for:
- **Tissue:** freeze each piece within minutes, the same way for every
  sample. **Rule of thumb**: no source checked.
- **Cells:** the same number of cells in each sample, lysed in the kit's
  RNA-protecting buffer, then frozen. **Rule of thumb**: no source checked.
- **Whole blood:** RNA tubes [S12].
- **RNA quality:** measure RIN on a Bioanalyzer or TapeStation (DV200 for
  FFPE) before sending, and send the numbers with the samples [S24], [S13].
- **Together:** make the libraries of a batch together, and put every
  sample in each lane [S5].
- **ATAC-seq:** count the cells just before; nuclei for tissue [S16],
  [S17].

### What the step never does

- It never names a kit to buy, a price or a sequencer. Kit makers' pages
  are sources for a number (an input range, a RIN), never a kit to buy;
  the facility knows its own kits.
- It never says a design is wrong. A choice against a suggestion (say, two
  samples per group) shows the suggestion and its reason, and the step goes
  on.
- It never asks an AI helper. Everything works without an AI account, as
  the Guide does.

## 4. How many samples per group

**The rule (always shown):** at least 3 per group, 6 recommended, and 12
when small changes matter. Sources: [S5] (three is the minimum for any
test) and [S6] (six for every experiment, twelve to find most changed
genes, measured on 48 replicates per condition). [S1] and [S4] ask for two,
which is ENCODE's floor for repeating a description, not for finding
changes. [S7] and RNASeqPower's manual [S8] add that more samples help more
than more reads.

**Work It Out (question Q842).** A small panel
under the Samples suggestion, in plain words:

- **The smallest change to find:** 1.5-fold · 2-fold · 3-fold.
- **The samples are:** Cell lines or inbred animals · People or outbred
  animals · Not sure (worked out as people, the cautious choice).
- **The answer:** "About 11 samples per group finds a 2-fold change in a
  gene with about 20 reads per sample, 8 times in 10." with a three-line
  table for the other changes.

**What is used:** the sample-size formula of Hart et al. [S8], the one
Bioconductor's RNASeqPower package implements:
n per group = 2 (z₁₋α/₂ + z_β)² (1/μ + σ²) / (ln Δ)², where μ is the reads
on the gene, σ how much samples vary (the coefficient of variation) and Δ
the change. Sandhill works it out in its own code: a few lines of
arithmetic, with the two z values it needs as fixed numbers. Nothing runs in
R, nothing is installed, and the step works the same on a Mac with no R.

| Number | Value | From |
|---|---|---|
| α (how strict the test is) | 0.01, two-sided (z = 2.576) | Hart et al.'s Figure 3 uses 80% power at α = 0.01; RNASeqPower's vignette asks α = .01 "for any given site". Stricter than the traditional 0.05 because thousands of genes are tested |
| Power | 80%, "8 times in 10" (z = 0.842) | Hart et al.'s Figure 3; RNASeqPower: "power of .8 or .9" |
| μ, reads on the gene | 20 | Hart et al.'s worked example and RNASeqPower's example call |
| σ, people or outbred animals | 0.4 | edgeR's guide [S9]; Hart et al. measured a median of 0.43 in human studies |
| σ, cell lines or inbred animals | 0.1 | edgeR's guide [S9]; Hart et al. measured 0.19 and 0.26 in zebrafish |

Worked out with these numbers (rounded up, never below 3):

| Change | People or outbred animals | Cell lines or inbred animals |
|---|---|---|
| 1.5-fold | 30 | 9 |
| 2-fold | 11 | 3 |
| 3-fold | 5 | 3 |

The paper prints the denominator as "log_e Δ²", but only (ln Δ)², the form
above, reproduces its worked example (18 per group for α 0.05, 90% power,
20 reads, σ 0.6, a 2-fold change); a test will hold that example.

**Its limits, said under the answer:** it looks at one gene at a time; it
takes how much samples vary from a typical value, not from the person's own
samples (RNASeqPower says human values are often 0.4 to 1); it doesn't know
the gene's real number of reads; it ignores batches, outliers and the
paired comparison (which needs fewer samples); and for ATAC-seq regions it
is rougher still. "A rough guide, not a promise."

## 5. What it produces

**Make the Sheet** (the step's footer button) writes, in `design/`:

| File | What it holds | Format |
|---|---|---|
| `sequencing-request.pdf` | The sheet for the facility, one page: the analysis's name and date; the samples (number, organism, kind, how kept, RNA amount and quality); the library (type, strandedness, extras); the sequencing (single or paired, read length, reads per sample); what to send back (gzipped FASTQ files with each sample's name in its file names, the files' md5 checksums, the facility's quality report); a table of the samples (name, group, person when paired, batch, and empty columns for RNA concentration and RIN); one line: "Sandhill's suggestions from your answers, checked against published sources on 6 December 2026. Your facility's own advice comes first: please tell us if your usual settings differ." | PDF, made with Quarto's Typst output when Quarto 1.4 or later is on the device (question Q843) |
| `sequencing-request.txt` | The same, as plain text, to paste into an email or the facility's form | text |
| `samples.csv` | One row per planned sample: sample, group, person (when paired), batch (and replicate for ATAC-seq) | Sandhill's own sample-sheet kind, so Your reads reads it as the sample sheet |
| `design.md` | The design summary kept in the project: each answer, each suggestion with its reason and source, the date the rules were checked, and, once the reads come, "As sequenced" beside "As planned" | Markdown |

- **Sample names for the tubes.** The groups table suggests names like
  `P1_N`, `P1_T` (short, letters, digits and underscores). The facility
  usually puts them in the FASTQ file names, so Your reads matches the
  files to the plan without guessing.
- **The PDF** comes from a small `.qmd` rendered with `format: typst`
  through the same `render_to` the Report uses. Quarto 1.4 and later
  include the Typst program and render it straight to a PDF [S29], so
  nothing else is installed: no LaTeX, no R. **Without Quarto, or with one
  older than 1.4,** the PDF is left out and one line says so; the text file
  has everything. Sandhill's own environment installs conda-forge's current
  Quarto.
- The record (`.sandhill/analysis.json`) keeps the answers, the
  suggestions as shown, the rules' version and checked date, so the step
  shows what was suggested even after the rules change. A newer rule shows
  as "Sandhill now suggests …" beside the old one, never replacing it
  silently.
- **The report** gets a short methods paragraph from the plan, first among
  the steps' paragraphs, and the slides a methods slide for it (one per
  step, Q811): "The experiment was planned in Sandhill before sequencing,
  with suggestions checked against published sources on 6 December 2026:
  frozen tissue from 6 people, normal and tumour from each, in two batches;
  poly(A) selected, stranded libraries; paired-end 2×150, 20 to 30 million
  read pairs per sample." When the reads differ from the plan, one more
  sentence says how.

## 6. How the answers carry into the later steps

So nothing is typed twice:

| Answer | Where it goes | How |
|---|---|---|
| Organism | Your reads' Organism pills | picked already (Human, Mouse, or Other… with the same species or own files), changeable |
| Groups, samples, batches, paired | `design/samples.csv` | Your reads' sample sheet (Sandhill's own kind: sample, then group, then person and batch), so Your samples starts with the group as its first factor and the batch (and the person, when paired) offered as more factors |
| Groups and replicates (ATAC-seq) | Your reads' Group and Replicate columns | filled from the plan, so nothing is guessed from names and no confirmation is needed when the names match |
| Library and strandedness | what Read quality expects | compared with the library type Salmon finds (`--libType A`) or RSeQC and nf-core find (`summary.rs`) |
| Single or paired, read length | what Your reads expects | compared with what the files are (`ReadsLayout` and the first reads) |
| Reads per sample | what Read quality expects | compared with each sample's reads |
| To find: splicing, isoforms or new transcripts | Count the reads | on a server, the full pipeline (it keeps the alignments those tools need) is suggested first |

**When the reads disagree with the plan, the reads win.** Sandhill counts
what arrived; the plan stays as planned; one plain line says what differs,
in the step that sees it; and the report says both.

- "Planned paired-end 2×150; these reads are single-end 75. They are
  counted as they are." (Your reads)
- "Planned 2×150; these reads are 2×100. They are counted as they are."
  (Your reads)
- "Planned 12 samples; 11 arrived. P4_T is missing." (Your reads)
- "Planned stranded; Salmon found these reads unstranded. Ask the facility
  which kit it used." (Read quality)
- "Planned 30 million pairs; the median is 12 million." (Read quality,
  with today's checks of the reads unchanged)
- ATAC-seq reads that arrive single-end already have their line (the
  fragment checks are missing); the plan adds "planned paired-end" to it.

These are notes, never warnings of their own: today's checks decide
warnings, as before.

## 7. Kinds Sandhill has no Guide for yet

The step still gives the sequencing advice, and says plainly what isn't in
Sandhill yet:

- **microRNA and small RNA:** the small RNA suggestions, the sheet and the
  samples list as usual. The top of the suggestions says "Sandhill can't
  analyse small RNA yet: the advice and the sheet are here, and the steps
  after Your reads stay faint." The later steps are drawn faint, as the
  ATAC-seq Guide's later steps were in its first phase, with the tooltip
  "Small RNA analysis isn't in Sandhill yet."
- **Splicing and isoforms, new transcripts:** the suggestions as usual,
  and "Sandhill's Guide counts genes. Splicing, isoforms and new
  transcripts aren't analysed in Sandhill yet; the full pipeline keeps the
  alignments other tools need." The later steps stay as they are, since
  the genes are still counted.
- **ATAC-seq footprints and nucleosome positions:** the deeper reads, and
  "Sandhill finds open regions and how they change; footprints and
  nucleosome positions aren't in Sandhill yet."
- **Single-cell RNA-seq and microscope images:** not offered for planning
  yet; a line in Start an Analysis says so.

## 8. Species

- **The choices are Your reads' own list:** Human, Mouse, and Other… with
  Zebrafish and Rat (Ensembl 116) and Your Own Files.
- **Human is the one tested.** Juanjose tests mouse himself; zebrafish,
  rat and own files stay as choices and are never checked or tested
  (window.md, 2026-11-28). The rules for them are written, not tested.
- **Species changes the advice in two places:** depletion is made for
  particular species (Illumina's Ribo-Zero Plus lists human, mouse and rat
  ribosomal RNA, and human beta globin [S23]), so for other species, and for
  globin in mouse or rat blood, the suggestion adds "ask the facility
  whether its depletion works for this species"; and later the organism
  picks the reference, as it does today.

## 9. The settled decisions this changes

Written into `docs/decisions/` on 2026-12-07, when Juanjose approved the
plan (question 845), with his answers to Q840–Q844. Each line is quoted
as it stood, then as it reads now. Only `window.md` changed.

1. **window.md, Start an Analysis's choices.**
   > Start an Analysis asks "What do you have?" (data from my
   > own experiment, a table someone gave me, a project folder, a study in
   > GEO; …)

   Now: Start an Analysis asks "What do you have?" (an experiment I'm
   planning, data from my own experiment, a table someone gave me, a
   project folder, a study in GEO; …). An experiment I'm planning, its
   first choice (Juanjose, 2026-12-07, question 845, with question 840;
   `docs/design/done/experiment-design-plan.md`), asks what will be sequenced
   (Bulk RNA-seq or Bulk ATAC-seq), then its name and place with "Keep it
   on:", and makes an analysis with no data yet, which opens on
   Experiment design.

   "What do you start from?" (A count table, or FASTQ files) is
   unchanged: a plan starts from Start an Analysis's first page.

2. **window.md, the steps before Your samples.**
   > In the Guide, Your reads, Count the reads and Read quality come before
   > Your samples.

   Now: In the Guide, Experiment design, Your reads, Count the reads and
   Read quality come before Your samples. Experiment design comes first
   in every new Bulk RNA-seq and ATAC-seq analysis: answered in a planned
   one; skipped in one made from FASTQ files or a count table, where it
   can be filled in later (Juanjose, 2026-12-07, question 845, with
   question 844). Analyses made before it keep their steps.

3. **window.md, Bulk ATAC-seq's start and its first phase's rail.**
   > Bulk ATAC-seq starts from FASTQ on the connected server holding the
   > reads (Juanjose, 2026-11-29, [ATAC-seq plan](../design/atacseq-plan.md)).

   Now: … holding the reads (Juanjose, 2026-11-29, ATAC-seq plan), or from
   a plan made before sequencing, which continues on a server when the
   reads come (Juanjose, 2026-12-07, question 845).

   > The phase 1
   > screens (Juanjose, 2026-11-29, questions 382–387) show all ten step
   > names with the seven later ones faint.

   Now: … show all eleven step names, Experiment design first, with the
   seven later ones faint (ten until Experiment design came first,
   2026-12-07, question 845). For the code: `atac_later_rows` numbers the
   later steps from 5 instead of 4.

4. **window.md, the Report.**
   > The slides place the step's saved pictures as they are
   > and need no R; results come first, then the quality figures under
   > "Quality", one methods slide per step and the references.

   Now followed by: When Experiment design was answered, its methods
   paragraph comes first in the report and its methods slide first among
   the methods slides (Juanjose, 2026-12-07, question 845).

5. **window.md, everything without an AI account.**
   > They run Sandhill's own R templates (R only);
   > everything works without an AI account.

   Unchanged; the new decision below says the same of Experiment design,
   which needs no R either.

6. **window.md, human and mouse.**
   > **Focus on human and mouse; other species and own files stay as
   > options, never tested**

   Unchanged; section 8 follows it.

7. **look.md.** Nothing changes: the step uses the existing pills (Kit's
   small tabs), Sandhill's Button, the Guide's cards and the skipped-row
   look the immunofluorescence Guide already has.

8. **agents.md, the built-in guides removed on 2026-11-27.**
   > Built-in bioinformatics guides (Juanjose, 2026-11-27): "remove all those
   > built-in guides. There're many good guides. User can install whatever they
   > likes." … Start an
   > Analysis and the Guide use their own steps and checks.

   Unchanged. Experiment design is one of the Guide's own steps, with its
   own rules and sources; it is not a guide given to the AI helpers, and
   the helpers don't read it.

**The new decision in window.md,** after the Report's:

> Experiment design (Juanjose, 2026-12-07, question 845, with questions
> 840–844; `docs/design/done/experiment-design-plan.md`, drawings in
> `docs/design/ui/experiment-design/`): the first step of the Bulk
> RNA-seq and ATAC-seq Guides, used before sequencing. Its questions are
> answered with pills on one page, the suggestions under them changing
> as the answers change (question 841): the library, reads per sample,
> read length and single or paired reads, strandedness, samples per
> group, batches, and spike-ins or UMIs when they matter, each with a
> one-line reason, its source and the date it was checked, and "rule of
> thumb" when its number isn't one a source states. The rules are one
> file of Sandhill's own, worked out by the daemon: the step needs no R,
> Python, server or AI account. Samples per group always gives the rule
> (at least 3, 6 recommended, 12 when small changes matter) and offers
> Work It Out, Hart et al.'s published formula worked out by Sandhill
> itself, never below 3, with its limits said under the answer
> (question 842). Make the Sheet writes the request for the sequencing
> facility as a PDF when Quarto 1.4 or later is on the device, and
> always as plain text, with the planned samples' sheet and a design
> summary, in `design/` (question 843). The answers fill Your reads and
> are compared with the reads: where they differ, the reads win, one
> plain line in the step that sees it says so, never a warning of its
> own, and the report says both. Kinds Sandhill can't analyse yet (small
> RNA; splicing, isoforms and new transcripts; ATAC-seq footprints and
> nucleosome positions) still get the advice and the sheet, with one
> line saying so; for small RNA the steps after Your reads stay faint.
> It is advice only: it never blocks, names no kit, price or sequencer,
> and says the facility's own advice comes first. Built in phases: Bulk
> RNA-seq first (question 845), then the answers carried into the later
> steps, then Bulk ATAC-seq.

The plan also joined `CLAUDE.md`'s list of design docs on 2026-12-07.
`docs/protocol.md` gets the new calls (making a planned analysis, saving
the answers, making the sheet) as each phase is built.

## 10. The code to build

### Where the rules live

- **One file:** `crates/daemon/assets/quick/design-rules.json`, read with
  `include_str!` as the reference pins are (`reads-ensembl.json`). Each
  rule has: an id; the kind (RNA-seq or ATAC-seq); the setting; when it
  applies (the answers); what it suggests, in the words shown; why, in the
  words shown; its source ids; whether it is a rule of thumb; and the date
  it was checked. Each source has its citation, its address, the sentence
  it was checked against, and the date (this plan's Sources, as data).
- **Reviewing it:** the file is short enough to read in one sitting, and
  this plan's tables are written from it. Updating a rule changes the file,
  its date and a test fixture; nothing else.
- **Working it out:** `crates/daemon/src/quick/design.rs` picks, for every
  setting, the first rule whose answers match, and does Work It Out's
  arithmetic. The app only draws what the daemon returns.

### Phase 1: Bulk RNA-seq questions, suggestions and the sheet (about 2,500 lines with tests)

- `crates/proto` (about 250): `GuidedStepId::Design`; `GuidedDesign` (the
  answers, the suggestions as shown, the rules' version and date);
  `GuidedAnalysis.design`, and the flag saying an analysis has the step;
  `step_order` putting Design first, with a planned analysis using the
  FASTQ order before its reads are chosen (today the order falls back to
  the count-table steps when there are no reads); calls to make a planned
  analysis, save the answers and make the sheet.
- `crates/daemon` (about 1,000): `quick/design.rs` and the rules file;
  making a project with no inputs (`create_project` marks Your reads done
  by its id, not as the first step); writing `design/` (the CSV, the
  Markdown, the text, and the sheet's `.qmd` rendered with `render_to`);
  the report's methods paragraph and slide.
- `app` (about 1,000): Start an Analysis's new choice, What will you
  sequence? and Keep it on:; the Experiment design page (pills, the groups
  table, the suggestions with reason, source and rule-of-thumb mark, Work
  It Out); the skipped row (reusing `images::skipped_row`'s look, and
  `open_step` passing over it as it passes over imaging's skipped steps)
  and Fill In; "waiting for the reads" in the rail; the footer's Make the
  Sheet, Open the Sheet, Show in Finder and Continue.
- **Checked by:** `cargo fmt`, `clippy` and `test` in the workspace and in
  `app/`. Unit tests of every rule on human cases, and of Work It Out
  against Hart et al.'s worked example. A property test, as CLAUDE.md asks
  for functions with a wide range of inputs: for every combination of
  answers, each setting gets exactly one suggestion, each with a source and
  a checked date, and Work It Out never suggests fewer than 3. No kernel
  runs, so no real-kernel test is needed. The check aid gets
  `guide design-…` commands and the step is looked at in light and dark,
  with a human plan only.

### Phase 2: the answers carry forward (about 1,500 lines with tests; built 2026-12-07, Q882)

- Your reads in the Guide for planned analyses: Count on:, the reads
  folder, the sheet from the plan, Use a Count Table Instead…, and Continue
  on another device.
- The plan-against-reads lines in Your reads and Read quality.
- The report's "As sequenced" sentence and `design.md`'s second column.
- **Checked by:** the same, plus a human FASTQ test set read against a plan
  it differs from (single-end against a paired plan), using the human test
  reads the quick count's tests already use; screen checks of Your reads.

### Phase 3: Bulk ATAC-seq (about 800 lines with tests; built 2026-12-07, Q882)

- The ATAC-seq questions and rules, the groups and replicates carried into
  Your reads, Keep it on: preferring a server, and the footprint and
  nucleosome lines.
- **Checked by:** the same; human data only.

Work It Out (Q842) is part of phase 1 (about 150 lines with its tests).

## 11. Risks

- **Wrong or dated advice.** Every suggestion shows its source and the
  date it was checked; numbers that aren't a source's say "rule of thumb";
  the sheet and the step say the facility's advice comes first. The rules
  are one file, checked again before a release that changes them and at
  least once a year, and the date shows how old each check is. Kits and
  prices are never named, since they change fastest. Some sources are
  dated already (ENCODE's RNA-seq pages were last updated in 2017); the
  step shows their dates too.
- **Sources that disagree.** Where they do, the plan shows both and picks
  one with its reason: ENCODE asks two replicates, Schurch et al. six;
  ENCODE allows single-end ATAC-seq, Sandhill's Read quality needs paired
  reads; Lovén et al. want spike-ins everywhere, Sandhill can't use them
  yet.
- **False precision.** Work It Out gives one number from a typical
  variation, not the person's own; it says so under the answer, rounds up,
  and never goes below 3.
- **Advice taken as an order.** The step never blocks: a choice against a
  suggestion keeps the suggestion and its reason in view and goes on.
- **Built-in advice after removing built-in guides (2026-11-27).** Those
  were guides for the AI helpers; this is a Guide step with sources, read
  by people.
- **Untested species.** Zebrafish, rat and own files get the same rules,
  written but never tested, as the decision of 2026-11-28 says.
- **An older Sandhill opening a new analysis** would not know the new step
  or the design record. The app and the daemon update together, as today.
- **Scope.** Single-cell and microscope planning are left out on purpose;
  each would need its own questions (cells per sample, chemistry, fields).

## Sources

Read on 2026-12-06, from the page or PDF itself, and [S28] on
2026-12-07 (Q901; until then quoted from the ATAC-seq plan); each quote
is copied from its source. "Author manuscript" means the PMC copy is the authors' accepted
text, checked against the published abstract where the quote is in it.

- **[S1] ENCODE, Bulk RNA-seq Data Standards** (updated June 2017).
  <https://www.encodeproject.org/data-standards/rna-seq/long-rnas/>.
  "Experiments should have two or more replicates." "Each replicate should
  have 30 million aligned reads, although older projects aimed for 20
  million reads." "The read length should be a minimum of 50 base pairs."
  "Sequencing may be paired- or single-end…" "ERCC spike-ins should be used
  in library preparation…"
- **[S2] ENCODE, Small RNA-seq Data Standards** (updated June 2017).
  <https://www.encodeproject.org/data-standards/rna-seq/small-rnas/>.
  Small RNA-seq is "an RNA-seq assay in which the average library insert
  size is <200 base pairs." "Each replicate should have 30 million aligned
  reads, although older projects aimed for 10 million aligned reads." "The
  read length should be a minimum of 50 base pairs." "Sequencing should be
  single-ended."
- **[S3] ENCODE, microRNA-seq Data Standards** (updated May 2017).
  <https://www.encodeproject.org/microrna/microrna-seq/>. "Each replicate
  should have a minimum of 2 million aligned reads." "Sequencing should be
  single-ended." "Library insert size range must be <30…"
- **[S4] ENCODE, ATAC-seq Data Standards** (updated July 2020).
  <https://www.encodeproject.org/atac-seq/>. "Experiments should have two
  or more biological replicates." "Each replicate should have 25 million
  non-duplicate, non-mitochondrial aligned reads for single-end sequencing
  and 50 million for paired-ended sequencing (i.e. 25 million fragments,
  regardless of sequencing run type)." "Sequencing may be paired- or
  single-ended…" "The read length prior to any trimming should be a
  minimum of 45 base pairs." Also quoted, with Sandhill's use of them, in
  `docs/design/atacseq-plan.md`.
- **[S5] Conesa A et al. A survey of best practices for RNA-seq data
  analysis.** Genome Biol. 2016;17:13. doi:10.1186/s13059-016-0881-8
  (PMC4728800). "Poly(A) selection typically requires a relatively high
  proportion of mRNA with minimal degradation as measured by RNA integrity
  number (RIN)… Many biologically relevant samples (such as tissue
  biopsies) cannot… produce good poly(A) RNA-seq libraries and therefore
  require ribosomal depletion." Random-primed libraries without strand
  "complicates the analysis and quantification of antisense or overlapping
  transcripts." "The cheaper, short SE reads are normally sufficient for
  studies of gene expression levels in well-annotated organisms, whereas
  longer and PE reads are preferable to characterize poorly annotated
  transcriptomes." Paired-end "is preferable for de novo transcript
  discovery or isoform expression analysis… longer reads improve
  mappability and transcript identification." "…as few as five million
  mapped reads are sufficient to quantify accurately medium to highly
  expressed genes…, others will sequence up to 100 million reads to
  quantify precisely genes and transcripts that have low expression
  levels." "…three replicates being the minimum for any inferential
  analysis." "…randomize samples across library preparation batches and
  lanes… include all samples in each lane…" "sRNA-seq libraries are rarely
  sequenced as deeply as regular RNA-seq libraries…, with a typical range
  of 2–10 million reads." "In animals, there are usually peaks for 22 and
  23 nucleotides…"
- **[S6] Schurch NJ et al. How many biological replicates are needed in
  an RNA-seq experiment and which differential expression tool should you
  use?** RNA. 2016;22(6):839–851. doi:10.1261/rna.053959.115 (PMC4878611).
  "…at least six biological replicates should be used, rising to at least
  12 when it is important to identify SDE genes for all fold changes."
- **[S7] Liu Y, Zhou J, White KP. RNA-seq differential expression
  studies: more sequence or more replication?** Bioinformatics.
  2014;30(3):301–304. doi:10.1093/bioinformatics/btt688 (PMC3904521).
  "…adding more sequencing depth after 10 M reads gives diminishing returns
  on power to detect DE genes, whereas adding biological replicates
  improves power significantly regardless of sequencing depth."
- **[S8] Hart SN, Therneau TM, Zhang Y, Poland GA, Kocher JP. Calculating
  sample size estimates for RNA sequencing data.** J Comput Biol.
  2013;20(12):970–978. doi:10.1089/cmb.2012.0283 (PMC3842884). Equation 1
  (see section 4 on its printed denominator); μ is "how many reads are
  assigned to a particular gene", σ "the biological CV for the gene within
  each group"; human σ90 values "range from 0.32 to 0.74 with a median of
  0.43", zebrafish "0.19 and 0.26"; Figure 3 uses "80% power at
  alpha=0.01"; the worked example gives 18 per group. With Bioconductor's
  **RNASeqPower** 1.54.0 vignette and manual
  (<https://bioconductor.org/packages/3.24/bioc/html/RNASeqPower.html>):
  "rnapower(depth=20, cv=.4, effect=c(1.25, 1.5, 1.75, 2), alpha= .05,
  power=c(.8, .9))"; its opening example asks for power "at α = .01 for any
  given site"; "For human samples this latter will often be .4-1, for
  inbred animal lines values are commonly .1 or less."; "…sequencing depths
  of more than 5/CV^2 will lead to only minor gains in study efficiency
  and/or power, whereas addition of further samples is always efficatious
  [sic]."
- **[S9] Chen Y et al. edgeR User's Guide** (last revised 22 November
  2026, Bioconductor 3.24), section 2.13, "What to do if you have no
  replicates". "Typical values for the common BCV (square-root-dispersion)
  for datasets arising from well-controlled experiments are 0.4 for human
  data, 0.1 for data on genetically identical model organisms or 0.01 for
  technical replicates."
- **[S10] Shin H et al. Variation in RNA-Seq transcriptome profiles of
  peripheral whole blood from healthy individuals with and without globin
  depletion.** PLoS One. 2014;9(3):e91041. doi:10.1371/journal.pone.0091041
  (PMC3946641). "Globin depletion reduced the proportion of globin-mapped
  reads (mean 81% vs. 17% of reads mapping to globin transcripts…)." Their
  libraries were poly(A) selected, from PAXgene tubes.
- **[S11] Harrington CA et al. RNA-Seq of human whole blood: Evaluation of
  globin RNA depletion on Ribo-Zero library method.** Sci Rep.
  2020;10:6271. doi:10.1038/s41598-020-62801-6 (PMC7156519). "In the
  non-hgbRNA depleted libraries, hgbRNA reads from individual RNA samples
  ranged from 5.9% to 18.5% of total reads." "…a standard ribosomal RNA
  depletion method for library preparation coupled with bioinformatic
  removal of globin gene counts is sufficient for reproducible and
  sensitive measurement of both coding and noncoding RNAs…" "…PAXgene or
  Tempus Blood Tubes limit RNA degradation…"
- **[S12] Rainen L et al. Stabilization of mRNA expression in whole blood
  samples.** Clin Chem. 2002;48(11):1883–1890.
  doi:10.1093/clinchem/48.11.1883. From its abstract (full text not read):
  "Specific mRNA concentrations in blood stored in EDTA tubes at any
  temperature changed substantially… These changes were eliminated or
  markedly reduced when whole blood was stored in PAXgene tubes."
- **[S13] Illumina, Evaluating RNA Quality from FFPE Samples** (technical
  note 470-2014-001, current as of 26 October 2016), and Illumina
  Knowledge, "Recommended quality control of FFPE samples for Illumina
  FFPE-supported library preparation kits". "…we have found that RIN
  values from degraded FFPE samples are not a sensitive measure of RNA
  quality." "…using RNA samples with DV200 < 30% is not recommended"
  (capture kits); today's page: Stranded Total RNA Prep with Ribo-Zero
  Plus "DV200 > 55%", RNA Prep with Enrichment "DV200 ≥ 36.5%", TruSight
  Oncology 500 "≥ 20%". Its enrichment assays capture "the coding regions
  directly, rather than by poly(A) capture…"
- **[S14] Adiconis X et al. Comparative analysis of RNA sequencing methods
  for degraded or low-input samples.** Nat Methods. 2013;10(7):623–629.
  doi:10.1038/nmeth.2483 (PMC3821180, author manuscript). "…the RNase H
  method performed best for chemically fragmented, low-quality RNA…"
  Ribo-Zero performed similarly, with "the need to sequence deeper to
  compensate for higher rRNA levels"; oligo(dT) selection "is not
  appropriate for low quality RNA-Seq".
- **[S15] Buenrostro JD et al. Transposition of native chromatin for fast
  and sensitive epigenomic profiling of open chromatin, DNA-binding
  proteins and nucleosome position.** Nat Methods. 2013;10(12):1213–1218.
  doi:10.1038/nmeth.2688 (PMC3959825, author manuscript). "ATAC-seq
  captures open chromatin sites using a simple two-step protocol with
  500-50,000 cells…"
- **[S16] Buenrostro JD, Wu B, Chang HY, Greenleaf WJ. ATAC-seq: a method
  for assaying chromatin accessibility genome-wide.** Curr Protoc Mol
  Biol. 2015;109:21.29.1–21.29.9. doi:10.1002/0471142727.mb2129s109
  (PMC4374986, author manuscript). "Spin down 50,000 cells…" "The number
  of cells at this step is crucial as the transposase to cell ratio sets
  the distribution of DNA fragments generated." "ATAC-seq is often robust
  to relatively minor variations of cell number (roughly 25k to 75k for
  example)."
- **[S17] Corces MR et al. An improved ATAC-seq protocol reduces
  background and enables interrogation of frozen tissues.** Nat Methods.
  2017;14(10):959–962. doi:10.1038/nmeth.4396 (PMC5623106, author
  manuscript). "The Omni-ATAC protocol generates chromatin accessibility
  profiles from archival frozen tissue samples…" "…generating 13-fold
  fewer sequencing reads that map to mitochondrial DNA…" "50,000 counted
  nuclei were then transferred…"
- **[S18] Yan F, Powell DR, Curtis DJ, Wong NC. From reads to insight: a
  hitchhiker's guide to ATAC-seq data analysis.** Genome Biol.
  2020;21:22. doi:10.1186/s13059-020-1929-3 (PMC6996192). "For mammalian
  species, the suggested minimum number of mapped reads is 50 million for
  open chromatin detection and differential analysis, and 200 million for
  TF footprinting…" It gives no number of replicates and no paired-end
  rule.
- **[S19] Auer PL, Doerge RW. Statistical design and analysis of RNA
  sequencing data.** Genetics. 2010;185(2):405–416.
  doi:10.1534/genetics.110.114983 (PMC2881125). "Replication,
  randomization, and blocking are essential components of any well planned
  and properly analyzed design." "…we recommend the use of block designs to
  protect against observed differences that are attributable to these
  potential sources of variation."
- **[S20] Lovén J et al. Revisiting global gene expression analysis.**
  Cell. 2012;151(3):476–482. doi:10.1016/j.cell.2012.10.012 (PMC3505597,
  author manuscript). "…cells with high levels of c-Myc can amplify their
  gene expression program, producing 2–3 times more total RNA…" "…the use
  of spike-in controls normalized to cell number should become the default
  standard for all expression experiments…"
- **[S21] Fu Y, Wu PH, Beane T, Zamore PD, Weng Z. Elimination of PCR
  duplicates in RNA-seq and small RNA-seq using unique molecular
  identifiers.** BMC Genomics. 2018;19:531. doi:10.1186/s12864-018-4933-1
  (PMC6044086). "…the amount of starting material and sequencing depth, but
  not the number of PCR cycles, determine PCR duplicate frequency."
  "…libraries made from a small number of cells or from a small amount of
  tissue or RNA… are more severely affected by PCR duplicates." "Short
  RNAs, such as miRNAs and piRNAs… are particularly susceptible…"
- **[S22] Zhao S et al. Comparison of stranded and non-stranded RNA-seq
  transcriptome profiling and investigation of gene overlap.** BMC
  Genomics. 2015;16:675. doi:10.1186/s12864-015-1876-7 (PMC4559181).
  "Stranded RNA-seq provides a more accurate estimate of transcript
  expression compared with non-stranded RNA-seq, and is therefore the
  recommended RNA-seq approach…" "…an estimated 19 % (about 11,000) of
  overlapping genes transcribed from the opposite strands."
- **[S23] Illumina product pages: Stranded mRNA Prep** ("25-1000 ng
  standard-quality total RNA"; "Not compatible with FFPE samples"; "Works
  with high-quality RNA from any species with polyA tails") **and Stranded
  Total RNA Prep with Ribo-Zero Plus** ("1–1000 ng total RNA…; 10 ng total
  RNA minimum recommended…"; Ribo-Zero Plus "depletes… human cytoplasmic
  and mitochondrial rRNA, mouse rRNA, rat rRNA, bacteria… rRNA, and human
  beta globin transcripts").
- **[S24] New England Biolabs, NEBNext Poly(A) mRNA Magnetic Isolation
  Module (E7490)** protocol, NEB's own copy on protocols.io (2024,
  doi:10.17504/protocols.io.yxmvmeb55g3p/v1; neb.com refused automated
  reading). "For Poly(A) mRNA enrichment, high quality RNA with a RIN score
  > 7 is required." "Inputs as low as 10 ng can be used…"
- **[S25] Illumina, Small RNA sequencing**
  (<https://www.illumina.com/techniques/sequencing/rna-sequencing/small-rna-seq.html>).
  "Single‑end sequencing is recommended for small RNA‑Seq and miRNA
  sequencing… the full small RNA insert is captured in a single read."
- **[S26] QIAGEN, RNeasy and miRNeasy kit pages.** RNeasy: "Total RNA (>
  200 nt)"; "Buffer RW1 should not be used for isolation of small RNAs,
  for example, microRNAs…, as these smaller fragments will be washed away."
  miRNeasy: "…total RNA, which includes RNA from approximately 18
  nucleotides (nt) upwards."
- **[S27] Sims D et al. Sequencing depth and coverage: key considerations
  in genomic analyses.** Nat Rev Genet. 2014;15(2):121–132.
  doi:10.1038/nrg3642. Key Points only (the main text is behind a
  paywall): "In human cells, 80% of transcripts that are expressed at >10
  fragments per kilobase of exon per million reads mapped (FPKM) can be
  accurately quantified with ~36 million 100-bp paired-end sequenced
  reads."
- **[S28] nf-core/atacseq 2.1.2 documentation, Output**, "Alignment
  merging, duplicate marking, filtering and QC"
  (<https://nf-co.re/atacseq/2.1.2/docs/output/>; the same words in the
  release's `docs/output.md`). "Certain cell types and tissues yield an
  enormous fraction (typically 20–80%) of unusable sequences of
  mitochondrial origin." It cites Montefiori et al. 2017 for this. Read
  on 2026-12-07 (Q901).
- **[S29] Quarto, Typst Basics**
  (<https://quarto.org/docs/output-formats/typst.html>) and the Quarto 1.4
  release post (<https://opensource.posit.co/blog/2024-01-24_1.4-release/>).
  "Quarto includes the Typst CLI so no separate installation of Typst is
  required." "Rendering or previewing this document will invoke the Typst
  CLI to create `hello-typst.pdf`, a PDF file". "Quarto 1.4 includes the
  Typst CLI, so all you need to get started creating PDFs via Typst is to
  use `format: typst`".
