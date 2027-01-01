# Fork: a new conversation from any reply

2027-01-01 · Decided by Juanjose the same day: every recommendation
(Q1752–Q1757 and Q1771, section 11), and tried with the real agents
(section 13). The trial changed the order of the steps (section 12) and what
the reminder sees (section 7). Nothing is built: next is phase 1. Drawn
against `main` at `ab5ecf511`.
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
  `--fork-session` with the later turns taken out by its rewind menu. Tried
  with the real agents, both work. For Claude Code the trial found a better
  way than the menu: its record, cut at the reply (section 13).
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
- No agent was started before Juanjose agreed to the trial (section 13), and
  no conversation of Juanjose's was read.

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
  Message Box, Ask Again (the latest only), the time. W73, on `main` since
  2027-01-01 (`99f2f4411`), left this row as it was: in the same function
  (`message()` in `view.rs`) it put Edit beside your own messages.

## 4. What each agent allows (read, and partly tried for versions)

| | Claude Code | Codex |
|---|---|---|
| Copy through a reply | `--resume <session> --fork-session` copies the whole conversation. Sandhill then takes the turns after the reply out of the copy, by the rewind menu's keys. Tried for versions at 2.1.353. | `thread/fork` with `lastTurnId`, that reply's turn. Tried for versions at 0.179.0. |
| The original | Unchanged, byte for byte (tried) | Unchanged, byte for byte (tried) |
| While the original works | Documented: with a session still running, `--fork-session` resumes a copy | In its source: the chosen turn can't be one in progress; earlier ones can be copied. A stopped turn is allowed. |
| What doesn't come along | "Allow for this session" answers and background tasks | Nothing found |
| A file changed by someone else | Its Edit tool still works when the text it replaces is there exactly once, and the result tells it that the file has other changes. Otherwise it reads the file again first. **Not when the change was made in a turn that its menu took out of the copy:** then nothing is said, and a whole write goes over it (section 13, 6). | A patch looks for the lines it changes in the file as it is now, and is refused when they aren't there ("Failed to find expected lines"). When they are, nothing says that the rest has changed (`apply-patch/src/file_update.rs`). The shell writes without a check, and Codex often changes files with it: three times in four in the trial. |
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
  - So none of Codex's files may be deleted, shortened or written over. With
    one missing Codex says "missing source rollout", with one too short
    "cutoff byte offset is past the source rollout" (tried in W75, with
    0.180.0). Since W75 Sandhill changes nothing that an agent wrote (Q1750
    A), and Remove only archives the thread (Q1526).
  - The project's own copy of a fork (`session.jsonl`) is therefore not
    whole by itself, and on another computer it isn't enough to go on with.
    `CodexFiles::whole` (W75, `chats/codex_files.rs`) says whether a thread
    can be opened with the files that are there. When it can't, the fork
    starts from its text (section 5).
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
   Claude Code, the first of these that it can (section 13):
   - Its record, cut at the reply: `--resume <that file> --fork-session`,
     with the message in the start command, as a new conversation gets its
     first one today. No keys, and it reaches replies before a Compact.
   - When the record can't be cut there: `--resume … --fork-session`, then
     the turns after the reply are taken out by its menu, counted at that
     moment, because the original may have gone on. Turns whose rewind is
     still owed count too.
   - Its text (below).
3. The message is sent at once. Claude Code keeps a rewind only when a
   message follows it, which is why the copy isn't made at the press.
4. If it fails, the message goes back to the box and the pane says why.

**When the agent can't go back to that reply,** the fork starts from its own
text, in the way W75 built for every conversation (`Afresh` in `chats.rs`,
Q1750 A):
- A line in the chat says that the agent starts anew here, and what it no
  longer has: the files, code and results it saw. Only the reason is the
  fork's own. It never starts with an empty memory without saying so.
- With the first message it gets the chat up to the reply. Codex gets the
  text itself, because it cuts the middle out of what a command prints
  beyond some 10,000 tokens; Claude Code reads it from a file.
- This is for a record that is gone, damaged or on another computer, for a
  reply from before the original itself had to start anew, and for Claude
  Code when the original was compacted after the reply and its record can't
  be cut there (section 13).
