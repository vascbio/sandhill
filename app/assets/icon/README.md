# App icon

The Sandhill crane V1.2, Juanjose's own design (2026-12-03), from
`docs/design/ui/brand`. `source.svg` is the app icon: an 824 px rounded tile
on Apple's 1024 px grid, navy, with the white crane. `source-small.svg` is the
version drawn for 16 and 32 px (a thicker neck and legs, a larger crown, no
eye stripe). Both are written by
`docs/design/ui/brand/build.py`; change them there, then make the icon:

```sh
python3 docs/design/ui/brand/build.py   # if the crane changed
node app/assets/icon/make.mjs
```

`make.mjs` adds the soft shadow macOS icons have to the large sizes and
renders them with Tauri's icon tool (fetched by npx). The 16 and 32 px sizes
in `icon.icns` come from `source-small.svg`. It also writes
`../brand/icon.png`, which the Start screen shows, and compiles
`Sandhill.icon` (also from `build.py`) into `Assets.car` with Xcode's
`actool` (Xcode 26 or later). The bundle (`.github/workflows/mac-app.yml`)
and `app/bundle-mac.sh` bundle the catalog and the fallback
`Sandhill.icns`. Both icon keys in `Info.plist` use Xcode's resource name,
`Sandhill`. macOS 26 and later draw the catalog's light, dark, tinted and
clear appearances. The generator checks that the compiled catalog contains
distinct light and dark entries as well as the entry used for tinted and
clear.

Until October 2026 the icon was Juanjose's painting of two cranes at sunset,
and from then until December 2026 the V1.1 crane; both are in the git history.
