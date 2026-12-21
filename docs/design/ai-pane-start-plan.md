# The AI pane's new conversation page, redesigned, and a layout capsule

Status: **approved and built** (Q1538–Q1544, every recommendation, answered
and built on 2026-12-21; section 20). Two things he asked for on the same
day, on one page: the new conversation page (part one, sections
1–10, Q1538–Q1541) and a Guided | Full capsule in the title bar with the
AI pane following the layout (part two, sections 11–19, Q1542–Q1544).

Part one was written on 2026-12-21 after
Juanjose's "AI面板消息输入框上面的内容放到中间的内容下面，最好重新设计一下，
现在的按钮start with下面的按钮太长，project notes下面的文本宽度太长。整体看起来很乱"
(move what sits over the message box to under the middle; better, redesign
it: the buttons under Start with are too long, the text under Project notes
is too wide, and the whole looks messy), with a picture of a new
conversation beside a Bulk RNA-seq analysis, in Dark, with Codex. No app code
has changed, and nothing in `docs/decisions/` has.

Pictures, light and dark, as drawn by a trial build: `docs/design/ui/ai-pane-start/`
(`now-*`, `a-*`, `b-*`, `c-*`: each as `-main` (a lot, wide, Light, size 12),
`-narrow-light`/`-dark` (a lot at 12 and 18, then little at 12 and 18, at the
narrowest pane) and `-wide-light`/`-dark` (a lot over little, 12 beside 18, at
880 points); `all-narrow.jpg` the four side by side; `fix-*` today with only
the overflow fixed; `longname.jpg`; `c-open.jpg`; `notice-*`, `notes-*` and
`continue-*` the choices of Q1539–Q1541; for part two, `cap-now.jpg`,
`cap-a.jpg`, `cap-b.jpg`, `cap-c.jpg`, `cap-glass.jpg`, `window-full.jpg`
and `ai-modes.jpg`).
The page with the pictures and the questions, in Chinese:
`docs/design/ui/ai-pane-start/index.html`.

## 1. How the page was looked at

- A test app with its own temporary home and its own background program,
  on This Mac, built from main 8cfda26f (nsh 0.10.0), with the tests'
  Codex stand-in signed in and no real agent on the path. R 4.6.2 as the
  kernel, its libraries only read.
- Human data only, GEO's GSE52778 (airway smooth muscle cells): its eight
  untreated and dexamethasone samples from four donors, as a count table
  (39,376 genes) and a sample sheet.
- Two projects, for the two amounts of content:
  - **Little**: a plain folder with `analysis.qmd` open. The page then has
    one Start with row and nothing else.
  - **A lot**: a Bulk RNA-seq Guide on that table, made through Start an
    Analysis, on Your samples; project notes with two sections, four open
    items and one section out of date (`steps.R` changed), as Add to Notes
    writes them; and one earlier conversation, its first message sent to the
    stand-in. The page then has Start with (Summarise gene_counts, Explain
    Guide · Your samples), Project notes, Continue, the notice of what is
    sent to OpenAI, and Continue Without AI. This is the shape of his
    picture.
