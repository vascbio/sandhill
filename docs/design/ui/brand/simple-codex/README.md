# The simplified flying crane

- `simpler.svg` gives the near wing four broad tips and the far wing three, with a single teal fade on each wing.
- `simplest.svg` pares the wings back to two tips each and uses only flat, closed shapes.

Both drawings carry the same colours and flying pose from the reference. The page uses each SVG at every size, including the 16 px mark. It compares the proposals with Sandhill’s current artwork in Light and Dark.

```sh
node docs/design/ui/brand/simple-codex/build-page.mjs
```

This uses `rsvg-convert` and writes only `../crane-simple-codex-page.html`. The page embeds the rendered artwork.
