# Native Shell 0.11.0 in Sandhill

2026-12-25 (Juanjose: "move nsh up to 0.11.0"). The app and its Terminal
crate pin the stable 0.11.0 packages from crates.io, from 0.10.0. Nothing in
Sandhill was given a new look. The release notes of
[0.10.1](https://github.com/longbridge/nsh/releases/tag/v0.10.1) and
[0.11.0](https://github.com/longbridge/nsh/releases/tag/v0.11.0) and the
[upgrade guide](https://nsh.dev/releases/upgrade/) describe the changes.
The licences don't change (Apache-2.0, Rust 1.97 or later); besides the nsh
crates only `taffy` moved in the lock file (0.16 to 0.17).

## Breaking changes reviewed

| Release change | Effect on Sandhill |
| --- | --- |
| The `OpenDialog` and `SaveDialog` builders are gone; `FileDialog` picks files or folders, not both | `app/src/checks.rs` has an `OpenDialog` of its own over `file_dialog()`. Three choosers take a file or a folder in one panel (Add Data, Start an Analysis, a skill): a small patch, `folders_too`, keeps that. |
| A table takes the platform's focus as it is pressed, with either button (#6686) | In the numbers table (New Table) the picked cell's box lost the keyboard to the table. `app/src/quick/measure/view/grid.rs` gives it back in the same step, after a press on a cell or on any heading and after a right-click. (At first it did so a frame later; what was typed in between was lost. On the Mac 0.10.0 did it too, there and in the other places tried: `app/vendor/nsh-platform-macos/SANDHILL.md`, 2026-12-26.) The data explorer's keys work as before; the Signal tab's list hears its keys the same way, but was not tried with a track. |
| An overlay that opens focuses nothing (#7259) | With 0.10.0 the first control of a popup took the keyboard as it opened. With the AI pane's model list open, the message box keeps it now, as `docs/decisions/agents.md` has it: its edge stays dark, and Tab no longer rings "Claude Code". What is typed went to the message box before too, and the arrows move as they did. Two popups hold a field. The outline asked for the keyboard itself; the context panel's "Keep in mind" (a conversation with Claude Code) relied on the old way, so what was typed went into the message, and it now asks too (`app/tests/message_box_lines_claude.rs`). A note left there from before has the caret at its end, where 0.10.0 selected it. |
| Borders are laid out in whole device pixels (#7205) | On a screen that isn't Retina a hairline of half a point takes a whole one. The numbers table counts its frame's lines as drawn. On a Retina screen nothing moves. |
| Text stays selected while a button is pressed (#7486) | A button beside a selected output no longer clears it. Sandhill's own code reads only its editors' selections, which don't change. |
| Launch links on macOS come after the app's code has run (#7359) | `app/src/quick/one_file.rs` listens for opened files as long as Sandhill runs, and nsh keeps those that came before. |
| A table follows the order of `columns`, and scrolls while `loading` (#7140, #7434) | Sandhill's tables neither let nsh reorder columns nor use its `loading`. |
| The GPU device closes 30 seconds after the last GPU view goes (#7465) | The cell map makes its pipelines and buffers in `prepare` and keeps none in a static. It came back the same after more than a minute on another tab. |
| New variants in `DataTableEvent` and others, for exhaustive matches | None in Sandhill had to change. |
| Select and Combobox popups, Menu typing, NavStack, shared elements, DiffView, Android, Windows, packages and the updater | Not used, or not on the Mac. |

## Tests' driver

- `on_pick_paths` and `on_pick_save_path` are `on_open_dialog` and
  `on_save_dialog`.
- It no longer types into a read-only input, as the Mac doesn't. That
  showed a fault that 0.10.0 had brought in: what is typed after a press in
  an old run's code in the Console was lost. It goes to the prompt again
  (`EditorReadOnlyTyping`), and `app/tests/long_output.rs` types a key there.
- An idle window draws less often, and `wait_until` looks again only when
  the window draws. A wait for something off the screen can then last to its
  end though it is true: `support::wait_outside` looks by the clock.

## Local patches

The two copies are made anew from the published crates, and only what the
release still lacks is applied again. Their
[base](../../app/vendor/nsh-base/SANDHILL.md) and
[macOS](../../app/vendor/nsh-platform-macos/SANDHILL.md) notes say what went
and what stays.

| | Lines added and taken out, on 0.10.0 | On 0.11.0 |
| --- | --- | --- |
| `nsh-base` | +1,514 / −812 | +1,426 / −806 |
| `nsh-platform-macos` | +574 / −63 | +461 / −56 |

**Went:** copying a long output whole (`long_text.rs`), popups that let the
pointer through, a completion's range carried through typing, and three of
the table's seven calls. **New:** `folders_too`, and the input under
read-only code that still takes typing.

The long outputs now use `nsh_core::selection::SelectionDocument` through
two calls that nsh hides from its documentation. They can change in any
release: `app/tests/long_output.rs` covers them.

The workarounds in Sandhill's own code that
[the last upgrade](nsh-0.10.0-upgrade.md) lists stay as they are; they were
not looked at again.

## Old faults looked at again

- A press or key lost when its view is drawn again as it goes down is still
  lost in the tests' driver, as in 0.10.0.
- A terminal that floods the window (3 million lines) still holds it up once
  for 0.6 to 1 second.
- With the AI pane's model list open, the keyboard's mark is in one place
  only, the message box (above).

## Verification

**The windows, old beside new.** Both versions were built for release and
taken through the same steps, light and dark: Start an Analysis, General and
Agents in Welcome, the editor, a notebook, a Quarto page, the AI pane, a
Guide's step, the numbers table, Variables, the data explorer, the Terminal,
the card a table file opens with and the cell map. The pictures differ in the
times and the new session's random name they show and, with the model list
open, in the message box's edge and the ring that Tab gave the list (above).
The keys were compared too, and are the same, in the data explorer, the ☰
menu, the device menu, the AI pane's mode menu, the context panel of a
conversation with Claude Code and the outline, and in the numbers table
after a press on the heading over the row numbers. In the new version's
window the Mac's own panels were used: a folder opened as a project, a table
saved as CSV.

**Speed**, each measured once on the old and once on the new, one after the
other, with other programs at work on the Mac:

| | 0.10.0 | 0.11.0 |
| --- | --- | --- |
| Start to Welcome on screen, median of 10 | 292 ms | 305 ms |
| Start to a project's window on screen, median of 10 | 366 ms | 375 ms |
| Start to the project's first requests answered, median of 10 | 335 ms | 307 ms |
| A report of 300 Quarto chunks, one turn of the wheel, middle of 150 | 10.4 ms | 12.0 ms |
| The same report, a key in the text near the top, one after the other | 73.6 ms | 87.5 ms |
| The same report, a key in the text near the top, 8 keys a second | 85.9 ms | 84.3 ms |
| The same report, a key in a chunk near the end, 8 keys a second | 107.3 ms | 104.8 ms |

The report has plots and web pages under its chunks; a page of 300 chunks
with text results came out as even (49.1 and 49.6 ms for the keys one after
the other). The start-up runs of each version spread over 50 ms (Welcome),
60 to 90 ms (a project's window) and 110 ms (its first requests), so those
are no difference. The largest one, 73.6 against 87.5 ms, was measured once
while other programs kept the Mac busier for the new version (a load of 15
to 19 against 10), and the same keys at 8 a second show none; it was not
measured again. nsh's own gains are for tables that change thousands of
times a second and for memory, which weren't measured here.
