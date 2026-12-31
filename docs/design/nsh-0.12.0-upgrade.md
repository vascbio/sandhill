# Native Shell 0.12.0 in Sandhill: the plan

2026-12-30 (Juanjose: "把 nsh 升级到 0.12.0"). **A plan: nothing in Sandhill
has changed yet.** It waits for Juanjose's choice: upgrade now, wait for
0.12.1, or not for now. What is said below was tried in a copy of the
repository, "the trial". Its code is kept on this Mac only, as
`refs/trial/nsh-0.12.0` in this repository; delete that once this is merged or
dropped.

The [release](https://github.com/longbridge/nsh/releases/tag/v0.12.0) came out
on 2026-12-30. By its own count it has 1,066 changes since 0.11.0, so the
"about a thousand" of the [last record](nsh-0.11.1-upgrade.md) was right, and
it "changes more default behavior than 0.11 did". The licence (Apache-2.0),
the least Rust (1.97) and the least macOS (14) are the same. In the lock file
only the eight nsh crates move.

## Recommendation

**Upgrade now**, and keep what can stay as it is. Juanjose asked for it, and
Sandhill stays on nsh's newest release (`CLAUDE.md`). It builds after five
small edits, Sandhill's own changes to nsh all fit, the app's 13 tests that
failed pass with three test files changed (one of these changes is still to be
checked in a real window), and no known fault of 0.12.0 was found to reach
Sandhill. The risk is its size: something that no test sees may look or behave
differently, so the two versions are compared in windows before anything is
merged. Nothing in it is urgent: not upgrading breaks nothing.

What speaks for waiting: a release of fixes usually follows within three days
(it did after 0.6.0, 0.7.0, 0.8.0, 0.10.0 and 0.11.0, not after 0.9.0), and
nsh's main branch had 143 more changes 15 hours after this one, many of them
fixes. The long checks would then run once. The plan takes that in: it looks
for 0.12.1 right before the long checks and moves to it if it is out. If
0.12.1 comes only after the merge, it is one more job like 0.11.1's.

## What has to change

| | |
| --- | --- |
| Versions | Nine pins in `app/Cargo.toml` and `app/terminal/Cargo.toml`, and the lock file. |
| Sandhill's own code | Five places in four files. `Editor`'s `on_change` now gives an `EditorChange` with the text in its `value`: `editor/mod.rs`, `panes/bottom/console.rs`, and twice in the tests of `editor/language/completion.rs`. A pressed notification has its name in `id`: `notifications.rs`. Nothing else that the release renamed or took away is used. |
| The two patched copies | Made anew from the published crates, with Sandhill's changes applied again (next section). |
| Tests | Three files ("The tests' driver", below). |
| Words that name 0.11.1 | The comments beside the pins, both `SANDHILL.md`, four comments in the code, `docs/design.md`, `docs/decisions/look.md`, `docs/decisions/editor-and-kernels.md`, `docs/design/less-code-plan.md` and `CLAUDE.md`. |

Nothing under `crates/` changes.

## Sandhill's changes to nsh

Each was looked for in 0.12.0 first, and all that are still needed were put
back on it: the trial builds, and clippy finds nothing.

| Lines added and taken out, in `src/` | On 0.11.1 | On 0.12.0 |
| --- | --- | --- |
| `nsh-base` | +1,455 / −809 | +1,519 / −1,295 |
| `nsh-platform-macos` | +662 / −64 | +658 / −55 |

More is taken out of `nsh-base` because the release's own walk through a
snippet's blanks, which Sandhill's replaces, has grown a menu of choices.

- **Goes:** following the Mac's Light and Dark while the window is hidden
  (`src/system.rs`). The release does it.
- **New:** texts as tall as before, in whole points (`src/text.rs`, two
  calls; "Look", below).
- **Adapted:** the wheel handed on at the edge of a scroll view inside
  another. The release keeps a glide for each direction now.
- **All others stay** as their notes say: 0.12.0 has none of them. A change on
  nsh's main (#9180) may make one more needless later, the one that has a
  scroll view know from the start that it scrolls sideways.

## What would be different

**Kept** stays as it is now. **Taken** comes with the release: it mends
something, or it is how other Mac apps work, or keeping the old way would mean
undoing nsh's own. The numbers are nsh's pull requests. All of it comes from the
release's notes, the code of both versions and small programs: no window of
Sandhill on 0.12.0 has been opened yet.

| | 0.12.0 | Plan |
| --- | --- | --- |
| **Look** | A text's height is no longer rounded up to a whole point (#8496). Sandhill's interface lines are 1.35 times their size, so ten labels of 12 points under one another take 162 points in place of 170, and every page would move up a little. | **Kept**, by two calls in the macOS copy. In a small program that lays out Sandhill's sizes with the Mac's own text (the `look` one in the trial), every text, row, card and paragraph is then where it was. |
| | In rendered Markdown, a picture among words has its own size, and so have pictures with a space or one line break between them, side by side where they fit (#8663). In 0.11.1 all of these are three quarters of a line tall, too small to read. Only pictures that touch, `![](a)![](b)`, have their own size there, one under another; 0.12.0 puts these side by side too. A picture alone in its paragraph is the same in both. | **Kept** in rendered Markdown files and notebook text cells, by `app/src/md_images.rs`: pictures that touch get a paragraph each and the others the old height, by going over the parsed document as `without_web` does. It isn't written yet. If it proves awkward, about 60 of the release's old lines go back into the `nsh-base` copy instead. The AI's replies and Help don't go through that file: a picture there would show the new way. The new way everywhere is a choice below, and the better one. |
| | A Latin word or a number inside Chinese text, with no space typed, had a small gap on one side only. Now it has none on either (#8856), and such a line is about 2 points narrower. | **Taken**: it mends a fault. Keeping it would mean dropping one call. |
| | Lines are exactly as far apart as the app asks (#8946). Some fonts were looser: Monaco, if picked as the code font, loses 2 points over three lines, and Japanese letters more. SF, SF Mono, Menlo and PingFang stay. | **Taken**. |
| | A figure that is narrower than its place leaves no blank band under it (#8525). | **Taken**. Sandhill's figures mostly have a place as wide as themselves. The ATAC-seq quality page's (`chart` in `reads/atac/figures.rs`) is looked at in a window. |
| **Shortcuts** | None was found that changes. A menu or popup left open closes when ⌘Tab or ⌘\` goes to another app or window (#8590), as the Mac's own do. With the mouse it did already. | **Taken**. |
| | A press on a button leaves the keyboard with what has it, such as the cell map or a conversation (#8839), so its keys go on working. A press on the page or on text to select still takes it. | **Taken**. |
| **Typing** | The hidden field that takes the typing stays where it is while the text scrolls, and goes to the caret when the scroll ends or something is typed (#9053). It never waits while Chinese is being composed. | **Taken**: less work for each scroll. nsh says that it did not try it with a real input method, so the plan does. |
| | Text being composed has the field's own colour (#8495). Carets stay on their text when the app changes the text around them (#8451). In the message box, dragging after a double click takes whole words, after a triple click whole paragraphs (#8432). Markdown beside Chinese is read there as in the replies (#8596): bold works right before a Chinese character, text between single tildes stays as typed, and a bare link ends at Chinese punctuation. | **Taken**. |
| **Scrolling** | The tables that draw only what shows (the data explorer, Explore's numbers table, the Signal tab's list) scroll as other views do (#7881, #8396). Fingers that drift sideways a little no longer move the columns; a clearly slanted move goes both ways. At a table's end the page around it goes on, as Juanjose decided for outputs on 2026-11-23. | **Taken**. It is the difference most likely to be noticed. The old way was the table's own handling of the wheel, which is gone. |
| | A clearly slanted move also goes both ways over what scrolls sideways inside a page that scrolls down: a Guide's wide table, a notebook's table, Git's changes (#7881). 0.11.1 moves only one of the two. | **Taken**. |
| | After the pointer has moved, a mouse wheel's notch scrolls what is under it (#8497). A hint no longer opens by itself when a page scrolls under a still pointer (#8615). A conversation hears all of a scroll that began on it (#8484); the image view, the pipeline's map, the cell map and the Signal tab did already. | **Taken**. |
| **Terminal** | Nothing was found that reaches it: its grid is Sandhill's own. Its 7 tests pass on the trial. | |
| **Web results** | No difference in their look was found. A page gets the keyboard and gives it back more reliably (#8306, #8454, #8511, #8567). Only the page itself can send messages to the app, not a frame in it (#8307); Sandhill's wheel over a result sends its from the page. | **Taken**. |
| **Speed** | Below. | **Taken**. |

Other changes were read and touch nothing in Sandhill: right-to-left text,
formulas, slanted gradients, borders of scroll views, nsh's own title bar,
terminal, storage and sound, and all that is for JavaScript, Windows, Linux,
the web, iOS or Android. Three more reach Sandhill and shouldn't show: a field
goes back to its value whenever the app writes to it (#7538; Sandhill's fields
store each letter as it is typed), a field that is switched off loses the
keyboard (#7857; the sample size page's while it works, and the plot window's
width and height), and moving by words in the message box is faster and stops
at the same places (#9016).

## Speed

nsh's own measurements, on a Mac, of what Sandhill uses too:

| | 0.11 | 0.12.0 |
| --- | --- | --- |
| 600 cells that change all the time: frames a second | 88 | 120 |
| The same: processor time for a frame | 15.9 ms | 5.8 ms |
| 40 paragraphs while the window is resized: memory | 79 MB | 41 MB |
| A view drawn by the graphics card (the cell map is one), woken 30 times a second: processor | 7.0 to 7.3% | 4.3% |
| A Markdown table of 1,000 rows and 6 columns opened | 297 ms | 98 ms |
| One of the Mac's own question boxes (#8775), from the call to its first picture | 360 ms | 94 ms |

Views that are gone no longer pile up in memory while no window shows (#8593).
One thing gets slower: replacing 10,000 matches at once, from 15.7 to 20.1 ms.

Measured here, with nsh's plain editor and not with Sandhill, in a build that is
not optimised: the same scroll through 2,000 lines takes 17% fewer processor
instructions (42.0 and 34.8 billion), and the same lines show at its end. But it
took **more** processor time, 4.2 and 12.6 seconds (13.0 and 23.7 billion
cycles). That is probably the tests' driver waiting between its steps (next
section), which isn't proven. Sandhill itself has not been timed; step 5 times
real scrolling.

## The tests' driver

The app's tests ran once on the trial: 2,093 of 2,106 passed. The 13 that
failed have three causes, all in how a test drives the app or what it expects.
With these three files changed, the 13 pass:

- Eleven in `app/src/quick/measure/tests.rs` begin with one slanted turn of the
  wheel, mostly sideways. That moves only sideways now (#7881, #8396), so it
  becomes two turns.
- `app/tests/notebook_language.rs` opens its editor in a box without a height.
  Both versions lay it out the same, 0 high. The driver no longer takes what is
  in it for visible, so the box gets the window's size.
- `app/tests/edit_menu_chat.rs`: each window keeps its own keyboard focus, as on
  the Mac (#8850), so the message box still has the keyboard after the agents
  were switched off and on in Settings, and the Edit menu offers Copy there.
  **What a real window does, in both versions, is looked at before this
  expectation is changed.**

Two tests that scroll a long page take longer, 16 to 41 seconds and 56 to 83.
The driver scrolls 10 points at a time and waits out a frame when nothing new
is drawn. Before, the hidden field moved each time, which counted as something
new. That is read from the code; nsh's plain editor alone does the same (1.4 and
13.6 seconds). All the big tests together take as long as before.

Compared by name with the last full run, no test was newly skipped. Three more
tests and a part of a fourth ran, as this run had the Ark kernel.

## Known faults, and 0.12.1

0.12.1 was not out on 2026-12-30 at 22:31. The faults reported until then:

- **Not in Sandhill:** a dialog whose greatest height is a percentage ignores
  it (#9274). Sandhill's cards are made another way and keep theirs, at every
  size tried.
- **In 0.11.1 too:** the caret drifts after Chinese full-width punctuation in
  the default code font (#8945; not looked at in Sandhill). A list's rows can
  stay blank (#9145) and a glide can run past the end (#9039); both are mended
  on nsh's main.
- **Only in tests:** a wait on a still screen lasts its whole time (#9284),
  mended on nsh's main.
- **Not looked into:** memory and speed, such as pictures that stay in memory
  after their window closes (#9330).

## New, only if Juanjose picks it

None is part of the plan unless picked.

1. **Pictures in Markdown at their own size, as on GitHub** (recommended). Today two
   figures written on lines that follow one another, or one among words, are too
   small to read. A Quarto page already shows a picture at its own size. It is
   less work than keeping the old way. In return, pictures that touch in the
   source stand side by side, no longer one under another.
2. **A mouse wheel that glides** (`smooth_wheel`, #8418): a notch of an ordinary
   wheel moves the page smoothly, not in a jump. A trackpad stays as it is.
3. **Buttons on notifications** (#7798), such as Open on "Codex asks to run a
   command". It needs a design of its own first.

For later, and only in the code: `EditorChange`'s `edits` could replace
Sandhill's own working out of what was typed, and three workarounds may no
longer be needed (`panes/side/data/widths.rs`, `panes/side/data/view_state.rs`
and the narrowed parent in `plot_image.rs`).

## The steps, once approved

1. Look for 0.12.1. If it is out, read its notes and use it from here on.
2. Commit the move: versions, the two copies, the five places, the tests.
3. Commit what is kept as it was: the texts' heights, and the pictures in
   Markdown, unless Juanjose picks the new way, with a small test of what becomes
   of each kind. The tests' driver measures text roughly and can't show the
   heights, so the `look` program runs again on the finished copy.
4. Commit what Juanjose picked, if anything, and the notes above.
5. Look for 0.12.1 once more, then check the final code:
   - **Windows, old beside new**, in Light and Dark: the pages of the last
     record, the ATAC-seq quality page, a Markdown file with pictures, and
     Chinese text with Latin words in it.
   - **Keys** as last time, the arrow keys in the cell map and in a conversation
     after a press on a button beside it, and the Edit menu in the message box
     after the agents were switched off and on.
   - **Typing** in the code, a notebook's cell, a Quarto page, the message box,
     the Console, the Terminal and the numbers table. Chinese is put in as an
     input method does, also after a scroll, with a look at where the list of
     characters would open.
   - **Scrolling** the three tables with a trackpad's events, a mouse wheel's
     notches, and the wheel over long outputs and web results; a slanted scroll
     over a Guide's wide table in its page; a conversation while a reply comes in;
     the image view, the pipeline's map, the cell map and the Signal tab.
   - **A web result**: a DT table's search box, its second page and the wheel.
   - **Speed and memory**: the last record's table, and a long file scrolled by a
     trackpad's events, three rounds by turns.
   - `tools/test.sh --both --no-fail-fast` once, when no other thread runs its
     own, then the Terminal's tests by name (`-p sandhill-terminal`; the full run
     leaves them out) and clippy. The skipped tests are compared by name.
     Linux's clippy only if something under `crates/` changed after all.
6. A page with the pictures side by side, and the question whether to merge.
   Before it, Juanjose tries two things for a minute in a test window, as only a
   person can: writing Chinese with the real input method after a scroll, and
   two fingers on a table.
7. Then a fast-forward of the local main, nothing pushed. The Brightfield Guide
   is being built in `app/` at the same time: whoever merges second takes the
   other's work in first and runs the tests that it touches again.

## What ran for this plan, and what didn't

Ran on the trial: the build of the app, the Terminal and the daemon; clippy for
the app and the Terminal; the app's tests once, before the three test files
and the heights were changed; after that only the 13 that had failed, and the
Terminal's 7.

Not run: any window, any timing of Sandhill, the app's full tests with the
heights changed, and the daemon's tests, whose code doesn't use nsh.
