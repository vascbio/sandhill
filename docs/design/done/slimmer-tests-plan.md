# Slimmer tests: the full run in half the time

Written on 2026-12-25 for Juanjose, who asked that day to slim down the 800 or
so big tests ("把那约 800 项大的测试精简一下") and then all of them
("将所有测试都精简一下"). **His answer (Q1836, 2026-12-25): B**, the way of
running, the waste and the repeats: steps 1 to 5 of section 7, each merged
alone. Status: all five are built (sections 11 to 15), on the same day.

The page for him, in Chinese:
[`ui/slimmer-tests/index.html`](../ui/slimmer-tests/index.html).

**Measured** marks what was timed on 2026-12-25 on Juanjose's Mac (20 cores) in
a copy of main at bf133833, while two or three other threads were compiling:
the times are those of a busy Mac, which is how it is used. **Tried** marks what
was changed in that copy and run. **From the code** marks what was only read,
and **estimated** what was worked out from measured numbers.

**Words used below.**
- **Small test:** checks code alone, inside the code's own file. Most take
  thousandths of a second.
- **Big test:** stands in a file of its own and, with few exceptions, starts
  Sandhill's background program, R, Python or a test window.
- **Test program:** what the compiler makes of one test file. `cargo test`
  runs them one after another.
- **Added up:** the seconds of all tests together, as if one ran after
  another. **On the clock:** what somebody waits.
- **At once:** how many tests run side by side.

## In short

1. **The tests are sound, and few of them can go.** Of 3,820, 16 of the 840
   big ones and 100 to 250 of the 2,980 small ones check what another test
   checks as well. Dropping them hardly shortens the wait. (Step 4 found
   fewer: 46 of the small ones, section 12.)
2. **The wait comes from how they are run.** `cargo test` runs the 240 or so
   programs one after another: more than an hour, 108 minutes added up. Threads
   that start several programs side by side themselves wait 22 to 49 minutes.
   Run with a process for each test, 16 at once, it takes about 12.5 minutes
   (section 2).
3. **Some of the time is waste**, about 1,900 seconds added up. The largest
   piece: the slowest group of all loads R's whole set of analysis packages 64
   times to see whether they are there, and then doesn't use them (section
   3.1).
4. **Together: about 10.5 minutes on the clock, with no test dropped.** That is
   about half of the quickest run so far (22), and a tenth of 108.
5. **What makes the project smaller, and saves hardly any time:** the exact
   repeats (section 3.2), the near copies among the small tests (section 5),
   and one test program for each side instead of 240 or so, which frees about
   50 GB of disk for each folder in which a thread works (section 6).
6. **Every group of big tests proposed to go was put to the trial**: 24 rules
   were broken in a copy, one at a time. A test that stays noticed 23 of them.
   The last one no test notices today, and a small test gets the missing case
   (section 4). The small tests weren't tried: they are joined, and every case
   that they check stays (section 5).
7. **A rule for CLAUDE.md** keeps it from growing back: the number of tests has
   doubled since 4 December (section 8).

**Recommended: all of the above (choice B on the page).** Choice A stops after
point 4. Choice C goes further (section 3.4): half a minute more, for faults
that Juanjose would have to find himself. Not recommended.

## 1. Where the time goes

### 1.1 The whole

| | Tests | Lines | Added up, 24 December |
| --- | ---: | ---: | ---: |
| Small | 2,980 | 83,981 | about 310 s (5%) |
| Big | 837 | 118,662 | about 5,520 s (95%) |

Counted at a9da7a29, 3,817 in all; main has 13 more since (c341b035). 18 of
them only run by hand. The seconds are the programs' own, from the full run of
24 December, where the tests of one program partly ran side by side. One by one
the big ones come to about 11,050 s.

### 1.2 The slowest programs

**Measured:** the 386 slowest big tests, each in a process of its own, 20 at
once. The 30 slowest programs hold 86% of their time.

| Program | Tests | Added up, s | Longest, s | Starting | R or Python, at work or held | Pauses, settling | Waiting for Sandhill, checks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `step_runs::figures` (daemon) | 12 | 1226 | 230 | 8% | 14% | 0% | 78% |
| `step_runs::tables` (daemon) | 21 | 992 | 89 | 17% | 48% | 0% | 35% |
| `guided` (daemon) | 21 | 722 | 139 | 3% | 54% | 0% | 43% |
| `step_runs` | 16 | 584 | 81 | 13% | 76% | 3% | 8% |
| `step_runs` (daemon) | 20 | 490 | 58 | 24% | 37% | 0% | 39% |
| `guide_closing` | 20 | 333 | 113 | 28% | 35% | 17% | 20% |
| `step_runs::places` (daemon) | 8 | 264 | 64 | 31% | 37% | 0% | 33% |
| `step_news` | 6 | 192 | 71 | 17% | 66% | 6% | 10% |
| `step_runs_figures` | 8 | 192 | 38 | 23% | 55% | 2% | 20% |
| `guide_stop` | 5 | 187 | 65 | 25% | 43% | 5% | 26% |
| `blots_draw_errors` | 13 | 139 | 16 | 38% | 36% | 6% | 20% |
| `tabs_keep_place` | 1 | 135 | 135 | 0% | 0% | 68% | 32% |
| `qpcr_draw_errors` | 12 | 135 | 19 | 39% | 37% | 6% | 18% |
| `file_history_keeps` | 1 | 134 | 134 | 0% | 0% | 65% | 35% |
| `blots_control` | 9 | 134 | 22 | 26% | 44% | 9% | 22% |
| `editors_made_again` | 1 | 132 | 132 | 0% | 0% | 65% | 34% |
| `guide_sheet_first` | 7 | 123 | 24 | 32% | 54% | 3% | 11% |
| `quarto_editing` | 1 | 116 | 116 | 2% | 1% | 84% | 14% |
| `sessions` (daemon) | 33 | 114 | 9 | 38% | 16% | 0% | 46% |
| `guide_ai_atac` | 2 | 101 | 89 | 35% | 11% | 7% | 47% |
| `guide_report_methods` | 11 | 100 | 16 | 77% | 1% | 4% | 18% |
| `figure_options` (daemon) | 24 | 98 | 11 | 0% | 0% | 0% | 100% |
| `quarto_results_kept` | 1 | 98 | 98 | 31% | 1% | 52% | 16% |
| `documents_on_disk` | 1 | 95 | 95 | 12% | 1% | 54% | 33% |
| `quarto_ai` | 1 | 89 | 89 | 6% | 1% | 68% | 26% |
| `guide_ai_chip` | 1 | 88 | 88 | 29% | 12% | 7% | 52% |
| `guide_ai_images` | 6 | 84 | 29 | 14% | 0% | 17% | 70% |
| `guide_ai_cut` | 1 | 83 | 83 | 27% | 13% | 7% | 52% |
| `atac_motifs` (daemon) | 4 | 78 | 40 | 0% | 0% | 0% | 100% |
| `guide_ai_bench` | 2 | 78 | 40 | 20% | 21% | 5% | 54% |
| **All 64 programs** | 386 | 8571 | | 16% | 32% | 10% | 42% |
| The app's | 153 | 4063 | | 20% | 33% | 22% | 26% |
| The daemon's | 233 | 4508 | | 13% | 31% | 0% | 56% |

- **Starting**: the project, the background program, the window, R and Python.
- **R or Python**: at work, or held by a test that needs a step in the middle.
- **Pauses, settling**: a fixed pause, or the moment after a press until the
  window is still (0.12 s each).
- **Waiting for Sandhill, checks**: the rest. It holds an R that a test starts
  itself with `Rscript` (`figure_options`, `atac_motifs`, a part of `guided`)
  and the daemon's look for packages (section 3.1).

