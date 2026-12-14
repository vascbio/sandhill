# The Terminal's bars and tabs: plan

Status: **answered and built**. Written on 2026-12-14 after Juanjose's
note with a picture of the bottom pane:
"terminal界面重新设计一下，第一行上面有大量空白区域，另外需不需要多标签？"
(redesign the Terminal screen; there is a lot of empty space above the
first line; and are several tabs needed at all?). He answered every
question the same day, each with the recommended answer (Q1354–Q1358;
"Answers" below), and it was built the same day; "As built" says where
it differs from the drawings.

Drawings, light and dark, at real size: `docs/design/ui/terminal-redesign/`
(`build.py` makes them; `measured/` holds the test app's own pictures). The
page with the measurements, the drawings and the questions, in Chinese:
`docs/design/ui/terminal-redesign/terminal-redesign-page.html`. Before
and after pictures of the built Terminal, in Chinese:
`docs/design/ui/terminal-redesign/built.html` (pictures in `built/`).

## How it was measured

- A test app (a debug build of main at 252ab830) with a temporary home
  and a background program of its own, on This Mac. Interface size 14,
  code size 14, Glass off, a window of 1650 × 962 points.
- The shell was a plain one that reads nobody's startup files (`zsh -f`,
  its prompt set to `% `), so the shell adds nothing. For the blank line, a
  second plain shell whose prompt prints a blank line before itself, which
  is what prompts such as starship's do by default. His own shell files
  were not read, and nothing of his was changed.
- The screen was locked, so the app drew its own window (the check aid's
  `shot-views`, two pixels to the point) and the parts were read from the
  picture's rows. The app, the background program and both shells were
  stopped afterwards.

## Where the space comes from

In points, from the pane's top line down to the first line of text
(`docs/design/ui/terminal-redesign/measured-light.png`):

| Part | Points | Where it is set |
| --- | --- | --- |
| The Console, Terminal, Jobs bar | 30 | `look::pane_head()`, `console_frame` in `app/src/window.rs` |
| The Terminal's own tab row ("Terminal ×" and "+") | 28 | `look::strip()`, `pane` in `app/src/panes/bottom/terminals.rs` |
| Padding around the terminal | 6 | `look::GAP_6`, `Grid::view` in the same file |
| Leftover height | 0 to 19.5 (12.5 in the test window) | `draw_rect` in `app/terminal/src/native.rs` |
| The blank line his prompt prints | 20 | his prompt, not Sandhill (one line of code, `look::code_line()`) |

Three of these are Sandhill's and one is his prompt's.

- **The tab row, 28 points.** With one terminal it says "Terminal" a
  second time, directly under the "Terminal" of the bar, and holds one ×
  and one "+".
- **The leftover, up to 19.5 points.** The terminal shows whole lines, 20
  points each. Whatever height is left after the last whole line is put
  **above the first line**, because the lines are placed against the
  bottom edge. So the gap changes as the pane is dragged: with the pane 7
  points taller it was 19.5 points, and with one point more a thirteenth
  line fitted and it was 0.5.
- **The blank line, 20 points.** A plain shell's first prompt is on the
  first line. A prompt that prints a blank line before itself starts on
  the second. His picture shows a starship-style prompt, and starship's
  documentation says its `add_newline` option, on by default, "Inserts
  blank line between shell prompts" (<https://starship.rs/config/>). It is
  his prompt's own setting and shows the same in every terminal app.
  **Sandhill does not change it and never changes his shell settings.**
  Should he want it gone, the same page shows the line for
  `~/.config/starship.toml`: `add_newline = false`.

