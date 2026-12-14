# The metro map's converter

Made in phase 0 of [the metro map plan](../../docs/design/metro-map-plan.md)
(2026-12-09). Run by the developer when a pin moves, never by Sandhill.
Both scripts read nf-core's files as data and never run them; use the
Mac's own Python, isolated, never a personal environment:

```sh
# nf-core/rnaseq's source at the pinned commit, each download in a new folder
C=f24c6c0e9469d04975d87c3a8bf9020800978782
curl -L -o src.tar.gz https://codeload.github.com/nf-core/rnaseq/tar.gz/$C
mkdir src && tar -xzf src.tar.gz -C src

# 1. Every step the pin can run, by its full name
/usr/bin/python3 -I tools/metro-map/pin_steps.py src/rnaseq-$C $C \
    > tests/fixtures/pipeline/nf-core-rnaseq-3.28.0-steps.txt

# 2. The map file, from the release's SVG and .mmd
/usr/bin/python3 -I tools/metro-map/convert.py \
    src/rnaseq-$C/docs/images/nf-core-rnaseq_metro_map_animated.svg \
    src/rnaseq-$C/assets/metro_map.mmd \
    tests/fixtures/pipeline/nf-core-rnaseq-3.28.0-steps.txt \
    nf-core/rnaseq 3.28.0 $C > crates/daemon/assets/quick/metro/nf-core-rnaseq.json
```

`convert.py` stops, saying why, when the SVG and the `.mmd` disagree
(lines, stations, names, steps), when a step pattern is not of the one
shape it knows, when a piece of line can't be traced from one station to
the next, or when a stretch doesn't start and end within a point of its
stations. It prints how many of the pin's steps match a station.

The map file's licence and what was changed are in
`crates/daemon/assets/quick/metro/NOTICE`.

## nf-core/atacseq: a map of Sandhill's own (phase 3, 2026-12-09)

nf-core ships no metro map for nf-core/atacseq, so Sandhill writes one:
`nf-core-atacseq/metro_map.mmd`, laid out by nf-metro into
`nf-core-atacseq/metro_map.svg`. nf-metro runs only when the map or the
pin changes, on the lab server from the container nf-metro publishes, in a
fresh folder deleted afterwards; nothing is installed:

```sh
# On the server, in a fresh folder D (Apptainer is there)
APPTAINER_CACHEDIR=$D/cache apptainer pull nf-metro-2.1.0.sif \
    docker://quay.io/biocontainers/nf-metro:2.1.0--pyhdfd78af_0
apptainer exec nf-metro-2.1.0.sif nf-metro validate metro_map.mmd
# --validate: nf-metro's own checks on the drawn picture (a line through a
# station's name, two lines on one stroke) refuse a bad layout
apptainer exec nf-metro-2.1.0.sif nf-metro render metro_map.mmd \
    -o metro_map.svg --theme light --validate
# Against a run's full step names (a preview's graph names each step
# without its subworkflow, so --dag matches nothing)
apptainer exec nf-metro-2.1.0.sif nf-metro check-mapping metro_map.mmd \
    --processes steps.txt
```

Then on this Mac, as for nf-core/rnaseq, each download in a new folder:

```sh
C=73155d2b59d37f521e3f00228d559031d2e7847f
curl -L -o src.tar.gz https://codeload.github.com/nf-core/atacseq/tar.gz/$C
mkdir src && tar -xzf src.tar.gz -C src
/usr/bin/python3 -I tools/metro-map/pin_steps.py src/atacseq-$C $C nf-core/atacseq \
    > tests/fixtures/pipeline/nf-core-atacseq-2.2.0dev-steps.txt
/usr/bin/python3 -I tools/metro-map/convert.py \
    tools/metro-map/nf-core-atacseq/metro_map.svg \
    tools/metro-map/nf-core-atacseq/metro_map.mmd \
    tests/fixtures/pipeline/nf-core-atacseq-2.2.0dev-steps.txt \
    nf-core/atacseq 2.2.0dev $C \
    tools/metro-map/nf-core-atacseq/metro_map.svg \
    tools/metro-map/nf-core-atacseq/metro_map.mmd \
    > atacseq-unpacked.json
/usr/bin/python3 -I tools/metro-map/pack.py atacseq-unpacked.json \
    > crates/daemon/assets/quick/metro/nf-core-atacseq.json
```

The daemon's table for it is `ATACSEQ` in
`crates/daemon/src/quick/reads/pipeline/map.rs`; its tests check it against
the pin's steps, a real run's and Nextflow's own graph of one
(`tests/fixtures/pipeline/nf-core-atacseq-2.2.0dev-*.txt`).

## nf-core/chipseq: a map of Sandhill's own (phase 4, 2026-12-09)

nf-core/chipseq ships only a grey picture drawn by hand, with no step
names, so Sandhill writes its map as for nf-core/atacseq, in that picture's
order: `nf-core-chipseq/metro_map.mmd`, laid out by nf-metro into
`nf-core-chipseq/metro_map.svg`, in the same way (the commands above, in a
fresh folder on the server). Then on this Mac, each download in a new
folder:

```sh
C=fa365ecb616c651435211a39d9c4815468e9021f
curl -L -o src.tar.gz https://codeload.github.com/nf-core/chipseq/tar.gz/$C
mkdir src && tar -xzf src.tar.gz -C src
/usr/bin/python3 -I tools/metro-map/pin_steps.py src/chipseq-$C $C nf-core/chipseq \
    > tests/fixtures/pipeline/nf-core-chipseq-2.2.0dev-steps.txt
/usr/bin/python3 -I tools/metro-map/convert.py \
    tools/metro-map/nf-core-chipseq/metro_map.svg \
    tools/metro-map/nf-core-chipseq/metro_map.mmd \
    tests/fixtures/pipeline/nf-core-chipseq-2.2.0dev-steps.txt \
    nf-core/chipseq 2.2.0dev $C \
    tools/metro-map/nf-core-chipseq/metro_map.svg \
    tools/metro-map/nf-core-chipseq/metro_map.mmd \
    > chipseq-unpacked.json
/usr/bin/python3 -I tools/metro-map/pack.py chipseq-unpacked.json \
    > crates/daemon/assets/quick/metro/nf-core-chipseq.json
```

The daemon's table for it is `CHIPSEQ` in
`crates/daemon/src/quick/reads/pipeline/map.rs`, with Sandhill's settings
(`files::chip_params`: deepTools draws only each sample's fingerprint). Its
tests check it against the pin's steps and a real run's
(`tests/fixtures/pipeline/nf-core-chipseq-2.2.0dev-*.txt`).

## nf-core/cutandrun: a map of Sandhill's own (phase 5, 2026-12-11)

nf-core/cutandrun ships only a flow picture drawn by hand
(`docs/images/cutandrun-flow-diagram-v3.0.png`), so Sandhill writes its map
as for nf-core/chipseq, in that picture's order:
`nf-core-cutandrun/metro_map.mmd`, laid out by nf-metro into
`nf-core-cutandrun/metro_map.svg`, in the same way (the commands above, in a
fresh folder on the server). One map serves CUT&RUN and CUT&Tag: the
pipeline runs both alike. A station's name must fit on one line (nf-metro
wraps a long one, which the converter can't carry: "Correlation and PCA"
became "Correlation"). Then on this Mac, each download in a new folder:

```sh
C=4dbdddb27145752199a0932b6b17d8bb9daeef28
curl -L -o src.tar.gz https://codeload.github.com/nf-core/cutandrun/tar.gz/$C
mkdir src && tar -xzf src.tar.gz -C src
/usr/bin/python3 -I tools/metro-map/pin_steps.py src/cutandrun-$C $C nf-core/cutandrun \
    > tests/fixtures/pipeline/nf-core-cutandrun-3.3.0dev-steps.txt
/usr/bin/python3 -I tools/metro-map/convert.py \
    tools/metro-map/nf-core-cutandrun/metro_map.svg \
    tools/metro-map/nf-core-cutandrun/metro_map.mmd \
    tests/fixtures/pipeline/nf-core-cutandrun-3.3.0dev-steps.txt \
    nf-core/cutandrun 3.3.0dev $C \
    tools/metro-map/nf-core-cutandrun/metro_map.svg \
    tools/metro-map/nf-core-cutandrun/metro_map.mmd \
    > cutandrun-unpacked.json
/usr/bin/python3 -I tools/metro-map/pack.py cutandrun-unpacked.json \
    > crates/daemon/assets/quick/metro/nf-core-cutandrun.json
```

The daemon's table for it is `CUTANDRUN` in
`crates/daemon/src/quick/reads/pipeline/map.rs`, with Sandhill's settings
(`files::cut_params`: no heat maps; SEACR, or MACS2 against input DNA; the
spike-in only when named). Its tests check every one of the pin's steps
lands at the station written out for it, and a real run's steps
(`tests/fixtures/pipeline/nf-core-cutandrun-3.3.0dev-*.txt`).

## Packing Sandhill's own maps (2026-12-13)

nf-metro keeps 50 units round every box's content and as much between boxes,
and widens the gaps again to fit its curves; none of its settings removes
that room (measured in `docs/design/metro-map-plan.md`, "The empty space").
So the three maps of Sandhill's own put three boxes in each row (Juanjose,
2026-12-13, Q1308) and go through `pack.py` after `convert.py` (the
commands above): each box drawn round its stations, their names and its
lines' bends (14 units left and right, 12 above and below, never narrower
than its title), the boxes 24 units apart in a row and the rows 30 apart,
a row keeping its lines' height, and the lines between boxes drawn again
with rounded corners. A line nf-metro routes through a box with no stop of
its own (ATAC-seq's groups through Alignment quality) keeps its path there.
Every station keeps its name and steps, so the daemon's tables and a run's
report don't change. `pack.py` stops, saying why, when a line no longer
starts and ends at its stations, a station or its name leaves its box, two
boxes overlap, or a line crosses a box it doesn't pass through. Bulk
RNA-seq's map stays as nf-core drew it (Q1309) and is not packed.
