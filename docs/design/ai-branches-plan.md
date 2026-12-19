# Conversation branches in the AI pane, after KokonutUI

2026-12-18 · A plan, answered the same day: C, and A to every other
question, every recommendation (section 14). Drawn against `main` at
`8c74565a`. The questions are Q1510–Q1517. Pictures, two short clips,
KokonutUI's own pictures (with its licence) and the questions page are
in `docs/design/ui/ai-branches/`.

Juanjose asked: "加入kokonutUI里面的AI Conversation Branches功能" (add
the AI Conversation Branches feature from KokonutUI).

Words used here:
- A **version** is one way a conversation went from one of your messages
  on. KokonutUI calls versions "branches". When you edit a message, the
  conversation as it was and the conversation with the edited message
  are two versions, and you can go back and forth between them
  (‹ 1/2 ›).
- **Switching** means showing another version.
- The **agent's memory** is what Claude Code or Codex has read in this
  conversation. Each version has its own memory.

## 0. In short

- **What it is.** Today an edited message replaces the old one. Its
  reply and every turn after it are taken out for good (E3 A, "no copy
  is kept"). With versions, nothing is thrown away:
  - an edited message becomes version 2 of that message, and version 1
    stays;
  - an answer asked again (Ask Again) becomes a version too;
  - ‹ 1/2 › under the message switches between them;
  - KokonutUI also draws a small map of every version beside the
    conversation, which you can point at and click.
- **The agents allow it, but neither switches inside one
  conversation.** Both Claude Code (2.1.353) and Codex (0.179.0) can copy
  a conversation up to a message into a new one and leave the original
  as it was:
  - Claude Code: `--fork-session` and `/branch`;
  - Codex: `thread/fork` through a chosen turn.

  So each version is its own agent conversation, and a switch resumes
  another one. A switch sends nothing. The first message after a switch
  may cost more than usual, because the agent reads that version's
  history again (section 4).
- **What a switch can't undo:** the R or Python session (its variables,
  plots and loaded data), files written by code the agent ran, Guide runs,
  the project notes, and anything sent to the lab server. Only the files
  the agent changed with its own edits, which Sandhill records for the
  turn's file card, can follow a version (option B and C).
- **Three options**, simplest to fullest:
  - **A. Versions.** Edit and Ask Again keep the old version, and
    ‹ 1/2 › switches between versions. Files stay as they are, and a
    line says so.
  - **B. A, and files follow the version.** A switch first asks, in the
    row, whether to put back the files as the other version left them,
    with the box ticked.
  - **C. B, and KokonutUI's map.** A thin column at the conversation's
    right draws every version. Pointing at a dot shows that message, and
    clicking it switches. "2 versions" shows in the title row.
- **Recommended: C.** It is the KokonutUI feature he asked for, and it
  keeps files consistent with the version shown. The map takes 52 points
  only in a conversation that has versions.
- Every option changes settled decisions, each named in section 9:
  - E3 A (no copy is kept), and the red Edit question;
  - Q1301 (Try again only on a failed latest turn), because of Ask Again;
  - History's row, which gains "2 versions";
  - C also changes the 20-point right side (Q1382, Q1385) while the map
    shows.
- **Nothing has been tried with the real agents.** The last question
  (Q1517) asks for a trial first, as E5 did for Edit.

## 1. What was looked at

- **KokonutUI's "AI Conversation Branches"**
  (`components/kokonutui/ai-branches.tsx`, version 1.1.0 of 2026-10-21):
  - read from its source at kokonut-labs/kokonutui `0a991d4`, MIT;
  - its docs page (`kokonutui.com/docs/ai`);
  - pictured and filmed on its own demo page in a headless browser with
    a throwaway profile;
  - nothing of its paid Pro set was used.
- **Sandhill's code:**
  - `crates/daemon/src/chats.rs` (how a conversation is saved);
  - `crates/daemon/src/terminal/codex/mod.rs` (Codex's start, resume
    and fork);
  - `app/src/agents/take_out.rs` and `rewind.rs` (Edit, Edit and
    Resend, Remove);
  - `app/src/agents/view.rs` and `history.rs`;
  - `context_panel.rs` (Continue as new).
- **The agents installed on this Mac,** read and never run:
  - **Claude Code 2.1.353:** its documentation pages on sessions,
    checkpointing, the command line, commands, hooks and prompt caching,
    and the words in its program;
  - **Codex 0.179.0:** its app-server README and its protocol's source
    at `rust-v0.179.0`, and the words in its program.
