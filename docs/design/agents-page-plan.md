# Settings → Agents and its sign-in, again

Status: **answered by Juanjose on 2026-12-16, every recommendation**
(Q1420 B, Q1421 A, Q1422 A, Q1423 A, Q1424 A, Q1425 A); **built** on
2026-12-16 and 2026-12-17 in that order: the Light/Dark fault first, on its
own; then option B with the sign-in state read when the page opens,
Codex's sign-in through app-server and "Default" kept (section 13); then the
finish at the folder question, in its own commit, which **passed his one
real trial on his Mac on 2026-12-17** (Q1435; sections 12 and 13).

Written on 2026-12-16 after his "登录界面也要重新设计" (the sign-in screens
need a redesign too) and "Claude登录为什么是terminal 窗口" (why is Claude's
sign-in a terminal window?), with a picture of the Agents tab of Settings →
Agents in Dark: Claude Code's box ("2.1.351 · Terminal · your Claude plan",
a "Default" account with "Sign-in status unknown", "Default for new chats",
Sign In and ⋯, then a full-width "+ Add Account…"), and Codex's box ("Not
installed on This Mac", a full-width "Install…" above the same "Default"
row and a second full-width "+ Add Account…").

The page's first design, from 2026-11-15, has the same file name in
`docs/design/done/agents-page-plan.md`; why Sandhill runs Claude Code's whole
first run for a sign-in is in `docs/design/done/agent-accounts-plan.md`
(2026-11-13).

Pictures, light and dark, at real size: `docs/design/ui/agents-page/`
(`now-*` today, `a-*`, `b-*` and `c-*` the three options). The page with the
pictures and the questions, in Chinese:
`docs/design/ui/agents-page/questions.html`.

## 1. Why Claude Code's sign-in is a terminal

- Anthropic's terms (`docs/design.md` §5, lines 812–821) let a person sign in
  to the unmodified Claude Code program with their own Claude plan, also when
  another app runs it. They do not let an app offer a Claude.ai sign-in of its
  own ("Sign in with Claude"), or collect, store or pass on Claude.ai logins
  or their tokens.
- So Sandhill starts Claude Code and lets it sign itself in, in its own
  screens: a colour for its screens, the kind of sign-in, then Authorize at
  claude.ai in the browser. The terminal in the sheet is those screens.
- That stays in every option: Claude Code's own screens, answered by the
  person. Sandhill presses no key for them, has no field for the code Claude
  Code may ask for, and reads or keeps nothing of the login.
- What can change is the frame around those screens: what the sheet says
  before and after, its size, what shows while the browser is open, and when
  it finishes.
- Codex is different. OpenAI documents a sign-in through `codex app-server`
  (`account/login/start`, then `account/login/completed`), which Codex
  completes and keeps, so its sign-in can be drawn by Sandhill.
  `docs/design.md` (line 854) already says Codex signs in that way; the
  Agents page doesn't yet (finding 14).

## 2. How it was looked at

- A test app and its background program built from main `bb170773` (which
  has `ffe39f40`: the sheet finishes once Claude Code's prompt shows and the
  account says it is signed in), each with its own temporary home, on This
  Mac. Window 1,650 × 962 points on the main display; the pictures were drawn
  by the app itself, light and dark.
- Stand-ins for Claude Code and Codex: two small scripts that answer
  `--version` (2.1.351 and 0.178.0) and the sign-in state (Claude Code's
  `auth status --json`, Codex app-server's `account/read`), and draw a
  sign-in's screens one after another with the words and colours recorded
  from Juanjose's real 2.1.351 sign-in (kept in the tests of
  `app/src/agents/composer.rs`, lines 1176–1180). Codex's stand-in prints
  what `codex login` prints, with a made-up address.
- No real Claude Code or Codex ran and nobody signed in. Nothing touched the
  keychain, `~/.claude`, `~/.codex`, `~/.sandhill`, the installed Sandhill or
  its background program.
