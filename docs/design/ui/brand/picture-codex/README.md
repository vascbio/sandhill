# Crane from your picture

This design uses three hand-drawn SVGs. The full drawing takes its pose from the reference. The small drawings keep its S-shaped neck, bill and raised wings and vary how much of the body to show.

- `crane.svg` draws the full bird and its hand-shaped ink washes.
- `crane-small.svg` keeps both feet and uses heavier shapes for the 16–64 px mark.
- `crane-small-wings.svg` enlarges the head, wings and tail in the same space.

The SVGs use paint roles with colour fallbacks so each opens directly. `build-page.mjs` supplies the three palettes, adds the wash gradients for the brush finish and renders the labelled pixel sizes. The generated Live page embeds its artwork, including Sandhill’s current crane for comparison.

```sh
node docs/design/ui/brand/picture-codex/build-page.mjs
```

The page generator uses `rsvg-convert` and writes only `../crane-from-picture-codex-page.html`.
