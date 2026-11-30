# The project window: Juanjose's design

Juanjose, 2026-11-28. Status: design only, drawn with his answers to
questions 322 to 327; question 331 asks whether to build it. His own
design, drawn from his reference picture, replaced the Xcode-style
directions A, B and C (their questions 316 to 320 are withdrawn); both
rounds of questions are kept at the end as history. No app code is
changed by this plan.

The drawings: [docs/design/ui/xcode-layout/layout-page.html](ui/xcode-layout/layout-page.html)
(his picture, the design in three views with his answers, today's
window, the editor's bar with room and at 504 points, and question 331,
in light and dark). His picture:
[docs/design/ui/xcode-layout/juanjose-reference.png](ui/xcode-layout/juanjose-reference.png).

## Why

Juanjose, 2026-11-28: "I'm not satisfies with the current window overall
pane layout. I want it to be the latest xcode style. Would you improve them
and show me the mockup". After seeing the Xcode-style directions, redrawn
the Xcode way: "It's not what I want. Redesign it based on attached image."

## His picture

An AI-made picture, so its code, Console text and plot labels are
placeholders. What it shows:

- **Title bar, as today:** the window's red, yellow and green buttons, a
  sidebar button, the This Mac capsule, a divider, the project's capsule,
  the open file as a tab (02_markers.R) and +. At the right: Home, two
  layout buttons together in a capsule, search and the menu.
- **Left column**, flat and full height: a row of icon tabs at the top (a
  folder, a list, a branch, a chip and a box), and the file tree under it.
- **Middle:** a jump bar ("Sandhill > scripts > 02_markers.R") with small
  buttons at its right; a row with Run, the kernel ("R 4.6.2 · Ark" with
  its green dot) and Save; the editor with line numbers; and a Console
  panel under it with a "Console" header and a fold button.
- **Right column**, flat: icon tabs for AI, Plots (picked), Viewer (an eye)
  and Help (a book). Plots shows the current plot in a card with zoom,
  fill and pop-out buttons, and the earlier plots as thumbnails under it.
- **Nothing floats:** the panes meet edge to edge, split by thin lines.

## His answers (2026-11-28)

Questions 322 to 327, on the page drawn from his picture:
- **Variables** is the left column's list tab (Q322). The left icon tabs are Files, Variables, Git, Kernels and Packages.
- **Terminal and Jobs** are tabs in the Console's header (Q323).
- **The right column's tabs** are AI, Plots, Viewer and Help (Q324).
- **Run, the kernel and Save sit in the jump bar** instead of a row of their own (Q325). His note: "Do not show project name": the jump bar's path starts below the project (for example "scripts › 02_markers.R").
- **Column widths 2 : 5 : 3** (left : middle : right), and a new main window opens at two thirds of the screen's size (Q326, his own answer).
- **Columns hide** with the sidebar button, the two capsule buttons at the title bar's right, the Console's fold button, and by dragging a column past its narrowest; the window doesn't hide them on its own (Q327).

## The design

Drawn faithfully to the picture in Sandhill's look (`app/src/look.rs`, its
icons), with his answers, at the size a new window opens on a 14-inch
MacBook Pro: two thirds of its 1512 × 982-point screen (its default size),
so 1008 × 655 points, with columns of 202, 504 and 302 points (2 : 5 : 3).
Three views with real content:

- **R script and plot**, as in the picture: Seurat's `FindAllMarkers` and a
  `DotPlot` of the usual PBMC markers in `scripts/02_markers.R`, wrapped by
  hand for a 504-point editor, the Console under it, and the dot plot in
  Plots, with its size and Export under the card and the earlier plots as
  thumbnails. The left column shows Files; a dot on the AI tab says Claude
  is waiting for him.
- **Notebook with the AI:** the single-cell notebook (`01_pbmc3k.ipynb`),
  with a Claude Code conversation in the right column's AI tab and the
  AnnData object in Variables. The Console is folded to its header.
- **Guided analysis:** the left column starts hidden and the editor takes
  its room (706 points). The Guide is the first tab in the title bar and
  its header row takes the bar's place. The Console starts folded and the
  AI tab is open.

Today's window stays on the page for comparison: it opens maximized,
1512 × 945 points on the same screen.

Parts, as drawn:

- **Title bar:** 31 points high, as today. The sidebar button follows the
  window's buttons. The open files are tabs of their own after the
  project's capsule (the picked one raised, with its ×). At the right are
  Home, the Console's and the right column's buttons in one capsule,
  search and the menu.
- **Left column (2 of 10; 202 points here):** icon tabs Files, Variables,
  Git, Kernels and Packages, grouped tightly at the top, one shown at a
  time. Each pane keeps today's tools. At this width a Variables row shows
  the name and type, and the summary takes what is left.
