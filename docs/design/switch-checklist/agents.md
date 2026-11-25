# Switch checklist: agents.md

Every screen and action named in `docs/decisions/agents.md`, ticked in
Sandhill Next (`app-next/`) before the switch. Checked on 2026-11-25 by
Agent K3 with nsh 0.7.0 (the app-next checks were run again on 0.7.1 after
K1's move), in a test home
(`~/Library/Caches/sandhill-k3-test`: its own daemon, no AI accounts, the
throwaway R reached read-only). Marks:

- ✅ works as the decision says.
- ⚠️ works but differs, saying how.
- ❌ missing or broken.
- ⏸ only Juanjose can check it (the steps are under "For Juanjose" at the end).

How each was checked:

- **Live:** driven through the check aid (`SANDHILL_NEXT_CHECKS`, the
  `agent …` and `welcome …` commands) with stand-in `claude` and `codex`
  programs in the test home's `~/.local/bin`, which answer as the real
  CLIs do: Claude Code through Sandhill's hooks and status line, Codex
  through `app-server` (`app-next/tests/fixtures/fake-codex.py`). What
  the app sent was read from the stand-ins' logs, and runs from the test
  daemon's journal.
- **Test:** a headless or unit test in `app-next`.
- **Code:** read in `app-next/src`, compared with `app/src`.

The Mac's screen locked a few minutes into the live checks, so later window
pictures came out blank, and the few taken before were not kept. "Seen
before the lock" marks what those pictures showed. Items that need eyes
are ⏸.

## Conversations

- ✅ **Conversations belong to the project; History lists the project's
  conversations** (2026-11-12). live: four conversations in the test
  project, kept in `.sandhill/agents/` and chosen again from History
  (`agent select`).
- ✅ **@file attaches the file to that message only** (2026-11-12). live:
  the hook gave Claude "the file analysis.ipynb" with that message, and
  the box's chips were empty after sending.
- ✅ **# picks a notebook cell and brings its output** (2026-11-12). live:
  "#" listed "analysis.ipynb: cell 2" and "cell 3" (cells of the notebook
  named with @), and Claude was told "the cell `cell-3` of
  analysis.ipynb (get_outputs reads what it showed)".
- ✅ **No @ sign in the box; chips show bare names** (2026-11-12). live:
  chips `analysis.ipynb`, `analysis.ipynb › cell 3`.
- ✅ **Messages carry no hidden document context** (2026-11-12). live: with
  analysis.ipynb open in front, a message with no chips reached Claude with
  nothing added (the prompt hook printed nothing).
- ✅ **"Code File": the agent's code goes into the document in front, as a
  new cell** (2026-11-16). live: Codex's `add_cell` put
  `print('from the agent')` into analysis.ipynb and ran it in its R kernel
  (journal: run from that file, status ok).
- ✅ **With no document open, the agent's code goes into the Console**
  (2026-11-16). live: in a fresh window with no file open, Codex's
  `add_cell` ran `print('from the agent')` in the Console's R session
  (journal: run by Codex, no cell file, ok).
- ⚠️ **The new conversation screen: the agent centred (mark, name, model
  and account, the project's live sessions as chips); "Start with" rows that
  only fill the box; "Continue" with the three latest; the @ / # / Enter
  hints** (2026-11-14). live: "Start with: Explain analysis.ipynb" filled
  the box with a chip and sent nothing; Continue lists three. Fixed here:
  Continue is now ordered by last activity, not by start; the hints add "/".
  Still different from today's app: session chips show only the language
  (no busy dot); Continue rows have no agent mark or time; no "Explain what
  this project does" or "Suggest what to do next" starters.
- ✅ **Explore a Table conversations start with the session's tables as
  removable @ chips** (2026-11-19). Was ❌ (`add_explore_files` was a stub);
  fixed here. live: a copy of the GSE159851 session opened with its nine
  tables as chips in the new conversation's box. One difference from
  today's app, which took the table files at the top of the session's
  folder: Sandhill Next takes the tables the session loaded, so the counts
  table and sample sheet in `data/` and the DE results in `results/` all
  became chips.
- ✅ **Guided analyses start the same way** (2026-11-21). The same code
  (the session's first table load); the GSE159851 copy is a guided
  analysis.
- ✅ **An AI suggestion to a step takes effect only when clicked in the
  Guide** (2026-11-21). code: the card's Accept (`quick/view/card.rs:556`)
  and the single-cell "Use" (`quick/single_cell/view.rs:421-437`).
- ✅ **Before the first message, the box names Anthropic (Claude Code) or
  OpenAI (Codex) as receiving messages and the parts of tables the agent
  reads; Continue Without AI hides only that session's AI pane**
  (2026-11-19). Was ⚠️/❌ (named only the company, in every project, and
  had no Continue Without AI); fixed here to match today's app. code and
  build; ⏸ to see it.
- ✅ **No separate agent buttons: agent and model are chosen in the
  composer's picker** (2026-11-12). live (seen before the lock): the
  model popup's rail picks the agent.

## Model and effort pickers

- ⏸ **Thinking effort is one segmented bar: the fill reaches the level and
  carries its name, ticks, click and drag snap, spring and glow, the
  strongest level warm** (2026-11-12). live (seen before the lock): the
  bar showed "Medium" with ticks; test: clicking Low and Medium
  (`tests/agents.rs`). Dragging, the spring and the warm colour need eyes.
- ✅ **Model popup: 380 × 360, icon-only provider tabs on a 32-point rail,
  Favorites first then alphabetical, names in tooltips, the list scrolls**
  (2026-11-12). live (seen before the lock: star, Claude Code, Codex;
  about 370 × 350 measured), code (`view.rs:1353`).
- ✅ **A new conversation starts with Codex** (2026-11-14). live: the first
  screen showed Codex.
- ✅ **Effort variants share one row; slider levels map to real ids**
  (2026-11-12). test: the composer's unit tests (the same code as today's).
- ⏸ **Welcome → Agents turns agents on or off for this Mac; off, an agent
  is offered nowhere** (2026-11-15). code: `turned_off` filters the rail,
  favourites, default agent and the page (`agents/mod.rs:85`). test: the
  page opens (`tests/agents.rs`).
- ⏸ **The Agents page: turned-on agents first, then the others; one box per
  agent with mark, name, version and plan or "Not installed on …", and a
  switch; for Claude Code and Codex their accounts with "Default for new
  chats", Sign In, ⋯ (Use for New Chats, Rename…, Remove…), "+ Add
  Account…"; Remove asks in the row; the agent's own login is never renamed
  or removed** (2026-11-15, 2026-11-16). code: all present
  (`welcome/agent_pages/accounts.rs`). Today's app also had a Refresh of
  sign-in status here; Sandhill Next has it on Usage only.
- ✅ **Antigravity's amber warning line** (2026-11-15): Antigravity is paused,
  so neither app shows it.
- ✅ **Explicit model choices and existing chats survive a refresh**
  (2026-11-12). test: `resumed_options_keep_the_conversations_account`,
  `a_running_conversations_listed_model_is_its_row_not_a_second_one`.

## The message box

- ⚠️ **Chips, then the text across the full width, then one row of pills: +,
  the mode, Code File/Console, the context ring, the model, send/stop**
  (2026-11-16). live (seen before the lock): all there, but at the AI
  pane's opening width the send button wraps to a second line under +.
- ✅ **Modes are each agent's own, in its words, starting at its default;
  no web-search switch** (2026-11-16). live: Codex started in "Default";
  test: composer unit tests (the code is the same as today's).
- ❌ **Following the agent's edits is only in Welcome → General**
  (2026-11-16). The General switch is there but nothing reads it; following
  the edits (scrolling to and marking the agent's cell changes) lives in
  today's `app/src/agents/cell_ai.rs` with the cell diffs (Keep/Undo), not
  ported. A port of about a day, with the editor's cell work (K2's file).
- ⚠️ **How full the conversation is shows as a ring and a percentage, "◔
  42%"** (2026-11-16). live: Claude's status line reported 42%; code: the
  pill shows a fixed "◔" glyph and the number, not a ring drawn to the
  share.
- ✅ **"/" lists Sandhill's own (Compact while running, the guides), then the
  agent's commands and skills; a pick is one chip, first; Compact runs at
  once** (2026-11-16). live: "/" listed Compact, bio-study-design,
  scrna-scanpy, scrna-seurat, bio-results-review, then Claude's init,
  review, security-review. test: Codex skills go as skill input (composer
  tests).
- ✅ **Up on the first line brings back earlier messages, Down comes
  forward and past the newest returns the unsent text** (2026-11-16). live:
  `agent recall up/down`.

## Conversation tools

- ✅ **The user's messages can be selected; right-click Copy and Send to
  Message Box** (2026-11-16). Was ⚠️ (Send to Message Box replaced the box
  with the whole message); fixed here: the selection, else the whole
  message, is added on its own line. live: `agent send-to-box`. ⏸ the
  right-click itself.
- ✅ **Every code block in a reply has Copy and ⋯: Insert at Cursor, Add Cell
  Below, Run in Console, New File** (2026-11-16). live: each one, on the
  stand-in's R block: inserted into script.R, added a cell to
  analysis.ipynb, ran in the R Console (journal: ok), made `untitled.R`.
  Fixed here: New File now names the file for every language today's app
  knows (it knew only R, Python and text), and Add Cell Below, Run in
  Console and New File are greyed out when they can't be done.
- ⏸ **The code of an agent's steps is coloured like the editor, selectable,
  with Copy and ⋯** (2026-11-16). code: the same renderer as replies
  (`view.rs:518`).
- ✅ **Under each table in a reply: Copy (tab-separated), Save as CSV…, Open
  in Data Explorer, which makes `ai_table_N` in the Console's session with
  the run shown as "run by Sandhill"** (2026-11-16). Was ❌: it called
  `base64enc::base64decode` (not base R) and named tables
  `ai_table_<microseconds>`; fixed here as today's app. live: Copy gave
  "gene\tlog2FC\tpadj…"; Open in Data Explorer twice made `ai_table_1` and
  `ai_table_2` (journal: origin Sandhill, ok; `ls()` showed no other
  names). ⏸ Save as CSV… (the Mac's save dialog).
- ✅ **The latest reply's suggestions show as chips; a click only fills the
  box** (2026-11-16). Was ⚠️ (menu rows); fixed here. live: the stand-in's
  `<!-- next: … -->` gave two suggestions; `agent next 1` filled the box
  and sent nothing.
- ✅ **The cell toolbar's Ask AI and the editor's "Ask AI About Selection"
  put a # chip or a "file:12–18" chip in the box and send nothing**
  (2026-11-16). live: Ask AI on the first code cell gave the chip
  "analysis.ipynb › cell 2". code: the selection chip (`edits.rs:132`).

## Context panel

- ⚠️ **The ring opens a panel (Claude Code and Codex) with how full the
  conversation is (number, %, a bar of the last request's parts, room
  left), the last request, the totals (Claude Code also cost at API prices,
  time and lines changed), Codex's instruction files, and Compact (with
  "keep in mind"), Claude Code's full breakdown, Codex's Undo last exchange
  and Continue as new, and New conversation with a summary**
  (2026-11-16). code: the actions are all there; the figures are shown as
  raw key and value lines; the labelled bar of parts, room left, cost,
  time, lines changed and Codex's instruction files are missing (today's
  `app/src/agents/context_panel.rs:155-470`, about 300 lines: half a day).
  Other agents get the same panel instead of today's plain popup (moot
  while they are paused). Fixed here: "Continue as new" as written.

## The agents

- ✅ **Paused agents (Antigravity, OpenScience, Oh My Pi, pi, Posit
  Assistant) are offered nowhere; their old conversations stay readable**
  (2026-11-18). live: the rail offers only Claude Code and Codex; a Posit
  Assistant conversation planted in the project showed its chat and took no
  message.
- ✅ **Claude Code and Codex run as unmodified CLIs; their logins are never
  read** (2026-11-11). live: the stand-ins were started with the CLIs' own
  flags (`--settings`, `--mcp-config`, `--permission-mode`, `--resume`;
  `codex app-server`). daemon-side, the same in both apps.
- ⏸ **Skills: Welcome → Skills installs from Suggested, GitHub, or a folder
  or zip, after a card showing source, licence, files and scripts; Copy to…
  another device** (2026-11-16). test: installing from a folder
  (`tests/agents.rs`). Suggested and GitHub need the network; Copy to… a
  second device.
- ⏸ **Connectors: Welcome → Connectors adds MCP servers (Sandhill's list, a
  web address with a key, a command), Copy to…, sign-in connectors in the
  browser** (2026-11-16). test: the page opens; code: all present.
- ⏸ **Manage → Agents installs Claude Code and Codex with their official
  commands, shown in the row first, as a job** (2026-11-19, 2026-11-20).
  code: present. Not run (it would install the real CLIs). Today's app also
  says "Get Node.js…" when npm is needed and missing; Sandhill Next doesn't.
- ✅ **"Let Antigravity use Sandhill's tools"** (2026-11-20): Antigravity is
  paused, so neither app shows it.
- ✅ **A plot made with the agent's own code is marked as such in Plots and
  in the default export name** (2026-11-19). Was ⚠️ (Plots said "Made by AI
  code" but the export name didn't); fixed here. test:
  `a_plot_made_by_ai_code_says_so_in_its_export_name`.

## Accounts and quota

- ⏸ **Several accounts per agent; switching one inside a conversation
  resumes it with its context; at a limit the chat offers "Continue with
  <account>"; nothing switches by itself** (2026-11-13). test:
  `account_divider_preserves_order_and_ends_old_limit_offer`; code: the
  account popup and the offer (`view.rs:566`). Needs real accounts.
- ✅ **Claude's folder-trust question is pinned above the composer**
  (2026-11-13). live: the stand-in asked "Do you trust the files in this
  folder?"; the box refused to send ("answer its question above");
  answering Yes reached Claude, and the next message went through.
- ⚠️ **The quota panel: a card per account, bars and rings of what is left
  (green ≥30%, amber 10–30%, red <10%) with the time to reset; Codex's
  banked resets and "Use Now…" confirmed in the card; Claude cards link to
  claude.ai Settings → Usage; "Updated 3h ago" beside Refresh; "Use for new
  chats" when no conversation can switch** (2026-11-13). code: all there
  except the rings (bars only), and Sign In from a card. It opens under the
  capsules, not as a popup. ⏸ to see it.
- ⏸ **Welcome → Usage shows 5h and 7d as the share left ("5h 62%  7d
  88%", "–" until checked); a click opens the quota panel; usage is not in
  the main window** (2026-11-23). live: the stand-in reported 38% and 12%
  used, which should read "5h 62%  7d 88%". code: the capsules
  (`usage.rs:196-234`); nothing about quota outside Welcome.
- ⚠️ **Sandhill never asks an agent for its quota or sign-in on its own;
  only Refresh or a finished sign-in** (2026-11-14). The app: ✅. live:
  three minutes on Welcome's Usage and then Agents pages brought one
  `claude --version` (the Agents page lists versions) and no sign-in or
  quota call. code: `refresh` only from Refresh and a finished sign-in. But the daemon runs
  `claude auth status` on every Claude Code status-line update while a
  conversation runs (`crates/daemon/src/terminal/events.rs:85-100`, to tie
  the limits to the account): the stand-in logged one call per turn, with
  no Refresh. The stand-in updates its status line once a turn; the real
  Claude Code updates it far more often, so the real rate wasn't measured.
  The same in today's app. Needs Juanjose's decision.
- ✅ **Usage page: 7, 30, 90 days or a year; requests, tokens, cache rate,
  cost, active days; daily bars by agent; tables by agent and model and by
  project; Codex's cost "–"; Sandhill's own conversations only, kept in
  `usage/<month>.jsonl`; read when shown and on Refresh** (2026-11-16).
  live: each stand-in turn was recorded (Claude with cost 0.42, Codex
  without a cost). test: "30 days" and "Tokens by day" (`tests/agents.rs`).
  code: no timer.

## For Juanjose

Open Sandhill Next (`app/target/release/Sandhill Next.app`, once Juanjose asks
for a build) on a project with a notebook, with Claude Code or Codex signed
in:

1. **Effort bar:** click the model pill. Drag along the bar from the left
   end to the right end: the fill should follow and snap to each level, and
   the last level should turn warm (orange). Hover: a soft glow.
2. **Agents page:** Welcome → Manage → Agents. Turn Codex off: in a
   project's AI pane, the model popup's rail should no longer show Codex.
   Turn it back on. Check the account rows: "Default for new chats", the ⋯
   menu (Use for New Chats, Rename…, Remove…), "+ Add Account…"; Remove…
   asks in the row.
3. **Message box and replies:** send any question. Check the pills fit one
   row at your usual pane width; the ring shows a percentage after a reply.
   Right-click your own message: Copy and Send to Message Box. Open a step
   (its row) with code: the code is coloured and has Copy and ⋯. Under a
   table in a reply, Save as CSV… asks where and writes the file.
4. **Explore a Table:** start Explore on a table. Before the first
   message, the AI pane says which company receives the messages and offers
   Continue Without AI; clicking it hides the AI pane in that window only.
5. **No document open:** close every file in a project, ask the agent to
   add code: it should run in the Console.
6. **Usage:** Welcome → Usage. After a reply from Claude Code, the
   capsules show "5h …%  7d …%" as the share left; click one: the quota
   panel with bars, "Updated … ago" beside Refresh.
7. **Skills and connectors:** Welcome → Skills → Suggested: add one; its
   card shows the source, licence and files. Welcome → Connectors: add
   BioMCP from Sandhill's list. With a second device connected, Copy to…
   on each.
8. **Accounts:** with two Claude accounts, switch the account inside a
   conversation (the account pill): it goes on with its context.