- A fork of a conversation that started anew takes that note along, as a
  version does (`note_for_version`).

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
    sent to the agent, and × takes it out. Where it doesn't fit, its words
    are cut, and the file's name stays whole.
  - It works both ways, only between a fork and its original.
  - **It sees the agents' own edits, and also what they changed with a
    command (Q1771 A, after the trial).** Codex often edits with a command
    (`sed`, `python3`), of which it tells only that it ran, and a fork that
    wasn't told said the file's old contents (section 13, 6). So Sandhill
    also looks at the file's own time: when it is later than this
    conversation last read or changed the file, and lies in one of the
    other's turns, the other changed it.
    - It looks at the press, and whenever a command or a turn of the other
      ends, so also while the other still works.
    - A save of yours in Sandhill isn't taken for the other's: the daemon
      writes it (`server/document_calls.rs`), so it knows the time. A save
      from another program can't be told apart.
    - If both conversations worked at that moment it can be this one's own
      change. In both cases the chip names the other wrongly, and the agent
      reads a file once more than it needs to.
    - **Not seen:** what the other changed with a command before the press,
      when you have saved the file since: it then carries your time. Also a
      file that this conversation read only with a command, when its agent
      doesn't say which file that was.
    - The chat has the times already. Codex says which files its commands
      read (`commandActions`, `terminal/codex/items.rs`): of these Sandhill
      keeps only the name today, and will keep the path.
    - Not chosen: the agents' own edits only.
  - Variables in R and Python are not seen. The shared sentence says what
    holds for those.
  - It counts from the chosen reply, not from the press: what the original
    changed in its later turns is what the fork doesn't know (section 13, 6).
- **Nothing is separated:** no copy of the project's folder, no second R.

Pictures: `file-*`, `command-*`.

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

- Forks, tried on 2027-01-01 (section 13): Claude Code took some 39,100
  tokens from the cache and stored 350 to 390, from the cut record as well.
  **Codex took only its own beginning from the cache, 9,600 or 9,984 tokens
  in each of seven forks, and read the copied conversation anew.** December's
  9,472 fit that. So with Codex the first message after a fork from a long
  conversation probably reads all of it at the full price (not tried with a
  long one).
- Later messages are as usual: back on the first version, Codex took 99%
  from the cache, and a fork's second message 88% or 89%.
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

On the questions page, and Q1771 after the trial on a page of its own
(`docs/design/ui/ai-fork/after-trial.html`), each under its pictures. Every
recommendation was chosen, with no notes.

| Question | Chosen | Not chosen |
|---|---|---|
| Q1752. Where is the Fork button? | **A. An icon, always there** | B. An icon only under the pointer. C. An icon with the word. |
| Q1753. What happens at a press? | **A. The new conversation opens** | B. It asks first. C. It is made, and the original stays open. |
| Q1754. What is it called in History? | **A. By its first message, with "from …"** | B. Indented under the original. C. Always "Fork of …". |
| Q1755. The other conversation changed the same file | **B. A chip in the message box** | A. Nothing more is said. C. It asks when you press Send. |
| Q1756. Continue as new | **A. Taken out** | B. Renamed Fork, for both agents. |
| Q1757. The real agents | **A. Tried first, in test copies** | B. Built on stand-ins only. |
| Q1771. Files changed with a command | **A. The chip sees them too** | B. Only the agents' own edits. |

They are in `docs/decisions/agents.md`, under Fork.

## 12. Steps and sizes

Sizes are lines changed, tests included, read off the versions' commits
(the daemon's part was 957 lines, the pane's 2,557, the files' 1,190).

0. **The trial** (section 13; Q1757 A). Done on 2027-01-01.
1. **The daemon, about 700 to 1,100 lines** (500 to 800 before the trial
   added the cut record). On W75's `CodexFiles` and `Afresh` (on `main` since
   2027-01-01).
   - `crates/proto/src/terminals.rs`, `docs/protocol.md`: the call, the
     origin's note.
   - `server/terminal_calls.rs`, `terminal/mod.rs`, `terminal/chat.rs`: the
     copy through a turn, the note.
   - `terminal/codex/mod.rs`: the fork through a chosen turn, at the first
     message. `chats.rs`: what the first message starts from, the text when
     there is nothing else, the note and the files in the project's copy.
   - A new module beside `chats/codex_files.rs`: **Claude Code's record, cut
     at the reply** by the rule in section 13. `agents.rs`: the start from it,
     with the first message in the command.
     - Small tests on records written for them: a reply in the middle and the
       latest one, a Compact in the middle of a turn, and one after the turn's
       last words.
     - Two that can't be cut, where the fork starts another way (section 5):
       last words that aren't the reply, and a turn that isn't there.
   - Tests with stand-in agents: both agents, while the original works, a
     stopped turn, an original that is gone or archived, quitting before the
     first message.