- **Middle (5 of 10; 504 points here):**
  - One combined editor bar: the file's path below the project (folders by
    name, the file with its icon; the file's chevron lists its cells,
    headings or functions), then Run (Run All for a notebook), the kernel
    picker and Save, then file history, the outline and wrap.
  - When the bar is short of room, in this order: file history, the
    outline and wrap fold under ⋯; Save shows as its icon (faint while
    there is nothing to save); the folders fold into "…", which shows the
    whole path when clicked. At 504 points the R script needs the first
    two, the notebook all three. With room (854 points, two thirds of a
    27-inch display) everything shows.
  - The editor, with line numbers for scripts (notebook cells keep theirs
    hidden).
  - The Console panel, with Console, Terminal and Jobs tabs, the Console's
    kernel picker and tools (restart, shut down, interrupt, ⋯), and a fold
    button.
- **Right column (3 of 10; 302 points here):** icon tabs AI (with a
  working/waiting dot when hidden behind another tab), Plots, Viewer and
  Help. Plots shows the current plot in a card (zoom, fill, pop-out, and a
  quiet size/Export footer) and the earlier plots as softer thumbnails
  under it. In the AI tab the message box's pills sit a little closer, so
  the model keeps its family's name (agents.md, 2026-11-27).
- **Size:** a new main window opens at two thirds of the screen's width
  and height. On other common screens, at their default sizes, in points:

  | Screen | Its size | New window | Columns |
  | --- | --- | --- | --- |
  | 13-inch MacBook Air | 1470 × 956 | 980 × 637 | 196 · 490 · 294 |
  | 14-inch MacBook Pro (drawn) | 1512 × 982 | 1008 × 655 | 202 · 504 · 302 |
  | 16-inch MacBook Pro | 1728 × 1117 | 1152 × 745 | 230 · 576 · 346 |
  | 27-inch Studio Display | 2560 × 1440 | 1707 × 960 | 341 · 854 · 512 |

- **Hiding:** the sidebar button hides the left column, the two capsule
  buttons the Console and the right column, and the Console's fold button
  folds it to its header; dragging a column past its narrowest hides it
  too. The window never hides one by itself. A hidden column's room goes
  to the editor.
- **Surfaces:** the side columns are the window's glass. The editor and
  the Console are solid. Thin lines replace today's gaps and rounded
  corners.
- **Icons:** Sandhill's own wherever one exists: folder, list, branch, chip,
  box, chat, eye, help. Plots has no icon yet: the chart is drawn in
  Lucide's style, the family of Sandhill's controls, and would join the
  icon set. The chip, the box and the eye already mean Manage Resources, R
  and Python, and "Share what I'm looking at", so building this gives one
  icon of each pair a new drawing (one icon, one meaning).
- **Picked icon tabs:** raised and in the text colour (the picture's blue
  icon isn't followed), since the accent is never an icon's colour.

## Question 331: build it?

The page ends with "Build this window in the app?": Build it
(recommended: the drawings follow his picture and all six answers) or
Change something first, saying what in the note. Building starts with a
build plan for him to approve, as every big change does, and the settled
decisions below are rewritten in `docs/decisions/` then.

## Settled decisions this design changes

| Settled decision | In this design |
| --- | --- |
| Three columns 1 : 2 : 1 and the pane groups (window.md, 2026-11-02) | Changes: columns 2 : 5 : 3; the left column holds Files, Variables, Git, Kernels and Packages as icon tabs; Help, Plots and Viewer move right |
| Exactly one maximized main window (window.md, 2026-11-12) | Changes: still one main window, opening at two thirds of the screen's width and height |
| The AI pane is the right column, shown by default (window.md, 2026-11-02, 2026-11-19) | Changes: the AI is the right column's first tab, beside Plots, Viewer and Help, with a dot when an agent works or waits behind another tab |
| Floating panes on the glass, the editor solid (look.md, 2026-11-05; kept 2026-11-26) | Changes: flat columns, edge to edge; nothing floats |
| Pane tabs are text pills in a track (look.md, 2026-11-14) | Changes: icon tabs in the side columns; the Console's header keeps text tabs |
| Size buttons on every pane bar, always shown (window.md, 2026-11-13, 2026-11-26) | Changes: gone; the sidebar button, the capsule buttons, the Console's fold and dragging hide columns |
| The title bar's buttons (window.md, 2026-11-26, question 16) | Changes: the sidebar button moves after the window's buttons, the middle column's button goes, the Console's and right column's buttons share a capsule |
| Open files inside the active project's capsule (window.md, 2026-11-06) | Changes: the files are tabs of their own after the project's capsule |
| Guided layout: left column hidden, Console folded, AI on the right, the usual 1 : 2 : 1 (window.md, 2026-11-23) | Changes: the AI tab is open and the columns are 2 : 5 : 3; the editor takes the hidden left column's room |
| The editor's one bar (editor-and-kernels.md, The editor) | Kept: one bar, now with the file's path at its left |
| Console, Terminal and Jobs under the editor (window.md, 2026-11-02) | Kept: as tabs in the Console's header, folded together |
| One icon, one meaning (look.md, 2026-11-26) | Kept: a new drawing where the chip, the box or the eye would mean two things, and a new icon for Plots |
| The accent is never an icon's colour (look.md, 2026-11-26) | Kept: a picked icon tab is raised, its icon in the text colour |
| The device capsule and its menu; no status bar (window.md, 2026-11-23) | Kept |

## How it would be built (once he says build)

A build plan of its own, for his approval. The parts it would touch:

- `app/src/window.rs`: the title bar's new order (the sidebar button, file
  tabs of their own, the two-button capsule); the three flat columns and
  their thin lines; a new main window at two thirds of the screen.
