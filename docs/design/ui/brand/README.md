# Sandhill crane mark V1.2

A sandhill crane flying up and to the right: two raised wings with feathered
tips, a teal inner feather on the front wing, a long neck and pointed beak, a
red crown with a stripe and the eye under it, and two long trailing legs.

**Status: Juanjose's own design, the app's icon since 2026-12-03.** He
rejected every redrawn crane and sent his "Sandhill IDE Logo v1.2" sheet:
"设计的图标都不行，用这个图标" ("none of the designed icons work; use this
icon"), then "只换鹤的形状" ("only change the crane's shape"). So the shape is
his, and the colours and tiles are the ones below. The paths follow the
outline of his drawing, fitted as smooth curves and cleaned by hand (the
head, the eye and the tips); his picture is not part of the repository.
[`brand-sheet.png`](brand-sheet.png) and
[`before-after.png`](before-after.png) are the boards from the approval of
V1.1 (2026-10-24), the crane before it, in the colours it had then (cream,
sage and a deeper red). Juanjose's painting of two cranes at sunset, the app
icon before V1.1, is in the git history.

```sh
python3 docs/design/ui/brand/build.py   # SVGs
node docs/design/ui/brand/render.mjs    # PNGs (Playwright)
```

Without Playwright, `rsvg-convert -w N -h N` on the same files gives the
same PNGs (as on 2026-11-14 and 2026-12-03).

## Geometry
- Four shapes on a 1024 canvas: the crane, the feather, the crown and, for
  small sizes, a second crane.
  - **The crane** is one outline (wings, body, neck, head, beak and legs), so
    it fills without seams. The stripe under the crown is a gap in it, open
    at the back of the head, and the eye is a dot at the stripe's round end.
    Where the head meets the crown, the outline runs a little under the
    crown, so no hairline of the tile shows between them.
  - **The feather** sits between the wings, with a clear gap to the front
    wing.
  - **The crown** is a crescent over the stripe, touching the head at the
    front.
- **Every version uses the same paths**; light and dark differ only in colour.
  Juanjose's light and dark pictures differ a little (the dark one has a
  fuller neck and body); the paths follow the light one.
- **The small drawing** (64 px and below) is made from the same paths: a
  thicker neck, head, beak and legs, no stripe or eye, and a larger crown. The
  wings and feather are unchanged, and the 16 px mark keeps the feather, as
  his small mark does. The menu bar template leaves the feather out, so the
  two wings stay apart in one colour.
- On the app icon the crane is about four fifths of the tile's height,
  centred, as in his app icon.

## Colours
Navy `#142844`, white `#F5F5F7`, teal `#67B7A4`, crane red `#FC6A5D` (Juanjose,
2026-11-14): the navy is unchanged and is the app's accent; the teal and red
are the file icons' and Xcode's, and neutral white replaces cream, which no
surface of the app uses. Until then: cream `#F8F1E4`, sage `#6FA38E`, red
`#E64B3C`, the brief's colours.

## Files
| File | Use |
|---|---|
| `crane/sandhill-crane-light.svg` | Navy crane on white (website, About, splash) |
| `crane/sandhill-crane-dark.svg` | White crane on navy |
| `crane/sandhill-crane-on-light.svg`, `-on-dark.svg` | The same, transparent background |
| `crane/sandhill-crane-mono-navy.svg`, `-mono-white.svg` | One colour; the feather keeps its own shape, and the crown sits on the head |
| `crane/sandhill-crane-template.svg` | macOS menu bar template: black on transparent, 18pt, the small drawing |
| `small/sandhill-mark-{64,32,24}.svg` | Small mark: the small drawing |
| `small/sandhill-mark-16.svg`, `-16-dark.svg` | 16px: the small drawing, on light and dark |
| `app-icon/app-icon-dark.svg` | The macOS app icon (the app uses it): an 824px tile with radius 185 on a 1024 canvas (Apple's grid), navy gradient, white crane |
| `app-icon/app-icon-*-small.svg` | The app icon for 16 and 32px: small drawing, larger |
| `app-icon/app-icon-light.svg` | A white alternative |
| `png/`, `app-icon/png/` | PNG renders; the app icon at 16–1024px |

## In the app
`build.py` also writes `app/assets/icon/source.svg` (the dark app icon)
and `source-small.svg` (for 16 and 32 px). `node app/assets/icon/make.mjs`
makes `icon.icns` and the Start screen's `app/assets/brand/icon.png` from
them.

It also writes `app/assets/icon/Sandhill.icon`, an Icon Composer document
with the crane in three layers (body, feather, crown) on the whole 1024
canvas: a white tile and navy crane in light, a navy tile and white crane in
dark, the crane white in tinted looks (Juanjose, 2026-11-14). `make.mjs`
compiles it with Xcode's `actool` into `Assets.car`, which macOS 26 and later
use in place of `icon.icns`. To see every look:

```sh
ictool="$(dirname "$(xcode-select -p)")/Applications/Icon Composer.app/Contents/Executables/ictool"
"$ictool" app/assets/icon/Sandhill.icon --export-image --output-file dark.png \
  --platform macOS --rendition Dark --width 512 --height 512 --scale 2
```

(`--rendition` is `Default`, `Dark`, `TintedLight`, `TintedDark`,
`ClearLight` or `ClearDark`.)
