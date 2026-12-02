# Crane redraw (design step, 2026-12-02)

Juanjose said the crane "looks like a mosquito". These are four new cranes
for his choice, drawn by hand as points and curves (nothing traced), from
what a field guide gives for a sandhill crane: the neck and legs held
straight in flight, broad wings with the outer feathers spread like
fingers, a heavy body, a straight dagger bill, red bare skin on the
forehead and crown (on the head's own outline), the eye at its edge, pale
cheeks and throat, and the drooping "bustle" when it stands.

- A. Straight flight; B. Wings mid-stroke; C. Standing, with the bustle;
  D. The head.
- Each has a large drawing (128 px and up) and a thicker small one (64 px
  and under: wider neck and legs, three or fewer fingers, more red, no
  cheek or teal).
- Layers, front to back: crown (red, with the eye left open), cheek
  (white), feather (teal), crane. Every shape is a plain path, with no masks
  or strokes; the eye is wound against the red, so it cuts under either
  fill rule. D's tiles crop its neck with a clip in these drafts; if D is
  chosen, the build cuts the neck at the tile's edge instead.

```sh
node docs/design/ui/brand/redraw/build-page.mjs   # svg/ and ../crane-redraw-page.html (needs rsvg-convert)
```

| File | What |
|---|---|
| `geometry.mjs` | Helpers: smooth outlines, tapered strokes, limbs, the wing with its fingers |
| `head.mjs` | The head every option shares |
| `poses.mjs` | The four options |
| `build-page.mjs` | Writes `svg/` and the Live page |
| `svg/` | Each option as a mark on light and dark, the small mark, the three Dock tiles and the menu bar template |

Nothing here is used by the app yet. Once an option is chosen, its paths
move into `../build.py`, which writes the brand files and the app's icon
sources as before.
