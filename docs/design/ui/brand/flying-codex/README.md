# Flying crane from your picture

`crane.svg` is the full drawing. Its hand-drawn curves form the neck, long bill, feet and individual feathers. A small, fixed grain sits over the gold lines and teal-to-white fills. `crane-small.svg` keeps the same flight pose with solid shapes for sizes up to 64 px.

The Live page compares these drawings with the current brand assets. It uses the full drawing for the macOS 26 tile previews and the small one for the older navy icon’s 32 px slot and the in-app previews. The native icon packaging is a separate step after approval.

```sh
node docs/design/ui/brand/flying-codex/build-page.mjs
```

This uses `rsvg-convert` and writes only `../crane-flying-codex-page.html`. All images used in the Live page are embedded.
