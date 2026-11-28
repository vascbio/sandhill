# An Xcode-style project window

Juanjose, 2026-11-28. Status: design only, waiting for Juanjose's answers
(questions 316 to 320). No app code is changed by this plan.

The drawings: [docs/design/ui/xcode-layout/layout-page.html](ui/xcode-layout/layout-page.html)
(today's window, directions A, B and C, a guided analysis in B, and the
five questions, in light and dark).

## Why

Juanjose, 2026-11-28: "I'm not satisfies with the current window overall
pane layout. I want it to be the latest xcode style. Would you improve them
and show me the mockup".

## What the newest Xcode does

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

## Where today's pieces go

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

## The three directions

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

### Why B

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

## A guided analysis in B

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

## Settled decisions each direction changes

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

## Questions for Juanjose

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

## How it would be built (after Juanjose's answers)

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

## What I read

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

## Juanjose's answer on floating panes (2026-11-28)

Question 321: **Xcode's way.** In the Xcode-style window only the left sidebar floats, as a glass pane; the right column runs edge to edge beside the content; the editor, the Console and Variables sit flat and solid. This replaces "Keep the floating panes for now" (look.md, 2026-11-26) for the new layout, once it is built. The mockups are redrawn this way before he answers the layout questions.

Redrawn this way on 2026-11-28: directions A, B and C and the guided view on the page, in light and dark; today's window is unchanged.