- Each state at text size 12 and 18 (General), in Light and Dark, with the
  right column at its narrowest (240 points) and wide (880 points, about
  his picture's 892), in a 1,650 × 962-point window. Reduce Motion was on,
  so nothing was caught mid-animation.
- The options were drawn by an uncommitted trial build that switches
  between today's page, today's page with only the overflow fixed, and
  options A, B and C. It is not in the project.
- The window was behind other windows' focus, so its colours are those of a
  window not in front (no glass, a flat grey right column). The keyboard
  was never taken.

## 2. What makes today's page messy

Code locations are in main 8cfda26f.

1. **A big empty gap, then a crowd over the box.** The agent's mark, name,
   model and sessions are a column that takes all the spare height
   (`app/src/agents/view.rs:1030–1034`, `flex_1` with `justify_center`), so
   Start with, the notes, Continue and the notice are pushed down against the
   message box (`view.rs:1083–1116`). His picture: a third of the pane empty,
   then everything in one block over the box.
2. **Buttons as wide as the pane.** Each Start with row is a grey bar the
   whole width of the pane (`view.rs:926–934`), however short its words. At
   880 points, "Summarise gene_counts" is a 840-point bar.
3. **Text as wide as the pane.** Nothing limits how wide a line may be. At
   880 points an open item is one line of about 150 letters, and the notice
   two lines of about 140.
4. **The open items run out of the pane (a fault).** Each item under Still
   open is a row holding one text (`app/src/agents/notes.rs:381–397`). nsh
   lays out as React Native does: every item keeps its width unless told it
   may shrink (`flex_shrink` is 0 by default, nsh-core 0.10.0
   `src/style.rs:2194`). The text is never told so, so it keeps the width of
   its words on one line, and the row's `flex_wrap` can only move whole
   items to a new line, never break the words. A sentence longer than the
   pane runs past its edge and is cut by the pane. The out-of-date line just
   above wraps properly because its text has `flex_1()` (`notes.rs:372`).
   The line "2 sections · Codex added the latest on Dec 19" has the same
   fault (`notes.rs:362`); it shows at the narrowest pane ("…the latest on
   D"). Checked in the trial: with only `.flex_shrink(1.0).min_w(px(0.0))`
   on the item's text, the items wrap inside the pane (pictures
   `fix-narrow.jpg`, `fix-wide.jpg`).
   A long file name in Start with runs out the same way: the name is a chip
   that never shrinks (`view.rs:938`, made at `view.rs:4110`), so at the
   narrowest pane "Look over dexamethasone_response_by_donor_with_cell_line_as_batch.qmd
   for problems" is cut at the pane's edge (picture `longname.jpg`).
5. **Today's page doesn't scroll (a fault).** The page is not in a scroll
   view (`view.rs:969–1116`). When its content is taller than the pane
   (narrow, or at text size 18, with notes), the mark slides up under the
   "New conversation" header and the notice slides down under the message
   box, overlapping both (pictures `now-narrow-light.jpg` and
   `now-narrow-dark.jpg`, the second and third columns: size 18). Fixing
   only fault 4 makes this worse, since wrapped items are taller.
6. **Each part is laid out its own way.** Start with's rows are grey bars
   with an @ chip; the notes are a heading with a button at the far right,
   a list of small lines indented 12 points, a "Still open" label and grey
   bars again; Continue is plain rows; the notice is a paragraph with a
   plain button under it: many kinds of line in one block, their words
   starting at different distances from the edge.
7. **Three headings in the same weight as the text under them** (Start
   with, Project notes, Continue are the small size, semibold, in the text
   colour), so nothing groups them.

## 3. What every option does

Asked together as Q1538 (whichever option he picks):

- **One group, under the agent.** Start with, the notes, Continue and the
  notice move from over the message box to under the agent's mark, model
  and sessions, as one group. The two are centred together in the pane, so
  the gap goes and the space over the box is empty. This changes
  `agents.md`'s "then over the message box 'Start with'"; it is what he asked
  for.
- **A width for the group.** The group is at most 30 times the interface
  text size wide: 360 points at size 12, 420 at 14, 540 at 18, so a line of
  small text keeps about 60 to 70 letters. In a narrow pane it is the
  pane's width less its sides. It would be a named value in `look.rs`
  (`look::ai_start_measure()`), as the reading width is.
- **The page scrolls when it is taller than the pane**, and starts at its
  top, so nothing slides under the header or the box (fault 5). When it
  fits, it is centred.
- **No text runs out of the pane** (fault 4): every line in the group
  wraps or ends with "…".
- **Continue Without AI as words**, KokonutUI's ghost button, as the
  approval card's choices other than Allow once are (Q1471). Today it is
  Sandhill's plain labelled button, a white KokonutUI pill (`view.rs:1200`;
  `look.md`, labelled buttons, Q1491, Q1492). What it does stays: it hides
  the right column (`agents.md`, question 847, with question 822).