- `app/src/layout.rs`: the panes' new places (icon tabs per side column),
  the 2 : 5 : 3 widths and hiding (a hidden column's room to the editor),
  the Console panel's fold, and saved layouts read once into the new
  places.
- `app/src/cells.rs`: the combined bar (the path below the project, Run,
  the kernel and Save, then history, the outline and wrap, folding under ⋯
  when short); line numbers in scripts.
- `app/src/panes.rs`, `app/src/panes/*`: the icon-tab selectors; Plots'
  card with its size and Export footer, and the thumbnails.
- `app/src/agents/view.rs`: the AI as a tab, with its working or waiting
  dot; the message box's pills in a 302-point column.
- `app/src/guide/layout.rs`: the guided layout in the new frame.
- `app/src/look.rs` and `docs/design/ui/icons/`: flat surfaces and lines,
  the icon-tab look, and the new icons (Plots, and one of each clashing
  pair).

Risks:
- The AI pane, a major feature, shares its column with Plots, Viewer and
  Help, so the conversation isn't always on screen.
- At the opening size on a 13- or 14-inch screen the editor is 490 to 504
  points: about 50 characters of code in view, and the bar folds its
  tools. Widening the window or hiding a column gives it more.
- Every pane moves, so projects saved with today's choices need them read
  once into the new places.
- The flat look gives up the floating panes chosen on 2026-11-05.
- Both themes and Glass off need checking.

## History: questions 322 to 327, as asked (answered 2026-11-28)

Asked on the page, one question per part; my recommendation first.

The page as committed in 194a9f30 recommended its own row for Q325 and
1 : 2 : 1 for Q326; the recommendations listed below for those two are as
edited in bfffe631.

- **Q322. The left icon tabs, and where Variables goes** (pick one):
  - The list tab on the left (Files, Variables, Git, Kernels, Packages).
    Recommended.
  - A tab of the right column.
  - Beside the Console.
- **Q323. Terminal and Jobs** (pick one):
  - Tabs in the Console's header, with the Console's own kernel picker and
    tools at the header's right. Recommended.
  - Terminal as a file tab and Jobs as a sixth left icon tab.
  - Both as right-column tabs.
- **Q324. The right column's tabs** (pick any): AI, Plots, Viewer and Help
  recommended; Outline not recommended, since the jump bar opens the same
  list. The AI row says the cost: the conversation hides while another tab
  shows, so a dot on the AI tab says when an agent works or waits.
- **Q325. The Run, kernel and Save row** (pick one):
  - Joined to the jump bar (dropping the repeated project name). Recommended.
  - Its own row under the jump bar.
- **Q326. Column widths** (pick one):
  - Fixed sides: the left 260 and the right 340 (910 for the editor here). Recommended.
  - 1 : 2 : 1, as today: 372, 766 and 372 points here.
  - 1 : 3 : 1.
- **Q327. How columns hide** (pick any):
  - The sidebar button. Recommended.
  - The two capsule buttons for the Console and the right column.
    Recommended.
  - The Console's fold button. Recommended.
  - Dragging a column past its narrowest. Recommended.
  - A narrow window hiding them by itself. Not recommended.

## History: the Xcode-style directions (replaced on 2026-11-28)

Drawn first as directions A, B and C after the newest Xcode (questions
316 to 320), then redrawn the Xcode way after question 321. Replaced by
his own design above. Kept as written then.

### What the newest Xcode does

The newest Xcode is 27.2 (27B52, released October 29, 2026); 27.3 is in
beta (beta 2, November 16). Read from Apple's own pages (list at the end).
Where a point says how Xcode has long looked, or how macOS 26 apps draw
it, Apple's Xcode 27 pages don't say it; that part is my reading.

- **Toolbar.** Run and Stop at the left, as always. Activity such as the
  build's progress shows under the window's title ("Activity information,
  like build progress, appears under the window title", WWDC26 session
  258). Apple doesn't say where the title sits; the drawings put it next
  to Run and Stop. In the middle are a New Conversation button for
  coding agents and the scheme-and-destination picker (what to run, and
  where). Editor buttons sit at the right. Back and forward, and the
  editor's own buttons, moved up from the jump bar. The toolbar is "fully
  customizable": items can be added, removed and reordered.
- **Navigator (the left sidebar).** It floats as a pane of glass above the
  window's content ("sidebars appear as a pane of glass that floats above
  the window's content", WWDC25 session 310). Full height, with the
  window's red, yellow and green buttons on it, is how macOS 26 apps draw
  it; Apple's pages don't say. The Coding Assistant
  button above it (⌘0) swaps in the list of conversations, with each
  one's state under its title.
- **Editor.** Tabs (a start page and pinned tabs came in Xcode 26) and a
  jump bar under them, the path to where you are.
- **Coding agents.** "The coding assistant has moved out of the navigator
  into the editor area" (Xcode 27 release notes). A conversation is an
  editor, so it can be a tab or a split pane. Its transcript sits on one
  side, with the agent's changes, plans and previews ("artifacts") on the
  right or below. A toolbar button spins while an agent works and shows a
  warning when it needs you.
- **Inspector (the right sidebar).** It shows details about what is
  selected. "Inspectors use an edge-to-edge glass that sits alongside the
  content" (session 310).
- **Debug area.** As Xcode has long looked (the 27 pages don't describe
  it): under the editor, variables on the left and the console on the
  right, folding to a thin bar. In 27 the Git branch picker "has moved to
  the bottom bar"; reading that as the debug area's bar is mine.
- **Human Interface Guidelines (macOS).** Put a show and hide button for
  the sidebar at the toolbar's leading end, and buttons for nearby
  inspectors at the trailing end. Don't hide the sidebar by default. Use
  at most three groups of toolbar items. Keep glass for the controls and
  navigation layer, never for content.

The drawings follow Xcode's way for panes (Juanjose, 2026-11-28,
question 321, at the end of this plan):

