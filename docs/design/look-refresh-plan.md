# Look and feel refresh (Sandhill Next)

Juanjose, 2026-11-26. Status: **Juanjose answered the questions on 2026-11-26**
(see "Juanjose's answers" at the end); building starts after the switch.
Design only: nothing is built yet, and `docs/decisions/` changes with
each step as it is built. It covers every surface, not only the main window (Juanjose,
2026-11-26: see "Every other surface"). Drawings in light and dark, with
the questions below on them:
`docs/design/ui/look-refresh/plan-page.html`. The page Juanjose picked the
ideas from: `docs/design/ui/look-refresh/ideas.html`.

## Why

Juanjose likes how two agent apps feel, Monocode
(https://github.com/hardbeat920/monocode) and Stardust
(https://github.com/zds-xiaoxin/stardust). Both are MIT licensed. We
borrow ideas only: no code, art, mascot or animation is copied from them.

What makes them feel good is calm and feedback, not new colours. They
show less at once, buttons appear when you reach for them, the agent's
work reads as a short story instead of a log, the message box is the
calm centre, and one small detail answers "what's going on?" (time
worked, files changed, how much allowance is left). Sandhill already
shares their neutral dark palette and round capsules.

Juanjose picked all six ideas (A to F) to go into a plan. F, one sheet
instead of floating panes, is drawn honestly beside the floating panes
so Juanjose can decide with a full-window picture; I recommend keeping the
floating panes (question 1).

## When

**Building starts after the switch.** The rewrite plan
(`docs/design/nsh-rewrite-plan.md`, "A straight port first") keeps
Sandhill Next looking exactly like today's app until the GPUI app is
removed; changes to the look come after, one by one, at Juanjose's choice.
Nothing here goes into `app/`, which gets bug fixes only.

**What could safely be built before the switch, if Juanjose asks** (question
6): groundwork nobody can see, all inside `app-next/`, each with tests.

- Keep each step's start and end times in the conversation (the daemon
  sends them; the app drops them today).
- Count the lines an agent added and removed with a real line comparison
  (`similar`, already used by the editor), instead of today's rough
  count.
- Link a plot to the step and turn that made it (the "Run ID" in the
  step's result is the plot's `run`).

None of these change what the window looks like, so the straight port
stays a straight port.

## What Sandhill Next has today

- **Window** (`app-next/src/window.rs`, `look.rs`): a 31pt title bar, then
  three columns 1:2:1 with 7pt margins (`EDGE`) and 3pt gaps (`GAP`).
  Panes are rounded 12pt and float on the glass: the side panes and the
  Console translucent, the editor solid. Every pane bar (29pt) ends with
  three size buttons (collapse to the bar, fill the column, maximize to
  the window); the AI pane has only maximize. Four bars carry them, so
  ten are always on screen, plus the editor's three.
- **Empty panes**: Variables says "No kernel running." at its top left;
  the Console's box says "Choose a kernel to run R or Python."; the
  editor says "Open a notebook from the Files pane." in faint text.
- **Conversation** (`app-next/src/agents/view.rs`, `chat.rs`): each step
  is one raw line, the tool's short name in code type then a description
  ("bash  Rscript analysis.R", "edit  Edit analysis.R"); a click opens its
  code, diff and output. After the reply, "✓ 1m 56s · 22:14", then the
  next-step chips. An approval is a card titled "Allow bash?" with Allow
  once, For this chat, For this project and Deny.
- **Message box**: the text, then one row of pills: +, the mode, Code
  File, the context ring "◔ 46%", the model (mark, name, ⌄) and a small
  send/stop icon. A new conversation shows the hints "@ Files and
  variables  # Notebook cells  / Commands and skills  Enter Send" above
  the box.
- **History**: a "Conversations" heading and one line per conversation
  (its name), newest first.

**What the daemon already sends** (read from the code; nothing was run):

| Needed | Today |
| --- | --- |
| Each step's start and end time | Sent (`at_ms` on `step` and `step_done`); the app keeps only the duration field and draws neither |
| A step's duration | Codex sends `durationMs`; Claude Code's `duration_ms` is unconfirmed, so use the start and end times |
| A turn's length and finish time | Worked out in the app from the turn's first and last entries (the "1m 56s · 22:14" line) |
| Lines added and removed per file | Worked out in the app per step, roughly: Claude Code's Edit counts every line of the old and new text, so a one-line fix shows about "+40 −38"; nothing totals a turn |
| Plots an agent made | `Plot.by` names the agent; the plot's `run` matches the "Run ID" inside the step's result, so plot → step → turn can be joined. Plots made by an agent's own shell commands (`Rscript`) never reach Plots |
| A conversation's state | Sent: `busy`, `waiting` or `idle` (trusted while it runs); whether it waits for an approval or for an answer is told from the unanswered request; a usage limit is only recognised from the error's text |
| History rows without opening each conversation | Already in memory: the app follows every conversation of the project; the file it is about comes from its options and pins |
| Plan allowance | See idea B |

**What nsh 0.7.1 can do** (read from the pinned crates and our vendored
copies; nothing was run; nsh's version doesn't move):

| Effect | nsh 0.7.1 |
| --- | --- |
| Buttons hidden until the pointer is on their bar, keeping their room | **Possible now**: `group_hover` with `opacity`, as the close buttons on tabs already do. A button at opacity 0 still takes clicks and Tab, so it also shows with `group_focus_within` |
| Fade on hover | **Possible now**: `transition_opacity` (used once today, for notices) |
| The picked tab slides | **Possible now**: a pill layer behind the tabs that follows the picked one (`View::follow` with `follow_transition`), as nsh-base's own Tabs do. Sandhill draws its own tabs (`look::tab`), so the pill is a new layer in the strip |
| Popups open with a soft spring | **Possible now** for popups Sandhill draws (their starting and ending looks, `ease_spring`). **Not possible** for the menus the Mac draws itself (some right-click and ⋯ menus) |
| Numbers count up | **Possible now** with a short loop of frames (`next_frame`) that steps the number |
| Steps fold and unfold smoothly | **Possible now**: frame animation (`animate_layout`); to be confirmed on the first try |
| Springs | **Possible now**: nsh's own spring (`Spring`, `ease_spring`); the effort bar already uses one |
| Reduce Motion | **Possible now**: nsh reads the Mac's setting live (`reduce_motion()`), and its transitions, frame animations, popups and Tabs follow it by themselves. A count-up loop must check it by hand |
| The Mac's own animations (Core Animation) | Not possible: nsh turns them off and draws every frame itself. Not needed |

No change to our vendored copy of nsh is needed for any of this.

## The ideas

### A. The agent's work as a short story

**Today.** Raw step lines, then the reply, then "✓ 1m 56s · 22:14". A
stopped or failed turn gets the same check mark.

**Proposed.**
- While the agent works: "Working for 48s" over the steps, one line each,
  in plain words with an icon (done, running, waiting, failed) and how
  long it took: "Read counts.csv and samples.csv", "Ran DESeq2 in the
  Console · 41s", "Edited analysis.qmd +12 −3". Reads in a row join into
  one line.
- When the answer arrives the steps fold into one line, "Worked for 1m
  56s ›", which opens them again. A turn that didn't finish says so:
  "Stopped after 40s", "Failed after 12s" (the failure in red).
- Opening a step still shows its code, diff and output, with Copy and ⋯
  as decided on 2026-11-16.
- A turn that made something ends with one card: "1 plot · 1 file
  changed", the plots as small pictures (a click opens the plot), each
  changed file with lines added and removed, and Review, which opens the
  changes in the editor's comparison view (the one Git's diff uses), one
  file after another.