In his own picture the same parts read: 28 (the tab row) + 6 (padding) + 9
(leftover) + 20 (his prompt's blank line) = **63 points** between the bar
and his first line.

What each option leaves above the first line, with a plain prompt (add 20
for a prompt that prints a blank line):

| | Above the first line | Saved |
| --- | --- | --- |
| Today | 64 to 83.5 | |
| A. One bar | 36 | 28 to 47.5 |
| B. One terminal, no tabs | 36 | 28 to 47.5 |
| C. Two rows, slimmer | 60 | 4 to 23.5 |

## The settled rules for this area

Read in `docs/decisions/window.md`, `editor-and-kernels.md` and `look.md`.
The Terminal's own tab row has no decision of its own: no file says how
the terminals' tabs look or where "+" sits. It was built that way and
never asked. These rules touch it:

1. **The bar's contents.** `editor-and-kernels.md`, Kernels and the
   Console (question 323): "its header holds Console, Terminal and Jobs as
   tabs, the Console's kernel picker and tools (restart, shut down,
   interrupt) and a fold button". `window.md` says the same of the middle
   column. `docs/design.md` adds that the Console's controls share that
   strip "only on the Console tab".
2. **Tabs and capsules.** `look.md` (2026-11-14): "Pane tabs are pills
   `look::tab_h()` high in a `look::tab_track()` track", and "only the
   picked tab is raised".
3. **The close button.** `look.md`, Icons: one close button "for cards,
   notices, banners, Welcome's rows, the Terminal's and the Data
   Explorer's tabs and filter chips".
4. **Pickers and menus.** `look.md`: "kernel pickers are round capsules
   with the neutral wash, no edge"; a menu is the floating surface with
   rows 24 high, the picked item "tinted neutrally with its check".
5. **A crowded bar.** As built (`console_frame`): the Console's kernel
   picker shortens first, then the Console, Terminal, Jobs tabs scroll
   sideways; the buttons keep their size.
6. **Minimized.** `editor-and-kernels.md` (2026-11-29): minimized, the
   panel shows its tab bar and the Console's prompt line; "the Terminal
   and Jobs have no one-line form". No option changes this.
7. **A double-click on the bar fills the window** (`window.md`, question
   379). No option changes this.
8. **Named sizes.** CLAUDE.md's UI rules: heights come from `look.rs` by
   role. `look::strip()` (28) is shared with the Guide, the Signal, the
   Pipeline map and the Git diff.

What each option would change, for him to approve:

| Rule | A. One bar | B. One terminal | C. Slimmer rows |
| --- | --- | --- | --- |
| 1. The bar's contents | Changes: while the Terminal is in front the bar also holds "+" and, with two or more terminals, their tabs | No change | No change |
| 2. Tabs and capsules | Changes: the terminals' tabs stand in the bar outside a track, after a divider, so the bar can show two raised pills (the pane's and the terminal's) | No change | No change |
| 3. The close button | Stays on the picked terminal's tab and on each row of the narrow list | Changes: the Terminal has no tabs, so its mention goes | No change |
| 4. Pickers and menus | Followed: the narrow pane's picker is the kernel picker's capsule, its list a menu | Not used | Not used |
| 5. A crowded bar | Changes: the terminals' tabs give way first (names shorten, then one picker) | No change | No change |
| 8. Named sizes | No new size | No new size | Changes: a new named height of 24 for the Terminal's row |

## The options

Each is drawn with one terminal, with three (the second logged in to a
server, with made-up names) and in a narrow pane of 360 points, the
middle column's narrowest. In every option the leftover height goes under
the last line (Q1357).

### A. One bar (recommended)

- The Terminal's row goes. While the Terminal is in front, the Console,
  Terminal, Jobs bar holds "+" at its right, beside the fold button, the
  way it holds the Console's kernel picker and buttons while the Console
  is in front.
- **One terminal: no tab at all.** The bar's "Terminal" already names it.
  The first line starts 36 points under the pane's top line.
- **Two or more: their tabs appear in the same bar**, after the Console,
  Terminal, Jobs capsule and a thin divider, the picked one with its ×
  (`a-three-*.png`). Still one bar.
- **Narrow:** when the tabs do not fit, they become one capsule naming the
  picked terminal with a small arrow; pressing it lists the terminals,
  each with its ×, and New Terminal (`a-narrow-*.png`,
  `a-narrow-open-*.png`).
- **The other way for two or more** (Q1355): the tabs come back as a
  second row, 24 points, only while there are two or more
  (`a2-three-*.png`). One terminal looks the same as above.
- For: the most room, nothing said twice, several terminals still one
  press away. Against: the bar gets busier with three terminals; two
  raised pills in one bar; it changes rules 1, 2 and 5.