- Only the left sidebar floats: a glass pane with rounded corners, full
  height, with the window's buttons on it.
- The right column (A's inspector, B's and C's AI pane) runs edge to edge
  beside the content, as Apple's inspector does.
- The editor, the Console, Variables and the rest of the bottom area sit
  flat and solid, split by thin lines.

Today's window, in the page's first tab, stays as built, for comparison.

### Where today's pieces go

| Today | A. Xcode's five areas | B. The AI in its own column (recommended) | C. Today's columns, Xcode's toolbar |
| --- | --- | --- | --- |
| Device capsule (logo, name, connection dot, attention dot; its menu with rings) | First half of the toolbar's run-destination picker, "This Mac ● › Python 3.12 (…)"; its menu and dots unchanged | Same as A | Same as A |
| Restricted chip | The activity line under the project's name, with the lock | Same as A | In the activity view in the middle |
| Project capsules and the round + | A menu on the project's name (this device's projects, each with its attention dot; Open or Start a Project…; Open on Another Device…) | Same as A | The capsules stay, names only, with + |
| File tabs in the active capsule; the Guide tab | The editor's own tab bar, the Guide pinned first (no ×) | Same as A | The editor's one bar, where Run All and the kernel were |
| Home | Toolbar, right end | Same | Same |
| The three column buttons | Left sidebar's button on the sidebar (at the toolbar's left while it's hidden); inspector's at the right end; the bottom area's at the end of its own bar; Hide Editor in the View menu | Same, with the AI pane's button at the right end | Kept as today |
| ⌘K search and ☰ | Toolbar, right end | Same | Same |
| Editor bar: Run All | Toolbar ▶ (and ■ Stop) | Same | Same |
| Editor bar: the kernel picker | Second half of the run-destination picker (the document in front's kernel) | Same | Same |
| Editor bar: Suggest, wrap, Save, outline | Right end of the jump bar; the outline is the jump bar's last part (cells and headings) | Same | Kept on the editor's bar |
| Console bar: tabs, its own picker (bound file · kernel), tools | Kept; Xcode 27's branch at the right of its bar | Kept (beside Variables, so a little narrower) | Kept |
| AI pane header: name, +, history, maximize | The conversation is an editor tab; + is the toolbar's New Conversation; history is the sidebar's Conversations list | Kept; the toolbar adds New Conversation and the agents' state | Kept |
| Pane size buttons (fold, fill, maximize) | Retired: area buttons, dragging, View → Show Editor Only | Retired, as A; the AI pane keeps maximize | Kept |
| The notice stack (bottom right) | Kept | Kept | Kept |
| Every pane a rounded card floating on the glass | Only the left sidebar floats; the editor and the area under it sit flat; the inspector runs edge to edge | As A, with the AI pane edge to edge | As A: the left column floats, the AI pane runs edge to edge |

### The three directions

**A. Xcode's five areas.** The left sidebar, the one floating pane, has
Files, Git, Kernels and Packages, and its speech-bubble button swaps in
the Conversations list.
The middle holds the notebook with tabs and a jump bar, and a conversation
opens as a pane beside it or as a tab. An inspector running edge to edge
on the right holds Variables, Help, Plots and Viewer. Console, Terminal and
Jobs sit flat under the editor. Better: the closest copy of Xcode 27; several conversations
can be open side by side; there is room to review an agent's changes.
Costs: the notebook gets the least room (556 points at 1512, against 746
today), and the AI pane is no longer always on screen. It is also the
most to build.

**B. Xcode's frame, the AI in its own column (recommended).** The left
sidebar, the one floating pane, has Files, Git, Packages and Kernels over
Plots, Viewer and Help. Under the notebook, Variables sits beside the
Console, Terminal and Jobs, flat, as Xcode shows variables beside its
console. The AI pane is the right column, running edge to edge under the
toolbar, where Xcode keeps its inspector.
Better: the notebook, the Console with Variables, and the conversation
are all on screen at once. The notebook gets 856 points, 110 more than
today. The AI pane stays where Juanjose knows it. Costs: it parts from
Xcode 27 on the AI. Variables folds away with the bottom area. The editor
gets two bars. Switching projects takes one more click.

**C. Today's columns under Xcode's toolbar.** The toolbar gains Run and
Stop, the device-and-kernel picker and the activity in the middle (Xcode
26's arrangement). The file tabs move onto the editor's one bar. The panes
keep their places and groups; in Xcode's way the left column becomes one
floating sidebar, full height, the notebook and the Console sit flat, and
the AI pane runs edge to edge. Better: the least change. Costs: no jump
bar and no inspector, and the toolbar is tight beside the 373-point
sidebar.

#### Why B

- The AI pane is the feature Juanjose cares about most. As its own column,
  it stays on screen whatever the editor shows (a notebook, a script, the
  Guide, a diff). The agent's code still goes to the document in front or
  the Console, which is easy to tell apart when the conversation isn't
  itself an editor tab.
- Variables already shows the Console's kernel (editor-and-kernels.md,
  2026-11-13), so the two sit well side by side. Xcode's debug area does
  the same.
- The notebook keeps more room than today, and one button hides the left
  sidebar for more.
- Xcode 27's own way (A) stays open: a later step could let a conversation
  also open as an editor tab for a long review, without moving the pane.

### A guided analysis in B

The guided layout's rules stay, in B's frame:

- The Guide is the pinned first tab of the editor (no ×).
- The left sidebar starts hidden.
- The bottom area (Variables, Console, Terminal and Jobs) starts folded to
  its bars.
- The AI pane is on the right when an agent is signed in.

With the sidebar hidden nothing floats: the editor runs from the window's
left edge. View → Full Layout opens the sidebar and the bottom area. The Guide's
header row takes the jump bar's place. Run All is faint while the Guide
is in front, since each step has its own Run and Continue. The picker
shows the R or Python the Guide uses.

### Settled decisions each direction changes

| Settled decision | A | B | C |
| --- | --- | --- | --- |
| Three columns 1 : 2 : 1 and the pane groups (window.md, 2026-11-02) | Changes | Changes | Kept |
| The AI pane is the right column, shown by default, its name as plain text (window.md, 2026-11-02, 2026-11-19) | Changes | Kept | Kept |
| Title bar: device capsule, one capsule per project with its open files, round + (window.md, 2026-11-06, 2026-11-23) | Changes | Changes | Partly: capsules stay, files move |
| The title bar's six buttons (window.md, 2026-11-26, question 16) | Changes | Changes | Partly: New Conversation joins |
| Pane size buttons on every bar, always shown (window.md, 2026-11-13, 2026-11-26) | Changes | Changes | Kept |
| The middle-column button (window.md, 2026-11-13) | To the View menu | To the View menu | Kept |
| The editor's one bar for its actions and size buttons (editor-and-kernels.md, The editor) | Changes | Changes | Kept: the tabs join it |
| Run All and the kernel picker on the notebook's bar (`cells.rs`) | To the toolbar | To the toolbar | To the toolbar |
| Guided layout (window.md, 2026-11-21 to 2026-11-23) | Adapted | Adapted: Variables folds too | Kept |
| Floating panes, the editor solid (look.md, 2026-11-05; kept 2026-11-26) | Changes: only the sidebar floats (question 321) | Changes: only the sidebar floats (question 321) | Changes: only the sidebar floats (question 321) |
| The title bar's file tabs, their close button and sliding pill (look.md, 2026-11-26) | To the editor | To the editor | To the editor |
| History inside the AI pane (agents.md, 2026-11-26) | To the sidebar | Kept | Kept |
| No status bar (window.md, 2026-11-23) | Kept | Kept | Kept |

### Questions for Juanjose

Asked on the drawings' page. My recommendations come first.

- **Q316. Which overall arrangement?** A, B or C. Recommended: B.
- **Q317. Where should the AI pane live?** Its own column on the right;
  in the editor, beside the notebook (Xcode 27); or in the left sidebar
  (Xcode 26). Recommended: its own column.
- **Q318. Which of these should the toolbar have?** (any number) Run All
  and Stop; one device-and-kernel picker; what is running under the
  project's name; New Conversation with the agents' state; file tabs on
  the editor with a jump bar; area buttons at both ends; other projects in
  a menu on the project's name. Recommended: all seven. The last one
  costs one-click switching between projects, and the project capsules'
  attention dots move into that menu.
- **Q319. How should the side panes be grouped?** Xcode's split (browse on
  the left, look on the right), by kind with Variables by the Console, or
  today's two groups. Recommended: by kind.
