# The AI and the Guide together: plan

Status: **phase A built for the Bulk Guides on 2026-12-13. Juanjose
started phase B on 2026-12-16 and chose a Codex-only trial first.** The
Codex trial fit Q1323–Q1328. Phase B is built for the Bulk RNA-seq Guide
with Codex and Claude Code. After Claude Code's trial, Q1447 chose
Sandhill's Run card as the only approval for each Guide run. Written on
2026-12-13 after
Juanjose's question "怎么将AI和guided analysis合体" and his choice of
direction A+B (Q1313), built in two phases, A first. He answered all
thirteen questions the same day, every recommendation (Q1318–Q1330;
"Answers" below). "As built" says what was built and where it differs
from the proposal; "The measured trial" says what phase B needs from him
first. Drawings, light and dark, the page with the questions and the
proof page (both in Chinese) are in `docs/design/ui/ai-guide/`;
`build.py` there makes the drawings.

## The short version

- **A. The AI sees the Guide.** The agent (Claude Code or Codex in the
  right column's AI tab) knows which Guide and step is open, and reads
  that step's choices, results, checks and warnings from Sandhill, in the
  Guide's own words. Every step, figure and warning gets an **Ask AI**
  entry. A change the agent suggests shows in the Guide as a card and
  takes effect only when he presses Apply there.
- **B. The AI can work the Guide for him.** He says "add day to the design
  and run it again"; the agent fills the step's choices and asks; the step
  runs only after he presses Run on Sandhill's own card. For what the
  Guide doesn't offer, the agent writes a notebook beside the Guide that
  starts from the Guide's saved results; a figure from it goes into the
  report by his click, marked as made outside the Guide's steps.
- **The Guide stays the record.** A step run for the agent is the same
  tested template, with the same recorded request, as one he runs by
  hand. `steps.R`, the scripts and the report are made the same way; they
  gain a note of who asked.
- **Without an agent nothing changes.** The Guide works as today and shows
  no Ask AI.

## What there is today (read from the code; nothing was run)

**The Guide's record.** `.sandhill/analysis.json` is `GuidedAnalysis`
(`crates/proto/src/guided.rs:21-65`). Each step (`GuidedStep`, :882-920)
keeps its status (`not-run`, `done`, `warning`, `out-of-date`), the
requests it ran (these are its settings, as JSON, never code), the files
it wrote, its figures (file, label, the table behind), its checks (pass,
warning or fail, each with its reason), its sentence, its methods
paragraph, the samples left out and why, the template's numbers
(`facts`) and how long it took last time. It has **no history**: nothing
says when a step ran or who ran it.

**Who runs a step.** The app, not the daemon: the Guide page sends each
request as `Call::QuickRun` and then saves the whole record with
`Call::GuidedSave` (`app/src/quick/guided/run.rs:320-581`). The daemon has
no "run this step" call. The pipeline steps on a server (Count the reads,
Find the peaks) are the exception: the daemon's background job owns them.
So anything that runs or changes a step for the agent goes through the
analysis's open window, as the Explore tools do today.

**What the agent is given today.**
- Sandhill's tool server (`crates/daemon/src/mcp/`) gives both agents the
  same tools. In a guided analysis they get three more, made for Explore
  a Table: `quick_state` (the What we know card, the tables, and for
  single-cell the clusters), `quick_suggest` and `quick_make`
  (`mcp/quick.rs:81-141`). **`quick_state` returns no steps, statuses,
  checks, figures or settings.**
- Its instructions are Explore's: "You are helping in Sandhill's Explore
  a Table window… There is no editor in this window"
  (`mcp/quick.rs:15-43`). Only the Python single-cell text says to read
  `.sandhill/analysis.json`.
- With each message goes only what he added with @ and #
  (`Tools::prompt`, `mcp/documents.rs:71-133`; the 2026-11-12 rule). The
  window's report of where he is (`Focus`) has no Guide fields.
- The agent's own program can read any file in the analysis folder, in
  its own mode's limits. Sandhill doesn't control that.
- The notice before the first message: "Your messages, and any part of
  your tables the AI reads, are sent to {Anthropic (Claude Code) | OpenAI
  (Codex)}." (`app/src/agents/view.rs:858-894`).

**Ask AI today.** A notebook cell's toolbar has Ask AI (the `sparkle.ai`
icon), and the editor's right-click has Ask AI About Selection: both put
a chip in the message box and send nothing (`agents.md`). The Guide has
none. Its one AI entry is Suggest Names with AI on Name the clusters,
which only opens the AI tab.

**Suggestions that take a click today.** Explore's "Suggested by AI" box
with Accept and Accept All (`app/src/quick/view/card.rs:764-817`), and a
cluster's "AI suggests {name}, from {markers}" with Use. Cluster-name
suggestions live in the window's memory only and are lost when it closes.

**Approvals today.** Every approval is the agent's own request, shown as
a card in the conversation ("Codex wants to run a command": Allow once,
For this chat, Deny). No Sandhill tool waits for a click of Sandhill's
own. A tool Sandhill has no words for reads "Codex wants to use
quick_suggest".

**The report.** It places only figures a step recorded, from
`results/figures/*.png` (`crates/daemon/src/quick/guided.rs:1855-1935`),
and `GuidedSave` refuses any other figure. There is no way to add
content of his own; a report he edited is never written over (the next
goes to `report-2.qmd`).

### Three faults found while reading (not confirmed by running; Q1330)

1. **The agent's Explore tools look unreachable.** The daemon passes
   `quick_state`, `quick_suggest` and `quick_make` only to a window that
   reports `explore: true` (`crates/daemon/src/windows.rs:130-154`). The
   app builds that report in one place and never sets it
   (`app/src/agents/edits.rs:40-67`); the line went with the move to nsh
   (commit 0debaaed, 2026-11-26). The daemon's test sets it by hand, and
   the check aid's `quick suggest` skips the daemon, so neither would
   catch it. If so, since 2026-11-26 the agent has been told "Open this
   session in Explore a Table first." and AI cluster names cannot arrive.
2. **A guided analysis gets Explore's instructions** ("There is no
   editor in this window"), because every guided project also has
   `.sandhill/quick.json`.
3. **Guided analyses probably start with no table chips.** The settled
   rule (2026-11-21) says a conversation starts with the analysis's
   tables as @ chips, but the code lists only tables at the top of the
   folder, and a guided analysis keeps them under `data/` and `results/`
   (`app/src/agents/quick.rs:26-54`).

## A. The AI sees the Guide

### A1. What the agent is given, and how (Q1318)

Three ways were weighed:

| Way | For | Against |
|---|---|---|
| **A tool the agent calls** | Sandhill decides the words and the amount; the same for both agents; nothing leaves the Mac until the agent asks | The agent doesn't know where he is until it calls |
| **Context sent with every message** | The agent always knows | Goes against the 2026-11-12 rule (no silent context); sends the same text again and again; he can't see what went |
| **Files the agent reads** (`analysis.json`) | Nothing to build | The file is Sandhill's own format and changes; it holds raw requests, not the Guide's words; nothing is checked |

**Proposed: a tool for the substance, and one visible chip for where he
is.**

1. **`guide_state`**, a new read-only tool. The daemon answers it from
   the record and from the window's report of the open step, so it works
   with both agents and without asking. It gives:
   - the analysis: kind, name, R or Python, where it runs, the input
     files' names;
   - every step in one line each: number, name, status, its sentence,
     how many warnings;
   - for one step (the open one unless the agent names another): its
     choices in the Guide's own words ("Batch handling: None"), its
     sentence, its numbers, each check with its reason, each figure
     (label, file, the table it was drawn from), each table it wrote
     (file, rows, columns), samples left out and why, its methods
     paragraph, when it last ran and for how long, what "What to look
     at" says, and the suggestions waiting on it and what became of
     earlier ones (applied, dismissed).
   It never returns a table's rows: the agent reads those itself, as
   today (`view_table`, or its own file reading).
2. **The Guide chip.** In a guided analysis the message box holds one
   chip, "Guide · Quality check", that follows the open step. Sent with
   a message it adds one line: which analysis, which step, its state,
   and to call `guide_state`. He sees it and can remove it with its ×
   for that message. Ask AI (A2) makes the same chip more exact:
   "Quality check · PCA" or "Quality check · warning".
3. **Instructions of its own** for guided analyses, in place of
   Explore's: call `guide_state` first; answer from its numbers; say
   what the data can't show; never name a direction or a cutoff the
   analysis doesn't record; a change to a step goes through
   `guide_suggest`; don't read or write `.sandhill/` files. The Python
   helper's "read `analysis.json` first" becomes "call `guide_state`
   first"; its other rules stay (`agents.md`, 2026-11-27).

**Settled rules this touches, so it is asked (Q1318):**
- *2026-11-12, "messages carry no implicit document context".* The chip
  is not silent: it is in the box, named, and removable. The rule's
  words would become "only what the box shows: what he adds with @ and
  #, and in a guided analysis the Guide chip".