- Under the reply, a quiet row: Copy, Send to Message Box, and the time
  (22:14). The next-step chips stay, under that row.
- An approval reads as a sentence: "Codex wants to run a command", the
  command in code type, then the same four buttons.

**What changes in code, in plain words.**
- `agents/chat.rs`: keep each step's start and end times; give each step
  a plain sentence (`chat/step_details.rs` already words many: "Read the
  help for …", "Edit a cell in …"); join neighbouring reads; mark a turn
  stopped or failed.
- A real line count per file with `similar`; for a whole-file write, the
  file's last version in file history if there is one, else all lines
  added.
- The plot link: read the "Run ID" in a step's result and match it to
  Plots.
- `agents/view.rs`: draw the story, the fold, the card, the action row
  and the approval sentence.
- No daemon change.

**Decisions that change.** `agents.md`, Conversation tools (2026-11-16)
keeps its Copy and ⋯ rules; a new bullet is added:

> The agent's work (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`):
> while an agent works, its steps show in plain words, one line each with
> an icon and how long it took, under "Working for …". When the turn ends
> they fold into "Worked for 1m 56s" ("Stopped after …", "Failed after
> …"), which opens them again. A turn that made plots or changed files
> ends with one card: the plots as small pictures, each file with lines
> added and removed, and Review. Under the reply: Copy, Send to Message
> Box and the time, then the next-step chips. Approvals say in a sentence
> what the agent wants to do.

**Risks.** Plain words can hide what really ran: the code stays one
click away, and a step the app can't word keeps its tool name. Plots
made by the agent's own shell commands can't be shown in the card. The
fold must never hide a waiting approval: a turn that waits stays open.

### B. The message box as the calm centre

**Today.** As above; Usage is only on Welcome → Usage.

**Proposed.**
- The empty box says, in faint text under "Ask Codex…", what the keys do:
  "@ files and variables · # cells · / commands". It goes as soon as
  something is typed. A new conversation's separate hint line above the
  box goes, so the hints show in one place.
- The model pill carries the agent's mark, the model's name and the
  effort as four small bars (the same levels as the effort bar).
- Send is a round filled button in the accent colour, faint while the box
  is empty; while the agent works it is a round stop button.
- **The allowance line**: one quiet line under the box, inside the AI
  pane (not across the window, so still no status bar): a small bar and
  "5-hour: 69% left · resets in 2h 40m", for the conversation's own
  account, showing the limit closest to running out. It shows what is
  **left**, as Welcome → Usage does; amber under 30% left, red under 10%.
  A click opens Welcome → Usage.

**What the allowance line can show, without ever asking** (agents.md,
2026-11-14: Sandhill never asks an agent for quota or sign-in on its
own):

| Agent | What Sandhill already knows | The line |
| --- | --- | --- |
| Claude Code | What Claude Code writes into its own status line while it runs (`crates/daemon/src/terminal/events.rs`): `rate_limits`, the 5-hour and 7-day share used and, when the status line carries it, the reset time. Only for subscription accounts. Saved per account on the device | Shows after Claude Code has answered once with that account. The reset time shows only when Claude Code reported it (agents.md, 2026-11-13: Claude Code couldn't report resets then) |
| Codex | What Codex sends by itself during a run (`account/rateLimits/updated`: 5-hour and weekly share used, reset times). Saved per account | Shows after Codex has sent it |
| Both | The last check saved on the device, as Welcome → Usage reads it (`ListAgentAccounts` without refresh) | Used when the conversation hasn't reported yet; with how old it is ("checked 3h ago") |
| API-key accounts, paused agents | Nothing | No line |

The line adds no requests of any kind; it is hidden when nothing is
known or the reported window has already reset.

**What changes in code.** `agents/view.rs` (`composer_box`,
`composer_actions`): the hint, the model pill, the round button, the
line under the box. The line reads `agent.status.rate_limits` of the
conversation and, failing that, the saved account snapshot. No daemon
change.

**Decisions that change.**
- `agents.md`, Message box (2026-11-16): "… the context ring, the model
  and the send/stop button" becomes "… the context ring, the model (the
  agent's mark, the name and the effort as small bars) and a round send
  button (a round stop while the agent works). The empty box says what @,
  # and / do."
- `agents.md`, Conversations (2026-11-14): the new conversation's "and
  the @ / # / Enter hints" over the box is dropped: they are in the box.
  "No @ symbol is shown in the composer box" (2026-11-12) stands: the hint
  names the key; attached items still show no @.
- `agents.md`, Accounts and quota (2026-11-23): "Usage is no longer shown
  in the main window" becomes "In the main window, usage shows only as
  one quiet line under the AI pane's message box: what is left of the
  conversation's account limit closest to running out and when it resets,
  from what the agent reported by itself or the last saved check;
  nothing is asked to fill it. A click opens Welcome → Usage."
- `window.md` (2026-11-23), no status bar: unchanged.

**Risks.** A stale number misleads: the line hides once the window
resets and says how old a saved check is. Two agents in two
conversations show different lines; that is right, as each line is about
its own account.

### C. A history list that shows state

**Today.** One line per conversation, its name.

**Proposed.** A search field (names and messages), then "Waiting for
you" (conversations asking for an approval or an answer), "Today" and
"Earlier". Each row has two lines: the name and when (2m, 1h, Mon), then
the agent's mark, the file it is about (or Console) and one quiet word of
state: Working, Waiting, Done, Stopped, Failed. The open conversation's
row is tinted as today.

**What changes in code.** `agents/view.rs` (`history_list`): the rows,
groups and search, from what is already in memory (state, last entry's
time, the file from the conversation's options). No daemon change.

**Decisions that change.** None settled; a new bullet in `agents.md`,
Conversations:

> History (Juanjose, 2026-11-26): a search field, then Waiting for you, Today
> and Earlier; each row the name and when, then the agent's mark, the file
> and one word of state.

**Risks.** A conversation whose agent has ended can report a stale
state; only a running conversation's state is trusted, others read Done,
Stopped or Failed from their last turn.

### D. Quieter panes

**Today.** Ten size buttons always on screen (thirteen with the
editor's); empty panes show a grey sentence.

**Proposed.**
- The size buttons show only while the pointer is on that bar, or the
  keyboard is in that pane, fading in quickly. They keep their room when
  hidden, so nothing moves. A pane that is collapsed, filled or maximized
  always shows its buttons, so the way back is visible (Escape still
  works). Question 3 asks whether the pane in use also keeps them.
- Empty panes say what is missing and offer the next step, centred:
  - Variables and the Console with no kernel: "No kernel running",
    "Variables appear here once R or Python starts." (the Console: "Code
    you run and its output appear here."), then the next step (question
    4).
  - The editor with nothing open: "Nothing open", "Open a file from
    Files, or start a new one.", New Notebook and New Quarto Document
    (the same as Files' + menu).

**What changes in code.** `window.rs` (`panel_buttons`, `strip_row`):
`group_hover`, `group_focus_within` and a short opacity fade. The empty
states in `panes/side/variables.rs`, `panes/bottom/console.rs` and
`cells.rs` (`welcome_note`).

**Decisions that change.**
- `window.md`, Layout and pane sizes (2026-11-13): "Each pane's tab bar
  ends with a maximize button" becomes "Each pane's tab bar ends with its
  size buttons, shown while the pointer is on the bar or the keyboard is
  in the pane, and always while the pane is collapsed, filled or
  maximized; hidden, they keep their room."
- `look.md`, Tabs and capsules (2026-11-14): "(hover cannot change GPUI
  layout, so hidden buttons reserve no room)" is already due to become
  "(hidden buttons reserve no room, as in the GPUI app)" at the switch;
  the pane buttons are the opposite case and keep their room.
- `editor-and-kernels.md`, Kernels and the Console: "Console kernel
  selection starts its session automatically; no Start button." With
  question 4's recommended answer the picker keeps no Start button, and a
  new sentence is added: "An empty Variables pane or Console offers to
  start the project's default kernel, by its name ('Start R 4.6.2 ·
  Ark'), and Choose Kernel…, which opens the Console's picker." With the
  other answer ("Start R", "Start Python"), the rule gains an exception
  and has to say which R or Python each button starts.

**Risks.** Hidden buttons are harder to find for someone new; the hover
fade is quick and the buttons come back whenever a pane is not at its
usual size. "Start R" is unclear on a device with several Rs, which is
why question 4 recommends naming the kernel.

### E. Small, quick motion

**Proposed.** About 0.2 seconds, never more than a quarter second:
- the picked tab's raised pill slides to the new tab (pane tabs and the
  title bar's file tabs);
- popups Sandhill draws (model, mode, the @ list, kernel pickers, the
  device menu) open with a short fade and a slight grow on a soft spring,
  and close with a fade; the menus the Mac draws itself stay as
  they are;
- numbers that change in place (the context ring, the allowance line)
  count to their new value; numbers in results never move;
- folding the steps (idea A) opens and closes smoothly.

Nothing loops except a working spinner. With the Mac's Reduce Motion on,
everything jumps as today.

**What changes in code.** `look.rs` gains one motion helper (the
duration, the spring and the Reduce Motion check) so every place uses
the same values; `window.rs` (`side_frame`) and `window.rs`
(`document_tab`) gain the sliding pill; the popups in `agents/view.rs`,
the kernel pickers and `device_menu.rs` get their starting and ending
looks.

**Decisions that change.** None settled (the effort bar's spring of
2026-11-12 stays). A new bullet in `look.md`:

> Motion (Juanjose, 2026-11-26): small and quick, about 0.2 s, never over a
> quarter second: the picked tab slides, Sandhill's popups open with a
> short fade and grow, numbers that change in place count to the new
> value, folding steps open and close smoothly. Nothing loops but a
> working spinner, and nothing moves with the Mac's Reduce Motion on.

**Risks.** Motion that is slow or everywhere feels busy; one helper with
one set of values keeps it small. Each effect is its own small step and
can be dropped alone.

### F. One sheet with thin lines

**Today.** The panes float on the glass with 3pt gaps and 7pt margins,
rounded 12pt, with soft shadows, as in Xcode.

**Proposed (drawn honestly; I recommend against).** The panes meet edge
to edge, divided by hairlines: no gaps, margins, rounded pane corners or
shadows. The title bar and the side panes share one surface (glass when
Glass is on), the editor stays solid. It gains about 20pt across and 7pt
down. The splitters are the hairlines, with a 6pt grab area (today the
gaps are where panes are dragged).

**What changes in code.** `look.rs` (`pane`, `side_pane`, `GAP`, `EDGE`,
the shadows) and `window.rs` (`columns`, `splitter`).

**Decisions that change.**
- `look.md`, Glass, colours and tabs (2026-11-05): "the window is frosted
  glass … with the panes floating on it, as in Xcode 27" becomes "the
  window is one sheet divided by hairlines; the side panes and title bar
  are frosted glass, the editor solid".
- `look.md` (2026-11-16, Glass can be turned off): stays; off, the sheet
  is solid.
- `look.md` (2026-11-24, Sandhill Next's glass stays as it is): the glass
  values stay, the floating goes.
- `look.md`, Consistency (2026-11-15): unchanged (every bar the same
  backdrop).

**Risks.** It gives up the look chosen on 2026-11-05 and most of the
visible glass; the window can read as flat, and the editor no longer
stands out as the solid page. It is also the only idea that changes every
pane at once, so it is the hardest to undo.

## Every other surface

Juanjose, 2026-11-26: "How about those pop-up windows, dialogs, menus and any
other hidden UIs?" The refresh covers every surface, not only the main
window's panes. Below: what there is (from the code in `app-next/src/`),
one set of shared rules every popup, menu, card and window follows, what
that changes in `look.rs` and in the settled decisions, and, surface by
surface, which of the six ideas apply. The page draws the ones that stand
for the rest: Welcome (Recent and General), the main menu, a notebook's
kernel picker, the model popup, the quit card, a question in a row,
completion with its documentation, the notice stack and the Data Explorer
window.

### What there is today

Three windows (the project window, Welcome, a Data Explorer of its own),
thirteen Welcome pages, dozens of menus and dropdowns (about half drawn
by Sandhill, half the Mac's own), about fifteen cards, ten popups,
seven tools inside the editor and four guided views.

Things that float are drawn in **sixteen different mixes** of colour,
edge, corner, shadow and padding:

| Mix | Looks like | Used by |
| --- | --- | --- |
| S1 | page colour, glass edge, 12, a soft shadow, padding 6 | Welcome's own menus (`widgets::popup_menu`), GEO menus, the font list, the project settings kernel list, the message box's popups, Git menus (no padding) |
| S2 | page colour, glass edge, 12, a large shadow, padding 6 | the Files menus, a notebook's kernel picker |
| S3 | panel colour, glass edge, 12, a large shadow, padding 4 | the main menu, the device menu and its details |
| S4 | page colour, a line, 12, **no shadow** | the conversation's ⚙ menu, the AI trust card, approval cards, step details |
| S5 | panel colour, glass edge, 12, a large shadow, padding 20, a dim behind | the quit, save, folder trust, keep, archive, project settings and import cards |
| S6 | panel colour, glass edge, 12, a **different** shadow, padding 20, a dim made another way | Welcome's dialogs, the server folder chooser, sign-in, Skills and Connectors dialogs, IRkernel, Git's rewrite card |
| S7 | page colour, glass edge, 12, **no shadow** | the daemon log |
| S8 | panel colour, a **yellow** edge, 12, a large shadow | the other-app warning |
| S9 | page colour, glass edge, 12, no shadow, padding 8 | notices |
| S10 | page colour, glass edge, **6**, a middle shadow | the completion documentation, the hover box |
| S11 | page colour, glass edge, 12, a middle shadow | the signature hint, outline, "edited since run" |
| S12 | panel colour, a line, 6, a middle shadow | tooltips (`look::tip`), Git's tooltips |
| S13 | page colour, glass edge, 6, no shadow | Welcome's tooltips |
| S14 | a whole pane's look and shadows | the Console's kernel picker and history |
| S15 | page colour, a line, 12, a large shadow, a faint dim | the plot zoom |
| S16 | **nsh's own theme colours**, not Sandhill's | the completion list |

In pages there are seven more mixes of grouped rows (panel fill and a
line; no fill and a line; a grey fill; the accent's soft fill; …). The
same job looks different in places: three kernel pickers, two tooltips,
two kinds of AI popup, three card shadows. In dark, every floating
surface is darker than the pane under it, so it reads as a hole.

Questions asked in a row ("Delete name?", Cancel then the red verb) are
followed in twelve places (Files, Kernels, the AI pane, Recent, explored
tables, Agents, Skills, Connectors, Start an Analysis, R and Python, On
This Computer, Resources) and bent in six: Git's ask card puts the verb
first and in the accent; Jobs paints the accent button red, leaving navy
text on red in dark; Plots' "Clear plot history?" is red text, not a red
button; Usage's "Use Now", not destructive, is red; Kernels' "didn't
stop" has no Cancel; the hunk's "Throw away" in a diff asks nothing.
(The quit card's stacked choice of three and the native alerts are left
as they are.)

### The shared rules

Written once in `look.rs`; every surface uses them, and nothing sets a
colour, edge, corner or shadow of its own.

| Part | Rule |
| --- | --- |
| Surfaces | Four: the **window** (`wall`, glass), **side panes** (`glass`), **solid pages** (the editor, Welcome's page, the Data Explorer's table) and the new **floating** surface for everything that floats: white in light, one step lighter than the panes in dark (`#1C1C1C`). Groups of rows inside a page have no fill. |
| Edges | Panes keep the glass edge. Floating surfaces and groups of rows have one hairline (`line`). No coloured edges: a warning says so with its mark. |
| Corners | 12 for panes, floating surfaces, cards and groups; 6 for buttons, fields, rows, code blocks and one-line tooltips; fully round for tabs, capsules and pills; 4 for code in text. |
| Shadows | Panes keep theirs. Every floating surface has the same soft shadow. Cards that stop the window (quit, save, folder trust, keep, import, project settings, the folder chooser, sign-in) add one faint dim behind them; others don't. |
| Spacing | Menus and dropdowns: 6 inside the edge, rows `look::row() - 4` high (24 at the default size, growing with General's size), 8 inside a row, icons 14 and muted, shortcuts faint at the right, a 1-point line between groups, group names in small semibold muted text. Cards: 20 inside, 12 between parts, 380 wide for a question, 520 to 560 for a form, 720 for the folder chooser. |
| Text | 13 in menus, dropdowns, popups, tooltips and notices (settled); cards 15, with 13 for details. |
| Selection | Neutral and raised, like the picked tab (question 7). The accent is for the one main button, focus and links. A picked item's check is in the text colour. |
| Questions in a row | Cancel, then the verb in red (`Kind::Danger`); the row keeps its height and gets the light neutral tint; one short line says what will happen; Escape is Cancel; the verb is red only when it removes or stops something. |
| Empty states | What is missing, one line on what will appear, and the next step as a button (idea D). |
| Reach | Secondary buttons on rows and bars (⋯, ×, pin, ⋮, size buttons) show while the pointer is on them or the keyboard is in them, keeping their room; always while they show a state that isn't the usual one (idea D). |
| Motion | Hover reveals fade in 0.12 s. Menus, dropdowns and popups fade in over 0.16 s and grow from 96% from what opened them, then fade out over 0.12 s. Cards fade and rise 4 points over 0.2 s. Notices slide up 8 points and fade. The picked tab or row slides over 0.2 s on a soft spring. Popups that follow typing (completion, signature) never move while one types; the hover box only fades. Nothing moves with Reduce Motion (idea E). |
| A limit | The floating colour is fixed (`#1C1C1C` in dark). The side panes are glass, so over a bright desktop they come out lighter than over a dark one, close to that colour; there the hairline edge and the shadow do the separating. If that isn't enough, the floating colour can be worked out from the pane surface instead. |
| The Mac's own | Menus the Mac draws (the editor's and the AI's right-click menus, the Data Explorer's column, Export and Filter menus, a few ⋯ menus in Welcome and the guided views), alerts and file windows stay as macOS draws them. |
| One sheet (F) | Applies to the project window only. Welcome, the Data Explorer and the Guide already are one sheet with a line; floating surfaces always float. |

### What changes in `look.rs`

- New colours in `Palette`: `float` and `scrim`.
- New shared pieces, each replacing several copies:
  - `float_shadow()` instead of `widgets::popup_shadow`, `shadow_md` and
    `shadow_lg` on floating things;
  - `floating()`, the one floating surface;
  - `menu()`, `menu_row()`, `menu_heading()` and `menu_separator()`;
  - `card()` with `scrim()`;
  - `tip()` rebuilt on `floating()` (6 corners), replacing
    `widgets::tip_view` and Git's `tip_lines`;
  - `selected()`, the neutral raised selection (today inside `tab()`);
  - `group()`, the page's group of rows (replacing `list_box`,
    `settings_group`, `boxed` and the agents' `card()`);
  - `row_question()`, Cancel then the red verb in a row;
  - from ideas D and E: `reach()`, `empty_state()` and `motion` (the
    timings above, the spring and the Reduce Motion check).
- The three kernel pickers become one `kernel_menu()`.
- The completion list, drawn by nsh's editor, takes the same values by
  setting nsh's theme (popover colour, border, radius, shadow) from
  `look.rs` at start-up; if the theme can't carry all of them, a small
  change in our vendored copy of nsh-base.
- No new sizes: every size above is an existing named value or size
  function.

### Decisions that change

- **`look.md`, Popups and dropdowns** (no date; "one small text size",
  "clicking the same trigger again closes it"): stays, and gains "Every
  menu, dropdown, popup, card, notice and tooltip Sandhill draws uses one
  floating surface: white in light, one step lighter than the panes in
  dark, a hairline edge, 12-point corners (6 for one-line tooltips) and
  one soft shadow; they open with a short fade and grow from what opened
  them and close with a fade."
- **`look.md`, Tabs and capsules** (2026-11-14), "only the picked tab is
  raised": becomes "the picked tab, and the selected row in Welcome's
  sidebar and other lists, is raised; the accent is for the main button,
  focus and links" (question 7).
- **`window.md`, Welcome** (2026-11-13 to 2026-11-25): "Rows show live
  kernels and agent conversations" becomes "… in a few quiet words at the
  row's right"; "Project rows have a ⋯ menu" gains "shown on reach, like
  the ×".
- **`window.md`, notices** (2026-11-23): gains "each card has a small
  mark of its kind".
- **`editor-and-kernels.md`, Completion** (2026-11-14): "its
  documentation sits beside it in a fixed panel" becomes "… beside it, in
  the same floating surface, in a fixed panel".
- **`CLAUDE.md`, UI rules** (the project's instructions, changed only
  with Juanjose's approval): "Keep a card for actions that affect a whole
  file, project or the app" gains "Cards use the floating surface; one
  that stops the window dims what is behind it a little." The row
  question gains "The row keeps its height, one line says what will
  happen, and Escape is Cancel."

### Surface by surface

A short word for each idea: **A** the agent's story, **B** the message
box, **C** state in lists, **D** reach and empty states, **E** motion,
**F** one sheet. "Rules" means the shared rules above and nothing else.

**Windows**

| Surface | Where | Today | What changes |
| --- | --- | --- | --- |
| Project window | `window.rs`, `shell.rs` | | Ideas A to F above |
| Welcome | `welcome/mod.rs:964` | Sidebar on glass; the selected page filled with the accent | Neutral selection (question 7); F: already one sheet, unchanged |
| Data Explorer window | `panes/side/data/ui.rs:422` | Its own 34-point bar; its menus are the Mac's | Its bar becomes a pane strip; each column's ⋮ on reach (D); a filtered-out table says "No rows match these filters" with Clear All (D); menus stay the Mac's |
| Server folder chooser | `welcome/folder_dialog.rs:506` | S6 card | Rules; "This folder is empty" offers New Folder (D) |

**Welcome's pages**

| Surface | Where | Today | What changes |
| --- | --- | --- | --- |
| Recent | `welcome/projects.rs:488` | Panel-filled groups; ⋯, pin and × on hover | Quiet state words at each row's right, "Codex waiting for you", "R running" (C); empty: Start an Analysis and Open Folder… (D) |
| A device's page | `welcome/projects.rs:682` | Panel-filled groups | Rules; its empty state already offers Open Folder… |
| Start an Analysis | `start_analysis/mod.rs:547` | Lined choice rows | Rules; "This Mac needs a few things" offers R and Python… (D) |
| GEO pages | `start_analysis/geo_view.rs`, `geo_authors.rs` | S1 menus | Rules; downloads say how far they are in one quiet line |
| Explore a Table | `quick/welcome.rs:239` | Dashed drop area | Rules |
| R and Python | `welcome/ready/` | Lined boxes | Rules; each "nothing yet" gives its one next step (D) |
| General | `welcome/general.rs:149` | Lined groups | The Theme control's pick slides (E); the font list floats (rules) |
| Resources and Storage | `welcome/resources.rs:720` | Panel cards; a grey confirmation | Groups unified; the confirmation becomes a question in its row; readings count to new values (E) |
| On This Computer | `welcome/footprint.rs:686` | Lined cards | Rules |
| Trusted Folders | `welcome/trusted.rs:36` | × always shown | × on reach (D) |
| Agents, Skills, Connectors | `welcome/agent_pages/` | Panel cards; S6 dialogs; the Mac's ⋯ menus | Rules; ⋯ menus stay the Mac's |
| Usage and the quota panel | `agent_pages/usage.rs:32` | Cards, capsules, bars | Same words as B's allowance line ("left"); numbers count after Refresh (E) |
| Welcome's dialogs | `welcome/devices.rs`, `projects.rs` | S6 | Floating card and dim |

**Menus and dropdowns drawn by Sandhill** (all: the floating surface,
menu rows and E's opening motion)

| Surface | Where | Today | Also |
| --- | --- | --- | --- |
| Device menu and its details | `device_menu.rs:853`, `:1253` | S3 | Its rings count to new values (E) |
| Main menu | `window.rs:634` | S3 | |
| Welcome's project and device menus | `welcome/projects.rs:861`, `devices.rs:308` | S1 | |
| Files right-click, + and sort | `panes/files/menus.rs` | S2 | |
| Kernel pickers (Console, notebook, project settings) | `console.rs:1366`, `panes/kernels/mod.rs:585`, `welcome/project_settings.rs:611` | S14, S2, S1 | One picker for all three; "No kernels found" offers R and Python… (D) |
| Console history | `console.rs:1436` | S14 | |
| Message box popups: model and effort, mode, @ / #, context, account | `agents/view.rs:1696` | S1 | Picked model neutral; the effort bar keeps its accent and spring; context numbers count (E); the pill carries the effort (B) |
| Conversation ⚙ | `agents/view.rs:187` | S4 | |
| Git menus | `panes/git/menu.rs:23` | S1 without padding | |
| Font list, GEO menus, R and Python's More, differential effects | `general.rs:392`, `geo_view.rs:128`, `ready/cards.rs:1886`, `quick/view/differential.rs:448` | S1 | |

**Menus the Mac draws** (no change): the editor's selection menu, a
reply's code ⋯ and a message's right-click (`agents/edits.rs`,
`agents/view.rs:902`), the notebook AI menu (`agents/cell_ai.rs:754`),
text colouring (`viewers.rs:524`), Variables' Import, plot size and unit,
the Console's plot options, the Data Explorer's column, Export, Filter,
gear and cell menus, the guided views' menus, Welcome's Agents, Skills and
Connectors ⋯ menus; the alerts (closing a project, stopping kernels,
opening with another app) and the file windows.

**Cards and questions**

| Surface | Where | Today | What changes |
| --- | --- | --- | --- |
| Quit | `quit.rs:348` | S5, stacked choice of three | Floating card and dim; fades and rises (E); same words and buttons |
| Save or close a file | `window.rs:419` | S5 | Rules |
| Folder trust | `window.rs:1240` | S5 | Rules |
| Keep, archive checklist | `quick/view/mod.rs:390`, `:486` | S5 | Rules |
| Project settings | `welcome/project_settings.rs:277` | S5, 560 wide | Rules |
| Import cards | `panes/import/mod.rs:593` | S5 with 13-point text | Rules (15-point text like the other cards) |
| IRkernel, Git rewrite | `panes/packages/irkernel.rs:188`, `panes/git/rewrite.rs:288` | S6 | Rules |
| Daemon log | `device_menu.rs:1356` | S7 | Rules |
| Other-app warning | `other_app.rs:69` | S8, yellow edge | Floating surface with a warning mark |
| Install confirmation | `welcome/install_confirm.rs` | Inside its host | Unchanged |
| Missing-packages bar | `missing_packages.rs:783` | A bar in the editor | Unchanged (it already offers Install… and Not Now); slides in (E) |
| Locked note | `locked.rs:65` | A note with Open R and Python | Unchanged (already D) |
| AI trust card, approval and question cards | `agents/view.rs:393`, `:980` | S4 | Approvals in a sentence (A); in-page group look |
| Git ask and prompt cards | `panes/git/asks.rs:275` | Accent-filled, verb first | Cancel first, red verb |
| Questions in rows | twelve places, listed above | Mostly to the rule | All to the rule; Jobs, Plots, Usage, Kernels' "didn't stop" and the diff's "Throw away" fixed |

**Popups**

| Surface | Where | Today | What changes |
| --- | --- | --- | --- |
| Completion list and documentation | `vendor/nsh-base/src/editor/completion.rs:1503`, `editor/popups.rs:198` | S16 and S10, two boxes | One floating surface with a line between; picked item neutral; no motion while typing |
| Hover box | `editor/popups.rs:278` | S10 | Floating; fades only |
| Signature hint | `editor/language/signature.rs:556` | S11 | Floating; never moves while typing |
| Tooltips | `look.rs:466`, `welcome/widgets.rs:544`, `panes/git/mod.rs:670` | S12, S13 | One tooltip |
| Notices | `notices.rs:200` | S9 | Floating; a mark for each kind; slide up (E) |
| Plot zoom | `panes/side/plots/ui.rs:350` | S15 | Floating card and dim; opens with motion (E) |

**Inside the editor**

| Surface | Where | Today | What changes |
| --- | --- | --- | --- |
| Editor strip | `cells.rs:193` | Size buttons always | Size buttons on reach (D) |
| Find bar | `editor/find.rs:520` | "0 of 0" | Slides in (E); "No matches" in words |
| Outline | `editor/outline.rs:445` | S11; "Nothing to show" | Floating; "No headings or functions yet" |
| Git diff | `panes/git/diff.rs:335` | A page | Unchanged |
| "Edited since run" | `editor/diff.rs:151` | S11 | Floating |
| File history | `editor/history.rs:402` | "No versions kept for this file." | Says why and when one will be kept (D) |
| Cell toolbar | `cells.rs:633` | Shows on hover | Unchanged (already on reach) |
| Cell AI | `agents/cell_ai.rs:318` | Fix, Explain, suggestions | Its steps read as A's story |

**Guided work**

| Surface | Where | Today | What changes |
| --- | --- | --- | --- |
| Guide tab | `guide/mod.rs:204` | A title-bar tab | Slides with the other tabs (E) |
| Guide and guided analysis | `guide/mod.rs:286`, `quick/guided/view.rs:533` | Picked step in the accent's soft fill | Neutral selection (question 7); F: its rail is already one sheet |
| Explored table and quick views | `quick/view/mod.rs:93`, `quick/samples_view.rs:47` | Grey-filled panel cards | Groups unified |

## Text

Juanjose, 2026-11-26: "Are all the font size and font family optimized?"
They are consistent but not tuned. The family is right and stays: the
interface uses the system font, and code uses SF Mono or the font picked
on General (`look.md`, 2026-11-18). What is not tuned is the sizes, line
spacing, weights and digits. Drawings, today against tuned, in dark and
light: `docs/design/ui/look-refresh/text-page.html`.

### What the code shows today

Read from `app-next/src` and our copy of nsh-base; nothing was run.

| Role | Size | Weight | Line spacing | Colour |
| --- | --- | --- | --- | --- |
| Welcome's page titles | `title() + 8` = 24 | bold | nsh's default, 1.2 | text |
| Card and dialog titles | `title()` = 16 | semibold (one has none, one is bold) | 1.2 | text |
| Help's page title | `chrome()` = 15 | semibold | 1.2 | text |
| Rows: file names, packages, Git, Welcome rows | `chrome()` = 15 (inherited) | regular, or medium for packages and branches | 1.2 | text |
| Rows: Variables, Kernels, Jobs, menus | `small()` = 13 | medium for a variable's name, else regular | 1.2 | text |
| Tabs, the AI pane's title, strip buttons (Run All, Save) | `tab_text()` = 14 | regular | 1.2 | text or muted |
| Secondary text, buttons, pills, menus, popups, tooltips, notices | `small()` = 13 | regular | 1.2 | muted or faint |
| Section headings in panes and popups | 13 | semibold, or none (Files menu, kernel picker, "COLUMNS") | 1.2 | text, muted or faint; "USAGE", "KERNELS" and "COLUMNS" in capitals |
| Welcome page descriptions | `tab_text()` = 14 | regular | 1.2 | muted |
| Documents (AI replies and messages, Help, notebook text, the completion documentation) | 15 (13 in popups) | regular | **1.7** (nsh-base's reading type) | text; notebook text sets none |
| Document headings 1, 2, 3, 4–6 | 27, 20, 17, 15, **fixed** | semibold, tracked tighter | 1.25 to 1.35 | text |
| Code in documents | the text's size (2026-11-25) | regular | 1.6 in blocks | text |
| Scripts, notebook cells, outputs, the Console | `code()` (General's code size) | regular | 4/3 | — |
| The Terminal | `code()` | regular | 4/3 | — (it ignores General's code font) |
| The Data Explorer's cells | 13 in the code font | regular | rows 22 | text |
| Kind letters in the completion list | 10 | bold | — | kind colour |

What this adds up to:

- **Three interface sizes a point apart**: 13 (`small()`, about 226
  uses), 14 (`tab_text()`, 15) and 15 (`chrome()`, 12, plus everything
  that inherits it). Then 16 for card titles and 24 for Welcome's titles.
  Everything moves with General's Interface size (12 to 18).
- **Two line spacings, neither chosen for its place**: documents 1.7,
  very open in a 315-point AI pane; everything else nsh's default 1.2,
  tight when a description or notice wraps. `look::line_height()`
  (4/3) is used only for code and Help's tables.
- **Document headings don't follow the Interface size**: at size 18 a
  fourth-level heading (15) is smaller than the text under it (18).
- **No fixed-width digits anywhere**. Only text in the code font (the
  run line, the Data Explorer, notebook tables) has equal digits. File
  sizes, durations, percentages, `+12 −3` and counts wobble, and
  durations come in two formats ("0.2s", "1m 05s" against "12 s",
  "5 min"), file sizes in four.
- **Weights follow an unwritten rule unevenly**: bold for page titles
  and single letters, semibold for headings and titles, medium for some
  row names. The same kind of name is 13 medium in Variables and 15
  regular in Files; a kernel's name is 14 in the notebook's picker and 13
  everywhere else.
- **Small sizes**: three literal sizes (the 10-point kind letter and two
  9-point "◢" resize grips, which are glyphs, not words) and two
  different `tiny()` helpers (13 − 1 and 13 − 2).
- **Some sizes don't follow a live change** of the Interface size: tab
  labels and tooltips (`look.rs`), Welcome's page titles, and a few
  others are given their size once instead of as a closure.
- Help shows its page's title twice (its header and the document's first
  heading).

### The proposed scale

One set of named roles in `look.rs`, each a size, a line spacing and a
weight, replacing the bare `small()`, `tab_text()` and `chrome()` calls.
Every size still moves with General's Interface size by the same number
of points, as today; document headings start following it too; nothing
is drawn under 10 points, the smallest the Mac itself uses. At the
default size 15:

| Role | `look.rs` | For | Size | Line | Weight |
| --- | --- | --- | --- | --- | --- |
| Page title | `page_title()` | Welcome's page titles | 26 | 32 | bold |
| Title | `title()` | Cards, dialogs, Help's page title, empty states | 17 | 22 | semibold |
| Heading 1, 2, 3, 4–6 | `heading(n)` | Notebook text, rendered Markdown, Help | 24, 19, 16, 15 | 1.25 to 1.4 | semibold |
| Heading in a reply | `heading(n)` in the AI pane | Replies, the completion documentation | one step smaller (19, 16, 15) | | semibold |
| Reading | `reading()` | Replies, messages, Help, notebook text | 15 | **1.5** (22.5) | regular |
| Body | `body()` (today `chrome()`) | Rows, controls, fields | 15 | **4/3** (20) | regular |
| Label | `label()` (today `tab_text()`) | Tabs, segmented controls, strip buttons, the AI pane's title | 14 | 4/3 | regular |
| Small | `small()` | Secondary text, menus, popups, tooltips, notices, buttons | 13 | 4/3 | regular |
| Group heading | `group_heading()` | Group names in panes, popups and Welcome | 13 | 4/3 | semibold, muted, never in capitals |
| Caption | `caption()` | Sizes, times and counts beside a name; run lines | 13 | 4/3 | regular, faint, fixed-width digits |
| Badge | `badge()` | The letters in kind badges | 10, moving half as fast, never under 10 | 14 | semibold |
| Code | `code()` | Scripts, notebook cells, outputs, the Console, the Terminal | General's code size | 4/3 | regular |
| Code in text | inside `reading()` | Code spans and blocks in documents | the text's size, or one point smaller (question 12) | 1.6 in blocks | regular |

- **Clearer steps**: secondary text 13, body 15, titles 17, page titles
  26, with headings 24, 19 and 16 in documents. 13, 14 and 15 stay as
  they are, so menus, popups and labels keep their settled 13.
- **Row names at 15 everywhere**: the name that leads a row is body text
  in every pane. Files, Packages, Git and Welcome already use 15;
  Variables, Kernels and Jobs move up from 13, and their details (type,
  dimensions, versions) stay at 13.
- **Line spacing**: 1.5 for text one reads (tighter than today's 1.7,
  which leaves gaps in a narrow pane); 4/3 for the interface (looser than
  today's 1.2 where a line wraps). Rows keep their fixed heights, so no
  row grows.
- **Fixed-width digits** (the font's tabular figures) wherever numbers
  sit in a column or change in place: file sizes, Variables' dimensions,
  the Data Explorer, durations and timers, percentages, `+12 −3`, the
  device menu's rings, Usage's tables, steppers. Prose keeps the normal
  digits. One format for durations ("0.4s", "41s", "1m 56s") and one for
  file sizes ("214 B", "4.1 KB", "18.7 MB").
- **The Data Explorer's cells** move from the code font to the
  interface font with fixed-width digits, as the Tauri design had it, so
  gene names read naturally and numbers still line up (part of question
  11).
- **One rule for weights**: bold only for Welcome's page titles;
  semibold for titles, document headings, group headings and the project
  capsules (settled 2026-11-14); medium for the name of a thing in a row
  that describes it (a variable, a package, a Recent project, a History
  conversation, a branch) and for table headers; regular for everything
  else, including files and folders in the tree, as Finder has them.
  Weight never changes on hover or selection, so nothing shifts
  sideways.
- **The tiny labels**: the kind letter becomes `badge()`; the two "◢"
  grips become a drawn icon; both `tiny()` helpers go (`caption()`
  replaces them).
- **Letter spacing**: none of Sandhill's own; document headings keep
  nsh's slight tightening.
- **Live sizes**: every size is given as a closure, so tabs, tooltips and
  Welcome's titles follow a change of the Interface size at once.
- **At Interface size 12** every role is 3 points smaller (body 12,
  small and caption 10, label 11, title 14, page title 23, headings 21,
  16 and 13). **At 18** every role is 3 points larger (body 18, small 16,
  title 20, page title 29, headings 27, 22 and 19). Line spacing keeps
  its ratio. The kind letter goes from 10 (held at the floor) to 11.5.

**The "+2 over the Tauri sizes" rule.** The Tauri design used 13 for
interface text, 11 for popups, 12 for chat steps and nothing under 10;
Sandhill added 2 (15, 13, 14). The scale keeps that for body, small and
labels. It departs in four places, said plainly: titles 17 (today 16;
Tauri had no title size), page titles 26 (today 24), document headings
24, 19 and 16 (today nsh's 27, 20 and 17, which were never part of the
rule), and line spacing (1.5 and 4/3 instead of nsh's 1.7 and 1.2). The
bolder scale (question 9's third answer) would also go under the rule:
small 12, captions 11, titles 18, page titles 28.

### What nsh 0.7.1 can do

Read from the pinned crates and our vendored copies; nothing was run.

| Need | nsh 0.7.1 |
| --- | --- |
| Fixed-width digits | **Possible now**: `.tabular_nums()` (OpenType `tnum`, passed to CoreText); a Data Explorer column takes it as a cell class. Measure once on screen that the digits change width |
| Other font features (slashed zero, case forms) | Not possible without changing nsh-core (not vendored) |
| Letter spacing | **Possible now** (`.letter_spacing()`, or in ems through a class); not inside text fields |
| Line height per element | **Possible now** (`.line_height()` in points or as a multiple) |
| Document line spacing, heading sizes, gaps | Line spacing and heading looks can be overridden per part, but heading sizes and gaps are constants that don't follow the body size. **A small change to our vendored nsh-base** (`text_view/view.rs`: scale `Heading::of` and the gaps by the body size, and make the 1.7 a setting) does both. Two part styles on one element lose Rust-built values when merged; use `TextViewParts` |
| Weights | **Possible now**: nine steps; medium and semibold are distinct instances of the system font (through the system-font path; probably also through the named-family path Sandhill uses, to confirm on screen) |
| Optical sizes (SF Text against Display) | No API; the Mac switches by itself at about 20 points through the system-font path, very probably through ours. One app-wide rule could go in our vendored nsh-platform-macos if needed |
| Uppercase, small caps | Possible now; not used (group headings stop using capitals) |
| The Mac's own text size setting | Not passed on; Sandhill's Interface size stays the way (it grows rows too) |

### Decisions that change

- **`look.md`, Fonts (2026-11-18)**: "All interface text sizes, and the
  heights of rows, tabs and buttons, move together with the interface
  size" stays, and gains: "Text has named roles (page title, title,
  headings, reading, body, label, small, group heading, caption, badge,
  code), each a size, a line spacing and a weight
  (`docs/design/look-refresh-plan.md`, Text). Text one reads is spaced
  1.5, the interface 4/3. Numbers in columns and counters use the font's
  fixed-width digits. Document headings follow the interface size;
  nothing is drawn under 10 points."
- **`look.md`, The Mac app** ("every font size 2px larger" than Tauri):
  "… every font size 2px larger, for body, small text and labels (15, 13,
  14); titles (17), page titles (26) and document headings follow the
  Text scale."
- **`look.md`, Popups and dropdowns** ("one small text size … 13px"):
  unchanged with the gentle scale; 12 with the bolder one.
- **`look.md`, Consistency (2026-11-15)** ("Labels of 12 or 12.5px
  become 13px"): unchanged with the gentle scale (13 stays the smallest
  interface text); with the bolder one, small text 12 and captions 11.
- **`look.md`, Code in documents (2026-11-25)**: with question 12's
  recommended answer, "… at the size of the surrounding text, drawn one
  point smaller so it looks the same size".
- **`editor-and-kernels.md`, Data explorer** (no font rule yet): with
  question 11's recommended answer, "cells in the interface font with
  fixed-width digits".

### Risks

- **Rows growing**: none; rows have fixed heights. Text that wraps (a
  description, a notice, a tooltip) gets about 10% taller lines; replies
  and Help get about 12% shorter ones.
- **Row names growing**: Variables', Kernels' and Jobs' names move from
  13 to 15, so in a 315-point left column a variable's summary is cut
  with an ellipsis a little sooner.
- **Truncation in narrow panes**: titles at 17 and page titles at 26 are
  a little wider; card titles and the AI pane's title already end with an
  ellipsis. Document headings get smaller (27 to 24), which helps.
- **Welcome's layout**: page titles grow 2 points; the 720-point page
  column is unchanged.
- **Medium weight** must be checked on screen through the font path
  Sandhill uses; if it draws as regular, names fall back to semibold.
- **Fixed-width digits** are slightly wider for "1"; a column of sizes
  needs a few points more.

### Things noticed (not changed by this plan)

- The Terminal ignores General's code font (it takes nsh's own monospace
  font), unlike the editor, the Console and outputs. A bug fix for
  `app-next/`.
- Help shows its page's title twice.
- Notebook text cells set no text colour of their own, unlike replies
  and Help.
## Order of building

Each step is one small change Juanjose can open and check in a build of
Sandhill Next (built only when Juanjose asks). Every step is a commit of its
own and needs only the steps before it. The main window comes first
(1 to 9), then every other surface (10 to 17), then text (18 to 22).

1. **Pane buttons on reach** (D). Check: move the pointer over each bar;
   collapse, fill and maximize a pane and see its buttons stay.
2. **Empty panes** (D). Check: open a project with no kernel; close every
   file.
3. **The story of the steps** (A): plain words, durations, the fold,
   stopped and failed turns. Check: ask Codex for a small analysis and
   watch it work and fold; stop one.
4. **What was made** (A): the card, Review and the action row. Check: a
   turn that edits a file and makes a plot.
5. **The message box** (B): the hint, the model pill, the round button.
6. **The allowance line** (B). Check: after a Codex turn the line shows
   and matches Welcome → Usage; the daemon's log shows no new requests.
7. **History** (C). Check: one conversation waiting for an approval, one
   working, one done.
8. **Motion** (E), one effect at a time: the tab slide, popups, the
   fold, the count-up. Check each with Reduce Motion on and off.
9. **One sheet** (F), only if Juanjose picks it.
10. **The shared floating surface** in `look.rs`, and every menu and
    dropdown Sandhill draws moved onto it: the main and device menus, the
    kernel pickers, the model, mode and account popups, the @ and / lists,
    the context panel, Welcome's own pop-up menus. Check: open each in
    dark and light.
11. **Cards and questions in rows**: the quit, keep-running, folder
    trust, save, install, IRkernel, import and project settings cards;
    every "Verb name?" row. Check: quit with a kernel running; delete a
    folder from Recent and press Escape.
12. **Popups over the editor**: completion and its documentation joined,
    the hover box, the signature hint, tooltips. Check: type in a script;
    rest on a name.
13. **Notices**. Check: compress a folder, stop a kernel, finish a guided
    step.
14. **Welcome**: the neutral selection, Recent's state words, ⋯ and × on
    reach, and an empty state with its next step on every page that can
    be empty. Check: each page, with nothing open and with projects open.
15. **The Data Explorer window and the server folder chooser**: their
    bars, ⋮ on reach, empty results. Check: filter a table to nothing.
16. **In-editor tools and guided work**: the find bar, outline, diffs and
    file history, the cell toolbar on reach, the Guide's and Explore's
    empty states, and the agent's steps in a cell (A). Check: each tool
    once.
17. **Motion for all of these**, with E's one helper: menus and popups
    open and close, cards rise, notices slide up. Check with Reduce
    Motion on and off.
18. **Text roles in `look.rs`**, at today's sizes: every `small()`,
    `tab_text()` and `chrome()` call moved to its role, every size given
    as a closure, both `tiny()` helpers gone. Nothing should look
    different. Check: change General's Interface size while a project is
    open and see tabs, tooltips and Welcome's titles follow at once.
19. **Line spacing and document headings**: 1.5 for reading text, 4/3
    for the interface, headings that follow the Interface size (the small
    change in our vendored nsh-base), Help's title once. Check: a reply,
    Help and a notebook text cell at Interface sizes 12, 15 and 18.
20. **Titles and weights**: titles 17, page titles 26, one look for group
    headings (no capitals), the weight rule, the kind badge. Check:
    Welcome, a card, the device menu, the completion list.
21. **Digits**: fixed-width digits in columns and counters, one duration
    format and one file-size format, the Data Explorer's cells in the
    interface font. Check: Files' sizes, a running "Working for …", a
    filtered table.
22. **Code beside text**, if Juanjose picks the optical match. Check: a reply
    with inline code and a code block.

## How each is tested

- Every step: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`
  and `cargo test` inside `app-next/`.
- Tests in `app-next/src/agents/chat/tests.rs`: the plain words of each
  kind of step; neighbouring reads joined; durations from start and end
  times; "Stopped after" and "Failed after"; a turn that waits never
  folds; line counts (a one-line Claude Code edit counts +1 −1, a Codex
  patch its own lines, a new file all added); the plot found by its Run
  ID.
- Tests for the allowance line's words from Claude Code's and Codex's
  real reports: the limit closest to running out, "left" not "used",
  amber and red thresholds, hidden after the window resets, hidden with
  nothing known, and that drawing it sends no request.
- Tests for History: grouping (waiting first), the state word of a
  running and an ended conversation, search.
- Tests for the empty panes' offer: the project's default kernel, else
  the one used last, else only Choose Kernel….
- Motion: the shared helper returns no motion with Reduce Motion on.
- The other surfaces (steps 10 to 17): a test that every popup, menu,
  card and tooltip is built from the one floating surface (no `bg`,
  border or shadow of its own), and that a row question keeps its row's
  height and answers Escape with Cancel.
- Text (steps 18 to 22): tests that every role has its size, line
  spacing and weight at Interface sizes 12, 15 and 18, that nothing is
  under 10, that document headings stay larger than the text under them
  at every size, and that durations and file sizes have one format each
  (the cases above). A check that no text in `app-next/src` sets a size
  of its own outside `look.rs`.
- Then on Juanjose's screen, the checks listed under each step above.

## Things noticed along the way (not changed by this plan)

- Codex's limits are read at every conversation start and resume, through
  Codex's own app-server (`crates/daemon/src/terminal/codex/mod.rs`,
  `account()` and the start-up exchange). It isn't on a timer, but it is
  a request made without a Refresh click, which `agents.md` (2026-11-14)
  rules out. The allowance line doesn't need it. Worth a separate look.
- A stopped or failed turn shows the same check mark as a finished one
  (idea A fixes this).
- Claude Code's Edit steps count every line of the old and new text as
  removed and added (idea A fixes this).

## Questions for Juanjose

On the page they are tagged Q-A to Q-H, in this order (1 is Q-A, 8 is
Q-H), each under the drawing it is about. Questions 9 to 12 (Text) are on
`docs/design/ui/look-refresh/text-page.html`, tagged Q-A to Q-D there.

1. **Floating panes or one sheet (F)?**
   1. **Recommended:** keep the floating glass panes, and get the calm
      from A to E.
   2. One sheet with hairlines.
2. **What the allowance line under the message box shows:**
   1. **Recommended:** always, when something is known: the limit
      closest to running out, the share left and when it resets; amber
      under 30% left.
   2. Only when the limit is getting low (under 30% left).
   3. No line; usage stays on Welcome → Usage only.
3. **The pane buttons on the pane in use:**
   1. **Recommended:** hidden there too until the pointer is on its bar
      (always shown while a pane is collapsed, filled or maximized).
   2. Always shown on the pane in use (the one the keyboard is in),
      hidden on the others.
4. **What an empty Variables pane or Console offers:**
   1. **Recommended:** the project's default kernel by name, "Start R
      4.6.2 · Ark", and Choose Kernel….
   2. "Start R" and "Start Python", as on the ideas page.
5. **Which motion to build** (any number):
   1. **Recommended:** the picked tab slides.
   2. **Recommended:** popups open with a soft spring.
   3. **Recommended:** the steps fold and unfold smoothly.
   4. Numbers count up (only the context ring and the allowance line).
6. **When to build:**
   1. **Recommended:** everything after the switch, in the order above.
   2. The groundwork nobody can see (step times, real line counts, the
      plot link) in `app-next/` now; the rest after the switch.
7. **How a selected row looks** (Welcome's sidebar, lists):
   1. Filled with the accent, as today.
   2. **Recommended:** raised and neutral, like the picked tab; the
      accent stays for the one main button, focus and links.
8. **What floats** (menus, dropdowns, popups, cards, notices, tooltips):
   1. As today: several mixes of colour, edge and shadow; in dark,
      darker than the pane under them.
   2. **Recommended:** one shared surface, lighter than the panes in dark,
      with one edge and one shadow.
9. **The type scale** (Text):
   1. As today.
   2. **Recommended:** a gentle tuning: 13, 14 and 15 kept; titles 17,
      page titles 26, document headings 24, 19 and 16 following the
      Interface size; the weight rule.
   3. A bolder one: small text 12, captions 11, titles 18, page titles 28.
10. **Line spacing**:
    1. As today: 1.7 for documents, 1.2 for everything else.
    2. **Recommended:** 1.5 for text one reads, 4/3 for the interface.
11. **Fixed-width digits**:
    1. As today.
    2. **Recommended:** in columns and counters, with one format for
       durations and file sizes, and the Data Explorer's cells in the
       interface font.
12. **Code beside text** (spans and blocks in documents):
    1. The same size as the text, as decided on 2026-11-25.
    2. **Recommended:** an optical match, one point smaller (14 beside 15),
       still following the text's size.

## Juanjose's answers (2026-11-26)

Given on the plan page.

1. **Floating panes or one sheet (F):** "Keep the floating panes for
   now" (Juanjose, 2026-11-26, after seeing the one-sheet drawings). The
   floating glass panes stay as settled (`look.md`, 2026-11-05) and F is
   not built.
2. **The allowance line:** always, when something is known (the limit
   closest to running out, the share left and when it resets; amber
   under 30% left). It adds no requests to an agent.
3. **Pane buttons on the pane in use:** hidden there too until the
   pointer is on its bar (always shown while a pane is collapsed, filled
   or maximized).
4. **An empty Variables pane or Console:** the project's default kernel
   by name ("Start R 4.6.2 · Ark") and Choose Kernel….
5. **Motion:** the picked tab slides, popups open with a soft spring,
   and the steps fold and unfold smoothly. Numbers do not count up.
6. **When:** everything after the switch, in the order above.
7. **Selected rows:** raised and neutral, like the picked tab; the
   accent stays for the one main button, focus and links.
8. **What floats:** one shared surface, lighter than the panes in dark,
   with one edge and one shadow.