- The headings are the small size, semibold, in the muted colour, so they
  stand apart from what they head.

## 4. The options

### A. One group of cards (recommended)

- **Start with**: each row a white pill as wide as its words (KokonutUI's
  white pill, as Latest is), its icon (the file's, a table, the Guide's),
  the verb, then the name in the muted colour: "Summarise gene_counts".
  Pills sit side by side and wrap; in a narrow pane a pill's words wrap to
  a second line rather than being cut. A press does what it does today.
- **Project notes**: one raised card (the step details' card). Its top line
  "Project notes" with Open at the right, then "2 sections · Codex added the
  latest on Dec 19", then the out-of-date line with its warning mark, then
  the open items, each with a small ring and at most two lines ending in
  "…", at most two items, then "2 more in the notes". "Still open" is not
  written: the rings say it. A press on an item does what it does today.
- **Continue**: the three latest conversations, one line each (mark, name,
  time), under its heading.
- **The notice** last: a small lock, its words in the muted colour, and
  Continue Without AI under it.

### B. Sections with a list in each

- Each part a heading, then a box of rows with hairlines between them, as
  the Mac's grouped lists (System Settings) are; Open sits at the right of
  the notes' heading.
- **Start with**: rows with the icon, the words and an arrow at the right.
- **Project notes**: a row with "2 sections · …", the out-of-date row, two
  open items of at most two lines each, and "2 more in the notes".
- **Continue**: the three latest conversations as rows.
- **The notice** under the last box, as a list's footnote, with Continue
  Without AI.

### C. Fewer things

- **Start with** as A's pills, centred, with no heading.
- **Continue**: only the latest conversation, on one line ("Continue
  [mark] I want to compare whether… 01:58"). The others are in History.
- **Project notes** folded into one line, "Project notes · 4 still open ·
  1 may be out of date ›"; a press opens A's card under it.
- **The notice** folded into one line, "What is sent to OpenAI (Codex) ›";
  a press opens its words and Continue Without AI.

## 5. Settled decisions each option changes

| Settled (where) | A | B | C |
|---|---|---|---|
| Start with "over the message box" (`agents.md`, new conversation, 2026-11-14) | moves under the agent (Q1538) | same | same |
| Start with's rows ("Pressing a row fills the box") | pills; a press the same | rows; the same | pills; the same |
| The notice "Before the first message, the composer names…" (`agents.md`, Q1319, Q1439) | shown, at the group's end (Q1539) | shown, under the last box (Q1539) | folded behind a line naming the provider (Q1539) |
| Continue Without AI, a plain labelled button, a white pill (`look.md`, labelled buttons, Q1491, Q1492) | words (ghost) | words | words, inside the folded notice |
| Notes: "Still open with each open item as a row like Start with's", at most three (`agents.md`, Q1439; `rho-ideas-plan.md`) | a card; two items of two lines (Q1540) | rows in a box; two items of two lines (Q1540) | folded; opened, as A (Q1540) |
| "Continue shows the three latest conversations" (`agents.md`) | kept | kept | only the latest (Q1541) |

In every option a long name in Start with ends in "…" instead (picture
`longname.jpg`: today, A, B).

What stays in every option: what each row says and what a press does; the
Guide's rows (Q1318, Q1344: the whole of Start with hidden when no row
applies); the notes' Open, the out-of-date line (Q1440) and "N more in the
notes"; the notice's words; the message box, its chips and hints.

## 6. Recommendation: A

- It does what he asked: everything under the agent, short buttons, narrow
  text, one tidy group, and the space over the box empty.
- It is KokonutUI's look (white pills, a raised card, ghost words), which he
  chose for the whole AI pane (Q1466–Q1479) and the rest of the app
  (Q1490–Q1509).
- Nothing he chose to see is hidden: the notes' open items, the out-of-date
  line and the notice stay on the page (Q1319, Q1439, Q1440). C hides them
  behind a press, and the notice says what leaves his Mac, so it should be
  seen before the first message, not looked for.
- It changes the fewest settled decisions after the move he asked for.
- B is as tidy, but a box with hairlines and an arrow on every row is
  heavier than the AI pane's other parts, and its rows are as wide as the
  group even for two words.

## 7. Questions (asked on the page)

- **Q1538.** Which option: A (recommended), B or C.
- **Q1539.** The notice of what is sent to OpenAI or Anthropic: A, always
  shown at the end of the group, with Continue Without AI under it
  (recommended); B, left over the message box as today; C, folded into one
  line naming the provider, opened by a press.
- **Q1540.** The notes' open items on the page: A, at most two, each at
  most two lines with "…" (recommended); B, at most three (as today), each
  at most two lines; C, at most three, one line each.
- **Q1541.** Continue: A, the three latest conversations, as settled
  (recommended); B, only the latest, the rest in History (option C's).

## 8. What would be built, once answered

- `app/src/agents/view.rs` `start()`: the page in a scroll view, the agent
  and the group centred together when they fit; the group at
  `look::ai_start_measure()`; Start with, the notes, Continue and the notice
  as the chosen option draws them.
- `app/src/agents/notes.rs` `block()`: the notes as the chosen option draws
  them; every line wraps or ends with "…".
- `look.rs`: `ai_start_measure()`.
- Screen tests: no line of the page wider than the pane at the narrowest
  pane and text size 18; the page scrolls and nothing overlaps the header
  or the box; each press does what it did.
- `docs/decisions/agents.md`: the changed sentences, with the answers.

## 9. Seen while looking, not changed

- **The title bar's tabs can loop for ever (a fault, in main 8cfda26f).**
  At text size 18 in a 1,650 × 962-point window, with the plain project in
  front (a document tab, a second project open beside it) and the right
  column dragged to 880 points, the title bar's tabs are built again on
  every frame: the app used about 150% of a core and its memory grew by
  about 30 MB a second (13.4 GB after ten minutes in the first run, when it
  was stopped). The profile shows
  `window::document_tabs` and `title_tabs::folded_tab` rebuilt each frame,
  as if the tabs fold and unfold in turn. Reproduced on a clean build of
  main. The pictures here were taken with the left column hidden at 880
  points, which leaves the tabs room.
- **The Guide chip can run out of the message box.** At the narrowest pane
  and text size 18, "Guide · Your samples ×" in the message box runs past
  the box's right edge.
- **Today's sections line is cut** at the narrowest pane (fault 4, above).

## 10. What was not checked

- **Glass and a window in front.** The pictures are of a window not in
  front; with Glass on and the window in front, the right column shows the
  blurred desktop under the group, as in his picture.
- **A real agent.** The stand-in has the same page as Codex; Claude Code's
  page differs only in its name, mark and provider in the notice.
- **Text sizes other than 12 and 18**, Increase Contrast and VoiceOver.
- **How it moves.** Nothing new animates.

# Part two: a Guided | Full capsule, and the AI pane in the full layout

## 11. What he asked

Juanjose, 2026-12-21: "右边栏顶部工具栏添加一个布局切换胶囊，向导模式和完整模式。
放在额度显示的左边。从向导模式切换到完整模式时，AI面板页做出相应改变。比如，完整
模式时，不自动加图中的GUIDE" (add a layout capsule to the toolbar over the right
column, Guided and Full, to the left of the usage; when switching from Guided
to Full the AI pane changes to match, for example in Full the Guide chip in
the picture is not added by itself). His picture: the message box of a guided
analysis holding "Guide · Quality check", which nobody added by hand.

## 12. How it works today

- **Two layouts, only where there is a Guide.** Guided analyses and explored
  tables (anything with a Guide session) have a guided and a full layout;
  in any other project `use_guided_layout` returns at once
  (`app/src/guide/layout.rs:309`). Guided hides the left column (Variables
  ready), folds the Console to its title row and opens the right column on
  the AI (`Panes::guided`, `layout.rs:96–113`); Full opens every pane
  (`Panes::full`, `layout.rs:115–125`). The Guide tab stays in both. They are
  switched by the View menu's Guided Layout and Full Layout
  (`app/src/menus.rs:183–184`, "an ordinary project ignores them") and the
  ☰ menu's "Guided layout" row with its check (`app/src/guide/mod.rs:317`).
  The choice is this Mac's, per project (`window.md`).
- **The title bar over the right column** holds the AI usage at the start of
  its part, in line with the conversation's text, then the Console's and the
  right column's buttons, then search and ☰, all plain, no capsule
  (`app/src/window.rs:156–215`, `app/src/agents/title_usage.rs`).
- **The AI pane doesn't look at the layout.** In a guided analysis, while an
  agent is signed in:
  1. The message box shows the Guide chip for the step open in the Guide
     (`GuideChip::Follow`, `app/src/agents/mod.rs:149–162`). It is worked
     out each time from the open step (`guide_chip_of`, `mod.rs:930–939`;
     `app/src/quick/guided/ai.rs:195`), never stored in the draft; its ×
     takes it off one message.
  2. Start with has a row for the open step and its warning
     (`guide_starters`, `app/src/agents/view.rs:865`), which fills the box
     with the same chip.
  3. Ask AI on a step, a figure or a warning in the Guide puts a chip naming
     what was pressed and a question in the box (`ask_guide`, `mod.rs:954`;
     `GuideChip::About`).
  4. The agent has `guide_state` and `guide_suggest`, is told about the
     Guide, and asks to run a step on Sandhill's Run card (`agents.md`, "The
     AI and the Guide").
  5. Its suggestions and Run requests show as cards in the Guide.
  6. Before the first message the notice says "what the AI reads of this
     analysis (its choices, results, tables and figures)" is sent, with
     Continue Without AI.
- Explored tables have no Guide chip (it needs an analysis); their tables
  start as @ chips. Nothing in this part changes them.

## 13. The capsule (Q1542)

What every option does:

- Two parts, Guided and Full, in the tab track with the raised plate that
  slides to the picked one: the Console's tabs' look (`look.md`, tabs and
  capsules; the white plate kept, Q1496 A, Q1533 C). A press does what the
  menus do; the menus stay.
- It stands at the start of the title bar's part over the right column, in
  line with the conversation's text (`look::AI_PAD_X`), and the usage moves
  after it.
- With less room, in this order: the words give way to icons; the usage's
  reset goes to its tooltip, as it already does (U5); then the capsule gives
  way, and the ☰ menu and the View menu still switch. Drawn: at size 12,
  words at 880 points, icons at 290, gone at 240 (where the usage, given back
  the room, shows its reset again); at size 18, words at 880, gone at 290
  and 240. So at the narrowest A, B and C are the same; they differ only
  wider.
- It never pushes into the middle column's part of the title bar: the room
  is worked out from the right column's width, not from what is drawn.

The options:

- **A. Words (recommended):** "Guided" and "Full".
- **B. Icons:** the Guide's wand (the Guide chip's mark) and a pane icon,
  with the words in their tooltips. Sandhill has no icon for "every pane
  open"; the pictures use `pane.left` as a stand-in, and a new icon would be
  drawn through `docs/design/ui/icons/build.py`.
