# AI agents

Settled decisions about the AI pane, its agents, accounts and pickers.
Moved here unchanged from `CLAUDE.md` on 2026-11-15; where an older plan
differs, this wins.

## Conversations
- The AI is the right column's first tab (Juanjose's design for the
  window, 2026-11-28, question 324, `docs/design/xcode-layout-plan.md`;
  it was the right column itself), beside the Viewer and Help (and Plots
  until 2026-12-07, question 847), so
  the conversation hides while another tab shows: a working or waiting
  dot on the AI tab says when an agent works or waits for you behind
  another tab (question 356). Its conversation row shows the
  conversation's name, then its buttons, as drawn. In a guided analysis
  with no agent signed in, the right column opens on the AI tab, which
  says how to sign in (Juanjose, 2026-11-29, question 390; on the AI tab
  since 2026-12-07, question 847, with question 821; `window.md`):
  "Sign in to Claude Code or Codex to start a conversation: Settings, then
  Agents in Welcome.", above Open Agents (question 392; "…Agents." from
  2026-12-01 to 2026-12-06, while Welcome was the Settings window). While the message
  box shows its own Open Agents (the chosen agent isn't installed), the
  line goes without one, so the tab never shows two (Juanjose,
  2026-11-29). An agent whose sign-in Sandhill hasn't checked yet counts
  as signed out there until it is checked (question 395).
- Python single-cell (Juanjose, 2026-11-27): the helper calls
  `guide_state` first (Juanjose, 2026-12-13, Q1318; it read
  `.sandhill/analysis.json` first) and continues from the completed
  Guide files. For requested work by hand it uses OmicVerse 2.4.3
  and the Guide's calls and defaults. Cluster names go through Sandhill's
  suggestions with at least two actual top markers or Unknown, and the
  person chooses which to use. SCSA
  is the separate local suggestion. Condition comparisons go through
  the Guide's sample-level Compare conditions step. The helper uses
  Python in a Python Guide and keeps marker data out of OmicVerse's
  external AI services.
- Built-in bioinformatics guides (Juanjose, 2026-11-27): "remove all those
  built-in guides. There're many good guides. User can install whatever they
  likes." Sandhill removed the four guides and `get_bio_guide`. The
  `begin_analysis`, `check_analysis` and `get_analysis` tools and their
  checker depended on those guides and were removed with them. Start an
  Analysis and the Guide use their own steps and checks. Agents still
  prefer OmicVerse for Python analysis and plotting when its installed
  interfaces fit. Ordinary questions do not authorize starting an analysis,
  downloading data or installing packages. Checks establish technical facts.
  Biological conclusions require human review.
- Use PubOmixR for AI-made R plots is on by default in Settings → General.
  Agents write the chosen style into ggplot code and respect the user’s styling.
  Changing the switch applies to new conversations. (Juanjose, 2026-11-26)
- AI conversations belong to the whole project, not to one file. `@file`
  attaches a file to that one message only; `#` picks a notebook cell
  (and brings its output). In its list the cell or chunk with the number
  typed comes first (`#3`), a chunk with a label too, then one with exactly
  that name, then the others in the document's order (Juanjose,
  2026-12-24). No @ symbol is shown in the composer box.
  Messages carry no implicit document context (open file, cell or
  selection); only what the box shows: what the user adds with @ and #
  (Juanjose, 2026-11-12) and, in a guided analysis, the Guide chip
  (Juanjose, 2026-12-13, Q1318; "The AI and the Guide" below).
  With "Code File" and no @ file, the agent's code goes into the document
  in front (a new cell below the current one, or the end of a script),
  and only with no document open into the Console (Juanjose, 2026-11-16;
  `docs/design/done/chat-editor-batch-plan.md`). Before, it ran in the
  Console whenever no file was named.
  A new conversation starts on "Console": its code goes to the Console
  until "Code File" is picked (Juanjose, 2026-11-27: "Default to send
  the code to the console, instead of code file."; it started on Code
  File); a conversation keeps what it was started with.
  A new conversation (Juanjose, 2026-11-14; `docs/design/done/new-conversation-plan.md`)
  shows the agent centred (mark, name, model and account, the project's live
  sessions as chips), then over the message box "Start with" for an open
  file or live table (as @ chips) and, when the Guide chip is available,
  the current step and its warning if it has one. Pressing a row fills the
  box and sends nothing. The whole "Start with" block is hidden when no
  row applies (Juanjose, 2026-12-14, Q1344). "Continue" shows the three
  latest conversations. The @ / # / / hints are in the empty box itself
  (Juanjose, 2026-11-26). [Replaced on 2026-12-21 (Juanjose, Q1538 A,
  Q1539 A, Q1541 A, `docs/design/ai-pane-start-plan.md`, after "AI面板消息
  输入框上面的内容放到中间的内容下面…整体看起来很乱"): Start with, the project
  notes, Continue and the notice are one group under the agent, the two
  centred together in the pane while they fit, the group at most 30 times
  the interface size wide (`look::ai_start_measure`); taller than the
  pane, the page scrolls from its top, so nothing slides under the header
  or the message box. Its headings are small, semibold and muted. Start
  with's rows are white pills as wide as their words (KokonutUI's, as
  Latest): the file's, a table's or the Guide's icon, the verb, the name
  muted; their words wrap in a narrow pane and only a long name is cut. A
  press still fills the box and sends nothing. Continue keeps the three
  latest, one line each. The notice comes last, with a small lock, and
  Continue Without AI under it as words (KokonutUI's ghost button).]
  [Since 2026-12-21 Start with's row for the step shows only in the
  guided layout (Juanjose, Q1544; "The Guide chip" below).]
  Explore a Table conversations (Juanjose, 2026-11-19) start with the session's
  tables as visible, removable @ chips; elsewhere messages still carry
  only what the user adds. Guided analyses start with the Guide chip
  (Juanjose, 2026-12-13, Q1318; in the guided layout only since
  2026-12-21, Q1544), which took the place of the analysis's
  tables as @ chips (2026-11-21, `docs/design/guided-analysis-plan.md`;
  in the app they had started with nothing, Q1330); a change the AI
  suggests to a step takes effect only when the user presses Apply on its
  card in the Guide (2026-11-21; the card, 2026-12-13, Q1322).
  Before the first message, the composer names Anthropic (Claude Code)
  or OpenAI (Codex) and says that the provider receives messages and any
  parts of the tables the agent reads; in a guided analysis, "Your
  messages, and what the AI reads of this analysis (its choices, results,
  tables and figures), are sent to OpenAI (Codex). Sample and group names
  are part of it." (Juanjose, 2026-12-13, Q1319: the agent may read the
  step's choices and results, the tables it reads and the figures'
  pictures). When the project has notes, the notice names them too:
  "Your messages, any part of your tables the AI reads, and the project
  notes are sent to …", and in a guided analysis "Your messages, what
  the AI reads of this analysis (its choices, results, tables and
  figures), and the project notes are sent to …" (Juanjose, 2026-12-17,
  Q1439; "Project notes" below). Continue Without AI hides the
  right column; the title bar's button or ⌘I shows it again (Juanjose,
  2026-12-07, question 847, with question 822). From 2026-11-29 to
  2026-12-07 it put Plots in front and kept the column (question 393,
  `docs/design/xcode-layout-plan.md`), replacing the 2026-11-19 rule
  (`docs/design/explore-next-plan.md`) that hid that session's AI pane.
