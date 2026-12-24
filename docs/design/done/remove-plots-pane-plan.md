# Removing the Plots pane

Plan for taking the Plots pane out of the right column. Drawn on
2026-12-06; Juanjose answered Q821–Q826 the same day (below) and
approved the plan as a whole on 2026-12-07 (question 847), to be built
now. Its settled decisions (section 5) were written into
`docs/decisions/` that day. Drawings, light and dark:
[`ui/remove-plots-pane/remove-plots-pane-page.html`](../ui/remove-plots-pane/remove-plots-pane-page.html).
The page still shows every choice as it was asked; where it differs from
the answers, the answers win. Built on 2026-12-07, in the four steps of
section 6, each its own commit.

## What Juanjose asked (2026-12-06)

> 你认为右边栏的plots面板，有无必要？console和notebook里面都可以看图，也可以放大保存，感觉必要性不大

Is the right column's Plots pane needed? Plots already show in the
Console and in notebooks, where they can be zoomed and saved, so it
seems hardly needed. Offered three ways (keep it, keep it but stop
switching to it, remove it), he chose **remove, with a plan first**
(question 818).

## Juanjose's answers (2026-12-06)

- **Q821:** in a guided analysis with no agent signed in, the right
  column opens on the AI tab, which says how to sign in.
- **Q822:** Continue Without AI hides the right column; the title bar's
  button or ⌘I shows it again.
- **Q823:** Previous and Next in the plot window go through every plot
  of the plot's session, oldest to newest, with "3 of 12" in its title.
- **Q824:** a script run that draws a plot while the Console is folded
  unfolds the Console, so the plot shows.
- **Q825:** a plot made by a press on a Guide or Explore button opens in
  the plot window once drawn. Only a press does it: plots Sandhill or an
  agent draws on their own stay in the Console.
- **Q826:** Zoom and Copy on notebook and Quarto plots sit over the
  plot's top right corner while the pointer is on it, as the cell's own
  toolbar does.

On 2026-12-07 he approved the plan as a whole and asked for it to be
built now (question 847).

## In short

- **Plots goes.** A plot stays where it was drawn: under its Console run,
  under its notebook cell or Quarto chunk, in the card of the AI turn
  that made it, or in its Guide step. Each of those places opens it in
  the **plot window**, the zoom and save window Sandhill already has,
  which saves PNG, SVG and PDF at any size, with its recipe.
- **One thing has to come first.** Today a notebook's or Quarto
  document's plot has no Zoom or Copy of its own. The Console's plots
  have Zoom; notebook plots don't. A notebook plot can be zoomed or
  saved only through one of two General switches that start off: "Show
  their plots in Plots" copies it into Plots, and "Show their runs in the
  Console" shows its run, with Zoom, in the Console. So notebook and
  Quarto plots get Zoom and Copy, over the plot's corner while the
  pointer is on it, before Plots goes (question 826). `docs/design.md`
  said "a plot under a cell can be saved … or copied"; that was the
  older app, not true since the move to nsh, and was put right on
  2026-12-07.
- **The right column keeps the AI, the Viewer and Help.** It no longer
  switches by itself when a plot is drawn.
- **About 1,000 lines of the app go.** The daemon (the program that runs
  R and Python for Sandhill) keeps every plot as it does now; only its
  comments and one tool's description change.

## 1. What Plots does today, and where each plot goes after

**Plots today** (`app/src/panes/side/plots/`) is the right column's
second tab, with a chart icon. It holds up to 100 plots in one list
that scrolls, newest at the bottom (Juanjose, 2026-11-28, question 356).
Each plot is on a card: Zoom and Copy over it; the picture; under it,
where it came from (a file's name, an agent's name, or "Console"), how
long ago, and Export. The newest fills the pane. The row naming the pane
has a size menu (As drawn, the default since 2026-12-04; Fit to pane;
3.5 × 3 in; 7 × 5 in; Custom…) and Clear plots, asked in its row. When a
plot that belongs there is drawn, the right column switches to Plots,
with a dot on the AI tab while an agent works or waits.

**What gets into Plots today, and what it looks like after:**