- **C. Icon and words:** both; the widest, so it turns to icons first.

Why A: the words say what each does without learning a picture; it is the
Console's and the panes' tab look, already settled; it is narrower than C;
and B's second icon does not exist yet.

## 14. When the capsule shows (Q1543)

- **Only in projects with a Guide (guided analyses and explored tables),
  recommended**: they are the only ones with two layouts; elsewhere the
  menus' choice does nothing (`layout.rs:309`). While the right column is
  hidden (its button, or Continue Without AI) it stays, just before the
  buttons, as the usage does while the right column fills the window, since
  it is how the layout comes back.
- Only in those projects, and only while the right column shows (it goes
  with the usage, U2).
- In every project, greyed where there is nothing to switch.

## 15. The AI pane in the full layout (Q1544)

| | Guided (today) | Full (recommended) | Why |
|---|---|---|---|
| The Guide chip added by itself | shown | not added | his request |
| Start with's row for the open step | shown | hidden | it fills the box with the same chip |
| Ask AI in the Guide (the Guide tab stays in Full) | its chip and question | the same | he pressed it on that step; the chip says which |
| On switching | | the automatic chip follows the layout at once, and comes back in Guided; an Ask AI chip stays until sent or ×; sent messages keep their Guide line | the automatic chip is worked out each time, never stored |
| The agent's Guide tools and instructions | given | the same | the daemon gives them by project when the agent starts (`crates/daemon/src/agents.rs:534`, `crates/daemon/src/mcp/mod.rs:137`), so a conversation begun in Guided can't lose them on a switch; without them the agent reads the analysis's files raw |
| Suggestion and Run cards in the Guide | shown | the same | they are the Guide's |
| The notice "what the AI reads of this analysis" | shown | the same | the agent can still read it (the notice must say what is sent, Q1319, Q1439) |
| Continue Without AI | hides the right column | the same | |
| Ask AI buttons in the Guide | shown | shown (hiding them in Full is asked, not recommended) | |

