# The AI pane's new conversation page, redesigned

Status: **asked, not answered** (Q1538–Q1541). Written on 2026-12-21 after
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
`continue-*` the choices of Q1539–Q1541).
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
