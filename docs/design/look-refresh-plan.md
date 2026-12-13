# Look and feel refresh

Juanjose, 2026-11-26. Status (corrected 2026-12-13, Q1303): **built.**
Juanjose answered questions 1 to 21 (see "Juanjose's answers" at the
end), and steps 2 to 8 and 10 to 31 were built from 2026-11-26 on, each
recorded in `docs/decisions/` as it was built; the conversation's parts,
A (steps 3 and 4), B (steps 5 and 6) and C (step 7), on 2026-11-26. Step 1
(pane buttons on reach) was built and taken back the same day; step 9
(one sheet, F) was not built, as question 1 decided. B's effort as four
small bars in the model pill was replaced on 2026-11-27 by the model's
name with its level in words (the bars stay where the row is narrow;
`docs/decisions/agents.md`, Message box). Where this plan and
`docs/decisions/` differ, the decisions win. This header said "nothing is
built yet" until 2026-12-13. It covers every surface, not only the main window (Juanjose,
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

**Building starts after the switch.** The Mac app moved to nsh on
2026-11-26 (`docs/design/done/nsh-rewrite-plan.md`). Build the steps below
in `app/`, one at a time.

Question 6 also covered three groundwork changes that could have been
made before the switch:

- Keep each step's start and end times in the conversation (the daemon
  sends them; the app drops them today).
- Count the lines an agent added and removed with a real line comparison
  (`similar`, already used by the editor), instead of today's rough
  count.
- Link a plot to the step and turn that made it (the "Run ID" in the
  step's result is the plot's `run`).

These three changes leave the window looking as it does today.

## What Sandhill has today

- **Window** (`app/src/window.rs`, `look.rs`): a 31pt title bar, then
  three columns 1:2:1 with 7pt margins (`EDGE`) and 3pt gaps (`GAP`).
  Panes are rounded 12pt and float on the glass: the side panes and the
  Console translucent, the editor solid. Every pane bar (29pt) ends with
  three size buttons (collapse to the bar, fill the column, maximize to
  the window); the AI pane has only maximize. Four bars carry them, so
  ten are always on screen, plus the editor's three.
- **Empty panes**: Variables says "No kernel running." at its top left;
  the Console's box says "Choose a kernel to run R or Python."; the
  editor says "Open a notebook from the Files pane." in faint text.
- **Conversation** (`app/src/agents/view.rs`, `chat.rs`): each step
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
- ~~The size buttons show only while the pointer is on that bar, or the
  keyboard is in that pane, fading in quickly. They keep their room when
  hidden, so nothing moves. A pane that is collapsed, filled or maximized
  always shows its buttons, so the way back is visible (Escape still
  works). Question 3 asks whether the pane in use also keeps them.~~
  Built, then taken back: Pane size buttons always show (Juanjose, 2026-11-26, after trying them hidden until reached: the hidden buttons' room read as an empty gap). They show muted, as before.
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
  layout, so hidden buttons reserve no room)" describes the tab close
  buttons. Juanjose can revisit this rule after the switch. The pane size
  buttons keep their room.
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
- `look.md` (2026-11-24, Sandhill's glass stays as it is): the glass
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
window's panes. Below: what there is (from the code in `app/src/`),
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
| Reach | Secondary buttons on rows and bars (⋯, ×, pin, ⋮) show while the pointer is on them or the keyboard is in them, keeping their room; always while they show a state that isn't the usual one (idea D). Not the pane size buttons: Pane size buttons always show (Juanjose, 2026-11-26, after trying them hidden until reached: the hidden buttons' room read as an empty gap). Nor the Data Explorer's column ⋮, which always shows, muted, for the same reason (Juanjose, 2026-11-26). |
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
| Data Explorer window | `panes/side/data/ui.rs:422` | Its own 34-point bar; its menus are the Mac's | Its bar becomes a pane strip; each column's ⋮ always shown, muted (Juanjose, 2026-11-26; first built on reach); a filtered-out table says "No rows match these filters" with Clear All (D); menus stay the Mac's |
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
| Editor strip | `cells.rs:193` | Size buttons always | Unchanged: Pane size buttons always show (Juanjose, 2026-11-26, after trying them hidden until reached: the hidden buttons' room read as an empty gap) |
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
Then, after a first cautious tuning: "forget about the previous font
setting, including the code font size. Optimize all the fonts." Below:
what the code shows today, then one recommended design. Drawings, today
against the design, in dark and light:
`docs/design/ui/look-refresh/text-page.html`.

### What the code shows today

Read from `app/src` and our copy of nsh-base; nothing was run.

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

### The design

Juanjose, 2026-11-26, after seeing a cautious tuning: "forget about the
previous font setting, including the code font size. Optimize all the
fonts." So this is one recommended design, made with a free hand; no
earlier font decision binds it, and each one it keeps is kept on its
merits. Drawn against today, at real size, in dark and light:
`docs/design/ui/look-refresh/text-page.html`.

**What it is measured against.**
- **macOS's own text styles** (Apple's Human Interface Guidelines,
  "macOS built-in text styles", read from Apple's page data on
  2026-11-26): Large Title 26/32, Title 1 22/26, Title 2 17/22, Title 3
  15/20, Body 13/16, Callout 12/15, Subheadline 11/14, Footnote and
  Captions 10/13. And Apple's tracking table: the system font draws each
  size with its own letter spacing (−0.15 pt at 14, −0.43 at 17, +0.22
  at 26).
- **Monocode** (`src/styles/index.css`, read with `gh api`): the system
  font and the system monospace font; code 12.5; its activity steps
  13/20.
- **Stardust** (`apps/web/src/index.css`, `packages/contracts/src/
  settings.ts`): the system font and SF Mono; body 13 at 1.5; chat
  headings 20, 18, 16, 14; inline code 0.85 em; default code 13; people
  can set the interface from 12 to 20 and code from 10 to 18.