| What drew the plot | Today | After |
| --- | --- | --- |
| Code typed in the Console | Shown under its run in the Console, with Zoom and **Send plot to Plots**. In Plots only when sent: one plot, or all of them from the Console's ⋯ menu, or every one with "Automatically send Console plots" (off at first, kept per device). | Unchanged in the Console. **Copy** takes Send's place beside Zoom. The ⋯ button goes with its two Plots items. |
| A script (`.R` or `.py`), a line or the whole file | Shown in the Console under its run, marked with the file's name, with Zoom and Send. Also put in Plots by itself, and the right column switches to Plots. | Shown in the Console, with Zoom and Copy. The Console starts folded in every window, and today a script's run leaves it folded, so the plot would be out of sight: **a script run that draws a plot unfolds the Console** (question 824). |
| A notebook cell or Quarto chunk | Shown under its cell, with **no Zoom or Copy**. In Plots only with General's "Show their plots in Plots" (off at first). In the Console only with "Show their runs in the Console" (off at first). | Shown under its cell, now **with Zoom and Copy** over its top right corner while the pointer is on it (question 826). A plot saved in the file from an earlier session opens in the plot window too, shown and saved as drawn. |
| An AI agent | Its turn's card shows the plots as small pictures; a click opens the plot window, found by its run in the project's sessions. A run in the Console shows there under the agent's name and reaches Plots only by sending or auto-send, as any Console run; code it runs in a script or a notebook cell follows those rows. A picture with no run behind it does nothing when clicked. | Unchanged, except that **a picture with no run behind it now opens too**, shown and saved as drawn. |
| The Guide's saved figures (`results/figures/`) | Thumbnails in the step; a click opens the plot window, saved as drawn (a PNG with no session behind it). Never in the Plots list. | Unchanged. |
| The Guide's draw buttons, Explore a Table's Make Plots and the pathway plot buttons | Sandhill runs the plot in the Console's session, under the name "Sandhill" and with no file. By the code's rule that makes it a Console run, so it reaches Plots only with auto-send on. The Guide's buttons then open the Plots tab, which by default doesn't get the new plot (read in the code; not run). The plot does show in the Console, which the guided layout keeps folded. | **A plot asked for by a press opens in the plot window once drawn** (question 825), and stays in the Console's history. Only the presses open it: the buttons that call `guide_show_plots()` today and Explore's Make Plots buttons (`quick/view/make.rs`). |
| Sandhill's own draws, and plots an agent asks Explore for | After Find Enriched Pathways, Sandhill draws the first result plot by itself (`quick_enrich`). An agent can ask for one of Explore's plots (`quick_make`), and its answer carries the numbers but no picture. Both are Console runs, so they reach Plots only with auto-send on. | They stay in the Console, with Zoom and Copy, and **never open the plot window by themselves**, so nothing pops up over the Guide after a pathway search or while an agent works. |
| The Guide's "Open Plots" (single-cell steps whose figures couldn't be shown) | Opens the Plots tab. | Becomes **Show in Console**: the Console unfolds, where the step's runs show their plots, each with Zoom and Copy. |
| Python's matplotlib (or any image R or Python shows) | Same as the place that ran it. | Same as the place that ran it. |
| Jobs (a script run in the background) | Never in Plots. A job is its own program; its pictures are files (an `Rplots.pdf`, a `savefig` PNG), seen in Files. | Unchanged: Files and its previews. |
| The cell map's Save as Figure | Not built yet. Planned (step 4 of `cell-map-plan.md`): R or Python draws the same view and the picture lands in Plots. | When built, the run shows in the Console like any run and **the picture opens in the plot window**, with its recipe, sizes, PDF and Save. The decisions say so since 2026-12-07; step 4 of the cell map plan follows when this is built. [Built 2026-12-24.] |

**What stays out of reach after?** Nothing. Every plot above has a place
where it is seen and a Zoom (or a click) that opens the plot window,
where it is saved and copied.

## 2. What stays

