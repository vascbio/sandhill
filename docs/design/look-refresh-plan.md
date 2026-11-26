# Look and feel refresh (Sandhill Next)

Juanjose, 2026-11-26. Status: **plan for Juanjose to approve or change.** Design
only: nothing is built, and `docs/decisions/` changes only once Juanjose
approves. Drawings in light and dark, with the questions below on them:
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
| Popups open with a soft spring | **Possible now** for popups Sandhill draws (their starting and ending looks, `ease_spring`). **Not possible** for right-click menus: those are the Mac's own menus |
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
  "5-hour limit: 69% left · resets in 2h 40m", for the conversation's own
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
  and close with a fade; right-click menus are the Mac's own and stay as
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

## Order of building

Each step is one small change Juanjose can open and check in a build of
Sandhill Next (built only when Juanjose asks). Every step is a commit of its
own; none needs the next.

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
