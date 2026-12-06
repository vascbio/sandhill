# The reference from This Mac, for the full pipelines

Juanjose, 2026-12-06. Status: **approved by Juanjose on 2026-12-06**,
with the recommended answer to every question (760 to 767, at the end).
Built in stages 1 to 3; stage 4's real check waits for Juanjose.

The drawings, in Light and Dark (the page's own switch flips them), with
the questions:
[docs/design/ui/reference-from-mac/plan-page.html](ui/reference-from-mac/plan-page.html).

## The short answer first

**The sending itself is built and works. The two full pipelines simply
never reach it.** Download on This Mac and Send has carried the reference
for single-cell counting and the RNA-seq quick count since 2026-11-28.
The RNA-seq full pipeline and ATAC-seq's Find the peaks never got it,
for three reasons:

1. **Their failure doesn't offer it.** When the server can't download the
   reference, the background program offers only Change… and the
   continue button (`failure::reference` in
   `crates/daemon/src/quick/reads/pipeline/failure.rs`). The full
   pipelines' list of ways forward has no "download and send" at all
   (`PipelineAction` in `crates/proto/src/pipeline.rs`), and their screens
   have no such button (`Button` in
   `app/src/quick/guided/reads/pipeline/words.rs`).
2. **The server would refuse the files anyway.** The receiving end
   (`receiver` in `crates/daemon/src/quick/reads/reference/transfer.rs`)
   only accepts files listed in the **quick count's** approved review
   (`.sandhill/reads/approved.json`) and checks the quick count's own
   lock. The full pipelines keep their review in
   `.sandhill/pipeline/approved.json` and have their own lock. An ATAC-seq
   analysis has no quick count, so the server would answer "Review and
   start the count before sending its reference." An RNA-seq analysis
   that also has a quick count would get the quick count's list of files,
   which is not the pipeline's: with the smaller index it doesn't even
   include the genome.
3. **The end of the card is written for the quick count.** Its last line
   says "It will use them when counting continues.", its button is
   Continue Counting, and that button continues the quick count, not the
   pipeline (`app/src/quick/guided/reads/reference_send.rs`).

So the building is small to medium: no new way of sending and no new
screens, but one new switch on two of the server's calls, the server
reading the pipeline's review, one button, and the card's last step
wired to the pipeline. The ATAC-seq plan's line that the genome and
annotation "already" come "through Download on This Mac and Send"
(`docs/design/atacseq-plan.md`, section on the problem-region lists) was
written from what the reference folder offers in general; it was never
true for the pipeline. Plans are history, so it stays as written there;
this plan is the correction.

## Why it came up

Juanjose ran Bulk ATAC-seq (ENCODE's GM12878 and K562, human, GENCODE 50)
on his lab server on 2026-12-06. Find the peaks stopped before its first
step: the server's connections to ftp.ebi.ac.uk (port 443) are refused by
a firewall. The screen offered only Change…. He downloaded
`gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz` and
`GRCh38.primary_assembly.genome.fa.gz` on his Mac and copied them by hand
into the server's reference folder (`…/references/human-50/sources/`);
Sandhill reused them because their sizes and checksums matched.

A fix the same day (commit `50615c34`) made the failure name the site and
the files, try a refused connection three times, use each analysis's own
verb (Continue Finding Peaks, Continue Counting) and show the continue
button once the background program has stopped. That task then proposed:

> Offer it on the reference connection failure screen. Review and send
> only the missing pinned files: about 975 MB for the two human GENCODE 50
> files Find the Peaks needs, about 1.2 GB for all three. Reuse the
> existing reads-reference transfer and the cell-finding progress and
> retry flow from `008bfe1a`. The server would accept files from the
> approved pipeline review, verify their checksums, then make Continue
> Finding Peaks available.

Juanjose answered "写计划" (write the plan).

## What exists today

| Analysis | Download on This Mac and Send? | Where it shows |
|---|---|---|
| Single-cell counting | **Yes**, since 2026-11-28 (phase 3) | On a failed reference or barcode-list download, on a server (`app/src/quick/guided/reads/cells.rs`) |
| RNA-seq quick count | **Yes**, single-cell's, since 2026-11-28 | "This device couldn't reach GENCODE (ftp.ebi.ac.uk)." with Try Again and Download on This Mac and Send (`crates/daemon/src/quick/reads/failure.rs`, `app/src/quick/guided/reads/failures.rs`) |
| RNA-seq full pipeline | **No**, never built | Change… and Continue Counting only |
| ATAC-seq Find the peaks | **No**, never built | Change… and Continue Finding Peaks only |
| Cell finding (images) | Its own kind: the add-on's bundle, since 2026-12-02 (`008bfe1a`) | Under the failure, with Send Again after a stop (`app/src/quick/guided/images/bundle_send.rs`) |

**What can be reused as it is:**

- **On This Mac:** the review of what this Mac must download and its free
  space (it already takes a list of just the files wanted), the download
  as a job (jobs keep the Mac awake), and reading the checked files in
  parts.
- **The sending** (`crates/link/src/reads.rs`): parts of at most 1 MiB,
  one at a time, each confirmed by the server. After a stop or a dropped
  connection, sending again starts from the last part the server saved.
- **On the server:** each file is written to a hidden part file that only
  becomes the real file once its size and its checksum (pinned inside
  Sandhill, not sent by the Mac) agree. A wrong file is thrown away.
- **The card in the app** (`reference_send.rs`): checking both devices,
  the review, downloading, sending, stopping, and errors.
- **The pipeline's reference step** already reuses files whose sizes and
  checksums match, as Juanjose's copy by hand showed today.

## What it would send, for human GENCODE 50

Sizes as Sandhill shows them (decimal megabytes, from the pins in
`crates/daemon/src/quick/reads/reference.rs`):

| File | Size | Used by |
|---|---|---|
| `GRCh38.primary_assembly.genome.fa.gz` | 846 MB | both full pipelines |
| `gencode.v50.chr_patch_hapl_scaff.annotation.gtf.gz` | 129 MB | both full pipelines |
| `gencode.v50.transcripts.fa.gz` | 184 MB | only the quick count |

- **Only the files the server is missing, or has but they fail the
  check.** A file the server has partly received carries on from where it
  stopped.
- **ATAC-seq on a server with nothing yet** (today's case): the genome
  and the GTF, **974 MB** in all.
- **The RNA-seq full pipeline after a quick count with the smaller
  index**: the genome only, 846 MB (the GTF is there already). After a
  quick count with the full index, nothing is missing, so the failure
  can't happen.
- **All three files** would be 1.2 GB (question 762).
- The ATAC-seq extra files (problem regions, gene starts) ship inside
  Sandhill and are never downloaded, so they never need sending.
- Mouse (M39) works the same way with its own two files, 866 MB; as
  settled, it is never tested by us (Juanjose tests mouse himself).

## Which analyses get it

Both full pipelines: RNA-seq's full pipeline and ATAC-seq's Find the
peaks (question 760). They share the reference step, the failure words
and the reference folder, so one change covers both. Single-cell and the
quick count keep what they have. Both full pipelines run only on servers,
so the button always appears on a server, never on a Mac.

## On screen

The drawings show each state inside Find the peaks; Count the reads (full
pipeline) is the same with Continue Counting.

1. **The failure** gains **Download on This Mac and Send** before
   Change…, and its advice starts with it. Today's words, then the new
   ones:
   - Today: "Ask whoever runs the server to allow connections to
     ftp.ebi.ac.uk. Or put the missing reference files (…gtf.gz, …fa.gz)
     in …/sources. Sandhill reuses files whose sizes and checksums match.
     Then select Continue Finding Peaks."
   - New: "Download on This Mac and Send brings the missing files from
     this Mac (974 MB). Or ask whoever runs the server to allow
     connections to ftp.ebi.ac.uk, or put the files (…gtf.gz, …fa.gz) in
     …/sources yourself: Sandhill reuses files whose sizes and checksums
     match. Then select Continue Finding Peaks."
   - It is offered when the server couldn't download a published file
     (question 761), never for a folder problem (no room, can't write),
     where sending would fail the same way.
2. **Pressing it opens the card in place of the page**, as on Count the
   reads today: the step's title, then the card; the footer steps aside
   while the card is open and comes back with Close or Cancel.
   - First "Checking the files and free space on both devices…".
   - **The review:** this Mac (what it must download, its free space),
     the server (what is left to send, its free space), one line per file
     with its size, then Cancel and **Download and Send** (or **Send
     Files** when this Mac already has them).
   - Not enough room on this Mac: the existing line names the disk and the
     numbers, and Download and Send stays off. Not enough room on the
     server: the existing line and Choose Another Folder…, which for a
     pipeline is the review's Change… for the reference folder (a new
     review follows, since the reference folder is part of it).
3. **Downloading on this Mac:** "Downloading the checked files on this
   Mac…", the download's last line ("GRCh38.primary_assembly.genome.fa.gz:
   412 MB of 974 MB downloaded") and Stop Download.
4. **Sending:** "Sending to lab-server · 512 MB of 974 MB" and Stop
   Sending. After a stop: "Sending stopped. You can pick up from the last
   part the server received." with Close and **Send Again** (question
   764), which picks up there.
5. **When every file has arrived**, the server has already checked each
   one against its pinned checksum as its last part came in. The card
   says "lab-server checked the files against their pinned checksums.
   Continue Finding Peaks uses them." with **Continue Finding Peaks**
   (Continue Counting for RNA-seq). The run's reference step then finds
   both files ready, downloads nothing, and goes on to the BWA (or STAR)
   index.
6. **When this Mac can't reach the site either** (Juanjose's Mac once got
   a refused connection from ftp.ebi.ac.uk too), the card says:
   - "This Mac couldn't download the files." (with the failure mark), then
     this Mac's own sentence, the same words the server uses ("Sandhill
     couldn't connect to ftp.ebi.ac.uk after 3 tries while downloading
     …gtf.gz. The connection was refused.").
   - Then: "When neither device can reach ftp.ebi.ac.uk, the site may be
     turning connections away for now. Try again later or from another
     network, or download the files another way and put them in this
     Mac's reference folder (~/.sandhill/references/human-50/sources):
     Sandhill reuses files whose sizes and checksums match."
   - Buttons: Close, **Show in Finder** (this Mac's folder; question 765)
     and Try Again.
   - The site's name comes from the files' own addresses, so the words
     never depend on reading the error text.

**What is new on screen:** the button and the new advice; the card's last
line and button with the analysis's verb; the words and Show in Finder
when this Mac can't download either; and, if question 764 says so, the
card's shared words (Send Again, the server's name in place of "Server",
"has the checked files" in place of "0 B to download", and a busy dot on
the downloading and sending lines, as cell finding has). Everything else
is the card as built.

## What changes underneath

**The background program on the server** (`crates/daemon`):

- `failure::reference` adds the new way forward, "download and send", for
  a failed download of a published file (question 761 says which
  failures), and the new advice words. It already knows the two files and
  their sizes.
- The receiving end learns the full pipeline. Asked for the pipeline, it
  reads the pipeline's approved review instead of the quick count's: its
  reference folder and its two files (genome and GTF), checked against
  the pins built into Sandhill as today. It accepts only those two files,
  and only while the pipeline is not running (the pipeline's own lock):
  "Stop the pipeline on this server before sending its reference files."
- Nothing changes in how parts are written or checked.
- This Mac's download job (on This Mac, the same code) ends by writing
  its error's own sentence as its last line. It downloads through the
  same retries and words as the server, but today the job's last line is
  the error's lowest-level cause (such as the system's "Connection
  refused"), which is all the card shows after "The Mac download
  failed.".

**The protocol** (`crates/proto`, `docs/protocol.md`):

- The full pipelines' ways forward gain "download and send"
  (`PipelineAction::DownloadAndSend`).
- Two of the server's calls gain a switch saying "for the full pipeline"
  (`pipeline: true` on `reads_reference_send` and
  `receive_reads_reference_chunk`), left out when false, as
  `source_files` was added before. The server's review says back that it
  is for the pipeline, and each part sent carries the switch. If an older
  Sandhill on the server doesn't say it back, the card says "Update
  Sandhill on lab-server to send the reference for the full pipeline."
  instead of sending.
- This Mac's side needs no change: it already downloads and reads just
  the files it is asked for.

**The app** (`app/src/quick/guided/reads/`):

- The full pipelines' failure gets the button (`Button::Send` in
  `pipeline/words.rs`, drawn in `pipeline/view.rs` and `pipeline/atac.rs`).
  A reference failure saved by today's version, which names its file but
  has no "download and send", shows the button too.
- The card (`reference_send.rs`) is shared: it learns whether it is
  working for the quick count or a full pipeline, passes the switch on,
  takes its last line and button from the analysis's verb, and its
  Continue calls the pipeline's continue. Choose Another Folder… opens the
  pipeline's Change… for the reference folder.
- The full pipeline's page shows the card in place of the failure while
  it is open, and its footer steps aside, as Count the reads does.
- The drawing harness's checks (`app/src/guide/checks.rs`) get
  `pipeline-send`, `pipeline-send-run` and `pipeline-send-stop`.

## Risks

- **About 1 GB over a slow link.** Parts travel as text, a third larger
  than the files, so 974 MB takes about 22 minutes over a connection
  carrying 1 MB a second, and about 1 hour 50 minutes at 200 KB a second.
  Each part waits for the server's reply before the next, so a far-away
  server is slower still. The card shows how much has arrived; Stop and
  Send Again keep it.
- **This Mac going to sleep.** The download on this Mac is a job, and
  jobs already keep the Mac awake. The sending is not a job, so today
  nothing keeps the Mac awake while it sends (question 763). If the Mac
  sleeps or the connection drops, sending stops with an error, and Send
  Again picks up from the last part saved: time is lost, never data.
- **A download stopped on this Mac starts that file over.** Files it
  finished are kept; only the one being downloaded starts again.
- **Disk space on this Mac.** The review checks it first and refuses with
  the numbers. The Mac keeps its copy afterwards (question 766): about
  1 GB, listed in Sandhill's Files under References, with Remove.
- **Disk space on the server.** Checked in the review and again before
  each file's first part.
- **Both devices refused.** Then the site itself is likely turning
  connections away; the card says so (point 6 above).
- **A server that blocks more than EBI.** The full pipelines also need
  nf-core's pipeline, Nextflow's plugins and the tools' images. This plan
  doesn't carry those; their own failures already say what couldn't be
  fetched. Worth knowing before promising that the run will finish on
  such a server.
- **Someone presses Continue elsewhere while sending.** The pipeline then
  holds its lock, and the next part is refused with the words above; the
  run's own download meets the files already there.

## Settled decisions this adds or rewrites

Proposed words. As always, decisions are rewritten only when building,
with the date Juanjose approves.

- `docs/decisions/window.md`, the full pipeline's paragraph, after "Each
  failure has its words and one way forward (…)": "When the server can't
  download the reference, Download on This Mac and Send comes before
  Change…: single-cell's review, progress and stop, carrying only the
  genome FASTA and GTF the server still lacks. The server checks each
  against its pin; Continue Counting then uses them (Juanjose,
  2026-12-…, [the reference from This Mac](../design/reference-from-mac-plan.md))."
- `docs/decisions/window.md`, ATAC-seq's paragraph, after "The run
  resumes with Continue Finding Peaks.": "After a reference download
  fails, Find the peaks offers the same Download on This Mac and Send;
  Continue Finding Peaks then uses the checked files."
- `docs/decisions/window.md`, single-cell's phase 3 lines ("After a
  server download fails, Download on This Mac and Send reviews both
  devices…"), if question 764 is A: add "A stop keeps what the server
  received, and Send Again picks up from there; the card names the
  server."
- `docs/decisions/devices.md`, if question 763 is A, beside the jobs:
  "Sandhill keeps the Mac awake while it sends files to a server, as for
  jobs; closing the lid still puts it to sleep."
- `docs/protocol.md`: the Download on This Mac and Send paragraph gains
  the pipeline switch and the pipelines' "download and send".

## Stages, each with its tests

Each stage is checked and committed before the next.

1. **The server accepts the pipeline's files.** The switch on the two
   calls, the receiving end reading the pipeline's review, the pipeline's
   lock, "download and send" on the reference failure with the new advice,
   `docs/protocol.md`. Tests in `reference/transfer_tests.rs`: asked for
   the pipeline, the server lists only the genome and GTF and refuses the
   transcripts file; it refuses parts while the pipeline's lock is held;
   an RNA-seq analysis with a quick count gets the pipeline's files with
   the switch and the quick count's without; a part received earlier is
   picked up. The existing test that sends between two connected
   background programs (`send_over_attached_clients_resumes_and_publishes_only_verified_sources`)
   also sends with the switch on, for an analysis with only a full
   pipeline, and both files arrive and are published: the switch must
   ride on every part. The reference failure test in `pipeline/failure.rs`: the
   new way forward and words for a failed download, none for a folder
   problem. The rules for writing and checking parts don't change, so no
   new property test is needed.
2. **The full pipelines' screens reach the card.** The button, the card
   working for a pipeline, its last line and button with the analysis's
   verb, Continue calling the pipeline's continue, the footer stepping
   aside, the harness's checks. Tests in `pipeline/words/tests.rs` and
   `pipeline/tests/atac.rs`: the button for a failed download and for a
   saved failure that names its file, not for a folder problem, before
   Change…; the card's last line and button say Continue Finding Peaks
   for ATAC-seq and Continue Counting for RNA-seq; Continue resumes the
   pipeline, not the quick count; a server reply without the switch gives
   the update words.
3. **The answers to questions 763 to 766.** The shared words and busy
   dot, keeping the Mac awake while sending, the words and Show in Finder
   when this Mac can't download either, what this Mac keeps. Tests: the
   reads card's tests in `reads/tests/phase3.rs` follow the new words; a
   failed Mac download shows the error's sentence, not its lowest-level
   cause, and names the site from the files' addresses; the Mac
   is kept awake from the first part to the end, stop or error.
4. **The settled decisions and a real check.** The decisions above
   written in. Then, when Juanjose asks for a build and approves using his
   lab server: Find the peaks for the ENCODE GM12878 and K562 analysis
   (human only) with an empty reference folder chosen by Change…, so the
   server's own download is refused for real; This Mac sends the two
   files; the server checks them; Continue Finding Peaks starts.

## As built (2026-12-06)

Stages 1 to 3 are built (commits on `ghostex/c6840999`), and the
decisions above are written in with the date. What came out differently
from the plan:

- **A failed download that isn't a connection problem** (it broke off,
  or what arrived failed its checksum) gets its own advice without "ask
  whoever runs the server": "Download on This Mac and Send brings the
  missing files from this Mac (974 MB). Or put the files (…) in
  …/sources yourself: …". The size counts only the files still missing
  when the download failed. Not drawn on the page.