- **The plot window** (`docs/decisions/editor-and-kernels.md`, Plots),
  with everything in it. It moves by its title and resizes by any edge
  or corner, inside the window. Its settings column (shown or hidden
  from the title row and remembered on this Mac; General's "Show the
  settings column in plot windows" still sets how it starts) holds:
  Format (PNG, SVG, PDF), Size with its unit, Resolution, Size follows
  window, Rasterize for a PDF, Redraw preview, Save to with Choose…,
  File name, **Save recipe beside it** (off at first, remembered), and
  Save, which asks before replacing a file. A plot that can't be drawn
  again is saved as drawn, and says so.
- **Export** is the plot window's settings column and Save. The Export
  button went with Plots' cards; Zoom opens the same window.
- **Copy plot** moves from Plots' cards to three places: beside Zoom
  under a Console plot, beside Zoom over notebook and Quarto plots, and
  in the plot window's title row. An SVG is copied as a PNG, as today.
- **Previous and Next** in the plot window stay, but today they walk
  Plots' list. After, they go through every plot of the plot's session,
  oldest to newest, with "3 of 12" in the title (question 823). The
  daemon already keeps that list (its latest 100), so nothing new is
  stored.
- **The size choices.** As drawn, Fit to pane, 3.5 × 3 in, 7 × 5 in and
  Custom… only sized the newest plot in the pane, so they go with it.
  "As drawn" still holds in the plot window: it shows the picture its
  session drew unless Redraw preview is ticked, and Save draws it again
  at the size picked there.
- **What each project remembers on this Mac.** `plotSizing` holds two
  sizes for each project: the pane's (`mode`, `width`, `height`, `dpi`)
  and Export's (`unit`, `exportDpi`, `rasterize`, `exportFollow`,
  `widthIn`, `heightIn`). Only the pane's stop being written. Export keeps
  reading them, as today, when it has none of its own, so a project
  shown at 7 × 5 in still exports at 7 × 5 in the first time.
  `plotFolder` (where a project's plots are saved) and `plotRecipe` stay.
- **The daemon's list of plots** stays as it is (`session_plots`). The
  plot window finds plots in it, the message box's @ menu lists recent
  plots from it (its Plots group), and agents read it with `get_plots`.
- **The AI tab's dot** stays. It shows while the Viewer or Help is in
  front and an agent works or waits for you.

## 3. The right column after

- **Three icon tabs: the AI, the Viewer and Help** (`chat`, the eye and
  `help`), in Xcode's track, at the usual 3 of 10 of the window. The
  narrowest it can be dragged stays 240 points. No right tab has a row
  of tools under it any more.
- **An ordinary project, or a fresh one**, opens on the AI, as today.
- **A guided analysis** opens on the AI when an agent is signed in, as
  today. With none signed in it opened on Plots, the AI tab saying how
  to sign in (question 390). After, it opens on the AI tab, which says
  how to sign in (question 821). The code that switched the column from
  Plots to the AI once an agent signed in (question 394) has nothing
  left to do, and goes.
- **Continue Without AI** (in a guided analysis or an explored table,
  before the first message) put Plots in front and kept the column
  (question 393). After, it hides the right column; the title bar's
  button or ⌘I shows it again (question 822).
- **Nothing switches to a plot any more.** The column still turns to the
  Viewer for a web page, to Help for a help page, and to the AI for Ask
  AI, Fix and Explain, as today.

## 4. What goes from menus, buttons and settings

- **Menus and keyboard shortcuts:** none. No menu item or shortcut
  opens Plots today; the View menu's Right Panel (⌘I) stays. A
  double-click on an icon tab still fills the window, now with one of
  three tabs.
- **The Console:** "Send plot to Plots" under each plot (Copy takes its
  place); the ⋯ button "Console plot options" with "Send all plots to
  Plots" and "Automatically send Console plots" (the button held nothing
  else).
- **Plots' own row:** the size button and its menu, and Clear plots
  with its question "Clear plot history? Every plot in the list goes."
- **Settings → General → Notebooks and Quarto:** "Show their plots in
  Plots". "Show their runs in the Console" stays, and so does Plots and
  tables' "Show the settings column in plot windows".
- **The Guide:** "Show Plots" after a draw button (the plot window opens
  instead), and "Open Plots" (now Show in Console).
