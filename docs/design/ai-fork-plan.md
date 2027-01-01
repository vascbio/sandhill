# Fork: a new conversation from any reply

2027-01-01 · Decided by Juanjose the same day: every recommendation
(Q1752–Q1757, section 11). Nothing is built. Next is the trial with the real
agents (section 13), then phase 1. Drawn against `main` at `ab5ecf511`.
Pictures and the questions page are in `docs/design/ui/ai-fork/`.

Juanjose asked whether the AI pane can fork a conversation, and put it on
the list (S88): "从任意一条回答分出一个新对话（fork），原来的对话不变" (from
any reply, start a new conversation; the original stays as it is).

Words used here:
- A **fork** is a new conversation that begins with a copy of another one,
  up to a reply you chose. The **original** is the one it was copied from.
- A **version** is what an edited message or Ask Again makes today: another
  way the same conversation went, shown with ‹ 1/2 ›
  (`docs/design/ai-branches-plan.md`).
- The **agent's memory** is what Claude Code or Codex has read in a
  conversation.

## 0. In short

- **What it does.** Each reply gets a Fork button. Pressing it opens a new
  conversation with everything up to that reply. It has its own row in
  History and its own name. The original doesn't change, and both can go on,
  also at the same time. It works for Claude Code and Codex.
- **What is shared.** Files, and the variables in R and Python, are the
  project's. They are not copied: a change in one conversation is a change
  in both.
- **How it is made.** A press copies only Sandhill's own record of the
  chat: it opens at once, starts no agent and costs nothing. The agent's own
  copy is made when the fork's first message is sent.
- **Both agents allow it.** Sandhill already uses the same two ways for
  versions: Codex's `thread/fork` through a chosen turn, and Claude Code's
  `--fork-session` with the later turns taken out by its rewind menu. Six
  things still have to be tried with the real agents (section 13).
- **Chosen:** a quiet icon under every reply, a press that opens the
  new conversation without asking, a name taken from the fork's first
  message, one small chip when the other conversation changed the same file,
  and Codex's Continue as new taken out.

## 1. What was looked at

- **Sandhill's code:** `crates/daemon/src/chats.rs`,
  `crates/daemon/src/server/terminal_calls.rs`,
  `crates/daemon/src/terminal/` (`mod.rs`, `chat.rs`, `late.rs`,
  `codex/mod.rs`), `crates/proto/src/terminals.rs`, and in
  `app/src/agents/`: `view.rs`, `mod.rs`, `history.rs`, `notes.rs`,
  `context_panel.rs`, `rewind.rs`, `take_out.rs` and `versions/`.
- **Earlier plans and decisions:** `docs/design/ai-branches-plan.md` (the
  trial of 2026-12-19 is its section 15),
  `docs/design/agent-stop-edit-plan.md`, `docs/decisions/agents.md`,
  `docs/decisions/files.md`, `docs/protocol.md`.
- **Public pages, read on 2027-01-01 and not tried:** Claude Code's
  documentation (sessions, checkpointing, tools; it is not pinned to the
  2.1.353 Sandhill was tried with) and Codex's source at `rust-v0.179.0`.
- No agent was started for this plan, and no conversation of Juanjose's was
  read.

## 2. A version and a fork

| | A version (there today) | A fork (this plan) |
|---|---|---|
| Begins at | One of your messages, edited or asked again | Any finished reply |
| Where it is | In the same conversation, one shown at a time (‹ 1/2 ›, the map) | A conversation of its own |
| History | One row, "2 versions" | A row of its own |
| Both at once | No: nothing switches while a turn runs | Yes |
| Files | A switch can put back what each version changed | Shared; nothing is put back |
| For | Saying one thing another way | Going two ways from one place |

They are kept apart on screen: a fork has no arrows and no map, its icon is
another one (two roads parting, Lucide's `split`, where versions have
`git.branch`), and it says where it came from.

Pictures: `version-talk-*`, `fork-talk-*`, `version-history-*`,
`fork-history-*`.

