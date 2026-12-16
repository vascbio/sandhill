# Native Shell 0.10.0 in Sandhill

2026-12-16. The app and its Terminal crate pin the stable 0.10.0 packages
from crates.io. The existing features still have the same names.
[Release notes](https://github.com/longbridge/nsh/releases/tag/v0.10.0)
and [upgrade guide](https://nsh.dev/releases/upgrade/) describe the changes.

## Breaking changes reviewed

| Release change | Effect on Sandhill |
| --- | --- |
| Component refs for Combobox and Slider | Sandhill calls Rust builders and uses no TSX refs. |
| macOS signing becomes opt-in in `nsh package` | Sandhill's bundle workflow handles packaging and signing itself. |
| wgpu 30 | The cell map supplies optional entries for occupied vertex buffer slots and checks the result of mapping the test's off-screen pixels. nsh still owns presentation of the live surface. |
| Package and updater Rust APIs | The app builds without the nsh updater and does not load nsh packages or extensions. |
| Added Rust enum variants and fields, shared drawings and canvas decoding | The app uses builders and existing defaults for windows, text and scroll behavior. It does not construct the affected environments or decode canvas operations. |
| Tailwind theme values for rounding, size, line height and weight | Sandhill sets its UI metrics in Rust. |
| Selection color opacity | nsh uses the specified alpha for translucent custom tints. Sandhill's own selection painting, including the Terminal grid and Data Explorer overlays, continues to use the app's palette. |
| Event batching, focus event order and input modality | Related writes in a handler are seen together by effects. App batches remain in place. nsh delivers focus exit before entry and retains the input modality across modifier shortcuts. |
| Root navigation pop, animation callback timing, JS responder pans, Carousel and Slider direction, Resizable Tab stops, fit-content words, macOS popup activation, iOS menu order and development host identity | The relevant UI changes are fit-content text retaining its longest word and AppKit popup panels opening without activating their app. Sandhill does not rely on the changed navigation or animation callbacks. The other changes concern browser or mobile input, components Sandhill does not use in this manner, or non-macOS hosts. |
| quickjs-jit 0.15.0 | Sandhill disables nsh's JS engine. Notebook WebKit outputs are separate. |
| Stricter styles, config reads, duplicate core and package layout checks | Sandhill uses typed style builders and neither loads an `nsh.json` nor serves nsh packages. The app and Terminal version pins resolve to one nsh-core. |
| Input helpers and native layout coordinates in tests | The app's screen tests use the Rust headless driver. The AI test pastes its multiline Markdown in one operation so the driver's bare Enter events do not submit it early through the single-line keyboard input. The layout coordinate change is for native views in scroll containers. |

## Local patches

The two vendored manifests and sources come from the published crates.
Their [base](../../app/vendor/nsh-base/SANDHILL.md) and
[macOS](../../app/vendor/nsh-platform-macos/SANDHILL.md) notes record which
parts of each patch are still needed. In particular, the popup's
click-through setup still has to run before the panel appears.

[nsh PR #6192](https://github.com/longbridge/nsh/pull/6192) fixes
[#6188](https://github.com/longbridge/nsh/issues/6188). Sandhill keeps the
existing separation of scroll views from reactive page content, the Your
samples layout, and the figure Options dialog. The Options dialog still
batches opening and saving its fields in
`app/src/quick/guided/figure_options/mod.rs`. Explore a Table batches the
Keep response in `app/src/quick/measure/session.rs` and restores the saved
scroll position in `app/src/quick/measure/view/mod.rs`.

## Verification

App formatting and Clippy with warnings denied passed. The full app test
run completed all targets. Its sole failure was the AI test's early
submission during multiline input. The corrected test passed on rerun.
Tests that require pandas, a Python language server response, or a
dedicated OmicVerse test environment reported those parts as skipped.

The Metal test drew and read back the shader's palette colors. The
standalone test windows displayed the same human K562 Signal track and
the same simulated human cell map on both versions. The upgraded GPU
view reported 34,930 drawn cells and submitted 24 frames in the zoom
check. The main display was locked, so the comparison pictures came from
the test windows' view captures.