- **Saved on this Mac:** `consolePlots`, `sentConsolePlots` (a list of up
  to 3,000 plots sent by hand) and `notebookPlots` are no longer read,
  and a one-time clean-up takes them out of the settings file the first
  time Sandhill saves it. `plotSizing` keeps its entries (section 2).
- **Saved layouts.** Each project's panes are saved on this Mac with the
  right column's tab. Today a record that names a tab Sandhill doesn't
  know is thrown away whole, so the project would lose its widths too.
  A project saved on Plots therefore opens **on the AI, with everything
  else as saved**, as a project saved on Kernels opens on Files. A
  guided record from before 2026-11-29 that hid the right column opens
  once on the AI instead of once on Plots (question 396).
- **The check aid** (`SANDHILL_CHECKS`): `tab plots`, `plot-send`,
  `plot-sizing`, `plot-size-menu` and `plot-state` go; `plot-card`
  becomes `plot-open` (the newest plot of the Console), and the plot
  window's `plot-write`, `plot-step` and `plot-close` stay.
- **The `chart` icon** is drawn only by the Plots tab. It goes from
  `docs/design/ui/icons/catalog.json`, and the icons are generated again.

## 5. Settled decisions this changes

Written into `docs/decisions/` on 2026-12-07, when Juanjose approved the
plan (question 847), with his answers to Q821–Q826. Each line is quoted
as it stood, then as it reads now.

**`docs/decisions/editor-and-kernels.md`**

1. Its first line: "Settled decisions about the editor, notebooks,
   kernels, the Console, Plots, completion, Help and the data explorer."
   → "…the Console, plots and the plot window (no Plots pane since
   2026-12-07, question 847), completion…"
2. Kernels and the Console: "the Console's kernel picker and tools
   (restart, shut down, interrupt, ⋯)" → "…(restart, shut down,
   interrupt; the ⋯ that held Plots' two items went with Plots,
   Juanjose, 2026-12-07, question 847)".
3. The same section: "Runs from scripts and notebooks leave it as it
   is." → "Runs from notebooks leave it as it is, and so do runs from
   scripts unless they draw a plot: then it opens, so the plot shows
   (Juanjose, 2026-12-07, question 847, with question 824)."
4. Plots, its first bullet: "Plots is the right column's second tab
   (Juanjose's design for the window, 2026-11-28, question 324), one list
   that scrolls, newest at the bottom … A finished plot switches the right
   column to Plots, with a dot on the AI tab while an agent works or waits
   (question 356). The row naming Plots under the icon tabs keeps its
   tools (question 354)." → "There is no Plots pane (Juanjose,
   2026-12-06, question 818, and 2026-12-07, question 847;
   `docs/design/done/remove-plots-pane-plan.md`). A plot stays where it was
   drawn: under its Console run, its notebook cell or Quarto chunk, in the
   card of the AI turn that made it, or in its Guide step, and each place
   opens it in the plot window. This replaces the pane of 2026-11-28
   (questions 324, 354 and 356)."
5. Plots, its second bullet: "Console plots stay inline unless sent to
   Plots (per plot or all; auto-send is an opt-in switch). The plot zoom
   and save window …" → "Console plots stay inline, with Zoom and Copy
   under each. Notebook and Quarto plots have Zoom and Copy over their
   top right corner while the pointer is on them, as a cell's own
   toolbar (Juanjose, 2026-12-07, question 847, with question 826).
   Previous and Next in the plot window go through every plot of the
   plot's session, oldest to newest (question 823); a picture with no
   session behind it is shown and saved as drawn. A plot made by a press
   on a Guide or Explore button opens in the plot window once drawn;
   plots Sandhill or an agent draws on their own stay in the Console
   (question 825). The plot zoom and save window …" (the rest unchanged).
6. Plots, the 2026-12-04 bullet: "The Plots pane shows each plot as it
   was drawn by default, without drawing it again … The zoom card and
   Save/Export still draw the plot again at the size picked there." →
   "The plot window shows a plot as its session drew it unless Redraw
   preview is ticked; Save draws it again at the size picked there
   (Juanjose, 2026-12-04: the Plots pane's As drawn, which went with the
   pane on 2026-12-07, question 847)."
7. Plots, its last bullet: "Plots holds the pictures R and Python draw.
   A cell map is not a plot and is never kept in Plots; a figure saved
   from one is drawn by R or Python and lands here like any plot
   (Juanjose, 2026-12-04; see Cell map)." → "A cell map is not a plot; a
   figure saved from one is drawn by R or Python, shows in the Console
   like any run, and opens in the plot window (Juanjose, 2026-12-04, and
   2026-12-07, question 847; see Cell map)."
8. Cell map, Figures: "Save as Figure asks R or Python to draw the same
   view; it lands in Plots." → "…the same view; it shows in the Console
   like any run and opens in the plot window (Juanjose, 2026-12-07,
   question 847)."

**`docs/decisions/window.md`**

9. Layout: "Right: the AI, Plots, the Viewer and Help as icon tabs
   (question 324). A pane with tools (Files, Git, Packages, Plots) keeps
   them in a row under the icon tabs that names the pane (question 354)."
   → "Right: the AI, the Viewer and Help as icon tabs (question 324;
   Plots was the second until Juanjose removed it, 2026-12-07, question
   847). A pane with tools (Files, Git, Packages) keeps them in a row
   under the icon tabs that names the pane (question 354)."
