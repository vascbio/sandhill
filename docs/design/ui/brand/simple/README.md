# The simple crane (design step, 2026-12-02)

The flying crane in `../flying/` was found too complex. This draws the same
crane from the reference picture (flying up to the left on one line from
bill to toes, both wings raised in a V, a long neck and trailing legs; white,
teal, gold, a red crown and a golden bill) as a few large shapes, for an app
icon, at two levels of simple.

The picture is someone else's drawing, so it is only a reference for the pose
and colours. It is not in the repository. The shapes follow the points measured
for the flying crane (bill, head, neck and body outline, the line of each
wing, the legs), looked at beside the picture and never laid over it; the big
feathers are placed by hand along those lines, and every outline is written
in code as smooth curves through a few points. Nothing is traced, vectorised automatically, cut out or embedded.

```sh
node docs/design/ui/brand/simple/build-page.mjs   # svg/ and ../crane-simple-page.html (needs rsvg-convert)
```

## The drawing
- **Wings:** each wing is four big feathers along its back, long fingers at
  its tip (four on the near wing, three on the far one) and one white shape
  over their roots, its lower edge in a few round scallops.
- **Body:** the white of the head, neck and body in one outline, a teal face
  and throat, the teal thigh feathers in one shape, two legs.
- **Head:** a red crown, an eye (a white ring and a dark pupil) and a golden
  bill.
- **One drawing for every size,** from the 1024 Dock tile to 16 px, on macOS
  26 and on older macOS alike.
- **Levels** (`colours.mjs`, `render.mjs`): Simpler has one soft teal fade per
  wing (deep teal by the body to pale teal at the tips) and a thin gold edge
  round the white of each wing; Simplest is solid fills only.
- **On the tiles:** on the white Light tile the crane's white is a pale
  grey-teal (`#DCE6E5`) so the bird shows at 32 px (`pure: true` keeps it
  white, for comparison); on the navy tile the legs are grey-teal so they
  don't vanish.

| File | What |
|---|---|
| `geometry.mjs` | Helpers: smooth outlines, curves, feathers and legs (`limb`) |
| `crane.mjs` | The wings, body, neck, head, thighs and legs |
| `colours.mjs` | Each level's colours, on the light and dark tiles |
| `render.mjs` | A level as a Dock tile or the crane alone, as SVG |
| `build-page.mjs`, `page.css` | Writes `svg/` and the Live page |
| `svg/` | Each level alone (light, dark) and on the light (pale and pure white), dark and older-macOS tiles |

Nothing here is used by the app. Once a drawing is chosen, its paths move
into `../build.py`, which writes the brand files and the app's icon sources
as before.