### B. One terminal, no tabs

- The row and "+" both go. Each project has one terminal.
- A second shell is reached by typing `ssh` in the one there is
  (`b-three-*.png`), by a program such as `tmux`, by Jobs for work that
  only has to run, or by the Mac's own Terminal app.
- For: the simplest screen; shells can never pile up unseen. Against: a
  log can't be watched while typing in another shell; a full-screen
  program (an editor, `htop`) takes the only terminal; and a project that
  already has several terminals running needs a new rule for the others
  (shown where, stopped by whom). It removes something that is built and
  works.

### C. Today's two rows, slimmer

- Both rows stay. The Terminal's row goes from 28 to 24 points
  (`c-one-*.png`).
- For: no rule about the bar changes. Against: it saves 4 points of the
  28; with one terminal it still says "Terminal" twice.

## Are several tabs needed?

**Recommendation: keep several terminals, but show no tab until there are
two.** That is option A.

- **When several are really used.** A login on the lab server beside a
  shell on the Mac. Watching something (`htop`, `nvidia-smi`, `tail -f` on
  a log) while typing in another. A full-screen program that holds one
  terminal while a quick command is needed in a second.
- **What Jobs already covers.** A command that only has to run to its end
  (`snakemake -j 8`, `bash align.sh`, a script) belongs in Jobs: it keeps
  running when Sandhill closes, its log is kept and shown again, its end
  is told with its exit code, its CPU and memory show, and the Mac stays
  awake for it. So a second terminal is not needed just to leave
  something running. Jobs is not typed into, though: a login, `htop` or
  anything that asks questions still needs a terminal.
