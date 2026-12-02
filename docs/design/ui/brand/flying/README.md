# The flying crane (design step, 2026-12-02)

The cranes in `../redraw/` and `../picture/` were turned down: too stiff and
spiky, with feathers like the teeth of a comb. This one is drawn from a new
picture: a red-crowned crane flying up and to the left in a Chinese
decorative style, on one line from the bill to the toes, with a teal neck, a
red crown and a golden bill, a white body and wings raised in a V, each
feather a rounded shape in a thin gold line, teal shading that fades to
white, and dark legs trailing behind.

The picture is someone else's drawing, so it is only a reference for the
pose, proportions, feather pattern and colours. It is not in the
repository. It was looked at beside the drawing at the same size, never laid
over it. The neck, head, throat and belly were measured from it at a dozen
sample rows and columns (where each edge and each colour starts and ends);
the wings, legs and toes come from landmarks read by eye. Every outline here
is written in code as smooth curves through those few points, and the
feathers are made by rule. Nothing is traced, vectorised automatically, cut
out or embedded.

```sh
node docs/design/ui/brand/flying/build-page.mjs   # svg/ and ../crane-flying-page.html (needs rsvg-convert)
```

## The drawing
- **Wings:** each wing is a patch between its leading and trailing edges.
  The long flight feathers lie in one row, each over the next one in, with
  rounded tips that turn a little aside; three rows of shorter coverts lie
  over them, and a white leading edge with a gold line runs along the top.
- **The teal:** one wash under each wing, darkest low near the body and
  fading to white towards the tips, so the gold lines run over one
  continuous shade. The thigh feathers, the throat and the belly have fades
  of their own.
- **Lines:** one thin gold line round every feather and part, the same
  weight at every large size.
- **Sizes:** the large drawing for 128 px and up, and a small drawing for
  64 px and under: the same crane with fewer, broader feathers, no thin
  lines, a solid gold edge round the whole bird, a larger crown and one line
  for the legs.
- **Colourings** (`colours.mjs`): the picture's own (gold lines, teal,
  red crown) and Sandhill's settled navy, teal and red (navy lines, which
  turn light slate on the navy tile so they don't vanish).
- **The grain:** the picture has a fine grain over its colours. It is tried
  on the page (`grainFilter` in `render.mjs`) but not used in the icon: it
  disappears at 256 px and under, where the Dock shows it.

| File | What |
|---|---|
| `geometry.mjs` | Helpers: smooth outlines, curves along a wing's edge, feathers and legs (`limb`) |
| `crane.mjs` | The landmarks, the wings, body, neck, head, legs and thigh feathers, large and small |
| `colours.mjs` | The colourings, on the light and dark tiles |
| `render.mjs` | A colouring as a Dock tile, a mark or the crane alone, as SVG |
| `build-page.mjs`, `page.css` | Writes `svg/` and the Live page |
| `svg/` | Each colouring alone, on the light, dark and older-macOS tiles, and the small drawing (light, dark, older-macOS tile); one tile with the grain |

Nothing here is used by the app. Once a drawing is chosen, its paths move
into `../build.py`, which writes the brand files and the app's icon sources
as before.