## 3. What there is today (found in Sandhill's files)

- **Codex's Continue as new** (the ring's card in the message box) copies
  the whole conversation into a new one. It can't start at an earlier reply.
  The copy has the same name as the original, and nothing says where it came
  from. Claude Code has no such button.
- **A conversation made from a chat file** exists already:
  `Terminals::adopt` makes an ended conversation from a chat, for one that
  came from another computer. Its agent starts when a message is sent. A
  fork's first half is this.
- **The agents' copies** exist for versions: `codex/mod.rs` (`fork_before`)
  and `server/terminal_calls.rs` (`version_of`), with `versions/make.rs`
  doing Claude Code's rewind.
  - They can't be used as they are: `make_version` does nothing while the
    original works, `version_of` needs the original to be there, and both
    make the copy *before* a message, not through a reply.
- **The record of a chat is whole by itself.** Pictures are kept in it, and
  pasted files are in the project's folder, so a copy loses nothing.
- **A conversation's name** is its first message unless it was renamed. A
  copy would get the original's name, so a fork needs a rule of its own
  (section 6).
- **The project notes' cards** are known by conversation and step. In a
  copy, a card that was already answered would ask again. A copied step has
  to look up the original's answer.
- **Several conversations and one file, the rules today:**
  - Nothing is locked, and nothing tells a conversation that another one
    changed a file (`docs/design/agents-v2-plan.md`).
  - A plain file such as `fit.R`, which the agents change with their own
    tools, is not checked by Sandhill. An agent can notice only when it reads
    or changes the file again (section 4).
  - A chunk in a Quarto or R Markdown document, changed through Sandhill,
    must be given as it was read. If it changed since, the change is refused.
  - **A notebook cell is not checked: the last change wins.** The change
    shows under the cell with Keep and Undo, without saying which
    conversation made it.
  - Code run in the shell, R or Python writes files without any check.
  - Putting files back (Edit's tick, a version's switch, Remove) only
    touches a file that is still as the conversation left it.
  - In the editor, an open file follows the disk each second, and unsaved
    words are never written over (`docs/decisions/files.md`).
- **The reply's row** is always shown under a finished turn: Copy, Send to
  Message Box, Ask Again (the latest only), the time. W73 is changing the
  same function (`message()` in `view.rs`) so that Edit no longer moves the
  text under it. Phase 2 starts after it.

## 4. What each agent allows (read, and partly tried for versions)

| | Claude Code | Codex |
|---|---|---|
| Copy through a reply | `--resume <session> --fork-session` copies the whole conversation. Sandhill then takes the turns after the reply out of the copy, by the rewind menu's keys. Tried for versions at 2.1.353. | `thread/fork` with `lastTurnId`, that reply's turn. Tried for versions at 0.179.0. |
| The original | Unchanged, byte for byte (tried) | Unchanged, byte for byte (tried) |
| While the original works | Documented: with a session still running, `--fork-session` resumes a copy | In its source: the chosen turn can't be one in progress; earlier ones can be copied. A stopped turn is allowed. |
| What doesn't come along | "Allow for this session" answers and background tasks | Nothing found |
| A file changed by someone else | Its Edit tool still works when the text it replaces is there exactly once, and the result tells it that the file has other changes. Otherwise it reads the file again first. | A patch looks for the lines it changes in the file as it is now, and is refused when they aren't there ("Failed to find expected lines"). When they are, nothing says that the rest has changed (`apply-patch/src/file_update.rs`). The shell writes without a check. |
| The word for it | "Fork session from here" in its VS Code extension | `thread/fork`, "fork" |

