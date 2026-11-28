# AI agents

Settled decisions about the AI pane, its agents, accounts and pickers.
Moved here unchanged from `CLAUDE.md` on 2026-11-15; where an older plan
differs, this wins.

## Conversations
- Python single-cell (Juanjose, 2026-11-27): the helper reads
  `.sandhill/analysis.json` first and continues from the completed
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
- Use PubOmixR for AI-made R plots is on by default in Welcome → General.
  Agents write the chosen style into ggplot code and respect the user’s styling.
  Changing the switch applies to new conversations. (Juanjose, 2026-11-26)
- AI conversations belong to the whole project, not to one file. `@file`
  attaches a file to that one message only; `#` picks a notebook cell
  (and brings its output). No @ symbol is shown in the composer box.
  Messages carry no implicit document context (open file, cell or
  selection); only what the user adds with @ and # (Juanjose, 2026-11-12).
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
  sessions as chips), then over the message box "Start with" rows that only
  fill the box (an open file or a live table as @ chips, never sent by
  themselves) and "Continue" with the three latest conversations; the @ /
  # / / hints are in the empty box itself (Juanjose, 2026-11-26), not in a line
  over it.
  Explore a Table conversations (Juanjose, 2026-11-19) start with the session's
  tables as visible, removable @ chips; elsewhere messages still carry
  only what the user adds. Guided analyses (Juanjose, 2026-11-21;
  `docs/design/guided-analysis-plan.md`) start the same way, with the
  analysis's tables; a change the AI suggests to a step takes effect only
  when the user clicks it in the Guide.
  Before the first message, the composer names Anthropic (Claude Code)
  or OpenAI (Codex) and says that the provider receives messages and any
  parts of the tables the agent reads. Continue Without AI hides only
  that session's pane (Juanjose, 2026-11-19; `docs/design/explore-next-plan.md`).
