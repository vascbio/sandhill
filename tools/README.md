# Running the tests

`tools/test.sh` runs the tests that `cargo test` would in the current folder
with the arguments given: a crate's small tests as one program, and every
other test as a process of its own, 16 at once or as many as the computer has
cores (`SANDHILL_TESTS_AT_ONCE` or `-- --test-threads` says another number).
`tools/test.sh --both` runs the daemon's side and the app's together.

- The daemon's big tests are one program, `crates/daemon/tests/all.rs`, and
  the app's another, `app/tests/all.rs`. A new test file gets a line there.
  `tools/test.sh --test all plots::` runs one file's tests.
- All of them run, whatever fails. It ends with the failed ones, the line that
  runs only those again, the ten slowest, and which tests were skipped and
  what was missing. On GitHub the last also goes to the run's summary page.
- A test that was named and didn't end fails the run.
- With `--second-go`, each test that failed runs once more by itself, and only
  one that fails again fails the run. Those that passed then are named. When
  more than 10 failed, none runs again.
- A full run on a Mac waits until no other goes on, through
  `/private/tmp/sandhill-full-tests.lock`. A few named tests don't wait.
- The seconds of each test are kept beside the repository's history
  (`.git/sandhill-test-times.tsv`), so that the longest start first.
- Arguments it doesn't know go to `cargo test`, which goes on working by itself.

# Phase 2 nuclei gate

Run `tools/score_nuclei.py` from the Sandhill checkout. It reads the saved
analysis folders and writes a new CSV wherever you specify. It uses the
same one-to-one overlap calculation as Sandhill's **Try on a Few**
comparison.

Use Sandhill's Python on the Mac. The path comes from the daemon's
`OWN_FOLDER`, imaging tool directory and environment prefix. Sandhill adds
scikit-image to this environment when you add InstanSeg or the classical way.

```sh
IMAGING_PY="$HOME/.sandhill/environment/imaging-tools/conda/envs/sandhill-imaging/bin/python"
```

The commands below use example paths. Replace each `/path/to/…` with your
folder or file. The CSV path must be new.

## BBBC039

Download [images.zip](https://data.broadinstitute.org/bbbc/BBBC039/images.zip),
[masks.zip](https://data.broadinstitute.org/bbbc/BBBC039/masks.zip) and
[metadata.zip](https://data.broadinstitute.org/bbbc/BBBC039/metadata.zip)
from [BBBC039](https://bbbc.broadinstitute.org/BBBC039). Unzip all three.
Use `metadata/test.txt` to select the 50 TIFFs for Sandhill, keeping their
original names. Point the scorer at the extracted PNG masks and the same
test list. It requires all 50 test fields and skips training and validation
fields. Importing only the 50 test fields also keeps other fields from
affecting the run's automatic diameter estimate.

```sh
"$IMAGING_PY" -IB tools/score_nuclei.py bbbc039 \
  "/path/to/BBBC039 InstanSeg analysis" "/path/to/BBBC039/masks" \
  "/path/to/BBBC039/metadata/test.txt" --csv "$PWD/bbbc039-instanseg.csv"

"$IMAGING_PY" -IB tools/score_nuclei.py bbbc039 \
  "/path/to/BBBC039 classical analysis" "/path/to/BBBC039/masks" \
  "/path/to/BBBC039/metadata/test.txt" --csv "$PWD/bbbc039-classical.csv"
```

InstanSeg passes with at least 90% recall and 90% precision over the 50
fields. The classical run records both without a pass line. The PNG decoder
joins pixels with the same nonzero red value when they touch along an edge
or corner, following the [Broad's example decoder](https://gist.github.com/jccaicedo/15e811722fca51e3ae90e8b43057f075).

## Kromp's S-BSST265

Download [dataset.zip](https://www.ebi.ac.uk/biostudies/files/S-BSST265/dataset.zip)
from [BioStudies](https://www.ebi.ac.uk/biostudies/studies/S-BSST265) and
unzip it. Run Sandhill on the TIFFs in `rawimages/`. Give the scorer the
TIFF masks in `groundtruth/`. Both folders use corresponding file names.
The TIFFs use zero for background and a separate positive integer for each
nucleus. The archive also includes drawings in SVG. The scorer uses the
TIFF masks. [Dataset paper](https://doi.org/10.1038/s41597-020-00608-w) ·
[Archive folder layout](https://github.com/instanseg/instanseg/blob/v0.1.2/instanseg/utils/data_download.py#L1301-L1319)

```sh
"$IMAGING_PY" -IB tools/score_nuclei.py kromp \
  "/path/to/Kromp analysis" "/path/to/S-BSST265/groundtruth" \
  --csv "$PWD/kromp.csv"
```

Kromp's numbers have no pass line. For the whole set, expect 79 fields.
The command reports a smaller set when the analysis and mask folder cover
the same subset.

## Apple graphics chip and processor

Run the same fields in two separate Sandhill analysis folders with the
same finder, model, image settings and cell-finding settings. Use Apple's
graphics chip for the first and the processor for the second.

```sh
"$IMAGING_PY" -IB tools/score_nuclei.py devices \
  "/path/to/Graphics chip analysis" "/path/to/Processor analysis" \
  --csv "$PWD/chip-vs-processor.csv"
```

Each field's agreement is the number of matches divided by the larger
nucleus count of the two runs. The overall score divides all matches by
the sum of those larger counts across fields and passes at 99%. Extra
nuclei count against the score regardless of which device found them.

## Reading the scores

- Finish **Find the cells** and any fixes before scoring. The tool uses
  the current full run in `.sandhill/analysis.json` and the `nuclei.tif` and
  `cells.csv` it points to for each field. The **Revised fields** column
  counts fields using a saved result from **Check the cells**.
- The score includes saved splits, merges and drawn nuclei. It leaves
  out nuclei marked removed or within excluded regions. The published
  masks cover the whole field, so omitted regions can lower recall.
  Score before making fixes for a measure of the automatic finder alone.
  Edits made after seeing the hand-drawn masks can inflate the score.
- A match requires at least 50% overlap measured as shared pixels divided
  by all pixels in either outline. Each nucleus can match at most once.
  Recall is matches divided by hand-drawn nuclei. Precision is matches
  divided by found nuclei. Totals use pooled counts. A share with nothing
  to divide by is shown as `N/A`, and a completely empty run cannot pass.
- Keep original file names and pixel grids. Matching uses the source
  file name, and a field's TIFF and its mask must have the same dimensions.
  A shifted or flipped image can still have the same dimensions.
- Score the pinned InstanSeg model from the phase plan. Training on a
  gate set or tuning settings after seeing its scores invalidates an
  independent check. For the device comparison, identical input settings
  and the same treatment of manual fixes matter.
- A completed score exits with code 0 if the total passes or has no pass
  line, and code 1 if it fails. An input or output error exits with code 2.

Run the synthetic tests from the checkout with the same kind of Python.

```sh
"$IMAGING_PY" -IB tools/test_score_nuclei.py -v
```
