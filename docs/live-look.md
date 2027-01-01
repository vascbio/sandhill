# Tuning the look without building again

Change a number in a copy of `app/src/look.rs`, save, and the open test
window shows it about 0.2 seconds later. For development only
(Juanjose, 2026-12-31, W59): nothing of it is in a built Sandhill.

```sh
tools/live-look.sh open [FOLDER]   # builds, opens a window of its own
# change numbers in app/target/live-look/edit/look.rs (and look/), save
tools/live-look.sh diff            # what you changed
tools/live-look.sh keep            # writes it into app/src/look.rs
tools/live-look.sh drop            # puts the copy back
```

- **With your own test window** (the check aid, an example project): run
  `tools/live-look.sh build` and start `app/target/live-look/sandhill` as
  you start any test build, with a home, daemon and state folder of its own.
- **The window of `open`** has those too. Its R and packages are the Mac's own:
  install nothing from it.
- **What can change**: every decimal number and every `0xRRGGBB` in `look.rs`,
  `look/` and `look/liquid/`: sizes, corners, gaps, text sizes, shadows, glass
  tints, Light's and Dark's colours. One added to the source later is there
  after the next build, with nothing to register.
- **A mistake** changes nothing in the window. The line is said there and on
  the terminal: `…/edit/look.rs:598: write 13.0: this number needs its decimal point`.
- **Not kept yet**: your changes stay in the copy, which git ignores, through
  new builds and changes to the source. Tests and other builds never read it.
  `cargo clean` in `app/` deletes it.
- **After `keep`**, look at `git diff` and run the tests: some hold a value.

## What still needs a build or a new window
- Anything that isn't a number: a minus turned into a plus, a new line, a font,
  a count (`usize`), a length of time in whole numbers.
- Numbers in other files (`px(13.0)` in a pane, its own `const`s).
- Four constants made of the look's: `DEVICE_TO_LINE`, `ROW_GAP` (the
  conversation), `CONTROL` (a figure's Options), `MOST_HEIGHT` (a picture on a
  Quarto page).
- Open the window again for the place of its three round buttons
  (`TITLE_BAR`, `TITLE_AREA`), the theme colour under Multicolor, and a table,
  cell map or Signal in a window of its own.
- What is kept only in a view starts anew at each change: the Project Settings
  dialog closes, for one. Documents, tabs, unsaved text, terminals,
  conversations and open menus stay.
- Old and new lie over each other for a moment, as panes fade: wait half a
  second before a picture.

## How it works
`tools/live-look` writes the look again into `app/target/live-look/built`,
where a number in a function asks for its value (`live_look::value`) and a
`const` is a place in memory that is set again. The cargo feature `live-look`
has `app/src/lib.rs` take that in place of `look.rs`; `app/src/live_look/`
watches the copy and makes the project's and Welcome's views again. Writing to
a Rust `static` isn't something Rust allows for: it holds only because
Sandhill's own code isn't optimised in such a build, so the feature refuses to
build with `--release`.