- **A stopped download on this Mac** now says "Download stopped. This Mac
  keeps the files it finished; Send Again downloads the rest."
- **A failed send** shows its sentence with the failure mark, tinted, as
  cell finding's does.
- **Choose Another Folder…** on the pipeline's card does what the
  pipeline's own Change… for the reference folder already does: it
  reviews the quick count again rather than the pipeline. Unchanged
  here.
- **An older server on an ATAC-seq analysis** is recognised by the
  sentence its build answers with ("Review and start the count before
  sending its reference."), since it ignores the switch.
- **Question 766** needed no code: this Mac already keeps its copy.
- **The keep-awake** is the app's own: it runs `caffeinate -i -s` while
  it sends (the download is a job, already kept awake by the
  background program).

## Not in this plan

- Carrying nf-core's pipeline, Nextflow's plugins or the tools' images
  for a server that blocks those too.
- Your Own Files: those are chosen on the device that counts, as today.
- Anything on the Start page or the `+` list (another task is changing
  the Welcome window now; nothing here depends on it).

## Questions, answered

Each had a recommendation and why; they are on the drawings page too,
with the same numbers. Juanjose answered every one on 2026-12-06 with the
recommendation.

- **Q760. Which analyses get Download on This Mac and Send for the
  reference?** I recommend **both full pipelines** (RNA-seq's full
  pipeline and ATAC-seq's Find the peaks): they share the reference step
  and its failure, so it is one change, and a server that blocks EBI
  blocks both. The other choice is ATAC-seq only.
  Juanjose, 2026-12-06: **both full pipelines**.
- **Q761. When is it offered?** I recommend **whenever the server
  couldn't download a published reference file**: it couldn't connect,
  the download broke off, or the file came back damaged (a firewall that
  rewrites secure connections does that). In every one of those, a copy
  from this Mac helps. The other choice is only when it couldn't connect,
  today's case. Folder problems (no room, can't write) never offer it.
  Juanjose, 2026-12-06: **whenever the server couldn't download a
  published reference file**.
- **Q762. What does it send?** I recommend **only the files this analysis
  needs that the server lacks** (974 MB for the genome and GTF): it is the
  least to send over a slow link. The other choice also sends the quick
  count's transcripts file (1.2 GB in all), so a later quick count on that
  server needs no download; that quick count can still send it itself
  when it needs it.
  Juanjose, 2026-12-06: **only the files this analysis needs that the
  server lacks** (the genome and GTF).
- **Q763. Keep the Mac awake while it sends?** I recommend **yes**, from
  idle sleep while sending (the download already is); closing the lid
  still puts it to sleep, and Send Again picks up. An hour's send
  otherwise stops whenever the Mac dozes off. The other choice is no:
  Send Again is enough.
  Juanjose, 2026-12-06: **yes**, keep the Mac awake while it sends.
- **Q764. Should the reference card match cell finding's?** I recommend
  **yes, for every analysis that uses it** (single-cell, both counts):
  Send Again after a stop instead of Try Again, the server's name instead
  of "Server", "has the checked files" instead of "0 B to download", and a
  busy dot on the downloading and sending lines. Today the quick count's
  failure has Try Again beside the card, and a second Try Again inside the
  card means something else (send again), which is confusing. The other
  choices are only on the full pipelines' card, or keeping today's words.
  Juanjose, 2026-12-06: **yes, for every analysis that uses it**: cell
  finding's words everywhere.
- **Q765. When this Mac can't download either, add Show in Finder?** I
  recommend **yes**: the words say to put files downloaded another way in
  this Mac's reference folder, and Show in Finder opens it, as it opens
  folders elsewhere in Sandhill. The other choice names the folder only.
  Juanjose, 2026-12-06: **yes**, with Show in Finder.
- **Q766. Does this Mac keep its copy after sending?** I recommend
  **keep it**, as single-cell and the quick count do today: about 1 GB,
  listed in Sandhill's Files under References with Remove, and ready for
  the next server. The other choice deletes it once the server has checked
  both files.
  Juanjose, 2026-12-06: **keep it**.
- **Q767. Approve this plan?** Approving takes the answers above, the
  drawings and the decisions' proposed words; building then starts with
  stage 1.
  Juanjose, 2026-12-06: **approved**.
