# The AI pane after KokonutUI

2026-12-18 · Design study. Nothing in Sandhill is built until Juanjose
answers. Drawn against `main` at `333594f8`.

Juanjose asked: "ai控件能否做成这个网站里的 https://kokonutui.com/docs/ai"
(can the AI controls be made like the ones on this site?). He then asked
"新的kokonutui控件是否会继承之前设计的AI面板" (will the KokonutUI-style
controls build on the AI pane designed before?). He also said
"希望外观尽量使用kokonutui，之前的UI不好看" (I want the look to follow
KokonutUI as far as possible; the old UI doesn't look good).

This plan answers those three. The questions are Q1466–Q1476. Pictures,
the questions page and KokonutUI's own pictures (with its licence) are in
`docs/design/ui/ai-pane-kokonut/`.

## 0. In short

- **Yes, it can.** KokonutUI's AI parts are free under the MIT licence.
  MIT sits with Sandhill's GPL-3.0, so the look may be copied in full:
  shapes, sizes, colours and spacing. Its code is React for web pages and
  can't run in Sandhill, so each part is redrawn in Sandhill's own
  toolkit (nsh) from KokonutUI's published values. KokonutUI's paid
  "Pro" set is a separate product that forbids use in open-source
  projects. Nothing is taken from Pro.
- **Yes, it builds on what he chose.** Every feature and behaviour of
  today's AI pane stays. Each option says, row by row, what stays exactly
  as it is, what only changes its look, and what would change a settled
  decision (section 3). Nothing is dropped quietly.
- **Recommended: option A, KokonutUI throughout.** This is the fullest
  KokonutUI look on today's features. It means:
  - a plain page behind the conversation
  - KokonutUI's message box (a tray with a raised card)
  - its cards, rings and soft shadows
  - its step list with a mark for each kind of step and a thread through
    the marks
  - ink (black in Light, white in Dark) for the one main button
  - two new parts: the agent's to-do list as a card, and the last lines
    of a failed command

  It changes seven look decisions settled before (Q1467–Q1473). Each is
  its own question, and the KokonutUI answer is recommended in each.
- What isn't taken is whatever loops, counts up or shimmers. Sandhill's
  rule is that nothing moves for ever (Q1292–Q1295): a turning spinner
  made the window draw 60 times a second. KokonutUI's still shapes are
  taken; its endless motions are not.

## 1. What was looked at

- **KokonutUI** (kokonut-labs/kokonutui on GitHub, commit `0a991d4f`):
  - the 43 parts on kokonutui.com/docs/ai
  - each part's demo, pictured in Light and Dark by a headless browser
    with its own temporary profile
  - the sources of the 21 parts that matter here, read for their exact
    sizes and colours (spacing, corner radii, rings, shadows, text sizes)
- **Sandhill as it is**: CLAUDE.md, `docs/decisions/agents.md`, `look.md`
  and `licences.md`, and the earlier plans for the AI pane:
  - `agents-v2-plan.md`
  - `ai-pane-studio-plan.md` (choice C, 2026-12-16)
  - `look-refresh-plan.md`
  - `agent-stop-edit-plan.md`
  - `ai-guide-plan.md`
  - `title-bar-usage-plan.md`
  - `rho-ideas-plan.md`
  - `static-running-mark-plan.md`

  The code read is `app/src/agents/`, and `crates/daemon/src/terminal/codex/`
  for what Codex sends.
- **A test app.** This was the real Sandhill code, a debug build of this
  checkout. It ran with its own temporary home, its own background program
  (sandhilld) and its own folder of checks (the check aid). Other details:
  - **The agents.** The Codex agent was the tests' stand-in
    (`app/tests/fixtures/fake-codex.py`, a scratch copy with two scripted
    turns). A `claude` that only prints a version stood first on its
    `PATH`. No real agent was started and nothing was signed in.
  - **The data.** The project was GEO's GSE52778: human airway smooth
    muscle cells, eight samples from four donors, untreated or treated
    with dexamethasone. It held `samples.csv`, `analysis.qmd`, `fit.R`
    and `shrink.R`.
  - **The conversation:**
    1. "How are the airway samples grouped?" The stand-in reads the sheet,
       searches the web, changes the design to `~ cell + dex` and answers.
    2. "Fit DESeq2 for dexamethasone and shrink the fold changes." It
       writes a four-item to-do list and fits. `shrink.R` then fails
       because apeglm isn't installed, and it asks to install it.

     The R error is R's own wording for a missing package. Nothing was
     run in R.
  - **The pictures.** The window was 1,650 × 1,380 points. The pictures
    are the check aid's `shot-views` (the app drawing its own views),
    cropped to the right column.

## 2. The licence: what may be borrowed

- **The free set is MIT.** The repository's `LICENSE` is the MIT licence,
  "Copyright (c) 2025 kokonutUI". The site's terms say the components are
  "free and open source under the MIT License" and that "once installed,
  they are your code".
  - MIT allows copying, changing and shipping, also inside a GPL program,
    as long as the copyright and permission notice travel with what was
    copied.
  - `docs/decisions/licences.md` asks that code from elsewhere be under a
    licence compatible with GPL-3.0. MIT is.
- **Kokonut UI Pro is not free.** It is a separate paid product
  (kokonutui.pro). Its terms forbid using the components "in open source
  projects without prior written permission", redistributing them, and
  making "derivative component libraries". So:
  - Sandhill takes nothing from Pro, not even its look.
  - Every part used here is from the free set on kokonutui.com/docs/ai.
  - The site also shows Pro stills; none were used.
- **What Sandhill would take.**
  - **Look.** Fully: layout, spacing, sizes, corner radii, rings, shadows,
    colours and wording ideas, written into nsh code. Concrete values
    copied from the MIT sources are credited:
    - a comment at the top of the new drawing code naming KokonutUI, its
      MIT licence and the commit
    - KokonutUI's notice added to the notices Sandhill.app ships
      (`notices/`)

    The Studio round took the same care with DesignMe's MIT parts.
  - **Code.** None. It is React, Tailwind and Motion for web pages.
    Sandhill draws with nsh in Rust, so nothing can be pasted.
  - **Icons.** KokonutUI uses Lucide, as Sandhill's controls already do.
    Nothing new is needed from it.
- **Pictures.** KokonutUI's own pictures in
  `docs/design/ui/ai-pane-kokonut/kokonutui/` keep its MIT licence beside
  them (`LICENSE`). They are used only for the comparison. The demos'
  made-up content (hotels, flights) is KokonutUI's.

## 3. Does it build on the AI pane he designed?

Yes. Every option starts from today's pane as built and keeps every
feature and behaviour. The table says what each option does to each thing
he chose:
- **stays** means exactly as it is
- **look** means its look changes and it works as before
- **Q…** means a settled decision changes, asked as its own question

| What he chose | Where it was settled | A | B | C |
|---|---|---|---|---|
| Stop, and Edit and Resend, Remove, Edit under a message | `agent-stop-edit-plan.md`, agents.md | look | look | stays |
| The Run card for a Guide step (Run, Don't Run, Show in Guide) | `ai-guide-plan.md` | look | look | stays |
| The project notes card (Add to Notes, Dismiss) | `rho-ideas-plan.md` | look | look | stays |
| The model and effort popup (one click picks a model and its level; dots per level; family colours) | agents.md, 2026-11-27 | look (Q1474 asks whether to keep it) | stays | stays |
| The usage ring in the title bar | `title-bar-usage-plan.md`, U1–U8 | stays | stays | stays |
| The context ring and its panel (Compact, Undo last exchange, Continue as new) | agents.md | look (the ring moves to the box's top line; Compact in ink, Q1469) | stays | stays |
| The message box: the @, # and / hint, the chips, +, mode, Console or Code File, the model pill, a round Send and Stop | look.md, agents.md, Studio C | Q1468 | stays | stays |
| The 16-point box, a field's half-point edge, the accent while typing | look.md, Studio C | Q1468 | stays | stays |
| The side columns are Finder's sidebar (glass) | look.md | Q1467 | stays | stays |
| Every card and popup on the one floating surface (white or #2C2C2C, hairline, 12-point corners, one shadow) | look.md, Q1298 | Q1470 | stays | stays |
| The accent (crane navy) for the one main button | look.md | Q1469 | stays | stays |
| Approval buttons: ordinary, all one size | agents.md, Q1300 | Q1471 | stays | stays |
| Finished steps keep a faint grey tick | agents.md, Q1383 | Q1472 | stays | stays |
| The half-point line left of a turn's steps | agents.md, Studio C | Q1473 | stays | stays |
| "Working for …", "Waiting for you · 7m 05s", "Worked for 1m 56s"; steps fold when the turn ends | agents.md, Q1299 | look (the turn's kinds as small circles before the words) | look | stays |
| A failed turn: a plain sentence, Details, Try again on the latest turn only | agents.md, Q1301 | look | look | stays |
| The still running mark, the one clock ticking once a second, nothing loops | look.md, Q1292–Q1295 | stays | stays | stays |
| The 20-point sides of the conversation and box | agents.md, Q1382, Q1385 | stays | stays | stays |
| Copy, Send to Message Box and the time under a reply; the next-step chips that add to the box and send nothing | agents.md | look | look | stays |
| A turn's changed files and plots in one card with Review | agents.md | look (Review in ink, Q1469) | stays | stays |
| The system font, and General's text sizes | look.md | stays | stays | stays |
| Notifications, History, accounts, trust, modes, the agents' own settings | agents.md | stays | stays | stays |

New in every option: the agent's to-do list as a card (Q1475), and the
last lines of a failed command under its line (Q1476).

## 4. KokonutUI's AI parts beside Sandhill's

Each row names KokonutUI's part, what Sandhill has today and where it is
drawn (`app/src/agents/view.rs` unless named), and what option A takes.

| KokonutUI | Sandhill today | A takes |
|---|---|---|
| Chat: the user's bubble (zinc-100, 18-point corners, the lower right 6), the reply on the page at 15/28, Copy and the rest as small round icon buttons | `message` (1049): grey 8% bubble, 12-point corners; `reply_text` (1983) at line spacing 1.5 | The bubble's shape and colour; replies at line spacing 1.85 (the text size stays General's) |
| Composer and Chat's box: a tray (the page darkened 3.5%, 22-point corners, 4 inside) around a white card (18-point corners, a ring at 6–8%, a long soft shadow); attached items and the token count on the tray's top line; ghost buttons; an ink Send | `message_box` (2304), `composer_box` (2324), `composer_actions` (2899), `send_button` (3171), `pills` (2833) | All of it (Q1468, Q1469); the @, # and / hint and the context ring move to the tray's top line; Send stays a circle (Chat's own), filled with ink |
| Reasoning: a thread through the marks, a 7-point dot for a thought, Search and File icons for steps, the verb dark and its object light, grey once done | `work` (1515), `story_line` (1673): a faint tick for every finished step, the half-point rail at the left | The kinds' grey icons (Q1472), the thread (Q1473), the verb and object, times at the right |
| Tool calls: "Used 3 tools 3.6s" after small overlapping tinted circles, one per kind | `work`'s header: "Worked for 1.6s" | The circles before Sandhill's own words |
| To-dos: a card with a progress ring, "1 of 4", a dashed circle for a waiting item, a half-filled circle for the one in hand on a tinted row, a filled disc with a check and a struck-through line for a done one | Only lines, "Updated the to-do list"; the list itself only in the step's details (`chat/step_details.rs` 451) | The card (Q1475) at the top of the turn's work; the half-filled circle is Sandhill's own still running mark in the busy colour |
| Terminal and Stack trace: the command's last lines on a dark panel, line numbers, "exit 0 · 6.9s", Show all | Only "Ran Rscript shrink.R 1.3s" with a red ✕; the output in the step's details | The last three lines under the failed step, with Show all (Q1476) |
| Tool approval: a card with the kind's icon and title, the command in a field after a faint `$`, the reason, Deny as words and Allow in ink | `ask_card` (2055): the floating surface, Allow once, For this chat, For this project and Deny, all one size | The card and field; Allow once in ink, the rest as words (Q1471) |
| Model selector: a popup of models with a line each and a check, Effort as Low/Medium/High/Max below | `picker/view.rs` (`popup`, 162): tabs per agent, levels across the top, a well of dots per model, one click picks both | KokonutUI's popup surface around today's picker (Q1474) |
| Context meter: a coloured bar, rows with dots, Compact now in ink | `context_panel.rs` (`panel`, 195), Compact in the accent | The popup surface, Compact in ink |
| Diff review: "3 files changed +12 −3", Accept all in ink | `made_card` (1315), Review as a plain button | The card's ring and shadow, Review in ink |
| Suggestions: white pills with a ring | `suggestion_chip` (3532): grey capsules | The ring pills |
| Chat's "Jump to latest" pill: white, a ring, a soft shadow | `latest` (478): the floating surface | The pill |
| Plan: a numbered rail that fills, a segmented bar | Claude Code's plan question (`ask_card`, "Yes, carry it out") | Its card as the approval's (Q1470); the segmented bar isn't taken, because Sandhill's plan has no steps to count |

## 5. What Sandhill already has

These parts of KokonutUI are already in Sandhill, built after Juanjose's
own choices, so only their look is in question:
- **Context Meter:** the ring and its panel.
- **Checkpoint and Branches:** Edit and Resend, Remove, and Edit under any
  message, with the files put back. No copy is kept (E3 A), so KokonutUI's
  branch switcher has nothing to switch between.
- **Suggestions:** the next-step chips.
- **Memory:** the project notes.
- **Diff Review:** the turn's card, Review, and Keep and Undo under a
  changed cell.
- **Model Selector:** the settled popup.
- **Tool Calls and Loading:** "Working for …" and "Worked for …" with
  their fold.
- **Chat's Jump to latest:** Latest.

## 6. What isn't borrowed, and why

- **Anything that moves for ever.** This includes:
  - the shimmering "Thinking" and step text
  - the turning orb, spark and comet around a live step
  - the spinning arc
  - the pulsing dots
  - the running segment's sweep
  - the 100 and 200 ms tickers

  Sandhill's rule since 2026-12-13 is that nothing loops (Q1292–Q1295).
  While a spinner turned, the window drew 60 times a second, and Sandhill
  used 7–10% of a core where it now uses about 1%. KokonutUI's still
  shapes stand in: its running to-do mark without the turning is a
  half-filled circle, which is Sandhill's running mark already.
- **Numbers that roll or count up** (the to-do count). Numbers don't
  count up (look.md).
- **Words that fade in one by one with a blur.** The reply arrives as the
  agent writes it, as today.
- **Press and hold to deny, and buttons that shrink when pressed.**
  Nothing shrinks when pressed (look.md, Q963), and a held press hides
  what will happen.
- **Thumbs up and down.** There is no one to send them to.
- **Retry under every reply.** Try again stays on a failed latest turn
  only (Q1301).
- **Branches with arrows between versions.** Sandhill keeps no copy of a
  taken-out turn (E3 A).
- **Parts for shops and posts** (Checkout, Order status, Schedule, Send,
  Post, Handoff, Connect, image generation), **Voice**, **Agent lanes**,
  **Inline edit**, **Autocomplete**, **Token alternatives**, **Redact**,
  **Code run**, **Test results** and **Upload**. None has a use in an
  analysis IDE today.
- **Anything from Pro** (section 2).

## 7. The options

All three keep every feature and behaviour (section 3). Pictures are
`now-*`, `a-*`, `b-*` and `c-*`, each in Light and Dark.

### A. KokonutUI throughout (recommended)

What changes:
- **The page.** The conversation sits on a plain page, white in Light and
  near-black (#0A0A0A) in Dark, as KokonutUI's parts do. The pane's tabs
  above keep the column's colour.
- **Your message** is KokonutUI's bubble.
- **Replies** get its airier lines.
- **The turn's line.** The kinds of work it did (read, ran, searched,
  edited) show as small tinted circles before "Worked for 1.6s".
- **Steps.** Each has its kind's grey mark, a thread through the marks,
  the verb dark and its object light, and the time at the right. A thought
  is a small dot with its words in grey.
- **The to-do list** is a card at the top of the turn's work: KokonutUI's
  tray and card. The item in hand is tinted in the busy colour with the
  still running mark.
- **A failed command** shows its last three lines on a dark panel, with
  "failed · 1.3s" and Show all.
- **The approval card** is KokonutUI's: a green terminal mark, the
  sentence, the reason, the command after a faint `$`. "For this chat"
  and "Deny" are words, and "Allow once" is the ink button.
- **The message box** is KokonutUI's tray and raised card. The hint and
  "46% of context" sit on the tray's top line. The pills are ghost buttons
  (words only until pointed at), and Send is an ink circle.
- **Popups** (the model popup, the context panel, the mode menu, the @
  list) take KokonutUI's surface: 16-point corners, an edge at 10% and its
  shadow. The main button inside is ink.
- **The changed-files card** takes the ring and shadow, with Review in
  ink.
- **Suggestions** are ring pills. **Latest** is KokonutUI's pill.

What stays exactly: everything in section 3 marked "stays". This includes
the words, the sizes General sets, the 20-point sides, the running mark,
the one clock, and the usage ring.

Settled decisions it changes: Q1467–Q1473 (section 8). The model popup's
layout is kept unless Q1474 says otherwise.

Risks:
- **The page.** On a white page the right column no longer matches the
  left one (Finder's sidebar), and Glass no longer shows through the
  conversation. In Dark, the page is darker than the editor (#1E1E1E).
- **Ink.** The main button differs from the rest of Sandhill (the Guide,
  Welcome, dialogs), where it stays the crane navy.
- **Size.** It is the biggest of the three. It touches most of the
  pane's drawing code (`view.rs`, the model popup and the context panel),
  adds a module for the shared surfaces and the two new parts, and needs
  screen tests for each part in Light and Dark.

### B. KokonutUI where nothing settled changes

What changes is what A changes where no settled decision says otherwise:
- your bubble, the airier replies and the turn's circles
- the steps' verb and object, and times at the right
- the to-do card and the failed run's panel, on the floating surface
- the approval card's inside (the mark, the field with `$`) with today's
  buttons
- the ring pills

What stays: everything else. That means:
- the column's sidebar colour
- the floating surface for cards
- Studio C's box
- the accent Send
- the faint ticks and the rail
- buttons all one size

Settled decisions it changes: none.

Risk: half and half. KokonutUI's insides sit on Sandhill's surfaces, so
the result is calmer than today but not KokonutUI's look. That is what he
asked for.

### C. The new pieces only

What changes: the to-do list as a plain card in today's look, and the
failed command's last three lines in today's code block, with "Failed
after 1.3s · the last 3 of 6 lines". Everything else is today's.

Settled decisions it changes: none.

Risk: it doesn't answer "之前的UI不好看".

### Recommendation

A, because he asked for KokonutUI's look as far as possible, and every
feature he chose comes through it unchanged. If the plain page (Q1467) is
the one change he doesn't want, A still works on the sidebar colour:
B's pictures show KokonutUI's cards on it.

## 8. The settled decisions A changes (one question each)

Each question's KokonutUI answer is recommended, as he asked.

- **Q1467 The page behind the conversation.** Today it is Finder's
  sidebar, glass (look.md, 2026-11-29). KokonutUI draws on a plain page:
  white, near-black in Dark. Its trays (3.5% darker) and rings (6–8%) are
  made for that. Recommended: the plain page. The pane's tabs above keep
  the column.
- **Q1468 The message box.** Today it is Studio C's (2026-12-16): one box
  with 16-point corners, a field's half-point edge and the accent while
  typing. KokonutUI's is a tray (22-point corners) around a raised white
  card (18) with a ring and a long soft shadow. The hint and how full the
  context is sit on the tray's top line, and the pills are ghost buttons.
  Recommended: KokonutUI's. The other choice inside KokonutUI is the
  Composer's labelled "Send ↵". It would end Send being a circle
  (look.md), so the circle (Chat's own) is recommended.
- **Q1469 The main button in ink.** Today the accent is "for the one main
  button, focus and links" (look.md). KokonutUI's main buttons are ink:
  Send, Allow, Accept all, Compact now. Recommended: ink in the AI pane
  (Send, Allow once, Run on the Run card, Compact, Review). Focus and
  links keep the accent, and so does the rest of Sandhill.
- **Q1470 Cards and popups in the AI pane.** Today every card and popup is
  on the one floating surface (look.md; the conversation's cards since
  Q1298). KokonutUI's cards are a tray around a card (18 and 12-point
  corners, a ring, a long soft shadow), and its popups have 16-point
  corners, an edge at 10% and a shadow. Recommended: KokonutUI's, in the
  AI pane only. Menus elsewhere stay as they are.
- **Q1471 The approval card's buttons.** Today they are ordinary buttons,
  all one size (Q1300). KokonutUI has one ink button (Allow) and the
  others as words. Recommended: "Allow once" in ink at the right, "Deny"
  beside it as words, "For this chat" and "For this project" as words at
  the left. Each is still one click, and the choices are the same.
- **Q1472 A finished step's mark.** Today it is a faint grey tick (Q1383,
  because a turn has a dozen steps and the red failure must stand out).
  KokonutUI marks each kind (a file for a read, a terminal for a run, a
  globe for the web, a pencil for an edit, a dot for a thought), grey once
  done. Recommended: the kinds' marks. They are as faint as the tick, and
  the red ✕ still stands out.
- **Q1473 The line beside the steps.** Today Studio C has a half-point
  line to the left of a turn's steps. KokonutUI runs a thread through the
  marks, fading downward. Recommended: KokonutUI's thread.

## 9. The new pieces (one question each)

- **Q1475 The to-do list as a card.**
  - Claude Code's TodoWrite and Codex's `turn/plan/updated` already reach
    Sandhill as a list. Today it shows only as "Updated the to-do list"
    lines, and the list is in those steps' details.
  - The card shows the latest list at the top of the turn's work, changed
    in place as the agent updates it, and folds with the steps when the
    turn ends. Those lines go, since the card says it.
  - A's card is KokonutUI's (the progress ring, "1 of 4", a dashed circle,
    the running mark on a tinted row, the ink disc, struck-through words).
  - Unlike KokonutUI's demo, done items stay in the agent's order: a
    "Done" fold would hide them.
  - Recommended: yes, in the option's look.
- **Q1476 A failed command's last lines.**
  - Under a failed command's line, its last three lines and Show all,
    which opens the step's details as a click on the line does today.
  - A's is KokonutUI's dark panel with line numbers and "failed · 1.3s".
    C's is today's code block.
  - KokonutUI shows "exit 1". Sandhill doesn't know the exit code today:
    the background program keeps a failed command's output and drops its
    code when there is output (`crates/daemon/src/terminal/codex/items.rs`,
    the `commandExecution` arm). Keeping it is a small change in the
    background program, listed under building.
  - Recommended: yes.

## 10. The model popup (Q1474)

KokonutUI's model selector is a list of models, each with a line, and
Effort as Low, Medium, High and Max below. That takes two clicks to pick
a model and a level. Sandhill's settled popup (2026-11-27) picks both in
one click, with a dot for each level and the family's colour.
- Recommended: keep today's picker inside KokonutUI's popup surface
  (`a-models-*`).
- The other choice is KokonutUI's list and Effort row. That changes how
  it works, and he asked to keep the pickers.

## 11. Not in this round

- **A Sources pill** ("2 sources" under a reply, KokonutUI's Sources).
  Sandhill knows the pages an agent read:
  - Claude Code's WebFetch gives the page's address.
  - Codex's web step keeps its action in its output, a search's words or
    the page it opened (`items.rs`, `webSearch`). Sandhill words the step
    from the search's words only.

  Neither agent gives a search's results, and no turn here opened a page
  to draw. It is worth asking once the look is settled.
- **A message queue** (KokonutUI's Message Queue). Today, sending while
  the agent works is refused ("Wait for the agent or answer its question
  above."). A queue would send each message when the turn ends. That
  changes behaviour and needs a trial with the real Claude Code and Codex
  first, so it is for its own plan if he wants it.

## 12. How the drawings were made

- **`now-*` is the real app.** Today's pane comes from a clean debug build
  of `333594f8`, with no change.
- **`a-*`, `b-*` and `c-*` come from temporary code.** It was added to the
  same build for the pictures and switched on one launch at a time
  (`SANDHILL_KK=a|b|c`), as the Rho round did. It was then taken out
  again, and none of it is committed. It was about 500 changed lines in
  `app/src/agents/view.rs`, `look.rs` (the main button's colour) and
  `mod.rs`, and a new `kk.rs` of about 600 lines.
  - It drew only what was needed for the pictures.
  - The model popup's and context panel's insides are today's, inside
    KokonutUI's surface.
  - Light and Dark used the same code.
- **Made up for the pictures:**
  - the stand-in's words, its to-do list and its search
  - "airway" as the project's name
- **Real behaviour, from the stand-in:** the R error comes in the
  command's output, and the approval asks to install apeglm.
- **Not exactly KokonutUI's:**
  - **Colours.** KokonutUI gives each demo its own accent (violet, indigo,
    teal, orange, sky). The drawings use one set: Sandhill's busy colour
    for what works now (close to KokonutUI's teal), ink for done to-dos,
    and KokonutUI's tints for the kinds' circles.
  - **Rings.** KokonutUI's rings are drawn as a one-point shadow outside
    the edge, as in its CSS.
  - **Hex values.** Tailwind 4 defines its colours in oklch; the drawings
    use the nearest hex.
- **KokonutUI's pictures** (`kokonutui/*`) are its own demos, pictured in
  Light and Dark from kokonutui.com.

## 13. How it would be built (if A)

In order, each its own commit, with screen tests in Light and Dark on the
stand-in agents:

1. **The surfaces.** One module (`app/src/agents/surfaces.rs`) holding
   the tray, the card, the ring, the popup, the ink and ghost buttons and
   the bubble. Its values are named in `look.rs`, with KokonutUI's credit
   and the notice in `notices/`.
2. **The conversation.** The bubble, replies, the turn's circles, the
   steps (kind marks, thread, verb and object, times), Latest and the
   suggestion pills.
3. **The cards.** Approval, question, the plan question, the Run card,
   the notes card, the changed-files card, the error note and Claude's
   folder trust. Same choices, new look.
4. **The message box.** The tray, the top line, ghost pills and the ink
   Send. The editor, the keys, the drag to resize, the chips and the
   popups' places stay.
5. **The popups.** The model popup, the context panel, the mode menu and
   the @ and # list.
6. **The to-do card** (Q1475), from the TodoWrite steps already in each
   turn.
7. **The failed run's lines** (Q1476), with the exit code kept by the
   background program for Codex. Claude Code's Bash result is to be
   checked for its code too.
8. **The decisions.** Update `docs/decisions/look.md` and `agents.md` with
   his answers and the date.

Checks:
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test` in `app/`
- the existing AI pane tests, which use test ids that stay the same
- a proof page with the built pane beside these drawings

## 14. What was not checked

- **The real agents.** Nothing ran with the real Claude Code or Codex, so
  their real to-do lists, long outputs and approvals weren't seen in the
  new look. The stand-in sends what Codex sends.
- **Glass on.** The pictures have Glass off. With Glass on, A's plain page
  would hide the glass in the conversation; B and C would look as today.
- **General's larger and smaller text sizes.**
- **The narrow pane** (a laptop's opening sizes).
- **Reduce Motion, Increase Contrast and VoiceOver.**
- **The question card, the plan question, the Run card, the notes card,
  the error note, the folder-trust card and the new conversation page.**
  These weren't drawn. They would take the same surfaces.
- **How fast it draws.** The new shadows and the gradient in the to-do
  row weren't measured. Nothing loops, so the window still draws only
  when something changes.
- **KokonutUI's site, only partly.** It was pictured from the public demo
  pages. The Pro pages were read for their terms only.

## 15. The questions

| Tag | Question | Recommended |
|---|---|---|
| Q1466 | Which direction: A, B, C or none | A |
| Q1467 | The page behind the conversation | KokonutUI's plain page |
| Q1468 | The message box | KokonutUI's tray and card, Send a circle |
| Q1469 | The main button's colour in the AI pane | Ink |
| Q1470 | Cards and popups in the AI pane | KokonutUI's |
| Q1471 | The approval card's buttons | Allow once in ink, the rest as words |
| Q1472 | A finished step's mark | Each kind's grey mark |
| Q1473 | The line beside the steps | KokonutUI's thread through the marks |
| Q1474 | The model popup | Today's picker in KokonutUI's surface |
| Q1475 | The to-do list as a card | Yes |
| Q1476 | A failed command's last lines | Yes |