What this says:
- **No single cause.** Starting is 16%, R and Python 32%. A daemon or an R
  shared by many tests would save at most the first, and most of these tests
  stop, close or kill exactly that daemon or that R.
- **`step_runs::figures` is the slowest of all, and two thirds of it are
  waste** (section 3.1).
- **Hardly any of it is needless waiting.** The shared waits look again after
  20 to 300 ms, and they fail at their limit, so a test that passes never runs
  a limit to its end. 81 fixed pauses of a second or more stand in the test
  files; the longest (15, 12 and 10 s) are the check itself. Those that only
  let things settle are in section 3.1 (all from the code).
- **The tests hardly use the Mac.** With 20 at once they kept 9.4 of its 20
  cores busy, since most of the time a test waits for something. That is why
  running them side by side pays.

## 2. How the tests are run

### 2.1 Two starting numbers

| Way | On the clock |
| --- | ---: |
| `cargo test`: one program after another | 108 min added up from the run of 24 December: 97 min inside the tests (section 1.1) and 11 min in which the programs start and end. One thread measured over an hour |
| Several programs side by side, each thread with a script of its own | 21.7 min (seven at once, 24 December); about 27 min (four, then five at once, 25 December); 49 min (four at once with two threads each, 25 December: one long program ran alone for the last 20 min of the daemon's side) |

Three threads have written such a script by now. It belongs in
`tools/test.sh`, which everybody and GitHub already call.

A thread also waits for its turn, since one full run goes at a time. On
25 December one of them stood in that queue for 48 minutes. A shorter run
shortens the queue as well.

### 2.2 What `tools/test.sh` does

Built as step 1. Section 11 says what came out otherwise than planned.

It keeps its name, its arguments and its summary of skipped tests:

1. `cargo test --no-run` with the arguments given builds the test programs and
   names them.
2. Each program lists its tests. What stands after `--` (a name, `--skip`) is
   given to that list, so it chooses the tests as today.
3. The small tests of a crate stay one program with its own threads: they take
   seconds. Every other test is a process of its own (`PROGRAM --exact NAME`).
4. The processes run N at a time, the longest first, by the times of the last
   runs on this computer (`sandhill-test-times.tsv` beside the repository's
   history, never committed, so that a new working folder has them at once).
   GitHub's machines start without it, so there the order is the programs'.
5. **N is 16 on this Mac and the number of cores on GitHub's machines** (4 on
   Linux, 3 on a Mac), unless `SANDHILL_TESTS_AT_ONCE` says otherwise.
6. The small tests get a disk in memory for their temporary folder where that
   can be had (section 3.1).
7. **A test can't vanish.** The number that ended must be the number listed, or
   the run fails and names those missing.
8. A failed test's output is printed whole, the others' not at all. At the end
   stand the failed ones, with the line that runs just those again; the ten
   slowest; the minutes; and the skipped ones as today. Nothing is tried a
   second time by itself: a test that fails now and then is a fault to mend.

`--doc` goes to `cargo test` as today, and plain `cargo test` goes on working.
The trial's script for the running (points 3 and 4) was 59 lines of Python, run
by the system's own `/usr/bin/python3 -I`, so nothing has to be installed.
(`cargo-nextest` does much of the same, but it would have to be installed on
the Mac and on GitHub.)

**Why a process for each test, and not only several programs side by side.**
- Seventeen app programs let their tests take turns, since each test puts its
  own home folder and daemon into its process's environment. In processes of
  their own they need not: `guide_closing`'s 20 tests go from 423 s in a row to
  the longest of them.
- One long program no longer holds up the end.

### 2.3 How many at once

**Measured**, with other threads compiling at the same time:

| At once | Which | On the clock | Added up | Failed only for being side by side | Load of the Mac | Cores kept busy by the tests |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 10 | the app's 153 slowest | 7.7 min | 4,246 s | 4 | 30 | 3.9 |
| 20 | the 386 slowest of both sides | 7.5 min | 8,882 s | 5 | 46 | 9.4 |

A test took no longer for it: the seconds of the 386 are 0.99 times what the
same tests took alone or a few at a time. What limits the number is the tests
with a small margin of time.

- **16 at once** is proposed, one for each of the Mac's fast cores. At 20 the
  Mac's load stood at 46 with what other threads compiled; 16 leaves them room.
  A run at 16 itself was not made: it lies between the two that were.
- **No test has to run alone.** None uses a fixed port, the real clipboard or a
  folder that another uses (from the code). About eight tests allow only one to
  four seconds for something (`kernel_language`, `console_prompt`,
  `console_prompt_python` and one of `step_runs`): these run last, four at a
  time.
- **These failed at 10 or at 20 at once.** A busy Mac can break them today as
  well, so they are mended with step 1:

| Test | What a slow moment does to it | Mend |
| --- | --- | --- |
| `guide_ai_cells::the_ai_works_the_single_cell_guide_in_r` | a notice ("… finished in …") still lies over Send when it is pressed | wait until the notice is gone |
| `step_runs::tables::on_another_disk::the_new_ones_are_put_in_place_as_one` | it kills the daemon in a pause of 150 ms between two files, and comes one file too late | the daemon holds after that file until the test lets it go on |
| `console_prompt_python::the_console_continues_unfinished_python_while_the_kernel_is_busy` | it types while Python sleeps for 6 s, which are over | Python waits for a file, and the test until its code is sent |
| `guide_stop::stop_after_a_changed_choice_shows_the_older_cells_again` | Run pressed right after R was killed ends with "R stopped before this step finished". Failed also two at a time | wait until the window knows that R is gone: Sandhill looks every two seconds, and what it says before that is right |
| `guide_ai_late`, three tests | "I stopped waiting." All three failed at 10 at once, one of them also two at a time, none at 20 | three moments that the test didn't wait for: section 11 |
| `step_runs_figures::a_figure_saved_from_the_signal_opens_in_the_plot_window` | a fault in Sandhill: a figure was saved before R had started | mended by 173a9d92 (ai-qpcr-wb) |
| `qpcr_draw_errors::reference_genes_says_when_r_stopped` (at 10 at once) | a fault in Sandhill: it didn't say that R stopped just before a step's first line | mended by 4f90dc18 (ai-qpcr-wb) |

Five more failed at 20 for another reason: four tests of `attach` (section 6),
and `figure_options::no_figure_has_bold_text`. That one fails in every full run
on this Mac since at least 24 December, however it is run: the figure
"vizVolcano" has bold text.

### 2.4 On GitHub

The machines there are small (4 and 3 cores) and have no R on the Macs, so
their tests mostly wait. Of 27.5, 26.5 and 19 minutes (the app's check, the
daemon on a Mac and on Linux, 21 December), running the tests took 12, about 8
and about 6.6. Side by side that part should come down to a half or a third
(**estimated**, not tried there). The larger part is compiling: section 6.

## 3. What can go

### 3.1 Waste: nothing is lost