- The options were drawn by a prototype in the same code, which is not
  committed. The plans in their pictures (Team, Plus), the email and Codex's
  code and address are stand-ins.

## 3. What makes today's page and sheet busy or unclear

Places are at `bb170773`; `accounts.rs` is
`app/src/welcome/agent_pages/accounts.rs`.

The page:

1. **"Sign-in status unknown" when it could be read.** The row says it
   whenever nothing was saved (`account_row`, accounts.rs:594–599). The page
   asks with `refresh: false` (accounts.rs:229) and the Agents tab has no
   Refresh (only Usage has one, `usage.rs:177` and 251–253), so an account never
   checked stays "unknown" until a sign-in or a Refresh on Usage. Both agents
   answer cheaply: `claude auth status --json`
   (`crates/daemon/src/agents.rs:239`) and Codex's `account/read`. The rule
   that keeps it so is from 2026-11-14: "Sandhill asks for quota or sign-in
   status after a Refresh click or a finished sign-in"
   (`docs/decisions/agents.md`, line 634).
2. **Full-width bars.** "Install…" (accounts.rs:478), "+ Add Account…" (518)
   and the sheet's Cancel and Done (around 682) are Welcome's labelled button
   (`agent_pages/mod.rs:179`), which stretches across a column
   (`mod.rs:167`).
3. **Install… above the account.** For an agent that isn't installed, the
   page shows Install… (accounts.rs:478), then its Default account (485) and
   "+ Add Account…", which can't be used before it is installed.
4. **Words that mean nothing to him.** "2.1.351 · Terminal · your Claude
   plan" and "Codex app-server · your ChatGPT plan" (`app/src/agents/mod.rs`,
   lines 55 and 61, joined at accounts.rs:414): "Terminal" and "app-server"
   are how Sandhill runs them, and the version comes first.
5. **"Default" twice, meaning two things.** The agent's own login is named
   "Default" by the background program
   (`crates/daemon/src/accounts.rs:66–76`), and the tag "Default for new
   chats" (accounts.rs:609) shows even when it is the only account.
6. **A ⋯ that opens nothing.** On the agent's own login, when it is the one
   used for new chats, the menu is empty (Use for New Chats is left out
   because it is used, Rename… and Remove… because it is the agent's own;
   accounts.rs:627–655), yet the ⋯ shows. Found while drawing the options.
7. **No plan.** Signed in, a row shows only the email (accounts.rs:595).
   The background program already reads the plan (Claude Code's
   `subscriptionType`, `agents.rs:257`; Codex's `planType`,
   `terminal/codex/mod.rs:448`) but `AgentAccount`
   (`crates/proto/src/terminals.rs:99`) doesn't carry it.

The sheet:

8. **"Sign in to Default"** (accounts.rs:674): the account's name, not the
   agent's.
9. **Nothing said first.** The sheet opens on Claude Code's first screen, a
   colour question ("Choose the text style that looks best with your
   terminal"), with no word of what comes or why it is a terminal.
10. **Small.** A 340-point terminal (accounts.rs:677) in a 650-point sheet
    (686), started at 92 × 24 cells (accounts.rs:18).
11. **Nothing while the browser is open.** Claude Code says "Opening browser
    to sign in… Paste code here if prompted >" and the sheet adds nothing: not
    that the browser has opened claude.ai, not what to press there, not what
    to do if it didn't open. On a server the code is pasted into Claude Code's
    own line.
12. **The screens after the sign-in.** Claude Code's first run goes on to
    "Login successful. Press Enter to continue…" and then asks whether to
    trust the folder it was started in, which is the home folder (the
    background program starts it there, `crates/daemon/src/accounts.rs`,
    `sign_in`, lines 285–318): "Accessing workspace: ~ … Quick safety check:
    Is this a project you created or one you trust?". Yes trusts the home
    folder; whether Claude Code then also trusts the folders inside it was not
    checked here. "No, exit" ends Claude Code, which still finishes the sheet
    (since `ffe39f40`).
13. **The finish says little.** "Sign-in finished." (accounts.rs:679) names
    neither the account nor its plan, and Done is a full-width bar.
14. **Codex is a terminal too.** The same sheet runs `codex login`
    (`--device-auth` over ssh; `crates/daemon/src/accounts.rs:285–318`),
    whose address wraps over six lines. Sandhill's Codex bridge already has
    app-server's sign-in (`crates/daemon/src/terminal/codex/commands.rs:67`,
    276–296; `events.rs:116–124`), but the app never asks for it.