- **Reading research**: a comfortable line holds about 45 to 75
  characters (Bringhurst's 66 the ideal); reading text wants about 1.5
  line spacing, interface text 1.25 to 1.35.
- **Sandhill's own widths**, measured with the Mac's font: in the AI
  pane (315 points at a 1,280-wide window, 373 at 1,512), 15-point text
  fits about 43 to 52 characters a line, 14-point about 47 to 57. In a
  notebook (574 to 690 points of text), 15-point prose runs to 86 to 104
  characters. And SF Mono at 14 shows 80 columns of code in the editor
  at a 1,512-wide window (at 15 it shows 78).

**The families: the Mac's own, nothing bundled.**
- **Interface: the system font (SF Pro).** It is drawn best on a Mac at
  small sizes, switches between its Text and Display designs by itself,
  carries Apple's spacing for every size, has every weight, is drawn to
  pair with PingFang (the Mac's Chinese font) in weight and size, and
  adds nothing to the app. Inter (OFL) is the closest bundled choice:
  0.9 MB for the upright variable font, about 1.8 MB with italics (an
  estimate from the upright file and the web italic), and it would need
  Apple's spacing applied by hand; Chinese would still fall back to
  PingFang, but beside Inter the two don't match. Not worth it on a
  Mac.
- **Code: SF Mono** (the Mac's monospaced system font). Clear at 12 to
  14, matched to the interface, free, no megabytes. The strongest bundled
  choice is JetBrains Mono (OFL): about 0.3 MB upright plus 0.3 MB
  italic, a taller x-height that some find easier, optional ligatures. It
  is a matter of taste, not a gap, and anyone who prefers it installs it
  and picks it on General, as today. IBM Plex Mono (OFL) is about 0.18 MB
  a style. Recommendation: bundle none; the app stays smaller.
- **Reach the system fonts by their documented route.** Today Sandhill
  names `.AppleSystemUIFont` and `.AppleSystemUIFontMonospaced`, which
  nsh looks up by name. Naming `system-ui` and `ui-monospace` instead
  makes nsh call AppKit's `systemFontOfSize:weight:` and
  `monospacedSystemFontOfSize:weight:`, the routes that bring the optical
  sizes, Apple's spacing and the weights for certain. A code font picked
  on General still goes by name.
- Linux, when it resumes, needs its own answer (no SF there); that
  belongs to the Linux plan.

**The scale.** Built on macOS's styles, one point up for an app people
read in all day, with titles exactly on Apple's sizes. `n` is General's
Interface size, 14 by default:

| Role | `look.rs` | Size | Line | Weight | For |
| --- | --- | --- | --- | --- | --- |
| Page title | `page_title()` | n + 12 = **26** | 32 | bold | Welcome's page titles (Apple's Large Title) |
| Title | `title()` | n + 3 = **17** | 22 | semibold | Cards, dialogs, empty states, Help's page title (Title 2) |
| Document headings 1, 2, 3, 4–6 | `heading(level)` | **22, 17, 15, 15** in the editor; **17, 15, 14, 14** in side panes | 1.25 | semibold (4–6 muted) | Notebook text, rendered Markdown, Help, replies (Title 1, 2, 3) |
| Reading, in the editor | `reading_doc()` | n + 1 = **15** | **1.5** (23), at most **72 characters** a line | regular | Notebook text cells, Markdown and other rendered documents |
| Reading, in side panes | `reading()` | n = **14** | **1.5** (21) | regular | AI replies and messages, Help, the AI pane's message box |
| Body | `body()` | n = **14** | 1.35 (19) | regular | Rows, fields, the leading name in a row |
| Label | `label()` | n − 1 = **13** | 1.35 (18) | regular | Tabs, buttons, menu items, segmented controls, title-bar capsules, table cells |
| Small | `small()` | n − 2 = **12** | 1.35 (16) | regular | Secondary text, descriptions, tooltips, notices, pills, the details after a name |
| Group heading | `group_heading()` | n − 2 = **12** | 16 | semibold, muted, never capitals | Groups in panes, popups and Welcome |
| Caption | `caption()` | n − 2 = **12** | 16 | regular, faint, fixed-width digits | Sizes, times, counts, run lines |
| Badge | `badge()` | **10**, never smaller | 12 | semibold | Kind letters in completion |
| Code | `code()` | General's code size, **14** by default | **1.43** (20) | regular | Scripts, notebook code cells, outputs, the Console, the Terminal, completion items |
| Code in reading text | inside `reading…()` | **one point under** the text, spans and blocks alike (13 beside 14, 14 beside 15) | 1.5 in blocks | regular | Code in replies, Help, notebook text, documentation popups |

Why these numbers, in plain words:
- **Rows and controls at 14 and 13, not 15 and 14.** The side panes are
  dense: 14 is one point above the Mac's own 13, so it stays easy to read
  while a row, a file name and its size fit; labels (tabs, buttons,
  menus) at 13 are exactly the Mac's. Today's 15 makes Sandhill look
  larger than every app beside it.
- **Two reading sizes, chosen by line length.** In the narrow AI pane and
  Help, 14 gives 47 to 57 characters a line, inside the comfortable
  range; 15 would give 43 to 52. In a notebook, 15 reads better, and a
  72-character cap stops a line running to 100. The cap starts where the
  code cells start, so left edges line up; code cells keep the full
  width.
- **1.5 between lines of text one reads** (today 1.7, which leaves gaps
  in a narrow pane), and 1.35 for interface text that wraps (today
  1.2, cramped).
- **Code at 14 with 20-point lines.** SF Mono looks about a point larger
  than SF Pro of the same size, so code at 14 sits well beside 13- and
  14-point interface text, shows 80 columns at a 1,512-wide window, and
  the open line spacing makes code easy to scan. One code size for the
  editor, notebook cells, outputs, the Console and the Terminal, so
  output and input match.
- **Code inside reading text follows the text, not General's code size**
  (a 24-point code size must never blow up a reply), drawn one point
  under it, words in a sentence and blocks alike, because SF Mono looks
  about a point larger than SF Pro of the same size. (Stardust uses 0.85
  to 0.92 of the text; one point under is about 0.93.) Completion items show code
  as it is typed, so they use the code size; their documentation and the
  hover box are reading text at 13; the signature hint is code at one
  point under the code size.
- **Titles on Apple's own sizes** (17, 22, 26), so Sandhill's hierarchy
  matches the Mac's.
- **One weight rule**: regular for everything read; medium for the name
  that leads a row (a variable, a package, a project, a conversation, a
  branch) and table headers; semibold for titles, headings, group
  headings and the project capsules; bold only for Welcome's page titles.
  Weight never changes on hover or selection.
- **Fixed-width digits** wherever numbers sit in a column or change in
  place (sizes, dimensions, times, timers, percentages, `+12 −3`, rings,
  Usage tables, the Data Explorer); one format for durations ("0.4s",
  "41s", "1m 56s") and one for file sizes ("214 B", "4.1 KB", "18.7 MB").
- **Letter spacing**: Apple's, through the system font; none of
  Sandhill's own.
- **The Data Explorer's cells** use the interface font at 13 with
  fixed-width digits (today the code font): gene names read as words,
  numbers still line up.

**How it scales.** Every interface role moves by the same number of
points as General's Interface size, as today; document headings now move
too, and nothing goes under 10. At Interface size 12: body 12, labels
11, small 10, side reading 12, editor reading 13, titles 15, page titles
24. At 18: body 18, labels 17, small 16, side reading 18, editor reading
19, titles 21, page titles 30. Row, strip and tab heights keep today's
formulas, so at the new default they come out one point shorter (rows 27,
strips 28, tabs 19). Code moves only with the code size.

**General's settings.**
- **Interface size**: stays, 12 to 18, default **14** (today 15).
- **Code size**: stays, 10 to 24, default **14** (today 15). It sets
  code in the editor, notebook cells, outputs, the Console, the Terminal
  and completion; not code inside replies, Help or notebook text.
- **Code font**: stays: the Mac's (SF Mono) by default, or any installed
  monospaced font. It now reaches the Terminal too (today the Terminal
  ignores it).
- **After the update**: General saves all three values whenever any of
  them changes, so a saved 15 can't be told from "never changed". So, on
  the first start after the update, a saved interface or code size of 15
  is rewritten to 14 once, and the settings file records that this was
  done (`fonts.version: 2`); any other saved size is kept as it is. From
  then on every size is respected, 15 included: someone who wants the old
  size sets 15 again in one click and it stays.

### What nsh 0.7.1 can do

Read from the pinned crates and our vendored copies; nothing was run.

| Part | nsh 0.7.1 |
| --- | --- |
| The system fonts by their documented route | **Possible now**: `system-ui` and `ui-monospace` reach `systemFontOfSize:weight:` and `monospacedSystemFontOfSize:weight:` |
| Apple's letter spacing per size | Very probably comes with the system-font route; to confirm on screen. If not, **possible now** with `.letter_spacing()` from Apple's table in `look.rs` |
| Weights (regular, medium, semibold, bold) | **Possible now**: nine distinct steps |
| Line spacing per role | **Possible now** (`.line_height()`, in points or as a multiple) |
| Fixed-width digits | **Possible now** (`.tabular_nums()`; a Data Explorer column takes it as a cell class). Check once on screen that digit widths change |
| Documents: 1.5 spacing, headings that follow the size, the 72-character cap, code one point under the text | **A small change to our vendored nsh-base** (`text_view/view.rs`): make the 1.7 a setting, scale `Heading::of` and the gaps by the body size, give code spans and blocks their own ratio; the cap is a `max_w` on the document's column. Use `TextViewParts` rather than two part styles on one element (merging loses Rust-built styles) |
| The Terminal following General's code font | **Possible now**: give the terminal view `look::mono_family()` (it takes nsh's theme font today) |
| Optical sizes (SF Text and Display) | Automatic through the system-font route; no setting needed |
| The Mac's own text-size setting | Not passed on; General's Interface size stays the way (it grows rows too) |

### Decisions this replaces

Each changes only once Juanjose approves; the new wording:
- **`look.md`, The Mac app**: "It keeps the Tauri app's sizes, with
  every font size 2px larger" becomes "Its text follows the Text design
  of `docs/design/look-refresh-plan.md` (Juanjose, 2026-11-26), built on
  macOS's own text styles; the Tauri sizes no longer apply."
- **`look.md`, Fonts (2026-11-18)**: "the interface always uses the
  system font … Code uses SF Mono … set the code size (10 to 24) and the
  interface size (12 to 18), both 15 by default. All interface text
  sizes, and the heights of rows, tabs and buttons, move together with
  the interface size" becomes "The interface uses the system font and
  code SF Mono, both reached through AppKit's system-font routes; no font
  is bundled. Welcome → General can pick any installed monospaced font,
  and set the code size (10 to 24) and the interface size (12 to 18),
  both 14 by default (a 15 saved before this change is moved to 14
  once).
  Text has named roles (page title 26, title 17, headings, reading 15 in
  the editor and 14 in side panes, body 14, label 13, small 12, caption
  12, badge 10, code 14), all moving with the interface size except
  code, which moves with the code size; heights of rows, tabs and buttons
  move with them. Reading text is spaced 1.5 and capped at 72 characters
  in the editor; interface text 1.35; code 1.43. Numbers in
  columns and counters use fixed-width digits. Nothing is drawn under 10
  points."
- **`look.md`, Code in documents (2026-11-25)**: "code spans and blocks
  use the chosen code font at the size of the surrounding text" becomes
  "… in the chosen code font, following the surrounding text, not the
  code size, one point under it, so code looks the same size as the
  text."
- **`look.md`, Popups and dropdowns** ("one small text size: … 13px"):
  becomes "Menu items and dropdown rows use the label size (13 at the
  default); their details, tooltips and notices the small size (12)."
- **`look.md`, Tabs and capsules (2026-11-14)**: "Pane tabs are 20px
  pills in a 24px track, title-bar capsules 26px" becomes "… pills
  `look::tab_h()` high in a `look::tab_track()` track, title-bar capsules
  `look::control_card()` (19, 23 and 25 at the default size); their text
  is the label size."
- **`look.md`, Consistency (2026-11-15)**: "Labels of 12 or 12.5px
  become 13px" becomes "Labels use the label size (13 at the default);
  secondary text and captions the small size (12)."
- **`editor-and-kernels.md`, Data explorer**: gains "Cells use the
  interface font at the label size with fixed-width digits."
- **`CLAUDE.md`, UI rules**: "Text sizes, the code font and the heights
  of rows, tabs and buttons are functions (`look::small()`,
  `look::mono()`, `look::row()`...)" becomes "… are functions named by
  role (`look::body()`, `look::label()`, `look::small()`,
  `look::reading()`, `look::code()`, `look::row()`...)". (CLAUDE.md
  changes only with Juanjose's approval.)

### Risks

- **Everything looks smaller at first**: the interface goes from 15 to
  14 and code from 15 to 14. That is deliberate (it matches the Mac and
  both apps Juanjose liked, and fits more in each pane), and General's 15
  gives today's size back in one click.
- **Rows get one point shorter** (27 instead of 28): more rows fit; the
  hit areas stay above the Mac's minimum.
- **Two reading sizes** (14 in side panes, 15 in the editor) could look
  inconsistent if a reply is moved into a notebook; it reads as intended
  because each matches its line length.
- **Medium weight** must be checked through the system-font route; it is
  distinct there.
- **Apple's spacing** must be checked on screen through the new route;
  the fallback (`.letter_spacing()` from Apple's table) is ready.
- **Fixed-width digits** make a "1" a little wider; columns of sizes need
  a few points more.

### Things noticed (not changed by this plan)

- The Terminal ignores General's code font (it takes nsh's own monospace
  font), unlike the editor, the Console and outputs. A bug fix for
  `app/`, and part of this design.
- Help shows its page's title twice.
- Notebook text cells set no text colour of their own, unlike replies
  and Help.

## Icons

Juanjose, 2026-11-26: "Can icons be optimized?" They are consistent (one
library for controls, one style for files) but not tuned. Below: what
the code and the SVGs show today, then one recommended design, made the
same way as the text design and drawn on top of it, so icons are the
only difference. Drawings, today against the design, in dark and light,
at real size: `docs/design/ui/look-refresh/icons-page.html`. The crane,
the app icon and other vendors' logos are not part of this.

### What the code and the SVGs show today

Read from `app/src`, `docs/design/ui/icons` and the pinned nsh
crates; nothing was run.

**The set.** 112 control icons (`system/`): 111 are Lucide's or drawn
for Sandhill in Lucide's style, a 2-unit line on a 24-unit grid, scaled
into a 16-unit box by `build.py` (two of them, `git.tag` and
`star.filled`, also partly filled); one is a filled shape
(`device.linux`, Tux). 43 file icons (`bio/`) and 14 folder icons
(`folders/`), each with a light version: Gruvbox's solid shapes and
Sandhill's drawings in that style, repainted in Xcode's colours. Four
language marks (`lang/`) and eight agent marks (`agents/`). In all,
about 157 KB of SVG and a 56 KB `registry.json`, put into the app.