- **Q320. What should the bottom area hold?** Console, Terminal and Jobs
  across the editor, or Variables beside the Console. Recommended:
  Variables beside the Console.

### How it would be built (after Juanjose's answers)

A plan of its own, once the answers are in. The parts it would touch:

- `app/src/window.rs`: the toolbar in place of the title bar; the
  full-height sidebar; the area buttons.
- `app/src/layout.rs`: the panes' new places and sizes, the saved layouts
  read once into the new places, and the guided layout's rules.
- `app/src/cells.rs`: the editor's tab bar and jump bar; Run All and the
  kernel leave the notebook's bar.
- `app/src/panes.rs` and `app/src/panes/*`: the sidebar's groups, and
  Variables beside the Console.
- `app/src/shell.rs`, `app/src/device_menu.rs`: the run-destination
  picker and the project menu.
- `app/src/agents/view.rs`: New Conversation and the agents' state in the
  toolbar (and, with A, conversations as editor tabs).
- `app/src/guide/layout.rs`: the guided layout in the new frame.
- `app/src/look.rs`: the toolbar's height (46 points in the drawings,
  against today's 31) and its spacing, as named values; the floating
  sidebar's surface, and flat surfaces with thin dividing lines for the
  editor, the bottom area and the edge-to-edge right column (question
  321).

