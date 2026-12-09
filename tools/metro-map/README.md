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