- **Earlier plans and decisions:**
  - `docs/design/agent-stop-edit-plan.md` (E1–E5, and Claude Code's
    rewind by keys);
  - `docs/design/ai-pane-kokonut-plan.md` (sections 5 and 6 left
    branches out because of E3 A);
  - `docs/decisions/agents.md` and `docs/decisions/look.md`.

## 2. KokonutUI's Conversation Branches

Its page says: "A chat where editing a message starts a new branch. A
small tree beside it shows every version, and you can jump between them."
Its pictures are in `kokonutui/` (`kk-light.jpg`, `kk-hover-*.jpg`,
`kk-edit-*.jpg`, `kk-next-*.jpg`), and the clip `kk-switch-*.webm` shows
a switch.

**What it does**
- Each message knows the message before it. Two messages after the same
  message are two versions, siblings.
- **Edit** is a pencil under your message, shown while the pointer is
  over it. The bubble turns into a box in place holding your words, with
  the line "Sending starts a new branch", then Cancel and Send.
  - Return sends and Escape cancels.
  - The edited message is added beside the old one with a new reply, and
    shows at once.
  - Editing the first message starts a second first message.
- **‹ 1/2 ›** shows under your message only when it has versions:
  - the arrows are faded at either end;
  - the count is small, in a fixed-width font;
  - it shows only under your messages, never under replies.
- KokonutUI has no "ask again" for a reply: only an edited message makes
  a version.

**How it looks**
- The conversation sits in a card: 460 high, at most 576 wide,
  16-point corners, with a faint ring. The card's top row has the title
  and "3 branches", counting the conversation's ends.
- The map is a column at the right, 76 wide (92 on wider screens), with
  a hairline at its left and a faint grey wash. It holds a small tree:
  - one row for each step down, 30 apart;
  - one lane for each version, 18 apart;
  - the first version keeps its parent's lane, and the others go right;
  - a straight line within a lane, a curve into another lane.
- In the tree:
  - your messages are hollow dots and replies are filled dots;
  - the version shown is drawn violet and thicker, the others light
    grey;
  - pointing at a dot makes it 1.45 times larger and shows a small card
    at its left ("You asked" or "Reply", and the first three lines);
  - clicking it shows that version.
- Your messages are grey bubbles at the right, and replies are plain
  text. Pointing at a message tints it violet.

**How it moves**
- The messages that change slide 18 points sideways with a fade, over
  0.28 s. They come from the side of the version's lane.
- The lit path draws in over 0.4 s, and new dots grow in.
- With Reduce Motion everything lands at once.
- Its demo reply types in a few words at a time behind a pulsing caret.
  Sandhill would not take that: its replies come as the agent writes
  them, and nothing loops.

## 3. What Sandhill does today

- **Edit** under any of your messages asks in place: "Edit this message?
  It and its reply leave the conversation."
  - The tick to put back the files is ticked.
  - The line "Code it ran in your R or Python session stays…" follows.
  - Then Cancel, and a red **Edit**.
  - Confirming takes that turn and every turn after it out of the
    conversation and out of the agent's memory. The message goes back in
    the box, and nothing of the old turns can come back (E2 A, E3 A,
    E4 A).
  - Picture: `now-edit-light.jpg` and `now-edit-dark.jpg`.
- **Edit and Resend, and Remove** do the same for a stopped turn (E1 B).
- **Continue as new** (Codex only, in the context panel) copies the
  whole conversation into a new one. Sandhill already asks Codex for
  this copy (`thread/fork`), so part of the machinery a version needs
  exists.
- **History** shows one row per conversation.

## 4. What each agent allows (read, not run)