Risks: the panes lose the floating cards chosen on 2026-11-05, so the
window reads flatter; with Glass off, the sidebar and the right column turn
solid too. The toolbar is 15 points taller than today's title bar, and the
jump bar adds 24 points over the notebook. Projects saved with today's
pane choices need their choices read into the new places once. Both
themes and Glass off need checking, as every pane moves.

### What I read

- Apple Developer releases: <https://developer.apple.com/news/releases/>
- Xcode 27, 27.1 and 27.2 release notes:
  <https://developer.apple.com/documentation/xcode-release-notes/xcode-27-release-notes>,
  <https://developer.apple.com/documentation/xcode-release-notes/xcode-27_1-release-notes>,
  <https://developer.apple.com/documentation/xcode-release-notes/xcode-27_2-release-notes>
- WWDC26, What's new in Xcode 27 (session 258):
  <https://developer.apple.com/videos/play/wwdc2026/258/>, and Apple's
  guide <https://developer.apple.com/wwdc26/guides/xcode/>
- WWDC26, Xcode, agents, and you (session 259):
  <https://developer.apple.com/videos/play/wwdc2026/259/>
- Writing code with intelligence in Xcode:
  <https://developer.apple.com/documentation/xcode/writing-code-with-intelligence-in-xcode>
- WWDC25, Build an AppKit app with the new design (session 310):
  <https://developer.apple.com/videos/play/wwdc2025/310/>; What's new in
  Xcode 26 (session 247): <https://developer.apple.com/videos/play/wwdc2025/247/>
- Human Interface Guidelines: Sidebars, Toolbars, Windows, Split views,
  Materials: <https://developer.apple.com/design/human-interface-guidelines/sidebars>
  and the pages beside it
- Apple Newsroom, June 8, 2026:
  <https://www.apple.com/newsroom/2026/06/apple-aids-app-development-with-new-intelligence-frameworks-and-advanced-tools/>

Apple's design pages render with JavaScript, so their text was read
through Apple's own data copies of the same pages
(`developer.apple.com/tutorials/data/…`).

### Juanjose's answer on floating panes (2026-11-28)

Question 321: **Xcode's way.** In the Xcode-style window only the left sidebar floats, as a glass pane; the right column runs edge to edge beside the content; the editor, the Console and Variables sit flat and solid. This replaces "Keep the floating panes for now" (look.md, 2026-11-26) for the new layout, once it is built. The mockups are redrawn this way before he answers the layout questions.

Redrawn this way on 2026-11-28: directions A, B and C and the guided view on the page, in light and dark; today's window is unchanged.

## Build it (Juanjose, 2026-11-28)

Question 331: **"build it"**, with one change, his note: "leave some space between top capsule and panes below" (his picture: [juanjose-titlebar-gap.png](ui/xcode-layout/juanjose-titlebar-gap.png)). The title bar's capsules (This Mac, the project, the file tabs) get a clear gap above the panes' first row (the left and right icon tabs and the jump bar), instead of sitting right on top of them.

## Juanjose's answers after stage 1 (2026-11-28)

Questions 354 to 358:
- **Pane tools** (Files, Git, Packages, Plots) stay in a row under the icon tabs that names the pane (Q354).
- **Icons:** his picture's chip, box and eye stay on the Kernels, Packages and Viewer tabs; Manage Resources, R and Python, and "Share what I'm looking at" get new drawings (Q355).
- **A finished plot switches the right column to Plots,** with a dot on the AI tab while an agent works or waits (Q356). His note: "do not show thumbnails. put new plot below the existing plots. you can scroll to view them." Plots is one scrolling list, newest at the bottom; no thumbnail strip.
- **The window remembers its size and place** after it first opens (Q357). His note: "initial window use the 13in macbook screen size": the first window opens at a 13-inch MacBook Air's screen size in points (1470 × 956), centred and never larger than the screen, instead of two thirds of the screen.
- **The builder's words and sizes are fine** (Q358): "Show or hide the right panes", View menu "Right Panel" ⌘I, "Right panes' width"; narrowest widths 180 / 360 / 240 points; the 8-point gap; the short model button below 400 points.
- **Title bar:** his note: "move all elements on title bar down to keep up/down pading same hight": everything in the title bar (the window buttons, the sidebar button, the capsules, the right-hand buttons) moves down so the space above and below them is the same.