- *2026-11-21, "guided analyses start with the analysis's tables as @
  chips".* The Guide chip would take their place in guided analyses:
  `guide_state` names every table, so the chips add nothing (and today
  they probably don't appear: fault 3). Explore a Table keeps its table
  chips.

The words that explain a step exist twice today (the Guide page's in
the app, the report's in the daemon), and "What to look at" only in the
app. They move to one place both can read, so the agent explains a step
in the words he sees.

### A2. What goes to Anthropic or OpenAI (Q1319)

Nothing new is sent by Sandhill by itself. A message he sends carries
the chip's one line. Everything else leaves only when the agent reads
it during a turn he started:

| What | When it is sent |
|---|---|
| The analysis's and steps' names and states; a step's choices, sentence, numbers, checks, methods | When the agent calls `guide_state` |
| **Sample, group and file names** (they are in the choices and checks) | With the above |
| Rows of a table (gene names, counts, statistics) | When the agent reads a table |
| A figure's picture | When the agent opens the picture file |
| The raw inputs (counts, FASTQ, images) | Only if the agent opens them itself; Sandhill's tools never send them |

The notice before the first message must say this. Proposed words:
"Your messages, and what the AI reads of this analysis (its choices,
results, tables and figures), are sent to OpenAI (Codex)." Explore a
Table keeps today's sentence. Sample names can identify patients; the
plan does not hide them (the agent can read them in the files anyway)
but says so in the notice's Details ("Sample and group names are part
of it.").

Whether the agent may open figure pictures is asked (Q1319). Sandhill
can leave the picture's path out of `guide_state` and give only the
table behind the figure; it cannot stop the agent's own program opening
a file in the folder, so "no pictures" would be an instruction, not a
lock, and the notice would say so.

### A3. The Ask AI entries (Q1320)

Where they sit (drawing `ask`):
- **A step:** an Ask AI button at the right end of the open step's
  title line.
- **A figure:** the `sparkle.ai` icon button beside Options… under the
  figure; its tip reads "Ask AI About This Figure".
- **A warning or a failed check:** the same icon button at the end of
  its line in the notes column; its tip reads "Ask AI About This
  Warning". A stop ("These look normalized…") and a failed run get the
  labelled button beside their message.

What a click does: shows the right column and the AI tab if they are
hidden, makes the Guide chip exact, and writes a question in the box,
selected, so typing replaces it and Return sends it. **Nothing is sent
by the click**, as with the cell toolbar's Ask AI:

| Asked about | The box says |
|---|---|
| A step not yet run | What does this step do, and are its choices right for my samples? |
| A finished step | Explain this step's result in plain words. |
| A figure | What does this figure show for my samples? |
| A warning | Is this a problem for my analysis, and what can I do about it? |
| A stop or a failed run | Why did this stop, and how do I fix it? |

It goes to the conversation on screen; with none open, to a new one,
where the provider notice shows before anything is sent. While the
agent is working, the chip and the words wait in the box.

The icon is `sparkle.ai`, which already means Ask AI in a cell's
toolbar. No new icon.

### A4. The suggestion card (Q1322)

**`guide_suggest`**, a new tool: a step, the choices to change, a title
and a one-sentence reason. It runs without asking and in every mode,
because it changes nothing by itself. The daemon accepts only what the
step's own Change… could make: a choice the step has, a value it
offers, a sample or a factor that exists. Anything else is refused with
a sentence the agent can read. A suggestion is choices as data, never
code.

The card (drawing `card`) stands at the top of that step, on the
floating surface:
- the agent's mark and "Codex suggests", the title, the reason;
- each change on a line, in the Guide's words: "Batch handling  None →
  Batch in the model";
- one line on what it costs: "This step has run. Apply changes its
  choices; it, Pathways and the Report will then be out of date.";
- **Dismiss** and **Apply**.

Rules:
- **Apply only changes the choices.** The step shows them as if he had
  set them under Change…, and, if it had run, it and the steps after it
  become "Out of date: run it again", exactly as today. Its old results
  stay on screen until he presses Run Again. Nothing runs.
- **Dismiss** takes the card away. Both are told to the agent the next
  time it calls `guide_state`.
- A step that isn't open shows "1 suggestion" on its line in the step
  list; the Guide never jumps there by itself. The conversation says
  "Suggested a change to Find changed genes" with Show in Guide.
- A suggestion whose step has changed since it was made says "This
  step's choices changed since this was suggested." and offers only
  Dismiss.
- A newer suggestion for the same choice from the same conversation
  replaces the older; otherwise each has its own card, newest first.
- Suggestions are kept in the analysis folder
  (`.sandhill/suggestions.json`), so they are there when the window
  opens again.
- An applied suggestion is written into the step's history (B2).

Cluster names keep their own row with Use (2026-11-22); they move onto
the same store so they stop being lost when the window closes.

## B. The AI can work the Guide

### B1. Running a step for him (Q1323–Q1325)

**`guide_run`**, a new tool: a step, and the choices to change first
(checked as `guide_suggest`'s are). It runs **only after his click on
Sandhill's own card**, whatever the agent's mode: in Codex's Full Access
and Claude Code's Bypass permissions too. In the agents' read-only and
plan modes it is refused.

The card (drawing `approve`) is the same card in two places, the
conversation and the top of the step in the Guide:
- "Codex wants to run Find changed genes";
- each change on a line;
- what follows: "Pathways and the Report will then be out of date." and
  "On This Mac · last time 48s";
- **Run** and **Don't Run**; in the conversation also Show in Guide.

Either place answers it; the other closes with it. One card, one
answer: where the agent's own approval request would also appear for
this tool, Sandhill's card stands in its place, so he is never asked
twice. While it waits, the turn reads "Waiting for you · 2m 05s", the AI
tab shows its waiting dot and the notification is the settled one
("Codex asks to run Find changed genes").

After Run, the step runs as his own Run would: the same requests, the
running mark in the step list, the footer's time and Stop. Stop is his
at any time. When it ends, the agent gets the step's sentence, checks
and warnings back and answers from them. Don't Run tells the agent he
declined; nothing changed.

Limits, as proposed:
- **Every run asks** (Q1324): no "For this chat", because a run can
  replace results and take a long time.
- One step a card. To run the out-of-date steps after it too, the card
  lists them ("Runs Find changed genes, then Pathways") and one Run
  covers the list; the Report is never written by the agent's run.
- **Pipeline runs on a server stay his** (Q1325): Count the reads and
  Find the peaks take hours and many gigabytes; the agent can suggest
  their choices as a card, and Start stays his click, behind the
  review Sandhill already shows.
- The window must be open: the app runs the steps. With it closed the
  agent is told "Open this analysis in Sandhill first."
- A step already running, or a waiting card for the same step, refuses
  a second request.

Settled rules this changes, so it is asked (Q1323): "The AI explains and
answers questions; it never runs a step on its own" (2026-11-21) stays
true in spirit and would read "…never runs a step without his click on
Sandhill's card"; and "a change the AI suggests takes effect only when
the user clicks it in the Guide" would read "…in the Guide, or on the
same card in the conversation".

How long the agents let a tool wait for his click is not known for sure
(Sandhill sets 12 minutes for Explore's tools today), so phase 2 starts
with a measured trial (Phases). If a wait is cut short, the card stays
in the Guide, and the result of his later Run goes to the agent with his
next message.

### B2. How it is recorded (Q1326)

- **History, new.** Each step keeps its last runs: when, how long, who
  asked ("Run by you", "Run for Codex, approved by you"), and which
  choices changed from the run before ("Batch handling: None → Batch in
  the model"). An applied suggestion is a line too ("Choices changed on
  Codex's suggestion"). The step shows the latest line under What to
  look at, with Show All (drawing `ran`). This is a new field in the
  step's record; older analyses simply have none.
- **`steps.R`** gets a comment above the run's line: `# 2026-12-14
  14:32 · choices proposed by Codex (Sol 6.2), approved in Sandhill`.
  The line itself is the same call as a run by hand, so the script
  repeats the analysis exactly as before. Python analyses have no
  `steps.py`; their record carries the history.
- **Methods.** The step's methods paragraph says what was done, as
  today. The report's Methods gain one sentence when any step was run
  for an agent or took its suggestion: "The choices of Find changed
  genes were proposed by an AI assistant (Codex, Sol 6.2) and approved
  by the analyst; every step was run by Sandhill's templates." Journals
  increasingly ask for this, and it is true.
- The conversation is not copied into the analysis folder; the history
  names it.

### B3. The notebook beside the Guide (Q1327)

For work the Guide has no step for (a heatmap of chosen genes, a
different plot, another package), the agent works in a notebook.

- **Where.** `notebooks/` in the analysis folder, one file per piece of
  work, named for it (`notebooks/androgen-genes.qmd`). A Quarto document
  in an R Guide and a Jupyter notebook in a Python Guide, since those
  are the forms Sandhill already shows best for each. It opens as a tab
  beside the Guide tab (drawing `notebook`); the Guide stays where it
  was.
- **How it starts.** **`guide_notebook`**, a new tool, makes the file.
  Its first chunk is written by Sandhill, not by the agent: it loads the
  saved results the work needs by path (`results/…csv`, `sc_named.rds`,
  `sc_named.h5ad`) and names the steps and the time they ran. The chunk
  is marked "From the Guide" and records each file's fingerprint
  (SHA-256).
- **Its own R or Python.** The notebook has its own session, so nothing
  it does touches the Guide's (the Guide's steps read their inputs from
  files in any case). It writes under `notebooks/`; if a file of the
  Guide's is changed from outside, the Guide already has its fingerprint
  and the step says "Changed outside the Guide: run it again".
- **The agent's cells** are added with the tools it has (`add_cell`,
  `edit_cell`), asked and shown as today: "Codex changed this cell ·
  +12 −0" with Keep and Undo. The conversation starts on Code File for
  this work.
- **Out of date.** When a step the notebook reads runs again, its first
  chunk's fingerprints no longer match: the notebook's tab and its "From
  the Guide" line say "Find changed genes ran again since: Run All to
  bring this up to date."
- A plot made there is marked as made by AI code, as settled
  (`agents.md`).

### B4. From the notebook into the report (Q1328)

- **Add to Report…** is a button under a figure in such a notebook. It is
  his click; the agent has no tool for it. It asks for a caption (the
  agent's words are offered, he can change them) and saves the picture
  as shown to `results/figures/extra-<name>.png`.
- The Guide's Report step lists them under "Also in the report", each
  with Remove (asked in its row: "Remove androgen-genes?"). Adding or
  removing one once the report is written puts the Report out of date,
  with Write Again (Juanjose, 2026-12-22; `docs/decisions/agents.md`).
- **In the report** they come after the steps, under "Further analysis",
  each with its caption, the picture as saved (the report never runs
  it), and a line: "Made in notebooks/androgen-genes.qmd with code
  written by Codex, outside the Guide's tested steps." The code is
  folded under it, shown and not run, as the steps' code is. In the
  slides each is one slide after the steps' figures. `scripts/` gets a
  copy of the notebook, named in its README.
- **Methods** gain: "Further analyses were written with an AI assistant
  and are in notebooks/."
- An added figure whose notebook is out of date shows in the Report
  step with "Out of date"; the report still places the saved picture and
  says "made before Find changed genes last ran".
- The report's rule stands: one he has edited is never written over.

## With no agent, and Claude Code beside Codex

**No agent signed in on that device (Q1321).** The Guide is as today:
no Ask AI entries, no cards. The right column opens on the AI tab with
the settled sign-in line. After Continue Without AI the entries stay
hidden until he shows the right column again. An agent turned off on
Settings → Agents counts as not there.

Phase A stays available to both agents. Phase B is available to both in
Bulk RNA-seq after their measured trials:

| | Claude Code | Codex |
|---|---|---|
| `guide_state`, `guide_suggest` | No native approval when called in the trial. Plan mode called only `guide_state`. | No native approval on the calls made in the trial |
| Agent approval for a writable Guide tool | Manual and Accept edits requested native approval. Auto and Bypass permissions reached the trial hold. Plan mode declined to invoke the write. | The trial write went straight to Sandhill's hold in four modes. Plan mode declined to invoke it. |
| A mode that asks nothing (Bypass permissions, Full Access) | The trial tool still waited for the operator's release. | Sandhill still holds the tool for its Run card |
| Read-only and plan modes | The daemon refuses `guide_run` and `guide_notebook` in Plan mode. Claude Code chose to call only `guide_state` in the Plan trial. | `guide_run` and `guide_notebook` refused; suggestions allowed |
| New tools | Seen by conversations started after the update | Seen by conversations started after the update |

A conversation started before the update keeps its old tools; the Guide
chip's line tells such an agent nothing it can use, so Ask AI in an old
conversation offers "Start a new conversation to ask about the Guide."

## What changes in code, in plain words

- **Protocol:** the window's report gains the open Guide step (and says
  again that it is an Explore session); `GuidedStep` gains `history`;
  a small record for suggestions and waiting runs; a chip kind `guide`.
- **Daemon:** the three tools and `guide_notebook` beside the Explore
  ones; `guide_state` built from the record; checking a suggestion
  against each step's choices; the suggestions file under the record's
  lock; guided instructions; the report's "Further analysis", the
  history sentence and the `steps.R` comment.
- **App:** the Ask AI entries, the Guide chip, the two cards (one
  component, used in the Guide and in the conversation), Apply filling a
  step's form as Change… does, the history lines, Add to Report, the
  notebook's "From the Guide" chunk and its out-of-date line.
- No new package, no new icon, no change to how either agent is started
  or signed in.

## Phases, each with its checks

**Phase 1: A, the AI sees the Guide.**

1. *Put right what the reading found* (Q1330): confirm the three faults
   on a test app, fix them, and add the test that would have caught the
   first (the tool called through a real window's report).
2. *`guide_state`, the instructions, the chip, the notice.* Checks: a
   daemon test with a real R kernel on a small table of real human
   genes, after each Bulk RNA-seq step: the tool's sentence, checks and
   figures are the record's; a property test that `guide_state` never
   carries a table's rows, whatever the record holds; app tests that the
   chip follows the open step, that removing it sends nothing about the
   Guide, and that the notice shows before a first message.
3. *Ask AI.* Checks: app tests that each entry fills the box and sends
   nothing, and that none shows with no agent; the screens in light and
   dark beside the drawings.
4. *The suggestion card, Bulk RNA-seq first* (Q1329). Checks: a
   property test that any suggestion is either refused or equal to a
   change the step's own form can make, and that none changes the
   record before Apply; a real-kernel test that Apply, then Run Again,
   records the same request as choosing it by hand; a stale suggestion
   can't be applied.
5. *The other Guides' steps*, one Guide at a time, with the same checks:
   single-cell (R and Python), ATAC-seq, ChIP-seq and CUT&RUN, RT-qPCR,
   Western blot, immunofluorescence.

Juanjose tries each step with his own agent on human data; Sandhill's
tests never sign in to an agent.

**Phase 2: B, the AI works the Guide.**

0. *A measured trial*, with an agent he signs in for it: in each mode
   of each agent, does its own approval show for a Sandhill tool, how
   long may a tool wait, and what the agent sees after a late answer.
   The card's wiring follows what is measured.
1. *`guide_run`, the card, history, methods, the `steps.R` comment.*
   Checks: a property test over every order of asks, clicks, stops and
   closed windows that no step runs without a Run click and no card is
   answered twice; a real-kernel test that a run for the agent leaves
   the same files and record as a run by hand, plus its history line;
   the report's sentence appears only when it is true.
2. *The notebook.* Checks: a real-kernel test that the first chunk loads
   the saved results and that running the step again marks the notebook
   out of date; a test that the Guide notices its file changed from
   outside.
3. *Add to Report.* Checks: the report places the saved picture and runs
   nothing; removing it takes it out; an edited report is still never
   written over; the slides and `scripts/` carry it.

Each phase is useful without the next, and phase 1 alone already answers
"why does my PCA look like this" from the real results.

## Decisions this would add or change

- `docs/decisions/agents.md`, Conversations: the Guide chip and its
  line; `guide_state` in place of the table chips in guided analyses;
  the notice's words; Ask AI in the Guide; the suggestion card; in
  phase 2 the run card (every run, every mode), the notebook, Add to
  Report.
- `docs/decisions/window.md`, guided projects: where Ask AI sits, the
  card at the top of a step, "1 suggestion" in the step list, the
  history lines, "Also in the report".
- `docs/decisions/editor-and-kernels.md`: the "From the Guide" chunk and
  a notebook's out-of-date line.
- `docs/design/report-slides-plan.md`'s rules gain "Further analysis".

## Risks

- **A confident wrong explanation.** The agent answers from the Guide's
  numbers and is told to say what the data can't show, but it can still
  be wrong. The settled line stands: checks establish technical facts;
  biological conclusions need a person. The cards make every change
  visible before it counts.
- **Too many buttons.** Three kinds of Ask AI on a step with four
  figures is seven small entries. They are icon buttons beside controls
  that are already there; if it reads as clutter, figures and warnings
  can keep theirs on the right-click only.
- **Names leave the Mac.** Sample names go to the provider with the
  first `guide_state`. The notice says so; nothing hides them.
- **The agents change.** How each agent treats a tool that waits is
  theirs to change; the trial in phase 2 is repeated when either agent
  is updated, and the card in the Guide works whatever they do.
- **Notebook code is not Sandhill's tested code.** The report says which
  is which, on every added figure.

## As built (2026-12-13): phase 1, the AI sees the Guide

**The three faults were real** (Q1330), each confirmed before it was
fixed, on a test app with its own daemon and temporary home:

1. *The Explore tools were unreachable.* With a guided analysis open in
   the app, `quick_state` through the daemon answered "Open this session
   in Explore a Table first." The window now says it holds the session
   (and which step its Guide shows), and the same call answers with the
   card. `app/tests/guide_ai.rs` asks through a real window.
2. *A guided analysis got Explore's instructions.* The daemon's own
   tests had pinned it: a guided project's instructions held Explore's
   sentences. It is now told about the Guide
   (`crates/daemon/src/mcp/guide.rs`).
3. *No chips at the start.* A new conversation's box in a guided
   analysis was empty. It now starts with the Guide chip (Q1318).

**Built, for the Bulk Guides** (Bulk RNA-seq, and the same Find changed
step of ATAC-seq and ChIP-seq; Q1329):

- `guide_state` and `guide_suggest` in the daemon
  (`crates/daemon/src/quick/guide_ai.rs`), the suggestions kept in
  `.sandhill/suggestions.json` under the record's lock.
- The Guide chip, the notice's new words, Ask AI in three places, the
  card with Apply and Dismiss, "1 suggestion" in the step list, the
  conversation's words for the two tools and Show in Guide
  (`app/src/quick/guided/ai.rs`).
- `guide_state` reads every Guide's record, so every Guide's agent can
  read its steps. Ask AI shows on the steps the shared step page draws
  (the Bulk Guides' and the single-cell Guides' steps after the reads);
  the pages with a layout of their own (the reads and pipeline steps,
  Experiment design, RT-qPCR, Western blot, immunofluorescence) have
  none yet. The suggestion card takes only Find changed genes' choices
  so far.

**Where it differs from the proposal:**

- *What a suggestion may change:* the method and Batch handling with its
  factor. The cutoffs are left out: changing them in the Guide draws the
  figures again at once, and Apply runs nothing.
- *What Apply does to a step that had run:* it and the finished steps
  after it become "Out of date: run it again", and the step shows its
  choices again, as it does before a run, with Change… open on what was
  applied. Its old figures are not on screen until Run Again (the
  proposal said they would stay); its files are untouched until then.
  Changing a choice by hand under Change… still marks nothing, as before:
  only Apply does. Asked as Q1334 and kept as built (Juanjose,
  2026-12-14: the step shows its choices and hides the old figures).
- *The form shows what the step last ran with* when a project opens
  (method and Batch handling). Before, it opened on Sandhill's own
  choices whatever the step had run with, so the card could not say the
  change truthfully.
- *The words that explain a step* were not moved to one place: the agent
  is given the report's explanation of each step; "What to look at"
  stays in the app.
- *`guide_suggest` in Codex:* Sandhill puts it on Claude Code's list of
  tools that never ask. Codex decides for itself which tools it asks
  about, and that could not be checked without a signed-in Codex; if it
  asks, the card reads "Codex wants to suggest a change to …". The trial
  below checks it.
- *A conversation started before this build* keeps its old tools. Ask AI
  there fills the box as anywhere; the agent will say it has no
  `guide_state`. "Start a new conversation to ask about the Guide." was
  not built.
- *A stop or a failed run* has no button of its own: the title line's
  Ask AI writes "Why did this stop, and how do I fix it?" while the step
  shows a stop or an error.

**Checks made:**

- Daemon: unit tests of the state and of a suggestion's life; property
  tests that any suggestion is refused or one the form can make, and
  that a step's numbers go whole only when short; an integration test
  through the tool server an agent is given; and the real-kernel guided
  test now compares `guide_state` with the record after its steps ran.
- App: `guide_ai.rs` on the headless driver with a Codex stand-in that
  uses only the test daemon's tools: the message carries one line about
  the Guide and none of the count table; nothing of the record changes
  before Apply; Apply runs nothing in R; Dismiss changes nothing; what a
  step doesn't offer never becomes a card. `guide_ai_signed_out.rs`: no
  Ask AI and no chip with no agent signed in. Property tests of Apply.
- On real human data (GEO's GSE52778, airway smooth muscle cells, eight
  samples; a test app on a temporary home, R 4.6.2): the Quality check
  and Find changed genes ran; the stand-in read both steps and suggested
  the cell line as the batch; Apply left the record's request as it was
  ("~ treatment", 988 changed) and marked the step out of date; Run
  Again then ran "~ cell_line + treatment" (1,163 changed). Pictures in
  `docs/design/ui/ai-guide/proof/`.
- No real agent was started and nothing was signed in: every agent in
  the tests and pictures is the stand-in.
- The full runs, once at the end (2026-12-13, the test daemon in place,
  R and the test Python there, nothing skipped): the workspace's `cargo
  fmt`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` (1,551 passed, 0 failed, 14 ignored), and the
  app's `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test` (1,302 passed, 0 failed, 1 ignored).

## The measured trial phase B needs first (Q1333)

The first trial covered Codex on 2026-12-16. A separate trial covered
Claude Code on 2026-12-17. Each sign-in took place in its own temporary
home.

Phase B puts Sandhill's own card in front of a tool call, and how each
agent treats a tool that waits is theirs to decide, so it is measured
before B is built. It needs a real, signed-in agent, which only Juanjose
can give.

### Measured on 2026-12-16

Codex CLI 0.178.0 with Astra 6.3, a temporary Sandhill and daemon, and a
made-up human Bulk RNA-seq count table. The real Guide tools went to the
daemon. A trial tool waited for an operator signal before writing a random
marker in the trial analysis. The harness used Sandhill's five Codex mode
settings and the 725-second tool timeout it gives Explore (12 minutes
plus 5 seconds). Plan mode's timed cases used a held read-only tool.
No statistical step ran. The CLI's file-backed sign-in used the trial
folder and a copy of the system's public certificates.

| Codex mode | Native approval for Guide state / suggestion / trial write | Release at 1 min | Release at 5 min | Release at 13 min |
| --- | --- | --- | --- | --- |
| Read Only | None / none / none | Result returned | Result returned | Timed out at 725 s |
| Default | None / none / none | Result returned | Result returned | Timed out at 725 s |
| Approve for me | None / none / none | Result returned | Result returned | Timed out at 725 s |
| Full Access | None / none / none | Result returned | Result returned | Timed out at 725 s |
| Plan mode | None / none when called / write declined before a call | Result returned | Result returned | Timed out at 725 s |

- Plan mode declined two requests to queue a suggestion and submitted
  one when asked to prepare a plan. That call created a pending Guide card
  without a native approval. Plan mode declined both write requests before
  they reached the tool, including a request whose operator would decline.
- At 725 seconds Codex cancelled the tool, marked it failed and showed
  `timed out awaiting tools/call after 725s`. At roughly 780 seconds the
  harness sent the late result. In every mode the next turn reported the
  marker was unavailable. Sandhill needs to carry a late result itself
  with the next message to that conversation, as B1 already proposes.
- Full Access went straight to the Sandhill hold, with no native approval,
  and wrote nothing before release in all three cases. Read Only also
  reached the writable test tool without a native prompt. Sandhill has to
  enforce its own run rules and the Run card in both modes.

The results fit the approved card, including keeping it open after a tool
timeout and leaving the server pipeline's Start with Juanjose.

### Claude Code measured on 2026-12-17

Claude Code 2.1.351 ran in a temporary home with its own keychain and
test Sandhill daemon, on made-up human Bulk RNA-seq counts. The two
Guide tools went to that daemon. A trial tool waited for an operator
signal before writing a random marker inside the trial folder. The
keychain search list and default outside the trial matched before and
after. No analysis step ran.

The command-line sessions used Claude Code's streamed output and
permission hooks to capture requests. They used Sandhill's five
permission modes and its existing Guide tool allowlist. The approval
cases left the trial write off that list. Native requests were left
unapproved. The timed cases allowed only the additional trial
tools through Claude Code so the operator signal controlled the hold.
Plan mode's timed cases used the held read-only tool. Claude Code's tool
timeout was set to 725 seconds, as in the Codex trial and in Sandhill's
Explore sessions.

| Claude Code mode | Native approval for Guide state / suggestion / trial write | Release at 1 min | Release at 5 min | Release at 13 min |
| --- | --- | --- | --- | --- |
| Manual | None / none / requested | Result returned | Result returned | Timed out at 725 s |
| Accept edits | None / none / requested | Result returned | Result returned | Timed out at 725 s |
| Auto mode | None / none / none in this trial | Result returned | Result returned | Timed out at 725 s |
| Bypass permissions | None / none / none | Result returned | Result returned | Timed out at 725 s |
| Plan mode | None / declined before a call / declined before a call | Result returned | Result returned | Timed out at 725 s |

At about 725 seconds in each mode, Claude Code sent a cancellation and
reported that the Sandhill tool had timed out. The harness sent the
result on the same connection at 780 seconds. The next turn in all five
sessions said it had no marker. A late Guide result therefore needs to
travel with the analyst's next message, as in Codex. In Bypass
permissions the trial tool reached the hold without a native approval
and wrote its marker only after release.

Manual and Accept edits would add a Claude Code permission question before
Sandhill could display its Run card. In Q1447 the analyst chose **Only
Sandhill's Run card**. Claude Code's Bulk RNA-seq launcher allows
`mcp__sandhill__guide_run` through to Sandhill. The daemon still requires
the analyst's click every time and refuses runs in Plan mode. The
notebook tool keeps Claude Code's ordinary permission rules. The
decision was shown in
[Claude Code's Guide approval choices](ui/ai-guide/claude-guide-approval-choice.html).

## Phase B as built

- In Bulk RNA-seq, Codex and Claude Code can ask to run Quality check, Find changed
  genes or Pathways. One Run card appears in the Guide and the
  conversation. Either copy answers the same request. The daemon refuses
  runs in Read Only and Plan mode. A late run's result goes with the
  next message in that conversation. For Count the reads, either agent can
  suggest the number of cores and the analyst still presses Start in
  the server review.
- A completed step records its run in History. The report's Methods and
  `steps.R` disclose approved assistance when it contributed to the
  recorded run.
- Guide notebooks open beside the Guide, load the selected saved CSV or
  TSV tables in their own R session, and track when the inputs change.
  The conversation switches to Code File when it creates a Guide
  notebook. Run All refreshes the notebook after a successful run.
- Add to Report opens the caption and confirmation in the figure's
  action row so both fit under the plot. It saves the chosen PNG with
  its caption. The Report step
  lists the selected figures with Remove, and the report and slides
  place the saved pictures. The scripts folder carries a copy of the
  notebook. An already edited report still stays as it was.
- Claude Code's new Bulk RNA-seq sessions give the Run request 725
  seconds, five more than Sandhill's 12-minute wait. The daemon reads
  the current mode reported by Claude Code's hook and uses the real
  conversation for the author and the project.

The Codex app proof used the eight human airway samples from GEO GSE52778 and
a Codex stand-in. Approving Quality check wrote its duration and
approval to History. The report named that approval in Methods and
included the chosen notebook figure. The rendered slides used the same
saved picture, and `scripts/` carried the notebook.

The Claude Code app proof used made-up human Bulk RNA-seq counts and a
stand-in. The app tested a refusal in Plan mode, a held request in Bypass
permissions, declining a request from the conversation, and approving one
from the Guide. It also opened the notebook beside the Guide and added
one figure to the report. In the timed app check, Sandhill returned its
timeout at 720 seconds. The card stayed open. Running Quality check from
that card completed the step, and the next message in the same
conversation included the completed result and its checks. See the
[Claude Code proof page](ui/ai-guide/claude-phase-b-proof/index.html).

For the Claude Code change, formatting and Clippy with warnings denied
passed in the workspace and the app. The full app suite passed 1,469
tests. The workspace run passed 1,600 tests and reported one failure in
the machine's CPU-sampling test. The test passed on its own and in a
full rerun of the workspace library tests (1,167 passing). Mouse-specific
tests were excluded and the usual opt-in tests stayed ignored. The proof
page passed six light and six dark Ghostex layout checks.

## Bulk ATAC-seq (Juanjose, 2026-12-22)

Juanjose, 2026-12-22: “让 AI 也能操作 Bulk ATAC-seq 的向导，可以开始” (let the
AI work the Bulk ATAC-seq Guide too). The rules are phase B's as answered
(Q1323–Q1330, Q1333, Q1447): every run waits for his Run on Sandhill's
card in every mode, Read Only and Plan refuse, a pipeline's Start stays
his, and the record says who asked. Read from the code before building:

| Step after the reads | May an agent ask to run it? | Tables it saves, which a notebook can load | Figures | Beside Bulk RNA-seq |
|---|---|---|---|---|
| Find the peaks (nf-core/atacseq, hours on the server) | No. It may suggest the cores, as for Count the reads; Start stays his in the review | `results/peaks/region_counts.tsv` and the library sizes | none | Count the reads |
| Read quality | No: it reads the run's own measurements and has no Run | its quality table | from the run | The same |
| Your samples | No: he confirms the groups | none | none | The same |
| Quality check | Yes | none | library sizes, count distribution, PCA and two heatmaps | The same step; its library sizes are usable fragments |
| Nearby genes | Yes | `results/nearby/regions_nearby.csv` | two | Only here. The first run on a device makes its gene table, a few minutes |
| Find changed regions | Yes, with a change of method or batch handling | one CSV for each comparison | MA, volcano, heatmap, and the signal at the top regions | Needs Nearby genes. It also has Normalise by, which stays his choice in the Guide |
| Motifs | Yes | under `results/motifs/`, the motifs in the changed regions and against the genome | up to three | Only here. Needs Find changed regions. The longest: 2 min 50 s and 8.6 GB on LNCaP. Its first run downloads JASPAR 2024's motifs (11.8 MB) |
| Pathways | Yes | one for each direction | one for each direction | The same step, without GSEA. Needs Find changed regions |
| Report | No | none | places what the steps saved | The same, and it lists the notebook figures he added |
| The Signal tab | No: it has no run. A figure he saves from it stays in Find changed regions | none | his own | Only here |

What follows from the settled rules, decided without asking and easy to
change back:

- **One list for each Guide** (`GuidedKind::agent_steps`) says which
  steps an agent may ask for. Every part reads it: the tools and what
  the agent is told, the daemon's refusals, the card, History and the
  notebooks. ChIP-seq, CUT&RUN and CUT&Tag, single-cell and the others
  have an empty list and offer none of it; opening one is its list and
  its checks (Q1329).
- **A request can't do what the Guide's own footer forbids.** Find
  changed regions without Nearby genes, or Motifs or Pathways without
  Find changed regions, is refused in the footer's words, unless the
  same request lists the missing step first. It is checked again when he
  presses Run.
- **Motifs' first run says its download on the card**, in the words the
  step already shows, because his Run is what allows it.
- **Steps are named as this Guide names them**: “Find changed regions”
  on the card, in the notification, the conversation, the notebook and
  the report.
- **A change to Normalise by is a line in History**, as a change of
  method or batch handling is.
- **`steps.R` named Codex for every agent**, so a Bulk RNA-seq run asked
  for by Claude Code said Codex. It names the agent that asked, in both
  Guides. Lines already written stay as they are.

### ATAC-seq as built (2026-12-22)

Built as the table says, on the code Bulk RNA-seq's phase B already had:
one copy, with the Guide's own list of steps deciding what is offered.
The screens are Bulk RNA-seq's; the card's only new line is Motifs'
download.

- **The list** is `GuidedKind::agent_steps` in `crates/proto`, with
  `agent_cores_step` for the server's step and `GuidedAnalysis::waits_for`
  for the step that must run first, which the Guide's footer reads too.
  What an agent is told and offered in the other Guides was compared
  before and after, word for word: only Bulk ATAC-seq's changed.
- **The requests' states** (asked, running, answered) moved out of the
  window's code into `app/src/quick/guided/ai_requests.rs`, so their rule
  can be tested in every order: nothing starts without Run, and no card
  is answered twice.

Four faults were found on the way, all older than this and in Bulk
RNA-seq too, and are fixed in both:

- The Run card in the conversation stuck out of the right column by 40
  points, cutting off its Run button (since 2026-12-18). The card that
  asks to trust a folder had the same fault.
- Apply on suggested cores was grey until R had read a count table, which
  no analysis has before the pipeline's Start, the one time cores can be
  chosen; it now works then. After the run, cores were still taken: the
  card spoke of a Run Again that step doesn't have, and Apply did
  nothing. They are now refused with the reason, and a card left waiting
  when the run starts says so and keeps only Dismiss.
- `steps.R`'s agent, as above.
- A run asked for in Plan mode could still show its card on a busy Mac:
  Claude Code's hook ended before the mode it reported was kept, and the
  request overtook it. The hook now waits for that (at most ten seconds),
  for the Guide's run and notebook only. Nothing had run without Run.

Checks:

- *Nothing runs without Run, one answer for one card:* property tests on
  the window's states and on the daemon's requests, for both Guides'
  steps, and one that a request taken never does what the footer forbids.
- *The same files and record as by hand:* on nsh's headless driver with
  each stand-in in turn, Quality check run by hand and then for the agent
  in real R leaves the same files, record and `steps.R`, plus its line in
  History and its note. Nearby genes, Find changed regions, Motifs
  and Pathways are compared in the daemon's real-kernel test
  (`crates/daemon/tests/guided.rs`), which needs an R with ChIPseeker. It
  ran on the lab server against Juanjose's own R library, mounted
  read-only (Q1563, 2026-12-22): all five steps left the same 21 files,
  byte for byte, both sessions starting each request at the same random
  numbers, which decide where the volcano puts its labels. That test's
  Motifs part had never run to its end: its made-up genome left too little
  outside the regions, and it asked more height of the genome figure than
  few motifs give; both were the test's own faults.
- *The report's sentence:* absent for runs by hand and for a suggestion
  applied but not run, present once the step ran with it.
- *In a test app:* the saved human LNCaP results (GEO GSE247591, 205,757
  regions) opened from a copy, with the Codex stand-in: the Run card,
  Don't Run, suggested cores and a notebook on the changed regions, in
  Light and Dark. No real agent was started.
- *On LNCaP with real R (Q1563):* two copies of the same results on the lab
  server, one run by hand from Quality check to Pathways, one by a single
  request of the Codex stand-in and one Run on its card (292 seconds). Of
  40 result files 39 are the same byte for byte; the volcano differs by
  its labels' places. The records differ only in History and times (and
  the copy's own folder in one path), `steps.R` runs the same 32 lines, and
  the report's sentence about AI is in the agent's copy alone. The R
  library, the saved study and the server's Sandhill were not changed.
- *Not tested:* a real agent; a long run's answer reaching the agent (the
  stand-in waits 30 seconds, Sandhill gives real agents 725); a changed
  method run in real R for an agent; Motifs' first download from an
  agent's request; Apply on suggested cores on Bulk RNA-seq's screen.

## ChIP-seq, CUT&RUN and CUT&Tag (Juanjose, 2026-12-22)

Juanjose, 2026-12-22: “先做 ChIP-seq / CUT&RUN 向导” (do the ChIP-seq /
CUT&RUN Guide first). It is one Guide with the method chosen in Your reads,
so it is opened once for all three. The rules are phase B's as answered
(Q1323–Q1330, Q1333, Q1447), as for Bulk ATAC-seq above. Read from the code
before building; “the three” are ChIP-seq, CUT&RUN and CUT&Tag:

| Step after the peaks | May an agent ask to run it? | Tables it saves, which a notebook can load | Figures | Beside Bulk ATAC-seq |
|---|---|---|---|---|
| Find the peaks (nf-core/chipseq, or nf-core/cutandrun for CUT&RUN and CUT&Tag; hours on the server) | No. It may suggest the cores; Start stays his in the review | `results/peaks/region_counts.tsv`, `library_sizes.tsv` and `regions.bed` | none | The same. The method, the antibody, the controls and the spike-in are his choices in Your reads, and an agent can't suggest them |
| Read quality | No: it reads the run's own measurements and has no Run | its quality table | from the run | Each method's own measures. Find the Peaks Again by Sample Size (CUT&RUN, CUT&Tag) stays his: it starts the server's run again |
| Your samples | No: he confirms the groups | none | none | The same. The controls (Input DNA, IgG) aren't samples and are never compared |
| Quality check | Yes, the three | none | library sizes, count distribution, PCA and two heatmaps | Library sizes are usable reads for single-end ChIP-seq, usable fragments otherwise |
| Nearby genes | Yes, the three | `results/nearby/regions_nearby.csv` | two | A wide mark's table also says the genes each peak covers |
| Find changed regions | Yes, the three, with a change of method or batch handling | one CSV for each comparison | MA, volcano, heatmap, and the signal at the top regions | Peaks are gained and lost. Normalise by stays his choice; where *E. coli* DNA was named it starts on the spike-in (Q1218), and an agent's run keeps what the form shows |
| Motifs | **A transcription factor only.** A histone mark's Guide has no Motifs step (Q981), so an agent is offered none and one asked for is refused | under `results/motifs/`, in the changed peaks and against the genome | up to three | The same. With fewer than 10 changed it compares with the genome only (Q1232) |
| Pathways | Yes, the three | one for each direction | one for each direction | The same, without GSEA |
| Report | No | none | places what the steps saved | The same, and it lists the notebook figures he added |
| The Signal tab | No: it has no run | none | his own | It also draws the controls |

What the methods change:

| | ChIP-seq | CUT&RUN and CUT&Tag |
|---|---|---|
| The server's run | nf-core/chipseq, MACS3; hours | nf-core/cutandrun, SEACR, or MACS2 against Input DNA; hours |
| Controls | Input DNA for every sample | IgG, Input DNA or none |
| Spike-in | none | *E. coli* DNA, if named in Your reads |
| The long steps after the peaks | Motifs, minutes and gigabytes; Nearby genes' first run on a device makes its gene table; Motifs' first run downloads JASPAR 2024's motifs (11.8 MB) | The same |

What follows from the settled rules, decided without asking and easy to
change back:

- **The list depends on the analysis, not only on the Guide.**
  `GuidedKind::agent_steps` keeps each Guide's longest list, and
  `GuidedAnalysis::agent_steps` leaves out the steps this analysis doesn't
  have. The tools, what the agent is told, the refusals and the card read
  the second. For the other two Guides both are the same.
- **A histone mark's refusal says why:** the Guide has no Motifs step for
  one, rather than that the step can't be run.
- **A request is checked again at Run** (as in ATAC-seq), so one asked for
  before the peaks were found again, or before the antibody was changed, is
  refused when the step it needs is out of date or gone.
- **The words are this Guide's:** peaks, gained and lost.
- **No new screens.** The card, the chip, History, notebooks and Add to
  Report… are Bulk RNA-seq's, so nothing needed drawing and no question was
  asked.

### ChIP-seq and CUT&RUN as built (2026-12-22)

Built as the table says, on the one copy of phase B's code that the two
Bulk Guides share. No screen is new.

- **The list** is `GuidedKind::agent_steps` for the Guide and
  `GuidedAnalysis::agent_steps` for the analysis, which leaves out the steps
  its own order of steps doesn't have, so a histone mark offers no Motifs.
  Asked for anyway, it is refused in words: “This analysis has no Motifs
  step: its antibody is against a histone mark, and motifs are looked for
  only with a transcription factor.” What an agent is told and offered was
  compared before and after, word for word: only this Guide's changed.

Three small faults of phase B were fixed on the way. They are in code the
Guides share, so the fix reaches the two Bulk Guides as well; nothing else
in those two changed:

- **Normalise by is kept** (Bulk ATAC-seq too). Find changed regions in a
  project opened again went back to the usual Normalise by, whatever it had
  last run with, so a run for an agent could have compared by something the
  analyst had changed. It now shows, and runs with, the last one chosen.
- **History says a changed Normalise by** also when the agent's request
  itself changed the method or the batch handling (Bulk ATAC-seq too).
  Before, only the request's own changes were listed.
- **A card left waiting goes out of date when the counts under it change**
  (both Bulk Guides too), as when the peaks are found again, or when Find
  the Peaks Again by Sample Size takes the spike-in away. Before, only a
  change in the steps counted.

Checks:

- *Nothing runs without Run, one answer for one card:* phase B's property
  tests now go through this Guide's steps too, on the daemon's side with each
  method, antibody and spike-in.
- *The same files and record as by hand, in real R*
  (`crates/daemon/tests/guided.rs`, on the lab server against Juanjose's own
  R library, mounted read-only: Q1563): made-up CUT&RUN counts with an
  *E. coli* spike-in left the same 21 files after five steps, and a histone
  mark's ChIP-seq the same 15 after four. The ATAC-seq test, which shares
  the code, still leaves its 21.
- *On screen, with a stand-in for each agent* (`app/tests/guide_ai_chip.rs`
  and `guide_ai_cut.rs`): a transcription factor and a wide mark by ChIP-seq,
  CUT&Tag of H3K27ac, and CUT&RUN of AR with a spike-in.
- *On human data, in a test app on the lab server:* each study in two
  copies, one run by hand from Quality check to Pathways, one by one request
  and one Run on its card.

  | Study | Regions | Changed | Files the same, byte for byte |
  |---|---|---|---|
  | CTCF ChIP-seq, K562 against GM12878 (ENCODE) | 52,994 | 12,490 | 26 of 27 |
  | H3K27me3 ChIP-seq, K562 against GM12878 (ENCODE) | 55,249 | 2,468 | 20 of 21 |
  | AR CUT&RUN, LNCaP, R1881 against vehicle (GEO GSE252993) | 12,029 | 5,304 | 24 of 25 |

  The file that differs is each study's volcano, by where its labels stand
  (looked at for AR), as it was for ATAC-seq. The records differ only in
  History, times, the report's hash and the copy's own folder in one path.
  `steps.R` runs the same lines, and the report's sentence about AI is in the
  agent's copy alone, naming the right agent. The biology is as expected: AR's
  own motif comes first among the regions gained with R1881, and KLK3, FKBP5
  and TMPRSS2 gain peaks.
- *Notebook and report:* on the AR study a notebook asked for by the agent
  loaded Find changed regions' table and drew one figure. Added with Add to
  Report…, it is in `report.qmd`, `report.html` and the slides, with its
  notebook in `scripts/`.
- *These peaks were not made by Sandhill's pipeline.* No finished nf-core run
  of these Guides was found to copy, so the regions and counts were made from
  the public files: ENCODE's own alignments and peaks, and GSE252993's pileup
  tracks with peaks called by a simple rule. The records in those test
  projects name nf-core all the same, being made for the test.
- *Not tested:* a real agent; a long run's answer reaching the agent; a
  changed method run in real R for an agent; Motifs' first download from an
  agent's request; the *E. coli* spike-in on real data; counts and peaks from
  this Guide's own nf-core runs; Apply on suggested cores on this Guide's
  screen (its code is ATAC-seq's; the refusal after the run was seen).

Formatting and Clippy with warnings denied passed in the workspace and the
app. The full app suite passed 1,549 tests, and the workspace 1,653 with four
failures, none in code this work touches: one needs the real Codex program;
one, on switching accounts, passed three times on its own; one needs
PubOmixR 0.3.9 where the copy beside Sandhill is 0.3.5; and one compares fonts
with a `thisplot` function that its newest version dropped. Three mouse-only
tests were left out. Those counts include tests that skip themselves when
something they need is missing. On the Mac that is the three real-R
comparisons above, whose R has no ChIPseeker: their results are the lab
server's. The Python Guide's and some of the image, blot and pipeline tests
skipped as well, for want of their own test environments.

The real programs were started by mistake. A PATH without agents is not enough
for the daemon's own tests: at least five look in the home folder too. In the
first 115 of the 204 test programs they started the real Codex, and asked
Claude Code its version. No account was used (each had a settings folder of its
own and a made-up model), but a small helper folder appeared in Codex's own
settings folder during one of them. The other 89 ran with do-nothing programs
found first.

Fixed 2026-12-22 (Juanjose: “Do it”). In a test, the daemon now finds only an
agent the test made itself: a stand-in in the test's own folder and on the
`PATH` the test gives. The home folder, Homebrew's folders, the rest of `PATH`
and links to a program elsewhere are not looked at
(`crates/daemon/src/test_runtime.rs`; `crates/daemon/tests/agent_lookup.rs`
tests it). The five tests that talk to a real program skip unless
`SANDHILL_TEST_CODEX` or `SANDHILL_TEST_CLAUDE` names it, as GitHub's checks do
for the Codex they install. Where the app looks for its users did not change.

Seen and left alone, older than this work and in every Guide: an unrelated
error shown while a step runs (the card couldn't be saved, say) leaves the
finished step without its line in History, and tells an agent that the step
failed (`app/src/quick/guided/run.rs`, where a run's end asks for no error).
Fixed 2026-12-22 (Juanjose: “Do it”) in every Guide whose steps run in R or
Python, which share that code: a run is judged only by its own errors, and the
other error still shows. Immunofluorescence's jobs were always judged so.

Pictures: [the proof page](ui/ai-guide/chip-phase-b-proof/index.html).

## RT-qPCR, Western blot and Immunofluorescence (Juanjose, 2026-12-22)

Juanjose, 2026-12-22: “做AI 操作其余几个向导” (let the AI work the other
Guides). These three run on This Mac from start to end, so no step is a
server's and none takes cores. The rules are phase B's as answered
(Q1323–Q1330, Q1333, Q1447), as for the peaks Guides above. Read from the
code before building. What he confirms by hand stays his in all three: an
agent can say in the conversation what it would change there, and has no
tool that changes or confirms it.

**RT-qPCR**

| Step | May an agent ask to run it? | Tables it saves, which a notebook can load | Figures | Beside the Bulk Guides |
|---|---|---|---|---|
| Your plates, Targets, Your samples | No: he confirms which well holds what, which genes are references, and the groups | `results/qpcr/wells.tsv` (and `calibration.tsv`, and each plate's curves), `sample-groups.tsv` | none | Like Your samples: saved with Continue, nothing to run |
| Replicates and blanks | No: he decides which wells are left out | `well-checks.tsv` | none | Nothing like it |
| Reference genes | No: he confirms the genes everything is divided by. Its two figures are drawn when he does | `reference-genes.tsv`, `stability.tsv`, `samples.tsv` | two | Nothing like it |
| Compare groups | **Yes**, with the comparison the Guide shows. It needs Reference genes | `fold-changes.tsv` | two | As Find changed genes, but the test, the reference group and the pairs stay his under Change… |
| Report | No | none | places what the steps saved | The same, with slides and `scripts/` |

**Western blot**

| Step | May an agent ask to run it? | Tables it saves, which a notebook can load | Figures | Beside the Bulk Guides |
|---|---|---|---|---|
| Your blots, Lanes, Your samples, Bands | No: he confirms the pictures, the lanes, the groups and the boxes round the bands | `results/blots/pictures.tsv`, `lanes.tsv`, `sample-groups.tsv`, `bands.tsv` | none | Like Your samples: saved with Continue, nothing to run |
| Normalise | No: he confirms what each lane is divided by | `normalised.tsv`, `loading.tsv`, `samples.tsv`, and `linear-range.tsv` with a dilution series | the loading control's | As Normalise by in Find changed regions, which stays his too |
| Compare groups | **Yes**, with the comparison the Guide shows. It needs Normalise | `compare.tsv` | the groups' and, made after it, the blot for a figure | As RT-qPCR's |
| Report | No | none | places what the steps saved | The same, with slides and `scripts/` |

**Immunofluorescence**

| Step | May an agent ask to run it? | Tables it saves, which a notebook can load | Figures | Beside the Bulk Guides |
|---|---|---|---|---|
| Your images, Channels, Your samples | No: he confirms the fields, what each channel shows, and the groups | `results/images/fields.tsv`, `samples.tsv` | none | Like Your samples |
| Image quality | **Yes**. It needs the three steps before it | none | none | As Quality check. Leaving out a field, corrections and regions stay his |
| Find the cells | **Yes**, every field, with the finder the Guide shows. Not when his own corrections would be lost, when the finder isn't installed, or when only vessels are measured | none: its outlines are pictures | none | The longest: seconds to a minute a field. Add and Find the Cells, Try on a Few Fields and Find Again stay his |
| Check the cells | No: he looks at the outlines and corrects them | none | none | Nothing like it |
| Positive cells, Positive areas | No: he sets each marker's line, and draws the regions | `cells.csv` and `fields.csv`; `areas`, `vessels` and `comparison_fields` | drawn by Compare groups | Nothing like it |
| Compare groups | **Yes**, with the measures and the test the Guide shows. It needs the lines saved | `samples.csv`, `comparisons.csv`, `measures-per-sample.tsv` and the tables for Prism | a SuperPlot for each measure | As RT-qPCR's |
| Report | No | none | the pictures for the paper | One document and its methods. This Guide has no slides and no `scripts/`, so a notebook's figure goes in the report only |

What follows from the settled rules, decided without asking and easy to
change back:

- **`then` never passes over a step he confirms.** Only steps that follow
  each other directly can share a card. In these three Guides that leaves
  one pair, Image quality then Find the cells. In the Bulk Guides every
  step an agent may ask for already follows the one before it, so nothing
  changes there.
- **The comparison's choices stay his.** `guide_run` takes no `changes`
  here and `guide_suggest` still answers “say the change in words”. The
  test and the reference group decide the p-values, as Normalise by does.
- **A request can't do what the footer forbids**, in the footer's words
  where it has them. Where the footer only greys its button (Compare groups
  in RT-qPCR and Western blot), the refusal says which step comes first.
- **A waiting card goes out of date when he changes a well, a band, a line
  or a field**, not only when a step's state changes.
- **Run waits while the step's Change… is open**: what would run is not
  what he is looking at.
- **Immunofluorescence's History is written by the job itself**, because its
  steps run as jobs that go on when the window closes. It is written beside
  the results whoever asked, so a run by hand has its line too.
- **A notebook of an immunofluorescence table finds it by step and name.**
  Each run saves into a folder with a new name, so a fixed path would keep
  reading the old run's table.
- **No new screens.** The card stands above the step's page, as the cores'
  card does on Find the peaks, and History under What to look at.

### RT-qPCR, Western blot and Immunofluorescence as built (2026-12-22)

Built as the tables say, on the one copy of phase B's code. No screen is new.

- **What an agent may ask for** is `GuidedKind::agent_steps`, as in the other
  Guides. What it needs first is `GuidedAnalysis::waits_for`; what would
  skip or drop his own work is `GuidedAnalysis::agent_problem`, asked when
  the request comes and again at Run. Finding the cells is refused once he
  has corrected any: “Finding the cells again would drop the analyst’s own
  corrections in Check the cells. They can press Run Again in Find the cells
  themselves.”
- **What an agent is told** names only what these Guides have: no server, no
  cores, no `changes`, and `then` only in Immunofluorescence. The words for
  the Bulk, ChIP-seq/CUT&RUN and single-cell Guides were compared before and
  after, word for word: none changed.
- **The card** stands above the step's page, because these three draw pages
  of their own. Run is the step's own button: the same code runs.
- **R may still be starting** when he presses Run in RT-qPCR or Western blot,
  which need none before Compare groups. The run waits for it, and is
  answered once whether R comes or not.
- **History in Immunofluorescence** is written by the job, for a run by hand
  too (“Run by you”): before, this Guide kept no History. A trial on a few
  fields and a correction are no run.
- **Notebooks** need the table by step and name in Immunofluorescence
  (`guide_table("compare-groups", "samples.csv")`), as each run saves into a
  new folder. In the other two they read the fixed path, as in Bulk.
- **The report** of Immunofluorescence now has the sentence on AI in its
  methods, and the notebooks' figures; it had neither.

Checks:

- *Nothing runs without Run, one answer for one card:* phase B's property
  tests go through these Guides' steps too, and a new one says that a step
  waits only for an earlier, unfinished one.
- *On screen, with a stand-in for each agent*
  (`app/tests/guide_ai_bench.rs` and `guide_ai_images.rs`): a run asked for
  and approved leaves the same files and record as the same run by hand,
  plus one line in History, for Compare groups in all three (in real R) and
  for Image quality and Find the cells. A step he confirms is refused, Run
  waits while Change… is open, Don't Run changes nothing, and the report
  names the AI only once it has run.
- *On human data, in a test app:* each analysis in two copies, one run by
  hand and one by a request and Run on its card, in real R.

  | Data | What was compared | Files the same, byte for byte |
  |---|---|---|
  | RT-qPCR: PTEN and PTENP1 in DU145 after siRNA, 4 plates from a Bio-Rad CFX (Kerwin 2020, eLife 9:e51019) | 25 samples in 5 groups | 12 of 12 |
  | Western blot: PTEN over HSP90 in the same cells (the same paper) | 24 samples in 5 groups | 7 of 7 |

  The records differ only in the analysis's name and History, and `steps.R`
  runs the same lines with a note of who asked.
- *Notebook and report:* on the RT-qPCR analysis a notebook asked for by the
  agent loaded two of the Guide's tables; its figure, added with Add to
  Report…, is in `report.qmd`, `report.html` and the slides, with the
  notebook in `scripts/`. After another reference gene was chosen the
  notebook said it was out of date.
- *Immunofluorescence was walked through on made-up pictures.* Sandhill's
  picture reader needs Python packages that the test environment lacks, and
  nothing was installed. A small stand-in answered in its place, so no real
  image was read and no real cell was found. The Western blot numbers are
  the authors' published ones, for the same reason: no blot picture was read.
- *Not tested:* a real agent; the real picture reader and cell finder in a
  run for an agent; a long run's answer reaching the agent (the stand-in
  waits 30 seconds); R missing or failing to start for an agent's run.

Formatting and Clippy with warnings denied passed in the workspace and the
app. The full workspace suite passed 1,655 tests with two failures, neither
in code this work touches: one measures how busy the processor is, and passed
twice on its own; one needs PubOmixR 0.3.9 where the copy beside Sandhill is
0.3.5. The full app suite passed 1,553 with one failure, this work's Western
blot test. Two tests of one file run in one process and share its
environment; these now take turns and each puts it back, and both files then
passed whole. Three mouse-only tests and the five that start the real Codex
or Claude Code were left out, and the tests ran with an empty home folder
and do-nothing programs found first, so no real agent was started. The counts
include tests that skip themselves: the image and blot tests that need the
picture reader did. R came from a library of its own in a temporary folder;
Juanjose's was the same before and after.

Seen here, older than this work, and fixed the same day (Juanjose, 2026-12-22,
“Do it”; [before and after](ui/ai-guide/qpcr-figures-if-speed/index.html)):

- **RT-qPCR's figures stayed on “Loading…”** on Reference genes' and Compare
  groups' pages: nothing asked for the pictures there
  (`Workbench::sync_guide_figures`), as Western blot's page does. Now it
  does; `app/tests/qpcr_figures.rs` failed before the fix.
- **Compare groups in Immunofluorescence took one to two minutes**, nearly
  all of it R reading Sandhill's own script line by line (`run_r` in
  `crates/daemon/src/quick/images/cells/statistics.rs`). R now reads that
  code in one go, from a file beside a short script. On human U2OS pictures
  (BBBC013v1, 12 samples of 4 fields, two measures), three runs before took
  94, 77 and 67 s and four after 5.2, 3.5, 4.6 and 3.7 s, on a busy Mac; R's
  own work fell from 66–73 s to 3–4 s. The tables and PNG figures are the
  same byte for byte; a PDF holds the time it was drawn, so no two runs'
  PDFs are the same, before or after. With no language set, and in C and
  UTF-8, both ways gave the same tables and answer. Preview under a
  figure's Options… runs through the same code: 64 and 68 s before, 3.2 s
  after, the same pictures.

Seen and left alone, older than this work:

- **RT-qPCR's page shows no error** when a run fails for another reason than
  a missing R package; Western blot's does. Fixed 2026-12-22 (Juanjose: “Do
  it”): Reference genes and Compare groups say it in the footer in Western
  blot's words, R's own message after them and whole under the pointer; also
  when R stops, is stopped or isn't there. Older figures used to stay
  on the page as if they were new; now they go (`docs/decisions/window.md`,
  Reference genes and Compare groups).
- **Reference genes shows no figure with one or two reference genes.** The
  stability figure needs three (`stability` in `assets/quick/qpcr.R`), its
  refusal counts as a failed run, and `qpcr_draw_references` then keeps
  neither figure, though the Cq by group was drawn and saved. The page says
  nothing (the point above) and Draw the Figures stays. With three, both
  show. Seen on Kerwin 2020's plates. Fixed 2026-12-22 (Juanjose: “Do it”):
  the step asks R only for the figures its genes can be drawn in
  (`stability_skipped`), and one line says why the other was skipped.
- **Compare groups in Immunofluorescence cuts off its figures' right side**
  when there are two measures, in a window 1650 points wide with the AI pane
  open. The saved figures are whole. Fixed 2026-12-22 (Juanjose: “Do it”):
  each figure is as wide as its half of the row, the rule every other
  Guide's figures follow (Q920), and a name too long for it ends in ….
- **Long group names run into each other** under RT-qPCR's figure by group.
  Fixed 2026-12-22 (Juanjose: “Do it”), in the drawing itself
  (`draw_by_group` in `assets/quick/qpcr.R`): names that fit side by side are
  drawn as before, byte for byte; others stand at 45°, as the other Guides'
  sample names do, a very long one on two lines. No name is shortened.
  Western blot's figure by group is the same drawing.
- **The two cards beside Reference genes were cut off at the right**, in a
  window 1650 points wide with the AI pane open: a card had a fixed width,
  wider than its column. Fixed 2026-12-22 (Juanjose: “Do it”) in the one
  `card` that RT-qPCR, Western blot, Immunofluorescence and Experiment design
  share.
- **`app/tests/guide_ai_atac.rs` can fail when run whole**, for the reason
  above: its two tests share a process. Each passes on its own. Fixed
  2026-12-22 (Juanjose: “Do it”): they take turns, as the bench Guides' do.
- **Western blot after a failed draw** still showed its older figures, its
  footer had no button to run the step again, and it said nothing when R
  stopped by itself. Fixed 2026-12-22 (Juanjose: “Do it”): it behaves as
  RT-qPCR does, from the same code
  (`app/src/quick/guided/bench_runs.rs`). RT-qPCR had a gap of its own,
  closed with it: a run whose table could not be saved left the older
  results on the page and the step done.
- **Western blot's figure by group cut off its caption at the left** with
  a fixed point and one or two proteins (with more, at a large text size or
  on a narrow paper): the caption was one line, longer than the figure is
  wide. The saved figure too. Fixed 2026-12-22 (Juanjose: “Do it”) in the
  drawing: the caption takes another line, and a figure at its own size is
  that much taller (on a paper size the person chose, it keeps the paper's).
  A figure whose caption fitted is the same, byte for byte.
- **The line beside Explore This Table was cut off at the right** on Compare
  groups' page, in a window 1650 points wide with the AI pane open. Fixed
  2026-12-22 (Juanjose: “Do it”) in one row that RT-qPCR, Western blot and
  Immunofluorescence share.
- **Immunofluorescence's Compare groups after a failed run** says so and
  offers to run again, but still shows the older results and stays done. It
  is a background job, which the bench Guides' shared code doesn't reach.
  Fixed 2026-12-23 (Juanjose: “Do it”): the daemon puts the older comparison
  away as the job starts, before anything can end it
  (`app/tests/images_compare_errors.rs`).
- **Western blot's Normalise table** has its last column cut off at the
  right, and a long group name broken under its dot, in a window 1650
  points wide with the AI pane open. Fixed 2026-12-23 (Juanjose: “Do it”):
  the columns are as wide as their words, and the table scrolls sideways to
  the last one, as the other Guides' wide tables do.
- **A reference group changed in Western blot's Normalise** after Compare
  groups has run once doesn't reach Compare groups: it takes the last run's
  (`blots::answer::comparison`), until Change… there. Fixed 2026-12-23
  (Juanjose: “Do it”): the analysis has one control
  (`docs/decisions/window.md`). With real R, the numbers after changing it in
  Normalise are those of a fresh analysis with that control
  (`app/tests/blots_control.rs`). RT-qPCR, whose control is chosen in one
  place, had a fault beside it: a reference group renamed away gave way to
  the first group in the list, not to the one Reference genes uses.
- **The lines beside Save the Blot Figure…, Show the Uncropped Blots and
  Immunofluorescence's Show in Finder** are laid out as the Explore line was
  and may be cut off too: not measured. Measured 2026-12-23 in the same
  window: only Show the Uncropped Blots' was cut off there. The other two fit,
  and Show in Finder's is cut off in a narrower one. All three use the
  Explore line's row now (Juanjose: “Do it”).
- **The comparison tables shortened their names** in the same window:
  Western blot's (“untransfected against…”), and RT-qPCR's, whose p-values
  were past the right edge too, with no way to scroll there.
  Immunofluorescence's had no room left for the comparison at all, so its
  rows couldn't be told apart, and the bold line naming its test was cut off.
  Fixed 2026-12-23 (Juanjose: “Do it”) in one table the three share
  (`comparisons_table`): every word is whole, a column gives up its spare
  room first, and a table that still doesn't fit scrolls. The bold line
  wraps. In that window Western blot's table now fits; RT-qPCR's last p
  column, and both of Immunofluorescence's, are reached by scrolling.
- **Nothing showed that a wide table goes on**: its last column in sight
  looked like the last one. Fixed 2026-12-23 (Juanjose: “Do it”) for every
  Guide's table at once: the edge fades where more lies beyond
  (`docs/decisions/look.md`). Several tables could not be scrolled at all,
  and were cut off at the window's first size: RT-qPCR's files, targets,
  samples, listed wells and reference genes, Western blot's samples and
  antibodies, and the experiments of one reads folder. In a narrower window
  so were Your reads, Read quality's table and the two countings'. They
  scroll now, and Leave out's question and reason moved beside its buttons,
  in sight where the last column is.
  The same day the fade came to Welcome's GEO samples and Explore a Table's
  Samples and grid (Juanjose: “Do it”), and that grid, cut off on a page
  narrower than its groups, scrolls inside its frame.
- **Immunofluorescence's Compare groups wrote “A experiment's 4 fields”.**
  Fixed 2026-12-23 (Juanjose: “Do it”) for each word a sample can be. The
  report and the Methods file put no article there.
  The same day the one function that puts the article (`with_article`)
  learnt numbers and letters read by name, for Experiment design's
  “A 8th plate” (Juanjose: “Do it”), and other places that wrote “a”
  before a name or a number use it: “an R session”, “an 81-fold range”.

Pictures: [the proof page](ui/ai-guide/bench-phase-b-proof/index.html),
[the two fixes of 2026-12-22](ui/ai-guide/qpcr-references-if-width/index.html),
[the errors, names and cards](ui/ai-guide/qpcr-errors-names-cards/index.html),
[Western blot's errors, its note and the Explore
line](ui/ai-guide/blots-errors-note-line/index.html), [the control group,
Immunofluorescence's errors and Normalise's
table](ui/ai-guide/blots-control-if-errors-table/index.html), [the
comparison tables and the whole
Methods](ui/ai-guide/comparisons-and-whole-methods/index.html), and [the wide
tables' fade, Bulk's Methods and the
article](ui/ai-guide/wide-tables-fade/index.html).

## Single-cell, in R and Python (Juanjose, 2026-12-22)

Juanjose, 2026-12-22: “做AI 操作其余几个向导” (let the AI work the other
Guides). This is the single-cell Guide, in both its languages; the bench
Guides are done beside it. The rules are phase B's as answered (Q1323–Q1330,
Q1333, Q1447), as for the three Bulk Guides above. Read from the code before
building.

In R (Seurat and scop):

| Step | May an agent ask to run it? | What it saves that a notebook can load | Figures | Beside the Bulk Guides |
|---|---|---|---|---|
| Count the reads (from FASTQ; hours on the server) | No. It may suggest the cores; Start stays his in the review | none | none | The same rule as Bulk RNA-seq's |
| Read quality | No: it reads the run's own measurements and has no Run | none | from the run | The same |
| Your samples | No: he confirms the samples and conditions | none | none | The same. One sample is enough here |
| Quality check | Yes | `sc_filtered.rds`, the cells that pass | cell quality metrics, outcomes | It removes cells, by the cutoffs in its form, which stay his. A few seconds to 2 minutes on a Mac (104 s for Kang 2018's 24,679 cells) |
| Clusters | Yes | `sc_clustered.rds` | PCA elbow, UMAP by cluster, by sample and by condition | Only here. Normalises, corrects for sample differences if he chose it (Harmony), clusters. About 75 s for Kang 2018. The dimensions, the resolution and Correct for Sample Differences stay his |
| Marker genes | Yes | `sc_markers.csv` | a dot plot of the top markers | Only here |
| Name the clusters | **No: he confirms every name.** An agent suggests names through `quick_suggest`, with at least two of the cluster's top markers | `sc_named.rds`, `sc_cluster_names.csv` | UMAP by named cluster | Only here. The one step in the middle of the Guide that an agent can't ask for |
| Compare conditions | Yes, once the names are saved | a summary, the cell-type shares, and for each cell type its counts and changed genes; `sc_compared.rds` | changed genes by cell type, sample PCA, shares, volcanoes | Many comparisons at once, one for each cell type, on each sample's summed counts. The method, the smallest number of cells and the cutoffs stay his |
| Pathways | Yes | one table for each cell type and direction | one for each | The same step, on Compare's results |
| Report | No | none | places what the steps saved | A report only: this Guide has no slides and no `scripts/` (Q1271–Q1274), so a notebook figure he adds goes in the report alone |

In Python (OmicVerse), where it differs:

| Step | May an agent ask to run it? | What it saves that a notebook can load | Figures | Beside R |
|---|---|---|---|---|
| Quality check | Yes | `sc_filtered.h5ad` | cell quality metrics, outcomes | Fixed cutoffs or deviations, his choice |
| Normalise and reduce | Yes | `sc_normalised.h5ad` | variable genes, PCA elbow | Only in Python: R does it inside Clusters. Correct for Sample Differences is chosen here |
| Clusters | Yes | `sc_clustered.h5ad` | UMAP by cluster, by cell-cycle phase, by sample and by condition | The resolution is chosen automatically unless he sets one |
| Marker genes | Yes | `sc_markers.csv` | a dot plot | The same |
| Name the clusters | **No**, as in R. SCSA's suggestions and its database stay his too | `sc_named.h5ad`, `sc_cluster_names.csv` | UMAP by named cluster | The same |
| Compare conditions | Yes, once the names are saved | as in R, without an object | changed genes by cell type, shares, volcanoes | DESeq2 only; shares by scCODA |
| Pathways | Yes, once its gene sets are on this device | the gene sets used, and one table for each cell type | one for each | Its library is downloaded only after he reviews the source and licence on the step's page. An agent's request without it is refused and says so |

What follows from the settled rules, decided without asking and easy to
change back:

- **Name the clusters is left out for the reason Your samples is:** it is
  where he says what the data are. A name typed or accepted in its form is
  his; running it for an agent would save every empty field as Unknown.
- **A request can't pass the names.** Every step before the one asked for
  must have run, as the Guide's own footer says (“Finish the earlier steps
  first.”). Marker genes clears the names, so a request that runs Marker
  genes or anything before it ends there; Compare conditions and Pathways are a
  second request, after he saves the names.
- **The choices stay his.** `guide_run` takes no changes here. The Bulk
  Guides' one step with changes is Find changed genes; single-cell's
  cutoffs, resolution and comparison method have no suggestion card. The
  agent says in words what to change and where, and a run uses what the
  form shows.
- **A form left open is said, not run past.** With Change… open on Quality
  check or Compare conditions, or a number that can't be read, the request
  is refused with what to finish. The step's own Run button would use the
  choices from before the form was opened.
- **History says a changed choice** between two runs of the same step, as
  it does for the method in Find changed genes.
- **The notebook is the analysis's own kind** (B3): Quarto in R, Jupyter in
  Python, where the first cell takes the place of the first chunk. Besides
  tables it can load the saved cells, `.rds` in R and `.h5ad` in Python.
  Both go out of date the same way.
- **Python has no `steps.R`**, and no `steps.py` (B2): its record keeps the
  history, and the report's Methods say the sentence.
- **No new screens.** The card, the chip, History, notebooks and Add to
  Report… are Bulk RNA-seq's, so nothing needed drawing before building. The
  card got one plain line of its own (see “Single-cell as built”).

### Single-cell as built (2026-12-22)

Built as the tables say, on the one copy of phase B's code that the three
Bulk Guides share.

- **The steps** are `GuidedKind::agent_steps` for the Guide and
  `GuidedAnalysis::agent_steps` for the analysis, which gives Normalise to a
  Python one only. What an agent is told and offered in the three Bulk
  Guides was compared before and after, word for word: nothing changed.
- **What is single-cell's own** is in `app/src/quick/single_cell/agent.rs`:
  why a request is refused, and how a changed choice reads in History.
- **The one new line on the card.** When Change… is opened after the agent
  asked, the card says what to finish (“Quality check has its choices open in
  the Guide. Apply or cancel them there first.”) and its Run is greyed.
  Everything else on the card is Bulk RNA-seq's. Pictures, light and dark:
  `docs/design/ui/ai-guide/cells-phase-b-proof/`.
- **Compare and Pathways after new names** are a second request. One that
  runs over Name the clusters is refused: “Name the clusters comes before
  Compare conditions, and the analyst saves the names.”

Python's step pages are its own, and its first real run, on the environment
of Q1701, showed what the stand-in tests had missed. Fixed the same day, each
with a screen test that fails without the fix. The Run card's test needs a
real OmicVerse, so where there is none it skips and counts as passed:

- **The Guide's page had no Run card**, only the conversation had it, and no
  line saying who ran a step.
- **The Report step did not list the figures added from a notebook.**
- **A Jupyter notebook's toolbar covered its “From the Guide” line**, the red
  out-of-date words included. The toolbar now stacks above it, as it does with
  the missing-packages bar.
- **From FASTQ files, Your reads, Count the reads and Read quality were
  blank** (older than this work, in every Python analysis that starts from
  reads), so suggested cores had no card. They now show the page R's have.

Two more faults were fixed on the way, in code the Guides share, so the fixes
reach the Bulk Guides too:

- **A notebook goes out of date also when a step ran again and saved the
  same files.** The app read the notebook's state before the run was in the
  record, so nothing was said until the notebook was opened again.
- **Suggested cores keep the reads' other choices.** Apply used to clear
  Cells loaded and the files kept, unless Change… was open.

Checks:

- *Nothing runs without Run, one answer for one card:* phase B's property
  tests go through this Guide's steps in both languages too, and one more
  says that History names every choice that changed.
- *The same files and record as by hand, in real R*
  (`crates/daemon/tests/guided.rs`): made-up cells from six samples in three
  conditions left the same 39 files after five steps. Two are saved cells
  (`.rds`), which carry the time they were made, so they are compared by
  what they hold.
- *The same in real Python* (`crates/daemon/tests/guided_python/agent_runs.rs`,
  with `SANDHILL_TEST_OMICVERSE_ENV`): Quality check, Normalise, Clusters and
  Marker genes on PBMC3k left the same 11 files. Three are saved cells
  (`.h5ad`), compared by what they hold.
- *On screen, with a stand-in for each agent:* `app/tests/guide_ai_cells.rs`
  runs real R on 600 of PBMC3k's cells for Codex: Run, History, the notebook
  and its mark, and the report's sentence. `guide_ai_cells_python.rs` has
  Claude Code in a Python analysis whose record says its steps ran, since
  nothing here can run them: the refusals, a Jupyter notebook in a real
  Python kernel, its mark, and a figure added to the report.
  `guide_ai_cells_omicverse.rs` presses Run on the Guide's page with a real
  OmicVerse, and skips without one. `guide_ai_cells_reads.rs` applies
  suggested cores in a Python analysis from FASTQ files.
- *On human data, in a test app, R:* Kang 2018 (GEO GSE96583), two donors, each
  with and without interferon-beta, 8,714 cells. Two copies ran in R from
  Quality check to Pathways, one by hand and one by two requests with one Run
  each; the analyst named the 15 clusters in both. 85 of the 87 files in
  `results/` are the same byte for byte, and the other two are saved cells
  that hold the same. The records differ in the name, times and who asked.
  `steps.R` has the same lines and the agent's comments. (The copy run by
  hand has Marker genes twice: the check switched to the other project while
  it ran.) The report names Codex for the five steps it asked for and not for
  Name the clusters. The biology is as expected: the first pathway in
  each of the eight cell types compared is the response to a virus, and CD14
  monocytes change most (471 genes higher, 85 lower).
- *On human data, in a test app, Python:* the same four samples, 8,239 cells,
  13 clusters. One Run took Quality check to Marker genes; after the analyst's
  names a second ran Compare and stopped before Pathways, whose gene sets the
  analyst then reviewed and downloaded. (Pathways ran twice in this copy: by
  hand after the download, then for the agent, with the same 637 terms.) Of
  the 97 files in both copies 90 are the same byte for byte. Four are saved
  cells that hold the same but for each step's time and duration; two are the
  record and the report. The last is one volcano plot with the same points and
  a few gene names moved: the package that places the names stops after one
  second, wherever it is then. CD14 monocytes change most (608 genes higher,
  144 lower), as in R. The report names Codex for the six steps it asked for
  and not for Name the clusters.
- *The result goes back to the agent:* with a stand-in that waits as long as
  the real agents do, one Run took Quality check, Clusters and Marker genes
  through in about a minute, and the conversation got all three summaries.
- *Notebook and report:* a notebook the agent asked for loaded the markers
  and the named cells and drew the interferon genes in each cell type. Added
  with Add to Report…, the figure is in `report.qmd`. Naming the clusters
  again marked the notebook out of date. The same in Python, where Run All
  then cleared the mark and the report's caption says the figure was made
  before the names last changed.
- *The full suites* passed except two daemon tests, which fail for what this
  Mac has installed: `no_figure_has_bold_text` (scop asks for `DimDataPlot`,
  which the installed thisplot 0.4.7 does not have) and
  `pubomixr_styles_a_grouped_plot_in_a_real_r_session` (the PubOmixR checkout
  beside Sandhill is 0.3.5; the test wants 0.3.9).
- *With the environment of Q1701,* tests that had always skipped ran:
  `guided_python` (22) and `environments` (4) passed.
  `guided_python_pbmc3k.rs` failed on wording changed on 2026-12-14 and
  passes with the words updated. One of `geo`'s 28 fails:
  `geo_tenx_python_runs_through_report_and_keeps_the_edited_report` looks for
  its own startup check in the daemon's kernel, and since 2026-11-29 a test
  daemon clears the `PYTHONPATH` that check is loaded with. Sandhill itself
  does not. Left as it is.
- *Not tested:* a real agent; Harmony, scCODA and SCSA in a run for an agent.
  The ATAC-seq, histone mark and CUT&RUN comparisons in real R skip on this
  Mac after the peaks, as its R has no ChIPseeker, so the helper they now
  share with single-cell's was run by single-cell's alone.

*Together with the bench Guides,* which were built beside this and reached
`main` first, there is still one copy of the code. Three things here follow
from joining the two:

- `then` no longer offers Compare conditions to an agent: both lines of work
  had a rule that one card never passes a step the analyst confirms, and the
  shared one (`GuidedAnalysis::follows`) is kept.
- `steps.R` says “run asked for by Codex” in single-cell, as in RT-qPCR and
  Western blot: these requests carry no choices to propose.
- Every run in single-cell keeps its line in History, also of the analyst's
  own steps (saving the names; reading the samples again in Python). A
  waiting card goes out of date by that line. The bench Guides' rule, a line
  only for what an agent may ask for, stays theirs.

The full suites ran again after joining them, with the same two failures. So
did the checks that need a real OmicVerse, in an environment made again for
them:

- `guided_python` (22), `environments` (4) and the seven app tests of the
  Python Guide passed. In the shared run one of the 22,
  `python_clusters_the_local_pbmc3k_copy`, ran out of time while seven test
  programs ran at once; alone it passed in 72 seconds. `geo` has the one
  failure above.
- In a test app, a fresh copy of the four Kang 2018 samples: one Run took
  Quality check to Marker genes, and one more took Compare conditions and
  Pathways, whose gene sets were already in place this time. Against the copy
  run by hand before the joining, 90 of the 97 files are again the same byte
  for byte. The other seven are the ones named above, and differ in the same
  way. Saving the names again turned a waiting card's Run off, with “The
  Guide changed since Codex asked.”
- In the same copy, a notebook the agent asked for loaded the markers and the
  named cells with the loading code all Guides now share, and drew the
  interferon genes. Changing a name marked it out of date, Run All cleared the
  mark, and the figure added with Add to Report… is in `report.qmd`.

**Q1701** (asked 2026-12-22; Juanjose, the same day: "可以装"): may a throwaway
OmicVerse environment be made for the real-Python checks? Yes. It was made
from Sandhill's own pinned list in a temporary folder, 2.4 GB with its
downloads, and deleted after the checks; and once more, the same way, for the
checks after joining the bench Guides.

Seen on the way, being older than this work, and mended the same day (Juanjose,
2026-12-22: “Do it”; pictures in `docs/design/ui/ai-guide/python-pages/`): in
Python's Guide the step's title had no Ask AI, the Report step's preview of the
Methods lacked the sentences on the AI that `report.qmd` has, and Pathways'
line on its gene sets ran past the right edge, as SCSA's in Name the clusters
could (`app/tests/guide_python_pages.rs`).

The other Guides' previews were mended the next day (Juanjose: “Do it”; a
picture in `docs/design/ui/ai-guide/report-preview/`), once for all: the report
and the preview take the sentences from one place (`ai_methods` in
`crates/daemon/src/quick/guided.rs`), and `app/tests/guide_report_methods.rs`
compares the two in each. ATAC-seq, ChIP-seq, CUT&RUN, CUT&Tag,
Immunofluorescence and Bulk RNA-seq's quick counts lacked them on the page;
RT-qPCR and Western blot, whose Report step shows no preview, lacked them in
the text kept for it, which an agent reads. Single-cell in R has no preview.
Bulk RNA-seq from a count table or the full pipeline had none either, and has
one since the same day (Juanjose: “Do it”; a picture in
`docs/design/ui/ai-guide/wide-tables-fade/`). A report written
before keeps its older preview until Write Again. Two differences seen then
were mended after it, the same day (Juanjose: “Do it”; pictures in
`docs/design/ui/ai-guide/comparisons-and-whole-methods/`), so that a preview is
what `report.qmd` says, word for word: Bulk's had the counting's paragraph
only, and has every step's; Immunofluorescence's said how the paper panels were
made, which `report.qmd` doesn't. That paragraph is in the Methods file alone,
and a line under Open the Methods says so. The test compares the whole text in
every Guide that writes one.

Three more were taken up the same day (Juanjose, 2026-12-22: “Do it”); pictures
in `docs/design/ui/ai-guide/three-fixes/`:

- **A Quarto page lost its Run lines and results** when another tab was shown
  and it was shown again, screen locked or not. Fixed (`app/tests/quarto_tabs.rs`).
- **A figure added after the report was written** left the step saying “Report
  written”. It now goes out of date (`app/tests/guide_report.rs`).
- **A step still running when the analyst switches projects** was reported here
  as missing from the Guide. That was wrong: it came from the check aid's
  `folder` command, which puts another folder into the same window body, and
  nothing a person presses does that. Switching by the title bar keeps the run,
  and the Guide shows it running, done, stopped or failed, with its line in
  History (`app/tests/guide_away.rs`, and a run by hand in each Guide's own
  screen test).

What does lose a running step is **closing its project**. The question says
“1 kernel is running.”, and Close should leave it running
(`docs/decisions/window.md`), but a project with a Guide stops all its kernels
as it closes, as an explored table does (`quick_end_session` in
`app/src/quick/session.rs`). The step's run ends in an error, `steps.R` doesn't
have it, and the Guide, opened again, shows the step as never run, with nothing
in History (seen in a screen test with single-cell R). From the code, quitting
with Keep Running and Quit takes the same way; it was not tried. Leaving R
running is not enough: the app sends a step's requests one by one and writes
the record when the last has ended, so with the project closed nobody does.
Mending it means the daemon holds a step's whole run (its requests, choices,
start and who asked), sends the requests itself and writes the record and
History, and the app follows it, as Immunofluorescence's jobs already work.
Since then it was tried (2026-12-22): quitting loses the step too. The plan,
approved on 2026-12-23, is [`done/guide-background-plan.md`](done/guide-background-plan.md);
its phase 2, built the same day, does this for the single-cell Guide.

Two more were in what every Guide shares, and are mended (Juanjose, 2026-12-22:
“Do it”):

- **A result was lost when the agent stopped waiting early.** The daemon went
  on holding the request after the agent's side had closed, so a run that ended
  then counted as delivered; Don't Run was never checked at all; and what did
  wait for the next message was forgotten when the window opened another
  project. Now the agent's tool server lets the call go when the agent cancels
  it or quits, the daemon gives a result only to an agent that still waits (its
  line open and its turn not over), and every other result waits in the
  conversation's own folder (`terminal/late.rs`) until its next message, typed
  in the pane or in Claude Code's own terminal, also after the agent or Sandhill
  started again (`app/tests/guide_ai_late.rs`). Closing the analysis answers an
  open card as “not answered”, and a run as “closed”: its record says how it
  ended, since Immunofluorescence's jobs go on. Not covered: quitting Sandhill
  while a run goes on, which belongs to `done/guide-background-plan.md` (since its
  phase 2, single-cell and Immunofluorescence tell how the step ended).
- **Stop pressed right after Run did nothing.** The interrupt reached R or
  Python before the step's code did, and both drop one that comes while they
  are idle; the code then ran to its end, and the step said Done. The daemon now
  keeps the Stop for the whole request (`server/step_stop.rs`), so its code is
  not sent any more, or is interrupted until it ends. Every Guide whose steps
  run in R or Python shares this; Immunofluorescence's jobs never had it: their
  Stop ends the whole program (`crates/daemon/tests/guide_stop.rs`,
  `app/tests/guide_stop.rs`).

## Answers (Juanjose, 2026-12-13)

Every recommendation.

- **Q1318:** A. A visible Guide chip in the message box, and a tool the
  agent calls. The 2026-11-12 and 2026-11-21 rules are reworded
  (`docs/decisions/agents.md`).
- **Q1319:** A. The agent may read the step's choices and results, the
  tables it reads and the figures' pictures; the notice says so.
- **Q1320:** A. Ask AI fills the box and sends nothing.
- **Q1321:** A. No Ask AI with no agent signed in.
- **Q1322:** A. Apply changes the choices only; Run Again stays his.
- **Q1329:** A. Bulk RNA-seq first for the suggestion card, then the
  others one at a time.
- **Q1323:** A. He approves a run on the same card in the Guide or in the
  conversation.
- **Q1324:** A. Every run asks, in every mode.
- **Q1325:** A. The agent only suggests a server pipeline's choices; Start
  stays his.
- **Q1326:** A. The step's history, and one sentence in the report's
  Methods.
- **Q1327:** A. A notebook in `notebooks/`, in a tab beside the Guide.
- **Q1328:** A. One figure at a time by his Add to Report….
- **Q1330:** A. Confirm the three faults and fix them as phase 1's first
  step.

Asked on the proof page on 2026-12-13 and answered on 2026-12-14:

- **Q1334:** A. After Apply and before Run Again, the step shows its
  choices and hides the old figures, as built.
- **Q1333:** D. Not now: phase B's measured trial waits, and he signs in
  to no agent for now. Phase B waits for his word.

## Questions for Juanjose (answered above)

Each is on the page with its drawing.

- **Q1318. How does the agent learn where he is in the Guide?** A. A
  visible Guide chip in the message box for the step, and a tool the
  agent calls for the rest (**recommended**). B. The tool only: nothing
  goes with a message, and the agent may not know which step is open.
  C. The open step's full state sent silently with every message.
- **Q1319. What may the agent read and send to the provider?** A. The
  step's choices and results, the tables it reads, and the figures'
  pictures, with the notice rewritten to say so (**recommended**). B.
  The same without pictures: only the numbers behind each figure. C. As
  today: tables only, so it cannot explain a step.
- **Q1320. What does a click on Ask AI do?** A. Puts the chip and a
  ready question in the box; he presses Return (**recommended**). B.
  Sends the question at once. C. Puts only the chip; he types.
- **Q1321. With no agent signed in?** A. No Ask AI entries; the AI tab
  says how to sign in, as today (**recommended**). B. The entries show
  and lead to the sign-in line.
- **Q1322. What does Apply do on a suggestion?** A. Changes the choices
  only; Run Again stays his own click (**recommended**). B. The card
  also offers Apply and Run.
- **Q1323. Where does he approve a run the agent asks for?** A. On the
  same card in the Guide or in the conversation, either one
  (**recommended**; rewords the 2026-11-21 rule). B. In the Guide only.
  C. In the conversation only.
- **Q1324. How often does a run ask?** A. Every run, in every mode
  (**recommended**). B. "For this chat" may be chosen for steps on This
  Mac. C. The agent's own mode decides.
- **Q1325. May the agent start a pipeline run on the server?** A. No:
  it suggests the choices, Start stays his (**recommended**). B. Yes,
  with the same card showing the review's time and disk.
- **Q1326. How is the AI's part recorded?** A. In the step's history
  and in one sentence of the report's Methods (**recommended**). B. In
  the history only. C. Methods list every choice the AI proposed.
- **Q1327. Where does the agent work when the Guide has no step for
  it?** A. A notebook in `notebooks/`, in a tab beside the Guide, with
  its own R or Python, starting from the Guide's saved results
  (**recommended**). B. In the Console only, nothing kept. C. A plain
  script file.
- **Q1328. How does notebook work reach the report?** A. One figure at a
  time by his Add to Report…, placed and marked under "Further analysis"
  (**recommended**). B. The whole notebook appended. C. Not in the
  report: the report only names the notebook.
- **Q1329. Which Guides get the suggestion card first?** A. Bulk
  RNA-seq, then the others one at a time (**recommended**). B. Bulk
  RNA-seq and single-cell together first. C. Every Guide before any
  ships.
- **Q1330. The three faults found while reading?** A. Confirm them on a
  test app and fix them as phase 1's first step (**recommended**). B.
  Confirm and report only. C. Leave them for now.