| | Claude Code 2.1.353 | Codex 0.179.0 |
|---|---|---|
| Copy a conversation up to a message | `claude --resume <session> --fork-session` copies the whole history into a new session; Sandhill then takes the later turns out of the copy by its rewind menu's keys, as Edit does today. `/branch` does the same inside the running Claude Code, which then writes to the copy. | `thread/fork` with `lastTurnId` (stable) copies the thread through that turn into a new thread. `beforeTurnId` (experimental) copies up to a turn, and was tried at 0.178.0 (E5). |
| The original stays | Yes: "Forking with `--fork-session` or `/branch` copies the history into a new session ID, leaving the original unchanged." | Yes: "forks are new threads"; the source thread is untouched. |
| Show a version again | Start Claude Code with `--resume <that session>`, or `/resume`. One Claude Code shows one session at a time. | `thread/resume` with that thread. Each conversation already has its own. |
| Remove a version | Nothing to call. Sandhill stops listing the session; Claude Code keeps its own copy until its clean-up, about 30 days by default. | `thread/archive` (kept in Codex's archive) or `thread/delete`. |
| What a switch costs | Nothing is sent. On the next message the version's whole history is read again; after its cache has lapsed it is written to the cache again (below). | Nothing is sent. On the next message Codex sends the version's history; its documentation gives no cost. Its "prompt-cache reuse" for forks cannot be used with a chosen turn. |

The agent's memory on a switch: each version is a separate conversation
for the agent, so on a switch the agent knows only that version. Nothing
of the other version leaks in, and nothing needs to be taken out.

The cost, in plain words: an agent keeps what it has just read in a
short-lived store, the **cache**, which makes the next message cheaper.
- Claude Code keeps it for 1 hour on a Claude plan within its usage, and
  for 5 minutes with usage credits, an API key or a cloud provider.
- After that, the next message pays to store the whole conversation
  again. Claude Code's own example is a 182,340-token conversation
  resumed after 90 minutes: about $1.14 at API prices, or a share of the
  plan's usage on a plan.
- An airway analysis of a few turns is a small fraction of that.
- Claude Code tells a session's start how many tokens it holds and the
  estimated cost (since 2.1.251). Sandhill could show that on the switch
  in a later step; it is not in these options.

Making a version, step by step:
- **Codex:**
  1. `thread/fork` through the turn before the edited message. Editing
     the first message uses `thread/start`, a new thread.
  2. Send the edited message.
- **Claude Code:**
  1. Start a second Claude Code with `--resume` and `--fork-session`. Its
     "allow for this session" answers don't carry over, so it may ask
     again.
  2. Take the turns from the edited message on out of the copy, by the
     rewind menu's keys ("Restore conversation", with Sandhill putting
     files back itself, as today).
  3. Send the edited message at once.

  Because a message is sent after the rewind, Claude Code keeps the
  rewind when it starts again. The problem that made Sandhill take a turn
  out again at each start (section 15 of the stop-edit plan) does not
  come up for a version.
- **Ask Again** is the same as Edit with the same words.

Not tried:
- whether Claude Code's rewind menu offers the earlier messages in a
  `--fork-session` copy as it does in the original;
- Codex's `lastTurnId` on Sandhill's threads at 0.179.0.

Q1517 asks for a trial with the real agents, signed in by him, before
building.

## 5. Files and the R or Python session

**What follows a version (B and C only).** Only the files the agent
changed with its own edits follow a version: Codex's file changes, and
Claude Code's Edit and Write. Sandhill records each such change for the
turn's file card.
- On a switch, B and C ask in the row first: "Show version 1 of this
  message?" with "Also put fit.R back as version 1 left it (+1 −1)",
  ticked.
- Sandhill then:
  1. puts back the shown version's own changes after the message,
     newest first;
  2. applies the other version's changes. This step is new: today
     Sandhill only takes changes out, never puts them in again.
- Both happen only where each file is still as the shown version left
  it. A file changed since then (by hand, or by code) is named and left
  as it is. This is the rule Edit follows today (E4 A).
- A notebook cell changed through Sandhill goes back in that cell, as
  Edit does today.

**What a switch can't undo, in every option:**
- **The R or Python session:** variables, loaded data, fitted models,
  plots drawn and packages installed. The session belongs to the
  project, not to a version. After a switch, R still holds whatever
  either version's code made.
- **Files written by code the agent ran** (R, Python, the shell; Codex
  often edits with the shell). Sandhill never recorded them, so it can't
  move them.
- **Guide runs and their results**, History and Methods in a Guide, and a
  figure added to a report.
- **The project notes.** They belong to the project. A section added
  from version 2 stays when version 1 shows.
- **Anything outside this Mac:** a pipeline started on the lab server, a
  job, a download.

Every option says this plainly:
- **A:** after a switch, a line under the arrows says "Files stay as they
  are: fit.R still has version 2's change."
- **B and C:** the question's line says "Code either version ran in your
  R or Python session stays: its variables, plots and the files that code
  wrote."

## 6. Saving and showing

- **Saving.** Each version is a conversation of its own in the project's
  `.sandhill/agents/` folder, as today:
  - its own agent conversation (Claude Code session or Codex thread), its
    chat and Sandhill's copy of the agent's own record;
  - a new version also notes, once, which conversation and which message
    it came from;
  - which version was shown last is kept on this Mac.

  This keeps today's rule for copying conversations between Macs (the
  longer copy is the newer) unchanged. A version made on another Mac
  arrives with its note and joins its conversation there.
