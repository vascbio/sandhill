# Native Shell 0.12.0 in Sandhill

2026-12-31 (Juanjose, 2026-12-30: "把 nsh 升级到 0.12.0"). The app and its Terminal
crate pin the stable 0.12.0 packages from crates.io, from 0.11.1. The
[release](https://github.com/longbridge/nsh/releases/tag/v0.12.0) came out on
2026-12-30. By its own count it has 1,066 changes since 0.11.0, so the "about a
thousand" of the [last record](nsh-0.11.1-upgrade.md) was right, and it "changes
more default behavior than 0.11 did". The licence (Apache-2.0), the least Rust
(1.97) and the least macOS (14) are the same. In the lock file only the eight
nsh crates move.

Juanjose chose from a plan first (Q1717, Q1718; it is this file at 8d743b325):
upgrade now, with all three of its extras.

- **Pictures in Markdown at their own size.** Done, below.
- **A mouse's wheel that glides.** Done, below.
- **Buttons on notifications.** Not part of this. They are designed first, on a
  page of their own.

The rule for the rest: what can stay as it was stays. What the release mends, or
does as other Mac apps do, is taken.

## What had to change

| | |
| --- | --- |
| Versions | Nine pins in `app/Cargo.toml` and `app/terminal/Cargo.toml`, and the lock file. |
| Sandhill's own code | Five places in four files. `Editor`'s `on_change` now gives an `EditorChange` with the text in its `value`: `editor/mod.rs`, `panes/bottom/console.rs`, and twice in the tests of `editor/language/completion.rs`. A pressed notification has its name in `id`: `notifications.rs`. |
| The two patched copies | Made anew from the published crates, with Sandhill's changes applied again ("Local patches", below). |
| Tests | Four files ("The tests' driver", below). |

Nothing under `crates/` changed.

## Kept as it was

0.12.0 changed these. Sandhill's copies of nsh, or its own code, set them back:

| 0.12.0 | In Sandhill |
| --- | --- |
| A text's height is no longer rounded up to a whole point (#8496). Sandhill's interface lines are 1.35 times their size, so ten labels under one another would take 162 points in place of 170, and every page would move up a little. | Rounded up as before (two calls in the macOS copy). |
| A line of text stands on a pixel of the screen, as in a browser (#7955). In Sandhill's rows it stood half a point to a point higher. The plan had missed this; the pictures side by side showed it. | On whole points as before (one line in the macOS copy). |
| A table's scroll views take the wheel, and a line of theirs is 10 points, half a row (#7881). A notch moved a table half as far as before. Also missed by the plan. | A row for each line, both ways (`wheel_line_height` in the `nsh-base` copy). |
| Pictures that share a line have square corners. | Round, as one on its own has (the `nsh-base` copy). |

## What is different now

The numbers are nsh's pull requests. What stands here with a number and is not
named under Verification was read in the release and its code, not tried in a
window by itself.

| | |
| --- | --- |
| **Look** | In rendered Markdown and a notebook's text cells, a picture has its own size, also among words, and pictures with nothing, a space or one line break between them stand side by side where they fit (#8663; Juanjose, Q1717). Before, only pictures that touched had their own size, one under another; the others were three quarters of a line tall. The AI's replies and Help do the same. |
| | A Latin word or a number inside Chinese text, with no space typed, had a small gap on one side only. Now it has none on either (#8856). |
| | Lines are exactly as far apart as the app asks (#8946): Monaco, if picked as the code font, loses 2 points over three lines. SF, SF Mono, Menlo and PingFang stay. |
| | Menus and popups stand up to half a point nearer to where they were asked to be, and right-aligned cells of a Markdown table up to half a pixel further to the side. Both show only when two pictures are compared point by point. |
| **Shortcuts** | None changes. A menu left open closes when ⌘Tab or ⌘\` goes to another app or window (#8590). A press on a button leaves the keyboard with what has it, such as the cell map or a conversation (#8839), so its keys go on working. |
| **Typing** | The hidden field that takes the typing goes to the caret when a scroll ends or something is typed, not at each step of the scroll (#9053). Text being composed has the field's own colour (#8495). In the message box, dragging after a double click takes whole words, after a triple click whole paragraphs (#8432), and Markdown beside Chinese is read there as in the replies (#8596). |
| **Scrolling** | A notch of a mouse's wheel glides (next section). |
| | The tables that draw only what shows (the data explorer, Explore's numbers table, the Signal tab's list) scroll as other views do (#7881, #8396): fingers that drift sideways a little no longer move the columns, a clearly slanted move goes both ways, and at a table's end the page around it goes on. In New Table, two fingers over the numbers got stuck there before. A sideways wheel over the table's titles moves the columns too. |
| | A clearly slanted move also goes both ways over what scrolls sideways inside a page that scrolls down (#7881). |
| | After the pointer has moved, a notch scrolls what is under it (#8497). A hint no longer opens by itself when a page scrolls under a still pointer (#8615). |
| **Terminal** | Nothing: its grid is Sandhill's own. |
| **Web results** | Nothing was found in their look or use. A page gets the keyboard and gives it back more reliably (#8306, #8454, #8511, #8567). |

## The wheel that glides

`screens::place` sets `smooth_wheel` (#8418) on every window. A notch takes 0.1
to 0.2 seconds to get exactly where it jumped before. With the Mac's Reduce
Motion it jumps as before, and a trackpad is as it was. Three things had to
follow:

- **A conversation and the Console** stop following what is written at the first
  notch up from their end. A glide's first steps are hundredths of a point, less
  than what counted as a move (`agents/follow.rs`, `Place` in
  `panes/bottom/console.rs`). A property test holds the rule: whoever goes up
  goes on reading back, however small the steps. This mended an old fault too:
  with one notch up while a reply came in, the old version went back to the end
  by itself in 13 of 48 tries, the new one in none. If a scroll to the end that
  was asked for before lands during a glide, that one notch is lost, and the
  next one reads back.
- **A box inside a page** (a long output, a wide table) hands the wheel on once
  its last notch points at its edge, not when the glide arrives there.
- **A web result** can't tell a notch from two fingers, so the app notes which
  it was, and a notch that the page does not use glides in the notebook.

## Local patches

The two copies are made anew from the published crates. Their
[base](../../app/vendor/nsh-base/SANDHILL.md) and
[macOS](../../app/vendor/nsh-platform-macos/SANDHILL.md) notes say what each
change is for.

| Lines added and taken out, in `src/` | On 0.11.1 | On 0.12.0 |
| --- | --- | --- |
| `nsh-base` | +1,455 / −809 | +1,541 / −1,295 |
| `nsh-platform-macos` | +662 / −64 | +653 / −67 |

More is taken out of `nsh-base` because the release's own walk through a
snippet's blanks, which Sandhill's replaces, has grown a menu of choices.

**Went:** following the Mac's Light and Dark while the window is hidden; the
release does it. **New:** the four of "Kept as it was". **Adapted:** the wheel
handed on at the edge of a box, as the release keeps a glide for each direction.
A change on nsh's main (#9180) may make one more needless later, the one that
has a scroll view know from the start that it scrolls sideways.

## The tests' driver

- Eleven tests in `app/src/quick/measure/tests.rs` begin with one slanted turn
  of the wheel, mostly sideways. That moves only sideways now, so it became two
  turns.
- `app/tests/notebook_language.rs` opens its editor in a box without a height.
  The driver no longer takes what is in it for visible, so the box got the
  window's size.
- `app/tests/edit_menu_chat.rs`: after both agents were switched off and on in
  Settings, the message box has the keyboard again, its text still selected. The
  old driver had taken the keyboard away. In a real window both versions give it
  back: a letter typed there took the place of the selected text.
- `app/tests/motion.rs`: the driver now shows only what a moving view has in
  sight, and the shimmer's test counted all fourteen slices of its band at any
  moment. It waits for one when all of them are over the words, on a clock that
  it moves itself, and looks through a whole round before it says that there is
  no shimmer.

The check aid gained `wheel` and `fingers` (a mouse's notches and a trackpad's
moves, as the system sends them), and `compose` says where an input method's
list of characters opens.

## Verification

Both versions were built for release from the same code, but for the upgrade,
and taken through the same steps in windows of 1650 × 962 points, each with a
home and a daemon of its own, on public human data (GSE52778, and ENCODE's K562
track).

**The windows, old beside new**, in Light and Dark, about 200 pictures of each,
compared point by point and looked at: a notebook with its results, errors, long
outputs and a web table, a Python notebook, a Quarto page, scripts, rendered
Markdown and its source, a CSV as text, SVGs and a PNG, a file with Chinese and
Latin words, the Console, the Terminal, Jobs, Git's changes, Packages, Help, the
data explorer, the menus and popups, the AI pane with a long reply and a
question, an Explore session, New Table with its results and a figure page, the
Guide's steps, a pipeline that runs, stopped and failed, with its map, the cell
map near and far and coloured by a gene, the ATAC-seq quality page, the Signal
tab and the same in a window of its own, and Welcome's pages. They differ in
what "What is different now" lists under Look, in the times they show and in a
blinking caret. The two things that the plan had missed came out here.

**Keys and typing** came out the same: ⌘F, ⌥⌘F, ⌘G and ⇧⌘G in the message box,
⌘Z, Escape, typing at once after a press, in the code, a notebook's cell, a
Quarto page, the message box, the Console, the Terminal and the numbers table;
Chinese put in as an input method does, also after a scroll, with the list of
characters at the same place. The one difference is the keyboard that stays with
the cell map after a press on its button (#8839). After both agents were
switched off and on in Settings, the message box had the keyboard again in both.

**Scrolling.** Slow and quick notches, two fingers and a flick, down, back and
sideways, came to rest at the same places in both: a notebook, its long output,
its wide table and its web table (five times each), a script, a Quarto page, a
picture, a CSV, the Console, the Terminal, Packages, a conversation, the
pipeline's page and map, the cell map, the data explorer, New Table's numbers,
the Signal tab and its list, and Welcome. The differences are the ones listed
above under Scrolling: a slanted move over the notebook's wide table, for one,
took the page along in the new version alone. The glide was pictured on its way
in a document, in Welcome and in a table's own window: it ends where the jump
did.

**A web result** (a DT table in a notebook) looks and works the same: its second
page, and its search box.

**Not tried:** a real input method, a real mouse and a real trackpad (Juanjose
tries them before the merge); the image view and the picture pages of the
Immunofluorescence and Brightfield Guides, which need a Python with numpy and
tifffile that the test homes lack (the image view takes the wheel the way the
pipeline's map and the cell map do); the AI's answers from real agents.

**The full tests** (`tools/test.sh --both --no-fail-fast`) ran once on this
branch's code on main's d29ca3210: 4,181 of 4,184 passed.
`guided::pubomixr_styles_a_grouped_plot_in_a_real_r_session` and
`figure_options::no_figure_has_bold_text` fail on this Mac on every branch.
`motion::the_shimmer_shows_only_while_working_and_moving` failed because of what
the new driver counts, not because of the app ("The tests' driver"); it had
passed by chance in the trial. It was mended after the run, passed 200 times out
of 200, and nothing else has changed since. 120 tests were skipped, 124 in the
last full run: `imaging::brightfield_donor_counts_and_grades` is the one new
name, a test of other work that needs Python packages the test Python lacks, and
five ran that had been skipped. The Terminal's own 7 tests, the format and
clippy passed. Nothing under `crates/` changed, so there was nothing to check
for Linux.

**Speed and memory**, three rounds of each version by turns, each in a new
window in front; the middle one of the three. The files are this time's own, so
only the two columns can be compared, not the last record's:

| | 0.11.1 | 0.12.0 |
| --- | --- | --- |
| A notebook of 800 cells opened: the window held | 1,586 ms | 1,400 ms |
| Scrolled through in 40 steps: processor time | 9.00 s | 9.15 s |
| By two fingers, 16,000 points down: processor time | 5.69 s | 5.68 s |
| 40 notches of a mouse's wheel, 80 ms apart: processor time | 2.06 s | 2.69 s |
| Come back to from another tab: the window held | 2,499 ms | 2,265 ms |
| Memory once another file is shown | 572 MB | 565 MB |
| A script of 7,000 lines by two fingers: processor time | 2.62 s | 2.10 s |
| 50,000 lines printed in the Console: the longest hold | 18 ms | 18 ms |
| A CSV of 5,000 columns opened as text: the window held | 525 ms | 476 ms |
| A table of 200,000 rows, by two fingers down, across and back: processor time | 3.82 s | 3.63 s |
| Nothing for 3 seconds: processor time | 0.10 s | 0.10 s |

The glide is what the 40 notches pay for: about 15 ms for each, as the pictures
on its way are drawn too. The last record's row about 400 lines of 200 words is
left out: such an output shows blank in both ("Found on the way").

## Known faults of 0.12.0

Reported until 2026-12-30, 22:31, when 0.12.1 was not out (nor was it at 02:07
on 2026-12-31, after the full tests):

- **Not in Sandhill:** a dialog whose greatest height is a percentage ignores it
  (#9274). Sandhill's cards are made another way and keep theirs.
- **In 0.11.1 too:** a Chinese full-width mark such as ， or 。 leaves the caret
  too far left in the default code font (#8945). In Sandhill it is about 5
  points for each mark before it in the line, the same in both versions, in a
  script, a notebook's cell and the Console, and an input method's list opens
  there too. The message box is right. nsh mended it on its main on 2026-12-31,
  after the release (#8592). A list's rows can stay blank (#9145) and a glide
  can run past the end (#9039); both are mended on nsh's main.
  [2026-12-31: the caret is right in Sandhill now, through its copies of nsh;
  `app/vendor/nsh-base/SANDHILL.md` says how and until when. With Wrap on, the
  same fault hid letters: a row with many marks ran past the editor's edge.]
- **Only in tests:** a wait on a still screen lasts its whole time (#9284),
  mended on nsh's main.
- **Not looked into:** memory and speed, such as pictures that stay in memory
  after their window closes (#9330).

## Found on the way, in both versions

None of them comes from the upgrade, and none was touched:

- A notebook's text cell shows only the names of its pictures when the notebook
  is first opened, if they are files of the project. Once it is shown again,
  after another tab, they are there. (Pictures from the web and attachments have
  their address from the start; that is read from the code.)
  [2026-12-31: mended in `app/src/md_images.rs`. A Markdown file opened by itself
  did the same when it was the first to ask for its pictures; the one looked at
  before had them from the notebook already. While a picture was being read its
  address was empty. The Mac refuses such an address and says so a moment later,
  when the picture had come and was drawn by the same view, so that the picture
  itself counted as refused until its text was made again. Now a clear point
  stands for it until it comes, as large as the picture will be.]
- In an agent's answer a picture that can't be shown leaves a small gap where its
  name should be: one of the project, which answers don't look up, or one that the
  web doesn't have (2026-12-31). nsh forgets that a picture was refused when the
  text around it is made again, as it is with each word that comes.
  [2026-12-31: mended. Answers look up the project's pictures
  (`docs/decisions/agents.md`, Pictures in answers), and Sandhill's copy of nsh
  remembers which pictures were refused.]
- A web result in a notebook that finishes loading while another window covers
  Sandhill stays blank for good when Sandhill comes to the front within about a
  second of that (0.6 to 1.2 s were tried). After 6 seconds behind, it shows.
- An output of 400 lines of 200 words shows blank in the Console. 100 and 200
  such lines show. Up to 500 lines are drawn as one text
  (`app/src/long_output.rs`).
