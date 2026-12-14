# What the test app measured (2026-12-14)

Pictures cut from a test app's own drawing of its window (the check aid's
`shot-views`, two pixels to the point; the screen was locked, so the window
server's pictures were blank). The app was a debug build of main at
252ab830 with a home and a background program of its own in a temporary
folder, Interface size 14, code size 14, Glass off, a window of 1650 × 962
points. The shell was a plain one that reads nobody's startup files
(`zsh -f`, its prompt set to `% `); for `blank` a second plain shell whose
prompt prints a blank line first, as prompts such as starship's do by
default. No names of a person or a machine are in them.

Each cut is 720 × 220 points from the middle column's left edge, starting
14 points above the pane's top line.

| File | What |
| --- | --- |
| `plain.png` | Light. The plain shell after `stty size` (12 lines, 93 columns). |
| `blank.png` | Light. A new terminal whose prompt prints a blank line first. |
| `blankdark.png` | The same in Dark. |
| `tall7.png` | Light. The pane 7 points taller: still 12 lines, 19.5 points left over above the first. |

Rows read from the pictures, in points from the pane's top line:

| Part | Points | From | To |
| --- | --- | --- | --- |
| The pane's top line | 0.5 | 0 | 0.5 |
| The Console, Terminal, Jobs bar, with its bottom line | 30 | 0.5 | 30.5 |
| The Terminal's own tab row, with its bottom line | 28 | 30.5 | 58.5 |
| Padding | 6 | 58.5 | 64.5 |
| Leftover height, in this window | 12.5 | 64.5 | 77 |
| The blank line the prompt printed (`blank.png`) | 20 | 77 | 97 |
| The prompt's line | 20 | 97 | 117 |

The leftover with the pane 7 points taller was 19.5 (12 lines), and 0.5
with it 8 points taller (13 lines).