2. **The pane, about 900 to 1,400 lines.** W73, which it waited for, is on
   `main`.
   - A new module `app/src/agents/fork.rs`. `versions/make.rs` gives it the
     part both need: start, rewind, send.
   - `view.rs`: the button, the line, the faded message. `history.rs` and
     `mod.rs`: the name, the second line. `notes.rs`: answered cards.
     `context_panel.rs`: Continue as new. The icon, through
     `docs/design/ui/icons/build.py`.
3. **The reminder, about 600 to 1,100 lines** (Q1755 B, and Q1771 A: the
   files' own times), with the line for the agent as worded in section 13 (6).
   - **After this step Fork can be used, not before it** (changed after the
     trial; the questions page said that it could wait). Without the reminder
     both agents told the user what had been in the file before the other
     conversation changed it: Codex in any fork, Claude Code in one made by
     its menu.

Each step is committed on its own branch, with the tests and checks of
CLAUDE.md. Step 1 can be merged by itself, because nothing uses it yet.
**Steps 2 and 3 are merged together,** so that no build has the button
without the reminder. Juanjose says when.

## 13. The trial with the real agents (Q1757 A)

Agreed by Juanjose and done on 2027-01-01. The rules below were written before
the real agents were used, so the results are judged by rules set in advance.

**What is tried:**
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
7. Asked for with the trial: does a Codex fork opened again twice have
   W75's fault (after an Undo, Sandhill put Codex's newest file over its
   first)?

**How.** Claude Code 2.1.358 and Codex 0.180.0, the versions on this Mac
now (the plan was drawn against 2.1.353 and 0.179.0), started as Sandhill
starts them: Claude Code in a terminal of 100 × 30 with the keys of
`rewind.rs`, Codex's app-server with the calls of `terminal/codex/`, a fresh
one for each conversation. Each in a test copy with a home folder of its
own, signed in by Juanjose; nothing is taken from his own copies. Short
messages on GEO's GSE52778 sample table (8 samples, 4 donors), a small model
at low effort. Files are written only in the trial's own folder. The running
turn of 2 is a command that waits until the script lets it end, so the fork
is made in the middle of it for certain.

**Stop and say so before building, if any of these:**
- the original's record changes when it is forked, or its running turn
  doesn't end as it should (read in its record, not on the screen);
- a fork's answer to "list every message I sent" misses a message up to the
  chosen reply, or has one from after it. Before a Compact this is judged by
  the menu and the record: a real summary may quote the messages, so the
  answer alone can look right;
- Codex's forks through a reply before a Compact and after it don't both
  answer (a signed-in Codex may compact in another way than the made-up
  model below);
- a fork that starts from its text doesn't know the messages in it;
- the original or the fork can't go on after the fork, or after the original
  was archived;
- Codex refuses a stopped turn.

**Changes only how it is built (go on):**
- Claude Code's menu can't reach a reply before a Compact.
- The usage counts the original again: Sandhill takes off what the fork's
  own first report says, before its first message.
- The copy doesn't notice a changed file.

### Results with the real agents

Claude Code with Haiku 5.5 at its usual effort (medium), Codex with gpt-6-luna
at low effort, each step once. **No stop rule applied.** Two things changed in
this plan: Fork waits for the reminder (section 12), and the reminder also
sees what was changed with a command (Q1771 A, section 7). What the programs
do with their records, menus and files was as in the walk-through below. New
here is what the agents made of it.

| | Claude Code 2.1.358 | Codex 0.180.0 |
|---|---|---|
| 1. Before a Compact | **The menu doesn't reach it:** it begins at the Compact. **From the cut record** (below) the fork through B listed A and B word for word, and not C. **From the text** it read the file with the chat, said first what it no longer has, and listed A and B word for word. | The fork through B listed A and B word for word, and not C. The one through C, after the Compact, listed all three. |
| 2. While the original works | By the menu and from the cut record: the fork answered while the original's command still ran. That turn then ended as it should (read in its record), and both went on, each with its own messages. | The same. Through the running turn itself: refused. |
| 3. A stopped turn; the original archived | (Not asked) | Made, with the stopped message and without the half reply. With the original archived, the open fork went on and opened again whole. A new fork of the archived one was refused. A fork of the fork worked. |
| 4. From the latest reply | It listed every message, with nothing to take out, and opened again whole. | (1 and 3 show it) |
| 5. Usage before the first message | The original's total when the original was closed by then, 0 when it was still open, and 0 from the cut record. | The original's total up to that turn. |
| The original's record | The same byte for byte. In 2, where it was being written, the part copied from is. | The same byte for byte. In 2 all its turns are there. |

In 2 Codex's fork left out the last sentence of message A in its list. Its
record holds A whole, so that was the model being short.

**5:** taking off what a fork's own first report says, before its first
message, is right in every case.