## Juanjose's answers after stage 2 (2026-11-28)

Questions 360 to 363:
- **The path bar shows no file path** (his note on Q360: "do not show file path."): no folders and no "…"; the bar starts with the file's own name and icon, then Run, the kernel and Save. He didn't pick between ⋯ and own buttons for Run as Job and the notebook's AI actions, so they stay under ⋯ for now.
- **The file's length always shows** (Q361), as the settled rule says.
- **Stage 2's words are fine** (Q362): "Fold the Console" / "Unfold the Console", "More", "File history", "Run" for scripts.
- **A pane can fill the window again** (Q363): a way back such as double-clicking a pane's tab row, or a View menu item with a shortcut, until it is done again.
- **Title bar** (his note): "Increase the hight of project capsules 20%, but keep up/down padding same height." The capsules grow by a fifth, and the title bar grows with them so the space above and below stays equal.
- **Pane style** (his note): "use the same pane style of welcome for main windown. mid and right columns in main window same as the righ pane in welcome." The project window's panes take Welcome's look: the left column like Welcome's sidebar, the middle and right columns like Welcome's right-hand page.

## Juanjose's answers after stage 3 (2026-11-29)

Questions 379 to 381:
- **Filling the window** as the builder proposed (Q379): double-click a pane's top row (a side column's icon tabs, the editor's bar, the Console's tabs), or View ▸ "Fill the Window" ⌃⌘↩; the same again, or Escape once popups are closed, brings the other panes back. "Fill the Window" is approved wording.
- **Pane bars are solid** (Q380): the Console's tabs and the Plots and AI title rows no longer let output show through. This replaces his 2026-11-11 rule for see-through pane bars.
- **The chip stays for both** the Kernels tab and CPU in the resource lists (Q381).

## Juanjose's answers after stage 4 (2026-11-29)

Questions 388 to 390, all as recommended:
- **The builder's stage 4 choices are fine** (Q388): the Console's button drawn like the other layout buttons with the tooltip "Show or hide the Console"; file tabs 30 points tall with a thin divider between This Mac and the project; dragging past half the narrowest width hides a column (the Console folds instead) and it comes back at its old width; ⌃⌘↩ fills the pane last clicked in, or the editor; while a pane fills the window, a column's button brings the panes back with that column shown, or hidden if it was the one filling.
- **The solid bars' three extras are fine** (Q389): no bar sits over its content; the left column's bars keep its glass, with their lists below; Welcome's title strip is solid.
- **In a guided analysis with no agent signed in, the right column opens anyway, on Plots** (Q390); the AI tab says how to sign in. This replaces the 2026-11-23 rule that kept it hidden.

## Juanjose's answers after stage 5 (2026-11-29)

Questions 392 to 396, all as recommended:
- **The AI tab's sign-in line is fine** (Q392): "Sign in to Claude Code or Codex to start a conversation: Settings, then Agents in Welcome."
- **Continue Without AI puts Plots in front and keeps the right column** (Q393), replacing agents.md's 2026-11-19 line that hid the AI pane.
- **The right column switches from Plots to the AI by itself when an agent signs in**, until he picks another tab or hides the column (Q394).
- **An agent whose sign-in hasn't been checked counts as signed out** in a guided analysis until checked (Q395).
- **Guided analyses saved under the old rule open once on Plots** instead of with the right column hidden; after that his own choice is kept (Q396).

## Juanjose's note on the title bar gap (2026-11-29)

His words: **"reduce the 8-point gap to 5"**. The room above and below the title bar's contents (the window buttons, the sidebar button, the This Mac and project capsules, the file tabs and the right-hand buttons) goes from 8 points to 5, still the same above and below. The title bar is 5 + 30 + 5 = 40 points at the default size instead of 46, and the window buttons stay centred on the capsules.

## Juanjose's note on the columns' backgrounds (2026-11-29)

His words: **"I'd like to have left and right column of sandhill the same left background pane settings of finder, and the mid column has the same background settings as right column of finder"**. This replaces his pane style note after stage 2 (2026-11-28): "use the same pane style of welcome for main windown. mid and right columns in main window same as the righ pane in welcome."

- **The left and right columns** are Finder's sidebar: AppKit's own sidebar material (`NSVisualEffectView`, the Sidebar material, blurring what is behind the window, following whether the window is in front). It follows Light and Dark, and AppKit makes it opaque by itself with Reduce Transparency. Their bars have no colour of their own, so the sidebar shows; Help's text now starts below its tool row, as Variables' does.
- **The middle** (the editor bar, the editor and the Console) is Finder's file list, `NSColor.controlBackgroundColor`: white in Light, #1E1E1E in Dark (it was #0A0A0A).
- **With Glass off** the side columns are AppKit's opaque sidebar, as Finder shows it with Reduce Transparency: #F6F6F6 in Light and #383838 in Dark, #ECECEC and #141414 while the window is behind others (read from macOS 27.2.1's own appearance files).
- **Kept:** the columns' shapes, sizes and lines; the title bar's shape; Welcome.
- **Not as Finder:** Finder's sidebar on macOS 26 and later floats as a rounded pane inset from the window's edges and runs under the title bar; Sandhill's columns keep their flat shape below the title bar. In Dark, Finder's file list also takes a faint tint of the desktop, which a plain colour doesn't.

