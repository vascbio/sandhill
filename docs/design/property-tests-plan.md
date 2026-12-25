# Property tests and invariants: what can be checked, and how

Juanjose, 2026-12-05. Status: **approved on 2026-12-05**.

- **Q656:** Approve the plan.
- **Q657 B:** Run Kani as a weekly trial, with a manual run available.
  Never run it on pushes.
- **Q658 A:** Run 256 property test cases on pushes and 10,000 in the
  weekly run.

On 2026-12-04 Juanjose asked for two things. On 2026-12-05 he chose to
start both as one plan:
- "Turn every bug we've ever fixed into a property test."
- "Find all implicit invariants, formally prove them or find
  counterexamples."

This is a plan only. It changes no code, adds no tests and installs
nothing. Nothing was built, run or tested to write it.

## Words used here

- **Example test**: today's kind of test. One chosen input, and the
  answer expected for it.
- **Property test**: states a rule that must hold for every input
  ("decoding what you encoded gives back the original") and tries
  thousands of made-up inputs. When one breaks the rule, it shrinks that
  input to the smallest failing case.
- **Cases**: how many made-up inputs a property test tries each time it
  runs.
- **Invariant**: a rule the code quietly relies on but never writes down
  ("chunk ids in a Quarto document are unique", "a file is never seen
  half-written").
- **Formal proof**: a tool checks a rule for every possible input, not
  just many. For Rust that means a bounded model checker such as Kani.
  It only fits small, self-contained functions, and only up to a size
  limit (strings of up to about eight characters, say).
- **Counterexample**: an input that breaks a rule.
- **Runtime check**: a check inside the program while it runs (an
  assertion), for rules about files, processes and timing that no test
  can try thousands of times.

## In short

- **Every bug: no, and it shouldn't be the goal.** The 1,354 commits hold
  308 fixes to code.
  - 30 (one in ten) fixed a function a property test can try with
    thousands of inputs. They point to 25 rules, and all 25 still live in
    today's code.
  - 51 fixed a single case, which one example test pins. 32 already have
    theirs; 18 get one.
  - 221 can only be checked on screen, with a real kernel or by timing.
    A property test can't reach them; their screen and real-kernel tests
    keep them covered.
  - 6 were build breaks the compiler catches.
- **All invariants: no.** "All" can't be listed. Section 3 lists the 137
  rules that matter in the six areas: 13 can be proven with a tool, 77
  checked with property tests, 45 need a check while the program runs,
  2 are out of reach. (Kani's trial kept 5 proofs; phase 5.)
- **Proofs fit a handful.** Kani was expected to prove 13 small
  functions (3.8). Most of Sandhill is async code, files, processes and
  the screen, which no proof tool takes. Recommended as a weekly trial
  (Q657). The trial kept 5 proofs on 2026-12-06: server names, the
  install script's checksums, blob names, bubblewrap's kernel and a
  run's end. The others ran out of memory or time and were removed,
  their rules left to property tests (phase 5).
- **42 suspected breaks**, found by reading, none run, each to confirm
  when building. The ones that could lose work:
  - two Quarto chunks can share an id, and with it their results;
  - pasting a copy of a chunk moves its results to the copy;
  - two unlabelled chunks with the same code: running one deletes the
    other's saved results;
  - a results folder `index.json` git can't merge is read as empty, and
    the next run deletes every other saved picture;
  - saving a linked file (an analysis's `data/` links to the person's
    own files) replaces the link with a copy.
- **The plan, in six phases:** set-up; the suspected breaks first, each
  with its test and fix; the past bugs; the other rules; runtime checks;
  a Kani trial. About 95 property tests, 18 example tests, about 45
  runtime checks and 13 proofs (5 kept after the trial, phase 5).
- **Time:** at most 3 to 5 minutes more per push when all is built
  (property tests under a minute of it, the rest integration tests),
  plus a weekly deep run that pushes don't wait for (Q658).

## 1. Is "every bug" and "all invariants" reachable?

### Every bug: no

| Of the 308 fixes to code | Fixes | Share |
| --- | ---: | ---: |
| Suit a property test | 30 | 10% |
| An example test is enough | 51 | 17% |
| Only on screen, with a real kernel, or by timing | 221 | 72% |
| A build break the compiler catches | 6 | 2% |

- **30 fixes suit a property test.** They point to 25 rules (some fixes
  share one). All 25 rules still live in today's code (section 2.1).
- **"Every bug" taken literally would add about 280 tests that can't
  test what broke.** A property test can't press a menu, wait for a
  kernel, or see a button out of place. Those fixes keep their screen
  tests and real-kernel tests, or are checked by eye.
- **Tests that don't catch real mistakes aren't the goal**, so this plan
  writes property tests for the 25 rules, and an example test for each
  single-case fix that has none (18).

### All invariants: no, but the ones that matter, yes

"All" can't be listed: every line of code relies on something. Section
3 lists 137 rules in the six areas the brief names: the ones past bugs
broke, the ones that guard results, files and saved analyses, and the
ones the brief named.

| Area | Rules | Prove | Property | Runtime | Out of reach |
| --- | ---: | ---: | ---: | ---: | ---: |
| 3.1 The daemon and its protocol | 27 | 4 | 14 | 9 | 0 |
| 3.2 File writing and journaling | 20 | 2 | 5 | 13 | 0 |
| 3.3 Sessions and kernels | 19 | 2 | 6 | 10 | 1 |
| 3.4 The Guide and pipelines | 20 | 0 | 17 | 3 | 0 |
| 3.5 The link to servers | 17 | 4 | 6 | 6 | 1 |
| 3.6 The editor, tabs and data grid | 34 | 1 | 29 | 4 | 0 |
| **All** | **137** | **13** | **77** | **45** | **2** |

- **Formal proof fits 13 (9%)**, all small functions in the protocol,
  the link and the daemon (3.8). Kani's trial kept proofs for 5 of them,
  two only in part; the rest are left to their property tests (phase
  5). Thirteen more are as small but live in the app, which a proof
  tool likely can't build; property tests try every short input there
  instead.
- **Property tests fit 77 (56%).**
- **45 (33%) need a check while the program runs**: files, processes,
  timing and real kernels.
- **2 are out of reach**: one depends on the operating system's timing,
  one on people keeping other files out of a folder.
- **42 suspected breaks** (3.7), found by reading and none run: 22
  likely, 11 possible, 8 only reported, 1 to check. Ten of them could
  lose or misplace work, or run the wrong program.

## 2. The bugs fixed so far

### How the fixes were counted

- **What was read.** All 1,354 commits from 2026-10-10 to 2026-12-05
  (the 47 merge commits left out, as their changes are in the commits
  they merge).
  - Every subject was read.
  - Bodies were read where a commit lists several changes.
  - For every fix in the first group, the files it changed were read,
    and the function it fixed was found in today's code.
- **What counts as a fix.** A commit, or one item of a commit that lists
  several, that corrects behaviour that was wrong. Features, redesigns
  Juanjose asked for, plans, moves and clean-ups are not fixes.
- **Found: 308 fixes to code, in 293 commits.**
  - Only 24 of those commits say "fix" in their subject. Most fixes are
    worded plainly ("Keep the space after the Console's prompt marks",
    "Ignore image sample sheets from a previous device").
  - Of the about 130 commits whose message says "fix" somewhere, many
    are not fixes: features ("Fix and Explain buttons"), the imaging
    Guide's cell "fixes" (a person's corrections to cell outlines), or
    plans.
  - Four commits each bundle several fixes (`5c999eb3`, `13f43cfc`,
    `d635415b`, `deec7599`). They were counted one by one, as were the
    few fixes listed inside the big October merges.
  - 17 more fixes changed only plans and drawings. They are left out of
    every count below.
- **Code that has since gone.** 43 of the 308 fixes were made in an
  earlier app: the first app (TypeScript, until 2026-11-02) or the GPUI
  app (until 2026-11-26). Fixes made in `app-next` count as today's
  code, since `app-next` became `app/`.
  - The 5 such fixes in the first group (2.1) still matter: their rule
    lives on in today's code, named in the table.
  - The other 38 protected screens that were rewritten.
- **A judgement.** Which group a fix belongs to was decided by reading
  its change. A different reader might move a few fixes between groups;
  the shape of the answer would not change.

| Group | Fixes | Share | Came with a test |
| --- | ---: | ---: | --- |
| 2.1 Suits a property test | 30 | 10% | 22 of 30 commits |
| 2.2 An example test is enough | 51 | 17% | 32 of 50 commits |
| 2.3 Only on screen, with a real kernel, or by timing | 221 | 72% | 135 of 212 commits |
| A build break (the compiler catches it) | 6 | 2% | — |
| **All fixes to code** | **308** | **100%** | |

### 2.1 Suits a property test: 30 fixes, 25 rules

Each fixed a function with a wide range of inputs, and each points to a
rule that holds for every input, not only the one that broke. Where two
or three fixes point to the same rule, one property test covers them.

| When | What went wrong | The rule its property test states | Where the rule lives today |
| --- | --- | --- | --- |
| 10-16 `c1c5d09b` | A Quarto chunk added above others took the results of the chunk below it | Adding, editing, moving or deleting a chunk never moves another chunk's results to it (suspected broken in a new form: 3.7, item 2) | `app/src/quarto_page/chunks.rs` `tie`, `tie_saved` |
| 10-31 `13f43cfc` | Most R plots showed a broken picture: base64 was read strictly, but Ark leaves the padding off and IRkernel breaks the text into lines | Every form of base64 a kernel sends (with or without padding, broken into lines anywhere) decodes to the same bytes | `crates/proto/src/lib.rs` `decode_base64` |
| 11-05 `fabcf575` | Saved notebooks kept run counts | Saving a notebook and reading it back keeps every cell's source, id and metadata, and the saved file holds no run counts | `app/src/notebook/mod.rs` |
| 11-16 `c05ca82d` | The conversation offered Open for files outside the project | A file named in a conversation opens only when it is inside the project, however its path is spelled (`..`, `~`, another folder) | `app/src/agents/view.rs` `open_reply_link` |
| 11-17 `52587e2f` | Conversation titles ran past a colon | Whatever the first message says, its title is never empty, has at most six words, and stops at a colon once it has three | `app/src/agents/chat.rs` `title_of` |
| 11-25 `345871ab` | A GeneID column of numbers wasn't read as Entrez IDs | A column of whole numbers named like a gene id reads as Entrez; one of `ENSG…` ids as Ensembl; one of symbols (TP53, GAPDH) as symbols | `crates/daemon/src/quick/recognise.rs` |
| 11-25 `479d1815` | Completion edits went out of line while typing | A completion's replacement, moved by what was typed since, still covers the word being completed | `app/src/editor/language/completion.rs` |
| 11-25 `9a386206` | Problem marks stayed after completion edits | After any edit, no problem mark points past the text or at text that changed | `app/src/editor/language/diagnostics.rs` |
| 11-26 `5c436e1e` | No packages were offered after `library(` with IRkernel | After `library(` in R, with any spacing or a half-typed name, the list offers packages | `app/src/editor/language/completion.rs` |
| 11-27 `b927d8c6` | Alignment files were taken as reads | No BAM, CRAM or SAM file is ever taken as a FASTQ read file, whatever it is named | `crates/daemon/src/quick/reads/find.rs` |
| 11-27 `fa555ff6` | A refused Python could be started | A Python the person refused is never started; a usable own Python is preferred to installing one | `app/src/quick/single_cell/python/mod.rs` |
| 11-28 `63c72693`, `d0c4f931` | A sample left out after failing showed as failed; a full disk or a mid-count failure didn't show at once | For every mix of sample states, a left-out sample never shows as failed, and a full disk or a failure shows on the page at once | `app/src/quick/guided/reads/failures.rs` |
| 11-28 `b49a011b` | Continue wasn't offered after some stops | Continue is offered after every kind of stop | `crates/daemon/src/quick/reads/pipeline/state.rs` |
| 11-29 `8c8ab0f8`, 12-02 `bd635b2f` | "1 groups", "1 seconds" | For every count, the word agrees with the number | `app/src/quick/guided/reads/atac/inputs.rs`, `app/src/quick/guided/images/review.rs` `duration_words` |
| 12-01 `7806fa4e` | Changing only the field choice dropped later steps; a pixel size of 0 wasn't read as unknown | Changing only the field choice keeps every later step; a pixel size of 0 or less reads as unknown | `crates/daemon/src/quick/images/analysis.rs`, `app/src/quick/guided/images/view/images.rs` |
| 12-01 `a4bf6e8e`, `a55e71ba` | At See-through's clearest end, muted text was hard to read | At every See-through setting, in light and dark, muted text keeps the contrast the design measured | `app/src/look.rs` |
| 12-01 `acc5e071` | Fields with the same name in two folders couldn't be told apart | Every field in an analysis gets a shown name no other field has | `app/src/quick/guided/images/words.rs` |
| 12-02 `b1056866`, `57692cdc` | The app read a hand count's square differently from how the daemon writes it; a value written as null lost the measure | Every fact the daemon writes, null included, the app reads back as written | `app/src/quick/guided/images/facts.rs` |
| 12-02 `71553f96` | QuPath files weren't matched to fields named "file · series" | Every field is matched to its own QuPath file, whatever characters its file and series names hold | `app/src/quick/guided/images/areas_run.rs` |
| 12-02 `939909de` | In a vessels-only analysis the cell steps weren't shown as skipped | In an analysis without cells, every cell step shows as skipped, whatever else is recorded | `app/src/quick/guided/images/guide.rs` |
| 12-02 `af7f2a0e` | Compare groups listed a region more than once | Compare groups lists each region once in its pairs | `app/src/quick/guided/images/facts.rs` |
| 12-02 `bfaf9bb4` | A region taken back from QuPath changed when only its ring closed | A region written for QuPath and read back is unchanged, whether or not its outline was closed | `crates/daemon/src/quick/images/qupath.rs` |
| 12-04 `bc77716c`, `94386249` | The cell map didn't fit again when its cells left the view | Whenever the positions change, the view fits the whole new map; when nothing changes, the view stays | `app/src/panes/side/cellmap/cells.rs` |
| 12-04 `9c190cc3` | Numbers lost digits on the way into the data explorer | Every number R or Python writes reaches the table, and its copy, with exactly the same value (not above 2^53: 3.7, item 3) | `crates/daemon/src/tables.rs` `cell`, `app/src/panes/side/data/mod.rs` `cell_text` |
| 12-04 `fe22fc63` | The template named exactly as typed wasn't first | The completion item named exactly what was typed comes first | `app/src/editor/language/items.rs` |

Of the 30, 22 came with an example test. The property test keeps that
example as a fixed case and checks the rule around it.

### 2.2 An example test is enough: 51 fixes

These fixed one case, or a short fixed list, where there is no wide range
of inputs to try. Made-up inputs would add nothing.

| Kind | Examples |
| --- | --- |
| A boundary | `c10a951d`: a value exactly at an alignment cutoff was reported as failing |
| A fixed list | `f653e753`: APC not read as a dye; `d8938084`: Int64 and uint8 columns not marked int; `b8f9bb1b`: `.log` files not opened as text |
| A constant or a cap | `7b969f92`: the GEO download reserve wasn't capped at 20 GB |
| A few known layouts | `c150e940`, `8bc3b587`: ipykernel not found in Debian, Ubuntu and Fedora layouts or a venv's inherited packages |
| Old saved state | `4cfd553b`: a hidden Guide saved by older builds hid the Guide |
| A short range tried in full | `ccf5e88e`: the device capsule at each of the seven interface sizes; `d0fa8dcd`: every colour pair of the palette (checking all of them is a complete check, not a sample) |
| Wording | `e70c6bcc`, `93983ded`, `76efa1b0` |
| The imaging Guide's single cases | 12 fixes, such as `2d6efd06`: a bleed-through warning carried to cells after it was corrected |

- 32 of their 50 commits came with their example test.
- 18 have none. One example test each would pin them. They are cheap,
  and phase 2 adds them (section 6).

### 2.3 Only on screen, with a real kernel, or by timing: 221 fixes

| Kind | About | Examples |
| --- | ---: | --- |
| On screen | 125 | Edit's Copy and Select All not reaching the editors, the chat box or the data explorer (6 fixes on 2026-12-04); the signature hint's place and closing (4 fixes on 2026-11-26); the wheel handed back at an output's edge; title bar alignment |
| A real kernel, a process or an outside tool | 55 | A reused process number (macOS reuses them) blocking quit (`96427e22`, `bdba1a52`, `4cf129d1`); output closed before ipykernel finished shutting down (`34296697`); OmicVerse's privacy hook lost through custom launchers (`7f4eab65`); GEO look-ups failing on NCBI's brief refusals (`49e5d15c`); R code inside the daemon (`8a12e444`, `5c999eb3`) |
| Tests that failed by timing or set-up | 40 | `5de63c3b` (two tests failed on GitHub by timing), `67654b4e` (a race in the shell terminal test), `e9fca04f` (a test that failed after midnight), `62bb0899` (tests reaching personal environments) |

About 50 of the 221, across all three kinds, were races: the program
acted before something finished, such as a Guide step shown done before
its save was acknowledged (`ae937247`) or an image run started before
the saved revision (`61b9211d`).

Property tests can't press a menu, wait for a kernel or see a button
out of place. These stay covered as they are today:
- **Screen tests and real-kernel tests.** 135 of their 212 commits came
  with a screen test (`app/tests`) or a test against a real R or Python
  kernel (`crates/daemon/tests`). They run on every push.
- **By eye.** 77 came with no test, mostly look and layout. They are
  checked with the check aid (`SANDHILL_CHECKS`) and screenshots of the
  test window, and by Juanjose.
- **Races.** Section 3 proposes runtime checks for the rules races broke
  (such as "a step shows done only after its save is acknowledged"), so
  the existing tests catch the next one while they run.

Nothing in this group becomes a property test.

## 3. Invariants

**How they were found.** By reading the code of each area the brief
names, with every rule tied to the file and line that relies on it.
"All" can't be listed: every line of code relies on something. These
are the rules that matter most: the ones past bugs broke, the ones that
guard results, files and saved analyses, and the ones the brief named.

**The four groups.**
- **Prove:** small enough for Kani to check every input up to a size
  limit. Each of these is also a property test, for inputs past that
  limit.
- **Property:** a property test, thousands of made-up inputs.
- **Runtime:** a check while the program runs (a `debug_assert!`, which
  runs in every test and is left out of the app Juanjose uses), or an
  integration test with real files, processes or kernels. Sandhill has
  no `debug_assert!` today.
- **Out of reach:** needs a person's eyes, real hardware, the operating
  system's own timing, or people's habits.

### 3.1 The daemon and its protocol

The protocol (paths under `crates/`):

| Rule | Where | Check |
| --- | --- | --- |
| Every message is exactly one line of JSON | `daemon/src/server/connections.rs:408`–`413`; `proto/src/client.rs:186`–`187`, `:922`–`923` | Property |
| Every line is valid UTF-8; one bad byte closes the whole connection, not just that request | `daemon/src/server/connections.rs:23`; `proto/src/client.rs:923` | Runtime |
| Numbers read back exactly (ids, positions, times; decimals thanks to serde_json's `float_roundtrip`) | `proto/src/lib.rs:153`, `:2554`, `:2560`; the root `Cargo.toml:22` | Property |
| Every decimal in a reply is a real number: a NaN or infinity is written as null, which can't be read back, so the whole reply fails | `proto/src/client.rs:201`; such fields in `proto/src/pipeline.rs:718`, `proto/src/imaging.rs:453`, `proto/src/guided.rs:688` | Property |
| Every request gets exactly one reply with its id (a handler that panics leaves its caller waiting: there is no time limit) | `daemon/src/server/connections.rs:84`–`98`, `:408`–`410`; `proto/src/client.rs:200` | Runtime |
| A request that can't be read, such as an unknown method from a newer app, gets an error under its own id | `daemon/src/server/connections.rs:27`–`35`; `proto/src/client.rs:98`, `:929`–`931` | Property |
| The reply's envelope reads in every app version; a line the app can't read is skipped, so a changed envelope would hang the call | `proto/src/lib.rs:2511`–`2547`; `proto/src/client.rs:964` | Property |
| A request line reaches the stream whole, even if its caller gives up halfway | `proto/src/client.rs:189`–`198` | Runtime |
| Positions come from one daemon-wide counter, so "since N" must be the last position seen for that session | `daemon/src/journal.rs:45`, `:651`, `:763`–`764`; `docs/protocol.md:775`–`776` | Runtime |
| A session's events go out in position order | `daemon/src/session.rs:1360`–`1368`; `daemon/src/server/connections.rs:378` | Runtime |
| Replaying the journal and then following live events gives each event once, in order | `daemon/src/server/connections.rs:282`–`394` | Property (a small model of the merge) |
| A subscribe's reply arrives before its replayed events | `daemon/src/server/connections.rs:207`–`208`, `:293`–`306` | Runtime |
| A replaced or ended subscription stops at once | `daemon/src/server/connections.rs:215`–`216`, `:307`–`309` | Runtime (suspected broken, 3.7) |
| Paging through history always moves forward | `daemon/src/server.rs:1095`–`1098`; `app/src/panes/bottom/console.rs:975` | Property |
| An object shaped like a saved picture's reference (`sandhill_blob`) was made by the daemon | `proto/src/lib.rs:117`–`120`; `daemon/src/blobs.rs:38` | Property (suspected broken, 3.7) |
| Fields added later are optional, so older apps and daemons still read the messages | `proto/src/lib.rs:154`–`156`, `:645`–`646` | Property, with saved samples of every older message |
| An app and a daemon that don't speak the same protocol notice it (the version in `ping` is never compared) | `proto/src/lib.rs:60`; `daemon/src/server/system_calls.rs:77` | Runtime (not checked today) |

The rules shared by the daemon and the app (outputs, base64, checksums,
URL escapes, colour codes):

| Rule | Where | Check |
| --- | --- | --- |
| Splitting a stream's text into pieces, anywhere, gives the same outputs: no text lost or doubled | `crates/daemon/src/outputs.rs:296` | Property |
| An update to a display changes only the outputs with its display id, never how many there are | `crates/daemon/src/outputs.rs:285` | Property |
| A clear that waits (`clear_output` with `wait`) clears exactly when the next output arrives, never before | `crates/daemon/src/outputs.rs:277`, `:356` | Property |
| Outputs shown live equal those replayed later, in whatever order a run's events arrive (the app rebuilds them from all the run's events, by position) | `app/src/workbench.rs:132`, `:2828` | Property |
| A result restored from the results folder gets a run id that no other file and cell can get (`sidecar:<length>:<file><cell>`) | `crates/daemon/src/outputs.rs:63` | Prove (proof removed on 2026-12-06, phase 5) |
| A snapshot taken at position N, plus the events after N, gives every output exactly once ("nothing arrives twice or not at all") | `crates/daemon/src/outputs.rs:28` | Runtime |
| Every form of base64 a kernel sends decodes to the same bytes | `crates/proto/src/lib.rs:124` | Property |
| A checksum is written as two lowercase hex digits per byte, and reads back | `crates/proto/src/lib.rs:136` | Prove (proof removed on 2026-12-06, phase 5) |
| Encoding a path for a URL and decoding it gives the path back; decoding never crashes; the old `%+A` form still reads | `crates/daemon/src/url.rs:17`–`64` | Prove (proof removed on 2026-12-06, phase 5) |
| Removing colour codes leaves no escape character, leaves text without one unchanged, and twice is the same as once | `crates/daemon/src/mcp/text.rs:130` | Prove (proof removed on 2026-12-06, phase 5) |

### 3.2 File writing and journaling

The daemon writes 103 places through its atomic writer
(`write_atomic`). A few user-visible files bypass it: the project
settings (`crates/daemon/src/projects/settings.rs:107`), its
`.gitignore` (`:128`), `chats.rs:446`, the blob store
(`blobs.rs:54`) and R's additions to the install record
(`quick/record.rs:691`, `:699`). Paths below are under
`crates/daemon/src/`.

| Rule | Where | Check |
| --- | --- | --- |
| A saved file is never seen half-written, and a crash keeps the old version | `files.rs:80`, `:139`–`157` | Runtime (suspected broken, 3.7) |
| Writing a file and reading it back gives the same text, and saving through a link changes the linked file | `files.rs:15`–`27`, `:153` | Runtime (suspected broken, 3.7) |
| A save that expects a file's time never overwrites a change made outside Sandhill | `files.rs:102`–`110`, `:153` | Runtime |
| Any file that opens can also be saved | `files.rs:139`–`143` | Property (suspected broken, 3.7) |
| A blob's bytes always hash to its name | `blobs.rs:47`–`57` | Runtime |
| A name read from a results folder's `index.json`, which travels with the project, never reaches outside its `blobs/` folder | `sidecar.rs:168`–`173`; `blobs.rs:69`–`75` | Prove (the blob store's proof kept; the results folder's removed on 2026-12-06, phase 5) |
| Journal positions rise in the order rows are written, so "everything since N" never skips one | `journal.rs:45`, `:644`–`651`, `:760`–`764` | Runtime |
| A journal position is never used twice, even after Clear History | `journal.rs:45`, `:242` | Runtime (a power cut can undo one: out of reach) |
| One file's history never holds two versions with the same text, and each text is stored once | `journal.rs:103`; `journal/file_history.rs:55`, `:92`–`104` | Runtime (the database enforces it) |
| History never goes past its limits: 30 days, 100 versions a file, 2 MB a version, 500 MB in all | `journal/file_history.rs:45`–`51`; `server/file_history.rs:30`, `:192`, `:215` | Runtime (only the size is checked when a version is added; the rest waits for tidying) |
| Tidying to 500 MB keeps the newest versions that fit, counting each text once | `journal/file_history.rs:176`–`183` | Property |
| Every picture a results folder's index names is in its `blobs/` folder | `sidecar.rs:165`–`184` | Runtime (suspected broken, 3.7) |
| Saving one chunk's results never drops another chunk's saved results | `sidecar.rs:108`, `:117`–`121`, `:176`–`181` | Property (suspected broken, 3.7) |
| A numbered free name ("results 2") never overwrites anything | `archives.rs:313`–`386` | Property for the names; Runtime for two extractions at once (suspected broken, 3.7) |
| No archive entry lands outside its folder, and one that would fails the whole extraction | `archives.rs:283`–`288` | Runtime, with crafted archives (suspected broken for `.tar.gz`, 3.7) |
| Cancel leaves nothing behind, and "stopped" means nothing was made | `archives.rs:82`–`88`, `:175`–`186`, `:256` | Runtime (suspected broken, 3.7) |
| An archive's name splits into its stem and ending on a character boundary | `archives.rs:239`–`253` | Prove (proof removed on 2026-12-06, phase 5) |
| Saving and loading the record of what Sandhill installed gives back the same entries | `quick/record.rs:67`–`118` | Property (suspected broken, 3.7) |
| Lines R adds to that record are whole and never lost | `quick/record.rs:55`–`57`, `:686`–`700` | Runtime |
| A download whose SHA-256 differs never replaces the old program | `connectors/programs.rs:250`–`296` | Runtime |

### 3.3 Sessions and kernels

| Rule | Where | Check |
| --- | --- | --- |
| A kernel that isn't the daemon's own child is known by its process number, user and start time together; on macOS it is only interrupted, after checking all three again, never killed by a saved number | `crates/daemon/src/lifecycle.rs:72`–`74`, `:136`–`162`; `crates/daemon/src/session.rs:268`–`273`, `:945`–`948` | Runtime |
| A child the daemon hasn't reaped keeps its process number, so signalling it is safe | `crates/daemon/src/session.rs:938`–`943`, `:1048`–`1059`; `crates/daemon/src/kernel.rs:488`–`492` | Runtime |
| Under bubblewrap, the kernel's recorded number is signalled only while bubblewrap still runs | `crates/daemon/src/kernel.rs:473`–`475` | Prove (as a small function of three facts) |
| When another process now holds a recorded kernel's number, anything grouped under that number belongs to the newcomer | `crates/daemon/src/lifecycle/ownership.rs:208`–`243` | Property |
| Only processes proven to be Sandhill's are ever signalled; unproven ones are only reported | `crates/daemon/src/lifecycle/ownership.rs:148`–`201`; `crates/daemon/src/lifecycle.rs:354`–`356`, `:531`–`541` | Property |
| A session id names one kernel launch for its whole life | `crates/daemon/src/session.rs:172`–`191`; `crates/daemon/src/kernel.rs:165`–`174` | Runtime |
| Every launched kernel gets a row in the journal, since Stop All lists only those | `crates/daemon/src/session.rs:174`–`191`; `crates/daemon/src/lifecycle.rs:373` | Runtime (suspected broken, 3.7) |
| The code each new kernel runs first is assumed to succeed (its reply is never read) | `crates/daemon/src/session.rs:216`–`222`, `:1392`–`1402` | Runtime |
| Waiting for a kernel to be ready never ends by itself, so every caller sets a time limit (both do today) | `crates/daemon/src/session.rs:1408`–`1439`, `:225`; `crates/daemon/src/quick/env_check.rs:485` | Runtime |
| After a failed start, the dead kernel's process group number isn't reused before it is signalled | `crates/daemon/src/session.rs:205`, `:228` | Out of reach (the operating system's timing) |
| A run finishes exactly once, and its status is "unknown" exactly when no reply came | `crates/daemon/src/session.rs:1317`–`1323` | Prove (as a small function) |
| Every event of a run carries that run's id, and the run belongs to the session that sent it | `crates/daemon/src/session.rs:1356`; no link in the journal's table, `crates/daemon/src/journal.rs:47` | Property (a model of the message handlers) |
| A kernel answers requests in order, so a reply to a later request means earlier runs ended | `crates/daemon/src/session.rs:302`–`306`, `:1292`–`1308` | Runtime, against ipykernel, IRkernel and Ark |
| Run counts never go down within a session (quiet runs repeat the last one) | `crates/daemon/src/session.rs:893`, `:1280`, `:1318`–`1320` | Runtime |
| Stopping interrupts the kernel at most once, a second after asking, and only if a run is under way | `crates/daemon/src/session.rs:1009`–`1027` | Property (as a step function; suspected broken, 3.7) |
| A session is closed only after the kernel process is gone | `crates/daemon/src/session.rs:1013`–`1043`, `:1373`–`1387` | Property |
| Output a kernel sends while it stops is journaled like any other ("never make output delivery depend on…") | `crates/daemon/src/session.rs:1013`–`1029`, `:644`–`651` | Runtime (suspected broken, 3.7) |
| Kernels are named one way everywhere ("R 4.3.3 · Ark"), from `kernel_label` | `crates/proto/src/sessions.rs:66`–`86`; `crates/daemon/src/kernelspecs.rs:281`–`290` | Property (suspected broken, 3.7) |
| A kernel's name finds the same kernel definition when it starts and when a restarted daemon takes it back | `crates/daemon/src/kernelspecs.rs:358`–`363`; `crates/daemon/src/session.rs:157`, `:310` | Runtime (suspected broken, 3.7) |

### 3.4 The Guide and pipeline state machines

| Rule | Where | Check |
| --- | --- | --- |
| "Done" means Done or Warning; Not run and Out of date both count as not done, everywhere | `app/src/quick/guided/mod.rs:92` | Property |
| Changing a step puts only the finished steps after it out of date; it and the steps before stay as they are, and doing it twice changes nothing more | `app/src/quick/guided/mod.rs:243`–`252` | Property |
| Every run that finishes a step puts the steps after it out of date (step order stands for "depends on") | `app/src/quick/guided/run.rs:647`, `:919`; `app/src/quick/single_cell/run.rs:542` | Property |
| Step ids are unique and in the Guide's order | `app/src/quick/guided/mod.rs:87`; saved as such in `crates/daemon/src/quick/guided.rs:621`–`640` | Property |
| The step that opens is the one asked for, else the first not done, else the last | `app/src/quick/guided/mod.rs:229`–`240` | Property |
| A new cutoff puts Pathways out of date only when an over-representation run exists, and always Report | `app/src/quick/guided/mod.rs:473`–`484` | Property |
| Single cell: a change puts later steps out of date only if the changed step had finished | `app/src/quick/single_cell/mod.rs:377`–`382` | Property |
| Single cell: cutoffs put steps out of date only when they differ from the last run's | `app/src/quick/single_cell/mod.rs:384`–`408` | Property |
| A failed check never leaves a step done: any failure gives Not run, else any warning gives Warning | `app/src/quick/single_cell/mod.rs:390`–`398` | Property |
| A pathway choice puts only Pathways out of date; Report stays done until Pathways runs again | `app/src/quick/single_cell/pathways.rs:81`–`92`, `:182`–`188` | Property |
| A step shows done only after the daemon confirmed it saved that exact record; edits made during a save are saved after it, and no run starts meanwhile | `app/src/quick/guided/run.rs:149`–`245` | Property, with a stand-in daemon that confirms, fails or is slow |
| Read counting: a left-out sample never shows as failed; a full disk counts for the whole run; each failure shows once, and not after its sample is done | `app/src/quick/guided/reads/failures.rs:151`–`185` | Property (suspected broken, 3.7) |
| Full pipeline: Continue is offered after every stop or failure, except while it runs or its files are being deleted | `crates/daemon/src/quick/reads/pipeline/state.rs:393`–`402`, `:522`–`530` | Property (suspected broken, 3.7) |
| Full pipeline: a sample's row shows Failed if any task failed for good, Done only when all its last steps finished and none runs, else the furthest stage reached | `crates/daemon/src/quick/reads/pipeline/state.rs:156`–`227` | Property (suspected broken, 3.7) |
| A handed-over run's rows are worked out again from what the counts or peaks hold | `crates/daemon/src/quick/reads/pipeline/state.rs:447`–`466` | Runtime |
| Every per-sample step name of the pinned nf-core release is known | `crates/daemon/src/quick/reads/pipeline/state.rs:34`–`87` | Runtime, against that release's list |
| Every saved analysis an older build wrote still loads, and saves again | `crates/daemon/src/quick/guided.rs:443`–`478` | Property, with records of every past shape |
| A save takes only version 1 records of the same kind and language, with steps in the Guide's order | `crates/daemon/src/quick/guided.rs:609`–`640` | Property |
| Every change to `analysis.json` holds its lock, and writes are atomic | `crates/daemon/src/quick/guided.rs:1782`–`1806` | Runtime |
| An imaging analysis's skipped cell steps are worked out, never stored, and never the step that opens | `app/src/quick/guided/images/mod.rs:59`–`73`; `app/src/quick/guided/images/run.rs:982`–`989` | Property |

Five of these (done-ness, outdating, which step opens, cutoffs, the
checks' outcome) are small enough to prove, but they live in the app,
which Kani can't build. With only a few steps and four states each,
their property tests can try every combination instead.

### 3.5 The link to servers

| Rule | Where | Check |
| --- | --- | --- |
| A server name is never read by ssh as an option: the check refuses a leading `-` and allows only letters, digits and `._-@[]:%`, and `--` comes before the name | `crates/link/src/ssh.rs:50`–`63`, `:196` | Prove |
| A word quoted for the remote shell reads back as exactly that word | `crates/proto/src/lib.rs:147`; used at `crates/link/src/ssh.rs:474`, `:661` | Prove (proof removed on 2026-12-06, phase 5) |
| What goes into the install and removal scripts unquoted is a constant or checked first (one of four paths, a 64-character checksum) | `crates/link/src/ssh.rs:549`–`615`, `:710` | Prove (the checksums' proof kept; the paths' removed on 2026-12-06, phase 5) |
| A script sent as `sh -c '…'` reaches `sh` unchanged under every login shell promised (sh, bash, zsh, fish, csh) | promise at `crates/link/src/ssh.rs:16`; scripts at `:474`, `:661` | Runtime (suspected broken for csh, 3.7) |
| The command that attaches holds only constants or text that passes the quoting check; a path that can't be quoted is refused | `crates/link/src/ssh.rs:730`–`758` | Property |
| The check script's output is read the same, whatever the login shell prints before it | `crates/link/src/ssh.rs:279`–`282`, `:347`–`375` | Property (suspected broken, 3.7) |
| The daemon's replies are clean apart from whole lines of noise, which are skipped | `crates/proto/src/client.rs:923`–`964` | Property |
| The installer's answer starts with the script's own output | `crates/link/src/ssh.rs:527`–`537` | Property (suspected broken, 3.7) |
| A program is replaced only by renaming, in its own folder, a fully received file whose SHA-256 matched | `crates/link/src/ssh.rs:598`–`600`, `:620`–`622`, `:646` | Runtime |
| A program and its ownership record always change together | `crates/link/src/ssh.rs:646`–`647`, `:611`–`613` | Runtime |
| The ownership record's text is the same in the Rust code, the shell script and the daemon | `crates/link/src/ssh.rs:541`–`547`, `:612`, `:710` | Property |
| A program on the server only ever comes from a checked download, and one that couldn't be checked is named | `crates/link/src/ssh.rs` `connect`; `crates/link/src/downloads.rs` `fetch`; `app/src/welcome/mod.rs` `missing_line` | Runtime (a stand-in ssh test, and a screen test) |
| A download is kept only if its size and SHA-256 match; otherwise its temporary file goes | `crates/link/src/downloads.rs:226`–`242`, `:280`–`291` | Runtime (suspected broken, 3.7) |
| A release's name keeps its downloads inside its own folder | `crates/link/src/downloads.rs:97`, `:113`–`116` | Prove (proof removed on 2026-12-06, phase 5) |
| The downloads folder holds only Sandhill's files (tidying deletes anything else in it) | `crates/link/src/downloads.rs:316`–`336` | Out of reach (a rule about people, not code) |
| A newer app never runs an older daemon | `crates/link/src/ssh.rs:89`–`139`; `crates/daemon/src/main.rs:523`–`557` | Runtime (three edges unguarded, 3.7) |
| Only the latest connect attempt for a server is applied, and reconnecting waits while one is under way | `app/src/devices.rs:245`–`256`, `:293`–`358` | Property |

- **The download rule, reworded (2026-12-06):** it read "nothing on the
  server changes until every download it needs has arrived and been
  checked". Juanjose chose B (Q707): when ty, ruff or Ark arrives damaged,
  Connect still installs sandhilld and connects, the damaged file is thrown
  away, and the server's page in Settings names what is missing and what
  that turns off until a later Connect brings it.

### 3.6 The app's editor, tabs and data grid

The editor, notebooks, tabs and the data explorer (paths under
`app/src/`):

| Rule | Where | Check |
| --- | --- | --- |
| Turning a byte offset into a language server's position and back gives the same offset, always on a character boundary | `editor/language/doc.rs:89`–`160` | Property (proof-sized) |
| UTF-16 offsets turn into byte offsets on character boundaries, and back | `editor/language/completion.rs:433`–`437`, `:693`–`694`; `editor/language/items.rs:264` | Property (proof-sized) |
| The edit found between two texts, spliced into the old one, gives the new one | `editor/colour.rs:743`–`778` | Property (proof-sized) |
| Find's matches start and end on character boundaries, whatever lower-case letters expand to | `editor/find.rs:45`–`80` | Property (suspected broken, 3.7) |
| A notebook's cells are joined by one blank line for the language server, and each server position maps to at most one cell | `editor/language/doc.rs:56`–`117` | Property |
| Completion ranges reach the editor in the caret cell's own positions | `editor/language/items.rs:150`; `editor/language/completion.rs:540`–`550`, `:665`–`668` | Property |
| The language servers count positions in UTF-16 and lines by `\n` only | `editor/language/doc.rs:1`–`5` | Runtime, against Ark and the Python server (suspected broken, 3.7) |
| Each closing bracket's colour is its opening bracket's, at the depth still open | `editor/rainbow.rs:94`–`156` | Property (proof-sized) |
| Strings, comments and R's raw strings are skipped exactly where the language's own reader skips them | `editor/rainbow.rs:27`–`129` | Property, against tree-sitter (suspected broken, 3.7) |
| A blank nobody typed into never runs, and Escape leaves no text selected | `editor/language/blanks.rs:50`–`79` | Runtime |
| A notebook's text split into lines and joined back is the same, line endings included | `notebook/mod.rs:833`–`849` | Property |
| Saving a notebook and reading it back keeps each cell's source, kind, id, metadata and unknown keys; run counts are written empty | `notebook/mod.rs:179`–`192`, `:574`–`579`, `:788`–`812` | Property |
| A `.txt` file opens as a table only when its first lines have the same number of tabs | `notebook/mod.rs:470`–`488` | Property (proof-sized; suspected broken, 3.7) |
| A file has at most one tab, either shown or put aside, never both | `workbench.rs:1072`–`1216`, `:2937`–`2938` | Property, on a model of opening, showing and closing (suspected broken, 3.7) |
| The data explorer shows each column once, pinned first, hidden ones left out | `panes/side/data/view_state.rs:101`–`133`; `panes/side/data/ui.rs:808`–`810` | Property (proof-sized; suspected broken, 3.7) |
| A copy is exactly the selected rectangle | `panes/side/data/copy.rs:67`–`121` | Property (proof-sized) |
| Copied rows are the rows shown under the current sort, filters and search | `panes/side/data/copy.rs:291`–`349` | Runtime |
| The 1,000,000-cell limit is checked before anything is read | `panes/side/data/copy.rs:285`–`290`, `:360` | Property (proof-sized) |
| A value's colour depends only on its place among all rows' values, so filters never recolour | `look/data.rs:142`–`150`; `panes/side/data/mod.rs:840`–`874`; `crates/daemon/src/tables.rs:266`–`273`, `:471`–`478` | Runtime, with R and Python sessions |

"Proof-sized" marks rules small enough for Kani that live in the app,
which Kani likely can't build (it builds only on macOS, with the nsh
toolkit). Their property tests can try every short input instead.

Quarto pages, the data explorer's numbers and copies, the cell map and
the shared formats:

| Rule | Where | Check |
| --- | --- | --- |
| A Quarto chunk's offsets are in order, on character boundaries, and its code is the text between them | `crates/daemon/src/qmd.rs:35`–`80` | Property |
| The readers of a chunk's fences and header never crash or cut a character in two | `crates/daemon/src/qmd.rs:151`–`218` | Prove (proof removed on 2026-12-06, phase 5) |
| No two chunks of a document share an id | `crates/daemon/src/qmd.rs:62`; results kept by id in `crates/daemon/src/sidecar.rs:37` | Property (suspected broken, 3.7) |
| A document with Windows line endings (CRLF) has the same chunks | `crates/daemon/src/qmd.rs:221` | Property |
| Chunks written into a document are found again with the same language, label and code | `crates/daemon/src/qmd.rs:35` | Property |
| Typing outside chunks changes no chunk's id or code | `crates/daemon/src/qmd.rs:35` | Property |
| Results stay with their chunk: unchanged text keeps every chunk's results, each result goes to one chunk at most, and adding, editing or deleting one chunk never moves another's results | `app/src/quarto_page/chunks.rs:70`–`116` | Property (suspected broken, 3.7) |
| On opening, results saved with the document's text from their run find their chunks by comparing that text with the current file: a result shows only under a chunk it can identify, and an edited chunk keeps "edited since run". Results saved without that text keep the old order (unique label, then id with the same code, then the same code for unlabelled chunks, then id); an older result under an id several chunks share needs its code and language to pick one, else Sandhill asks for a rerun | `app/src/quarto_page/chunks.rs:198`–`316`; `crates/daemon/src/qmd.rs:124`–`198`; "edited since run" in `app/src/quarto_page/results.rs:349`–`354` | Property |
| A copied block, read back as tab-separated text, gives the same cells; a single cell is its bare text | `crates/daemon/src/tables/copy.rs:26`–`81` | Property |
| Every number R or Python writes reaches the table with the same value | `crates/daemon/src/tables.rs:763` | Property (suspected broken, 3.7) |
| Undoing the kernel's escaping of a table cell gives back the cell | `crates/daemon/src/tables.rs:781` | Property |
| The cell map: turning a screen point into a map point and back gives the same point; zooming keeps the cell under the pointer in place; a fitted view shows every cell; the nearest-cell search finds what checking every cell finds; the drawing order holds every cell once | `app/src/panes/side/cellmap/cells.rs:356`–`580` | Property |
| Every field of an imaging analysis gets a shown name no other field has | `app/src/quick/guided/images/words.rs:1548` | Property (suspected broken, 3.7) |
| Sizes and durations keep their one format at every value: never 1000 or more of a unit, never "10.0s" | `app/src/units.rs:10`–`46` | Property (suspected broken, 3.7) |
| A duration is written without crashing, for every number of milliseconds | `app/src/units.rs:10` | Property (the app builds only on macOS, so not Kani) |

The row on opening Quarto documents was reworded on 2026-12-06 to
follow Juanjose's choice of 2026-12-05 that Quarto results keep the
document text from their run (`docs/decisions/editor-and-kernels.md`).

### 3.7 Rules suspected broken (to confirm when building)

Found by reading the code. None was run. Each gets its property test
first; if the test fails as expected, the fix follows with its own
example test (section 5).

1. **Two Quarto chunks can share an id.** High confidence that the ids
   collide; what the page then shows is to confirm.
   - Inputs: two chunks both labelled `setup`; or a first chunk labelled
     `chunk-2` followed by an unlabelled one, which is also given
     `chunk-2` (`crates/daemon/src/qmd.rs:62`).
   - Why it matters: results are kept by id (in the journal, the
     results folder's `index.json`, `crates/daemon/src/sidecar.rs:37`,
     and the page), so one chunk's results replace or show under the
     other's. Quarto refuses repeated labels when it renders, but
     Sandhill opens and runs such documents.
2. **Pasting a copy of a chunk moves its results to the copy.** High
   confidence (traced through the code).
   - Input: an unlabelled chunk B with code `x`. Paste a copy of B just
     above it (or change an earlier unlabelled chunk's code to `x`).
   - What happens: `tie`'s identical-code pass gives B's results to the
     first chunk found with that code, the copy. B then finds no result
     left between its neighbours and shows none
     (`app/src/quarto_page/chunks.rs:83`–`115`). The existing test of a
     new chunk above uses different code, so it passes. This is the
     2026-10-16 bug (`c1c5d09b`) in a new form.
3. **Whole numbers above 9,007,199,254,740,992 (2^53) lose their last
   digits in the data explorer.** High confidence; rarely met.
   - Input: a pandas `int64` column holding 9007199254740993.
   - What happens: the daemon reads every number as a 64-bit float
     (`crates/daemon/src/tables.rs:769`), so the table and its copy show
     9007199254740992.0. Counts, positions and gene ids are far below
     2^53; large ids or nanosecond times kept as numbers are not.
4. **Two imaging fields can show the same name.** Rare.
   - Input: `data/z/s1.tif` and `data/z/z/s1.tif` in one analysis.
   - What happens: both show as "s1 · z": the first has no folder after
     the shared part, so its own last folder is used, which is the
     other's (`app/src/quick/guided/images/words.rs:1548`).
5. **Rounding at a unit's edge breaks the one format.** Cosmetic.
   - 1,023,488 to 1,023,999 bytes show as "1000 KB": the size rounds up
     to 1000 without moving to MB (`app/src/units.rs:37`–`45`).
   - 9,950 to 9,999 milliseconds show as "10.0s", where the format says
     whole seconds from ten ("10s") (`app/src/units.rs:12`–`13`).
6. **A duration of the largest possible number crashes a test build.**
   Harmless: `(ms + 500)` overflows at `i64::MAX` in debug builds and
   wraps in the app (`app/src/units.rs:16`). A property test that tries
   the edges finds it; a fix is one line.

The areas' readings found more. Each line below was read again in the
code it cites, unless it says "reported" (taken from the area's reading,
the code only partly read again). "Likely" means the code plainly does
it; whether it shows in daily use is to confirm.

**Results and files (could lose or misplace someone's work):**

| # | What breaks | The input that should break it | How sure |
| ---: | --- | --- | --- |
| 7 | Saving one Quarto chunk's results deletes another's | Two unlabelled chunks with the same code (both `summary(TP53_counts)`): running the later one drops the earlier one's saved results (`crates/daemon/src/sidecar.rs:117`–`121`) | Likely |
| 8 | A results folder that can't be read is taken as empty | `index.json` holding git's conflict marks after a merge: the next run keeps only its own chunk and deletes every other saved picture (`sidecar.rs:108`, `:176`–`181`) | Likely |
| 9 | Saving through a link replaces the link with a copy | A file in an analysis's `data/` folder, which links to the person's own file: saving it turns the link into a plain file, and the original keeps its old text (`crates/daemon/src/files.rs:153`) | Likely |
| 10 | Two saves of one file at the same moment can mix their bytes | An autosave and an agent's edit of `TP53_dge.ipynb` at once share one temporary file (`files.rs:139`–`143`) | Possible (callers not checked) |
| 11 | A file whose name is very long can't be saved | A name over about 235 bytes: its temporary name passes macOS's 255-byte limit (`files.rs:139`–`143`) | Likely; rare |
| 12 | Project settings can be left cut off | A crash while writing them: they are written in place, not through the atomic writer (`crates/daemon/src/projects/settings.rs:107`, `:128`) | Possible |
| 13 | A results folder can name a picture it no longer has | A crash between deleting unused pictures and writing the new index (`sidecar.rs:176`–`184`) | Possible |
| 14 | A half-made archive can stay; a late Cancel says "stopped" but keeps the archive | Compressing writes straight into the final name, so a stopped daemon leaves part of `results.zip`; a Cancel after the last read is reported as stopped (`crates/daemon/src/archives.rs:82`–`88`, `:175`–`186`) | Likely |
| 15 | A `.tar.gz` entry that reaches outside is skipped, not refused | `TP53.tsv` and `../GAPDH.tsv` in one archive: it reports success without `GAPDH.tsv`, where Juanjose's rule says the whole extraction fails (`archives.rs:287`) | Reported (from the tar library's known behaviour) |
| 16 | Two extractions into one folder can replace each other's file | Two archives each holding one `GAPDH.tsv`, extracted at once: both see the name as free (`archives.rs:296`–`302`) | Possible |
| 17 | The record of what Sandhill installed changes a place with a tab or line break in it | Such a place reloads with spaces, so removing it misses it (`crates/daemon/src/quick/record.rs:112`) | Likely; rare |

**Kernels and sessions:**

| # | What breaks | The input that should break it | How sure |
| ---: | --- | --- | --- |
| 18 | Stopping a busy kernel loses the output the stop causes | Stop during `while True: print("GAPDH")`: the interrupt's traceback is never read or journaled; the stop loop only waits (`crates/daemon/src/session.rs:1013`–`1029`) | Likely |
| 19 | Stop All shows a kernel's definition name ("ark", "python3") instead of "R 4.3.3 · Ark" | Any kernel in Settings → Resources and Storage (`crates/daemon/src/lifecycle.rs:394`, shown as is in `app/src/welcome/resources.rs:663`) | Likely (against the kernel names in `docs/decisions/editor-and-kernels.md`) |
| 20 | A kernel can run that Stop All never lists | The disk fills just after a kernel starts: it is launched before its journal row is written, and nothing stops it (`session.rs:174`–`191`) | Likely; rare |
| 21 | Output printed after a run finished misses the results folder | A timer that prints `TP53` a second later: journaled, but after the results were saved (`session.rs:1340`–`1357`) | Possible |
| 22 | After a daemon restart: a stop can interrupt an idle kernel, the Ark flag can be lost, a session from an older build trusts whoever holds its process number now | (`session.rs:271`–`300`; `kernel.rs:45`–`47`; `kernelspecs.rs:167`–`172`) | Reported |

**The Guide and pipelines:**

| # | What breaks | The input that should break it | How sure |
| ---: | --- | --- | --- |
| 23 | A sample's stage in the full pipeline steps back | QualiMap (Measuring quality) finishes while Salmon (Counting) still runs: the row drops back to Counting (`crates/daemon/src/quick/reads/pipeline/state.rs:206`–`216`) | Likely |
| 24 | A left-out sample is still named as failed | Its row is Failed, its failure is known and it is left out: the footer says it failed (`app/src/quick/guided/reads/failures.rs:587`–`594`); the test for the fix removed the row by hand | Possible |
| 25 | No Continue after a very early stop | A run with no start time and no job stays at Starting (`crates/daemon/src/quick/reads/pipeline/state.rs:393`) | Possible |
| 26 | Two different rules choose the step that opens | A vessels-only analysis with Image quality done: Find the cells, a skipped step, opens (`app/src/quick/guided/mod.rs:229`, `:255` against `images/run.rs:982`) | Possible |
| 27 | Older records: a step added since sits Not run between done steps; a record with a repeated step loads but can't be saved; an edit made during a failed save is dropped | (`crates/proto/src/guided.rs:94`–`104`; `crates/daemon/src/quick/guided.rs:621`–`640`; `app/src/quick/guided/run.rs:236`–`238`) | Reported |

**The link to servers:**

| # | What breaks | The input that should break it | How sure |
| ---: | --- | --- | --- |
| 28 | A server's system goes unread, and the installed daemon runs without its checksum being compared | A startup file that prints text without a line break (a title escape in `~/.zshenv`): the first line becomes `…os=Linux`, so no build matches and the installed `sandhilld` runs as it is; the ARM refusal is skipped too (`crates/link/src/ssh.rs:82`, `:138`, `:347`–`375`) | Likely |
| 29 | Installing the daemon fails for csh and tcsh users | A tcsh login shell, still the default on some university servers: the many-line quoted script likely stops with "Unmatched '." Tests only use `sh` (`ssh.rs:474`; `crates/link/tests/ssh.rs:72`–`76`) | Reported (from how csh reads quotes) |
| 30 | Two connections downloading the same server file at once break each other | Two new Linux servers connecting together share one temporary name (`crates/link/src/downloads.rs:230`–`240`) | Likely; rare |
| 31 | Version checks have gaps | No build for a server: any installed daemon runs; the protocol version in a ping is never compared; an empty build id accepts any older daemon (`ssh.rs:138`–`139`; `crates/daemon/src/main.rs:545`) | Reported |
| 32 | `docs/design.md` says reconnecting backs off; no code by that name was found | (`docs/design.md:76`) | To check |

**The protocol:**

| # | What breaks | The input that should break it | How sure |
| ---: | --- | --- | --- |
| 33 | An ended subscription can keep sending | Subscribe from position 0 to a session with about 5,000 events, then unsubscribe at once: the replay loop has no pause where stopping can take effect, so the rest of its pages still go out (`crates/daemon/src/server/connections.rs:351`–`370`) | Reported |
| 34 | Two sessions saving the same picture at once can lose one event | Two sessions showing the identical GAPDH plot at once share the picture's temporary file (`crates/daemon/src/blobs.rs:50`–`55`) | Possible |
| 35 | A kernel's own output can pass for a saved picture's reference | An output `{"application/json": {"sandhill_blob": "<64 hex>", "size": 3}}` reaches the app untouched (`crates/proto/src/lib.rs:117`–`120`) | Likely that it passes; what the app then does is to check |
| 36 | A decimal that isn't a number fails a whole reply | A mean that is NaN in the reads comparison (`crates/daemon/src/quick/reads/compare.rs:308`) is written as null and can't be read back | Reported |

**The editor, notebooks and the data explorer:**

| # | What breaks | The input that should break it | How sure |
| ---: | --- | --- | --- |
| 37 | Bracket colours go wrong for the rest of a Python file | Python 3.12's quotes inside an f-string: `label = f"{gene}{"(" if paired else ""}"`; the `(` counts as never closed (`app/src/editor/rainbow.rs:27`–`39`, `:109`–`116`) | Likely |
| 38 | A two-line tab-separated `.txt` without a final line break opens as plain text | `gene⇥TPM` then `TP53⇥12.5`, no last line break: the last line is dropped as if a preview had cut it (`app/src/notebook/mod.rs:471`) | Likely (whether it is meant is to ask) |
| 39 | Find misses a Greek final sigma | A search for "ΑΣ" (any case) in "ΑΣ": the query and the text are lower-cased in two different ways (`app/src/editor/find.rs:45`, `:56`) | Likely; rare |
| 40 | A lone carriage return moves the language server's marks | A cell holding `TP53 <- 1` and `GAPDH <- mean(` split by a lone `\r`: the server counts a line there, Sandhill doesn't (`app/src/editor/language/doc.rs:61`, `:133`–`160`) | Possible; rare |
| 41 | A pinned column can show twice | A pandas table with two pinned columns both named `TP53`, then one dropped: both pins map to the same column (`app/src/panes/side/data/view_state.rs:101`–`133`) | Possible |
| 42 | One file can open in two tabs | The same file reached as `Results/TP53.ipynb` and `results/tp53.ipynb` on the Mac's case-blind disk (`app/src/workbench.rs:1072`, `:1176`) | Reported (callers not traced) |

**In all: 42 suspected breaks**: 22 likely, 11 possible, 8 only
reported and 1 to check. None was run. The ones that could lose or
misplace work, or run the wrong program, come first in phase 1: 1, 2,
7, 8, 9, 10, 14, 15, 18 and 28.

### 3.8 What a proof tool would prove

Kani fits the small, pure functions below, each checked for every input
up to a size limit (six to eight characters or bytes). They sit in the
protocol, the link and the daemon; the app builds only on macOS, and
Kani's action runs on Ubuntu. Each also gets a property test for longer
inputs.

| Proof | Where |
| --- | --- |
| A checksum's hex has two lowercase digits per byte and reads back (proof removed on 2026-12-06, see phase 5) | `crates/proto/src/lib.rs:136` |
| A word quoted for the shell reads back as exactly that word (proof removed on 2026-12-06, see phase 5) | `crates/proto/src/lib.rs:147` |
| URL escapes: checking and decoding never crash; strict decoding of an encoded path gives it back (proofs removed on 2026-12-06, see phase 5) | `crates/daemon/src/url.rs:25`–`64` |
| Removing colour codes leaves no escape character, and text without one is unchanged (proof removed on 2026-12-06, see phase 5) | `crates/daemon/src/mcp/text.rs:130` |
| The Quarto fence readers never crash or cut a character in two (proof removed on 2026-12-06, see phase 5) | `crates/daemon/src/qmd.rs:151`–`218` |
| A restored result's run id is never shared by two different file and cell pairs (once that line is its own small function; proof removed on 2026-12-06, see phase 5) | `crates/daemon/src/outputs.rs:63` |
| A server name that passes the check never starts with `-` and holds only letters, digits and `._-@[]:%` | `crates/link/src/ssh.rs:50` |
| What the install and removal scripts hold unquoted is one of their four paths or a 64-character checksum (the checksums' proof kept; the paths' proof removed on 2026-12-06, see phase 5) | `crates/link/src/ssh.rs:549`–`615` |
| A release's name keeps its downloads inside its own folder (proof removed on 2026-12-06, see phase 5) | `crates/link/src/downloads.rs:97`, `:113`–`116` |
| A saved picture's name from a results folder never reaches outside `blobs/` (64 lowercase hex characters, checked before use; the blob store's proof kept, the results folder's removed on 2026-12-06, see phase 5) | `crates/daemon/src/blobs.rs:69`–`75` |
| An archive's name splits into stem and ending on a character boundary (proof removed on 2026-12-06, see phase 5) | `crates/daemon/src/archives.rs:239`–`253` |
| Under bubblewrap, the kernel's recorded number is signalled only while bubblewrap runs (once that choice is its own small function) | `crates/daemon/src/kernel.rs:473`–`475` |
| A run finishes exactly once, "unknown" exactly when no reply came (once that choice is its own small function) | `crates/daemon/src/session.rs:1317`–`1323` |

That is 13 proofs. Three need a few lines moved into a function of their
own first, with no change in behaviour. Kani's trial ended with 5 proofs
on 2026-12-06 (phase 5).

Another 13 rules are just as small but live in the app: three of the
editor's offset conversions, bracket depth, the `.txt` table check, the
data explorer's column order, copy rectangle and cell limit, and five of
the Guide's (done-ness, outdating, the step that opens, cutoffs, the
checks' outcome). Kani likely can't build the app, so their property
tests try every short input instead.

## 4. Tools

### 4.1 Property tests: proptest

| | proptest | quickcheck |
| --- | --- | --- |
| Licence | MIT OR Apache-2.0 | MIT OR Unlicense |
| In `Cargo.lock` today | No | No |
| In `app/Cargo.lock` today | No | No |
| Rust it needs | 1.88 or later (version 1.12.0) | 1.85 or later |
| Shrinks a failing input | Yes, by itself | Yes |
| Keeps failures for the next run | Yes: `proptest-regressions/` files, meant to be committed | No |
| Cases per run | 256 by default; `PROPTEST_CASES` changes it | 100 by default |

**Recommended: proptest**, because it keeps every failure it finds and
replays it on later runs (section 5).
- **Licence.** Both are GPL-3.0-compatible.
- **What it brings.** Most of proptest's own libraries are already in
  both lock files (`rand` 0.10, `chacha20`, `regex-syntax`, `tempfile`,
  `bitflags`, `num-traits`). About eight small ones would join each, as
  test-only dependencies: proptest itself, `bit-set`, `bit-vec`,
  `rand_xorshift`, `unarray`, and `rusty-fork` with `quick-error` and
  `wait-timeout`. Leaving out proptest's `fork` and `timeout` features
  drops the last three (decided when building; to confirm then).
- **What ships: nothing changes.**
  - Test-only dependencies never enter the app or the daemon, the
    static Linux build of the daemon (musl, built with
    `cargo zigbuild`) included.
  - `notices/about.toml` already leaves test-only dependencies out of
    the notices (`ignore-dev-dependencies = true`).
- **Installs nothing.** Cargo fetches it like any library.
- **Rust 1.97.** Fine: it needs 1.88.
- **GitHub.** It runs inside the existing `cargo test` steps, in the
  jobs that run today.

### 4.2 Proofs: Kani, as a trial

| | Kani |
| --- | --- |
| Licence | MIT OR Apache-2.0 |
| The checker underneath | CBMC, under the 4-clause BSD licence (it has an advertising clause, so it isn't GPL-compatible) |
| Install | `cargo install --locked kani-verifier`, then `cargo kani setup`, which downloads Kani's compiler and what it needs into `~/.kani` |
| Its Rust | Its own pinned nightly Rust, not Sandhill's Rust 1.97 (its install guide doesn't say; to confirm when building) |
| Computers | Linux (x86-64), Intel Macs, Apple-silicon Macs |
| GitHub | An official action, `model-checking/kani-github-action`, on Ubuntu |
| What it can't check | Threads and async code; inline assembly; panics that unwind. Floating point works but is slow, and functions like `sin` are approximated. Loops need a bound. |

- **The licence question.** CBMC's licence matters only for code
  Sandhill ships or takes in. Kani and CBMC would run only in GitHub's
  checks: they never ship, never link into Sandhill and leave no code in
  it. `docs/decisions/licences.md` would say so (section 9).
- **Rust 1.97.** Kani checks with its own compiler, so Sandhill's code
  must also compile with Kani's Rust. Sandhill uses recent language
  features (such as `if let … && let …` chains), so this is the first
  thing the trial checks (to confirm when building).
- **The static Linux build.** Untouched. Kani builds its own copy only
  to check it.
- **Where it fits.** A handful of small, pure functions in the protocol,
  the link and the daemon (section 3.8). Most of Sandhill is async
  code, files, processes, JSON and the screen, which Kani can't take.
  The app is left out: it builds only on macOS, and Kani's action runs
  on Ubuntu.
- **Where it runs.** On GitHub's Ubuntu, weekly and by hand, never on
  every push. Nothing to install on Juanjose's Mac.

**Other tools, not proposed.**
- **Creusot, Prusti, Verus:** they need the code rewritten with proof
  notes, or a different compiler. Far too heavy for Sandhill.
- **Miri:** not a proof tool. It finds undefined behaviour in `unsafe`
  code. Sandhill's 244 lines with `unsafe` are calls into macOS and the
  C library (signals, disk space, windows), which Miri can't run.
- **TLA+:** checks a model of a design, not the Rust itself. It would fit
  the reconnect-and-replay design, but proves the model, not the code.
- **quickcheck** (above): no saved failures.

### 4.3 What the checks gain in time

Today three jobs run side by side after each push:
- **Linux** (`ci.yml`): format and clippy, then `cargo test --workspace`
  with Python, IRkernel and Ark;
- **macOS** (`ci.yml`): `cargo test --workspace`;
- **Mac app** (`mac-app.yml`): builds the daemon and the app, the app's
  checks and tests, the server builds and the bundle. The app's checks
  compile without debug information and log free disk space before and
  after. On 2026-12-17, a fresh local build of all 80 test programs used
  21.6 GiB where it had used 30.5 GiB. The failed run on that date had
  filled the disk with an estimated 26–30 GiB of active app build files.
  The GitHub-hosted job also removes the unused Android SDK before
  restoring the cache and logs free space before and after the cleanup.

The 45 minutes is the longest of the three. Property tests run inside
the same `cargo test` steps: the daemon's, the protocol's and the
link's in both workspace jobs, the app's in the Mac app job.
- **Compiling proptest:** about half a minute to a minute per job the
  first time, then kept by the build cache (`Swatinem/rust-cache`).
- **Running:** 256 cases of a pure function take well under a second. About
  95 property tests at 256 cases take under a minute of computer time,
  spread over the test threads.
- **Tests that touch real files** (atomic writing, archives) keep each
  case small so both runs stay practical.
- **Property tests: under 2 minutes more per push the first time, under
  a minute after.** This is what Q658 decides.
- **Integration tests** for the runtime rules (phases 1 and 4): about 2
  to 4 minutes more, a few of them with real kernels. They aren't
  property tests, so Q658 doesn't change them.
- **In all: at most 3 to 5 minutes more per push**, about a tenth of
  today's 45 (section 6). To be measured when building, before and
  after, as the cell map's step 0 measured its frame rates.

**A weekly deeper run**, a new workflow named Deep checks
(`.github/workflows/deep-checks.yml`: GitHub's schedule, on `main`, and
by hand):
- every property test at 10,000 cases: the daemon's, the protocol's and
  the link's on Linux, the app's on a Mac (the app builds only on
  macOS): about 5 to 15 minutes each, side by side;
- Kani's proofs, if Q657 says yes: about 10 to 20 minutes, its set-up
  included.

It runs on its own, so pushes don't wait for it. A failure there is
reported like any other.

## 5. "Without breaking anything"

- **Case counts.** Every property test inherits proptest's case count.
  Pushes use its default of 256. Deep checks sets
  `PROPTEST_CASES=10000` for weekly and manual runs. Leave `cases`
  at its inherited value when changing other test settings.
- **Every new test or proof passes on today's code** before it is
  committed, or comes with a fix in the same set of commits. The checks
  stay green after every commit.
- **A counterexample found while building:**
  1. It is reported to Juanjose in plain words, with the shrunk input
     (human gene names wherever data is needed).
  2. A small, clear bug is fixed with its own example test, holding the
     shrunk input. A fix that changes behaviour Juanjose decided waits
     for his answer, with a short plan; until then its failing test is
     marked `#[ignore]` with the reason, so the checks stay green.
  3. The shrunk input is kept as a fixed case: as that example test,
     and in proptest's committed `proptest-regressions/` file. The file
     keeps the random seed, which can stop reproducing the input when
     the test's input maker changes, so the example test is the copy
     that lasts.
  4. A property test that fails because its rule was wrong, while the
     code is right, is corrected, and so is the rule's wording in this
     plan.
- **No flaky tests.** Property tests check pure functions, so a failure
  is a real finding, never timing. Those that touch real files use
  their own temporary folders (`common::tempdir()` in the daemon's
  tests).
- **No kernels, no personal environments.** None of the property tests
  needs R, Python or a kernel. Example data uses human gene names.

## 6. Phases

Most value first: the rules that may already be broken, then the
readers and writers that guard results and files, then the past bugs,
then the rest. Each phase is its own set of commits, with every check
green after each one. Times are per push, with Q658 A.

| Phase | What | Tests or checks | Time added per push |
| --- | --- | --- | --- |
| 0 | Set-up: proptest as a test-only dependency of the protocol, the daemon, the link and the app; case counts; the Deep checks workflow; the checks' time measured before and after | none | about 1 minute the first time (compiling proptest), seconds after |
| 1 | The 42 suspected breaks (3.7), the ten that could lose work or run the wrong program first: a test for each, then its fix with its own example test, one commit each | about 26 property tests and 16 integration tests | 1 to 2 minutes |
| 2 | The past bugs' 25 rules (2.1) not already in phase 1, and an example test for each of the 18 single-case fixes that have none (2.2) | 23 property tests, 18 example tests | about 15 seconds |
| 3 | The other property-test rules of section 3, area by area | about 45 property tests | about 30 seconds |
| 4 | Runtime checks: `debug_assert!` lines and integration tests for the rules marked Runtime that phase 1 didn't reach | about 30 checks | 1 to 2 minutes |
| 5 | The Kani trial, only with Q657 B: first, does Kani's Rust build the protocol, the link and the daemon? Then the 13 proofs of 3.8 | 13 proofs (5 kept after the trial, see below) | none (10 to 20 minutes in the weekly run) |
| **All** | | **about 95 property tests, 18 example tests, about 45 runtime checks, 13 proofs (5 kept)** | **3 to 5 minutes at most** |

- **Phase 1's fixes.** A fix that changes something Juanjose decided
  waits for his answer, as section 5 says: how chunk ids are made
  (`docs/design/done/quarto-page-plan.md`), what a late Cancel keeps
  (`docs/decisions/files.md`), whether a two-line `.txt` opens as a
  table (`files.md`), and whether saving a linked file in `data/` writes
  to the person's own file or asks first (`docs/decisions/devices.md`,
  analysis links). The others make the code do what a settled decision
  already says (a `.tar.gz` entry reaching outside fails the whole
  extraction; kernels have one name everywhere), or are small fixes he
  asks for by approving this plan.
- **Integration tests** use the real kernels the checks already install
  (Python, IRkernel, Ark), a stand-in `ssh` like the link's tests, and
  human gene names in every example.
- **Where the time lands.** The 3 to 5 minutes is the sum over the jobs.
  Most falls in the two workspace jobs, which run beside the Mac app
  job; if the Mac app job stays the longest, a push may take no longer
  at all. Phase 0 measures this.
- **Pushes.** Each phase is committed on its own branch and pushed only
  when Juanjose asks.

### Phase 0 local timings (2026-12-05)

Wall-clock seconds on Apple silicon with Rust 1.100.0. Each clean run
started with an empty Cargo build directory. The warm run reused that
directory. The app tests used the workspace's debug test daemon.

| Command | Before, clean | Before, warm | After, clean | After, warm |
| --- | ---: | ---: | ---: | ---: |
| `cargo test --workspace` | 467.93 | 305.73 | 473.54 | 310.38 |
| `cargo test` in `app/` | 555.17 | 237.58 | 552.83 | 237.91 |

All eight runs used the dedicated test Python and excluded local
dataset, mouse, and R package install or restore checks. The workspace
reported 851 passed, 2 ignored and 15 filtered per run. The app reported
820 passed and 3 filtered per run. These timings cover phase 0 setup
with zero property tests. GitHub timings come from the next push.

### Phase 5: the proofs after their second run (2026-12-06)

The second Kani run (Deep checks, Kani proofs only, on b0ca1928) proved
2 of the 17 proofs: a run's end and bubblewrap's kernel, in about half a
minute each. Six ran out of time, eight ran out of memory or probably
did, and blob names read "Failed" although no check had failed. Kani
can't run on Juanjose's Mac, so what follows was read from the logs and
the code, not measured. The Kani code was type-checked with a stand-in
for Kani's library, and every normal check passes.

**What made them heavy.** Kani unrolls each loop whose end depends on
the input up to the proof's unwind limit, and a loop inside such a loop
multiplies. Cutting the sizes alone hadn't been enough, so the heavy
code was cut out instead:
- Rust's formatting (`format!`, `write!`): `hex`, `shell_quote`,
  `restored_run_id` and the install script's text used it. The first
  three now build their text directly, with the same result (each
  property test compares it with the old way); the install proofs now
  check only the script's input check.
- A text search for each character, a loop within a loop: a server
  name's marks, the colour codes' escape.
- Cutting a text with `[..]` where the cut could fail: the standard
  library builds a failed cut's panic message with loops of its own.
  The proofs' inputs now cut with `get`, and `path_for` with
  `split_at_checked`.
- Reading a path's parts (`parent`, comparing paths): the results
  folder rule now compares the path's bytes.

**The verdict.** Kani 0.68 says FAILED when a check's status is ERROR,
CBMC's solver having stopped on it without an answer (most often for
memory), and counts such a check neither failed nor passed. Blob names'
"0 of 1830 failed" was that, and the workflow read it as "Kani found an
input that breaks the rule". It now reads it as "Not checked: CBMC's
solver stopped with an error, most likely out of memory, so some checks
have no answer (not a bug)", and "Failed" needs a failed check. The
warning about unsupported constructs in the logs (`caller_location`,
foreign functions) comes from compiling the whole crate and appears for
the two proofs that passed too, so it said nothing about blob names; a
construct reached for real still reads "Not checked: the proof reaches
code Kani doesn't support". Kani's output is now regular, not terse:
the log keeps CBMC's sizes and times, how it stopped and every check's
status, and a proof not proved gets "Where CBMC was" under its verdict.
All 17 verdicts of the second run come out the same from the new rule,
blob names apart.

| Proof | Second run | Now |
| --- | --- | --- |
| Checksum hex | Every run of up to 4 bytes; probably out of memory (14 of 30 minutes) | The same; `hex` looks each digit up instead of formatting it |
| Shell quoting | Every word of up to 3 bytes; probably out of memory (5 of 60) | The same; `shell_quote` builds the word a character at a time instead of `format!` and `replace` |
| Server names | Up to 6 bytes, unwind 10; out of time (30) | Up to 4 bytes, unwind 6; `Destination::parse` matches the marks directly |
| Install script paths | ASCII targets up to 24 characters, unwind 66; probably out of memory (30 of 60) | The same sizes; checks `install_component`, the script's input check now in a function of its own, so the script's text (some 50 parts of `format!`) is out of reach. The property test checks the script is written exactly when that check passes |
| Install script checksums | ASCII checksums of 63, 64 and 65 characters cut from one text, unwind 66; probably out of memory (30 of 60) | Each length its own text, nothing cut; checks `install_component` |
| Release names | Up to 6 bytes, unwind 9; probably out of memory (10 of 30) | Up to 3 bytes, unwind 7 |
| Colour codes | Up to 6 bytes, unwind 8; out of time (30) | Up to 4 bytes, unwind 6; the rule looks for the escape byte by byte |
| Restored run ids | File and cell of up to 3 bytes each, unwind 10; out of time (30) | Up to 2 bytes each, unwind 10; the id is built with `push_str` and the length's `to_string`, which since Rust 1.89 doesn't format, and read back with `split_at_checked` |
| Blob names | ASCII names of 63, 64 and 65 characters cut from one text, unwind 66; the solver's error (3 of 30) | Each length its own text; `path_for` splits with `split_at_checked` |
| Results folder names | The same, unwind 67; probably out of memory (11 of 60) | Each length its own text, unwind 66; the path is compared as bytes (folder, `/`, name) |
| Archive names | Up to 8 bytes, unwind 10; probably out of memory (2 of 30) | Up to 5 bytes, unwind 7; the ending is compared in place, not through a lower-case copy. ".tar.gz" (8 bytes with a stem) is left to the property test |
| URL decoding never crashes, URL old plus form, URL path round trip | Up to 5 bytes; 2 + 2 around a hex digit; up to 3; all out of time (30) | Removed, their rules left to the property tests: the rules are the heavy code themselves (percent-encoding's formatting, UTF-8 decoding with replacement, the search for "%+") |
| Quarto fence readers | A line of up to 6 bytes with another of up to 3; probably out of memory (31 of 60) | Removed, its rule left to the property test: the readers are many text searches and Unicode trimming, which no smaller size leaves out |
| A run's end, bubblewrap's kernel | Proved | Unchanged |

That left 13 proofs, one job each. The guess of which were least sure
to fit (archive names, colour codes, release names, then server names
and restored run ids, whose loops within loops are in the code they
prove) was only half right: the third run proved server names, while
checksum hex, the install script's paths and results folder names ran
out of memory although their heavy parts were gone.

Juanjose kept the rewritten shipped code that lets these proofs fit
(`hex`, `shell_quote`, `restored_run_id`, `BlobStore::path_for`,
`Destination::parse` and the `install_component` split), each giving the
same output as before, rather than removing those proofs (2026-12-06,
question 741: "保留", keep).

### Phase 5: the third run, and eight proofs removed (2026-12-06)

The third Kani run (Deep checks, Kani proofs only, on 0c4bd75a,
https://github.com/vascbio/sandhill/actions/runs/47696354828) proved 5
of the 13 proofs. None of the other 8 found an input that breaks its
rule: seven ran out of memory (CBMC's 12 GiB) and one ran out of time.
The verdicts read each job right.

| Proof | Third run (of its limit, in minutes) | Now |
| --- | --- | --- |
| Server names | Proved in 1m 40s (of 30) | Kept: every name of up to 4 bytes, unwind 6 |
| Install script checksums | Proved in 33s (of 60) | Kept: ASCII checksums of 63, 64 and 65 characters, unwind 66 |
| Blob names | Proved in 3m 19s (of 30) | Kept: ASCII names of 63, 64 and 65 characters, unwind 66 |
| Bubblewrap's kernel | Proved in 23s (of 15) | Kept |
| A run's end | Proved in 24s (of 15) | Kept |
| Checksum hex | Out of memory after 10m 28s (of 30) | Removed |
| Shell quoting | Out of memory after 25m 8s (of 60) | Removed |
| Install script paths | Out of memory after 51m 36s (of 60) | Removed |
| Release names | Out of memory after 1m 21s (of 30) | Removed |
| Colour codes | Out of time (30 minutes) | Removed |
| Restored run ids | Out of memory after 4m 47s (of 30) | Removed |
| Results folder names | Out of memory after 12m 10s (of 60) | Removed |
| Archive names | Out of memory after 1m 30s (of 30) | Removed |

Juanjose's answer (2026-12-06, question 781: "现在就去掉这 8 个", remove
these 8 now): the eight were removed with no further attempt to shrink
them. Their jobs left Deep checks, their harnesses left the code, and so
did the Kani-only helpers no proof used any more (`every_ascii_text` in
the link, `every_text` in the daemon, and the protocol's own
`every_text`). The protocol has no Kani code left. Its rules, and those
of the release names, colour codes, restored run ids, results folder
names and archive names, are now built only for `cargo test`.

Each of the eight rules already had a property test that calls the same
rule function, so none was added. Pushes try 256 cases and Deep checks
10,000:

| Rule | Property test |
| --- | --- |
| Checksum hex | `a_checksums_hex_has_two_lowercase_digits_per_byte_and_reads_back` (`crates/proto/src/rules.rs`), which also compares `hex` with formatting |
| Shell quoting | `a_word_quoted_for_the_shell_reads_back_as_that_word` (`crates/proto/src/rules.rs`), which also reads each word back through a real `/bin/sh` |
| Install script paths | `the_install_script_takes_only_its_four_paths_and_lowercase_checksums` (`crates/link/src/ssh.rs`), paths and checksums together |
| Release names | `a_release_name_stays_in_its_folder` (`crates/link/src/downloads.rs`) |
| Colour codes | `removing_colour_codes_leaves_no_escape_and_keeps_plain_text` (`crates/daemon/src/mcp/text.rs`) |
| Restored run ids | `a_restored_run_id_is_never_shared` (`crates/daemon/src/outputs.rs`) |
| Results folder names | `a_results_folder_name_never_reaches_outside_blobs` (`crates/daemon/src/sidecar.rs`) |
| Archive names | `an_archive_name_splits_into_stem_and_ending_on_a_character_boundary` (`crates/daemon/src/archives.rs`) |

The rewritten shipped code stays, as Juanjose chose in question 741:
`hex`, `shell_quote`, `restored_run_id`, `BlobStore::path_for`,
`Destination::parse` and the `install_component` split, each with the
same output as before. `path_for`, `Destination::parse` and
`install_component` are still what the blob names, server names and
install script checksums proofs check.

That leaves 5 proofs, one job each, in the link and the daemon. Their
time limits are unchanged; the longest took 3m 19s.

## 7. What couldn't be checked without running anything

All of these are to confirm when building:
- **The suspected broken rules** (section 3.7). Each was found by
  reading the code; none was run.
- **The time added to the checks.** Estimated in 4.3; to be measured.
- **The lock files.** Which small libraries proptest adds to each.
- **Kani and Sandhill's code.** Whether Kani's Rust compiles the crates
  with the proofs, and how long each proof takes.
- **Section 3's counts.** The rules were found by reading; building
  their tests may show a few are already enforced, or two are one.

## 8. Questions for Juanjose

- **Q656:** approve this plan, or change it (say what in a note).
- **Q657, a proof tool.**
  - A: no proof tool. Property tests check the same small functions
    with thousands of cases instead.
  - B (recommended): a trial of Kani on the small functions in 3.8, on
    GitHub, weekly and by hand, never on pushes. Its first step checks
    that Kani's Rust compiles Sandhill's crates. If it doesn't, the
    trial stops and says why, and nothing else changes.
  - C: Kani on every push too. About 10 to 20 minutes more per push.
- **Q658, how much longer the checks may take.** This is about the
  property tests' cases. The integration tests of phases 1 and 4 add 2
  to 4 minutes per push whatever the answer.
  - A (recommended): 256 cases on every push (under 2 minutes more the
    first time, under a minute after), and 10,000 cases in a weekly run
    that pushes don't wait for.
  - B: 10,000 cases on every push. About 5 to 15 minutes more per push.
  - C: property tests only in the weekly run. Nothing more per push,
    but a broken rule is found up to a week later.

## 9. Decision to record once approved

For Q657 B and Q658 A, adjusted to Juanjose's answers. Nothing here is
written until he approves. No settled decision changes: this adds rules,
it replaces none.

**`CLAUDE.md`, Conventions.** A new item after the one that begins
"Every daemon feature gets an integration test that uses a real kernel":

> - Property tests (Juanjose, 2026-12-DD,
>   `docs/design/property-tests-plan.md`): a fix to a function with a
>   wide range of inputs (a parser, a format, a list of states) gets a
>   property test of the rule it broke, written with proptest, a
>   test-only dependency that never ships. Each passes on the code it is
>   committed with, or comes with a fix. A counterexample is told to
>   Juanjose, fixed with its own example test holding the shrunk input,
>   and proptest's `proptest-regressions/` files are committed. Pushes
>   run 256 cases; the weekly Deep checks workflow runs 10,000 and
>   Kani's proofs. Fixes on screen, with a real kernel or about timing
>   keep their screen and real-kernel tests instead.

**`CLAUDE.md`, Design docs.** After the less-code plan's line:

> - `docs/design/property-tests-plan.md`: property tests for past bugs
>   and the rules the code relies on, approved by Juanjose on
>   2026-12-DD; built in phases.

**`docs/decisions/licences.md`, a new item after "Sandhill's copies of
nsh":**

> - Tools used only in checks (Juanjose, 2026-12-DD,
>   `docs/design/property-tests-plan.md`): proptest (MIT OR Apache-2.0)
>   is a test-only dependency; `notices/about.toml` leaves test-only
>   dependencies out, since none ships. Kani (MIT OR Apache-2.0) runs
>   only in GitHub's weekly checks, with CBMC, whose 4-clause BSD
>   licence (it has an advertising clause) isn't GPL-compatible. Neither
>   ships, links into Sandhill or leaves code in it, so the rule for code
>   taken from elsewhere doesn't reach them.

If Juanjose picks **Q657 A**, the Kani sentences are left out of both.
If he picks **C**, "weekly" becomes "on every push and weekly". For
**Q658 B**, pushes run 10,000 cases; for **C**, property tests run only
in the weekly workflow. `2026-12-DD` becomes the day he approves.

## Method

The counts and searches used scratch notes that are not part of the
project:
- `git log` subjects and bodies of all 1,354 commits, with the files
  each changed, sorted into the groups of section 2 by reading;
- `git show` on every fix of 2.1, to find the function it changed and
  check that the rule lives on in today's code;
- a count of which fixes came with a test (a test file changed, or a
  `#[test]` added);
- reading the code of each area in section 3 (`rg`, `git grep`), with
  every rule tied to a file and line: the six areas were read side by
  side by read-only helpers, and every suspected break was then read
  again in its code, unless 3.7 marks it "reported";
- the lock files, `notices/about.toml` and the three workflows;
- the tools' own pages for licences, installation and limits, and
  proptest 1.12.0's manifest.

Nothing was built, run or tested.