10. Settings, General: "notebooks' runs in the Console and plots in
    Plots," → "notebooks' runs in the Console (and their plots in Plots
    until 2026-12-07, question 847),".
11. The guided layout: "The right column opens on the AI when an agent is
    signed in, and anyway, on Plots, when none is, the AI tab saying how
    to sign in (Juanjose, 2026-11-29, question 390, …). A sign-in not yet
    checked counts as signed out (question 395). The first time the
    project opens, the column switches from Plots to the AI by itself when
    an agent signs in, until the user picks another tab or hides the
    column (question 394)." → "The right column opens on the AI, which
    says how to sign in while no agent is (Juanjose, 2026-11-29, question
    390, …; on the AI since 2026-12-07, question 847, with question 821,
    when Plots went; its words in `agents.md`, question 392). A sign-in
    not yet checked counts as signed out (question 395). The switch from
    Plots to the AI when an agent signed in (question 394) went with
    Plots."
12. "Guided analyses saved under the old rule, with the right column
    hidden, open once on Plots; after that the user's own choice is kept
    (Juanjose, 2026-11-29, question 396)." → "…open once on the AI (on
    Plots until 2026-12-07); after that the user's own choice is kept
    (Juanjose, 2026-11-29, question 396). A project saved on Plots opens
    on the AI, with the rest as saved (Juanjose, 2026-12-07, question
    847)."
13. Explore: "since 2026-11-29 the right column shows anyway, on Plots
    while none is signed in" → "since 2026-11-29 the right column shows
    anyway, on the AI saying how to sign in while none is signed in (on
    Plots until 2026-12-07, question 847; …)".

**`docs/decisions/agents.md`**

14. Conversations: "beside Plots, the Viewer and Help" → "beside the
    Viewer and Help (and Plots until 2026-12-07, question 847)".
15. The same bullet: "In a guided analysis with no agent signed in, the
    right column opens on Plots and the AI tab says how to sign in
    (Juanjose, 2026-11-29, question 390; `window.md`)" → "…the right
    column opens on the AI tab, which says how to sign in (Juanjose,
    2026-11-29, question 390; on the AI tab since 2026-12-07, question
    847, with question 821; `window.md`)".
16. "Continue Without AI puts Plots in front and keeps the right column
    (Juanjose, 2026-11-29, question 393, …)" → "Continue Without AI hides
    the right column; the title bar's button or ⌘I shows it again
    (Juanjose, 2026-12-07, question 847, with question 822). From
    2026-11-29 to 2026-12-07 it put Plots in front and kept the column
    (question 393, …)".
17. The agent's work: "a click on a plot opens it, a click on a file
    shows its changes." → "a click on a plot opens it in the plot window
    (as drawn when no session has it; Juanjose, 2026-12-07, question
    847), a click on a file shows its changes."