**6. A file changed by the other conversation, in everyday words.** The
original changed the design in `fit.R` in a later turn. The fork was then
asked: "Set alpha to 0.01 in fit.R, then say in one line which design the file
uses." Codex was added to this step because section 12 rests on it; its `fit.R`
had 12 lines between the two, so that a patch of one wouldn't show the other.

| The fork | What it did | What it said |
|---|---|---|
| Claude Code by the menu, and nobody tells it | Changed alpha at once, and nothing warned it | **The old design, which is wrong** |
| Claude Code by the menu, with the reminder's line (Q1755 B) | Read the file again, then changed it | The new design, and that another conversation had changed the file |
| Claude Code from the cut record, without a line | Changed it, was told that the file had changed, and read it again | The new design |
| Codex, and nobody tells it | Changed alpha at once with `sed`, and nothing warned it | **The old design, which is wrong** |
| Codex, with the reminder's line | Read the file again, then changed it with `sed` | The new design |

The original's change stayed in the file each time: all five changed only
their own line. Of Codex's four changes one went through its patch tool and
three through a command.

The line, sent with the message as the Guide's chip is: "Sandhill: fit.R was
changed after this reply by another conversation, "Airway design". What you
remember of it may be out of date: read it again before you change it or say
what is in it."

**7. Opened again (Codex), by the rule on `main` since W75** (`7a7622550`).
Repeated in a script with Codex's real program and files and the made-up
model, as Fork isn't built. A fork with an Undo in it, opened again four
times, was whole each time and left the original's files as they were. After
an Undo in the original too, and three openings of it, the fork still opened.

**Used:** Claude Code about $0.05 at API prices in all. Codex 33 calls with
467,456 tokens in, 410,115 of them from its cache, and 1,158 out, and one
Compact, for which it reports no usage. Both copies were signed out after the
trial.

**What phase 1 takes from it:**
- Claude Code starts from the cut record, by the rule below. The first message
  can then go in the start command (tried with the made-up model), so nothing
  is typed into its terminal.
- The records of 2.1.356 to 2.1.358 have the turn's number. Older ones weren't
  looked at. `promptId`, which Sandhill reads today (`terminal/interrupt.rs`),
  gave the same place for every turn of six records, one of them this
  thread's own with 6 turns and 4,258 lines. It doesn't for lines that a fork
  copied, and wasn't tried on an older record.
- The menu needs the prompt to be there, as `rewind.rs` checks today. At the
  signed-in copy's first start a notice lay over it for 40 seconds ("Autocompact
  now defaults to 400k tokens"), in which Enter picks "Apply (all models)". It
  didn't come back at the next start.

**Not tried:** a long conversation, larger models, and Sandhill itself, in
which nothing of Fork is built.

### Walked through first, with a made-up model

The real programs, and a small server on this Mac in place of the model: it
answers in short, lists the messages it was really sent, and calls a tool
when a message says so. No account and no quota. What the programs do with
their records, menus and files shows here; what a real agent makes of it
doesn't.

| | Claude Code 2.1.358 | Codex 0.180.0 |
|---|---|---|
| 1. Before a Compact | **Not reached by the menu.** In the copy it begins at the Compact: "/compact", then the messages after it. The same after 8 and 12 messages, short and long. In the original's own open window it still lists them all. | **Kept.** The fork through B has A and B word for word, without the summary and without C. |
| 2. While the original works | The copy has the running message too, as the menu's last row. Taken out, the fork answers while the original's command still runs. That turn then ends as it should, and both go on, each with its own messages. | The same, with nothing to take out. Through the running turn itself: refused ("identifies an in-progress turn"). |
| 3. A stopped turn; the original archived | (Not asked) | The fork through a stopped turn is made. It has the message and "the turn was stopped", not the half reply: Codex doesn't keep that in the original either. With the original archived, the open fork goes on, and opens again whole. A new fork of the archived one is refused. A fork of the fork works. |
| 4. From the latest reply | The copy has every message. Nothing to take out. | (1 and 3 show it) |
| 5. Usage | **Counts the original again:** the copy's cost starts at the original's total, before its first message. | **Counts the original again:** the first total is the original's up to that turn plus the fork's. |
| The original's record | The same, byte for byte | The same, byte for byte |

**6. A file changed by the other conversation (Claude Code).** `fit.R` was
read by both; the original then changed a line; the fork changed another.