- **History.** One row per conversation, the version shown last, with
  "2 versions" before its state (`history-*.jpg`).
  - Opening it opens that version.
  - A search finds words in any version and opens the version they are
    in.
  - Removing the conversation from History removes all its versions.
- **Notes.** The project notes don't change with a switch. When an agent
  reads the notes at the start of a new conversation, they are the same
  notes whichever version was shown.
- **A conversation opened again** after Sandhill restarts opens on the
  version shown last, and the arrows still switch.
  - Each version's agent conversation is resumed only when that version
    is shown.
  - Before Claude Code goes on, Sandhill puts its own copy of the session
    back if Claude Code has cleaned its own away (as it does for any
    conversation today).
- **Continue as new** copies the version shown.
- **The disk.** Each version keeps its own copy of the history before the
  message where it parts. This is small for chat, and the size of the
  agent's own record (often a few megabytes) for long conversations.

## 7. Edge cases

- **While a turn runs or waits for you.** The arrows, the map's dots,
  Edit and Ask Again are faded, with "Stop the turn first, or let it
  finish" when pointed at. A switch never leaves a version working out of
  sight.
- **A version made before Sandhill restarted.** It stays, and showing it
  starts its agent again: Codex resumes its thread, Claude Code its
  session.
- **Many versions.**
  - The arrows read ‹ 3/12 ›.
  - Each message where versions part has its own arrows.
  - The map gains a lane for each version. Two lanes fit its 52 points;
    from three it widens to at most 88 points, then scrolls sideways.
  - KokonutUI's count in the title row counts the conversation's ends.
    Sandhill would say "3 versions" the same way.
- **Removing a version.** Remove Version… in the conversation's actions
  (⚙) asks in the row: "Remove version 2 of this message?", "This
  message, its reply and the turns after it leave the conversation, which
  shows version 1 again. Files stay as they are." Then Cancel, and a red
  Remove (`remove-*.jpg`).
  - The version's folder goes.
  - Codex archives its thread. Claude Code's own copy stays until its
    clean-up.
  - The last version can't be removed this way; removing the conversation
    from History is as today.
- **Stop, then Edit and Resend.** The stopped turn stays as version 1, and
  the message sent again is version 2. Remove after Stop still takes the
  turn out, as today, since nothing is asked again.
- **Editing the first message.** A version with a new first message. The
  map draws a second start, as KokonutUI does.
- **Two Macs.** Each version is a separate conversation folder, so copying
  them is today's rule. Two people making versions of one conversation on
  two Macs at once get two versions, never one overwritten.

## 8. The options

All three keep every feature of today's AI pane. They differ in what a
switch does to files and in KokonutUI's map. Each was drawn in a test app
(section 10), in Light and in Dark.

### A. Versions

- **Edit** under your message turns the bubble into a box in place, as
  KokonutUI does: your words, "Sending makes version 3. Versions 1 and 2
  stay. Files stay as they are.", then Cancel and Send in ink
  (`a-edit-*.jpg`). Nothing leaves the conversation, so it asks nothing
  first, and nothing is red.
- **‹ 2/2 ›** under the message where versions part (`a-pager-*.jpg`). A
  press shows the other version at once. The messages that change slide
  14 points from the arrow's side and fade in, over about 0.2 s on
  Sandhill's soft spring, and land at once with Reduce Motion
  (`a-switch-*.webm`).
- After a switch, a line under the arrows says "Files stay as they are:
  fit.R still has version 2's change." (`a-switched-*.jpg`).
- **Ask Again** (↻) beside Copy and Send to Message Box, under the latest
  reply only: "Ask Again: this answer stays as version 2"
  (`again-*.jpg`).
- History shows one row with "2 versions" (`history-*.jpg`).
- Plain, but a switch can leave the files from the other version. The
  analysis then reads files that don't match the conversation shown.

### B. A, and files follow the version

- As A. A switch first asks in the row: "Show version 1 of this
  message?", ticked "Also put fit.R back as version 1 left it (+1 −1)",
  the line on what stays, then Cancel and **Show Version 1** in ink
  (`b-ask-*.jpg`). Nothing is red: nothing is lost.
- Escape is Cancel. With no recorded file to move, it doesn't ask and
  switches at once.
- The tick names every file, as Edit's does today.

### C. B, and KokonutUI's map (recommended)

