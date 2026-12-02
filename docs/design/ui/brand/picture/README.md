# The crane from the reference picture (design step, 2026-12-02)

The first redraw (`../redraw/`) was turned down. This draws the crane from a
picture chosen for it: a crane in a Chinese ink-wash style, standing on one
leg with the other raised, both wings raised high with long separate
feathers, an S-curved dark neck, a long pointed bill, a red crown, a white
body, dark drooping plumes over the tail and golden legs.

The picture is a stock image whose licence is unknown, so it is only a
reference for the pose, proportions and feel. It is not in the repository.
About twenty landmarks were read from it by eye (bill tip, crown, eye, the
bends of the neck, breast, the roots and tips of each wing's feathers and of
the plumes, the joints and toes of each leg). Every outline here is drawn
from those points in code. Nothing is traced, vectorised, cut out or
embedded.

```sh
node docs/design/ui/brand/picture/build-page.mjs   # svg/ and ../crane-from-picture-page.html (needs rsvg-convert)
```

## The drawing
- **Wings:** each wing is a fan of long grey primaries, shorter pale
  secondaries over them and short white coverts over those, under a smooth
  leading edge, so the wing goes from white at the body to grey at the tips.
- **Two looks:** flat (smooth, even shapes, one tone for each part) and
  brush-and-ink (each feather starts blunt and lifts to a point, widths a
  little uneven, a paler rim under the dark plumes, neck and feathers, a
  darker stroke along each long feather, two inks in the plumes). Both are
  plain shapes with one solid fill each: no blur, gradients or masks.
- **Sizes:** the large drawing (128 px and up), and for 64 px and under
  either the raised wings and head (`bust`) or the whole crane with fewer,
  broader feathers and thicker legs (`whole`).
- **Colourings** (`colours.mjs`): the picture's own colours; a grey sandhill
  crane (red forehead, pale cheek); and Sandhill's settled navy, teal and red,
  with the teal on the wing or on the plumes. One-colour drawings keep the
  neck, the near wing and the plumes apart with a thin line of the tile's
  colour; the picture's colours draw a thin ink line around the white parts
  on light grounds and around the dark ones on dark grounds. On the page
  these lines are drawn as strokes; when a drawing is built for the app they
  become shapes of their own (cuts, or outline layers).

| File | What |
|---|---|
| `geometry.mjs` | Helpers: smooth outlines, feathers and plumes (`blade`), necks and legs (`limb`) |
| `crane.mjs` | The skeleton and every part, by look and size |
| `colours.mjs` | The colourings, on the light and dark tiles |
| `render.mjs` | A colouring as a Dock tile or a mark, as SVG |
| `build-page.mjs`, `page.css` | Writes `svg/` and the Live page |
| `svg/` | Each colouring as a Dock tile (flat and brush, light and dark) and as the two small marks (light and dark) |

Nothing here is used by the app. Once a drawing is chosen, its paths move
into `../build.py`, which writes the brand files and the app's icon sources
as before.