- History (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`): a
  search field (names and messages), then Waiting for you, Today and
  Earlier; each row the name and when, then the agent's mark, the file
  (or Console) and one word of state: Working, "Asks to …" (waiting),
  Done, Stopped, Failed. Only a running conversation's own report is
  trusted; others read how their last turn ended.
- New conversation has no separate agent buttons. Agent/model selection stays
  in the composer picker, including Posit Assistant; PA manages models itself.

## Model and effort pickers
- The model and effort popup (Juanjose, 2026-11-27: built as drawn on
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
  one is with …", with its own account row; Posit Assistant's page says
  "Posit Assistant chooses its model in its own settings." No stars and
  no "Default" mark on Codex's starting model (Q-A: the favourites are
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
  word left out ("Sol 6.2" for `gpt-6.2-sol`, "Terra 6.1", "Opus 5.5",
  "Flash 3.8" for Antigravity's `gemini-3.8-flash-…`), for every agent
  whose IDs have both, wherever Sandhill names the model: the popup, the
  pill, a new conversation and the context panel. A name whose ID has no
  family and version (an alias, a provider's route such as
  `anthropic/claude-opus-5-5`) shows as the agent sends it.
- New conversation starts with Codex (Juanjose, 2026-11-14).
  Welcome → Agents (in Settings) has four tabs, Agents · Skills ·
  Connectors · Usage, beside the device tabs, each the page it was
  (Juanjose, 2026-11-27, `docs/design/ui/welcome-sidebar/sidebar-page.html`:
  Skills, Connectors and Usage were sidebar rows of their own). Its pages
  show the device chosen in Welcome, and a link from a project window or
  its AI pane (Manage Accounts…, Open Agents, the usage line) brings that
  window's device; Explore a Table's Set Up an AI Helper… brings This Mac.
  Agents are turned on or off on Welcome → Agents (Juanjose, 2026-11-15), a
  choice of this Mac for every device: off, an agent is not offered, never
  asked for models, accounts or quota, and its old chats take no messages.
  Antigravity starts off, with an amber line saying Google suspended an
  account used with Sandhill; the user may turn it on. The page lists the
  turned-on agents first, then the others, each by name; the order is set
  when the page opens (Juanjose, 2026-11-16). The page has one box
  per agent (mark, name, version and plan or "Not installed on …", switch)
  and, for Claude Code, Codex and Antigravity, their accounts: "Default for
  new chats" tag, Sign In when needed, a ⋯ menu (Use for New Chats,
  Rename…, Remove…) and "+ Add Account…". Removing asks in the row; the
  agent's own login is never renamed or removed. Returned effort-variant siblings
  share one row and their levels map to real IDs, without a second `--effort`.
  Preserve explicit provider/model selections and existing chats on refresh.
- Message box (Juanjose, 2026-11-16; `docs/design/done/composer-plan.md`):
  chips, then the text across the full width, then one row of pills:
  + (opens the @ list), the mode, "Code File/Console", the context ring,
  the model (the agent's mark, the model's name with its version, its level
  in grey words and a chevron that turns up while the popup is open;
  where the row is too narrow, the family and the level as small bars;
  Juanjose, 2026-11-27, replacing the short name and the bars) and
  a round send button (a round stop while the agent works). The empty box
  says what @, # and / do (Juanjose, 2026-11-26;
  `docs/design/look-refresh-plan.md`), in faint small text directly under
  the placeholder, inside the box's 8 points of room, so the empty box is
  as compact as drawn; the box grows with the text up to 196 points and
  then scrolls, and one dragged taller keeps its height until a double
  click on its top edge (fixed 2026-11-26: the placeholder sat on the
  box's edge with the hint far under it). Modes are each agent's own, in its
  own words, starting in its own default (Claude Code: Manual, Accept
  edits, Plan mode, Auto mode, Bypass permissions; Codex: Read Only,
  Default, Approve for me, Full Access, Plan mode; Antigravity: Default,
  Accept edits, Auto, Plan, Skip permissions; OpenScience: Build, Plan;
  Oh My Pi: Always ask, Write, YOLO, Plan). pi has no modes and runs
  everything; Sandhill's own Restricted and Ask modes are gone. There is
  no web-search switch: each agent keeps its own default. Following the
  agent's edits is only in Welcome → General. How full the conversation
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
  Claude Code's and Antigravity's lists come from their command and skill
  folders on the device (names and descriptions only), Codex's and pi's
  from asking them, OpenScience's and Oh My Pi's from their running
  conversation. Posit Assistant keeps its own screen's "/".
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
  reply's show as chips, and a click only fills the box. The cell toolbar's
  Ask AI and the editor's right-click "Ask AI About Selection" put the cell
  (a # chip) or the selected code (a chip named "file:12–18") in the box
  and send nothing.
- The agent's work (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`):
  while an agent works, its steps show in plain words, one line each with
  an icon and how long it took, under "Working for …". When the turn ends
  they fold into "Worked for 1m 56s" ("Stopped after …", "Failed after
  …"), which opens them again. A turn that made plots or changed files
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
  plot opens it, a click on a file shows its changes.
  What an edit replaced (2026-11-26) comes from the agent's own account
  when it gives one: Claude Code's hunks, numbered from the file (so
  Review's line numbers are the file's, and an edit of every match counts
  every match), and a notebook cell's earlier source. Otherwise it comes
  from file history: the version kept last before the step began, for a
  whole file written by an agent that doesn't say (pi, Antigravity) and
  for a cell changed with Sandhill's `edit_cell`. A file never opened or
  saved in Sandhill has no such version: a written file then counts as all
  added, a changed cell shows no counts. No count shows until it is known.
  A cell's changes are numbered from the cell, which the hunk names. The
  line, the card, an opened step and Review show the same counts and
  hunks. Under a cell an agent changed, the note reads as the story tells
  an edit, "Codex changed this cell · +2 −1", with Keep and Undo (Juanjose,
  2026-11-26; it said "Changed by Codex").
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
  with the same agent, model and mode). Other agents keep the plain popup.

## The agents
- Paused (Juanjose, 2026-11-18): only Claude Code and Codex run, until they fit
  Sandhill well. Antigravity, OpenScience, Oh My Pi, pi and Posit
  Assistant are on `sandhill_proto::PAUSED_AGENTS`: the daemon doesn't
  list, start, restart, sign in or ask them anything (not even
  `--version`), and the app offers them nowhere, Welcome → Agents
  included. Their old conversations stay readable. Their code and tests
  are kept; tests that reach them through requests check the refusal
  instead. To bring one back, take it off the list. Why: Google suspended
  an account whose Antigravity Sandhill drove, and its FAQ says wrapping
  `agy` in another app isn't supported on personal plans; Oh My Pi and pi
  are only as safe as the logins they hold.
- Agents: Claude Code and Codex run as unmodified CLIs. Do not read or reuse
  their OAuth tokens. OpenScience runs unmodified over ACP, chat only
  (Juanjose, 2026-11-11): deny its built-in `python` and `r` tools and direct
  analysis code to Sandhill's live kernels through MCP (served over loopback
  HTTP with a token, as its sandbox blocks the daemon socket). Oh My Pi (`omp`)
  runs unmodified over the same ACP bridge, and pi through its `--mode rpc`
  bridge (`pi-chat`), both with chat and command line, their own model
  accounts and no quota (Juanjose, 2026-11-12). Pass Sandhill's tools per run
  (ACP session request, per-run extensions/overlays); never edit `~/.omp`,
  and touch `~/.pi` only to add a `sandhill` entry to `agent/mcp.json` if pi
  cannot take MCP per run.
