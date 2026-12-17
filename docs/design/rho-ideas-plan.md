# Borrowing from Rho: project notes, a hand-over note, Sandhill's tools for other agents

Status: **answered on 2026-12-17: A to all seven questions** (R1–R7,
asked as Q1436–Q1442; section 9). Idea A, the project notes, is built
(section 10). Nothing is built for R6 (Q1441), which applied only if the
hand-over note was picked, or for R7 (Q1442), "not now".
Written on 2026-12-17 after his "让线程把 Rho 的几个想法画出来给我挑" (draw a
few of Rho's ideas for me to pick from).

Drawings, light and dark, from a test app: `docs/design/ui/rho-ideas/`.
The questions page, in Chinese: `docs/design/ui/rho-ideas/questions.html`.

## 1. How it was looked at

- **Rho's own documents** on GitHub, at commit
  [`a6da4189`](https://github.com/YuLab-SMU/Rho/tree/a6da4189bf35734eee630a465d4fe76b0b5c79ec)
  (2026-12-17): its README, `docs/ARCHITECTURE.md`, `COLLABORATION.md`,
  `AGENT-ACTIVITY.md`, `EXECUTION.md`, `STATUS.md`, `ROADMAP.md`, two
  records (`ANALYSIS-CONTINUITY.md`, `READING-A-HANDOFF.md`), its example
  project's notes and its Agent Skill (`skills/rho/`). Rho wasn't
  installed or run.
- **Rho is AGPL-3.0**; Sandhill is GPL-3.0-or-later and takes code from
  elsewhere only under a GPL-3.0-compatible licence
  (`docs/decisions/licences.md`). Nothing of Rho's code, text, file names
  or section layouts is taken here: only ideas, in Sandhill's words.
- **Sandhill's side**: `docs/design.md` (sections 5 and 5c),
  `docs/decisions/agents.md`, `docs/design/ai-guide-plan.md` (phase B as
  built), and the code named under each idea.
- **A test app**: the real Sandhill code, a debug build of this checkout,
  run with its own temporary home and background program, the tests' Codex
  stand-in (a scratch copy of `app/tests/fixtures/fake-codex.py` with three
  made-up turns) and a project made of GEO's GSE52778 count table (human
  airway smooth muscle cells: `samples.csv` with the eight untreated and
  dexamethasone samples, `analysis.qmd`, `.sandhill/notes.md`). No real
  agent was started and nothing was signed in to; a stand-in `claude` that
  does nothing stood first on the test's `PATH`, so no Claude Code could
  start either. The new pieces (the notes block, the cards, the chips, the
  menu row, the outside-agent card, the words "Read the project notes" for
  a made-up `notes_read` step) were drawn by code added for the pictures,
  switched on one launch at a time, and taken out again; none of it is
  committed. The Mac's screen was locked, so the pictures are the check
  aid's `shot-views` (the app drawing its own views), at 1,650 × 962
  points. The notes' and hand-overs' words are the stand-in's, written for
  the drawings; their numbers are the earlier real DESeq2 runs on these
  eight samples (988 changed genes with `~ treatment`, 1,163 with
  `~ cell_line + treatment`; `ai-guide-plan.md`, phase A's proof).

## 2. Rho in short

Rho (YuLab-SMU) is a local web workspace, installed with npm and opened in
the browser, where a person and an outside agent (Claude Code, Codex and
others) work on the same project folder: its files, a live R and Python
notebook, tables, figures and notes. Its makers call its core idea a
**shared work state**: the goal, progress, resources, actions, results and
open questions of a task kept where both the person and any agent can
join, understand, change and continue the work
([README](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/README.md),
[architecture](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/docs/ARCHITECTURE.md)).
The parts that matter here:

1. **A notes file in the project.** Before an agent computes anything it
   writes a section for the task into a Markdown file at the project's top,
   and fills it as it works: the question, the data and method, what came
   out, the choices, the files and what is left. The person reads it while
   the agent works; whoever comes next starts from it
   ([the Skill's analysis rules](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/skills/rho/references/analysis.md),
   [the example project's notes](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/assets/example/bike-share-demand/project-notes.md)).
2. **A short state summary at every agent's start.** A new agent session
   is given a few hundred words on the project: its lines of work, recent
   outputs, open to-dos, and findings in the notes whose files changed
   after they were written. A tool reads more on demand: which script made
   which file, and which conversation did what
   ([the work graph Skill](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/skills/rho/operations/rho-work-graph/SKILL.md),
   [status](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/docs/STATUS.md)).
3. **A Skill for outside agents.** An agent started anywhere installs
   Rho's Skill, which teaches it to install and start Rho, connect to a
   project, call Rho's tools and run an analysis in Rho's notebook so the
   person can follow
   ([`skills/rho/SKILL.md`](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/skills/rho/SKILL.md)).
4. **Smaller pieces**: an agent-drawn map of the task's parts with their
   state; accepting an answer as "checks passed" or "understood", with
   what would change your mind; notes pinned to exact lines or table rows;
   watching what an outside agent did; going on with a session in a copy
   when another program holds it
   ([collaboration](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/docs/COLLABORATION.md),
   [agent activity](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/docs/AGENT-ACTIVITY.md)).

Rho's own records say what is still open: whether a person who didn't
build it can follow the screens is untested
([roadmap](https://github.com/YuLab-SMU/Rho/blob/a6da4189bf35734eee630a465d4fe76b0b5c79ec/docs/ROADMAP.md)).

## 3. What Sandhill already has

| Rho | Sandhill today | What is missing |
|---|---|---|
| The person and the agent on the same files, notebook and session | The agent's code goes into his document with `add_cell` and runs in his session; its tools read his live sessions, outputs, plots and jobs (`design.md` section 5) | Nothing |
| A session goes on where it started | Conversations kept with the project in `.sandhill/agents/` (`design.md` 5c), History, Continue on the new conversation page (three latest); one that can't resume reads `earlier.md` first (`crates/daemon/src/chats.rs`) | Nothing |
| A record of the work that every agent reads first | **In a guided analysis only**: `guide_state`, which the agent is told to call first, the Guide chip, each step's History, the report's Methods (`agents.md`, "The AI and the Guide") | Outside the Guide, a new conversation starts knowing nothing of what earlier ones found, and nothing gathers the findings for him either |
| A note that carries a conversation's work to the next | "New conversation with a summary" in the context ring's panel (`app/src/agents/mod.rs:1602`, `summarize`): the same agent writes a summary, which opens attached to a new conversation | The summary isn't kept, the button is hard to find, and the old conversation must still be running |
| Findings whose files changed since | The Guide's "Out of date: run it again"; a Guide notebook's "From the Guide" fingerprints (`ai-guide-plan.md`, B3) | Nothing for free-form work |
| A write-up of what was found | The Guide's Report step (`report-slides-plan.md`): the report, slides and scripts of a guided analysis, with Methods | Free-form work has no write-up at all. The notes would not be a report: they are for the next conversation and for him, and nothing of them goes into a report unless he copies it |
| A Skill and tools for agents started elsewhere | Agents started by Sandhill get its tool server through flags (`crates/daemon/src/agents.rs`, `mcp_args`); the project's own `CLAUDE.md` or `AGENTS.md` is read by the agent itself (`design.md` 5c, point 6) | An agent started outside Sandhill can't reach his sessions; Sandhill writes no Skills for other tools (`agents.md`, The agents) |

## 4. Idea A: project notes

**What he sees.** A project gets one notes file, written in plain words:
for each piece of work, a short section with what was asked, what was
found (each number with the file it came from), what was decided, the
files, and what is still open.

- **At the end of a piece of work** (a result, a decision, an open
  question; never after small talk), the agent suggests a section for the
  notes. It shows as a card at the end of its reply, on the floating
  surface like the Guide's suggestion card (Q1322): the agent's mark and
  "Codex suggests adding to the project notes", the section as it would be
  written, then Dismiss and Add to Notes. Nothing is written until he
  presses Add (drawing `a-card`). A later suggestion with the same title
  takes the earlier section's place when added.
- **On the new conversation page**, over Continue: "Project notes" with
  Open, which opens the file in the editor's Rendered view; one line with
  how many sections there are and who added the latest ("2 sections ·
  Codex added the latest today"); then "Still open", each open item a row
  as Start with's are: a press fills the message box and sends nothing
  (drawings `a-start`, `a-file`). The card and the file use Sandhill's own
  headings: Found, Decided, Files, Still open.
- **Every new conversation's agent** (Claude Code or Codex) is told the
  notes exist and reads them first with a new read-only tool,
  `notes_read`; its first step reads "Read the project notes" (drawing
  `a-read`). Nothing is added to his messages. In a guided analysis the
  agent reads `guide_state` first, as now; the notes hold what the Guide
  doesn't: work in the notebooks beside it and his own decisions.
- **Out of date.** When a section is added, Sandhill keeps a fingerprint
  of each file it names (SHA-256, as a Guide notebook's "From the Guide"
  chunk does). When one changes later, the notes block says "1 section may
  be out of date: analysis.qmd changed after it was written", with the
  warning mark, and `notes_read` tells the agent the same; nothing is
  changed by itself (drawing `a-stale`).
- **He can edit the file** like any Markdown file; Sandhill only appends
  or replaces whole sections.

**Where the file lives (R2).** `.sandhill/notes.md`, kept with the project
like its conversations, so it travels with the folder, and ignored by git
like `agents/`: it holds results, sample names and paths, and repositories
can be public. `.sandhill/` is still made only by his own action: here,
his first Add.

**What changes in code.**

| Part | Where | Size |
|---|---|---|
| `notes_read` (read-only) and `notes_suggest` (a card, never asks, as `guide_suggest`) | a new `crates/daemon/src/mcp/notes.rs`, listed in `mcp/mod.rs` | medium |
| The file, its sections, the fingerprints beside it, `.gitignore` | `crates/daemon/src/projects/` (`settings.rs`'s `ignore`) | small |
| One sentence telling the agent to read the notes first and when to suggest | `agents.rs` `instructions()` (line 548), `mcp/guide.rs` `GUIDANCE` (line 17) | small |
| The card at the end of a turn, Add and Dismiss | `app/src/agents/chat.rs`, `view.rs`, calls in `crates/proto` | medium |
| The notes block on the new conversation page | `app/src/agents/view.rs`, `start()` (line 805) | small |
| "and the project notes" in the provider notice | `view.rs` line 1012 | small |
| Tests | the daemon's tools with a real file; the app with the Codex stand-in | medium |

All told about the size of phase A's suggestion card (`ai-guide-plan.md`).

**Cost to him.** The agent writes a suggestion inside the reply it is
already giving: a few hundred more words of output now and then, no turn
of its own. Reading the notes at the start costs their length in each new
conversation.

**Rules it changes.**

- `agents.md`, Conversations: a new rule for the notes (what they hold,
  the card, the page's block, `notes_read`).
- `agents.md`: the notice before the first message ("Your messages, and
  any part of your tables the AI reads, are sent to …") adds "and the
  project notes".
- `design.md` 5c: `.sandhill/` gains `notes.md` and its fingerprints,
  ignored by git like `agents/`.
- It keeps "messages carry no implicit document context" (`agents.md`):
  the agent reads the notes itself. R4 B would change that rule (below).
- It keeps the Guide's "you don't write under `.sandhill/`": Sandhill
  writes the notes on his Add.

**Recommendation: build A**, with R2 A, R3 A, R4 A and R5 A. It is the
part of Rho that fills Sandhill's real gap: outside the Guide, nothing
carries what was found from one conversation to the next, or between
Claude Code and Codex, and nothing gathers the findings for him to read
when he comes back to a project after a week.

## 5. Idea B: a hand-over note

**Today.** "New conversation with a summary" in the context ring's panel
asks the same agent for a summary of the goal, decisions, state, files and
next steps, and opens a new conversation with it attached
(`mod.rs:1602`). The summary lives only in that new conversation's first
message; it needs the old conversation running and the same agent.

**What B changes.**

- **Hand Over…** joins the conversation's menu (drawing `b-menu`); the
  ring's panel keeps its button.
- The note shows as a card in the conversation: "Hand-over note · written
  by Codex", the note, then Discard and Keep (drawing `b-card`).
- A kept note is saved beside the conversation
  (`.sandhill/agents/<id>/handover.md`), so it goes where the conversation
  goes.
- On the new conversation page, a conversation with a kept note shows
  "Hand-over" in its Continue row; a press puts the note in the message box
  as a chip, for either agent, and sends nothing (drawing `b-continue`).

**When it is written (R6).** Each note costs one turn of his plan, as
Ghost cells' suggestions do, which is why their switch starts off
(`design.md` section 5, "Ghost cells"). So: only when he presses Hand
Over…. (B is also offering "Hand over from …?" on the new conversation
page after a conversation that changed files, drawing `b-offer`; C is
after every long turn, by itself.)

**What changes in code.** The menu item and the card
(`app/src/agents/view.rs`, `mod.rs`), keeping the note
(`crates/daemon/src/chats.rs`, one more file in a conversation's folder),
the Continue row and the chip (`view.rs` `start()`, `composer.rs`).
Small: the summary itself exists.

**Rules it changes.**

- `agents.md`, context panel: the summary is kept, and offered on
  Continue.
- `agents.md` says exporting a conversation is not planned; a kept note
  is not an export (it stays in `.sandhill/agents/`), but it is the
  nearest thing, so it is named here.

**Recommendation: only if A is not built.** With A, the notes card at the
end of a piece of work is the hand-over, kept for every later
conversation and for him; a second kind of note would say the same thing
twice.

## 6. Idea C: Sandhill's tools for agents started outside it

**What it would be.** A card, from the project's ☰ menu, "Use Sandhill's
Tools from Your Own Agent": for Claude Code and for Codex, the one command
that adds Sandhill's tool server for this project to an agent he starts
himself, with Copy beside each, and a tick "Only the tools that read"
(drawings `c-all`, `c-read`). The command names the `sandhilld` of the
device the project is on, so an agent he starts on the lab server over ssh
uses the lab server's. Given no `--socket`, `sandhilld mcp` already finds
the running Sandhill's own socket in its usual place
(`crates/daemon/src/main.rs`); only `--read-only` is new. He runs the
command; Sandhill never changes the agents' settings (`design.md` section
5: the CLIs stay unmodified).
Optionally a short Skill telling such an agent Sandhill's rules (read the
notes first, put code in his document).

**What the outside agent could then do.** Read his live sessions, outputs,
plots, jobs and the Guide; with the tools that change things, run code in
his sessions and edit his notebooks. Its approvals would be its own, in
its terminal: Sandhill's cards in the AI pane, and its conversation record,
wouldn't see it. The Guide's own Run card would still appear in the Guide
for `guide_run`.

**Rules it changes.** `agents.md`, The agents: "No Sandhill-written skills
for other tools until Juanjose asks"; and phase B's rule that every agent
run asks on Sandhill's own card would hold only for the Guide, not for
code an outside agent runs in his sessions.

**What changes in code.** The card (a ☰ menu item and a card in
`app/src/`), a read-only mode for `sandhilld mcp` (`crates/daemon/src/mcp/mod.rs`
already marks the read-only tools: `read_only_tools`), the Skill's text.
Small to medium; the cost is mostly the safety questions above.

**Recommendation: not now.** He works in Sandhill's AI pane, where both
agents already have every tool, with Sandhill's cards and record. If he
finds himself running Claude Code in a terminal on the lab server, the
read-only form (R7 B) is the safe first step.

## 7. Looked at and not proposed

- **The task map** (the agent lays out the task's parts and their state):
  the Guide's step list is that for guided work, and Claude Code's own
  to-do list already shows as a step in the conversation ("Update the to-do
  list").
- **"Checks passed" or "understood" when accepting an answer**, with what
  would change your mind: thoughtful, but a ritual on every answer; the
  report's Methods already say what an AI proposed and he approved.
- **Notes pinned to exact lines or table rows**: `@`, `#` and Ask AI About
  Selection cover asking about a place; keeping such notes is a larger
  feature of its own.
- **A graph of which script made which file**: large, and the Guide's
  record already holds this for its steps.
- **Watching an outside agent's actions**: only useful with C.
- **Agents arranging the window's panes**: Sandhill's layout is his.

## 8. Drawings

All from the test app (section 1), at 1,650 × 962 points, light and dark
(`-light.jpg`, `-dark.jpg`), cropped to the part that changes. In
`docs/design/ui/rho-ideas/`:

| Picture | What it shows | Question |
|---|---|---|
| `a-start` | The new conversation page: Project notes, their open items, Continue | R1 |
| `a-card` | The card at the end of a reply: Codex suggests adding to the project notes | R1, R3 |
| `a-file` | `.sandhill/notes.md` in the editor's Rendered view | R2 |
| `a-self` | The agent writes the notes itself, here because he asked (R3 C; B looks the same without the asking): its steps and the reply's file card | R3 |
| `a-read` | A new conversation's first step: Read the project notes | R4 |
| `a-chip` | A Notes chip in the message box, as the Guide chip | R4 |
| `a-stale` | The notes block saying a section may be out of date | R5 |
| `b-card` | The hand-over card at the end of the conversation | R1 |
| `b-menu` | Hand Over… in the conversation's menu | R6 |
| `b-offer` | "Hand over from … first" under Start with | R6 |
| `b-continue` | A Continue row with a kept hand-over, and its chip in the box | R1 |
| `c-all` | The card with the commands for an outside agent, all tools | R7 |
| `c-read` | The same with "Only the tools that read" ticked | R7 |

## 9. Questions for Juanjose

- **R1. What to borrow for carrying work between conversations?**
  A. Project notes (recommended). B. A hand-over note only. C. Both.
  D. Neither for now.
- **R2. Where do the project notes live?** A. `.sandhill/notes.md`, kept
  with the project, ignored by git (recommended). B. `NOTES.md` at the
  project's top, beside his files and kept by git.
- **R3. Who writes the notes?** A. The agent suggests a section as a card;
  nothing is written until he presses Add (recommended). B. The agent
  edits the file itself at the end of a piece of work; the reply's file
  card shows it with Review. C. The agent edits it only when he asks.
- **R4. How does a new conversation get the notes?** A. The agent reads
  them itself with `notes_read`; nothing is added to his messages
  (recommended). B. A Notes chip in the message box, like the Guide chip,
  adds the open items to the first message.
- **R5. Mark a finding when a file it names changes later?** A. Yes,
  "may be out of date", changing nothing by itself (recommended). B. Not
  now.
- **R6. When is a hand-over note written?** (Only if B is picked.) A. Only
  when he presses Hand Over… (recommended). B. Also offered on the new
  conversation page after a conversation that changed files. C. After
  every long turn, by itself.
- **R7. Sandhill's tools for agents he starts outside Sandhill?** A. Not
  now (recommended). B. The tools that only read. C. All the tools, with
  the outside agent's own approvals.

**His answers (2026-12-17).** The questions page was published with R1–R7
asked as Q1436–Q1442, in the same order, and he chose A for every one:

| Question | Asked as | Answer | What it means for the build |
|---|---|---|---|
| R1 | Q1436 | A | Project notes (idea A) are built; the hand-over note (B) is not |
| R2 | Q1437 | A | The notes are `.sandhill/notes.md`, ignored by git |
| R3 | Q1438 | A | The agent suggests a section as a card; nothing is written until he presses Add to Notes |
| R4 | Q1439 | A | The agent reads the notes itself with the read-only `notes_read`; nothing is added to his messages |
| R5 | Q1440 | A | "May be out of date" from SHA-256 fingerprints, changing nothing by itself |
| R6 | Q1441 | A | Nothing to build: it applied only if B was picked, and B wasn't |
| R7 | Q1442 | A | Nothing to build: "not now" |

## 10. What was built (2026-12-17)

Idea A, as section 4 describes it, in every project conversation with
Claude Code or Codex. Nothing is built for R6 (Q1441), which applied only
if the hand-over note was picked, or for R7 (Q1442), "not now".

**The agent's two tools** (`crates/daemon/src/mcp/notes.rs`).
`notes_read` gives the notes as written, with a last paragraph naming the
sections that may be out of date and their files. `notes_suggest` takes a
title and the four parts (Found, Decided, Files, Still open) and writes
nothing: it answers that Sandhill shows the section as a card. Both are
marked as only reading, so neither Claude Code nor Codex asks before
them, as `guide_suggest` (section 4: "never asks"); the writing is done
by Add to Notes, which he presses.

**What the agent is told** (`crates/daemon/src/agents.rs`,
`mcp/notes.rs`). In every project conversation: when a piece of work ends
with a result, a decision or an open question, suggest one short section
once, and never write the notes file itself or repeat the section in the
reply. Only when the project has notes: read them first with
`notes_read` (in a guided analysis, after `guide_state`, keeping to what
the Guide doesn't record).

**The file** (`crates/daemon/src/projects/notes.rs`). `.sandhill/notes.md`
starts with a short heading and a line saying what it is for. A section
is written as `## Title`, a line "Codex · 2026-12-17 · from “the
conversation's name”", then each part that has something: its name in
bold over a list, one item to a line, so a part with several items keeps
them apart. A new section goes after the last, as section 4 says ("only
appends or replaces whole sections"), where the drawing's opening line
said "newest first"; the page shows the newest section's open items
first. A section with the same title is replaced where it stands;
everything else in the file stays as it was, byte for byte. A section
he wrote himself is read however its parts are marked (`**Found**`,
`### Found`, `Found:`), and also as the drawing wrote them, each part's
name in bold at the start of its line (`- **Found:** 1,163 genes`,
`**Files:** samples.csv, analysis.qmd`).

**What else is kept, and where.**

- The fingerprints of the files a section names go beside the notes, in
  `.sandhill/notes.json`, ignored by git like `notes.md`; the same Add
  writes both and the `.gitignore` lines.
- Dismiss writes nothing in the project: the dismissed cards are kept in
  Sandhill's own state folder, one small file per project, because
  `.sandhill/` is made only by his own action (`design.md` 5c).
- A fingerprint is the file's size, time and SHA-256. Another size means
  changed; the same size and time means unchanged; otherwise the SHA-256
  decides. Files over 1 GB keep their size and time only, so a section
  naming a large BAM doesn't make Add slow. Only files inside the project
  count, never those in `.sandhill/`; a file that has gone counts as
  changed.

**The AI pane** (`app/src/agents/notes.rs`, with small changes in
`chat.rs`, `view.rs`, `chat/step_details.rs`, `edits.rs`, `checks.rs`
and `workbench.rs`).

- After a finished turn, each section the agent suggested (the latest for
  a title) is a card on the floating surface, under the reply's footer
  and its suggestions, as drawn: the agent's mark, "Codex suggests adding
  to the project notes", the title and the parts (a bullet for each item
  when a part has several; the files on one line), then Dismiss and Add
  to Notes. A title already in the notes adds "Added, it
  takes the place of the section with the same title." Once added the card
  is one line, "Added to the project notes", with Open; once dismissed it
  goes. Both choices are kept, so the card doesn't come back.
- The new conversation page shows, over Continue, "Project notes" with
  Open (the file in the Rendered view), "1 section · Codex added it
  today", the out-of-date line with the warning mark when a file changed,
  then "Still open" with at most three items ("2 more in the notes"); a
  press puts the item in the box and sends nothing.
- The notes are read again each time the new conversation page shows, so
  a file changed since shows there, and when another window adds or
  dismisses (`notes_changed`).
- The notice before the first message names the project notes when the
  project has some, in Explore and in a guided analysis.
- The agent's steps read "Read the project notes" and, once done,
  "Suggested a section for the project notes".
- The check aid's `agent notes add|dismiss|open|load|state` presses the
  latest card's buttons, opens the notes and says what the page knows.

**Tests.** The file's reading, writing, replacing, record and fingerprints
(`crates/daemon/src/projects/notes/tests.rs`, eleven examples and two
property tests, also run at 10,000 cases, their words including the
parts' names); the two tools through a real
`sandhilld mcp` and the daemon's calls
(`crates/daemon/tests/project_notes.rs`); what each agent is told
(`agents.rs`); the page's lines (`app/src/agents/notes.rs`); the card's
place after the footer, which keeps its suggestions
(`app/src/agents/chat/tests.rs`); the notice in a guided analysis
(`app/tests/guide_ai.rs`); and the AI pane with the Codex stand-in
(`app/tests/agent_notes.rs`): the card
writes nothing, Add writes the section and the `.gitignore` lines, a
Still open row fills the box and sends nothing, the next conversation
reads the notes first, a changed file marks its section, and Dismiss
leaves the notes as they were. Every example is GEO's GSE52778 (airway
cells from four human donors, treated with dexamethasone). No real agent
was started.

**Checks.** `cargo fmt` and `cargo clippy -D warnings` in the workspace
and `app/`. The workspace's tests: 1,596 passed and 5 failed, all from
this Mac's R having PubOmixR 0.3.5: four say so (the figure tests have
wanted 0.3.7 or later, one of them exactly 0.3.9, since 2026-12-16), and
the fifth finds no MA plot, which the Guide's `quick.R` skips below
0.3.7; nothing in R was changed. The app's tests: 1,460 passed and none failed;
after the card moved under the footer and gained its bullets, the app's
unit tests (1,380), `agent_notes` and `guide_ai` passed again on the
final code.

**A property test's counterexample.** `upsert_keeps_everything_else`
failed on its first run: a file holding only the word "a", to which a
section titled "a" was added. Sandhill put a blank line between his words
and the new section, which the property didn't allow. The code was right
(a heading reads best after a blank line); the property now allows only
line breaks to be added before the new section. The shrunk case is kept
as its own test, `a_first_section_after_words_of_ones_own_follows_a_blank_line`,
and in `crates/daemon/proptest-regressions/`.

**Seen while building, not changed.** The new conversation page's own
refresh (`refresh_start` in `app/src/agents/mod.rs`, which fills Start
with's table rows) is set up before the window is connected to the
daemon. It stops at once without reading anything, so it is never run
again: in the app's own test, with a line printed for the check (since
removed), it never ran once a project was open. The notes have their
own watcher instead; `refresh_start` is left as it was.

**Fixed afterwards (Juanjose, 2026-12-17, Q1443: "修").** The page now
reads everything it follows before it looks for the daemon, so its
reading runs again: when the project opens or is trusted, when the
Console's session changes (by its id and language, not each new list of
the same sessions), when a run of one's own ends in the Console's session
(after Variables and the Data Explorer have asked for theirs) and when
the page comes back, and asks the daemon only while the page is on
screen (no conversation open, the AI tab in front, the right column
shown). Its live sessions' chips and "Summarise …" for the Console's
first table come back with it; when the kernel is busy, the rows the
session offered stay until the next reading. `app/tests/agent_start.rs`
failed on the code before (the page still said "Works on all of airway."
with Python running in the Console) and passes after: the live session
is named, a table made while the page shows is offered, one made while a
conversation shows is offered when the page comes back, and pressing the
row fills the box and sends nothing.

**Proof page**, in Chinese, with the pictures beside it:
`docs/design/ui/rho-ideas/built/proof.html`.