Drawn (`ai-modes.jpg`) on today's new conversation page, whichever option
of Q1538 is chosen: Guided with the chip; Full without the chip or Start
with's Guide row; Full after Ask AI on the step, with its chip.

## 16. Settled decisions part two changes

| Settled (where) | Change | Asked |
|---|---|---|
| "Do not use the capsule style for the buttons above the right column" (`window.md`, 2026-11-29; repeated in `title_usage.rs`) | a capsule over the right column | Q1542 |
| Over the right column "the bar holds only its buttons", and "at the start of its part, the AI usage" (`window.md`, 2026-12-16, B1, U1–U8) | the capsule first, the usage after it | Q1542 |
| The View menu's layouts "open or collapse panes and never change widths" (`window.md`) | the layout also decides the automatic chip and Start with's Guide row | Q1544 |
| "Guided analyses start with the Guide chip … It is always shown" (`agents.md`, Q1318) | only in the guided layout | Q1544 |
| Start with shows "when the Guide chip is available, the current step" (`agents.md`, Q1344) | only in the guided layout | Q1544 |

Kept: the View and ☰ menus' layouts, the Guide tab in both layouts, Ask AI
(Q1320, Q1321), the agent's tools (Q1318), the notice (Q1319, Q1439), the
usage's rules (U2, U5), the tab look (Q1496 A, Q1533 C).