### His answers on the shape and the title bar (2026-11-29)

- **The side columns' shape: "Keep them flat".** They stay flat and square below the title bar, as built, not Finder's rounded sidebar inset from the window's edges (macOS 26 and later).
- **The title bar: "Match what's below".** Behind its contents the title bar takes Finder's sidebar above the left and right columns and the middle's surface above the middle, as Finder's top follows what is under it. Each part is as wide as its column and follows it as columns hide, are dragged or fill the window, with Glass on or off, Light or Dark, in front or behind. Colour only: the bar's shape, contents, 5-point gaps and the line under it stay.

## Juanjose's notes on the title bar and the side tabs (2026-11-29)

His words, numbered as he wrote them:

1. **"align the splitter of device and project capsules to the splitter of left and mid column. When hiding the left column, also hide the device capsule. Reduce the capsule height by 2px."**
4. **"move the kernels tab in the left column to the device capsule."**
5. **"use xcode's style of tabs in left and right columns."** He attached a picture of Xcode 26 (dark): each navigator row is one rounded track across the column, its icons spread evenly, the picked one on a lighter inner capsule.
6. **"remove the home button in the title bar. User can open it from the three-line button in the most upper right corner of the window. Do not use the capsule style for the buttons above the right column."**

As built:

- **The divider** after This Mac sits exactly on the left column's line (its last point) and follows it when the column is dragged. The window's buttons, the sidebar button and This Mac stay over the left column; Restricted, the project capsules and the file tabs start right of the divider, over the middle. Short of room, This Mac cuts its name short; at the left column's narrowest (180 points) only its logo and dot show, the tooltip naming it. In a window at its narrowest (720 points) with both side columns shown the left column is 154 points, too narrow for even the logo and dot, so This Mac steps aside (from 159 points it fits again) rather than be cut off at the divider. While the left column alone is on screen (it fills the window) there is no line, so the divider stays where the line comes back.
- **The left column hidden** (its button, a drag past half its narrowest, or another pane filling the window): This Mac and the divider hide, its menu or a resource's details close, and the projects follow the sidebar button. The kernels are then reached by showing the left column again; nothing else was added.
- **Capsules** are 28 points at the default size (`look::title_capsule()`, a fifth taller than a control less 2), still growing with the Interface size, and the title bar 5 + 28 + 5 = 38. The traffic lights stay centred on them. The file tabs, the Guide's tab and a Git diff's tab in the title bar shrink with them.
- **Kernels** left the left column (Files, Variables, Git and Packages remain) for the device menu's Kernels section, which now has all the tab had, for the whole device: this project's kernels first; what uses each (this window's document and Console, another open project by its name, or "unused"); Shut down asked in the row; Try again or Force stop; Shut down N unused sessions (idle ones nothing open uses); a press shows the kernel in its project's Console. The list scrolls past about six rows instead of stopping at five with "and N more". The menu's order stays, rings first. A project saved on Kernels opens on Files.
- **Xcode's tabs** in both side columns: one capsule track (`look::icon_tab_h()`, 26 at the default size) across the column inside 6-point margins, the tabs sharing it evenly, the picked one on a raised inner capsule 2 points inside the track that slides to the next. Tooltips, keys, the AI tab's dot and double-click to fill the window stay; the row keeps its height, so Help's and Variables' text still start below their rows.
- **The right end** has plain icon buttons, no capsule: the Console's and the right column's, 2 points apart; 10 points; search and the menu, 2 apart. Home is gone; the ☰ menu has **Welcome** after Open project…, with the house icon.

### His answers and note after the build (2026-11-29)

- **This Mac and the divider:** his note: **"this mac capsule is next to the splitter instead of the traffic lights. do not show space splitter between this mac and the project capsules."** This Mac now sits at the left column's end, 6 points clear of the column's line (the projects start 6 points after it), and no divider is drawn; the narrow-column rules stay (name cut short, then logo and dot, then it steps aside).
- **Shut down N unused sessions** stops only this project's idle kernels, as the Kernels tab did; other projects' kernels are left to their own rows.
- **Another way into the device menu:** a ☰ menu row with the device's name and logo, shown always, opening the same menu under the ☰ button; nothing in the Mac's menu bar.
- **The device menu** is 420 points wide so a Shut down question names the kernel whole, and Escape closes it even from the Console's input.
- **Words:** "Welcome" and "A kernel didn't stop when asked. It is still in the device menu: Try again, or Force stop." are fine.
- **No lines between the columns:** his note: **"remove the grey vertical grey lines between column panes"**. The left and right columns no longer draw a line at their edge; the backgrounds set the columns apart, the edges still drag (the accent line shows under the pointer and while dragging), and the line over the Console and lines inside panes stay.