- Skills (Juanjose, 2026-11-16; `docs/design/done/skills-plan.md`): Welcome →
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
  Welcome → Agents → Connectors adds MCP servers per device (Sandhill's list, a web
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
  shown in the row before they run, as a job. Signing in stays on Welcome →
  Agents; Getting Ready shows signed in as Agents last saw, never asking
  the agent.
  Moved (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`): the
  agents are not part of R and Python, so installing them and their
  status moved from Getting Ready to Settings → Agents, beside signing in.
  Official ways only (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`,
  section 5): Codex installs with Homebrew (`brew install --cask codex`)
  when Homebrew is there, else npm; each install is recorded and removed
  the same way if the user ticks it at uninstall. Sandhill writes into an
  agent's own settings only when asked: Antigravity gets Sandhill's tools
  only after "Let Antigravity use Sandhill's tools" in Settings → Agents,
  and that exact entry is taken out when withdrawn or at uninstall.
- Exploring tables (Juanjose, 2026-11-19; `docs/design/explore-next-plan.md`):
  Claude Code and Codex work in the session folder. Sandhill tells them
  to use plain words, say what the data cannot show, and read the open
  session's card with `quick_state` first. The agent can suggest unknown
  facts with `quick_suggest` but cannot replace what Sandhill found or the
  user told it. A suggestion takes a click before `quick_make` can use it.
  The agent describes a result using the template's numbers and never
  names a comparison direction the card does not know.
  A plot made with the agent's own code is marked as such in Plots and
  in the default export name.

## Accounts and quota
- Agent accounts (Juanjose, 2026-11-13; `docs/design/done/agent-accounts-plan.md`):
  Claude Code, Codex and Antigravity can each have several accounts per
  device, switched by hand inside a conversation, which resumes with its
  context. Claude/Codex accounts are folders of Sandhill's own
  (`CLAUDE_CONFIG_DIR`/`CODEX_HOME`) linking back to the user's folder for
  everything but the login, signed in once by the agent itself; Antigravity's
  added accounts are Gemini API keys, its own Google login changes only for
  the whole device. The quota panel on Welcome → Agents → Usage can switch the
  active conversation's account; at a limit the chat also offers
  "Continue with <account>". Nothing switches by itself. With no
  switchable conversation shown, the panel's "Use for new chats" sets
  the account new conversations start with; switching a
  conversation leaves that default alone. Claude's folder-trust question
  (asked once per account and folder) is pinned above the chat composer.
  Sandhill never reads or rewrites an agent's login. The quota panel (Juanjose,
  2026-11-13) shows each account as a card: bars and rings show what is
  LEFT (green ≥30%, amber 10–30%, red <10%) with the time to reset; Codex
  cards show banked resets and "Use Now…" (the soonest to expire, confirmed
  inline, through Codex's own app-server); Claude Code cannot report its
  limit resets, so its cards link to claude.ai Settings → Usage.
  Welcome → Agents → Usage shows the 5h and 7d limits of each signed-in agent in
  capsules, as the share left ("5h 62%  7d 88%", "–" until checked).
  Clicking a capsule opens its quota panel. In the main window, usage
  shows only as one quiet line under the AI pane's message box: what is
  left of the conversation's account limit closest to running out and
  when it resets, from what the agent reported by itself or the last saved
  check; nothing is asked to fill it. A click opens Welcome → Agents →
  Usage (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`; before,
  from 2026-11-23, usage wasn't shown in the main window), on the
  window's device (Juanjose, 2026-11-27; VoiceOver reads "Plan limits on
  Welcome → Agents → Usage"). Amber under 30%
  left, red under 10%; a saved check says how old it is; the line hides
  once the window resets or when nothing is known.
  Posit Assistant, OpenScience, Oh My Pi and pi have no quota to show
  (Juanjose, 2026-11-14).
  Sandhill never asks an agent for its quota or sign-in on its own (Juanjose,
  2026-11-14, after Google suspended an Antigravity account that Sandhill
  had been checking every minute): only a Refresh click (that provider's
  accounts, or every account on Welcome) or a finished sign-in (that
  account) asks. Otherwise Usage shows what the last check saved on the
  device, until its window resets; the panel says beside each Refresh
  button how old the numbers are ("Updated 3h ago").
- Usage (Juanjose, 2026-11-16; `docs/design/done/usage-stats-plan.md`): a
  tab of Welcome → Agents, one device at a time, like `omp stats`. For
  7 days, 30 days, 90 days or a year: requests, tokens (in and out), cache
  rate, estimated cost and active days; a bar for each day, coloured by
  agent; tables by agent and model and by project. Sandhill counts only
  its own conversations, from when this was built: each model request an
  agent reports to it (Claude Code's status line, Codex's token reports,
  pi's replies, OpenScience's and Oh My Pi's turns), kept on the device in
  `usage/<month>.jsonl` of its state folder. It never reads the agents'
  own folders. Costs are the agents' own estimates at list prices; Codex
  gives none, so its cost shows "–". Read when shown and on Refresh, never
  on a timer.