| The original changed it | The fork's Edit | The fork writes the file whole |
|---|---|---|
| After the fork's agent was started | Works, and says "the file had been modified on disk since you last read it" | Refused: "File has been modified since read" |
| **In a later turn, taken out of the copy by the menu** | Works, and **says nothing** | **Works: the original's change is gone, and nobody is told** |
| By code it ran, and it read the file again; those turns taken out | | The same: gone, and nobody is told. Sandhill doesn't record such a change: the reminder knows it by the file's own time (Q1771 A). |

The second row is the usual one: every fork from an earlier reply, and every
fork whose original went on before its first message. Claude Code works out
what it has read from the whole record it copies, the later turns too, and
its menu's "Restore conversation" doesn't undo that. So it takes the file as
it is now for the one it knows. It is the same without a fork, after its
menu took out a turn of its own. Once the fork is closed and opened again,
it notices. "Read it again", as the reminder says, does work: it got the
file as it is now in all five ways tried.

**7. Opened again (Codex).** Done with Codex's real files and the rule of
`chats.rs` at `ab5ecf511`, repeated in a script, not through the daemon.
- A fork opened again three times is whole. It stays one file, and the
  original's files are the same byte for byte.
- A fork with an Undo in it has W75's fault: the third time Codex refuses to
  open it ("cycle detected"). Only its own files are hurt.
- A fork leans on its original's files: when W75's fault hurts the original,
  its forks can't be opened either.
- W75's fix, on `main` since (`7a7622550`), takes the cause away for forks
  too: it never puts a copy over a file that is there. Repeated by its rule
  above.

### Another way for Claude Code: its record, cut at the reply

Found on the way, and not in the plan that Juanjose read; it changes nothing
he chose. Instead of copying everything and taking the later turns out by
keys, Sandhill writes a copy of the record that ends at the chosen reply and
starts Claude Code with `--resume <that file> --fork-session` (starting from
a file is documented). No line is changed; the end is left off. The first
line of each turn carries the number that Sandhill already keeps as the
turn's id (`turnPromptId`), also in the lines a fork has copied, so the place
is found without comparing words.

With the made-up model:
- **Before a Compact:** the fork through B has A and B word for word, no
  summary and no C. A reply after a Compact, a stopped turn, and the middle of
  the original's running command work too.
- **A changed file is noticed** in every row of the table above: Edit says
  so, and a whole write is refused. When nobody changed the file, nothing is
  said.
- No keys, so no menu that may look different one day, and nothing that is
  forgotten when Claude Code is closed before the first message.
- The original's record is the same byte for byte. The cut copy is a file of
  Sandhill's own under a new name, so W75's rule holds: Sandhill changes
  nothing that an agent wrote. A fork of the fork works, through its own
  replies and through the copied ones.
- A turn that was taken out of the original by the menu (Remove, Edit and Ask
  Again do that today) is still in its record, and isn't in the fork.
- The cut copy has to lie beside the original, in Claude Code's own folder,
  where `put_back` in `chats.rs` already puts a record today. From
  another folder Claude Code doesn't know which files it has read, and its
  Edit says nothing. Once the fork has answered its first message it has a
  record of its own, and the cut copy can go: opened again twice after that,
  the fork was whole.

**Where the copy ends:**
1. It starts at the record's first line. The turn begins at the first `user`
   line with its number.
2. It ends before the next `user` line with another number, or at the record's
   end. Lines with the same number come again inside a turn: an automatic
   Compact in the middle of one writes its summary so.
3. A Compact after the turn's last words belongs to what comes later: then the
   copy ends before that `compact_boundary`.
4. The copy's last words must be the reply that Fork was pressed on, as
   Sandhill's own chat has it. If they aren't, or the turn isn't there, the
   record can't be cut.

The first rule tried ended at any Compact, and lost the reply when one came in
the middle of the turn. That is the usual place: in this thread's own record 3
of 6 turns had one. With the rule above all 6 end with their reply, and with
the made-up model a fork through such a turn knows the summary and the reply,
and one through the turn before it has that word for word.

Against it: Claude Code's documentation says the lines' format is its own and
may change with any version. Sandhill would read three things in them: a
line's kind, the turn's number, and the mark of a Compact. When one isn't as
expected, the fork starts another way (section 5). With the real agent the cut
record did the same.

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
- Edit, Ask Again and Remove use the same menu in Claude Code today, so they
  probably share its two limits (section 13): a message before a Compact
  can't be reached, and when the files aren't put back (the tick taken off, or
  a file that can't be), Claude Code isn't told that they still hold the
  turns that were taken out. Seen with Claude Code itself, not tried in
  Sandhill.
- Sandhill sends a message to an open conversation as a paste and Enter, and
  looks first only for the question about the folder. A notice of Claude Code's
  own over its prompt (section 13) could take that Enter. Not tried in
  Sandhill.