**How they are drawn.** A control icon is a picture of the SVG, tinted
one colour (`icons.rs`, `icon()`: `image(…).tint_color(…)`). nsh draws
the picture once at a fixed set of pixel sizes (`nsh-core`,
`image/decoded.rs`: …16, 23, 32, 45, 64… pixels) and shrinks it to fit.
On a Retina screen 12-, 14- and 16-point icons all come from one
32-pixel drawing: only 16 points is drawn at its own size; 14 is shrunk
to 28 pixels and 12 to 24, which softens their lines. File and folder
icons are full-colour pictures, their light version in the light theme.

**The line changes with the size.** The line is a twelfth of the icon:
1.0 point at 12, 1.17 at 14, 1.33 at 16, 2.0 at 24. So the title bar's
16-point icons are a third heavier than the 12-point ones beside them,
and none of these is a whole point. (The Mac's own text, SF Pro regular,
measured from its font file: stems of 1.10 points at 13, 1.19 at 14,
1.36 at 16, 1.53 at 18.) The context ring draws its own line, 1.56 at
14.

**Sizes.**
- Three constants, `look::ICON` 14 (106 uses, about 22 of them widths
  and indents), `ICON_SMALL` 12 (37) and `ICON_LARGE` 16 (17), plus the
  icon buttons (`look::icon_button`, 67 uses; `icon_action`, 28) that
  pick 14 or 16 themselves. None follow General's Interface size: text
  and row heights grow from 12 to 18, icons and button widths stay.
- About 16 sizes written as numbers: checkbox ticks at 10 (and one at
  12), Changed-by and Deleted-by marks at 12, the agent's empty-state
  mark at 36, agent cards at 24, the project-icon picker at 24, the cell
  toolbar's run button 22 × 20 in a fixed 24-point bar, and five
  hand-made 22-wide buttons.
- The title bar mixes 12 (device, lock), 14 (the Guide, a diff tab, the
  + button) and 16 (file tabs, project pictures, the buttons at the
  right).