15. **A fault: Light/Dark during a sign-in loses it.** Section 4.

## 4. A fault: changing Light/Dark during a sign-in

- Reproduced twice in the test app through the check aid's `welcome theme
  light|dark`, which calls `Welcome::choose_appearance`
  (`app/src/welcome/mod.rs:1521`), the same function General's choice and
  the sun/moon button call (`toggle_theme`, 1514). The button itself was not
  pressed.
- With the sheet open, the Agents page then shows "Reading…" for good, the
  sheet goes, and the sign-in can't finish. The log says "a signal read or
  written after its owner was disposed", at `login_card`'s
  `login.ended.get()` (accounts.rs:664) and in `finish_at_prompt` (94).
- Why: the sign-in's `ended` signal is made inside the page's task
  (`sign_in`, accounts.rs:337), so it belongs to the page. A change of
  appearance rebuilds the page and drops it, while the sign-in, which the
  window keeps (`agent_login`), still holds it.
- The fix is small: make the sign-in's state belong to the window, not the
  page, and a screen test that changes the appearance during a sign-in.
  Question Q1425.
- Today's pictures were taken again without changing the appearance while a
  sheet was open.

## 5. What every option does

- Claude Code's own screens for its sign-in, as in section 1.
- The agent's switch, the order of the agents, Install… asking in its box
  first (`docs/decisions/agents.md`, 558–577), the ⋯ menu's items, Remove…
  asking in its row, the agent's own login never renamed or removed.
- Buttons at their own width, and one accent button on the page at a time
  (`docs/decisions/look.md`, line 202: "the accent is for the one main
  button"): the first account that needs signing in, the agents' own before
  added ones; while Install… asks, its Install.
- The version and plan in plain words: "Uses your Claude plan · version
  2.1.351", "Uses your ChatGPT plan · version 0.178.0", "Not installed on
  This Mac".
- An agent that isn't installed shows only Install…, no accounts.
- "Default for new chats" only with two or more accounts; the ⋯ only where
  its menu has something.
- The sign-in state read when the page opens (question Q1421): "Checking…" for
  the moment it takes (`b-checking`), then "Signed in as … · Team plan" or
  "Not signed in".
- The finish names the account and its plan.

## 6. Option A: today's boxes, put right

Pictures `a-page`, `a-install`, `a-theme`, `a-done`, `a-codex`, `a-two`.

- The page keeps its boxes: the agent's line (mark, name, "Uses your Claude
  plan · version 2.1.351", Install… when needed, switch), then each account by
  name with its state, Sign In and ⋯, then Add Account… at its own width.
- The sheet keeps Claude Code's screen, now titled "Sign in to Claude Code"
  (" · Work" for an added account), with one line above it ("Claude Code
  signs itself in, in its own screens below; Sandhill never sees your
  password. Choose with ↑ ↓ and Return; your browser opens to Authorize."),
  780 points wide with a 430-point screen and Cancel at the right. It ends
  with "Signed in to Claude Code as … · Team plan." and Done.
- Codex: the same sheet around `codex login`, with its own line.
- Rules it changes: the Agents page rule (`agents.md`, 304–309: the words,
  the tag, Install… and the accounts); the 2026-11-14 rule for this page if
  Q1421 is A; and the card widths (`look.md`, 247–249: question cards 380,
  forms 520 to 560, the folder chooser 720), which would name the sign-in
  card at 780 (today's 650 is not written there either).
- What it leaves: the colour question first, nothing while the browser is
  open, the folder question (unless Q1423 is A), Codex's long address.

## 7. Option B: rows, and Sandhill's pages around Claude Code's screens (recommended)

Pictures `b-page`, `b-checking`, `b-start`, `b-method`, `b-browser`,
`b-done`, `b-codex-wait`, `b-codex-code`, `b-codex-done`, `b-two`.

- **The page** is General's rows (`widgets::settings_group`'s look), one box
  per agent: the agent's row (mark, name, "Uses your Claude plan · version
  2.1.351", Install… when needed, switch), then its account, then a quiet
  "+ Add Account…" row. With one account it has no name and no tag: "Signed in
  as … / Team plan", or "Not signed in / Sign in to use Claude Code in
  conversations." with Sign In…. With two or more, each shows its name, and
  the one used says "used for new chats" in its second line (`b-two`).
- **Claude Code's sign-in in three parts:**
  1. *Sandhill's page first* (`b-start`, 540 points): "Sign in to Claude
     Code", its version and device, one sentence on what happens ("Claude Code
     signs in by itself, in its own screens, which Sandhill shows here. Your
     password goes only to claude.ai, in your browser; Sandhill keeps nothing
     of the sign-in."), its three questions as numbered lines, and why its own
     screens ("Anthropic lets apps run Claude Code with your plan, but not sign
     you in to Claude themselves"). Cancel and Start.
  2. *Claude Code's own screen beside its steps* (`b-method`, `b-browser`,
     940 points, the screen 400 tall): Choose a colour, Choose how to sign in,
     Authorize in your browser, Finish in Claude Code. The current step is read
     from Claude Code's screen, as Sandhill already reads its prompt and its
     folder question (`composer.rs`, `claude_prompt` at 567 and
     `trust_question` at 583); a screen it doesn't know marks no step. The
     current step says what to do: "Choose 1, 'Claude account with
     subscription', then Return"; while the browser is open, "press Authorize
     there, then come back. Didn't open? Click the link in Claude Code's
     screen."
  3. *Sandhill's finish* (`b-done`, 480 points): a green check, "Signed in to
     Claude Code", the email and plan, "New conversations with Claude Code use
     this account.", Done. Pictured finishing at the folder question, which is
     question Q1423; otherwise it finishes at Claude Code's prompt as today.
- **Codex's sign-in all Sandhill's own**, through app-server (question Q1422):
  the same first page with Continue in Browser; then "Finish signing in in
  your browser", Open the Page Again and Copy Link, closing by itself
  (`b-codex-wait`); on a server, which can't open the Mac's browser, the
  address and the code to enter there, large, with Copy Code and Open the Page
  (`b-codex-code`); then the same finish (`b-codex-done`).
- **Why it stays on the allowed side.** Start runs the unmodified Claude
  Code, which signs itself in. Sandhill's pages only say what Claude Code
  will ask and read its screen to mark the step; they never draw Claude's
  sign-in choices as Sandhill buttons, press a key, offer a field for the code
  or keep anything of the login. Its words say "Sign in to Claude Code" (the
  program), never "Sign in with Claude". Today's Sign In already starts the
  same sign-in; B adds words around it.
- **Rules it changes:** the Agents page rule (`agents.md`, 304–309: rows,
  words, the tag, Install…), the 2026-11-14 rule for this page if Q1421 is A, and
  a new rule for the sign-in's three parts. Codex's sign-in then follows
  `design.md` line 854. The card widths (`look.md`, 247–249) would name the
  step page at 940; the first page and Codex's pages are a form's 540; the
  finish, drawn at 480, would be built at a question card's 380.
- **Drawn differently from the rules, built by them:** "+ Add Account…" was
  drawn as plain text with its icon, which `look.md` allows only for the side
  panes' text actions (Clear Filters, Export, Apply, Source; 237–239), and
  CLAUDE.md's UI rules ask for Sandhill's Button; it would be the plain
  button at its own width. The current step's number was drawn in the
  accent, which `look.md` (202) keeps for the one main button, focus and
  links; it would be in the text colour.
- **Why recommended:** it answers both of his sentences. The page says each
  thing once, and the sign-in says why it is Claude Code's screen, what it
  will ask, what to do in the browser, and who signed in, without changing
  what Claude Code does.

## 8. Option C: one list, the sign-in in the agent's row

Pictures `c-page`, `c-theme`, `c-codex`, `c-two`.

- One box for every agent, one row each: mark, name, its state as the
  second line ("Signed in as … · Team plan", "Not signed in", "Not installed
  on This Mac"), then Sign In or Install…, ⋯ and the switch. Added accounts
  show, indented under their agent, only when there are some; Add Account…
  moves into the agent's ⋯ menu.
- Claude Code's sign-in opens inside its row, with no sheet (`c-theme`): one
  line of what it asks, Claude Code's screen 300 points tall, Cancel; the row
  says "Signing in…", and when signed in the screen goes and the row says who.
- Codex's: "Waiting for your browser…" in its row, Open Again and Cancel
  (`c-codex`).
- Rules it changes: as B, and three more. The sign-in has no card, though
  CLAUDE.md's UI rules keep a card for actions that affect the whole app,
  which a sign-in does (every project's conversations use it). The row grows
  by Claude Code's screen, where `look.md` (215) keeps a row's height when
  something is asked in it. And "+ Add Account…" leaves the page for the ⋯
  menu (`agents.md`, 304–309).
- The quietest page, but Claude Code's screen is cramped in a row and can be
  scrolled away, and Add Account… is hidden.

## 9. What else uses these words and parts

- `KINDS`' plan words are also the conversation's account caption, which
  takes their last part, "your Claude plan" (`app/src/agents/view.rs:822–826`);
  new words keep that caption as it is.
- "Default for new chats" in the model picker (`picker/view.rs:1046`;
  `agents.md`, line 266) is not changed.
- Usage's Sign In on a signed-out card (`usage.rs:291`) opens the same
  sign-in (`Accounts::sign_in_from`), so it gets the same sheet.
- The name "Default" in the picker, Usage, the quota panel and "Continue
  with …" stays unless Q1424 is B.
- Getting Ready shows each agent "signed in as Agents last saw (never asked
  here)" (`docs/decisions/window.md`, 1429–1430); with Q1421 A that is fresher,
  and Getting Ready still asks nothing.
- Tests that read today's words and ids: `app/tests/agent_sign_in.rs` and
  `agent_sign_in_exit.rs` (`welcome-agent-claude`, "Sign In", "Sign-in
  finished.", `agent-sign-in-terminal`), `edit_menu_chat.rs` (the switches
  under `welcome-agent-*`), `model_picker.rs` (the picker's tag). The ids
  stay.
- The sign-in sheet and `finish_at_prompt` are being changed now in other
  work (Stop, and edit and send again); building waits for it.

## 10. What each part costs

| Change | Where | Size | Tests |
|---|---|---|---|
| The state read when the page opens, "Checking…" (Q1421 A) | `accounts.rs` `load`; for Codex an account read that stops before the limits (today's refresh also reads them, `terminal/codex/mod.rs:418–421`) | small | a screen test with stand-ins |
| The plan beside the email | `AgentAccount` gets `plan` (`crates/proto/src/terminals.rs`), `apply_snapshot` passes it (`crates/daemon/src/accounts.rs:475`) | small | daemon unit test |
| Words, Install… on the agent's line, no accounts before install, the tag with two or more, ⋯ only with items, buttons at their width | `accounts.rs` `group`, `account_row`; `agents/mod.rs` `KINDS`, `agents/view.rs:822` | small with A; medium with B's rows or C's list | `agent_sign_in*.rs`, `edit_menu_chat.rs` |
| A's sheet: title, line, size, finish | `accounts.rs` `login_card` | small | `agent_sign_in*.rs` |
| B's first page, steps beside the screen, finish | `accounts.rs` `login_card` in three parts; the step read in `composer.rs` beside `claude_prompt` | medium | unit tests on the recorded screens (`composer.rs` tests); a screen test |
| Finishing at the folder question (Q1423 A) | `finish_at_prompt` | small | after one real trial on his Mac |
| Codex through app-server outside a conversation (Q1422 A), for added accounts in their own `CODEX_HOME` too | the background program: a new call that starts app-server's sign-in and reports its address, code and end, from the bridge's (`commands.rs:276–296`); the app's pages | medium | a daemon test with a stand-in app-server |
| The Light/Dark fault (Q1425) | `accounts.rs` `sign_in`: the sign-in's state made in the window's owner | small | a screen test changing the appearance during a sign-in |

## 11. Questions for Juanjose

Asked as Q1420–Q1425 on the page; first tagged L1–L6, in the same order.
Answered by Juanjose on 2026-12-16 with every recommendation: Q1420 B,
Q1421 A, Q1422 A, Q1423 A, Q1424 A, Q1425 A.

- **Q1420. Which design?** A. Today's boxes, put right. B. Rows, and Sandhill's
  pages around Claude Code's screens, Codex's sign-in Sandhill's own
  (**recommended**). C. One list, the sign-in in the agent's row. D. Keep
  today's.
- **Q1421. Whether an account is signed in, on the Agents tab?** A. Read when
  the page opens, only who is signed in and the plan, never the limits;
  "Checking…" meanwhile (**recommended**; changes the 2026-11-14 rule for
  this page). B. As today. C. A Check button on the Agents tab; the rule
  stays (the 2026-11-15 plan had a Refresh there).
- **Q1422. Codex's sign-in?** A. Sandhill's own pages through Codex's
  app-server, as `design.md` says: the browser, or on a server the code to
  enter (**recommended**; a new call in the background program). B. The
  terminal with `codex login`, framed like Claude Code's.
- **Q1423. When does Claude Code's sign-in finish?** A. At the folder question,
  as soon as Claude Code says the account is signed in, so the home folder
  is never offered for trust; only after one real trial on his Mac, with his
  word, showing that Claude Code closed there keeps the sign-in and its
  colour (**recommended**). B. At Claude Code's prompt, as today, after the
  folder question is answered.
- **Q1424. The agent's own login, with two or more accounts?** A. Keep
  "Default" everywhere; the one used says "used for new chats" in its second
  line (**recommended**: no new name in the picker, Usage or the captions).
  B. "Main" everywhere: the background program's name, the picker, Usage,
  the captions and "Continue with Main".
- **Q1425. The Light/Dark fault?** A. Fixed now, on its own, before the
  redesign (**recommended**: it loses a sign-in in progress). B. With the
  redesign.

## 12. How it is built

- **Q1425 A first, on its own:** the sign-in's state is made in the window's
  owner, so a rebuilt page no longer drops it; a screen test changes the
  appearance during a sign-in.
- **Then B, with Q1421 A, Q1422 A and Q1424 A:** the page's rows and words;
  the state read when the page opens (who and the plan, never the limits);
  `AgentAccount` carrying the plan; Claude Code's sign-in in its three parts;
  Codex's sign-in through app-server, a new call in the background program
  tested with a stand-in app-server.
- **Q1423 A last:** finishing at the folder question once the account says
  it is signed in. It ships only after one real trial on his Mac, in a fresh
  temporary home with a keychain file of its own, where he signs in once
  with Claude Code's own screens; if the trial fails, the sign-in keeps
  finishing at Claude Code's prompt (B) and this part is taken out. The
  trial passed on 2026-12-17 (section 13).

## 13. Built, 2026-12-17

- **Q1425 A** (`app/src/devices.rs`, `accounts.rs`): the sign-in is made
  under the window's owner, so a rebuilt page keeps it. The fault was wider
  than Light/Dark: saving any setting while the sheet was open rebuilt
  Welcome's page and lost the sign-in (`look::live()` follows
  `settings::changed()`); the fix covers them all.
  `app/tests/agent_sign_in_appearance.rs` failed on the old code ("Reading…"
  and a panic) and passes on the new.
- **The background program** (`crates/daemon/src/sign_in.rs`,
  `accounts.rs`, `terminal/codex/mod.rs`): `AgentAccount` carries the plan;
  `check_agent_accounts` asks who and which plan and never the limits;
  `start_agent_sign_in`, `agent_sign_in_state` and `cancel_agent_sign_in`
  run Codex's `account/login/start` in its app-server, an added account in
  its own folder, the browser on This Mac or a code on a server, one sign-in
  at a time, ended after 15 minutes (`docs/protocol.md`). Tested with a
  stand-in app-server (`crates/daemon/tests/agent_accounts.rs`).
- **The page and its sign-in** (`app/src/welcome/agent_pages/`): the rows
  of option B, "Checking…" as the page opens, Sandhill's first page,
  Claude Code's screen beside its four steps (`claude_steps.rs`, read from
  2.1.351's own screens), Codex's browser and code pages, and Sandhill's
  finish with the account and its plan; adding an account goes on to its
  sign-in, and Usage's Sign In… opens the same pages. Screen tests with
  stand-in agents: `agent_sign_in.rs`, `agent_sign_in_exit.rs`,
  `agent_sign_in_appearance.rs`, `agent_sign_in_codex.rs`.
- **Q1423 A, tried for real on 2026-12-17:** the sign-in finishes at the
  folder question, unanswered, once the account says it is signed in
  (`agent_sign_in_folder.rs`), in a commit of its own. Juanjose's one trial
  (Q1435) passed:
  - Where: a test Sandhill built from this branch, with a temporary home
    holding a keychain file of its own (named for the trial: a file named
    "login" can't be opened with its own password), its launcher refusing
    to start unless that keychain was the default there and unlocked, and
    Claude Code 2.1.351 with its own screens. A dry run first, with a
    stand-in in Claude Code's place, showed the trial's home, folder and
    keychain used all the way from the app to Claude Code.
  - He signed in once, in Claude Code's own screens; no keychain dialog
    appeared.
  - The sheet closed Claude Code 12 seconds after Claude Code saved the
    login, at the folder question, which nobody answered, and named his
    account and its plan.
  - Claude Code kept the sign-in and its first run: started again in the
    same home it went straight to the folder question, asking neither the
    colour nor the sign-in, and no folder was trusted. The login was in the
    trial's keychain, not in a file.
  - Afterwards the trial was signed out with Claude Code's own logout and
    its keychain and folder deleted; his keychain list, default keychain,
    Claude Code's entries and `~/.claude` were the same as before.
- **Seen while building, fixed on 2026-12-17:** saving a setting closed
  the page's own questions (Install…, Add Account, Rename, Remove) and lost
  the name typed in them; the sign-in was kept. Fixed after Juanjose's
  "修一下设置保存后 Agents 行里的问题被关掉": Welcome keeps the open
  question, the name typed and whether its action runs, and the action
  runs to its end on Welcome's own, not the page's, so a save keeps the
  question open with what was typed. Leaving the page or its device still
  closes it, unless its action runs, and so does turning its agent off;
  Escape is Cancel in all four (it was only in Remove). Screen test with a
  stand-in Claude Code: `agent_row_questions.rs`.
- **The check aid** has `welcome agents …` for the proof's pictures; it
  starts a sign-in or adds an account only in a test home and never presses
  Copy Link or Copy Code.
- The proof page, in light and dark, is
  `docs/design/ui/agents-page/built.html`.