| What | Now, added up | After | How sure |
| --- | ---: | ---: | --- |
| **R's packages loaded to see whether they are there.** Before the first request in each new R, the daemon checks the step's packages, which loads DESeq2 and the rest: 9.6 s. The daemon's tests of a comparison's files (`step_runs::figures`) do that 64 times and then use a stand-in of a few lines that needs no package. Their stand-in should answer the check too | 1,226 s, that program's 12 tests | 421 s | tried |
| The same in the tests' own look for packages (`guided`, `support/airway`, `geo`): 9 packages take 8.5 s to load and 0.01 s to look for with `system.file()`. A package that is there but broken then fails its test instead of skipping it, which is the better answer | about 210 s | about 1 s | tried |
| Three tests of `guided` start the Guide's script as `Rscript quick.R`. R then reads its 663,289 characters line by line, 62 s each. The app sends it in one piece, and so should they (`source()`) | 186 s | 3 s | tried |
| The stand-in for Nextflow sleeps 0.2 s for every step it plays back, also where no test stops it midway. Only the two tests that stop a run need that | 123 s (11 small tests) | 17 s | tried |
| Property tests that save files for good in each of 256 cases: 5.3 ms a time on the disk, 0.1 ms in memory. `tools/test.sh` can give the small tests a disk in memory for their temporary folder (the Mac's own `hdiutil`, no rights needed; `/dev/shm` on Linux). The saving code stays as it is | 545 s (16 small tests) | 96 s | tried |
| Two property tests make a `common::tempdir()` in every case; its removal looks through all processes for forgotten kernels. One folder for all cases, as the others have | 38 and about 38 s | 0.2 s for the first | the first tried |
| Fixed pauses that only let things settle: 2 s after each start of a step in the tests that close, quit and stop (`guide_held::start_step`, about 45 times), 3 s and 1 s on the two bench Guides' pages (`bench_errors`). They should wait for what comes next | about 120 s | about 10 s | from the code; pauses that are the check itself (“nothing happens”) are not counted |

Together about 1,900 s less: 1,330 of the big tests and 570 of the small ones
(all small tests that take 2 s or more: 821 s now, 251 without the waste).
**Tried:** the 77 big tests that the first three rows touch ran again with the
waste taken out. All passed, none skips that ran before, and they take 1,430 s
instead of 2,643. Tests among them that hardly load a package kept their time
(`tabs_keep_place` 131 s instead of 135), so the calmer Mac explains little of
it.

### 3.2 Repeats: the same code checked twice

What a cut saves on the clock is its seconds divided by the tests at once:
1,000 s less is a minute. These go because they only repeat, and because every
thread's full run keeps the Mac busy with them.

| Group | Today | After | Fewer tests | Fewer seconds, added up |
| --- | --- | --- | ---: | ---: |
| A. A Western blot's comparison without a window (daemon) | the same four tests of its files as RT-qPCR has | RT-qPCR's four stay. The blot keeps the one that also makes its own figure ("goes on at every request"), and two small tests (a run's ends, answers changed meanwhile) take a blot too | 3 | 149 |
| B. Both of R's kernels in every test of a step's files (daemon) | 30 tests go through everything with IRkernel and again with Ark | each rule once with both: Bulk RNA-seq on Ark, RT-qPCR on IRkernel, ATAC-seq's "goes on" and "ends early" on both. The tests of where files lie run one R beside Python | 0 | 560 |
| C. What the page says after a problem (app) | 12 tests for RT-qPCR and 13 for Western blot, one by one the same | RT-qPCR's 12 stay. The blot keeps the five of its own ways: stopped, a table not saved while the project is closed, Normalise when R stopped, Normalise that stays done, no R | 8 | 88 |
| D. Closing and quitting (app) | four tests in `guide_closing` that others hold too, and one of closing in five Guides, one after another | the four go, one of `step_runs` is joined with its neighbour, and the five Guides become five tests, which then run side by side | 5, and 4 more | 52 |
| E. The AI's walk through the Guides (app) | ATAC-seq with Codex and again with Claude; ChIP-seq with a wide mark and again with CTCF; CUT&RUN and then CUT&Tag | each Guide is walked once: ATAC-seq with Codex, ChIP-seq of a wide mark with Claude Code, CUT&RUN's comparison by its spike-in | 0 | 111 |
| F. The Report page's methods (app) | 11 tests, each opening Sandhill four times | all 11 stay and open it once, in the fullest state; one of them goes through all four | 0 | 59 |

**What nobody would notice any more**, and how likely that is:
- A: how a blot's files are put in their places when real R ends early. The
  code that does it is the same for every Guide; what is a blot's own is in the
  test that stays.
- B: a fault that needs both one kind of R and one Guide.
- C: a wrong sentence on a blot's page after one of eight endings, while
  RT-qPCR's page has it right. One function draws both.
- D: quitting or Stop All going wrong in Bulk RNA-seq and not in single-cell.
  That code doesn't ask which Guide it is (from the code).
- E: the AI going wrong in ATAC-seq with Claude Code alone, in ChIP-seq of a
  factor alone, or in CUT&Tag alone. Its code knows the kind of Guide, never
  the method (from the code), and a factor's Motifs is in ATAC-seq's walk.
- F: methods that are wrong only while a report has no AI in it, in one Guide
  alone.

Together 1,020 s of about 9,700: a minute on the clock. Of 837 big tests 16 go
and 4 are new. Of 118,662 lines about 200 go: most of these tests are three
lines that call a shared walk.

### 3.3 What was looked at and is not proposed

- **One daemon and one R shared by a program's tests.** Most of these tests
  close, stop or kill exactly that daemon or that R, or look for one that is
  left over. Side by side the gain is small as well: starting is 16% of the
  time.
- **Joining several tests into one walk.** Side by side, two tests of 20 s
  take 20 s, and one joined test of 30 s takes 30. `guide_sheet_first` and
  `blots_control` would save about 40 s added up, 3 s on the clock.
- **A small test in place of a big one.** 31 of the app's 153 slowest tests
  start neither R nor Python (824 s together). They hold what only a window
  shows: unsaved text, undo, what reaches a file, Stop and closing, where the
  title bar's tabs come to rest. The Report pages' methods (group F) come
  nearest to words that code alone decides; their 11 tests take 100 s, so they
  are made quicker instead.
- **Moving slow tests to the weekly run on GitHub.** The slowest need real R
  packages or the PBMC3k and Kang 2018 data, which only this Mac has: there
  they would run nowhere. The property tests already run there with 10,000
  cases.
- **The five walks through every kind of file** (`tabs_keep_place`,
  `file_history_keeps`, `editors_made_again`, `documents_on_disk`,
  `line_ends`), about 540 s together. Each holds unsaved text, undo or a file's
  bytes, and they share no steps.
- **An agent's approval in each Guide** (`guide_asked`, new on the python
  branch). Approval keeps its real tests.
- **Quicker data for the longest walks.** Kang 2018 (211 s where its data is
  given) is a check against known answers. "Quality is the same with the PCA
  worked out once" (139 s) could use fewer cells; it no longer holds up the run
  once tests run side by side.

### 3.4 Going further (choice C): not recommended

Walking what the Guides share in one Guide only, and dropping the small tests
that check only a sentence:
- 31 more big tests: RT-qPCR's and Western blot's files in the daemon (6), the
  five page tests that a blot keeps in group C, the AI's walks but ATAC-seq's
  (10), the Report pages but ATAC-seq's (10). About 500 s added up, half a
  minute on the clock.
- 425 small tests with 16,840 lines, and no time.

It gives up what section 4.2 shows: "a blot's page doesn't say that R stopped"
is noticed by one test, and that one would go. A wrong sentence would be found
by Juanjose, on the page.

## 4. What stays, and how that was tried

### 4.1 What is never cut

- A test that holds a fixed bug or a decision in `docs/decisions/`, unless the
  table below names another that catches the same.
- Real tests of losing data, of stopping, closing and quitting, of an agent's
  approval, and of numbers in results. Where one goes, its rule keeps a real
  test elsewhere.
- The property tests with their regression files, and the checks against known
  answers.

### 4.2 Each group of big tests that goes, and what still catches its rule

**Tried:** in the copy each rule was broken in the program itself, one at a
time, by a change that touches only the Guide in question, and only the tests
that stay were run. All cuts of section 3.2 counted as made at the same time,
so that two tests can't each be dropped because of the other. With nothing
broken all of them pass. Of 24 broken rules a test that stays noticed 23; the
other one no test notices today, and a row more in a small test mends that.

| Broken in the copy | Group | Tests that stay and failed |
| --- | --- | --- |
| A blot's comparison that ends early leaves the older one standing | A, C | `a_run_leaves_one_outcome_once`, `a_table_not_saved_while_the_project_is_closed_is_told` |
| Stop leaves a blot's older comparison standing | A, C | `a_run_leaves_one_outcome_once`, `compare_groups_can_be_stopped` |
| The blot for a figure isn't made again with a new comparison | A | `the_control_picked_last_is_on_both_pages`, `the_blot_for_a_figure_stays_until_the_new_one_is_whole`, `a_control_compared_with_the_project_closed_is_in_normalises_figure` |
| Answers changed while a blot's comparison ran go unnoticed | A | **none**, and none of those that go either: a gap of today. `a_result_from_changed_answers_is_out_of_date_at_once` (small) notices it once it takes a blot's answers too |
| Stop reaches R in IRkernel, not in Ark | B | `a_stopped_step_stays_stopped`, `a_comparison_that_ends_early_says_so`, `a_bulk_quality_check_that_ends_early_says_so` |
| A blot's page doesn't say why a figure or a table is missing | C | `the_steps_say_when_there_is_no_r`, `a_table_not_saved_while_the_project_is_closed_is_told` |
| A blot's page doesn't say that R stopped | C | `normalise_says_when_r_stopped` |
| A blot's page doesn't say that Stop ended the run | C | `compare_groups_can_be_stopped`, `normalise_stays_done_when_its_figures_are_stopped` |
| A blot's page shows the older results as if they stood | C | `compare_groups_can_be_stopped`, `a_table_not_saved_while_the_project_is_closed_is_told` |
| The fault mended on 23 December (f6b7508c), on blots alone: the reason goes once R is ready | C | `a_table_not_saved_while_the_project_is_closed_is_told` |
| The control picked in Normalise isn't the comparison's | C | `a_control_whose_run_failed_is_kept`, `the_control_picked_last_is_on_both_pages`, `a_control_changed_in_normalise_gives_a_fresh_analysiss_numbers` |
| Closing ends R under a running Bulk RNA-seq step | D | `a_bulk_quality_check_goes_on_at_every_request`, `closing_leaves_the_step_in_every_guide_with_an_r` |
| … under one of ATAC-seq, ChIP-seq or CUT&RUN/Tag | D | `a_comparison_goes_on_at_every_request`, `closing_leaves_the_step_in_every_guide_with_an_r` |
| … under one of RT-qPCR or Western blot | D | `a_pcr_comparison_goes_on_at_every_request`, `a_blots_comparison_goes_on_at_every_request`, `closing_leaves_the_step_in_every_guide_with_an_r` |
| … under one of Western blot alone | D | `a_blots_comparison_goes_on_at_every_request`, `closing_leaves_the_step_in_every_guide_with_an_r`, `a_table_not_saved_while_the_project_is_closed_is_told`, `a_control_compared_with_the_project_closed_is_in_normalises_figure` |
| Stop Kernels and Close leaves the step running | D | `stop_kernels_and_close_ends_a_notebooks_too` |
| The quit card doesn't name the step that goes on | D | `quitting_leaves_the_step_to_the_background_program` |
| An R that an agent used counts as unused and ends | D | `a_kernel_in_use_stays_and_the_guide_takes_it_back` |
| The agent's card in ATAC-seq doesn't say what Motifs downloads | E | `the_ai_works_the_atac_guide` |
| In ChIP-seq an agent may ask for a step before its turn | E | `the_ai_works_the_chip_seq_guide` |
| The card that Claude Code asks with names Codex | E | `the_ai_works_the_chip_seq_guide` |
| An agent's CUT&RUN run isn't normalised by the spike-in | E | `the_ai_works_the_cut_and_run_and_cut_and_tag_guide` |
| Motifs is there for a wide histone mark | E | `a_chipseq_analysis_is_made_with_its_controls_before_any_run` |
| No methods on the report page of ATAC-seq and ChIP-seq | F | `atac_seqs_report_step`, `chip_seqs_report_step` |

### 4.3 Where each rule is tested afterwards

| Rule | Single-cell | Bulk RNA-seq | ATAC-seq, ChIP-seq, CUT&RUN/Tag | RT-qPCR | Western blot |
| --- | --- | --- | --- | --- | --- |
| A step goes on when its project closes or the daemon ends | `step_runs` (both sides), `guide_closing` | daemon `tables` (Ark), `guide_closing` | daemon `figures` (both R kernels), `guide_closing` | daemon `tables` (IRkernel), `guide_closing` | daemon `tables`, `guide_closing` |
| Stop, an error, R killed: the older result | `guide_stop`, daemon `step_runs` | daemon `tables` (Ark) | daemon `figures` (both) | daemon `tables` (IRkernel), `qpcr_draw_errors` | the small property test, `blots_draw_errors` |
| New files come all at once or not at all | the small property test | daemon `tables` | daemon `figures` | daemon `tables` | daemon `tables` ("goes on" compares every file after each kill) |
| The page says what went wrong | `guide_stop`, `step_runs` | `step_runs_figures` | `step_runs_figures` | `qpcr_draw_errors` (12) | `blots_draw_errors` (5), `blots_control` |
| R ends with its Guide, unless it was used | `guide_closing` | `guide_closing` | `guide_closing` | `guide_closing` | `guide_closing` |
| An agent runs nothing without Run | not changed | not changed | not changed | not changed | not changed |

## 5. The small tests

2,960 tests in 83,565 lines stand inside the code files: 1,607 in the app,
1,245 in the daemon, 70 in `proto`, 30 in `link`, 7 in the terminal, 1 in the
command line; 20 more stand in `crates/proto/tests`. They take about 5% of the
time inside the tests.

**They are sound.** What was looked for, and what was found:

| Looked for | Found | How sure |
| --- | --- | --- |
| Near copies: the same steps with other names and numbers | 40 groups, 101 tests, 2,069 lines. One table test for each group saves about 1,050 lines | counted by a script that compares the tests' words (40% alike or more); 15 of the groups are at least half alike |
| The same test written again for another pipeline | 26 names, 65 tests, 2,090 lines, mostly the pipeline maps' (`both_lines_count_their_units` and its like) | counted |
| Tests that check only wording | 425 tests, 16,840 lines, where every check holds a sentence. 614 sentences stand in more than one test, but many of those are names of buttons, which a test needs to press them | counted |
| Tests that could be joined or dropped, read one by one | 4 to 6 of a random 120 | read: 3–5% of all; with so small a sample anything from 1.5% to 9% |
| Tests of something that no longer exists | The build refuses code that nothing uses. 38 functions are used by tests alone; the eight likeliest were read, and each is a thin helper over code that the app uses | counted, eight read |
| Rules that a property test holds already | The examples beside a property test are the shrunk input of a past bug, and CLAUDE.md asks for them | read, in the sample |

So about 100 to 250 of them can go, with 2,000 to 4,000 lines. That makes less
to read and to keep up. It saves hardly any time. **This was too high**: read
one by one, most of the groups turned out to check different rules with similar
words. Step 4 took out 46 tests and 1,024 lines (section 12).

**What to join.** Each group becomes one test with a table of cases, whose
failure names the case. Every case checked today stays a row, and a test is
dropped only when another is named that checks the same:
- the maps of the four pipelines (rnaseq, atacseq, chipseq, cutandrun): the
  rules that hold for each go into one test that takes every map;
- the tests of one sentence for each state of a page: one table of state and
  sentence for each page;
- the 40 groups of near copies.

**What not to touch.** The property tests with their `proptest-regressions`,
the examples that came with a fix, the checks against known answers (DESeq2,
limma, MACS3, the qPCR and blot numbers), and the wording that Juanjose
decided (`docs/decisions/`): each of those sentences keeps one test.

## 6. Building: one test program for each side

Every file in `app/tests` is a program of its own today: 146 of them, 128 with
one test. Each compiles the shared helpers again and links the whole app
again. The daemon's 90 files do the same.

**Tried in the copy, with all files of a side as parts of one program:**

| | As now | One program | |
| --- | ---: | ---: | --- |
| The app's test programs, processor time | 1,034 s | 32 s | as now: 12 of the 146 timed, 7.1 s each |
| … on the disk | 40.5 GB | 0.54 GB | 291 MB each |
| The daemon's, processor time | 1,770 s | 64 s | as now: 10 of the 90 timed, 19.6 s each |
| … on the disk (all 99 of the workspace) | 11.2 GB | 0.3 GB | |

- macOS checks each new program the first time it starts: 2.1 s each, and
  0.01 s after that.
- **Disk:** about 50 GB less for each folder in which a thread runs
  everything. The Mac's disk was 93% full on 25 December.
- **GitHub:** compiling is the larger part there: 15 of 27.5 min in the app's
  check, 17:46 of 26.5 in the daemon's on a Mac, 10:18 of 19 on Linux
  (21 December, the last push that passed). One program for each side should
  save about 5–6, 9–10 and 7 of those minutes (**estimated** from the processor
  times above, not tried there).

**What it costs.** After a change in one test file, all of that side's tests
are compiled and linked again: 14 s in the app instead of about 7. An error in
one test file stops all of them from compiling. One file's tests are run with
`--test all guide_closing::` instead of `--test guide_closing`.

**To guard:**
- *A file that nobody names is never run.* A test in the joined program reads
  the folder and fails for a file that `all.rs` does not name.
- *Tests in one program share its environment.* Each app test puts its own
  home folder and daemon there, so under plain `cargo test` they have to take
  turns: the lock that 17 programs have today (`guide_bench::alone`) goes into
  the start that every test uses. Under `tools/test.sh` each has its own
  process and none waits.
- *A test that starts its own program again by name*
  (`attach::lifecycle_wire_fixture`) has to give the name with its file's:
  four tests failed for that in the copy.

## 7. The order of work, and who waits for whom

Each step can be merged alone. The minutes are a full run on Juanjose's Mac,
16 at once, both sides together, without compiling (**estimated** from the
measured times of the tests). They are for main's tests. The run of
24 December had python's `guide_asked` in it as well (202 s one by one), which
adds less than half a minute.

| Step | What | Changes | On the clock after it | Waits for |
| --- | --- | --- | ---: | --- |
| Today | | | 108 min one after another, 22–49 side by side | |
| 1 | `tools/test.sh` runs the tests side by side. The shaky tests of section 2.3. The rule of section 8 in CLAUDE.md | `tools/`, CLAUDE.md, about 5 test files | about 12.5 min | The runner and the rule: nobody. The mends: ai-qpcr-wb, where two are made, python (it changes `guide_stop` and the daemon's `step_runs/*`), and the cause of `guide_ai_late`, not found yet. Until then a run at 16 can fail for these |
| 2 | The waste of section 3.1 | about 10 test files, 4 playback lists | about 10.5 min | python (it changes `step_runs/figures.rs` and `guide_held.rs`); the sample-size thread edits another part of `guided.rs` |
| 3 | The repeats of section 3.2 | `step_runs/*` in the daemon; `blots_draw_errors`, `guide_closing`, `step_runs`, `guide_report_methods` and the three AI walks in the app | about 9.5 min | python (`guide_closing`, `step_runs`, the daemon's `step_runs/*`) and ai-qpcr-wb (`guide_peaks`) |
| 4 | The near copies among the small tests | the test parts of code files, one area at a time | the same | nobody; an area that a thread has open comes after it |
| 5 | One test program for each side | every file in `app/tests` and `crates/daemon/tests` | the same here; GitHub about 5 to 10 min less, 50 GB less disk | all threads: each new test file has to be named in the joined program |

The threads on 25 December at 04:30, against main at c341b035: ai-3 (the Quarto
page) is merged. python is 20 commits ahead (`guide_asked`, `guide_closing`,
`step_runs`, `step_runs_figures`, `guide_stop`, `step_news` and the daemon's
`step_runs/*`), ai-qpcr-wb 8 (`guide_peaks`, four new test files) and the
sample-size thread 1 (`guided.rs`).

The python branch's `guide_asked` presses Run on an agent's card in seven
Guides (24 tests by now). They stay, and from step 1 on they run side by side
like the others.

## 8. A rule that keeps it from growing back

| | 20 Nov | 27 Nov | 4 Dec | 11 Dec | 18 Dec | 25 Dec |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Small tests | 729 | 963 | 1,335 | 2,326 | 2,620 | 2,980 |
| Big tests | 208 | 291 | 337 | 476 | 536 | 837 |
| Lines of the big ones | 27,157 | 45,873 | 57,833 | 77,007 | 89,108 | 118,662 |

65% of the big tests' time in the run of 24 December came in with test files
written on 22, 23 and 24 December (3,617 of 5,517 s, by the day each file was
first committed). So a rule matters more than one clean-up.

To go into CLAUDE.md under Conventions, with step 1:

> - Which test a change gets (Juanjose, 2026-12-…,
>   `docs/design/slimmer-tests-plan.md`):
>   - What code alone decides gets a small test beside it. A sentence or a
>     state of a page is a row in that page's table test.
>   - A big test (the daemon, R or Python, a window) is for what a small one
>     can't show: that nothing is lost when something is closed, stopped or
>     killed, that an agent does nothing without Run, that R and Sandhill
>     agree on a number, that a key or a press reaches its place.
>   - One big test for a rule: with each R kernel once, and in one Guide where
>     the Guides share the code. Another Guide gets its own only for code of
>     its own.
>   - Look first for a big test that starts the same things, and add the check
>     there, with a message that names it.
>   - Wait for what should appear, never for a time. A fixed pause is right
>     only where the pause is the check ("nothing happens for 5 seconds"). A
>     test that must hit a moment has the program stop there (a file that it
>     waits for), not a time to be quick enough in.
>   - `tools/test.sh` ends with the ten slowest tests. A new one among them
>     says in its comment why it has to be that slow.

## 9. The rules in CLAUDE.md that this touches

- "`tools/test.sh` runs `cargo test` and ends with how many were skipped": it
  would build with `cargo test` and start the tests itself; the summary stays
  (step 1).
- "One full run at a time on this Mac", through the lock: stays, since 16 tests
  at once are as much as the Mac takes beside other threads' compiling.
- "Every daemon feature gets an integration test that uses a real kernel" and
  "fixes on screen, with a real kernel or about timing keep their screen and
  real-kernel tests": hold. What goes in section 3.2 has a twin that stays.
- "Pushes run 256 cases": stays.
- "Their temporary folders come from `common::tempdir()`": stays for every test
  that starts a kernel or a daemon.
- `docs/decisions/` says nothing of how tests run, so no decision there
  changes.

## 10. What was not measured

- **A full run in the new way**, and a run at 16 at once. The 386 slowest big
  tests were run so, at 10 and at 20, with about 80% of the big ones' time. 100
  more were timed alone in earlier runs. The others are known only by their
  program's time, or are newer than any run (832 to 1,950 s together, taken as
  1,190).
- **A quiet Mac.** During the two big trials other threads were compiling: the
  load was 30 and 46, and 7 to 11 of the 20 cores were theirs. The Mac was
  calmer during the trials of the waste and of the broken rules.
- **Stop All in Bulk RNA-seq.** That rule was not broken in the copy. The test
  that goes has the same lines as the one that stays
  (`stop_all_stops_the_step`), and the code doesn't ask which Guide it is.
- **GitHub.** Every number for it is estimated.
- **The near copies.** None was joined, and each has to be read when it is.
- **Real R packages that a test lacks here**: 28 of the 386 skipped all or
  part of their checks, as they do in every run on this Mac.

## 11. Step 1 as built (2026-12-25)

`tools/test.sh` still says what was skipped; `tools/run_tests.py` runs the
tests (Python 3.9 or later, nothing to install). `crates/proto/tests/run_tests.rs`
checks both with a stand-in for cargo.

**The full run** (25 December, `tools/test.sh --both` through the lock, 16 at
once, on a Mac that other threads compiled on, and for its first two minutes
beside repeats of my own: load 30 to 105. It was made before ai-qpcr-wb came in
and before the last tests were mended; after that only the tests touched and
those that had failed ran again):

| | |
| --- | --- |
| Tests in `cargo test`'s own lists | 1,986 + 1,913 = 3,899, each of them in the script's lists by name |
| Ran | 3,880; the other 19 run only by hand |
| On the clock | 15.3 minutes; 201.7 added up |
| Failed | 16; 146 more were skipped, which the end of the run lists |

Added up it is more than the 108 minutes measured alone: beside others each
test takes longer. The 16:
- **Too little time on a busy Mac (9), mended.** Six passed, and then failed
  because the cleanup of their processes had 3 seconds; one gave R 15 seconds to
  say which packages it has; one pressed a switch while its page was read again;
  and `figure_options` in the app opened a figure before the page had read its
  new picture, and got the stand-in of 1 × 1 point, too small to be saved.
- **Mended by ai-qpcr-wb since (2):** `step_runs_figures` and `window_frame`.
- **From how this run was started (2):** `own_lock` and `own_environment` lock R
  and Python in, which can't be done inside the lock this run was itself in.
  Outside it both pass.
- **This Mac (2):** `figure_options::no_figure_has_bold_text`, as before; and
  `guided::pubomixr_styles_a_grouped_plot_in_a_real_r_session`, since the
  PubOmixR beside Sandhill is 0.3.5 and Sandhill wants 0.3.9.
- **Left for ai-3 (1):** `quarto_web_results`, whose file that branch changes.
  Alone it passed four times of four: it fails on a busy Mac.

**The 146 skipped** weren't compared with an earlier full run, of which no list
was kept. Most name a program, a folder or a server that this Mac lacks or that
wasn't given. The nine of `qpcr_r` and two of `guided` say that R lacks ggplot2,
which other tests in the same run used: by their own code they look only at the
library that comes with R, never at Juanjose's. So they never run here, also not
alone on a calm Mac, unless `SANDHILL_TEST_RSCRIPT` names an R that has ggplot2
and jsonlite in its own library.

**Two more that another thread saw fail once on a busy Mac:**
`step_runs::a_step_outlives_its_daemon` passed in the full run and after it; its
limits of 10 and 30 seconds, now longer, are the likely cause.
`undo_goes_on_with_its_cell_out_of_view` passed 72 times, 24 at once; cause not
found.

A test broken on purpose is reported with what it printed, its name at the end
and the line that runs it again; the run ends as failed.

**What a thread types:** `tools/test.sh --workspace` for the daemon's side,
`tools/test.sh --both` for both sides in one turn, or as before with names. A
run with more than 100 tests of their own waits for the lock
`/private/tmp/sandhill-full-tests.lock` by itself, after it has built, and
builds again if it had to wait. One started with `lockf` on the same file, as
the rule was until now, goes on without waiting for itself.

**Otherwise than planned:**
- The seconds of the last run are kept beside the repository's history, not in
  `target/`: each thread has a new working folder, whose `target/` is empty.
- The disk in memory has the Mac's own format, APFS. A file saved for good took
  0.2 ms there and 4.7 ms on the real disk.
- All tests run whatever fails, also without `--no-fail-fast`.
- The Mac's `/usr/bin/python3` sets the paths of Apple's compiler for whatever
  it starts, and cargo then builds the libraries in C, and all that uses them,
  again. The script starts the Python behind it, so that `cargo test`, `cargo
  clippy` and `tools/test.sh` share what they built.

**The tests that a slow moment broke (section 2.3):**
- The daemon now stops before each change as it puts a step's files in place,
  and goes on when the test takes a file away. The tests that kill it there no
  longer count on 150 ms.
- `guide_ai_late` pressed Conversations before the new conversation had begun:
  Sandhill shows it then and closes the list. It waited one second for an
  agent's line to close, which on a busy Mac took longer; the card says when it
  has. And it pressed Send while that was still off. Before the mends 3 of 25
  runs failed on the busy Mac, after them none of 32.
- `guide_stop` and `console_prompt_python`: as in section 2.3. Before the wait
  for R's end, 5 of 12 failed while three threads compiled; after it, none of
  12. The Console's: none of 30.
- `staged::a_requests_files_go_here_and_are_told_of_where_they_will_be`, a small
  test of 23 December, passed only where the temporary folder is reached
  through a link, as on a Mac. It would have failed at the next push, on Linux.
- Three more came mended with ai-qpcr-wb: `step_runs_figures`,
  `qpcr_draw_errors` and `guide_ai_cells`.
- A limit that only stops a test that is stuck is long now: 60 seconds for a
  test daemon to answer (it was 10) and for the cleanup (3), 120 for a step to
  end in `step_runs` (30) and for R to say which packages it has (15). A test
  ends as soon as it has what it waits for, so none of them became slower.

**Not tried:** GitHub. The runner's test passed with `dash` for `sh` and with
Python 3.13, as on Ubuntu; the folder in memory on Linux (`/dev/shm`) was not.

## 12. Step 4 as built (2026-12-25)

67 small tests went into 21 new ones and a few that were there, so 46 fewer: 28
in the app (1,625 to 1,597) and 18 in the daemon (1,257 to 1,239). The files
are 1,024 lines shorter (1,363 written, 2,387 taken out). Only tests changed:
the lines outside them name the new test file in `map.rs`.

**Where each went.** Every case is a row that a failure names, or is a check in
the test named here:

| Was | Is now |
| --- | --- |
| The four pipelines' maps in the daemon: the pinned commit, a place for each step, no rule without a step, steps for each stop and each station, the real runs' steps (22 tests) | `map_every_tests.rs`: 6 tests, each for all four maps |
| ChIP-seq's and CUT&RUN's stations and rows that nf-core skips (4) | `stations_and_rows_nf_core_skips_for_the_sheet_are_passed` in each, and `cat_fastq_joins_only_a_library_in_lanes` |
| `every_step_of_nextflows_graph_has_a_place` (ATAC-seq) | `every_step_a_pin_can_run_has_one_place` |
| The app's four maps: what it carries of each, and how far the second line goes (7) | `the_app_carries_the_daemons_maps_of_the_pinned_commits`, `a_runs_second_line_is_drawn_as_far_as_it_goes`, and one test each for no merged groups, the CUT&RUN caption and input DNA |
| The map's tab at two window sizes, for ATAC-seq, ChIP-seq and CUT&RUN (3) | `each_other_tab_fits_its_whole_map_at_1512_and_2560_points` |
| The running step's footer (11) | `the_footer_says_what_is_on`, 12 states |
| The checks of the samples (4) | `the_samples_checks_say_what_stops_or_warns`, 6 cases |
| Python's line on Welcome (4) | `python_says_what_it_runs_in_or_needs`, 6 cases |
| The kinds of analysis (4) | `the_kinds_come_in_order_sequencing_first`, `each_kind_goes_straight_to_its_files_in_r` |
| The end of an agent's turn (3) | `a_turn_of_a_minute_or_more_notifies_as_it_ends`, `a_turn_that_ends_without_saying_how_waits_a_moment` |
| The line of the Positive cells page (2) | `a_line_is_set_from_the_control_and_a_weak_one_by_eye` |
| `one_format_for_durations` in `story.rs`, `the_scale_rounds_up_to_a_plain_number` in `place.rs` | The tests of the same names in `units.rs` and in `proto`'s `signal.rs`, which had every one of their checks (the app's `scale_top` only hands its number on to `proto`'s) |

The five tests of `report_bulk.rs` that run R stay five, and start it through one
function. Take Out's two tests on a notebook's cell share one notebook.

**How it was tried.** Each table's rows were made wrong, and each was reported
by its name. For the daemon's maps, 39 lists and 3 pieces of code were broken
one at a time: all 42 were noticed. The maps' property tests keep their names,
their files and what they are given, and no `proptest-regressions` file changed;
what the four check alike is now written once, in `map_every_tests.rs`.

**Found by the shared check:** Nextflow's graph of the ATAC-seq pipeline has a
step, `MERGED_LIBRARY_FILTER_BAM:SAMTOOLS_INDEX`, that is missing from the list
which `tools/metro-map/pin_steps.py` made. It has its place on the map, so
nothing is wrong on screen. The test names it as the one exception.

**Read and left, since each checks something of its own:** the other pages of
Immunofluorescence, Statistics and graphs, Plan sample size and the cell map;
the tables that copy, one test in each Guide with other columns; the times and
disk that each pipeline is said to need, which are measured answers; pasted
tables; designs; the qPCR plate's selection; and the study's plots on
ATAC-seq's and ChIP-seq's maps, whose steps have other names and need other
tasks before them, so that only about ten lines are the same.

The small tests beside the Quarto page and Take Out were read last, once ai-3
was merged: each checks something of its own.

**The full run** (25 December, `tools/test.sh --both`, on main at e14ba9b8): 3,854
tests in 10.5 minutes, 150.1 added up; 3,848 passed, 6 failed, 147 were skipped.
- **As before (4):** `own_lock` and `own_environment`, which can't lock R and
  Python in inside the lock that this run was itself in;
  `figure_options::no_figure_has_bold_text`; and PubOmixR's version.
- **Mended (1):** `guide_stop::stop_right_after_run_stops_a_single_cell_step`
  waited to see "Stopping…". A Stop that comes before the step has reached R ends
  it at once, and the word can be gone before the test looks. 16 of 16 passed
  since, eight at a time.
- **Not mended (1):** `idle_agents`, once: a stand-in agent that is kept busy
  was ended as idle. The test calls an agent idle after 1.2 seconds, which a busy
  Mac can take between two signs of life; that this was the cause is likely, not
  shown. 32 of 32 passed since, eight at a time.

Then main moved to c4ad6adb (Quarto phase 5). On that, every small test passed
again (1,606 in the app, 1,235 in the daemon), and clippy is clean in both
workspaces.

## 13. Step 2 as built (2026-12-25)

The waste of section 3.1 is out, a commit for each row. No test went or came,
and Sandhill itself is unchanged. The property tests that save files had been
dealt with in step 1, by the disk in memory.

"Before" is step 4's full run and "after" the first full run with this step,
unless it says otherwise. Both ran 16 tests at once.

| Row | Before, added up | After |
| --- | ---: | ---: |
| R's packages, `step_runs::figures` (15 tests) | 1,004 s | 374 s |
| Three tests that gave R the Guide's script line by line | 283 s | 3 s |
| The tests' own look for packages: the rest of `guided` (19), `geo` (31) | 566 s | 482 s |
| The stand-in for Nextflow and the two property tests: the daemon's small tests, which run as one program | 52 s | 25 s |
| Pauses after the start of a held step (78 tests) | 1,333 s | 1,295 s, run by themselves |
| Pauses on the bench Guides' pages (25 tests) | 222 s | 203 s |

**What each does now:**
- **R's packages.** The stand-in comparison tells the daemon's check that the
  packages are there. It uses none, nor PubOmixR's style, so it answers that
  check as well.
- **The look for packages** uses `system.file()`. One that is there but broken
  fails its test. `imaging_anova_pools_fields_and_adjusts_across_measures` gave
  R the script line by line too. It is skipped without `SANDHILL_TEST_RSCRIPT`;
  named the Mac's own R once, it passed in 10 s.
- **The stand-in for Nextflow** still takes its time in the `slow` list, which
  the two tests that stop a run use.
- **A held step** (`guide_held::start_step`): R makes a file once it is at the
  step, and the test waits for that. For most steps that is where R is held, at
  their first file. Single-cell's Quality check works for ten seconds before
  its first file, so there it is the loading of scop, about a second in. Waiting
  for its first file made seven tests 10 to 23 s slower each.
- **The bench Guides' pages**: a test that closes the project asks the daemon
  whether it has the run. Opened again, it waits until Run is on, which comes in
  the same change of the page that once took the reason away.

**The pauses gave less than planned**, about 60 s and not 110: most of these
tests' time is R's own work, some of which went on during the pause. The held
tests' seconds after are from a run by themselves, which is a fair comparison:
the code before the last change took `guide_closing` 386 s by itself and 382 s
in a full run, and `step_runs_figures` 169 and 168.

**How the last one was tried.** The fault of 23 December (the reason went once
the project's new R was ready) was put back. With the 3 s (tried once) and with
the wait as it is now (twice), the same four of the eight tests notice it: a
figure not drawn and a table not saved, for RT-qPCR and for Western blot. The
other four, R stopped and the project stopped, pass either way: their words are
kept elsewhere.

**Runs:**
- **The first full run** (`tools/test.sh --both`): 3,868 tests in 9.1 minutes,
  130.9 added up; step 4's took 10.5 and 150.1, with 14 tests fewer (main has
  Quarto's since). The start of single-cell's held step was still the slow one.
- **The final code**: 3,868 tests, 3,864 passed, 4 failed, 147 skipped, the same
  ones as in step 4's run. It took 10.9 minutes, 155.9 added up, while another
  thread was building on this Mac, so its times say nothing.
- **The four** are those known from step 4: `own_lock` and `own_environment`
  inside the lock that this run was itself in, `no_figure_has_bold_text`, and
  PubOmixR's version.
- **Once only**, in the first full run:
  `cell_map::figures::a_figure_from_seurat_has_the_maps_own_dots`. The test lets
  one warning of Seurat's through by its words, and here R's "Warning message:"
  came as a piece of its own. It passed alone and in the final run. Mended in
  step 3.
- **The held tests** ran twice with nothing else in their final form, and in
  the final run beside the other thread's build: all passed.

## 14. Step 3 as built (2026-12-25)

The repeats of section 3.2 are out, a commit for each group (A and B share
theirs), and the shaky figure test of step 2 is mended. Sandhill itself is
unchanged. 16 big tests went, one became five, and there are 116 lines fewer.

**Where the rule of each test that went is tested now:**

| Test that went | Tested now by |
| --- | --- |
| Daemon, `step_runs::tables`: `a_blots_comparison_that_ends_early_is_put_away`, `…_keeps_the_old_files_until_the_end`, `…_is_put_in_place_as_one` | RT-qPCR's three (`a_pcr_comparison_…`), `a_blots_comparison_goes_on_at_every_request` with a blot's own files, and the small `a_run_leaves_one_outcome_once`, which takes a blot now |
| App, `blots_draw_errors`, Compare groups: figure not drawn, table not saved, R stopped; and with the project closed: figure not drawn, R stopped, Stop | the same six in `qpcr_draw_errors`; on a blot's page `compare_groups_can_be_stopped` and `a_table_not_saved_while_the_project_is_closed_is_told` |
| App, `blots_draw_errors`: Normalise's figures not drawn, and stopped | the same two of a step that has only figures in `qpcr_draw_errors`: `reference_genes_says_why_its_figure_was_not_drawn`, `reference_genes_can_be_stopped_while_it_draws`; on Normalise's own page `normalise_says_when_r_stopped`, `normalise_stays_done_when_its_figures_are_stopped`, and `the_steps_say_when_there_is_no_r` |
| App, `guide_closing::closing_names_the_step_that_goes_on_and_its_result_is_there_later` | `step_runs`: `a_closed_projects_step_goes_on_and_is_joined` (Cancel, the question and its buttons) and `a_step_that_finished_meanwhile_says_when`; `step_runs_figures` for Find changed genes' words and its line in History. That every file is there is checked in each of the five new tests |
| `guide_closing::quitting_names_the_step_that_goes_on_without_the_window` | `step_runs::quitting_leaves_the_step_to_the_background_program` |
| `guide_closing::stop_all_ends_a_long_step_in_seconds` | `step_runs::stop_all_stops_the_step` |
| `guide_closing::an_r_that_an_agent_used_stays` | the daemon's `close_project::a_kernel_in_use_stays_and_the_guide_takes_it_back` |
| `step_runs::stop_kernels_and_close_stops_the_step` | `step_runs::stop_kernels_and_close_ends_an_agents_card`, which checks its words, History and `steps.R` too |

**What else changed:**
- **B.** 30 tests that ran in both R kernels run in one: IRkernel for Compare
  groups, Ark for the rest, and the first R there is where that one is
  missing. In `figures.rs` the two that section 3.2 names keep both, and so do
  three more: R gone between two requests, and the two of missing figures.
  The tests about stopping, killing and errors keep both as well. Those of
  results on another disk ran in one before, and Compare groups' among them
  take IRkernel now too.
- **D.** The five Guides are `closing_leaves_bulk_rna_seqs_step` and its four
  neighbours.
- **E.** CUT&RUN's test is called what it checks now:
  `the_ai_finds_changed_regions_by_the_spike_in`.
- **F.** Immunofluorescence opens Sandhill twice instead of three times. Only
  its card goes away until the report is written again, so a first report has
  to be there. RT-qPCR's and Western blot's opened it once already.
- **The figure test** (`cell_map`) collects what R says and judges it whole:
  nothing, or Seurat's one warning. Anything more still fails.

**A slip on the way.** The small test's new row for a blot first named
RT-qPCR's file, and 10,000 cases said so at once: Sandhill always writes a
blot's comparison into its own file. With that name mended all 10,000 pass.
The daemon was right.

**Tried again on the final code.** Four rules were broken in the program, one
at a time, and the test that has to notice each did: answers changed while a
blot's comparison ran (the gap of section 4.2), a blot's older comparison left
standing when R ends, Stop that doesn't reach Ark, and a page that doesn't say
that Stop Kernels and Close stopped the step.

**Runs.** "Before" is step 2's first full run and "after" this step's on its
final code. The 847 big tests that this step doesn't touch took 6,232 s and
6,103 s, so the two compare.

| Group | Before, added up | After |
| --- | ---: | ---: |
| A. A blot's comparison in the daemon (4 tests, now 1) | 121 s | 15 s |
| B. One R kernel (the other 29 tests) | 769 s | 416 s |
| C. A blot's page after a problem (13 tests, now 5) | 102 s | 33 s |
| D. Closing and quitting (8 tests, now 7) | 160 s | 91 s |
| E. The AI's walks (3 tests) | 163 s | 58 s |
| F. The Report pages (11 tests) | 55 s | 31 s |

- **The whole run**: 3,856 tests in 8.2 minutes, 116.7 added up, where it was
  3,868 in 9.1 and 130.9. By name exactly the tests above went and came.
- **Less than planned**, about 725 s and not 1,020. Most of the difference is
  in group B, whose tests in `figures.rs` step 2 had already made quicker.
- **3,852 passed and 4 failed**, the four known from steps 2 and 4: `own_lock`
  and `own_environment` inside the lock that this run was itself in,
  `no_figure_has_bold_text`, and PubOmixR's version. 147 were skipped and 27
  left out a part, the same ones as before.
- **clippy** and `cargo fmt` are clean on the final code on both sides.

## 15. Step 5 as built (2026-12-25)

Each side's big tests are one program: `crates/daemon/tests/all.rs` with 90
files and `app/tests/all.rs` with 154. No file moved, and Sandhill itself is
unchanged. The eight files of `proto` and the one of `link` are small and stay
programs of their own.

| | Before | After |
| --- | ---: | ---: |
| Test programs, both sides | 260 | 18 |
| … of them for big tests | 253 | 11 |
| … on the disk | 51.2 GB | 0.73 GB |

A folder that built the old programs keeps them until someone clears its
`target` and `app/target`.

**No test is lost.** Every program's own list of its tests was taken before and
after: 3,875 names, 19 of them run only by hand. All are there after, the same
19 by hand, and three are new: `every_file_is_named` on each side, and
`a_joined_programs_tests_are_said_by_their_files` for the runner.

**The guards of section 6:**
- *A file that nobody names* fails `every_file_is_named`. Tried with a stray
  file on each side.
- *The environment.* Not a lock, as section 6 had it, but a process: under a
  plain `cargo test`, a test that puts something in its environment starts
  itself again alone (`common::ran_apart`, which `support::sandhilld` asks for
  the screen tests). A lock would have kept what the app remembers of the first
  test's home. It also doesn't help the daemon's eight files that change their
  environment, since the other tests would not take it. `guide_bench::alone` is
  gone, with its line in 120 places. Under `tools/test.sh` nothing changes: each
  test had a process of its own and has it still.
- *A test that starts its own program again by name* was one, in `attach.rs`.

**What a run says stays as it was**: `plots::r_plots_show_up`, without the
program's name. So the times kept from earlier runs still count, the tests that
go by the clock still run last, and a skipped test has the name it had.

**A slip on the way.** In the first full run three tests of `blots_control`
passed, but had skipped themselves: each opens two analyses one after the
other, and the lock had put the environment back in between. The names of the
skipped tests, compared with step 3's, showed it. Both analyses are made before
the app opens now, as in `guide_ai_bench`. No other test took the lock twice.

**GitHub.** Its workflows call `tools/test.sh` with `--workspace`, `--locked`
and `--no-fail-fast`, and no test by its file, so they stand as they are; one
comment in `mac-app.yml` spoke of the many programs. The minutes saved there are
still an estimate: nothing was pushed.

**Runs**, on the final code with `tools/test.sh --both`:
- 3,859 tests in 8.2 minutes, 116.9 added up; step 3's were 3,856 in 8.2 and
  116.7. As section 7 said, step 5 changes nothing there.
- 3,854 passed and 5 failed: the four known from steps 2 to 4, and
  `documents_on_disk` once: a cell didn't run after Shift+Enter, most likely
  because the key was lost while the cell was drawn again after a change on
  disk. The test itself is unchanged; it passed in the first full run of this
  step, and three times after. Not mended.
- 147 were skipped and 27 left out a part, by name the same as in step 3's.
- Under a plain `cargo test`: 32 tests of the daemon, the eight files among
  them, and 35 of the app, from files that had never shared a program. All
  passed but `own_lock`, which can't lock inside the lock that I run tests in,
  and `agent_notes`, once, with 20 at a time: its card stayed after Dismiss,
  most likely a press lost in the same way. It passed three times after. Not
  mended.
- **clippy** and `cargo fmt` are clean on the final code on both sides.
- **For Linux** the workspace was checked with clippy too, on this Mac
  (`cargo-zigbuild clippy --target x86_64-unknown-linux-musl --workspace
  --all-targets -- -D warnings`). It refused one line of step 3, in
  `step_runs/tables.rs`: a parameter that only a Mac uses. That is mended, and
  no other step had any. The tests themselves were not run on Linux.