**Where icons are, and how they sit** (the full list is the audit in
this plan's history; the places that matter for the design):

| Place | Icons | Size | Hit area | Gap to the label |
| --- | --- | --- | --- | --- |
| Title bar, right | theme, Home, left panes, middle column, AI pane, divider, search, menu | 16, muted; text colour when on | 28 × 19 round, touching | – |
| Title bar, left | device mark, lock, project pictures, file tabs, + | 12, 12, 16, 16, 14 | + is 22 wide (the others 28) | 4 to 6 |
| Pane bars | collapse, fill, maximize; the strips' own tools | 14, muted | 22 × 19, touching | – |
| Files | chevrons, folder and file pictures | 14; chevrons faint | row 27 | 4 |
| Variables | a chevron that is a 22-wide button; leaves have a 12-wide space | 14 | 22 | 4 (names 10 points out of line) |
| ☰ menu, device menu, Files menus | a leading icon per item | 14 | row | **8** in ☰, 4 elsewhere |
| Message box | +, the context ring, the agent's mark, send or stop | 14 | 22 × 19 | 4 |
| Welcome's sidebar | one per page | 14 | row | 4 |
| Welcome's projects | picture 14, device 12, star, ⋯, × | 14 | **20 × 20** | 8 |

**Colours and states.**
- At rest most icons are muted; chevrons are faint (Welcome changes
  "faint" to near-white in dark, so its chevrons are bright while the
  tree's are dark grey).
- Pointing at a button changes only the wash behind it (8%); the icon
  stays muted, though `look.rs` says "muted until pointed at". Only the
  close cross brightens.
- No pressed state, except Welcome's rows (0.8 opacity).
- "On" is shown six ways: the text colour; accent icon on an accent wash;
  a 10% wash; a 6% wash; an accent wash under a muted icon; white on an
  accent fill (Welcome).
- Disabled takes four opacities (0.35, 0.4, 0.45, 0.5), and some
  "disabled" buttons still take presses.
- A picked item's check is muted (☰ menu, General), the text colour
  (device menu, Kernels) or the accent (the AI pane's models).

**Look-alikes and mixed meanings.**
- **The three pane buttons are three small rectangles**: collapse (a
  short box with a line), fill (a tall box with a line) and restore (two
  boxes), beside the full-window corners. Stop is an empty rounded
  square, the same box as the sidebar icons.
- The title bar's three layout toggles don't look like one family: a
  panel, three columns, and a speech bubble.
- One icon, several meanings: `history` (Recent, Usage, conversations,
  the Console's history, a file's history); `window.restore` (restore
  pane heights, and open in a new window); `sidebar.left` (the left
  panes, and the Data Explorer's columns); `file.new` (the daemon's
  log); `device.server` (a server, and Manage Resources).
- One meaning, several icons: shutting down a kernel (`power`, `delete`);
  showing columns (`sidebar.left`, `more`); next and previous match
  (`arrow.up`, `chevron.down`); move down (a turned `arrow.up`); done and
  failed (`check` and `close`, or `step.done` and `step.failed`); this
  Mac (`device.mac`, `device.laptop`); the favourite star never fills.
- **Close buttons come in five forms**; chevrons in four sizes and
  colours; checkbox ticks in two sizes; indents of 16 and 14 per level.
- 21 control icons are drawn but unused; four of them are the Linux
  window buttons (`titlebar.*`, Juanjose, 2026-11-18), which stay.

### The design

One recommended design. Drawn against today on the approved text design
(Interface size 14).

**What it is measured against.**
- **Apple** (Human Interface Guidelines, "SF Symbols", read from Apple's
  page data on 2026-11-26): each symbol weight "corresponds to a weight
  of the San Francisco system font, helping you achieve precise weight
  matching between symbols and adjacent text"; symbols come in three
  scales "defined relative to the cap height" of the text beside them.
  In short: an icon is as heavy as the text beside it, and as large as
  that text.
- **Lucide's own rules** (`docs/contribute/icons/design-principles.md`):
  a 24 × 24 grid, a 2-unit line, round ends and joins, one line width,
  never mixed. Its guide offers a line that stays the same width at any
  size (`absoluteStrokeWidth`).
- **Monocode** (`crates/monocode-gpui/src/theme.rs`, `explorer.rs`,
  `file_icons.rs`): Hugeicons with a 1.75 line on 24, drawn at 14 (a
  line of about 1.0 point) in 24-point buttons; muted at rest (half the
  text colour), the icon itself brightening under the pointer, a quarter
  when disabled. Files: colourful Material icons at 16 beside 13-point
  names in 30-point rows.
- **Stardust** (`apps/web/src/index.css`,
  `components/chat/PierreEntryIcon.tsx`): Lucide, thinned from 2 to 1.75
  ("Lighter default icon stroke"), at 16 (about 1.17 points); file icons
  are one-colour shapes tinted per type, with one value for dark and one
  for light.

**How icons are drawn: as vectors.** Control icons move from pictures
to nsh's vector drawing (`nsh_core::element::svg`, whose `svg` feature
is already on in `app/Cargo.toml`): the shapes are drawn at the
screen's own pixels, sharp at every size, and painted in the text
colour, so the hover and pressed colours below are a colour change.
File and folder pictures stay pictures: nsh's vector drawing leaves out
masks (`svg/drawing.rs`: "Masks and filters are left out"), and 20 of
Sandhill's file and folder drawings cut their emblems with a mask.

**One line, at every size.** Every control icon is drawn with the same
line, whatever its size: the stem of the interface text, rounded to half
a point. **1 point at Interface sizes 12 to 14** (the default), **1.5
from 15 to 18**. So a 12-point chevron, a 14-point pane button and a
16-point title-bar button have the same line, close to the text's
(1.10 at 13, 1.19 at 14), as on the Mac and in both reference apps
(about 1.0 and 1.17). Half points make a line a whole number of dots on
a Retina screen (2 or 3). That keeps the weight even; it does not make
every line sharp, because Lucide's 24-unit grid falls between dots at
14 and 16. There is one visible step, between Interface 14 and 15
(1 to 1.5), where the text's stem passes 1.25. The app writes the line
into the SVG for each size before drawing it (in Lucide's units,
`line × 24 ÷ size`), one cached drawing per icon and size; filled icons
are left alone. The card and empty sizes below mostly hold marks and
pictures; a line icon drawn there takes 1.5 and 2 points, so it doesn't
look spindly.

**Sizes, as roles that follow the Interface size.** `n` is General's
Interface size, 14 by default. An icon is the size of the text beside
it; whole points; nothing under 10.

| Role | `look.rs` | Size | For |
| --- | --- | --- | --- |
| Tick | `icon_tick()` | n − 4 = **10**, never under 10 | The tick inside a checkbox (an `n` box) |
| Small | `icon_small()` | n − 2 = **12** | Chevrons, close crosses, icons beside small text (the Restricted chip, statuses) |
| Icon | `icon()` | n = **14** | Every icon beside body or label text: pane bars, menus, buttons, the message box, rows (Files, Variables, Welcome's sidebar), file pictures in tabs and project capsules, the device mark |
| Title bar | `icon_large()` | n + 2 = **16** | The title bar's buttons only (no label beside them) |
| Card | `icon_card()` | n + 10 = **24** | Agent cards, the project-icon picker |
| Empty | `icon_empty()` | n + 22 = **36** | The mark of an empty page or pane |

**Spacing and reach.**
- **Gap between an icon and its label: 6** at the default
  (`icon_gap()`, about three sevenths of `n`: 5 at 12, 8 at 18), in
  rows, menus, tabs, capsules, buttons and cards alike (today 3, 4, 6 or
  8).
- **One icon button**: a square `tab_track()` high and wide (23 at the
  default), corner 6, in every bar and row, so it lines up with the tabs
  beside it; buttons in a bar touch, as today. The title bar's buttons
  are round, `control_card()` across (25), as tall as the project
  capsules. Nothing to press is smaller than 20.
- **One close button**: an `n + 2` circle (16) with a 12-point cross,
  for everything that closes: tabs, cards, notices, banners, Welcome's
  rows, the Terminal's and the Data Explorer's tabs. It answers the
  pointer in a 20-point area around the circle, so it keeps the minimum
  too.
- **Chevrons**: 12, muted, in a fixed slot, so names line up whether a
  row opens or not; indents of `n + 2` per level everywhere.

**One rule for states**, in both themes, from the palette in `look.rs`:

| State | The icon | Behind it |
| --- | --- | --- |
| At rest | muted | nothing |
| Pointed at | text colour | ink 8% |
| Pressed | text colour | ink 14% |
| On (a toggle that is on, its menu open) | text colour | ink 10% (14% when pointed at); none for the title bar's layout toggles, whose shape shows it |
| Picked (the check of a chosen item) | text colour | – |
| Disabled | faint; takes no presses | nothing |
| Keyboard focus | as above | an accent ring, the accent's only use on icons |

The colour change takes E's quick fade (none with Reduce Motion). The
accent is never an icon's colour.

**Clearer icons.**
- **The pane buttons**, each a different gesture instead of three small
  rectangles:
  - Collapse to the title row: an arrow up to a line (Lucide
    `arrow-up-to-line`).
  - Fill the column: an up-and-down arrow (`move-vertical`).
  - Restore the heights: a box split in two (`rows-2`): the split it
    returns to.
  - Maximize to the window and back: the corners out and in, as today.
- **The title bar's layout toggles become one family**, drawn for
  Sandhill in Lucide's style: a window with three columns, the column
  the button shows filled while it shows: left panes, middle column, AI
  pane. The state is in the shape, not only in the colour.
- **The title bar's right end in three groups**, set apart by space (10
  points; 2 between the buttons of a group) instead of a divider:
  Home · the three layout toggles · search and menu. **The theme moves
  into the ☰ menu** (and stays on General): switching it is rare, it is
  the only button there not about this window, and the row gets
  shorter (question 16). The + after the project capsules becomes a
  round title-bar button like the others.
- **One icon, one meaning**:

| Today | Becomes |
| --- | --- |
| Stop: an empty square, like the sidebar icons | A filled square, as on any player (drawn for Sandhill in Lucide's style) |
| `window.restore` for "open in a new window" (Data Explorer) | `window.pop-out` (already drawn, unused) |
| `sidebar.left` and `more` for the Data Explorer's columns | `column.select` (already drawn, unused) |
| `history` for Welcome → Usage | A gauge (Lucide `gauge`) |
| `file.new` for the daemon's log | A page with lines (Lucide `file-text`) |
| `device.server` for Manage Resources | `cpu` (already in the device menu) |
| `delete` to shut down a kernel (Kernels) | `power`, as in the Console |
| `arrow.up` and `chevron.down` for previous and next match; a turned `arrow.up` for move down | `arrow.up` and a new `arrow.down` (Lucide `arrow-down`) |
| `check` and `close` for done and failed | `step.done` and `step.failed` everywhere a result shows; `check` only for a picked item |
| `device.laptop` for this Mac on Welcome | `device.mac`, as in the title bar |
| `step.done` for Welcome's R and Python page | `package`, as the Packages pane: both are about what is installed |
| The AI pane's favourite star never fills | `star.filled` when it is a favourite |
| The Data Explorer's group chevron never turns down | Turns down when open |

**File and folder icons: one colour per family.** Juanjose first picked
"quieter" (question 15: today's colours at 60% of their colourfulness),
then asked for the colours to be optimized; "File and folder colours"
below is the answer and replaces chroma × 0.6. The pictures stay 14 in
Files and become 14 in file tabs and project capsules (today 16), the
size of the text beside them.

**Apple's SF Symbols or today's set: today's set, tuned.**

| | SF Symbols | Lucide, tuned as above |
| --- | --- | --- |
| Look | The Mac's own; weights match the system font exactly | Close: the line matches the text's stem |
| Linux, when it resumes | Not there; a second set would be needed | The same set |
| Terms | Apple's terms; Apple's page forbids using symbols, or images confusingly like them, "in app icons, logos, or any other trademarked use" | ISC (Lucide) and GPL (Sandhill's drawings), already in the notices |
| nsh 0.7.1 | No route on the Mac: SF Symbols reach only iOS bar buttons and menus (`MenuItem.symbol` is "ignored elsewhere (including macOS)"); our copy of the Mac platform crate would need new code | Ready now (`svg()`) |
| Coverage | No bioinformatics or pane-height symbols; Sandhill's own drawings would sit beside them, a mixed set | One set, Sandhill's drawings in its style |
| Size | 0 KB | About 3 KB more for the new icons |

The tuned set gets the main benefit, a line matched to the text, at no
cost, and stays one set on both systems.

**Licences and notices.** The new Lucide icons come from the same
pinned revision (ISC, already shipped as `Lucide-LICENSE` by
`app/bundle-mac.sh`); the layout toggles are Sandhill's (GPL, as
Sandhill). Nothing new to credit. No SF Symbols, so no Apple terms.

**App size.** About 3 KB of SVG more; the softer colours change no size.

### Generator changes

The SVGs are generated; these are changes to `build.py` and its inputs,
never to the generated files by hand. Made in step 23.
- **`registry.json` says how each control icon is painted**:
  `"paint": "stroke"` or `"fill"` (only `device.linux`, Tux, has no
  line; `git.tag`, `star.filled` and the filled stop have a line and a
  fill, and take the line like the rest). `build.py` fails if a stroked icon
  has more than one line width, or a width on a part instead of its
  group, so the app can always write the line safely.
- **New sources in `system-sources.json`**, from Lucide's pinned
  revision (vendored beside the others): `pane.fold`
  (`arrow-up-to-line`), `pane.fill` (`move-vertical`), `pane.split`
  (`rows-2`), `arrow.down`, `usage` (`gauge`), `doc.log` (`file-text`).
- **Drawn for Sandhill** (`vendor/sandhill`, in Lucide's style):
  `layout.left`, `layout.middle`, `layout.right` and their `.on`
  versions (the column filled at 45%); `stop`, a filled 12-unit square.
- **Retired** once nothing uses them: `window.minimize`,
  `window.maximize`, `window.restore` and their drawings
  (`pane-collapse.svg`, `pane-fill.svg`, `pane-restore.svg`), and
  `sidebar.left` and `sidebar.middle` (all their uses are replaced);
  `chat` stays for the AI pane's header. The Linux window buttons
  (`titlebar.*`) stay.
- **File and folder colours**: see "File and folder colours" below
  (step 29); the `QUIET` factor once planned here is dropped.
- `catalog.json`, `MAPPING.md`, `README.md` and `preview.html` follow.

### What nsh 0.7.1 can do

Read from the pinned crates and our vendored copies; nothing was run.

| Part | nsh 0.7.1 |
| --- | --- |
| Control icons as vectors, sharp at the screen's pixels, painted in the text colour | **Possible now**: `nsh_core::element::svg` with the `svg` feature (on) |
| A line per size | **Possible now**: the app writes the width into the markup (`ImageSrc::svg_markup`) and caches one drawing per icon and size |
| The icon's colour changing under the pointer or when pressed | **Very probably now**: the text colour is read each time the drawing is painted (`canvas.rs`, `Drawing::painted`); to confirm on screen first, in step 24 |
| File and folder pictures as vectors | **Not yet**: masks are left out of the vector drawing. They stay pictures, as today; a later generator step could cut the emblems as plain shapes instead |
| SF Symbols in the Mac app | **Not in 0.7.1**; it would need new code in our copy of `nsh-platform-macos` |
| Native menus (`popup_menu`) | Show no icons today; unchanged |

### Decisions this replaces

Each changes only once Juanjose approves; the new wording:
- **`look.md`, Icons (2026-11-06)**: after "Lucide for controls", add:
  "Controls are drawn as vectors with one line at every size, the stem
  of the interface text rounded to half a point (1 point at Interface
  sizes 12 to 14, 1.5 from 15 to 18). Icon sizes are roles that follow
  the Interface size (`look::icon()` the text's size, `icon_small()` 2
  under, `icon_large()` 2 over for the title bar, `icon_tick()`,
  `icon_card()`, `icon_empty()`), 6 points from their label
  (`look::icon_gap()`). One state rule: muted at rest, the text colour
  when pointed at, pressed, on or picked, faint when disabled; the
  accent only for keyboard focus (the title bar's layout toggles show
  "on" in their shape). One icon, one meaning."
- **`look.md`, file and folder colours (2026-11-14, 2026-11-16)**: the
  new wording is under "File and folder colours" below.
- **`look.md`, Tabs and capsules (2026-11-14)**: "Close buttons are one
  16px circle with a muted (not faint) cross" becomes "One close button
  everywhere something closes (tabs, cards, notices, banners, Welcome's
  rows): an `n + 2` circle with a `look::icon_small()` cross, muted, the
  text colour under the pointer, answering in a 20-point area."
- **`window.md`, Pane height and size icons (2026-11-13, 2026-11-14)**:
  "a short window … collapses a pane to its title row, a tall window …
  fills its column, and two overlapping windows restore the split"
  becomes "an arrow up to a line collapses a pane to its title row, an
  up-and-down arrow fills its column, and a box split in two restores
  the split; corners out and in maximize to and restore from the
  window."
- **`window.md`, Title bar (2026-11-06)**: "The right end has the theme
  switch, Home, left panes, middle column, AI pane, search and menu,
  without an enclosing capsule" becomes "The right end has Home; the
  left panes, middle column and AI pane toggles, drawn as one family (a
  window with the column it shows filled while it shows); then search and
  menu: three groups set apart by space, with no capsule or divider. The
  theme is in the menu and on General." (If question 16 keeps the theme
  button, it stays first, beside Home.)

### Risks

- **A lighter line at the default**: 1 point where today's 14-point
  icons have 1.17 and the title bar 1.33. It matches Monocode and
  Stardust and sits just under the text's stem; if it reads too light on
  Juanjose's screen, 1.25 is the fallback (not a whole number of dots).
- **A step between Interface 14 and 15**, where the line goes from 1 to
  1.5.
- **The hover colour of a vector icon** is unconfirmed until it is seen
  on screen (step 24 checks it first); if it does not repaint, the
  button keeps today's wash-only hover until nsh does.
- **New pane-button icons** replace the ones Juanjose chose from
  RStudio-like references (2026-11-14); the page shows them side by
  side.
- **File pictures at 14 in tabs and capsules** (today 16) are drawn
  from a 32-dot picture and shrunk to 28 on a Retina screen, the same
  softening as today's 14-point control icons; Files already shows them
  at 14 today, and they stay pictures until the generator cuts their
  emblems without masks.
- **Linux, later**: half-point lines blur on ordinary (1×) screens; the
  Linux plan rounds them to whole pixels.

### File and folder colours

Juanjose, 2026-11-26, after picking "quieter" for question 15: "Can the file
or folder icon colors be optimized?" Quieter only turned today's colours
down; this rethinks them, and replaces chroma × 0.6 as the answer to
question 15 (now questions 18 and 19). Drawn today, quieter and
optimized side by side, in dark and light, on the approved text and
icon designs: `docs/design/ui/look-refresh/file-colours-page.html`.

**What today's colours do** (from `build.py`, `catalog.json` and the
generated SVGs):
- Seven Xcode colours, shared with code syntax (2026-11-14), at uneven
  strength: OKLCH chroma from 0.08 (teal `#67b7a4`) to 0.20 (pink
  `#fc5fa3`), lightness from 0.67 (blue) to 0.80 (yellow). The pink and
  orange icons shout; the teal ones fade.
- The colour does not follow the kind. The catalog already sorts files
  into families, but the colours ignore them: the seven genomic formats
  use six colours (BAM blue, VCF red, GFF pink, BED teal, bigWig pink,
  index grey, tree green); tables are green but Parquet is blue; the four
  workflow languages have four colours; settings files are red, yellow
  and grey.
- Fourteen folders each have their own colour (2026-11-16), so a Files
  pane shows up to fourteen colours before its first file.
- The light versions are today's colours darkened until they reach
  4.5:1 on `#efefef`, not colours designed for light.

**The design: seven families and a grey.** Each kind of file belongs to
one family a bioinformatician can learn, and each family has one colour:

| Family | What it holds |
| --- | --- |
| Code and workflows | R, Python, shell; Nextflow, Snakemake, WDL, CWL |
| Documents and notebooks | Quarto, R Markdown, Jupyter, Markdown, README, agent notes, Word, PowerPoint, BibTeX |
| Tables | CSV, TSV, Parquet, Excel |
| Reads and sequences | FASTA, FASTQ, BAM, SAM, CRAM |
| Variants and annotations | VCF, BCF, GFF, GTF, BED, bigWig, Newick and Nexus trees |
| Matrices and single-cell | h5ad, mtx, HDF5, RDS and RData |
| Figures and images | PNG, JPEG and other images, SVG, PDF |
| Grey: settings, archives and other | YAML, JSON, TOML, lock files, licences, `.gitignore`, zip and tar, indexes (BAI, FAI, TBI), any other file |

The hues follow habits where they exist: tables green as in
spreadsheets, code blue like the R and Python logos, reads amber (FASTQ
was orange), figures pink. Things that only configure or bundle other
files are grey, so the data and the analysis stand out.

| Family | Dark: colour, OKLCH (L, C, H) | Light: colour, OKLCH | Contrast, dark: side pane / worst | Contrast, light: side pane / worst |
| --- | --- | --- | --- | --- |
| Code and workflows | `#81cffc` 0.82, 0.10, 235 | `#06658e` 0.48, 0.10, 235 | 10.4 / 4.4 | 6.1 / 4.1 |
| Documents and notebooks | `#aaa0e6` 0.74, 0.10, 290 | `#746aab` 0.56, 0.10, 290 | 7.5 / 3.2 | 4.5 / 3.0 |
| Tables | `#a8db9d` 0.84, 0.10, 140 | `#37652d` 0.46, 0.10, 140 | 11.2 / 4.8 | 6.5 / 4.4 |
| Reads and sequences | `#d3aa64` 0.76, 0.10, 80 | `#8d671d` 0.54, 0.10, 80 | 8.2 / 3.5 | 4.9 / 3.3 |
| Variants and annotations | `#e3928b` 0.74, 0.10, 25 | `#a75c56` 0.56, 0.10, 25 | 7.4 / 3.2 | 4.6 / 3.1 |
| Matrices and single-cell | `#5fc6b3` 0.76, 0.10, 180 | `#008171` 0.54, 0.10, 180 | 8.6 / 3.7 | 4.6 / 3.0 |
| Figures and images | `#f0abd9` 0.82, 0.10, 340 | `#82456f` 0.48, 0.10, 340 | 9.8 / 4.2 | 6.6 / 4.4 |
| Settings, archives and other (grey) | `#a4a4a4` 0.72, 0.00, 255 | `#525252` 0.44, 0.00, 255 | 7.1 / 3.0 | 7.4 / 5.0 |

As seen with each colour-vision difference (simulated, full strength):

| Family | Dark: protan, deutan, tritan | Light: protan, deutan, tritan |
| --- | --- | --- |
| Code and workflows | `#bacdfe` `#a9c0fb` `#42dbde` | `#516590` `#40598d` `#007073` |
| Documents and notebooks | `#8eaae9` `#8ea7e4` `#9dacb9` | `#5774ae` `#5771a9` `#677682` |
| Tables | `#dfd199` `#d7cca0` `#a5d7cb` | `#685d28` `#615931` `#336258` |
| Reads and sequences | `#bbaa5e` `#c5b466` `#e29e99` | `#766810` `#7f7120` `#9a5c59` |
| Variants and annotations | `#a39e8a` `#b7ae8a` `#f38890` | `#6d6855` `#7f7755` `#b5515b` |
| Matrices and single-cell | `#bfbcb2` `#aeb0b5` `#26c9c0` | `#7b7870` `#6c6e72` `#00837c` |
| Figures and images | `#adbadb` `#bec4d7` `#f8acbb` | `#485470` `#585d6d` `#884655` |
| Settings, archives and other (grey) | `#a4a4a4` `#a4a4a4` `#a4a4a4` | `#525252` `#525252` `#525252` |


**How the colours were chosen** (OKLCH, so lightness and colourfulness
are what the eye sees):
- **One colourfulness, chroma 0.10, for every family** (between today's
  0.08 and 0.20, and a little above quieter's average of 0.08), and a
  **lightness within 0.06 of one base**: 0.78 in dark, 0.50 in light.
  So no icon is much brighter or more colourful than another, and none
  outshines a 14-point file name (text is 0.98 in dark, 0.15 in light).
- **The small lightness steps are what keeps families apart for
  colour-blind readers.** At one shared lightness, variants (rose) and
  tables (green) come out 0.6 apart with deuteranopia, which is the same
  colour. The hues and steps were found by a search that made the
  smallest difference between any two families as large as possible
  with normal vision and with protan, deutan and tritan vision (the
  three common differences, simulated with Machado, Oliveira and
  Fernandes, 2009, at full strength), while every colour keeps its
  contrast.
- **A designed pair.** The light colours mirror the dark ones: a family
  that is a step brighter in dark is a step darker in light, so it has
  the same weight in both. They are chosen, not darkened.
- **Logos take their family's colour in two shades.** Kept in their own
  colours, Jupyter's orange sat 4.9 from reads amber, Python's yellow
  3.7 from reads and Quarto's blue 3.1 to 4.7 from code: closer than any
  two families (9.3). A Jupyter notebook would read as a FASTQ. So
  Jupyter and Quarto are lavender (documents), Python and R blue (code),
  each in two shades of it; their shapes stay. R's grey ring stays grey.
- **A second colour in an icon becomes a second shade** of its family,
  no more than 0.08 lighter or darker than the icon's main colour.
- **The grey.** In dark it is the control icons' own muted grey
  (`#a4a4a4`, lightness 0.72). In light it sits a step darker than the
  families (`#525252`, 0.44): at the families' lightness it came out
  0.8 from teal (matrices) with deuteranopia, and at 0.44 it stays at
  least 5.0 from every family. So the grey is the quietest colour in
  dark and one of the heaviest in light; it is still grey, and reads as
  "not data".

**The checks.**
- **Contrast** (the table above) on the real side pane: `#181818` in
  dark and `#f9f9f9` in light, sampled from screenshots of the real
  window; and `#0c0c0c` to `#2a2a2a` and `#dddddd` to `#fcfcfc`,
  computed from `look.rs`'s wall and glass opacities over a black or a
  white desktop (not measured). Every colour reaches 7:1 on
  the dark pane and 4.5:1 on the light one, and at least 3:1 (the
  minimum for a graphic) on the worst surface: glass over the opposite
  desktop, a hovered row (ink 7%) and a selected row (raised: ink 20% in
  dark, white in light).
- **Told apart** (OKLab distance × 100; about 2 is just noticeable on
  large swatches): the smallest difference between two families is 9.4
  with normal vision in dark (variants and reads) and 9.3 in light; with
  colour-blind vision it is 6.3 (protan), 5.5 (deutan) and 5.4 (tritan)
  in dark, and 4.7 (protan, reads and tables), 5.4 (deutan) and 5.1
  (tritan) in light. The grey against its nearest family: 3.6, 3.9 and
  3.1 in dark, 5.0, 5.0 and 5.8 in light. These are measured on flat
  swatches; at 14 points a difference of about 5 is two or three
  noticeable steps, not a sure difference. Colour never carries the
  meaning alone: every kind keeps its own shape, and Files shows the
  name.

**Folders: one quiet folder, the emblem in the family colour**
(recommended; question 18). Folders come first in Files and are the
largest shapes, so they decide how loud a pane is. Every folder has the
same neutral body (dark `#494d54`, lightness 0.42; light `#d6dbe3`,
0.89); its small emblem takes its family's colour: fastq, bam and qc
amber; outs and other 10x folders teal; results green; figures pink;
scripts and tests blue; notebooks lavender; data, the project, cache,
`.sandhill` and any other folder grey. The alternative, B, paints each
folder in its family's colour (dark body at lightness 0.55, chroma 0.07,
off-white emblem; light body a pale tint, 0.89 and 0.04, emblem in the
family colour). The emblem carries the family, so it is the part that
must reach 3:1:

| | Emblem on its body | Emblem on the worst surface | The folder's shape on the pane |
| --- | --- | --- | --- |
| A, dark | 3.4 to 5.4:1 | 3.0:1 | 2.1:1 |
| A, light | 3.4 to 5.6:1 | 3.0:1 | 1.3:1 |
| B, dark | 3.8 to 4.1:1 | 6.2:1 | 3.5 to 3.8:1 |
| B, light | 3.4 to 5.6:1 | 3.0:1 | 1.3:1 |

In light, a family-coloured emblem can't also sit on a dark folder, so
both options draw pale folders there (as Finder does); today's dark
light-theme folders go.

**Every icon and its family** (all 43 file and 14 folder icons in
`catalog.json`):
- **Code and workflows**: `file.r`, `file.python`, `file.shell`,
  `file.nextflow`, `file.snakemake`, `file.wdl`, `file.cwl`;
  folders `folder.scripts`, `folder.tests`.
- **Documents and notebooks**: `file.quarto`, `file.rmarkdown`,
  `file.notebook`, `file.markdown`, `file.readme`, `file.agent-notes`,
  `file.word`, `file.powerpoint`, `file.bibliography`; folder
  `folder.notebooks`.
- **Tables**: `file.table`, `file.parquet`, `file.excel`; folder
  `folder.results`.
- **Reads and sequences**: `file.fasta`, `file.fastq`, `file.alignment`;
  folders `folder.fastq`, `folder.bam`, `folder.qc`.
- **Variants and annotations**: `file.variants`, `file.annotation`,
  `file.intervals`, `file.signal`, `file.tree`.
- **Matrices and single-cell**: `file.anndata`, `file.sparse-matrix`,
  `file.hdf5`, `file.r-object`; folder `folder.tenx`.
- **Figures and images**: `file.image`, `file.svg`, `file.pdf`; folder
  `folder.figures`.
- **Grey**: `file.yaml`, `file.json`, `file.toml`, `file.lock`,
  `file.license`, `file.git`, `file.archive`, `file.index`, `file.file`;
  folders `folder.data`, `folder.project`, `folder.other`,
  `folder.cache`, `folder.sandhill`.
- Unchanged: the four language marks (`lang/`, the kernel pickers) and
  the agents' marks are other projects' logos and keep their own
  colours.

**How loud.** Today's colours average chroma 0.14 (0.08 to 0.20);
quieter's 0.08 (0.05 to 0.12); these are all 0.10. So they are a little
stronger than quieter on average but even: the loud pink and orange come
down, and the faint teal comes up. Together with the quiet folders, a
Files pane is calmer than with quieter, because its largest shapes are
grey.

**Generator changes** (in step 29; the generated SVGs are never edited
by hand):
- **`catalog.json`**: every file and folder icon gets one `family` from
  the eight above (`code`, `documents`, `tables`, `reads`, `features`,
  `matrices`, `figures`, `neutral`). Today's eleven file families
  (`code`, `docs`, `notebook`, `sequence`, `genomic`, `data`, `table`,
  `workflow`, `config`, `media`, `other`) and the folders' `hue` and
  `quiet` go. No code in `app/src` reads these values
  (checked), and `project_icon_choices()` lists icons by folder, not
  family.
- **`build.py`**: a `FAMILIES` table (each family's OKLCH colour in
  both themes) replaces `PALETTE`, `NEUTRALS` and `in_palette()`; the
  repaint gives every colour in an icon its family's colour, a second
  colour a shade of it (at most 0.08 lighter or darker), and greys the
  grey. Folders get the neutral body and a family emblem in place of
  `FOLDER_BODY`, `FOLDER_EMBLEM` and `theme_folder()`. The light
  versions are painted from the light column, not darkened by
  `for_light()` and `light_variant()`. The icon design's `QUIET` factor
  is dropped. The two-colour notes for Jupyter, Quarto and R in
  `content-sources.json` go.
- **Checks that fail the build**: an icon without a family; a family
  colour under 4.5:1 on the side pane or 3:1 on any surface listed
  above; two families closer than 4.5 with any of the three
  colour-vision differences (the grey, not a family, has its own floor
  of 3.0 against every family); a folder emblem under 3:1 on its body.
- **Provenance and licences**: the shapes are still Gruvbox Material's
  (MIT) and Sandhill's drawings in its style; the vendored originals,
  `vendor/gruvbox/LICENSE` and the notices don't change. The notes in
  `vendor/libraries.json`, `MAPPING.md` and `README.md` say that colour
  now comes from the family.
- Sandhill embeds the generated icons in `app/src/icons.rs`. The switch
  to nsh is complete, so the regenerated icons apply to Sandhill.

**Decisions this replaces** (each changes only once Juanjose approves):
- **`look.md`, Icons (2026-11-14)**: "File and folder icons keep
  Gruvbox's shapes but not its colours: `build.py` repaints each
  Gruvbox hue in the matching Xcode Default/Apple colour …, so icons and
  code share one palette. The light theme uses generated `*.light.svg`
  versions darkened in OKLCH …" becomes "File and folder icons keep
  Gruvbox's shapes; their colour says their family (Juanjose, 2026-11-26):
  code and workflows blue, documents and notebooks lavender, tables
  green, reads and sequences amber, variants and annotations rose,
  matrices and single-cell teal, figures and images pink; settings,
  archives and everything else grey. One chroma (0.10) and lightness
  within 0.06 of a base, designed as a pair for dark and light, at least
  4.5:1 on the side pane and 3:1 on any row; the colours are in
  `build.py`, each icon's family in `catalog.json`. Icons no longer
  share the code editor's colours."
- **`look.md`, Folders (2026-11-16)**: "each have their own colour
  (`hue` in `catalog.json` …): in the dark theme the folder is that
  colour with a white emblem, in the light theme a dark tint of it with
  the emblem in its own colour" becomes "share one neutral body; the
  emblem is in the folder's family colour (fastq, bam and qc amber, 10x
  output teal, results green, figures pink, scripts and tests blue,
  notebooks lavender; data, the project and other folders grey)", or,
  if question 18 is answered B, "are in their family's colour". The
  special QC, FASTQ, BAM and 10x folder icons stay.
- **`look.md`, the same entry**: "Jupyter, Quarto and R icons have two
  colours (Jupyter's orange and grey, Quarto's two blues, R's grey ring
  and blue R)" becomes "Logos are drawn in two shades of their family's
  colour (Jupyter and Quarto lavender, Python and R blue; R's ring
  grey)".
- **`look.md`, Glass, colours and tabs**: "file/folder icons use
  Sandhill's palette below" becomes "file/folder icons use their
  families' colours (Icons, below)".
- **The icon design's "quieter"** (question 15, answered on 2026-11-26)
  is replaced by these colours.

**Risks.**
- **Icons no longer match code syntax colours**, which Juanjose chose on
  2026-11-14 so the two would share one palette.
- **Logos lose their own colours**: Jupyter's orange, Python's yellow
  and Quarto's two blues become shades of lavender and blue. Their
  shapes are unchanged.
- **Pale folders in light**: the folder shape is 1.3:1 on the light
  pane, and project pictures in the title bar and Recent turn pale with
  them. The name, the chevron and the emblem still show a folder.
- **Colour-blind readers** get two or three noticeable steps between
  families, not certainty; shape carries the meaning.
- **New kinds of file need a family**: the build fails until one is
  given, so the scheme stays whole.

### Data Explorer colours

Juanjose, 2026-11-26: "Will the new nsh Sandhill use different colors for the
different data types of variables in the left summary in data explorer?
Would categorical data type also use different colors?" Neither was in
the code or this plan; asked whether to add a colour per data type and a
colour per category value, Juanjose said "both". Drawn today against the
design, in dark and light, on the approved text and icon designs:
`docs/design/ui/look-refresh/data-colours-page.html`. It builds on step
15 (this window's redraw, done).

**Today** (`app/src/panes/side/data/ui.rs`, `column_row`): every type
badge is the accent on a 12% accent tint; every little chart (44 × 14)
is the accent at 55%; the folded histogram and the value bars are the
accent too, each bar the value's share of all rows. With the summaries
the daemon sends at most ten values per column, counted on the filtered
rows: a factor's levels in order when it has ten or fewer, otherwise the
commonest first (`crates/daemon/src/tables.rs`). Nothing else in
Sandhill colours types: the h5ad view writes them as words ("Category
(14): …") and Variables shows object classes. Explore's own R plots
already colour groups with ggsci's D3 in level order (category10,
category20 past ten, then "Dark 3" colours past twenty:
`crates/daemon/assets/quick/quick.R`, `group_palette`), so the value
colours below match Explore's plots as well as a default PubOmixR plot;
nothing else has to change with this.

**A colour per type.** Five colours, taken from the file colours (so
they are already checked for weight and colour blindness), on the badge,
the little chart and the folded histogram:

| Badge | Means | Dark | Light | Badge text on its tint | Contrast, dark / light: pane, worst |
| --- | --- | --- | --- | --- | --- |
| `num` | numbers | `#5fc6b3` (L 0.76, C 0.10, H 180) | `#008171` (0.54, 0.10, 180) | `#5fc6b3` 6.7:1 / `#037465` 4.6:1 | 8.6, 3.7 / 4.6, 3.1 |
| `int` | whole numbers | `#8bbdb2` (0.76, 0.055, 180) | `#497970` (0.54, 0.055, 181) | `#8bbdb2` 6.5:1 / `#407067` 4.6:1 | 8.5, 3.6 / 4.7, 3.1 |
| `str` | text | `#aaa0e6` (0.74, 0.10, 290) | `#746aab` (0.56, 0.10, 290) | `#aaa0e6` 5.9:1 / `#695e9e` 4.7:1 | 7.5, 3.2 / 4.5, 3.0 |
| `cat` | categories | `#f0abd9` (0.82, 0.10, 340) | `#82456f` (0.48, 0.10, 340) | `#f0abd9` 7.3:1 / `#82456f` 5.5:1 | 9.8, 4.2 / 6.6, 4.4 |
| `bool` | yes or no | `#deb7cf` (0.82, 0.055, 341) | `#735167` (0.48, 0.056, 340) | `#deb7cf` 7.4:1 / `#735167` 5.4:1 | 10.0, 4.3 / 6.4, 4.3 |
| `date` | dates | `#d3aa64` (0.76, 0.10, 80) | `#8d671d` (0.54, 0.10, 80) | `#d3aa64` 6.4:1 / `#876115` 4.6:1 | 8.2, 3.5 / 4.9, 3.3 |
| `other` | anything else | `#a4a4a4` (0.72, 0, –) | `#525252` (0.44, 0, –) | `#a4a4a4` 5.6:1 / `#525252` 6.2:1 | 7.1, 3.0 / 7.4, 5.0 |

- The badge's word is drawn in the type colour on a tint of it (14% in
  dark, 12% in light), darkened in light where needed so the word reaches
  4.5:1 on its tint.
- `int` is a paler `num` and `bool` a paler `cat` (chroma 0.055): they
  belong together. They are 4.5 apart with normal vision but almost the
  same with deuteranopia (0.2 to 0.3), so the word tells them apart.
- **How they sit with the file colours.** The hue wheel is already full
  (seven file families and grey), so any new colour would land next to
  one of them; these reuse four file hues and the grey. Teal numbers
  and lavender text match what those colours mean for files (numeric
  matrices, text documents). Pink categories and amber dates borrow the
  hue only, so on an icon pink means a figure and on a badge a category;
  the badge's word says which. Green and rose are left out: the table you
  open is usually a green table file, green also means "running fine",
  and rose reads as an error. The date amber is 12.7 from the amber
  "running" dot in this window's strip (26.3 in light), and the number
  teal 8.1 from the cyan "busy" colour.
- **Checks** (OKLab distance × 100; about 2 is just noticeable on large
  swatches): the five hues are at least 10.3 apart with normal vision in
  dark, and 6.3, 3.9 and 3.1 with protan, deutan and tritan vision (the
  last two are against the grey); in light 10.8, 5.0, 5.0 and 6.9. Every
  colour reaches 4.5:1 on the side pane and 3:1 on the worst surface (the
  glass over the opposite desktop, a hovered or selected row, the window's
  own background).

**A colour per category value.**
- **Which columns**: categories, text and yes-or-no columns with at most
  20 different values over all rows, unless every row has its own value
  (an ID column such as `sample`). Numbers and dates never: their charts
  stay in the type colour.
- **Which colours**: the plot style's "groups" (`docs/design/plot-style-plan.md`,
  ggsci's D3): category10 for the first ten values, then category20's
  paler ten for values 11 to 20. ggsci's category20 (read from its
  `R/palettes.R`) is the ten category10 colours followed by ten paler
  ones, so a value's colour is the same whether its column has 10 or 20
  values. Each colour is moved only as far as it needs to reach 3:1 on
  the panel (lighter in dark, darker in light), hue and chroma kept:

| Value | D3 | Dark | Light | Moved from D3, dark / light |
| --- | --- | --- | --- | --- |
| 1 | `#1f77b4` | `#59aaeb` | `#1f77b4` | 16.5 / 0 |
| 2 | `#ff7f0e` | `#fe8321` | `#b65802` | 0.8 / 17.0 |
| 3 | `#2ca02c` | `#4aba48` | `#03850c` | 8.1 / 8.4 |
| 4 | `#d62728` | `#fe7e72` | `#d62728` | 17.8 / 0 |
| 5 | `#9467bd` | `#be90ea` | `#8b5eb3` | 13.5 / 3.0 |
| 6 | `#8c564b` | `#d19689` | `#8c564b` | 21.6 / 0 |
| 7 | `#e377c2` | `#ec7fca` | `#b44c96` | 2.6 / 13.9 |
| 8 | `#7f7f7f` | `#a3a3a3` | `#737373` | 11.9 / 4.1 |
| 9 | `#bcbd22` | `#bcbd22` | `#767603` | 0 / 22.9 |
| 10 | `#17becf` | `#17becf` | `#027e8a` | 0 / 19.4 |
| 11 to 20 | `#aec7e8` `#ffbb78` `#98df8a` `#ff9896` `#c5b0d5` `#c49c94` `#f7b6d2` `#c7c7c7` `#dbdb8d` `#9edae5` | `#aec7e8` `#ffbb78` `#98df8a` `#ffa9a6` `#cdb7dd` `#deb5ad` `#f7b6d2` `#c7c7c7` `#dbdb8d` `#9edae5` | `#7c93b2` `#c3823f` `#5ca04e` `#d77473` `#9e89ad` `#af8880` `#bb7e99` `#909090` `#949347` `#609aa5` | dark 0 to 8.0; light 6.6 to 22.6 |

  In light, blue, red and brown are exactly as plotted and the rest
  close; in dark only the hue matches (the plot is drawn on white), so a
  group has the same hue in the panel and the plot, not always the same
  colour. In dark, a paler value stays at least 0.08 lighter than its
  partner (values 6 and 16 would otherwise meet).
- **Which order**: the order a default plot uses, so "treated" has the
  same colour as in a PubOmixR plot: a factor's levels, text sorted A to
  Z, FALSE before TRUE. For Python tables the column's own category order
  (PubOmixR is R only, so the match with plots doesn't apply there).
  Frequency order would match the list as shown but change whenever the
  data or a filter changes.
- **They stay put**: colours come from all rows, so a filter never
  recolours a value, and an active filter's value keeps its colour.
- **Above 20 values** (`leiden`'s 25 clusters): no value colours; the
  chart and bars keep the type's colour, with a note. A plot goes on past
  twenty (in "Dark 3" colours); the panel stops there to stay calm.
- **D3's eighth colour is grey**, so value 8 looks uncoloured, as it does
  in a plot.
- **Missing values are never coloured**; "N missing" stays as today.
- **The little chart** of a coloured column shows its values' colours,
  so it matches the folded list.
- **A dot before each value** in the folded list (8 points at the default
  size), like a plot's legend: a rare value's share bar can be a sliver,
  and the dot still shows its colour. The bars keep showing each value's
  share of all rows.
- **Table cells stay uncoloured** (recommended against): sorting and
  filtering already group the rows, and a colour in every cell of a wide
  table is noise.
- **Checks**: every value colour reaches 3:1 on the worst surface (3.0 to
  3.8; the paler ten in light reach 2:1, being paler by design, with the
  name and the dot beside them). Neighbouring values, with normal, protan,
  deutan and tritan vision: 13.0, 7.3, 5.0 and 5.3 apart in dark; 11.9,
  6.4, 4.6 and 2.8 in light; a value and its paler partner at least 8.0.
  Any two of the ten can come close for colour-blind readers (down to 1.2
  to 2.6): D3 isn't built for colour blindness, and ten colours can't all
  be kept apart; each value's name is always written beside it.
- The alternative (question 20): a quiet set made like the file colours
  (ten hues at chroma 0.08, one lightness). It is calmer but means nothing
  outside the panel, and at one lightness green and red neighbours come
  out 0.6 apart with deuteranopia.

**States**, in both themes: a row pointed at gets the 7% wash; a value
pointed at, 8%; the column selected in the table is raised (Juanjose's answer
7); a hidden column's badge and chart drop to 40% and its name to muted;
a value that is the active filter is raised under a "column = value ×"
chip and keeps its colour; keyboard focus is the accent ring. At
Interface sizes 12, 14 and 18 the badge is the small size, the chart is
3n wide and n high (42 × 14 at the default; today a fixed 44 × 14), and
the dot n − 6.

**What changes in the code**, in plain words:
- The daemon (`crates/daemon/src/tables.rs`, R and Python): with the
  summaries, each column with at most 20 different values over all rows
  also sends those values in a plot's order. A factor's levels cost
  nothing; for text columns this adds one count over the whole column,
  not just the filtered rows. `ColumnSummary` gains `levels`.
- `app/src/look.rs`: the type colours and their badges, and the twenty
  value colours, in both themes.
- `ui.rs` (`column_row`): the badge, chart, histogram, bars and dots take
  them; a column's colours are worked out once from `levels` and kept for
  the table.

**Decision this changes**: `editor-and-kernels.md`, Data explorer,
gains after "…type badge (num, int, str, cat, bool, date, other), name,
sparkline…": "Each type has its colour (Juanjose, 2026-11-26): numbers teal
(int paler), text lavender, categories pink (bool paler), dates amber,
anything else grey, on the badge, the sparkline and the folded
histogram. A category's values (a factor's levels, or text with at most
20 values sorted A to Z, or FALSE and TRUE) take the plot style's D3
colours in that order (category20's paler ten for 11 to 20), worked out
from all rows so filters never recolour, with a dot before each like a
legend; columns with more than 20 values or one value per row, missing
values and table cells take no value colour." This also takes the accent off the badges and charts, in line
with answer 7 (the accent only for the main button, focus and links).

**Risks.**
- **Too much colour in a dense panel**: most tables are mostly numbers,
  so mostly teal; value colours are small marks, and the panel keeps one
  colour per row except a coloured column's chart.
- **One colour, two meanings**: pink is a figure on a file icon and a
  category on a badge; blue is "control" in one column and "F" in the
  next, as in plots, where each column is its own legend.
- **Colour alone**: every badge has its word, every value its name, and
  the D3 colours aren't safe for colour blindness.
- **A plot of filtered data** drops unused levels and can shift its
  colours; the panel keeps the whole column's.
- **Above 20 values the panel and a plot differ**: the plot goes on in
  "Dark 3" colours, the panel keeps the type's colour.

## Order of building

Each step is one small change Juanjose can open and check in a build of
Sandhill (built only when Juanjose asks). Every step is a commit of its
own and needs only the steps before it. The main window comes first
(1 to 9), then every other surface (10 to 17), then text (18 to 22),
then icons (23 to 29).

1. **Pane buttons on reach** (D). Check: move the pointer over each bar;
   collapse, fill and maximize a pane and see its buttons stay. Built,
   then taken back: Pane size buttons always show (Juanjose, 2026-11-26, after trying them hidden until reached: the hidden buttons' room read as an empty gap).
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
    bars, ⋮ always shown (Juanjose, 2026-11-26), empty results. Check: filter
    a table to nothing.
16. **In-editor tools and guided work**: the find bar, outline, diffs and
    file history, the cell toolbar on reach, the Guide's and Explore's
    empty states, and the agent's steps in a cell (A). Check: each tool
    once.
17. **Motion for all of these**, with E's one helper: menus and popups
    open and close, cards rise, notices slide up. Check with Reduce
    Motion on and off.
18. **Text roles in `look.rs`**, at today's sizes: every `small()`,
    `tab_text()` and `chrome()` call moved to its role, every size given
    as a closure, both `tiny()` helpers gone, and the system fonts named
    `system-ui` and `ui-monospace`. Nothing should look different but
    the system font's own spacing. Check: change General's Interface
    size while a project is open; tabs, tooltips and Welcome's titles
    follow at once.
19. **The scale and the new defaults**: the sizes, line spacing and
    weights of each role, defined from the Interface size itself (body is
    n, label n − 1 …); row, strip and tab heights rebased on 15 (row = 28
    + (n − 15)), not on the default, so they shrink by one at the new
    default of 14 (changing `DEFAULT_SIZE` alone would change nothing);
    interface and code 14 by default; a saved 15 moved to 14 once. Check: Welcome, a card, the device menu,
    the panes, at Interface sizes 12, 14 and 18; an old settings file
    with 15 shows 14, one with 17 keeps 17, and 15 chosen afterwards
    stays.
20. **Documents** (the small change in our vendored nsh-base): 1.5
    spacing, 14 in side panes and 15 in the editor with the 72-character
    cap, headings that follow the size, code one point under the text,
    Help's title once. Check: a reply, Help and a notebook text cell at
    Interface sizes 12, 14 and 18.
21. **Digits**: fixed-width digits in columns and counters, one duration
    format and one file-size format, the Data Explorer's cells in the
    interface font. Check: Files' sizes, a running "Working for …", a
    filtered table.
22. **Code everywhere**: one code size and font for the editor, notebook
    cells, outputs, the Console and the Terminal (the Terminal follows
    General's code font); completion items at the code size, their
    documentation and the hover box as reading text at 13, the
    signature hint one point under the code size. Check: a script, the
    Console, the Terminal and completion at code sizes 12, 14 and 18,
    with SF Mono and another installed font.
23. **The icon generator**: how each icon is painted in
    `registry.json` and the check that fails on mixed line widths; the
    new and redrawn icons (the file and folder colours are step 29).
    Nothing in the app changes yet. Check: `preview.html` in both
    themes.
24. **Vector control icons and their sizes**: `icons.rs` draws control
    icons with `svg()`, the line written for each size; the icon roles,
    `icon_gap()` and the line in `look.rs`; every `ICON`,
    `ICON_SMALL`, `ICON_LARGE` and number size moved to its role.
    First check that an icon's colour changes under the pointer on
    screen. Check: the window at Interface sizes 12, 14 and 18; icons
    grow with the text, and their lines stay one weight.
25. **One button, one rule for states**: one icon button, one close
    button, chevrons in their slot, ticks, picked checks in the text
    colour, a real disabled state. Check: point at, press, turn on and
    disable buttons in the pane bars, the message box and Welcome, in
    dark and light.
26. **The pane buttons and the title bar**: the new pane-height icons,
    the layout toggles' family, the three groups, the theme in the ☰
    menu (as question 16 decides), the round +. Check: collapse, fill,
    restore and maximize a pane; hide and show each column.
27. **One icon, one meaning**: every swap in the table above. Check:
    each place it lists.
28. **File pictures beside text**: 14 in file tabs and project capsules,
    6 from their names. Check: the title bar with several projects open.
29. **File and folder colours**: the families in `catalog.json`, the `FAMILIES`
    table and its checks in `build.py`, logos in two shades, folders as
    question 18 decides, the light versions painted from the light
    column; `MAPPING.md`, `README.md` and `vendor/libraries.json` say
    colour comes from the family. Check: Files with a bulk RNA-seq, a
    single-cell and a mixed project, Git's changes and Welcome's Recent,
    in dark and light, over a dark and a light desktop.
30. **Levels from the daemon** (needs only step 15, already built): R's
    and Python's table summaries send each column's values in a plot's
    order (at most 20, over all rows). Check: a factor, a text column, a
    logical and a 25-value column; filter the table and see the levels
    unchanged.
31. **Data Explorer colours**: the type colours on badges, charts and
    histograms; the value colours, their dots and charts, as question 20
    decides; the states. Check: a DESeq2 results table, a sample sheet
    and single-cell metadata in dark and light at Interface sizes 12, 14
    and 18; filter to a value, hide a column, select a column.

## How each is tested

- Every step: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`
  and `cargo test` inside `app/`.
- Tests in `app/src/agents/chat/tests.rs`: the plain words of each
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
  spacing and weight at Interface sizes 12, 14 and 18; that nothing is
  under 10; that document headings stay larger than the text under them
  at every size; that code inside reading text ignores the code size;
  that a 15 saved before the update becomes 14 once, a 15 saved after
  it stays 15, and a saved 17 stays 17; that durations
  and file sizes have one format each. A check that no text in
  `app/src` sets a size or a font of its own outside `look.rs`.
- Icons (steps 23 to 28): in `build.py`, the check that every stroked
  icon has one line width on its group and that `registry.json` says
  how each is painted. In `app`, tests that the line written into
  an icon is 1 point at Interface sizes 12 to 14 and 1.5 at 15 to 18
  for every icon size from 10 to 36, that filled icons are left alone,
  that every icon role is a whole point and at least 10, and every
  button at least 20; a check that no code outside `look.rs` gives an
  icon a number for its size; and headless screen tests that the title
  bar's buttons come in their three groups and each pane's buttons show
  the right icons when it is split, collapsed, filled and maximized.
- File and folder colours (step 29): in `build.py`, the checks listed
  under "File and folder colours" (every icon has a family; contrast on
  every surface; families apart with each colour-vision difference;
  emblems on their bodies), run on every build; and a test that the
  generated files' colours are exactly the family colours and their
  shades. In `app`, `files_and_folders_get_todays_icons` still
  passes (each kind keeps its icon).
- Data Explorer colours (steps 30 and 31): daemon tests with a real R
  and Python kernel that levels come in a factor's order, text A to Z,
  FALSE before TRUE, none above 20 values or for a column with one value
  per row, and the same with a filter on. In `app`, tests that values 1
  to 20 get the listed colours in both themes and 21 gets none; that
  every type and value colour reaches 3:1 on the panel's surfaces and
  every badge word 4.5:1 on its tint; and that a date, a number and a
  missing value never take a value colour.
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
Q-H), each under the drawing it is about. Questions 9 to 12 were superseded
by Juanjose's instruction of 2026-11-26 ("forget about the previous font
setting … Optimize all the fonts"). Questions 13 and 14 (Text) are on
`docs/design/ui/look-refresh/text-page.html`, tagged Q-A and Q-B there.
Questions 15 to 17 (Icons) are on
`docs/design/ui/look-refresh/icons-page.html`, tagged Q-A to Q-C there.
Questions 18 and 19 (file and folder colours) are on
`docs/design/ui/look-refresh/file-colours-page.html`, tagged Q-A and Q-B
there; they replace question 15's answer. Questions 20 and 21 (Data
Explorer colours) are on
`docs/design/ui/look-refresh/data-colours-page.html`, tagged Q-A and Q-B
there.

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
      plot link) before the switch, with the rest afterwards.
7. **How a selected row looks** (Welcome's sidebar, lists):
   1. Filled with the accent, as today.
   2. **Recommended:** raised and neutral, like the picked tab; the
      accent stays for the one main button, focus and links.
8. **What floats** (menus, dropdowns, popups, cards, notices, tooltips):
   1. As today: several mixes of colour, edge and shadow; in dark,
      darker than the pane under them.
   2. **Recommended:** one shared surface, lighter than the panes in dark,
      with one edge and one shadow.
9. to 12. *Superseded* (Juanjose, 2026-11-26): the type scale, line spacing,
   fixed-width digits and code beside text were asked as a menu of
   options; Juanjose asked instead for one optimized design (the Text
   section).
13. **The default text size** (General's Interface size; code follows
    the same choice):
    1. **Recommended:** 14, as drawn: one point above the Mac's own 13,
       denser panes, reading text 14 in side panes and 15 in the editor.
    2. 15, as today: the same design one point larger everywhere.
14. **The text design**:
    1. **Recommended:** build it as drawn.
    2. Change something (say what in a note).
15. **How loud file and folder icons are** (answered "quieter", then
    superseded by questions 18 and 19):
    1. **Recommended:** quieter, same art: every shape and colour family
       kept, the colours softened to about 60%.
    2. As today.
    3. One colour: grey like the controls, colour only on the folders'
       emblems.
16. **The title bar's right end**:
    1. **Recommended:** six buttons in three groups (Home · the three
       layout toggles · search and menu); the theme moves into the ☰
       menu and stays on General.
    2. Seven, in three groups: the theme stays, beside Home.
17. **The icon design**:
    1. **Recommended:** build it as drawn.
    2. Change something (say what in a note).
18. **How folders are coloured**:
    1. **Recommended:** one quiet folder for all, its emblem in the
       family's colour; data, project and other folders grey.
    2. Each folder in its family's colour.
19. **The file and folder colours**:
    1. **Recommended:** build them as drawn.
    2. Change something (say what in a note).
20. **Which colours category values use in the Data Explorer**:
    1. **Recommended:** the plot's colours (D3, moved only as far as
       3:1 needs), in a plot's order, so a group matches a default
       PubOmixR plot.
    2. A quiet set made like the file colours, not tied to plots.
21. **The Data Explorer colours**:
    1. **Recommended:** build them as drawn.
    2. Change something (say what in a note).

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
   or maximized). Changed after building: Pane size buttons always show (Juanjose, 2026-11-26, after trying them hidden until reached: the hidden buttons' room read as an empty gap).
4. **An empty Variables pane or Console:** the project's default kernel
   by name ("Start R 4.6.2 · Ark") and Choose Kernel….
5. **Motion:** the picked tab slides, popups open with a soft spring,
   and the steps fold and unfold smoothly. Numbers do not count up.
6. **When:** everything after the switch, in the order above.
7. **Selected rows:** raised and neutral, like the picked tab; the
   accent stays for the one main button, focus and links.
8. **What floats:** one shared surface, lighter than the panes in dark,
   with one edge and one shadow.
9. **Questions 9 to 12** (a cautious tuning of the text): superseded.
   Juanjose said on 2026-11-26: "forget about the previous font setting,
   including the code font size. Optimize all the fonts", which gave the
   one optimized design in "Text".
13. **The default text size:** 14, as drawn (code follows it).
14. **The text design:** build it as drawn.
15. **File and folder icons:** quieter (the same drawings, softer colours).
    Juanjose also asked "Can the file or folder icon colors be optimized?"
    (2026-11-26): superseded by questions 18 and 19 ("File and folder
    colours" under "Icons").
16. **The title bar's right end:** six buttons, the theme switch in the ☰
    menu.
17. **The icon design:** build it as drawn.
18. **How folders are coloured:** one neutral folder for all, with the
    family's colour on its emblem.
19. **The file and folder colours:** build them as drawn. Each recoloured
    logo was checked against its owner's published rules (2026-11-26), and
    Juanjose answered: "Own drawings where the rules are strict or unclear."
    Sandhill draws its own icons for Jupyter notebooks, Word, PowerPoint,
    Quarto and Snakemake files (and the notebooks folder), using no part
    of their owners' logos; Python, R, Git and Markdown keep their marks
    with the credit their owners ask for (`vendor/NOTICE.txt`). Built in
    step 29.
20. **Which colours category values use:** left unanswered; Juanjose chose
    "as drawn" for the whole design, and the drawing uses the plot's D3
    colours, so that is what is built.
21. **The Data Explorer colours:** build them as drawn (Juanjose, 2026-11-26).