- Project notes (Juanjose, 2026-12-17, Q1436–Q1440, A to each;
  `docs/design/rho-ideas-plan.md`: an idea borrowed from YuLab-SMU's
  Rho, in Sandhill's own words): a project can keep notes in
  `.sandhill/notes.md`, one section for each piece of work, under
  Sandhill's own headings: Found, Decided, Files and Still open. Git
  ignores the file, as it does `agents/`, because it holds results,
  sample names and paths (Q1437).
  - *The agent suggests, he adds (Q1438).* At the end of a piece of work
    (a result, a decision, an open question; never after small talk) the
    agent may call `notes_suggest`, which writes nothing: the section
    shows as a card after its reply, on the floating surface, with the
    agent's mark and "Codex suggests adding to the project notes", the
    section as it would be written, then Dismiss and Add to Notes. Add to
    Notes writes it (making `.sandhill/` if need be), in place of a
    section with the same title; the card then says "Added to the project
    notes" with Open. Dismiss takes the card away and writes nothing in
    the project folder. He can edit the file himself; Sandhill only adds
    or replaces whole sections and keeps the rest as he wrote it.
  - *Each new conversation's agent reads them itself (Q1439).* When the
    project has notes, Claude Code and Codex are told to read them first
    with the read-only `notes_read` (in a guided analysis, after
    `guide_state`); its step reads "Read the project notes". Nothing is
    added to his messages, so "messages carry no implicit document
    context" stands.
  - *The new conversation page* shows, over Continue, "Project notes"
    with Open (the file in the Rendered view), a line such as "2 sections
    · Codex added the latest today", then "Still open" with each open
    item as a row like Start with's: a press fills the box and sends
    nothing. [Replaced on 2026-12-21 (Juanjose, Q1538 A, Q1540 A): the
    notes are one raised card in the page's group, "Project notes" and
    Open on its top line, then the sections line and the out-of-date
    line, then at most two open items, each a small ring and at most two
    lines ending in "…", then "2 more in the notes"; "Still open" is not
    written, the rings say it. A press on an item still fills the box.
    Every line wraps inside the card: the items ran out of the pane
    before.]
  - *Out of date (Q1440).* Add to Notes keeps a SHA-256 fingerprint of
    each file inside the project that the section names. When one changes
    or goes, the page says "1 section may be out of date: analysis.qmd
    changed after it was written" with the warning mark, and `notes_read`
    tells the agent the same; nothing changes by itself.
  - *The suggestions can be turned off (Juanjose, 2027-01-01):*
    "AI面板的设置里可以取消ADD to notes功能". Settings → General → AI agents
    has "Suggest adding to the project notes", on by default. Off, the
    cards still waiting go at once, in old conversations and on servers
    too; they come back if it is turned on again, and "Added to the
    project notes" stays. As with the PubOmixR switch, a conversation
    keeps what it was started with, also when it is started again or a
    message is edited (a fork takes the switch as it is then): one
    started while the switch is off is told nothing about suggesting and
    has no `notes_suggest`, and an older one may still suggest, without
    a card. A conversation saved before the switch counts as started
    with it on. Only the suggestions stop: `.sandhill/notes.md`, the
    notes on the new conversation page and `notes_read` stay as they
    are, and the agent is told not to change the file unless asked to.
  - Not built: the hand-over note (Q1441 applied only if it was picked)
    and Sandhill's tools for agents started outside Sandhill (Q1442: not
    now).