- **What other programs do, from their own documentation** (read on
  2026-12-14):
  - VS Code keeps several terminals and hides their list while there is
    one: "Terminal tabs appear on the right of the terminal view when
    there are two or more terminals by default", "showing the active
    terminal in the view header when there is only one"
    (<https://code.visualstudio.com/docs/terminal/appearance>). New ones
    come from "the + icon on the top-right of the TERMINAL panel"
    (<https://code.visualstudio.com/docs/terminal/basics>).
  - RStudio keeps several and never shows a tab strip: "RStudio supports
    multiple terminal sessions", made with "the New Terminal command on
    the Terminal drop-down menu", and "The drop-down button shows the name
    of the currently selected terminal session"
    (<https://docs.posit.co/ide/user/ide/guide/tools/terminal.html>). Its
    Background Jobs are a separate tab, as Sandhill's Jobs are
    (<https://docs.posit.co/ide/user/ide/guide/tools/jobs.html>).
  - Positron has no page of its own about the terminal. It says "Positron
    is built on Code OSS, the open source core of VS Code" with "many
    familiar features like the text editor interface, Command Palette,
    Terminal, and extensions"
    (<https://positron.posit.co/migrate-vscode.html>), and its Panel
    "contains the fully interactive, integrated Console as well as the
    Terminal" (<https://positron.posit.co/layout.html>). Nothing on its
    site says how its terminal's tabs behave; it is presumably VS Code's.
- **So:** all three keep several terminals, and the two that say how
  spend no tab strip on a single one. A does what VS Code does with one
  terminal (nothing but "+"), and in a narrow pane what RStudio does (one
  drop-down).
- **Cost of keeping them:** none to build, they exist. Sandhill's
  background program keeps every shell running after the window closes,
  by design, so a forgotten terminal keeps running; with A a second
  terminal always shows as a tab as soon as it exists.

## Questions

Each has a recommended answer, picked already on the page.

- **Q1354. Which layout?** A, one bar (recommended); B, one terminal and
  no tabs; C, two rows, slimmer; or leave it as it is.
- **Q1355. With two or more terminals, where do their tabs go?** In the
  same bar (recommended: always one bar); or in a second row that appears
  only then. Matters for A only.
- **Q1356. In a narrow pane, when the tabs do not fit?** One capsule that
  names the picked terminal and lists the others when pressed
  (recommended, as the Console's kernel picker); or the tabs scroll
  sideways, as today.
- **Q1357. The leftover height?** Under the last line (recommended: the
  first line always starts at the same place, whatever the pane's height);
  or above the first line, as today. It applies to Jobs' log and the
  agent's terminal too, which are the same view.
- **Q1358. When the only terminal's shell ends** (after `exit`), with no
  tab and no × to close it? Its screen stays with "Shell exited (0)" and
  a New Terminal button (recommended: what it printed can still be read);
  or a new shell starts at once.

## Answers

Juanjose, 2026-12-14, on the page:

- **Q1354. Layout:** A, one bar.
- **Q1355. With two or more terminals:** their tabs go in the same bar.
- **Q1356. In a narrow pane, when the tabs don't fit:** they fold into
  one capsule that lists them all when pressed.
- **Q1357. The leftover height:** under the last line; the first line
  starts right under the bar's padding.
- **Q1358. When the only terminal ends:** its screen stays, with a New
  Terminal button under it.

They are written into `docs/decisions/editor-and-kernels.md` (The
Terminal, and the panel's header), `window.md` (the middle column's
header) and `look.md` (tabs outside a track; the close button).

## As built

Built on 2026-12-14, in one go. Where it differs from the drawings, and
what the drawings did not say:

- **The folded capsule is the Console's kernel picker's capsule**: 23
  points high with small text (drawn 19 high), so the two pickers match.
- **A tab's name is at most 240 points** (`look::TERMINAL_TAB_MAX`),
  cut with an ellipsis. Names don't shorten step by step: the tabs fold
  as soon as they don't all fit, and come back as soon as they do.
- **The ended shell's line is at the pane's bottom**, under the
  terminal's whole screen, not right under its last line.
- **New Terminal under an ended shell replaces it**: the ended terminal
  closes and a new shell takes its place. The line and button show for
  any ended terminal, also when there are several.
- **Names start again at "Terminal"** once no terminal is left, so the
  one that replaces an ended shell is not "Terminal 2".
- **The list** is a menu 280 points wide under the capsule; a row picks
  its terminal, its × closes that terminal.
- **"+" shows only for a trusted, open project**, as the Terminal itself
  does.

Measured again in a test app with a plain shell: under the pane's top
line the first line now starts at 36.5 points (the bar's 30 and the
padding's 6) with one terminal, with three, folded, and at three pane
heights (as it was, 7 points taller, 8 points taller); it was 64.5 to
84. A prompt that prints a blank line still adds its 20.

Tests: `app/tests/terminal_bar.rs` (a home, daemon and plain shell of
its own: the ended shell and New Terminal, one terminal, three, the
folded capsule and its list, the tabs back, the Console's and Jobs' bar
unchanged); `terminals.rs`'s own (what the bar shows by count and room,
names); `app/terminal/src/native.rs`'s (the first line at the top, the
leftover under the last, a press on the row drawn there), which run with
`cargo test -p sandhill-terminal`, not with the app's plain `cargo test`.
The check aid has `terminal-close`, `terminal-list` and `terminal-bar`.

## What building would touch

Written before his answers, for A with every recommended answer:

1. **The leftover under the last line** (Q1357): `app/terminal/src/native.rs`
   places rows from the top in the three places that use the leftover
   (drawing, the pointer's row, the part redrawn). Checked on screen with
   the pane at several heights, and that a press still lands on its row.
2. **One bar** (Q1354, Q1355, Q1358): `terminals.rs` loses its row and
   gets the bar's tools ("+", and the tabs from two terminals on);
   `panes.rs` gives them to the bar while the Terminal is in front; the
   ended shell's line gets its button.
3. **The narrow picker** (Q1356): the capsule and its menu, and the order
   things give way in `console_frame`.

Each step is checked on screen in Light and Dark at 360, 720 and a wide
pane, with one, two and three terminals, on This Mac. The answers are
written into `docs/decisions/editor-and-kernels.md`, `window.md` and
`look.md` with their dates.

## Not in this plan

- Terminals side by side (VS Code's split), naming a terminal by hand,
  and a mark for a terminal with a program running (RStudio's "(busy)").
- Asking before closing a terminal whose program still runs: × closes
  it at once, as before.
- A keyboard shortcut for New Terminal.
- His prompt's blank line, which is his prompt's own.