Two things in Codex's source that shape this plan:
- **A Codex fork leans on the original's files.** Codex 0.179.0 makes a
  fork of a conversation in its present format "by reference": the fork's
  own file holds only what comes after the chosen turn, and points to the
  place in the original's file where it begins (`history_base`;
  `thread-store/src/local/paginated_fork.rs`, `core/src/thread_manager.rs`).
  The versions made today are forks of this kind too.
  - Its archive still counts: the original's files are found there too.
  - Its `thread/delete` refuses to delete an original that a fork needs.
  - So Sandhill must never delete or write Codex's files. It doesn't
    today: Remove archives the thread (Q1526).
  - The project's own copy of a fork (`session.jsonl`) is therefore not
    whole by itself. On another computer it isn't enough to go on with.
    W75 is changing `chats.rs` for conversations kept in several files;
    phase 1 starts after it and follows a fork into the original's files.
    Without them the fork starts from its text (section 5).
- **An archived conversation can't be forked** ("session … is archived").
  If the original is removed while a fork hasn't sent its first message,
  the thread is archived only after the fork has its copy.

## 5. How a fork is made

**At the press:**
1. Sandhill copies the chat through that reply into a new conversation,
   which has ended and can be opened (as `adopt` makes it).
2. It notes where it came from: the original (the version shown), the turn,
   the original's name then, and the agent's own id of that conversation.
   This note is not a version's `{group, source, turn}`, so nothing takes
   the two for versions of each other. It is kept in the daemon, in
   `conversation.json` and in the protocol.
3. The fork opens with the caret in the message box.

No agent starts, so it takes no time and costs nothing, also when the
original is working.

**At the first message:**
1. The message shows faded while the agent's copy is made.
2. Codex: `thread/fork` through the noted turn.
   Claude Code: start with `--resume … --fork-session`, then take out the
   turns after the reply, counted at that moment, because the original may
   have gone on. Turns whose rewind is still owed count too.
3. The message is sent at once. Claude Code keeps a rewind only when a
   message follows it, which is why the copy isn't made at the press.
4. If it fails, the message goes back to the box and the pane says why.

**When the agent can't go back to that reply** (the original was compacted
after it, its record is gone, or it is on another computer), the fork starts
from its own text: the agent reads the chat up to the reply, as it does today
for a conversation from another computer. The pane says so: "Claude Code
could not go back to this reply, so it reads the conversation as text." It
never starts with an empty memory without saying so.

**If Sandhill quits** between the copy and the first message, the unused
copy is left and a new one is made at the next try. Whether the fork has a
copy of its own is read from its chat: it has one once it has a message of
its own.

## 6. What you see

- **The button** is in the reply's row after Send to Message Box: Copy,
  Send to Message Box, **Fork**, Ask Again, the time. Its tooltip is "Fork
  from Here". It shows wherever Copy shows, also under a reply that was
  stopped or failed and has text. Nothing moves when the pointer comes.
- **The new conversation** opens at once. Under the copied reply stands a
  quiet line: "Forked from *name*" with **Open**, which goes back to that
  reply in the original, and under it: "Files and your R and Python variables
  are shared: a change in one conversation is a change in both."
- **The original** shows nothing new.
- **The name** is "Fork of *name*" until the first message, then that
  message, as every conversation is named by its first. A rename wins.
- **History:** a row of its own, by time, as every row. Its second line has
  the split icon and "from *name*", or "Nothing sent yet" before the first
  message. When the original has been removed, the name it had stays, and
  Open goes.
- **States:**

| The original | Fork |
|---|---|
| Working | Finished replies can be forked. The reply being written has no row yet, so it has no button. |
| Waiting for your approval | The same. The question stays in the original; the fork doesn't get it. |
| Stopped or failed | The reply can be forked when it has text. |
| Ended, or opened again later | As usual |
| Read only (an agent Sandhill no longer drives) | No button |
| The agent is off or not installed, or the folder isn't trusted | Faded, with the reason in the tooltip |

Pictures: `button-*`, `press-*`, `name-*`, `waiting-*`.

## 7. Files, R and Python

