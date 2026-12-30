# Native Shell 0.11.1 in Sandhill

2026-12-30 (Juanjose: "把 nsh 升级到 0.11.1"). The app and its Terminal crate
pin the stable 0.11.1 packages from crates.io, from 0.11.0. It is a release
of fixes and speed: the
[release notes](https://github.com/longbridge/nsh/releases/tag/v0.11.1) say
that it adds no API and removes none, and nothing in Sandhill's own code had
to change to build. Nothing was given a new look. The licence (Apache-2.0) and
the least Rust (1.97) are the same.

In the lock file, besides the nsh crates, only what `nsh-core` 0.11.1 asks
for moved: `resvg` and `usvg` 0.48.1 to 0.51.0, `skrifa` 0.44.0 to 0.50.0,
`read-fonts` 0.41.0 to 0.47.0 and `harfrust` 0.12.0 to 0.16.2. New are
`filtra`, `filtra_core`, `filtra_kernels` and `filtra_types` 0.1.1 and
`fearless_simd` 1.4.0. Their licences are Apache-2.0 or MIT, which
`notices/about.toml` accepts already, and none asks for a newer Rust than
1.97.

0.12.0 came out on the same day, with about a thousand changes. It is a job
of its own.

## Changes reviewed

| Release change | Effect on Sandhill |
| --- | --- |
| With Wrap off, the editor draws a line's first 10,000 characters and then "⋯" (#7814) | A sequence of 30,000 letters on one line, or a count table's header of 5,000 cells, showed whole before. Sandhill's copy draws 100,000 (`DRAWN_CHARS`), so those look as they did. A longer line ends in "⋯"; 0.11.0 drew nothing at the end of a line of a million letters. What is past the end can still be found, changed and saved, and the Wrap button shows it. |
| A key the message box (`RichEditor`) has no use for goes on to the app's own (#7917, #7990) | ⌘F, ⌥⌘F, ⌘G and ⇧⌘G pressed there opened Find in the document behind it, or moved it. `handle_keys` in `app/src/agents/view.rs` keeps them, so they do nothing there, as before. Escape goes on: it answers a question with Cancel and brings the panes back around one that fills the window also when the box took the keyboard after that, as `docs/decisions/look.md` and `docs/decisions/window.md` have it. Before, it did nothing then. The menus' shortcuts never came this way. |
| A press ends what an input method composes where it was typed (#7636) | Used as it is. |
| Only the oldest value on its way counts as an editor's own echo (#7984) | The Console's and the completion's use of it stand. |
| The first press during a scroll's glide is a press (#8026) | Used as it is. |
| A web page's cancelled loading is no error, and its page lets go before it stops (#7935) | The web results' own patch (the wheel over them) is applied again beside it. |
| A selection ends as its view goes (#7496), and layers of text are made once in sight (#7997) | The long outputs' patch is applied again beside them. |
| The Dock brings back a minimised window (#7582, #7709), and waiting to quit no longer stops the Mac from logging out (#7813) | Used as they are. |
| SVGs are drawn with resvg 0.51 and refused when nested too deeply (#8069, #8133) | The metro map, ggplot's own SVGs, one with 12,000 points and one with Chinese words look the same. |
| `DataTable`, Markdown, popups, images read again when their file changes | Used as they are. |
| Charts, Calendar, Slider, ColorPicker, JS, the updater, Android, iOS, Windows, Linux and the web | Not used, or not on the Mac. |

## Tests' driver

An input with `autoFocus` made in a step keeps the focus over the calls
before it in that step. No test had to change. Two gained a check:
`app/tests/editor.rs` (a line of 30,000 letters is drawn to its end) and
`app/tests/edit_menu_chat.rs` (Find's keys and Escape in the message box).
Both failed on the release as it is, the second at ⌘F.

## Local patches

The two copies are made anew from the published crates, and Sandhill's
changes applied again. Each was looked for in 0.11.1 first: the release has
none of them, so none went. Their
[base](../../app/vendor/nsh-base/SANDHILL.md) and
[macOS](../../app/vendor/nsh-platform-macos/SANDHILL.md) notes say what each
is for.

| | Lines added and taken out, on 0.11.0 | On 0.11.1 |
| --- | --- | --- |
| `nsh-base` | +1,450 / −808 | +1,455 / −809 |
| `nsh-platform-macos` | +663 / −65 | +662 / −64 |

**Went:** none. **New:** `DRAWN_CHARS`, above.

The workarounds in Sandhill's own code stay too: a card that closes still
fades or shrinks, not both (`closing_layout` in `app/src/look/motion.rs`), and
the numbers table still gives its cell the keyboard back after a press. The
two calls that nsh hides from its documentation, which the long outputs use,
work as before (`app/tests/long_output.rs`).

## Verification

**The windows, old beside new.** Both versions were built for release and
taken through the same steps, in Light and Dark: a notebook with its
results, plots, errors and long outputs, a Python notebook, a Quarto page, a
script, rendered Markdown, a CSV as text, SVGs and a PNG, the Console, the
Terminal, Variables, the data explorer, Welcome, General, Agents, Start an
Analysis, the menus, the AI pane with a long reply, the Guide's steps, the
pipeline's page with its map, an Explore session, New Table with its result
and Options…, a figure page, and the cell map (20,000 cells, near and far,
coloured by a gene). The pictures were compared point by point and looked at:
they differ only in the times they show. Dragging the lines between the
panes, minimising, and Chinese text being composed (put in as an input method
does) came out the same in both.

**Keys**, pressed in both windows: ⌘F, ⌥⌘F, ⌘G and ⇧⌘G in the message box do
nothing in either, and ⌘F in the code opens Find in both. Letters typed at
once after a press in the code, in the box, in a notebook's cell and in the
Console arrive there in both. Escape in the box while the AI pane fills the
window did nothing in 0.11.0 and brings the panes back now. That it cancels a
question too is read from the code: both listen for the key in the same way.

**A web result** (a DT table in a notebook) looks the same in both, in Light
and Dark. The wheel over it scrolls the notebook in both, and in 0.11.1 a press
on its page 2 shows that page. The screen tests draw no web pages.

**Not tried:** a real input method, a trackpad's glide, and logging out.

**The full tests** (`tools/test.sh --both --no-fail-fast`) ran on this branch's
code on main's 40d5464ad: 4,174 of 4,177 passed.
`guided::pubomixr_styles_a_grouped_plot_in_a_real_r_session` and
`figure_options::no_figure_has_bold_text` fail on this Mac on every branch.
`agent_stop::stop_ends_a_claude_code_turn_when_claude_code_says_so` failed
too: the line "Claude Code hasn't stopped yet" never came. It passes alone,
failed once in 20 runs slowed down, and had not failed in the full runs before.
The daemon says that a turn is busy before it adds the turn's message, and a
Stop between the two would be kept for the turn before; that is read from the
code, which is the same as before, and was not tried on 0.11.0. 124 tests were
skipped, 121 in the last full run: the three more are new tests of other work
that need Python packages the test Python lacks. The branch was then moved onto
c921b4820 (Explore's statistics and pages), and the format, clippy and the
tests that either side touches were run again.

**Speed and memory**, three rounds of each version by turns, each in a new
window, with the Mac's screen locked; the middle one of the three:

| | 0.11.0 | 0.11.1 |
| --- | --- | --- |
| A notebook of 800 cells opened: the window held | 911 ms | 839 ms |
| Scrolled through in 40 steps: processor time | 3.35 s | 3.41 s |
| Come back to from another tab: the window held | 1,394 ms | 1,378 ms |
| Memory once another file is shown and scrolled | 337 MB | 183 MB |
| 50,000 lines printed in the Console: the longest hold | 17 ms | 5 ms |
| 400 lines of 200 words in the Console: processor time | 3.33 s | 3.22 s |
| A CSV of 5,000 columns opened as text: the window held | 1,282 ms | 1,277 ms |
| A table of 200,000 rows, 40 pages down, 12 columns across and back: processor time | 2.92 s | 2.91 s |

A line of a million letters takes as long to open as before (3.8 seconds;
1.4 with the release's 10,000).