- As B, plus the map: a column 52 points wide at the conversation's
  right, only while the conversation has versions (`c-rail-*.jpg`).
  - It has a hairline at its left and the tray's faint wash.
  - Hollow dots are your messages and filled dots are replies.
  - The version shown is drawn in ink (black in Light, white in Dark),
    not KokonutUI's violet, by Sandhill's rule for colour. The others
    are a faint grey.
- Pointing at a dot shows KokonutUI's small card: "You asked" and the
  message's first lines (`c-hover-*.jpg`). Clicking it asks as B does,
  then switches (`c-switch-*.webm`).
- "2 versions" in the title row.
- In a narrow pane (under 400 points), the map moves into a popup from
  "2 versions" in the title row, so the conversation keeps its width
  (`c-popup-*.jpg`; Q1514).
- Editing in place is as in A (`c-edit-*.jpg`).

What the map costs: in the test window (1650 × 962) the AI pane is 494
points wide. The map takes 52, and the conversation's text goes from 454
to 402 points wide. Only conversations with versions lose that width.

### Recommendation

**C.**
- It is the KokonutUI feature he asked for: the map and the arrows
  together.
- It keeps the files with the version shown, so R reads the fit.R that
  the conversation on screen made.
- It never removes anything without asking, and it says plainly what a
  switch can't undo.

If the map feels like too much in the narrow pane, B is the same without
it.

## 9. The settled decisions each option changes