## 17. Questions (asked on the page)

- **Q1542.** The capsule: A words (recommended), B icons, C icon and words.
- **Q1543.** When it shows: only where there is a Guide, staying while the
  right column is hidden (recommended); only there and only with the right
  column; every project, greyed.
- **Q1544.** What the full layout changes, each ticked or not (every row
  recommended but hiding Ask AI): no automatic chip; no Start with row for
  the step; Ask AI keeps its chip; on switching the automatic chip follows
  at once, an Ask AI chip stays, sent messages keep theirs; the agent keeps
  its Guide tools; the notice stays; Ask AI hidden in Full.

## 18. What would be built, once answered

- `app/src/window.rs`, `app/src/agents/title_usage.rs`: the capsule, its
  order for giving way, a screen test that nothing in the right column's
  part reaches the middle column's at the narrowest and at size 18.
- `app/src/agents/mod.rs` (`guide_chip_of`) and `view.rs`
  (`guide_starters`): no automatic chip and no Start with row in the full
  layout; screen tests switching both ways with a draft and an Ask AI chip.
- `docs/decisions/window.md` and `agents.md`: the changed sentences.

## 19. Part two: how it was drawn, and what was not checked

- The same test app, scene and trial build as part one, with the capsule and
  the full layout's two rules added (uncommitted). The title bar was drawn at
  text size 12 and 18, the right column at 880, 290 and 240 points, Light
  and Dark, each option with Guided and Full picked.