- **Said once, in the fork:** "Files and your R and Python variables are
  shared: a change in one conversation is a change in both." In Chinese:
  "文件，还有 R 和 Python 里的变量，两个对话共用；一边改了，另一边用到的也跟着变。"
  It doesn't say that the other conversation's agent knows: it may not, and
  that is what the reminder is for.
- **The reminder (Q1755 B).** When the other conversation
  changed a file that this one read or changed, a chip shows in the message
  box: "Fork changed fit.R" or "Original changed fit.R", with a ×. Its
  tooltip says which conversation and when. With the message, the agent is
  told one line: the file was changed at that time by another conversation,
  read it again before changing it.
  - The chip follows the Guide chip: what isn't shown in the box is never
    sent to the agent, and × takes it out.
  - It works both ways, only between a fork and its original.
  - It knows only the changes Sandhill records: the agents' own edits. Files
    written by code, and variables, are not seen. The shared sentence says
    what holds for those.
- **Nothing is separated:** no copy of the project's folder, no second R.

Pictures: `file-*`.

## 8. Continue as new

Fork under the latest reply does what Continue as new does, for both agents,
and says where the copy came from. Two names for one thing would only raise
the question of how they differ.
- **Chosen (Q1756 A):** the button goes from the ring's card, with its
  sentence. Undo last exchange takes the whole row.
- Not chosen: it stays in the card, renamed Fork, for both agents.
- New conversation with a summary stays: it is something else (a short
  memory, not a copy).

Pictures: `context-*`.

## 9. What the first message costs

Nothing is spent at the press. At the first message the agent reads the
copied conversation. What it still has in its short-lived store (the
**cache**) is cheap; the rest is read at the full price.

Measured for versions, which are copied the same way, on 2026-12-19, in a
short conversation and right after the original's turn
(`docs/design/ai-branches-plan.md`, section 15):

| First message after the copy | From the cache | Read or stored anew |
|---|---|---|
| Claude Code 2.1.353 | 38,436 tokens | 463 stored |
| Codex 0.179.0 | 9,472 of 16,228 tokens (58%) | 6,756 (42%) |

- Later messages are as usual: back on the first version, Codex took 99%
  from the cache.