- The AI and the Guide (Juanjose, 2026-12-13, Q1313 for A+B, Q1318–Q1330
  every recommendation; `docs/design/ai-guide-plan.md`). Phase A, the AI
  sees the Guide, built on 2026-12-13 for the Bulk Guides (Q1329: Bulk
  RNA-seq first, then the others one at a time):
  - *What the agent is given (Q1318).* A guided analysis's agent has two
    tools. `guide_state` gives every step in a line and one step in full
    (the one open in the Guide, or one it names): its choices, result,
    numbers, checks, figures, files and methods, in the Guide's words,
    from the daemon's record; never a table's rows. It is told about the
    Guide, not about Explore a Table's window (it was until 2026-12-13,
    Q1330), and not to write under `.sandhill/`, `data/` or `results/`.
  - *The Guide chip (Q1318).* A guided analysis's message box holds one
    chip, "Guide · Quality check", for the step open in the Guide when
    the message is sent, while an agent is signed in. It is always
    shown; its × takes it off that message, and it is back for the next.
    [Replaced on 2026-12-21 (Juanjose, Q1544, every recommended row,
    after "完整模式时，不自动加图中的GUIDE"): the chip is added by itself
    only in the guided layout. In the full layout the box adds none and
    Start with has no row for the step; a switch of layout takes the
    step's chip off or brings it back at once. A chip Ask AI brought
    (below) stays in either layout until sent or taken off, and a sent
    message keeps its Guide line. The agent's Guide tools, its
    instructions and the notice are the same in both layouts: they are
    the analysis's. A chip in the box ends in "…" in a narrow pane, whole
    in its tooltip.]
    With a message it adds one line naming the analysis, the step and
    its state (and the figure or check Ask AI was pressed on), never the
    step's contents. The chip alone sends nothing.
  - *Ask AI in the Guide (Q1320, Q1321).* On the open step's title line
    (a labelled button), beside each figure's name and at the end of
    each warning (the `sparkle.ai` icon; `window.md`). A press brings
    the AI tab forward, makes the chip say what was pressed ("Quality
    check · PCA", "Quality check · warning") and writes a question in
    the box, selected: "Explain this step's result in plain words.",
    "What does this step do, and are its choices right for my
    samples?", "What does this figure show for my samples?", "Is this a
    problem for my analysis, and what can I do about it?", "Why did this
    stop, and how do I fix it?". Nothing is sent. The entries show only
    while an agent is signed in on the analysis's device and the right
    column shows: none with no agent, and none after Continue Without AI
    until the column shows again.
  - *The suggestion card (Q1322).* `guide_suggest` takes a step, a
    title, a sentence of reason and the choices to change, and only
    choices the step's own Change… offers: so far Find changed genes'
    (and regions') method and Batch handling with its factor, never the
    factor compared and never code. Everything else is refused with the
    reason. It never asks first, because it changes nothing: the
    suggestion is kept beside the record (`.sandhill/suggestions.json`)
    and shows as a card at the top of its step, on the floating surface:
    the agent's mark and "Codex suggests", the title, the reason, each
    change in the Guide's words from what the step last ran with ("Batch
    handling  None → Batch in the model"), what Apply will cost, then
    Dismiss and Apply. Apply changes the form as Change… does and opens
    it; a step that had run, and the finished steps after it, become
    "Out of date: run it again"; nothing runs, and Run Again stays the
    user's. Until Run Again the step shows its choices, as it does before
    a run, and its old figures are hidden (Juanjose, 2026-12-14, Q1334).
    Dismiss takes the card away. A suggestion made before the
    step's choices changed says so and offers only Dismiss. A newer
    suggestion for the same choice from the same conversation takes the
    older one's place. The step list says "1 suggestion" on its step,
    and the Guide never moves there by itself. Applied and not run yet, it
    is still what the page shows when the analysis is opened again, as
    History says that it was made (2026-12-25); the conversation's step
    reads "Suggested a change to Find changed genes" with Show in Guide.
    The cutoffs are not suggested: changing them draws the figures
    again at once, and Apply runs nothing.
  - *Phase B, the AI works the Guide, starting with Bulk RNA-seq and
    Codex* (Juanjose, 2026-12-16). Claude Code joined it after its measured
    trial (2026-12-17, Q1447). Both trials are in
    `docs/design/ai-guide-plan.md`. A step
    the agent asks to run runs only after the user's Run on Sandhill's
    own card, the same card in the Guide and in the conversation, either
    answering it (Q1323; "the AI never runs a step on its own",
    2026-11-21, reads "never without the user's click on Sandhill's
    card"); every agent run asks, including Full Access and Bypass
    permissions (Q1324). Claude Code lets the Bulk RNA-seq run request
    reach that card without a separate Claude Code approval (Q1447).
    Read Only and Plan mode can read or propose choices. A
    pipeline run on a server stays the user's Start, the agent only
    suggests its choices (Q1325); each step keeps a history of who asked,
    and the report's Methods say in one sentence when choices were
    proposed by an AI (Q1326); work the Guide has no step for goes into a
    notebook in `notebooks/`, in a tab beside the Guide, starting from
    the Guide's saved results (Q1327); a figure from it reaches the
    report one at a time by the user's Add to Report…, marked as made
    outside the Guide's steps (Q1328). Its box and what is typed in it
    stay while the AI goes on working, the chunk runs again, the page is
    scrolled or another tab shows, and no key typed meanwhile is lost;
    when the figure goes, the caption is said and comes back with it
    (Juanjose, 2026-12-25). In every Guide, a
    figure added or removed once the report is written puts the Report out
    of date, with Write Again; opening an analysis never does, so reports
    written before this stay as they were (Juanjose, 2026-12-22). If the agent's
    wait ends before the analyst answers or the step finishes, Sandhill
    sends the result with the next message to that conversation: once,
    whether the step finished, was stopped or was declined, with who
    approved or declined it, and also when the analysis was closed first
    (Juanjose, 2026-12-22). A stopped run has its line in History, by
    hand or for an agent. An agent whose approved step goes on after the
    analysis is closed is told how it ended, not that the analysis was
    closed (Juanjose, 2026-12-23, Q1804 A,
    `docs/design/done/guide-background-plan.md`): every step since its phase 4,
    built the same day. From
    its phase 6 (2026-12-24) an agent can also ask while the analysis is
    closed: the card waits for the user's Run, for days if need be, and
    the tools that Sandhill gives an agent start nothing without it. Run or
    Don't Run counts only in a window with the analysis open. The card names
    every choice the agent named, also one that the page has already, and
    Run starts what the card says at that moment (2026-12-25). A card that
    no longer fits what it showed can't run and says what changed. One
    analysis has one card: the same request asked again is the same card.
    The card's later steps go on with the analysis closed where the user's
    Run settled what they ask for, in the same R or Python: every step an
    agent may ask for but Motifs, Pathways and single-cell's Compare
    conditions. Those wait until the analysis is opened, with every step
    after them, and the page and the agent say so. The later steps use the
    choices that their pages had at Run, or the last ones the user made
    since in any window that has the analysis open. Each reaches the
    background program as it is made (2026-12-25), so neither a closed
    window, a crash nor a lost connection undoes it. The card says that they
    begin by themselves with the last choices on their pages, and so does
    each one's page until its turn; when one can't begin, its page says that
    the agent's request was waiting for it (2026-12-25). One that couldn't
    begin while the analysis was closed, as when R didn't start, is told to
    the agent, and from when the analysis is open its page says so and why,
    in a line, with the choices it was to begin with. The line goes when the
    step runs or one of its choices is changed (Juanjose, 2026-12-25). Stop
    All, and Stop Kernels and Close, end
    what is still to begin, also a step that waits for the analysis to be
    opened. Clean Up takes the cards away and tells their agents. Sandhill
    gives an agent no tool that starts a step or answers a card. Nor may a
    connection that an agent opens itself, from its conversation or from a
    Terminal tab that the user started it in, press Run or start a step:
    it is refused, and told to ask with a card (Juanjose, 2026-12-25). Only
    agents are refused: the user's own shell in the same tab, a window on
    another computer and the app, also one that an agent opened, go on as
    before, and so does whatever Sandhill can't tell. This is a hurdle and
    no wall. An agent with a command line of its own can still get past it,
    for example with a program left running after the one that started it
    ended, or given the app's name, over ssh, through code in R, Python or
    another terminal, or by using the app's window. An agent other than
    Claude Code and Codex, or one outside Sandhill's terminals, isn't known
    at all.
  - *Phase B in the Bulk ATAC-seq Guide* (Juanjose, 2026-12-22: "让 AI
    也能操作 Bulk ATAC-seq 的向导，可以开始"), by the same rules. An agent may
    ask to run Quality check, Nearby genes, Find changed regions, Motifs
    and Pathways; it may only suggest the cores for Find the peaks, before
    its Start. A step the Guide's footer would not run yet is refused in
    the footer's words, unless the request lists the missing step first.
    Motifs' first run says its download on the card. How the regions are
    normalised stays the analyst's choice; a change of it is a line in
    History. `steps.R` names the agent that asked. The other Guides offer
    none of this until each is opened (`GuidedKind::agent_steps`; Q1329).
  - *Phase B in the ChIP-seq, CUT&RUN and CUT&Tag Guide* (Juanjose,
    2026-12-22: "先做 ChIP-seq / CUT&RUN 向导"), by the same rules and the
    same steps as Bulk ATAC-seq, for all three methods. A histone mark has no
    Motifs step (Q981), so an agent is offered none and one asked for is
    refused, saying why. An agent may only suggest the cores for Find the
    peaks; the method, the antibody, the controls and the spike-in stay the
    analyst's in Your reads, and Find the Peaks Again by Sample Size stays
    the analyst's Start. The other Guides stay closed until each is opened
    (Q1329).
  - *Phase B in the RT-qPCR, Western blot and Immunofluorescence Guides*
    (Juanjose, 2026-12-22: "做AI 操作其余几个向导"), by the same rules. An
    agent may ask for Compare groups in all three, and in Immunofluorescence
    for Image quality and Find the cells too. Every step the analyst confirms
    stays the analyst's: the plates, blots, images, lanes, bands, reference
    genes, left-out wells and fields, corrected cells and marker lines, and
    also the test, the reference group and the pairs. An agent can say in
    the conversation what it would change there and has no tool for it.
    Following from the settled rules: one card never passes over a step the
    analyst confirms, so only Image quality and Find the cells can share one;
    a waiting card goes out of date when a well, a band, a line or a field
    changes; Run waits while the step's Change… is open; finding the cells
    again is refused once cells are corrected. Immunofluorescence has no
    slides and no `scripts/`, so a notebook's figure goes in its report only.
  - *Phase B in the single-cell Guide, in R and in Python* (Juanjose,
    2026-12-22: "做AI 操作其余几个向导"), by the same rules. An agent may ask
    to run Quality check, Normalise (Python only), Clusters, Marker genes,
    Compare conditions and Pathways. Name the clusters stays the analyst's:
    an agent only suggests names, and a request ends at Marker genes until
    the names are saved. An agent changes none of this Guide's choices; it
    says in words what it would change. A request is refused while Change…
    is open. Python's Pathways waits until the analyst has downloaded its
    gene sets. For Count the reads it may only suggest the cores. The
    notebook is Quarto in R and Jupyter in Python; its figure goes to the
    report alone, as this Guide has no slides and no `scripts/`
    (Q1271–Q1274).
- History (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`): a
  search field (names and messages), then Waiting for you, Today and
  Earlier; each row the name and when, then the agent's mark, the file
  (or Console) and one word of state: Working, "Asks to …" (waiting),
  Done, Stopped, Failed. Only a running conversation's own report is
  trusted; others read how their last turn ended. The open conversation's
  row is raised as a selected row is (`look::selected`), so it never looks
  like a row under the pointer (Juanjose, 2026-12-13, Q1298; both were the
  same grey). [Since 2026-12-18 (Q1515): a conversation with versions is
  one row, the version shown last, with "2 versions" before its state; a
  search finds words in any version and opens the version they are in;
  removing the conversation removes every version.] [Decided 2027-01-01
  (Q1754), to come with Fork: a fork has a row of its own, with its icon and
  "from *name*" in place of the file.]
- New conversation has no separate agent buttons. Agent/model selection stays
  in the composer picker.
- Following the newest output (Juanjose, 2026-12-15: "AI面板输出时会一直跳到
  最下面，滚动到上面的内容时，自动跳到最底部，没有办法一边看输出，一边让ai工作"):
  the open conversation follows what the agent writes only while it is
  shown at its end. Scrolled up by the reader (the wheel or touchpad, the
  scroll bar dragged, or Page Up, Up, Home, Option+Up, Command+Up or
  Shift+Space with the keyboard in the conversation; a click in it gives
  it the keyboard), it stays where the reader put it while the agent goes
  on, and what is read doesn't move as the reply grows below it; Latest
  (a labelled button with a down arrow, centred over the conversation's
  bottom edge) shows. Latest, End or Command+Down, or scrolling back down
  to within about three lines of the end, follows again, and so does the
  user's own next message (the message box, Fix and Explain, Ask AI
  about this notebook). Opening a conversation, from
  History or a new one, shows its end, as before. Before, every piece of
  a reply took the conversation back to its end.
- An agent's own record (Juanjose, 2027-01-01, Q1750 "A"): Claude Code and
  Codex each keep a record of a conversation in the home folder, and Sandhill
  keeps a copy of it with the project. Sandhill changes nothing that an agent
  wrote there. It puts its copy back only where that very file is missing, or
  adds at the file's end what the copy has beyond it. Before, it put the copy
  over any shorter file of the conversation. Codex goes on in a second file
  once a turn is taken out, so the second time such a conversation was opened
  again, the second file's copy went over the first, and Codex said "cycle
  detected" and no longer opened it. When an agent can't go on with its own
  record (damaged, or on another computer), the same conversation opens all
  the same and the agent starts anew in it. A line in the chat says so, and
  what it knows now: what both said, not the files, code and results it saw.
  With the next message it gets the chat as text, and begins its answer with
  what it knows again and what it no longer has. Codex gets the text itself:
  it cuts the middle out of what a command prints beyond 10,000 tokens, so
  reading a file would lose part of a long chat. Claude Code reads the file.
  When that message is taken out again, or a version starts before it, the
  next one brings the text anew. Sandhill doesn't ask before that: nothing is
  read until a message is sent, the text is without the steps (11,000 tokens
  or so for Juanjose's 1,090 entries), less than the agent's own record would
  have brought back, and of a very long chat only the last 200,000 bytes go
  with it (50,000 tokens or so). A damaged record stays as it is: Sandhill
  doesn't try to mend it.
- Pictures in answers (Juanjose, 2026-12-31): an answer shows the project's
  pictures, fetched and drawn as those of notebooks and Markdown files are
  (`files.md`), at their own size up to the text's width. Their address counts
  from the project's folder, or is the whole path of a file in it (with
  `file://` too, and by the folder's real path when the project was opened
  through a link); names may have spaces and Chinese characters. A picture
  that can't be had is its name. So are a PDF and a picture outside the
  project, whose file isn't read; before, any picture of this Mac was shown by
  its whole path. While an answer is written, no file is asked for by half of
  its address. One drawn again, or made only after the answer named it, shows
  as its file is now, within about a second while the conversation shows; in
  an old answer too, which so shows the file of today, not of its day. One
  whose file is gone stays as last seen until the project closes. Where a
  picture comes, or changes its size, above what is read, the conversation
  moves with it: the line read stays where it is, and Latest as it was. (Not
  where the view's top edge cuts a paragraph that has words around its
  picture.) It stays too as a turn ends, and its steps fold above it or,
  without steps, its "Working for …" goes; until then it jumped up by as much,
  and a reader near the end was taken to it. At its end, the conversation
  stays at its end; but what the reader opens there, such as a finished turn's
  steps, stays under their pointer as its pictures come. A picture in what the
  agent says between its steps stands still as the next step comes; until then
  the whole list of steps faded in again at each one. Pictures from the web
  load as they did, by themselves as soon as their address is written, and as
  often; they no longer blink as the next words of their paragraph come.
- The conversation (and a new conversation's page) and its message box
  sit 20 points from the AI pane's sides (`look::AI_PAD_X`; Juanjose,
  2026-12-15, Q1382 "A 20 点": long answers ran almost to the pane's
  edges at 12); the box's edges line up with the conversation's text,
  and so do the folder-trust card over it, the AI usage in the title bar
  above (its ring; the plan-limits line under the box until 2026-12-16),
  and the title row over the conversation: its name, and its last
  button's icon on the right (Q1385 "A 也改成 20 点", the same day; the
  row says History over History too). History's list and every other
  pane, their title rows included, keep 12 (`look::PANE_PAD_X`). [Since
  2026-12-18 (Q1514): while a conversation has versions, their map takes
  its right side (52 points, wider for three versions or more, at most
  88); in a pane narrower than 400 points the map is a popup from "2
  versions" in the title row, and the 20 points stay.] The
  model pill changes to its short form at the same widths of the pane as
  before. A finished step keeps its faint grey tick (Q1383 "A 保持淡灰",
  the same day): a turn often has a dozen steps, and a failed one's red
  should stand out among them. [Since 2026-12-18 (Q1472) its kind's grey
  mark, as faint, for the same reason.]

## Model and effort pickers
- The model and effort popup [its surface KokonutUI's popup since
  2026-12-18, the picker inside unchanged: Juanjose, Q1474,
  `docs/design/ai-pane-kokonut-plan.md`] (Juanjose, 2026-11-27: built as drawn on
  `docs/design/ui/model-picker-2/picker-page.html`, after the video he
  liked, Q-A no stars, Q-B as drawn; it replaced direction B of
  `docs/design/ui/model-picker/picker-page.html`, the one list of every
  agent with Favorites first beside the chosen model's levels, built the
  same morning): it opens from the model pill and from "/model", 420
  points wide (it was 380 × 360: Codex's six levels' names need it) and
  as tall as its page, up to 440, its rows then scrolling under the tabs
  and the levels' names. One page per agent: the turned-on agents are
  tabs at the top (mark and name, the picked one raised on the sliding
  pill; when the names don't all fit, the tabs not shown keep only their
  marks), and it opens on the chosen model's agent. The levels' names
  stand across the top: every level the agent's models have, lightest
  first, so opening Older models never moves them (Codex: Low, Medium,
  High, Extra high, Max, Ultra; Ultra is Codex's own strongest level, not
  the video's lever, which is left out). Each model is a row: its name,
  then one dot per level it has in one recessed well (no dot where it
  lacks a level; one with no levels says "… sets its own effort."). The
  chosen model's row is filled from the left to its level in its family's
  colour with a white knob, and its name takes the colour; there is no
  check and no warm colour at the strongest level. The family colours are
  the file icons' (`docs/design/ui/icons/build.py`), given out in the
  agent's order; a family keeps its colour through its versions; a model
  with no family is grey. Each family shows only its newest version (read
  from the ID: its numbers are the version, its words the family; 6.10 is
  newer than 6.9; on a tie the first listed); a model with no family and
  version always shows; the older ones fold under "Older models · N"
  (new words, approved with Q-B), which opens in place in the same
  columns, and a chosen older model keeps its row under it while folded.
  Each page lists its families strongest first (Juanjose, 2026-11-27:
  "put Astra above sol"; they were in the agent's own order): Claude
  Code's Fable, Opus, Sonnet, Haiku, as Anthropic ranks them; Codex's
  Astra, Sol, Terra, Luna, as Codex describes them (Astra its most
  capable, Sol its go-to, Terra efficient, Luna fast and affordable); a
  family Sandhill doesn't rank, and a model with no family, follow them
  in the agent's own order. The older models go the same way, each
  family's versions newest first. The colours keep the order the agent
  lists its families (Sol stays amber).
  Claude Code lists no models to Sandhill (it reports only the one in
  use), so its list is Sandhill's own: Fable 5.2, Opus 5.5, Sonnet 5.5,
  Haiku 5.5, and nine older (Anthropic's current models, Mythos left
  out), each with its levels; Codex's are what it lists, each model with
  its own levels and usual level. Pointing at a dot lights it in its
  row's colour and brightens its level's name; a click picks that model
  at that level and the popup stays open (as in the video; picking a
  level used to close it), the pill changing at once; a click on a name
  picks it at the level chosen now, or its own when it hasn't that one;
  dragging along a row picks where the pointer is. Inside a conversation
  another agent's page is faint under "… needs a new conversation; this
  one is with …", with its own account row. No stars and no "Default"
  mark on Codex's starting model (Q-A: the favourites are
  gone). Every agent's page has its own account row at its foot
  (Juanjose, 2026-11-27, Q235: "every"; it showed only on the page of the
  agent in use): its account, its name and ›, opening that agent's
  accounts in a small menu of its own over the popup, which stays open
  behind it (Juanjose's note, 2026-11-27; they opened in place of the
  models): the one used checked, "Default for new chats", one signed out
  faint with "Sign in on Agents", inside a conversation with that agent
  "Switching keeps this conversation: it resumes on the other account.",
  and Manage Accounts…. For the agent in use, choosing an account
  switches the conversation (it resumes on that account) or sets the new
  conversation's; for an agent not in use it sets the account that agent
  uses next, for new conversations, never the current conversation's.
  Choosing an account closes only that menu, and so does Escape. Keys, with the
  caret staying in the message box as with the @ list: the first arrow
  rings the chosen model's dot; ↑↓ go between the models, Older models
  and the account row (↑ from the first model reaches the tabs, where
  ←→ switch page), the ring keeping its column or taking the nearest the
  model has; ←→ go along a model's dots, skipping levels it lacks;
  Return picks the ringed dot and closes (on Older models it opens or
  folds them, on the account row it opens the accounts); Return before
  any arrow closes, as a Mac menu does; Escape closes keeping what was
  clicked; Tab does nothing (they were ↑↓ within a column and ←→ between
  the models and the levels).
- Model names are written as Claude's are (Juanjose, 2026-11-27: "use
  claude's format of model names. For example, Sol 6.2. No "-", no
  GPT."; it replaced Codex's names written like their IDs, from the same
  day): the family and the version read from the ID, the maker's first
  word left out ("Sol 6.2" for `gpt-6.2-sol`, "Terra 6.1", "Opus 5.5").
  The popup, pill, new conversation and context panel use the same name.
  A model whose ID has no family and version shows as the agent sends it.
- New conversation starts with Codex (Juanjose, 2026-11-14).
  Settings → Agents has four tabs, Agents · Skills ·
  Connectors · Usage, beside the device tabs, each the page it was
  (Juanjose, 2026-11-27, `docs/design/ui/welcome-sidebar/sidebar-page.html`:
  Skills, Connectors and Usage were sidebar rows of their own). Its pages
  show the device chosen in Welcome, and a link from a project window or
  its AI pane (Manage Accounts…, Open Agents, the usage in the title bar) brings that
  window's device; Explore a Table's Set Up an AI Helper… brings This Mac.
  Agents are turned on or off on Settings → Agents (Juanjose, 2026-11-15), a
  choice of this Mac for every device: off, an agent is not offered, never
  asked for models, accounts or quota, and its old chats take no messages.
  The page lists the turned-on agents first, then the others, each by
  name. The order is set when the page opens (Juanjose, 2026-11-16) and
  kept while it shows: switching an agent off or on, or saving any other
  setting, moves no row until the page is opened again (Juanjose,
  2026-12-17; the rows moved, as a save makes the page again).
  Each agent has a box of rows, as General's settings (Juanjose,
  2026-12-16, Q1420 B; `docs/design/agents-page-plan.md`; from 2026-11-15
  it was a box with a "Default for new chats" tag on every account and
  full-width buttons): the agent's row (mark, name, "Uses your Claude
  plan · version …", "Uses your ChatGPT plan · version …" or "Not
  installed on …", Install… when it isn't installed, switch), then its
  accounts, then "+ Add Account…" at its own width. An agent that isn't
  installed shows no accounts. With one account its row has no name:
  "Signed in as …" over its plan, or "Not signed in" with Sign In…; with
  two or more each shows its name, and the one used for new chats says
  "used for new chats" in its second line (Q1424 A: the agent's own login
  stays "Default" in the picker, Usage and "Continue with …"). The ⋯ menu
  (Use for New Chats, Rename…, Remove…) shows only when it has an item.
  One main button at a time: Sign In… of the first account to sign in,
  the agents' own before added ones, or Install while Install… asks.
  Removing asks in the row. A question asked in a row (Install…, Add
  Account, Rename, Remove) stays open when a setting is saved, with the
  name typed in it, and Escape is Cancel in each; leaving the page or its
  device closes it, unless its action runs, and turning its agent off
  closes it (Juanjose, 2026-12-17; a save closed it and lost what was
  typed). The agent's own login is never renamed or removed. Refresh
  keeps the selected model and existing conversations.
- Message box (Juanjose, 2026-11-16; `docs/design/done/composer-plan.md`):
  chips, then the text across the full width, then one row of pills:
  + (opens the @ list), the mode, "Code File/Console", the context ring,
  the model (the agent's mark, the model's name with its version, its level
  in grey words and a chevron that turns up while the popup is open;
  where the row is too narrow, the family and the level as small bars;
  Juanjose, 2026-11-27, replacing the short name and the bars; narrow is
  under 400 points, and in the right column the pills sit a little closer,
  so a laptop's column keeps the family's name: Juanjose's design for the
  window, 2026-11-28, question 358) and
  a round send button (a round stop while the agent works). The empty box
  says what @, # and / do (Juanjose, 2026-11-26;
  `docs/design/look-refresh-plan.md`), in faint small text directly under
  the placeholder. The text has 12 points above and to either side
  inside the rounded box (Juanjose, 2026-12-16, Studio choice C).
  [Since 2026-12-18 (Juanjose, Q1468, `docs/design/ai-pane-kokonut-plan.md`)
  the box is KokonutUI's tray around a raised card (`look.md`): the hint
  stands on the tray's line over the card while the box is empty, the
  context ring at that line's right as "46% of context", opening the
  context panel as the ring did; the pills are words until pointed at;
  the text has 14 points above it and 16 to either side; everything in
  the box and every key works as before.]
  The box grows with the text up to 196 points and
  then scrolls, and one dragged taller keeps its height until a double
  click on its top edge (fixed 2026-11-26: the placeholder sat on the
  box's edge with the hint far under it). Return sends; Shift+Return and
  Option+Return start a new line where the caret is, in place of a
  selection, the box growing as for long text, and the message keeps its
  line breaks for Claude Code and Codex alike (Juanjose, 2026-12-18:
  "Shift + Return不管用": they did nothing before); ⌘Return does what it
  did. The model popup keeps Return while it is open, and Shift+Return and
  Option+Return then do nothing; the @ and / lists keep Return for their
  pick. Modes are each agent's own, in its
  own words, starting in its own default (Claude Code: Manual, Accept
  edits, Plan mode, Auto mode, Bypass permissions; Codex: Read Only,
  Default, Approve for me, Full Access, Plan mode). The mode pill's menu
  is a menu like the others: its rows with their icons, the chosen mode
  tinted with its check at the right, the group's name muted, as wide as
  its words and opening from the box's left end, where the pill is
  (Juanjose, 2026-12-13, Q1298; it marked no mode and spanned the box).
  The "/" list shows Sandhill's own as Model and Compact, and the @ list
  keeps "Notebook cells…" and "Commands and skills…" in view under its
  scrolling rows, its groups' names muted and files with their icons
  (2026-12-13). Sandhill's own
  Restricted and Ask modes are gone. There is
  no web-search switch: each agent keeps its own default. Following the
  agent's edits is only in Settings → General. How full the conversation
  is shows as a ring and a percentage, "◔ 42%" (Juanjose, 2026-11-16).
- "/" in the message box (Juanjose, 2026-11-16; `docs/design/done/slash-plan.md`):
  typed at the start of a message (or from the @ list's "Commands and
  skills…"), it lists Model, Compact while a conversation runs, and skills
  installed through Sandhill, then the agent's commands and skills. Model
  opens the model popup with the keyboard on the chosen model. Juanjose
  removed the built-in guides from this list on 2026-11-27. A person's
  own command or skill named "model" keeps its place under Commands or
  Skills. Model and Compact act at once. Other picks add a chip at the
  start of the message, one per message. Codex's own skills go as Codex's
  skill input.
  A skill installed through Sandhill prepends an instruction to read it
  with `get_skill`. The other commands and skills go as "/name text".
  Claude Code's list comes from its command and skill folders on the device
  (names and descriptions only). Codex reports its own list.
- Conversation tools (Juanjose, 2026-11-16; `docs/design/done/chat-editor-batch-plan.md`):
  Up in the message box (caret on its first line) brings back this
  conversation's earlier messages, Down comes forward and past the newest
  returns the unsent text. The user's messages can be selected like
  replies; right-clicking either offers Copy (the selection, else the whole
  message) and Send to Message Box. Every code block in a reply, and the
  code of an agent's steps (coloured like the editor, selectable), has Copy
  and ⋯: Insert at Cursor, Add Cell Below (in the code's language),
  Run in Console, New File (`untitled.py`…). Under each table in a reply:
  Copy (tab-separated), Save as CSV… (on this Mac) and Open in Data
  Explorer, which makes `ai_table_N` in the Console's session with a run
  shown as "run by Sandhill". Agents end a finished reply with one or two
  suggestions in a hidden line (`<!-- next: … | … -->`); the latest
  reply's show as chips, and a click only fills the box. Picks add up
  (Juanjose, 2026-12-16: "ai输入框上面的建议选了一个之后，再选另一个会把前一个
  覆盖，能否同时两个建议都选"): a click, or Space or Return on a chip with
  the keyboard, adds its suggestion on a line of its own after whatever the
  box holds, typed text too, and the chip shows as picked (raised, with a
  check) while that line is in the box unchanged; clicked again, that line
  comes back out and the rest stays. Nothing is sent, and sending works as
  before; before, a pick took the place of the box's text. The user's own
  sent message keeps its line breaks, so picks show on lines of their own
  in it (the same day; Markdown flowed them into one line). The cell toolbar's
  Ask AI and the editor's right-click "Ask AI About Selection" put the cell
  (a # chip) or the selected code (a chip named "file:12–18") in the box
  and send nothing.
- As a message goes out (2026-12-25, small faults Juanjose asked to have
  mended; how is as built that day): Send takes no press until the turn of
  the message just sent shows, 10 seconds at most, as Stop comes in its
  place; Return sends meanwhile, as before. A double click on Send doesn't
  stop the turn it began, nor does one on Stop send the next message in the
  box; Stop pressed right after sending still stops at once. Conversations, opened
  meanwhile, stays open as the new conversation begins. The buttons in a
  conversation (a suggested note's, a question's, a step's row) are not
  made again while any agent goes on talking, so a press on one lands. The
  buttons in the row of its name keep their places as a turn begins or ends.
- The agent's work (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`):
  while an agent works, its steps show in plain words, one line each with
  an icon and how long it took, under "Working for …" (across whose words
  a band sweeps every 1.8 s while the agent works, the letters fading
  under it toward the column's colour, KokonutUI's shimmer: Juanjose,
  2026-12-18, Q1508 B, the one loop allowed; since 2026-12-19 only the
  letters change, as the pane lies on the column's glass; still
  under Reduce Motion and the check aid's still mode). When the turn ends
  they fold into "Worked for 1m 56s" ("Stopped after …", "Failed after
  …"), which opens them again. A half-point neutral line sits to the
  left of a turn's open work list when it has two or more tool rows
  (Juanjose, 2026-12-16, Studio choice C). Finished ticks stay faint
  grey. [Since 2026-12-18 (Juanjose, Q1472, Q1473, Q1478,
  `docs/design/ai-pane-kokonut-plan.md`): each finished step shows its
  kind's grey mark; a thread runs through the marks, fading downward, in
  place of the half-point line; a step's verb is darker than the rest of
  its words, which stay the words they were, and its time stands at the
  right; the turn's line has the kinds of work it did as small tinted
  circles before "Worked for …". Your message is KokonutUI's bubble, the
  next-step chips its white pills with a ring.] A turn that made plots or changed files
  ends with one card: the plots as small pictures, each file with lines
  added and removed, and Review. Under the reply: Copy, Send to Message
  Box and the time, then the next-step chips. Approvals say in a sentence
  what the agent wants to do. Reads in a row join into one line; lines added and removed
  are counted by comparing lines; durations show for runs of a second or
  more; what the agent said between steps folds with them, its last words
  stay outside; a turn waiting for the user never folds. A step the app
  can't word keeps its tool's name, and a click on any step still shows its
  code, diff and output with Copy and ⋯. Review opens the changes in the
  editor's comparison view (Git's), one file after another; a click on a
  plot opens it in the plot window (as drawn when no session has it;
  Juanjose, 2026-12-07, question 847), a click on a file shows its
  changes.
  What an edit replaced (2026-11-26) comes from the agent's own account
  when it gives one: Claude Code's hunks, numbered from the file (so
  Review's line numbers are the file's, and an edit of every match counts
  every match), and a notebook cell's earlier source. Otherwise it comes
  from file history: the version kept last before the step began, for a
  whole file written by an agent that doesn't say and
  for a cell changed with Sandhill's `edit_cell` (a Quarto or R Markdown
  chunk's is the code the agent named it by: 2026-12-24). A cell or chunk
  the agent deleted (`delete_cell`) counts too, all its lines taken away,
  also in a turn that did nothing else (Juanjose, 2026-12-24): a notebook
  cell's lines are in the tool's answer. Taking a turn back still leaves
  what it deleted away, and its question says so ("as it was before
  (+2 −1), except the deleted cell"); Undo where the cell was brings it
  back. A file never opened or
  saved in Sandhill has no such version: a written file then counts as all
  added, a changed cell shows no counts. No count shows until it is known.
  A cell's changes are numbered from the cell, which the hunk names. The
  line, the card, an opened step and Review show the same counts and
  hunks. Under a cell an agent changed, the note reads as the story tells
  an edit, "Codex changed this cell · +2 −1", with Keep and Undo (Juanjose,
  2026-11-26; it said "Changed by Codex").
- The to-do list and a failed command's last lines (Juanjose, 2026-12-18,
  Q1475, Q1476, `docs/design/ai-pane-kokonut-plan.md`): the agent's to-do
  list (Claude Code's TodoWrite, Codex's plan) is a card at the top of
  the turn's work, KokonutUI's To-dos: a ring and "1 of 4", each item with
  its mark (Q1472; a solid grey ring for one not started, Q1482), the one
  in hand washed in the running green with the running mark, done ones
  struck through and kept in the agent's order.
  It shows the latest list, changes in place, folds with the steps, and
  the "Updated the to-do list" lines go. Under a failed command's line its
  last three lines show on a dark panel with their numbers (Q1479),
  "Failed after 1.3s" and Show all, which opens the step's details as a
  click on the line does; the lines are in General's code font and size
  and select as text outputs do.
- The conversation, put right (Juanjose, 2026-12-13, Q1298–Q1301, after
  the review on `docs/design/ui/chat-review/chat-review.html`): a step's
  line wraps and never runs past the column, and a command the agent runs
  without describing it is told shortly ("Ran R code" for `Rscript -e`,
  "Ran Python code" for `python -c`, a long command cut after its first
  words with "…"), the whole command in the step's details. While the
  agent waits for you, the turn's line reads "Waiting for you · 7m 05s",
  how long it has waited in the one duration format (Q1299; it read
  "Working for …" and counted the turn). A turn stopped or failed before
  its first step still has its line, "Stopped after 0.6s" with nothing to
  open, and History calls it Stopped or Failed (it showed only the time,
  and History said Done), when the agent says how it ended: Codex does,
  and an error does; Claude Code says nothing when stopped, so its line
  shows once the turn has a step (an answer whose end hasn't arrived yet
  never reads as stopped). The approval card's buttons stay ordinary
  buttons, all one size, with room between what it would run and them
  (Q1300). [Replaced on 2026-12-18 (Q1471): Allow once in ink at the
  right, Deny beside it as words, and the choices that remember (For this
  chat, For this project) as words at the left; the same choices, each
  one click.] A question's options are rows holding their own description,
  the picked one tinted with its check, its picks kept while another
  conversation is open, and Answer and Skip are one size. The cards in
  the conversation (approvals, questions, a step's details, Claude's
  folder trust) stand on the floating surface (`look.md`) [on
  KokonutUI's tray and card since 2026-12-18, Q1470]. A failed turn
  says in a plain sentence what went wrong ("Codex lost its connection
  and couldn't finish."), the agent's own words under Details, with Try
  again, which only puts that turn's message back in the box and never
  sends it, offered on the latest turn only (Q1301; built the same day,
  after the batch was checked). [Since 2026-12-18 (Q1511): a finished
  latest reply has Ask Again (↻) beside Copy, which asks the same message
  again as a new version; Try again on a failed turn is unchanged.] The conversation's own errors ("Codex
  couldn't compact") keep their words.
  The words follow the settled ones: "Settings → Agents" (never "Welcome
  → Agents"), "Asked 3 questions", a notebook edit asked as one ("Claude
  Code wants to edit a cell in de.ipynb"), and under a cell the agent's
  full name ("Claude Code changed this cell", "Claude Code deleted this
  cell").
- Notifications when an agent waits or finishes (Juanjose, 2026-12-13,
  Q1302 for the plan, Q1305–Q1307 answered and built the same day;
  `docs/design/agent-notifications-plan.md`): a macOS notification when
  an agent starts waiting for you (an approval or a question) and when a
  turn that ran a minute or more ends (done, stopped or failed), only
  while that conversation isn't on screen: the window in front and not
  minimised, its project in front, the AI tab showing and that
  conversation open; seen as it began, it never notifies later. The
  title is the conversation's name; the words are History's and the
  turn's line ("Codex asks to run a command", "Codex worked for 3m 12s",
  "Stopped after 1m 40s"), with the project, and its device when it isn't
  This Mac, on the line under them (nsh's notifications have no
  subtitle). Each wait and each end notifies once; an answered question's
  notification is taken off. A wait notifies only at the moment it
  begins, and an end only for a turn this run saw going, so the history
  read back when a project opens never notifies; a turn that ends without
  saying how waits four seconds before it is told. A click brings the
  project, the AI tab and the conversation to the front. macOS is asked
  once, at the first message sent to an agent in a run, never at launch
  and never while the switch is off. Settings → General, AI agents:
  "Notify when an agent or a Guide's step finishes" ("Notify when an agent
  waits or finishes" until 2026-12-24), on by default (Q1307). Only
  while Sandhill runs. A Guide's step is told by the
  same rule (Juanjose, 2026-12-23, Q1803 A; built on 2026-12-24;
  `window.md`, "How a finished step is told"), and its Run asks macOS as a
  message does. No notification has buttons (Juanjose, 2026-12-31, Q1723;
  `docs/design/done/notification-buttons-plan.md`): a press anywhere on one
  opens what it is about. The one about counting reads or the full pipeline
  opened nothing until then; it opens its project, on the step that counted
  the reads or found the peaks. Tests and the check aid record what would
  show and never post or ask. Exporting a conversation (from
  `docs/design/agents-v2-plan.md`) is not planned.
- Stop, then edit and send again (Juanjose, 2026-12-16, E1 B, E2 A, E3 A,
  E4 A, E5 A; `docs/design/agent-stop-edit-plan.md`). Stop leaves the
  turn as it was, with what it wrote and its file card. Under the latest
  turn, once the agent says it was stopped, Edit and Resend and Remove,
  and "This turn stays until you choose." Each of your messages shows
  Edit while the pointer is over it: left of its bubble, at its last
  line, in the room the bubble never takes, so that nothing moves as it
  comes and goes and it covers no words; where the pane is too narrow for
  its word, the pencil alone (Juanjose, 2027-01-01, after
  "鼠标悬浮在已经发出的信息上出现“Edit”之后，下面的内容全部下移"; under the message until
  then). Each asks once in place
  ("Take this turn out and put your message back in the box?", "Take
  this turn out of the conversation?", "Edit this message? It and the
  turn after it leave the conversation.", the messages it takes out
  faded), with a tick to put back the files those turns changed, ticked
  and naming them, and the line "Code it ran in your R or Python session
  stays: its variables, plots and the files that code wrote."; then
  Cancel before the red Take Out, Remove or Edit, and Escape is Cancel.
  [Since 2026-12-18 (Q1510, Q1512): Edit, and Edit and Resend, open the
  message in place and keep the turns as an earlier version instead of
  taking them out; only Remove takes a turn out. See Versions of a
  conversation below.]
  The turn and every turn after it leave the agent's memory too (Codex:
  `thread/revert` before the turn); no copy is kept (no Edit in a Copy)
  [replaced on 2026-12-18 by versions (Q1510): an edited message keeps the
  old turns as a version].
  Sandhill puts each file back from the changes it recorded for the
  turns' file cards, only where the file is still as they left it: a
  notebook cell changed through Sandhill goes back in that cell, through
  the open notebook when it is in front and saved as the agent's edit
  was; a file the agent wrote behind the open document goes back on disk.
  One changed since is named and left; a file they made goes to the
  Trash. A file it can't put back (a cell or chunk the agent added or
  deleted, a change whose lines weren't recorded) isn't named in the
  question, and one that fails is named as couldn't be put back. Files
  written by code the agent ran (R, Python, the shell, which Codex often
  uses to edit) are not put back. One line stays where the turns
  were ("Took out the stopped turn and put back analysis.qmd."); a turn
  taken out can't come back. Edit and Resend and Edit put the message back
  in the box with its chips; Remove leaves the box as it is. Codex's Undo
  last exchange stays in the context panel. Claude Code: its trial was run
  on 2026-12-16 (2.1.351): its rewind menu can be driven by keys, but it
  forgets a rewind when it starts again unless a message was sent after
  it. Juanjose chose B the same day (Q1415): Edit and Resend, Remove and
  Edit work for Claude Code too, and whenever Sandhill starts Claude Code
  again it first takes the same turn out again by keys, before anything
  else, saying so plainly if Claude Code's menu isn't as expected
  (`docs/design/agent-stop-edit-plan.md`, section 15). Built on
  2026-12-16 after the fix for the message box stuck after Stop (section
  16) and run with the real Claude Code (section 17): Sandhill drives
  Claude Code's rewind menu by keys, each step read back from its screen,
  and chooses "Restore conversation" (Sandhill puts the files back
  itself); anything unexpected backs out with Escape and says "Claude
  Code's rewind menu wasn't as expected; nothing was taken out." Text you
  typed in Claude Code's own command line is never cleared. A take-out
  confirmed while Claude Code isn't running starts it again first,
  without a message. If the same turns can't be taken out again after a
  start, the take-outs are given up: the turns show again with their row,
  the conversation says "Claude Code brought back the turn you took out;
  take it out again from its row.", and the message stays in the box,
  unsent.
- After Stop in a Claude Code conversation (Juanjose, 2026-12-16,
  `docs/design/agent-stop-edit-plan.md`, section 16): Claude Code stops
  without a word to Sandhill, so after a lone Escape or Ctrl+C into a
  Claude Code that is busy or asking, Sandhill reads Claude Code's own
  record for 10 seconds and ends the turn as stopped only when the record
  says it was interrupted; a timer alone never ends a turn. Codex is
  unchanged. If Claude Code hasn't said it stopped 10 seconds after Stop,
  one line under the box says "Claude Code hasn't stopped yet. Press Stop
  again, or show its command line to see what it's doing." (S1 A, Q1417).
  Under a Claude Code turn stopped this way, Edit and Resend and Remove
  showed greyed with "Not available for Claude Code yet." until section
  15's B was built (S2 A, Q1418); they work since 2026-12-16 (section 17).
- Versions of a conversation (Juanjose, 2026-12-18, Q1510 C and Q1511–Q1517
  A, every recommendation; `docs/design/ai-branches-plan.md`, after
  KokonutUI's "AI Conversation Branches"): an edited message, or a finished
  reply asked again, is kept as a version instead of taken out. Edit beside
  one of your messages turns its bubble into a box in place holding your
  words and chips, "Sending makes version 2. Version 1 stays.", then Cancel
  and Send in ink; Return sends and Escape cancels; nothing is asked first
  and nothing is red (Q1512). When the turns after it changed files Sandhill
  recorded, the box names them with a tick to put them back as they were
  before the message, ticked (E4 A kept). Stop, then Edit and Resend, does
  the same for the stopped turn, which stays as version 1; Remove still
  takes it out. Ask Again (↻) sits beside Copy under the latest finished
  reply only (Q1511). ‹ 1/2 › under the message where versions part switches
  between them; the messages that change slide in from the arrow's side over
  about 0.2 s on the soft spring, and land at once with Reduce Motion. A
  switch asks in the row first, "Show version 1 of this message?", with a
  tick naming the files the agent changed, ticked, to put them as that
  version left them, the line on what stays (the R or Python session, files
  written by code), then Cancel and Show Version 1 in ink; Escape is Cancel;
  with no recorded file it switches at once (Q1513). Only files the agent
  changed with its own edits follow a version, and only where each is still
  as the shown version left it; one changed since is named and left. The map
  is a column at the conversation's right while it has versions: hollow dots
  for your messages and filled ones for replies, the version shown in ink,
  the others faint; pointing at a dot shows the message's first lines and
  clicking it asks as the arrows do; "2 versions" shows in the title row,
  and in a pane narrower than 400 points the map is a popup from it (Q1514).
  History has one row per conversation (Q1515). Remove Version… in the
  conversation's actions asks in the row, with Cancel before a red Remove;
  the last version can't be removed this way (Q1516). [Since 2026-12-19
  (Q1526, both): removing a conversation, or one of its versions, also
  archives its Codex thread, so it leaves Codex's own lists and stays among
  Codex's archived threads; Claude Code has no archive.] While a turn runs or
  waits for you, the arrows, the map, Edit and Ask Again are faded. Each
  version is its own agent conversation (Codex's fork through a turn, Claude
  Code's fork of its session), so the agent knows only the version shown,
  and the first message after a switch may cost more while the agent reads
  that version again. Built only after a trial with the real Claude Code and
  Codex, signed in by Juanjose in a test copy (Q1517).
- Fork (Juanjose, 2027-01-01, Q1752–Q1757 and Q1771, every recommendation;
  `docs/design/ai-fork-plan.md`; decided, not built yet): from any finished
  reply, a new conversation with everything up to that reply, for Claude
  Code and Codex. The original doesn't change, and both can go on, also at
  the same time. A version stays inside its conversation; a fork is a
  conversation of its own.
  - The button is an icon (Lucide's `split`), always in the reply's row
    after Copy and Send to Message Box, with "Fork from Here" as its
    tooltip. It moves nothing (Q1752 A).
  - A press opens the new conversation at once and asks nothing. Under the
    copied reply stands "Forked from *name*" with Open, which goes back to
    that reply, and "Files and your R and Python variables are shared: a
    change in one conversation is a change in both." (Q1753 A).
  - It is called "Fork of *name*" until its first message, then by that
    message, as every conversation is; a rename wins (Q1754 A).
  - When a fork or its original changed a file the other one read or
    changed, a chip in the message box says so ("Fork changed fit.R",
    "Original changed fit.R"), and the agent is told with the message
    unless × took it out. Only between a fork and its original (Q1755 B).
    It counts the agents' own edits and, decided after the trial, files they
    changed with a command: one whose own time is later than this
    conversation last read or changed it, and lies in one of the other's
    turns. While both work, it may remind once too often. It doesn't see a
    change made with a command before the fork, when you have saved the file
    yourself since (Q1771 A).
  - Codex's Continue as new goes from the ring's panel, since Fork under the
    latest reply does the same. New conversation with a summary stays
    (Q1756 A).
  - A press starts no agent and costs nothing: the agent's own copy is made
    with the fork's first message. When the agent can't go back to that
    reply, it reads the conversation as text, and the pane says so.
  - A fork takes the version shown, and the same agent, account, model,
    effort and mode; "For this chat" answers and what is typed in the box
    stay with the original. Removing one leaves the other. Pressing Fork
    again on the same reply opens the fork that has no message yet.
  - Tried first with the real Claude Code and Codex in test copies, then
    built (Q1757 A). [Tried 2027-01-01, the plan's section 13: both work.
    Fork can be used once the chip for changed files is there, not before.]
- Context panel (Juanjose, 2026-11-16; `docs/design/done/context-plan.md`):
  for Claude Code and Codex, the ring in the box opens a panel with how
  full the conversation is (number, %, a bar of the last request's parts,
  room left), the last request (read from cache, written to cache, new
  input, reply, Codex's reasoning), the conversation's totals (Claude Code
  also cost "at API prices", time and lines changed), Codex's instruction
  files, and actions: Compact (Claude Code with an optional "keep in
  mind"), Claude Code's full breakdown (its own /context), Codex's Undo
  last exchange and Continue as new, and "New conversation with a summary"
  (the agent writes a summary, which opens attached to a new conversation
  with the same agent, model and mode). [Decided 2027-01-01 (Q1756), to
  come with Fork: Continue as new goes.]

## The agents
- Supported agents are Claude Code and Codex. Sandhill runs their
  unmodified CLIs and never reads or reuses their OAuth tokens.
- Removed (Juanjose, 2026-11-27): "remove all of them. I don't need them any more."
  Antigravity, OpenScience, Oh My Pi, pi and Posit Assistant were paused
  on 2026-11-18. Their integrations are gone. History shows any saved
  messages from them as read-only conversations. Conversations with only
  a terminal log stay on disk and are left out of History. Sandhill
  ignores saved settings and accounts for the removed agents.
- Skills (Juanjose, 2026-11-16; `docs/design/done/skills-plan.md`): Settings →
  Agents → Skills shows Installed and Suggested (Juanjose, 2026-11-27).
  It installs skills (folders with a `SKILL.md`) per device, from Sandhill's
  Suggested list, GitHub, or a folder or zip on the Mac, after a card shows
  the source, licence, files and any scripts; Copy to… sends one to another
  device. Sandhill keeps them in its own state folder and gives them to
  every agent through its `get_skill` tool and "/", never through the
  agents' own folders. Suggested is only skills published under a
  GPL-compatible licence, fetched at a pinned commit on Add: Anthropic's
  eight Apache-2.0 science skills. Claude Science's own skills and
  connectors are inside its app and are not copied. No Sandhill-written
  skills for other tools until Juanjose asks. No automatic updates. Connectors
  come after skills, in their own plan.
- Connectors (Juanjose, 2026-11-16; `docs/design/done/connectors-plan.md`):
  Settings → Agents → Connectors adds MCP servers per device (Sandhill's list, a web
  address with an optional key, or a command), with Copy to…. The daemon
  holds the connections and every agent reaches them through Sandhill's
  tool server (`list_connectors`, `query_connector`, `call_connector`), never
  through the agents' own settings; only connectors from Sandhill's list
  run without the agent's approval. Sandhill's list: BioMCP, BioContextAI
  Knowledgebase and Open Targets, none needing an account. Anthropic's
  hosted PubMed, bioRxiv, Clinical Trials and ChEMBL addresses are left
  out. Sign-in connectors (Juanjose, 2026-11-16, phase 2; `docs/design/done/
  connector-sign-in-plan.md`): Consensus, Synapse, Wiley Scholar Gateway
  and BioRender join the list; the browser on the Mac signs in to the
  user's own account, the device keeps and renews the tokens, and nothing
  is copied between devices.
- Installing the agents (Juanjose, 2026-11-19; `docs/design/explore-next-plan.md`):
  Getting Ready can install Claude Code (`curl -fsSL
  https://claude.ai/install.sh | bash`) and Codex (`npm install -g
  @openai/codex`, which needs Node.js) with their own official commands,
  shown in the row before they run, as a job. Signing in stays on Settings →
  Agents; Getting Ready shows signed in as Agents last saw, never asking
  the agent.
  Moved (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`): the
  agents are not part of R and Python, so installing them and their
  status moved from Getting Ready to Settings → Agents, beside signing in.
  Official ways only (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`,
  section 5): Codex installs with Homebrew (`brew install --cask codex`)
  when Homebrew is there, else npm; each install is recorded and removed
  the same way if the user ticks it at uninstall. Both agents get
  Sandhill's tools when they start.
- The agent's Explore tools reach the session's window again (Juanjose,
  2026-12-13, Q1330): from the move to nsh on 2026-11-26 the window never
  said it held the session, so `quick_state`, `quick_suggest` (cluster
  names included) and `quick_make` answered "Open this session in
  Explore a Table first." A screen test now asks through an open window.
- Exploring tables (Juanjose, 2026-11-19; `docs/design/explore-next-plan.md`):
  Claude Code and Codex work in the session folder. Sandhill tells them
  to use plain words, say what the data cannot show, and read the open
  session's card with `quick_state` first. The agent can suggest unknown
  facts with `quick_suggest` but cannot replace what Sandhill found or the
  user told it. A suggestion takes a click before `quick_make` can use it.
  The agent describes a result using the template's numbers and never
  names a comparison direction the card does not know.
  A plot made with the agent's own code is marked as such in the plot
  window's title and in the default export name (in Plots until
  2026-12-07, question 847).

## Accounts and quota
- Agent accounts (Juanjose, 2026-11-13; `docs/design/done/agent-accounts-plan.md`):
  Claude Code and Codex can each have several accounts per device.
  Switching by hand inside a conversation resumes it with its context.
  Added accounts are folders of Sandhill's own
  (`CLAUDE_CONFIG_DIR`/`CODEX_HOME`) linking back to the user's folder for
  everything but the login, signed in once by the agent itself.
  The quota panel on Settings → Agents → Usage can switch the
  active conversation's account; at a limit the chat also offers
  "Continue with <account>". Nothing switches by itself. With no
  switchable conversation shown, the panel's "Use for new chats" sets
  the account new conversations start with; switching a
  conversation leaves that default alone. Claude's folder-trust question
  (asked once per account and folder) is pinned above the chat composer.
  Sandhill never reads or rewrites an agent's login.
- Signing in (Juanjose, 2026-12-16, Q1420 B, Q1422 A;
  `docs/design/agents-page-plan.md`): Claude Code signs itself in, in its
  own screens, as Anthropic's terms ask (`docs/design.md` §5). Sandhill's
  page first says what Claude Code will ask and why its own screens, with
  Cancel and Start; then Claude Code's screen beside its four steps, the
  current one read from the screen and saying what to press (none marked
  on a screen Sandhill doesn't know); then Sandhill's finish names the
  account and its plan. Sandhill presses no key for it, offers no field for
  its code and keeps nothing of the login; its words say "Sign in to Claude
  Code", never "Sign in with Claude". Codex signs in through its app-server
  (`account/login/start`; it was `codex login` in a terminal): on This Mac
  in the browser, with Open the Page Again and Copy Link, closing by itself;
  on a server the page and the code to enter there; Codex keeps the login.
  The sign-in belongs to the window, so changing Light/Dark, or saving any
  other setting, keeps it (Q1425 A; it was lost). Claude Code's sign-in
  finishes at its folder question, unanswered, once the account says it is
  signed in, so the home folder it starts in is never trusted (Q1423 A; it
  finished at Claude Code's prompt, after the question was answered);
  Juanjose's one real trial on 2026-12-17 (Q1435) showed the sign-in and
  Claude Code's first run kept.
- The quota panel (Juanjose,
  2026-11-13) shows each account as a card: bars and rings show what is
  LEFT (green ≥30%, amber 10–30%, red <10%) with the time to reset; Codex
  cards show banked resets and "Use Now…" (the soonest to expire, confirmed
  inline, through Codex's own app-server); Claude Code cannot report its
  limit resets, so its cards link to claude.ai Settings → Usage.
  Settings → Agents → Usage shows the 5h and 7d limits of each signed-in agent in
  capsules, as the share left ("5h 62%  7d 88%", "–" until checked).
  Clicking a capsule opens its quota panel. In the main window, usage
  shows only in the title bar over the right column (Juanjose,
  2026-12-16: "将AI面板里输入框下面的AI使用额度美化之后放到右边栏上面的标题工具栏里";
  his answers U1–U8, every first choice, `docs/design/title-bar-usage-plan.md`):
  at the start of that part, its ring in line with the conversation's
  text, plain as the buttons beside it (no capsule, a wash under the
  pointer). It is what is left of the limit closest to running out of
  the account the project in front's conversation uses (U7), from what
  the agent reported by itself or the last saved check; nothing is asked
  to fill it. A ring of what is left, green from 30% left (as Usage's
  rings, U8), amber under 30%, red under 10%; the share in the text
  colour (amber or red when low); when it resets, in grey (U1). With
  little room only the ring and the share show, the reset going to the
  tooltip (U5), which names every limit with its reset and, for a saved
  check, how old it is. Nothing shows when nothing is known or its
  window has reset (U3). It goes with the right column (U2); while that
  column fills the window it stands just before the bar's buttons. A
  click opens Settings → Agents → Usage (U6), on the window's device
  (Juanjose, 2026-11-27; VoiceOver reads "Plan limits on Settings →
  Agents → Usage"). The line under the AI pane's message box that showed
  it from 2026-11-26 (`docs/design/look-refresh-plan.md`; before, from
  2026-11-23, usage wasn't shown in the main window) is gone (U4).
  Sandhill asks for quota or sign-in status after a Refresh click or a
  finished sign-in (Juanjose, 2026-11-14), and the Agents tab asks each
  account whether it is signed in, as whom and on which plan, never its
  limits, when the tab opens, saying "Checking…" meanwhile (Juanjose,
  2026-12-16, Q1421 A; it showed "Sign-in status unknown" until a
  Refresh on Usage). Otherwise Usage shows what the last check saved on the
  device, until its window resets; the panel says beside each Refresh
  button how old the numbers are ("Updated 3h ago").
- Usage (Juanjose, 2026-11-16; `docs/design/done/usage-stats-plan.md`): a
  tab of Settings → Agents, one device at a time. For
  7 days, 30 days, 90 days or a year: requests, tokens (in and out), cache
  rate, estimated cost and active days; a bar for each day, coloured by
  agent; tables by agent and model and by project. Sandhill counts only
  its own conversations, from when this was built: each model request an
  agent reports to it (Claude Code's status line and Codex's token
  reports), kept on the device in `usage/<month>.jsonl` of its state
  folder. Usage shows records for the supported agents. Costs are the agents' own estimates at list prices; Codex
  gives none, so its cost shows "–". Read when shown and on Refresh, never
  on a timer.