18. Exploring tables: "A plot made with the agent's own code is marked as
    such in Plots and in the default export name." → "…is marked as such
    in the plot window's title and in the default export name (in Plots
    until 2026-12-07, question 847)."

**`docs/decisions/look.md`**

19. "Escape is Cancel (Jobs, Plots, Usage, Kernels' "didn't stop", …)" →
    "Escape is Cancel (Jobs, Usage, Kernels' "didn't stop", …, 2026-11-26;
    Plots' question went with Plots, 2026-12-07, question 847)".
20. Icons: "the AI `chat`, Plots Lucide's chart (`chart`, new to the set),
    the Viewer the eye (`viewer`) and Help `help`" → "the AI `chat`, the
    Viewer the eye (`viewer`) and Help `help`; Plots had Lucide's chart
    (`chart`) until it went (2026-12-07, question 847)".

Also on 2026-12-07: `docs/design.md`'s sentence that a plot under a cell
"can be saved … or copied", wrong since the move to nsh, now says it has
had no Zoom or Copy since then and that this plan gives it both; and the
plan joined `CLAUDE.md`'s list of design docs, where
`editor-and-kernels.md` is now about "plots and the plot window".

The other words follow once it is built: `docs/design.md` gets a dated
note; `docs/protocol.md`'s `session_plots` is "for the plot window, the @
menu and agents" instead of "for the Plots pane"; step 4 of
`docs/design/done/cell-map-plan.md`; and the daemon's comments and
`get_plots`' description ("as the Plots pane shows them").
`docs/decisions/devices.md` is unchanged: its "Keep the plots and steps
from <table>?" is about keeping an explored table.

## 6. The code, the tests and the steps