- When the cache has lapsed, the whole conversation is read anew once, as
  when an old conversation is opened again today. It lasts 1 hour on a Claude
  plan within its usage, and 5 minutes with usage credits, an API key or a
  cloud provider (Claude Code's documentation). For the short conversation
  above that was about $0.15 at API prices. The documentation's example is
  182,340 tokens after 90 minutes: about $1.14.
- Two conversations each use the plan's quota when both go on.

## 10. Decided without asking

The questions page listed the ones Juanjose would notice: the version taken,
what can be forked while the original works, waits or was stopped, the
settings, the words not sent, removing, pressing Fork again, and starting
from the text (section 5). Juanjose changed none of them (2027-01-01).

- A fork takes **the version shown**. The other versions stay in the
  original: no arrows and no map come along.
- It has the same agent, account, model, effort and mode, which can be
  changed in the box as usual. "For this chat" answers don't come
  along, so the agent may ask again.
- What is typed in the original's box stays there.
- Pressing Fork again on the same reply opens the fork that has no message
  yet. Once it has one, the press makes another.
- A fork can be forked, edited, compacted and removed as any conversation.
  Until its first message, Edit and Ask Again are not offered on the copied
  turns: a fork from the reply before does the same.
- Removing the original leaves its forks, and removing a fork leaves the
  original.
- A result of the Guide that comes late is told to the conversation that
  asked for it, the original.
- The usage shown for a fork starts at its own first message.
- The original gets no mark, and nothing lists its forks. History does.

## 11. Juanjose's answers (2027-01-01)

On the questions page, each under its pictures. Every recommendation was
chosen, with no notes.

| Question | Chosen | Not chosen |
|---|---|---|
| Q1752. Where is the Fork button? | **A. An icon, always there** | B. An icon only under the pointer. C. An icon with the word. |
| Q1753. What happens at a press? | **A. The new conversation opens** | B. It asks first. C. It is made, and the original stays open. |
| Q1754. What is it called in History? | **A. By its first message, with "from …"** | B. Indented under the original. C. Always "Fork of …". |
| Q1755. The other conversation changed the same file | **B. A chip in the message box** | A. Nothing more is said. C. It asks when you press Send. |
| Q1756. Continue as new | **A. Taken out** | B. Renamed Fork, for both agents. |
| Q1757. The real agents | **A. Tried first, in test copies** | B. Built on stand-ins only. |

They are in `docs/decisions/agents.md`, under Fork.

## 12. Steps and sizes

Sizes are lines changed, tests included, read off the versions' commits
(the daemon's part was 957 lines, the pane's 2,557, the files' 1,190).

0. **The trial** (section 13; Q1757 A). Its results go into this plan before
   phase 1.
1. **The daemon, about 500 to 800 lines.** After W75.
   - `crates/proto/src/terminals.rs`, `docs/protocol.md`: the call, the
     origin's note.
   - `server/terminal_calls.rs`, `terminal/mod.rs`, `terminal/chat.rs`: the
     copy through a turn, the note.
   - `terminal/codex/mod.rs`: the fork through a chosen turn, at the first
     message. `chats.rs`: what the first message starts from, the text when
     there is nothing else, the note and the files in the project's copy.
   - Tests with stand-in agents: both agents, while the original works, a
     stopped turn, an original that is gone or archived, quitting before the
     first message.
2. **The pane, about 900 to 1,400 lines.** After W73.
   - A new module `app/src/agents/fork.rs`. `versions/make.rs` gives it the
     part both need: start, rewind, send.
   - `view.rs`: the button, the line, the faded message. `history.rs` and
     `mod.rs`: the name, the second line. `notes.rs`: answered cards.
     `context_panel.rs`: Continue as new. The icon, through
     `docs/design/ui/icons/build.py`.
   - After this step Fork can be used.
3. **The reminder, about 500 to 900 lines** (Q1755 B). It can come later
   without touching the rest.

Each step is committed on its own branch, with the tests and checks of
CLAUDE.md. Juanjose says when it is merged.

## 13. To be tried with the real agents (not done)

Agreed by Juanjose (Q1757 A, 2027-01-01): in test copies of Claude Code and
Codex with a home folder of their own, as for versions on 2026-12-19, on the
human airway example. Juanjose may have to sign in to the copies again.
1. **First: a reply before a Compact,** both agents. Can Claude Code's
   rewind menu still reach it, and does Codex's fork keep the older turns?
   This decides whether such a fork has the agent's memory or starts from
   its text.
2. Forking while the original works, both agents, and that both then go on.
3. Codex: through a stopped turn, and with the original archived after the
   fork.
4. Claude Code: from the latest reply, where nothing has to be taken out.
5. The first usage report after a fork: does it count the original's total
   again?
6. Claude Code: does it still notice, in the copy, that a file it had read
   was changed by the other conversation?

Known from files, from public pages and from the versions' trial: sections
3, 4 and 9. Not known: these six.

## 14. Settled decisions it changes

| Decision (`docs/decisions/agents.md`) | Change |
|---|---|
| The reply's row: Copy, Send to Message Box, Ask Again on the latest, the time (2026-12-13, 2026-12-18 Q1511) | Fork is added under every finished reply |
| The context panel's actions, with Codex's Continue as new (2026-11-16) | Continue as new goes (Q1756 A) |
| History's second line: agent, file or Console, state (2026-11-26) | A fork says "from …" in place of the file |
| Versions (Q1510–Q1517, Q1526) | Unchanged. Continue as new copied the version shown; so does Fork. |

## 15. Noticed, not part of this

- A notebook cell changed through Sandhill isn't checked against what the
  agent read, unlike a Quarto chunk: with two conversations on one notebook,
  the last one wins. Forks make this more likely.
- The reminder (Q1755) could serve every pair of conversations in a
  project, not only a fork and its original.
