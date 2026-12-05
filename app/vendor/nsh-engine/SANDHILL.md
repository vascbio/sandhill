# Sandhill's copy of nsh-engine 0.8.1

Source: crates.io release `nsh-engine` 0.8.1
(<https://github.com/longbridge/nsh>, commit
`98b97b1cca7ee1a316e22747458d11c112b44c47`, `crates/nsh-engine`),
Apache-2.0 (its `Cargo.toml`). The release ships no licence file; the
licence text, `LICENSE-APACHE` beside this file, is the one in Sandhill's
copy of nsh-base. Used through `[patch.crates-io]` in `app/Cargo.toml`.
Every file is the release's, unchanged, except the one below. This copy
leaves out `.cargo-ok`, the `tests/` folder and `Cargo.lock`, with the
`[[test]]` entry of `Cargo.toml` that points into `tests/` (Juanjose,
2026-12-04, `docs/design/less-code-plan.md`). Leave them out again when
the copy is made from a newer release.

Kept for the cell map (`docs/design/cell-map-plan.md`) until nsh makes
the same change (Juanjose, 2026-12-04, Q629). Reported to nsh's makers:
<https://github.com/longbridge/nsh/issues/4415>.

## The change

- `src/shader_surfaces.rs`: `SLOTS` is 4, not 3. A GPU view keeps up to
  four IOSurfaces (frame buffers) instead of three, so the Mac's window
  server can hold one more while the next frame is drawn.

## Why

With three, a GPU view that animates on a 60 Hz screen shows about 40
frames a second: the gaps between frames go 17, 33, 17, 33 ms. When the
window server lets a surface go a little late, none is free, and the
frame waits for the next screen refresh. Measured on 2026-12-04 on an
Apple M1 Ultra and a 60 Hz screen, with the cell map's trial view
zooming 2 million points (release build):

| Surfaces | Frames a second | Gaps between frames |
| --- | ---: | --- |
| 3 (nsh-engine 0.8.1) | 39.7 to 40.1 | 17, 33, 17, 33 ms |
| 4 (this copy) | 59.5 to 60.0 | 16.7 ms each |

Counted over about 1,050 screen refreshes each: with three surfaces, 342
frames found none free, 339 of them with one surface just shown and the
other two let go by nsh but still held by the window server; with four,
2 did, both as the animation started. Drawing a frame takes the graphics
card about 3 ms either way.

The cost is one more surface per view, width × height × 4 bytes: about
25 MB for a view of 3,300 × 1,860 pixels, at most about 67 MB at a GPU
view's largest size, 4,096 pixels a side.

Drop this copy and return to the crates.io release once nsh offers the
same (four surfaces on macOS, or one more when every free one is still
held by the window server).