| Settled decision | A | B | C |
|---|---|---|---|
| E3 A, "no copy is kept (no Edit in a Copy)", "a turn taken out can't come back" (agents.md, 2026-12-16) | Changed: the old version stays | Changed | Changed |
| The Edit question and its red Edit (E2 A's words, agents.md) | Changed: Edit opens the box in place, and nothing is red | Changed | Changed |
| E1 B: after Stop, Edit and Resend takes the turn out | Changed: the stopped turn stays as version 1 (Remove unchanged) | Changed | Changed |
| Q1301: Try again only on a failed latest turn, and the KokonutUI plan's "Retry under every reply" not borrowed | Ask Again under the latest finished reply (Q1511) | Same | Same |
| The KokonutUI plan's section 6: "Branches with arrows between versions" not borrowed | Borrowed | Borrowed | Borrowed, with the map |
| History's rows (agents.md) | "2 versions" before the state, one row per conversation (Q1515) | Same | Same |
| E4 A: files put back, ticked | Kept for Edit; a switch moves no file | Also asked, ticked, on every switch | Same as B |
| Q1382, Q1385: the conversation 20 points from the pane's sides | Unchanged | Unchanged | The map takes the right side while a conversation has versions; a popup in a narrow pane (Q1514) |
| look.md: colour for meaning only, motion about 0.2 s on the soft spring, nothing loops, Reduce Motion lands at once | Followed (the slide) | Followed | Followed: the path in ink, not violet |

## 10. How the drawings were made

Made up for the pictures:
- A test app with its own home and test daemon, the Codex stand-in (a
  scratch copy with three turns written for this) and a stub Claude Code.
- The project "airway" with GEO's GSE52778 samples: eight samples, four
  donors, untreated and treated with dexamethasone.
- Two conversations with the same first message ("Load the airway
  samples and check the design") and different second messages:
  - "Fit DESeq2 with ~ dex";
  - "Fit DESeq2 with ~ cell + dex, so each donor is its own baseline".
- Uncommitted trial code (`SANDHILL_BR=a|b|c`) treats them as versions 1
  and 2 of one conversation:
  - nothing was copied from the agent or switched in it;
  - the questions do nothing;
  - the stand-in only reports its file changes, so fit.R was never
    changed.
- The replies' words are the stand-in's, not a real fit.
- Pictures: the check aid's `shot-views`, cropped to the right column.
- Clips: still images at 14 steps of the spring's slide, joined at 60
  frames a second. The slide is the real one, held at each step.
- KokonutUI's clip was filmed from its own demo page.

| Picture | Shows |
|---|---|
| `now-edit-*.jpg` | Today: Edit asks, and its red Edit takes turns out |
| `a-pager-*.jpg` | A: ‹ 2/2 › under the message |
| `a-edit-*.jpg`, `c-edit-*.jpg` | Edit in place, without and with the map |
| `a-switched-*.jpg` | A after a switch: "Files stay as they are" |
| `a-switch-*.webm` | A's switch, with the slide |
| `again-*.jpg` | Ask Again under the latest reply |
| `b-ask-*.jpg` | B and C: the switch asked, with the files ticked |
| `c-rail-*.jpg` | C: the map, version 2 in ink |
| `c-hover-*.jpg` | C: pointing at a dot |
| `c-switch-*.webm` | C: asked, then the switch and the map |
| `c-popup-*.jpg` | C in a narrow pane: the map in a popup |
| `history-*.jpg` | History: one row, "2 versions" |
| `remove-*.jpg` | Removing a version, asked in the row |
| `kokonutui/kk-*` | KokonutUI's own, with its MIT licence |

## 11. How it would be built (if C)

1. **The trial with the real agents (Q1517).** Codex's fork through a
   turn and Claude Code's `--fork-session` copy with its rewind, on a
   short conversation of his, signed in by him. The results go into this
   plan before anything is built.
2. **Versions in the daemon:**
   - making a version from a conversation at a message, and its note of
     where it came from;
   - Codex `thread/fork` (`lastTurnId`) or `thread/start`;
   - Claude Code `--resume --fork-session`, the rewind by keys, then
     the message;
   - removing a version;
   - tests with the stand-ins (the Codex stand-in learns `thread/fork`).
3. **The pane:**
   - Edit in place, ‹ 1/2 › and the switch with its slide;
   - Ask Again under the latest reply;
   - History's one row, Remove Version…;
   - everything faded while a turn runs.
4. **Files that follow the version (B):** the switch's question, putting
   the recorded changes back and in again, and naming a file that
   changed since.
5. **The map (C):**
   - the column, the pointer's card and the click;
   - "2 versions" in the title row;
   - the popup in a narrow pane.

   Checked with text sizes 12 and 18, Glass, Reduce Motion and a narrow
   pane.

## 12. What was not checked

- No real Claude Code or Codex was run (section 4, Q1517).
- The costs are the agents' own documentation, not measured.
- Putting a version's file changes in again was not tried. The trial
  moves no file.
- Copying versions between two Macs was not tried.
- The drawings were checked in Light and Dark at text size 14 with Glass
  off, in the test window's right column. Text sizes 12 and 18, Glass,
  Reduce Motion and narrow panes were not.
- How fast it runs was not measured. The map is one small drawing,
  redrawn only when the versions change.

## 13. The questions

| Tag | Question | Recommended |
|---|---|---|
| Q1510 | Which option: A versions, B files follow the version, or C with KokonutUI's map? | C |
| Q1511 | Where Ask Again goes: under the latest reply only, under every reply, or nowhere | The latest reply only |
| Q1512 | Where you edit: in the bubble (KokonutUI), or in the message box as today | In the bubble |
| Q1513 | On a switch, the files the agent changed: asked in the row with the box ticked, moved without asking, or never moved | Asked, ticked |
| Q1514 | Where the map lives: a column at the right (a popup in a narrow pane), or always a popup from "2 versions" | The column |
| Q1515 | History: one row per conversation with "2 versions", or a row for each version | One row |
| Q1516 | Removing a version: Remove Version… asked in the row, or versions stay until the conversation is removed | Remove Version… |
| Q1517 | A trial with the real agents, signed in by him, before building | Yes, first |

## 14. The answers (2026-12-18)

Juanjose answered on the questions page the same day, every
recommendation:

| Tag | Answer |
|---|---|
| Q1510 | C: versions, files that follow the version, and KokonutUI's map |
| Q1511 | A: Ask Again under the latest finished reply only |
| Q1512 | A: Edit in the bubble, as KokonutUI does |
| Q1513 | A: on a switch, the agent's files asked in the row, ticked |
| Q1514 | A: the map as a column at the conversation's right, in a popup from "2 versions" when the pane is narrower than 400 points |
| Q1515 | A: one History row per conversation, "2 versions" before its state |
| Q1516 | A: Remove Version… in the conversation's actions, asked in the row |
| Q1517 | A: a short trial with the real Claude Code and Codex, signed in by him in a test copy, before anything is built |

What they settle, beyond the drawings:
- **Edit in C puts files back as E4 A did.** Option C keeps files with
  the version shown. A new version starts from the conversation before
  the edited message, so the edit box names the files the shown
  version's later turns changed, with a tick to put them back, ticked
  ("Also put back fit.R as it was before this message (+1 −1)"), and the
  line on what stays. Sending makes the version; switching back later
  puts that version's changes in again (section 5). With no recorded
  file, the box has no tick, as drawn (`c-edit-*.jpg`).
- **Stop, then Edit and Resend** opens the stopped turn's message in
  place too: the stopped turn stays as version 1. **Remove** still takes
  a stopped turn out, as E1 B built it, and can't be undone.
- **Try again** under a failed latest turn is unchanged (Q1301): it puts
  the message back in the box and sends nothing. Ask Again is for a
  finished reply.
- The settled decisions they change are written into
  `docs/decisions/agents.md` and `docs/decisions/look.md` with the date
  and their tags (section 9's table).

Next, as Q1517 A says: the trial with the real agents (Codex first), its
results here, then C built in phases if the trial agrees with section 4.

## 15. The trial with the real agents (Q1517 A)

Written before it ran, so the results are judged by rules set in advance.

**How.** Each agent in a test copy of its own in a scratch folder: its own
home, Codex's login kept as a file there, Claude Code's in a keychain file
of its own that is the default only in that home (Juanjose's keychain list
and default checked unchanged before and after). Signed in by Juanjose,
once each. GEO's GSE52778 sample table only (8 samples, 4 donors), short
messages at low effort, nothing written:
- **Codex 0.179.0:** its app-server, started as Sandhill starts it, a fresh
  one for each step as Sandhill gives each conversation its own. Version
  1: turns A and B. Version 2: `thread/fork` with `lastTurnId` A, the
  edited second message, then "list every message I sent". Back to version
  1: `thread/resume` and the same question. Also: `beforeTurnId` B, version
  2 resumed after visiting version 1, and `thread/archive`.
- **Claude Code 2.1.353:** in a terminal at 100 × 30 as Sandhill runs it.
  Version 1: turns A and B. Version 2: `--resume --fork-session`, then
  Sandhill's own rewind steps (from `rewind.rs`) take B out of the copy,
  then the edited message and the same question. Back to version 1:
  `--resume`, its rewind list, the same question. Version 2 again: its
  rewind list.

**Stop and report before building, if any of these:**
- the original conversation isn't kept as it was;
- a version's answer to "list every message I sent" includes the other
  version's message;
- Sandhill's rewind keys fail in a Claude Code copy;
- B comes back when version 2 is resumed;
- Codex refuses `lastTurnId`.

**Changes only how it's built (go on):**
- Codex's fork gives the copied turns new ids: Sandhill maps them.
- Claude Code reports the old session id after a fork: Sandhill takes the
  new one from the record's file name.

**Cost.** The switches come minutes apart, so only a warm cache can be
measured: for the first message after each switch, what was read from the
cache and what was written to it. The cost after the cache has lapsed
stays the agents' own documentation (section 4).

**Results, 2026-12-19.** Juanjose signed in both test copies (Q1522,
Q1523); his keychain list and default were the same before and after.

Codex 0.179.0 passed every rule above:
- `thread/turns/list` from a fresh app-server, where the thread isn't
  loaded, lists its turns, as the daemon asks for the turn before.
- `thread/fork` with `lastTurnId` A is accepted. The copy has turn A
  with its own id kept, so there is nothing to map, and the original's
  record is byte for byte the same after the fork. `beforeTurnId` B gives
  the same turns.
- Version 2's answer to "list every message I sent": A, the edited
  message, the question; not B.
- Version 1 resumed in a fresh app-server: A, B, the question; not the
  edited message.
- Version 2 resumed after visiting version 1 has A, the edited message
  and the question; B didn't come back.
- `thread/archive` of version 2 is accepted, and `thread/list` then lists
  version 1 only.
- Cost, warm cache, the first message after each switch: version 2's
  (made by the fork) 16,228 tokens in, 9,472 of them read from the cache
  (58%); back on version 1, 17,365 in, 17,119 from the cache (99%). Codex
  reports no cache writes.
- Not about versions: in the trial's read-only sandbox with approvals
  "never", Codex couldn't read `samples.csv` for the first message and
  said so.

Claude Code 2.1.353 passed every rule above, on its second account. The
first account signed in to its test copy had already reached its weekly
limit, so its first message was answered "You've hit your weekly limit"
and nothing was sent; the trial was stopped before Claude Code sent it by
itself later, the test copy signed out, and Juanjose signed it in with
another account. (A first start had also found the test terminal
splitting a character between two reads, the trial's own fault; fixed.)
- `--resume S --fork-session` starts a new session (its own id, reported
  by the SessionStart hook with source "fork"); the original's record is
  byte for byte the same after the version was made and answered.
- Sandhill's rewind keys (from `rewind.rs`) took B out of the copy:
  `/rewind`, Return, ↑, Return, Return, then the box cleared.
- Version 2's answer to "list every message I sent": A, the edited
  message, the question; not B.
- Version 1 resumed: its rewind list holds A and B; its answer lists A,
  B and the question; not the edited message.
- Version 2 resumed after visiting version 1: its rewind list holds A,
  the edited message and the question; B didn't come back.
- Cost, warm cache, the first message after each switch: version 2's
  (after the fork and the rewind) read 38,436 tokens from the cache and
  wrote 463; back on version 1, it read 38,476 and wrote 194. Its
  SessionStart hook put a cache written afresh at about $0.15 for this
  short conversation.

So the plan stands as written; nothing changes in how it's built.

## 16. What was built

Built in four phases on 2026-12-18 and 2026-12-19, while the trial of
section 15 waited for his sign-in to the test copies (Q1522, Q1523), so
before the trial, not after it as Q1517 A put it; checked with the
stand-in agents on GEO's GSE52778. The trial's results are in section
15: Codex and Claude Code passed every rule.

1. **The daemon.** `start_terminal` with `options.fork` and
   `options.fork_before` makes a version (`docs/protocol.md`): the chat
   before the changed message is copied with its times, the version
   keeps the conversation's name, and `TerminalInfo.version` says where
   it came from (`{group, source, turn}`). Codex forks the source's
   thread through the turn before the message (`thread/fork` with
   `lastTurnId`, the turn found with `thread/turns/list`), or starts a
   new thread for a new first message. Claude Code resumes a copy
   (`--resume <session> --fork-session`); one without `--fork-session` is
   refused. Tests: `crates/daemon/tests/versions.rs` with a real daemon,
   and a property test of the chat copied before a message.
2. **The pane.**
   - Edit opens the message in place (Q1512 A), with the tick for the
     files the later turns changed and "Sending makes version 2. Version
     1 stays.".
   - ‹ 2/2 › under each message where versions part.
   - Ask Again under the latest finished reply (Q1511 A); Try again
     under a failed turn is unchanged (Q1301).
   - History shows a group as one row with "2 versions" (Q1515 A) and
     opens the version last shown; Rename and removing the conversation
     act on the whole group.
   - Remove Version… in the conversation's actions asks in the row
     (Q1516 A), with Cancel before the red Remove.
   - Claude Code's version takes the turns from the message out of its
     copy by its rewind menu's keys before the new message is sent.
3. **Files that follow the version (Q1513 A).** A switch works out, file
   by file and in memory, what undoing the shown version's recorded
   changes and making the other version's would give, and writes only
   when both work. It asks in the row only when a file moves ("Show
   version 1 of this message?", "Also put fit.R back as version 1 left
   it (+1 −1)", the line on the R or Python session, Cancel, Show
   Version 1); with nothing to move it switches at once. A file changed
   since stays and the pane names it ("fit.R changed since, so it stays
   as it is."). Each version notes the files it didn't put back, so a
   later switch knows what each version left. An open notebook's cells
   change in the window and are saved, as E4 A does.
4. **The map (Q1514 A).** A column at the conversation's right, 52 points
   for two lanes and at most 88, then scrolling sideways: a hollow dot
   for each message, a filled one for each reply, the shown version's
   line lit. The pointer over a dot shows "You asked" or "Reply" with
   its first words; a click switches as ‹ › do. "2 versions" in the title
   row. In a pane narrower than 400 points the column hides and "2
   versions" is a button with a popup of the map and the versions'
   names.

Checked in Light and Dark, at text sizes 12 and 18, with Glass, with
Reduce Motion (the switch shows at once) and in a narrow pane; pictures,
the switch's clips and the checks on the proof page,
`docs/design/ui/ai-branches/built/proof.html`. The pictures were drawn by
the check aid with the screen locked, so the desktop behind Glass isn't
in them.

Found while building, and fixed:
- The Codex stand-in kept no record of its threads where Codex keeps
  them, and the Claude Code stand-in kept its record elsewhere, so a
  version made some seconds into a test failed with "The agent no longer
  has this conversation here". Both now write where the real agents do,
  in the test's own homes only.
- After a switch, Latest showed under a conversation that fitted the
  pane. A switch now reads back only where there is room to scroll, as
  the reader's own scrolling does.
- A message's right-click menu closed as a turn ended: its row was made
  again. The row's version controls are now drawn on their own.

Remove Version… archives the version's Codex thread, as section 8 says,
and so does removing a conversation (Q1526, both; built on 2026-12-19):
the daemon reads the thread before the conversation's folder goes and
archives it after, from a Codex app-server started for it as the
conversation's account. The trial found `thread/archive` works; tested
with the stand-in in `crates/daemon/tests/versions.rs`.

Not changed: an open script doesn't read its file again when an agent or
a switch changes it on disk (as before); reopen it to see the change.