- The screen locked while drawing, so the title bar pictures were drawn by
  the check aid itself: no shadows (the white plate's soft shadow is
  missing), and Glass on shows Sandhill's own tint without the blurred desktop
  behind it (`cap-glass.jpg`). The AI pane pictures (`ai-modes.jpg`,
  `window-full.jpg`) were taken before it locked, of a window not in front.
- Not checked: Glass with the window in front; the plate's slide; the
  capsule with the right column hidden; an explored table; Claude Code and
  the real agents (no agent was asked anything in Full).

## 20. Built (2026-12-21)

Juanjose's answers, the same day, every recommendation: Q1538 A (one group
of cards under the agent), Q1539 A (the notice always shown, at the group's
end), Q1540 A (at most two open items, two lines each), Q1541 A (Continue's
three latest), Q1542 A (words), Q1543 (only in projects with a Guide,
staying before the buttons while the right column is hidden), Q1544 the
first six rows (not hiding Ask AI). Built in two commits, as sections 8 and
18 said; the decisions are in `docs/decisions/agents.md` ("A new
conversation", "Project notes", "The Guide chip"), `window.md` (the title
bar, the layouts) and `look.md` (tabs and capsules, labelled buttons).

- **The page** (fb49c7e7): `app/src/agents/view.rs` `start()` puts the agent
  and the group in a scroll view, centred together while they fit, else
  from the top; `starter_pills`, `continue_rows`, `start_heading` and the
  notice with its lock and ghost Continue Without AI. `notes.rs` `block()`
  is the card; the items' text may shrink and stops at two lines.
  `look.rs`: `ai_start_measure()`, `AI_START_GAP`, `AI_START_PARTS_GAP`,
  `AI_NOTE_RING`. Screen test `app/tests/agent_start_page.rs`: at size 18
  in the narrowest right column (240 points, reached in the guided layout)
  nothing in the group is wider than the pane, each open item is at most
  two lines, the page starts under the header, ends over the message box
  and scrolls until Continue Without AI shows whole; at 700 points each
  pill is narrower than the group, the group at most its measure, two
  items and "2 more in the notes", three Continue rows.
- **The capsule and the full layout** (b606e23a): `title_usage.rs` builds
  the capsule (only in a project with a Guide) before the usage and picks
  words, icons or none from the room `window.rs` `title_room()` works out
  from the right column's width; the usage takes what is left, and no
  longer measures its own drawn width. `mod.rs` `guide_chip_of` adds the
  step's chip only in the guided layout; `view.rs` `guide_starters` gives
  no step row in the full layout. Unit test of the give-way order; screen
  test `app/tests/layout_capsule.rs` (the press switches the layout, the
  step's chip and row go in Full and come back in Guided, Ask AI's chip in
  Full stays across switches, nothing reaches over the middle or the
  buttons at 240 points and size 18, the Guide chip stays inside the box);
  `agent_start.rs` checks an ordinary project has no capsule.
- **The Guide chip past the box** (section 9): a chip in the message box
  now ends in "…", its whole name in its tooltip, rather than wrapping to a
  second line: the chip is a label of one line like every chip in
  Sandhill, and the box keeps its height as the pane narrows.
- **The title-tab runaway** (section 9) is not fixed, by his choice. The
  capsule adds no new loop: its form comes from the column's width and the
  usage, never from its own drawn size. Measured on a test app at size 18
  with the right column at 880 points: with the guided analysis in front
  (the capsule showing), in either layout, the app idled at 4% of a core;
  with the plain project in front (no capsule there), a document tab, two
  projects and the left column shown, the runaway came at 75% and the app
  stopped answering, as on main before.
- **Not checked**: the screen was locked while checking, so the pictures
  were drawn by the check aid (no shadows; Glass without the desktop behind
  it); the plate's slide was not watched; no real Claude Code or Codex was
  run (the tests' Codex stand-in only).