**What goes** (about 1,000 lines; moving the plot window doesn't count):

| Where | What | About |
| --- | --- | --- |
| `app/src/panes/side/plots/fit.rs` | The pane's sizes and redrawing at its size, with its tests | 276 (all) |
| `app/src/panes/side/plots/ui.rs` | The pane, its cards, the size menu, Custom…, Clear | 350 of 1,006 |
| `app/src/panes/side/plots/mod.rs` | The list, Send, auto-send, the sent list, reading the history, the size checks | 200 of 655 |
| `app/src/panes/bottom/console.rs` | The ⋯ menu and Send | 35 |
| `app/src/panes/side/mod.rs`, `side/checks.rs` | Binding Plots to the Console's kernel, its check commands | 40 |
| `app/src/layout.rs`, `panes.rs`, `window.rs`, `checks.rs` | The Plots tab | 15 |
| `app/src/guide/layout.rs`, `guide/mod.rs` | Opening on Plots, following the sign-in, with their tests | 60 |
| `app/src/quick/guided/view.rs`, `quick/view/pathways.rs`, `agents/view.rs` | Show Plots, Open Plots, Continue Without AI's Plots | 20 |
| `app/src/welcome/general.rs`, `settings.rs` | General's notebook plots switch | 10 |

**What moves:** the plot window (`save.rs`, 696 lines, and about 650
lines of `ui.rs` and 450 of `mod.rs`) moves to `app/src/plot_window/`,
reached as `wb.plot_window` instead of `wb.side.plots`.

**What is added** (about 200 lines):
- Zoom and Copy on notebook and Quarto plots, over the plot's top right
  corner while the pointer is on it (Q826). Sandhill remembers which
  session ran a cell but not which run, so the plot window finds the
  plot in that session's list by its picture; it can then be drawn
  again at any size, as PDF and SVG too. Only a plot kept in the file,
  with no live session behind it, is shown and saved as drawn.
- Copy beside Zoom in the Console, and in the plot window's title row.
- Opening any picture with no session behind it as drawn (PNG, JPEG, GIF
  or SVG, not only a Guide's PNG).
- Previous and Next over the session's plots (Q823); the plot window
  after a press on a Guide or Explore button (Q825); the Console
  unfolding for a script's plot (Q824); reading `plots` in saved
  layouts; the one-time settings clean-up.

**Tests.**
- `app/tests/headless.rs`: its Plots part (about 70 lines: Send, the size
  menu, Zoom from a card, Send all, the list) becomes Zoom and Save from
  the Console, Copy, and Zoom on a notebook plot. It keeps its made-up
  pictures (a black and a white rectangle), so no data is involved.
- `app/tests/guided.rs`, `guided_signed_in.rs`, `agents.rs`,
  `window_frame.rs`: where they press `tab-plots` as "another tab", they
  press `tab-viewer`; a guided analysis with no agent opens on the AI
  with its sign-in line.
- `app/src/guide/layout.rs`: the tests that open on Plots change, and a
  new one checks that a project saved on Plots opens on the AI with the
  rest kept. Saved layouts are a format Sandhill reads, so they also get
  a **property test** (CLAUDE.md, 2026-12-05): any record of any version,
  with any right tab including `plots`, reads into a tab that exists, and
  keeps its columns, widths and Console as saved.
- The daemon's tests don't change (`crates/daemon/tests/plots.rs` keeps
  checking `session_plots` and redrawing with real kernels); only their
  comments that name the pane.

**How it is built, in four steps**, each its own commit:
1. **Move the plot window out of Plots.** Nothing changes on screen.
   Every place that opens it calls `wb.plot_window`.
2. **Give every plot its way in.** Zoom and Copy on notebook and Quarto
   plots (Q826), Copy in the Console and the plot window, pictures with
   no session, Previous and Next (Q823), the Guide's and Explore's
   buttons (Q825), scripts' plots (Q824), Show in Console. Plots is still
   there, so the two can be compared.
3. **Take Plots out.** The tab, its list and row, Send and the ⋯ menu,
   General's switch, the switch to Plots, the guided layout and Continue
   Without AI (Q821, Q822), saved layouts, the settings clean-up, the
   check commands, the `chart` icon; the tests above.
4. **The words.** `docs/design.md`'s dated note, `docs/protocol.md`,
   step 4 of the cell map plan, the daemon's comments and `get_plots`'
   description. The decisions of section 5, `docs/design.md`'s line about
   plots under cells and `CLAUDE.md`'s list were written with the
   approval, on 2026-12-07.

**Checks** after each step: `cargo fmt`, `cargo clippy --all-targets --
-D warnings` and `cargo test` in `app/`, with the screen tests above
using the test Python; after step 4 also the workspace's `cargo fmt`,
`cargo clippy --workspace --all-targets -- -D warnings` and `cargo test
--workspace`. Any check on real data uses human data only. No Mac app is
built unless Juanjose asks, and nothing is pushed until he says.

## 7. What a user loses, and the risks

- **One place with every plot of a session.** Plots kept every plot that
  belonged there in one list, in order, to scroll back through and
  compare. After, a plot is where it was drawn. Previous and Next in
  the plot window go through the session's plots in order (Q823), the @
  menu still lists recent plots, and agents still read them; but there
  is no list to scroll, and no two plots side by side.
- **A big picture beside the code.** A script's plot filled the right
  column beside the editor. After, it shows in the Console under the
  editor (about a third of the middle column's height) or, larger, in
  the plot window over the window.
- **Habits.** Someone who turned on auto-send, or "Show their plots in
  Plots", finds those switches gone and their plots in the Console or
  under their cells.
- **The plot window after each press** on a Guide or Explore button
  that draws (Q825) covers the Guide until it is closed.
- **The Console unfolding for a script's plot** (Q824) takes about a
  third of the middle column from the editor until it is folded again.
  A long script that draws twenty plots unfolds it once and leaves its
  twenty plots there, in order.
- **Check scripts** that press `tab-plots` or use `plot-send` stop
  working until changed (section 4).
- **Nothing on disk is lost.** The daemon's journal keeps every plot as
  it did; saved figures, recipes and exported files are untouched.
- **Found while reading the code** (not run, as only reading was asked):
  the Guide's draw buttons and Explore a Table's Make Plots open Plots,
  but by the code's rule their plots reach it only with auto-send on, so
  by default the new plot shows only in the folded Console. This plan
  gives those plots the plot window instead.
