# Welcome moves into the main window

Juanjose, 2026-11-30. Status: approved by Juanjose on 2026-11-30 with his
answers to questions 428 to 436 (below, "His answers to the open
questions"); built in the six stages below, the last on 2026-12-01, and
moved to `docs/design/done/`. The settled decisions it replaced (below,
"Settled decisions it replaces") are rewritten in `docs/decisions/`,
which win where this plan differs.

The drawings, in Light and Dark, with the questions:
[docs/design/ui/welcome-move/plan-page.html](../ui/welcome-move/plan-page.html).

## Why

Juanjose, 2026-11-30: "I'm thinking to move some things from welcome to
the main window. The well come will become the setting window. The
default startup window will be the main window."

## His answers so far (2026-11-30)

1. **At start**, Sandhill opens the main window and reopens the projects
   that were open at the last quit. A first start, or a quit with no
   project open, shows a new **Start page**.
2. **Recent projects and Start an Analysis** live in the main window in
   two places: a Start page in the middle column, shown when no project is
   open (Recent on one side, Start an Analysis and Open Folder… on the
   other), and a list under the title bar's `+` (Recent projects, Start an
   Analysis… and Open Folder…), without leaving the open project. Today
   `+` brings Welcome up.
3. **Devices are split.** Switching device and Connect to Server… go in
   the This Mac menu, which already has the usage rings, switching,
   Restart and Disconnect. Each device's own page (rename, install, its
   projects) goes in the Settings window.
4. **Closing the last main window quits**, with today's question about
   running kernels and jobs. Closing the last project first shows the
   Start page, so quitting is never by accident. Closing the Settings
   window never quits.

He also accepted the coordinator's placement: Recent (Pinned, Open,
Running, Opened before), Start an Analysis (the guides, Explore a Table),
Open Folder… and folders dragged from Finder go to the main window; R and
Python goes to the Settings window, still opened from the main window's
links; General, Agents (with Skills, Connectors and Usage), Resources and
Storage, and Trusted Folders stay as they are, in the Settings window,
which ⌘, and Sandhill → Settings… open; the ☰ menu's Welcome row becomes
Settings…; project settings stay with each project.

## His answers to the open questions (2026-11-30)

He approved the plan with these answers, each the proposed one:

- **Q428**: the Start page uses the **whole window**; the side columns
  step aside until a project opens.
- **Q429**: **Start on the left**, Recent on the right.
- **Q430**: **the crane**, "Sandhill" and the version above Start an
  Analysis.
- **Q431**: at the first start, a **"Set up R and Python" row on the Start
  page**, opening Settings on step 1; the Settings window doesn't open by
  itself.
- **Q432**: the `+` list's project rows **only open** (no pin, ⋯ or ×);
  those stay on the Start page and in Settings.
- **Q433**: Start an Analysis… while a project is open opens a **Start
  tab** after the device's projects, which becomes the analysis.
- **Q434**: **one main window**; Window → New Window goes.
- **Q435**: server projects whose device has Connect automatically off
  **reopen as tabs, waiting**, and connect only when that device is chosen
  (or its Connect is pressed).
- **Q436**: the plan is **approved**, with its new words.

Not one of his answers: the drawings he approved give the Start page's
boxes and choices a stronger hairline in Dark (#333333 for look.rs's
#262626), which the plan left for him to judge; it is built as drawn
(`look::start_line`) until he says otherwise.

After seeing stage 2 (2026-11-30):

- **Q437**: the Start page's Open Folder… and Set Up… use **the main
  window's own Button** (`window::button`), as the rest of the main window
  and the UI rules do, not Welcome's (stage 2 had Welcome's 29- and
  25-point buttons, as first drawn).
- **Q438**: **every step** after "What do you have?" takes the page's full
  width (up to 720, Recent stepping aside until its Back), as stage 2
  built it.
- **Q439**: build stage 3.

After seeing stage 3 (2026-11-30):

- **Q441**: when the last project on a device closes while another
  device still has projects open, **a project on another device comes
  forward**, as stage 3 built it and as "Closing a project" below says.
  The Start page shows by itself only when nothing at all is open in the
  window, or when the This Mac menu switches to a device with nothing
  open. The Start page section said "when the last project on that device
  closes"; it is corrected to agree.
- **Q442**: build stage 4, as "Starting, closing and quitting" says.

After seeing stage 4 (2026-11-30):

- **Q445**: projects on a server Sandhill was uninstalled from **stay in
  the saved list and show in Recent**, as "Server projects at start"
  says ("They stay first in Recent"): the first save at start no longer
  drops them. Pressing one opens that server's page (in Welcome until
  stage 5, then in Settings), where Sandhill can be installed again; it
  never connects by itself, since connecting would install Sandhill there
  again. They are still left out of the reopen at start.
- **Q446**: last time's projects reopened at start each come back **with
  the files and tabs they had at the quit**, as reopening a project from
  Recent already promises ("Reopening it reattaches to them and restores
  your tabs").
- **Q447**: build stage 5, as "The Settings window" and stage 5 say, and
  finish what earlier stages left: the File menu's Start an Analysis… and
  Connect to Server…, and the Guide's Start Again opening a Start tab
  instead of Welcome.

After seeing stage 5 (2026-12-01):

- **Q450**: when Recent lists some projects of devices that aren't
  connected (those open at the last quit on a server Sandhill was
  uninstalled from, question 445), the line under the rows reads **"Other
  projects on 2 devices that aren't connected are not shown."** (the
  count as before); otherwise it stays as it was.
- **Q451**: do stage 6: the settled decisions rewritten, `CLAUDE.md`'s
  lines the move made wrong fixed, and this plan moved to
  `docs/design/done/`.

## In short

- Sandhill starts on the **main window**. It brings back last time's
  projects, or shows the **Start page** when there were none.
- The **Start page** is what the main window shows while no project is
  open on the device in front: Start an Analysis and Open Folder… on one
  side, Recent on the other. It is drawn on the middle column's surface.
- The title bar's **`+`** opens a small list: Recent projects, then Start
  an Analysis… and Open Folder….
- The **This Mac menu** lists every device to switch to, then Connect to
  Server…, then what it has today.
- **Welcome becomes the Settings window**: General, Agents, R and Python,
  Resources and Storage, Trusted Folders, then Devices (each device's page
  and Connect to Server…). It opens with ⌘, and never quits Sandhill.
- **Closing the main window quits** (asking as ⌘Q does), and remembers its
  projects for next time. Closing the last project shows the Start page.

## Where every part of Welcome goes

### Welcome's sidebar, row by row

| Welcome today | Its new home |
|---|---|
| Start → **Recent** | The main window's Start page (Recent side) and the `+` list. |
| Start → **Start an Analysis** (and Explore a Table, which it opens) | The Start page (Start side); from the `+` list while a project is open, a Start tab (question 433). |
| Start → **R and Python** | Settings window, its own row. |
| Devices → **each device's page** | Settings window, under Devices. |
| Devices → **Connect to Server…** | The This Mac menu, and Settings → Devices (both open the same card). |
| Settings → **General** | Settings window, first row; ⌘, opens it. |
| Settings → **Agents** (Skills, Connectors, Usage as tabs) | Settings window, unchanged. |
| Settings → **Resources and Storage** (Sandhill's Files from it) | Settings window, unchanged. |
| Settings → **Trusted Folders** | Settings window, unchanged. |

### Recent, in detail

Everything Recent does today stays; it is drawn in the main window
instead.

- **Groups and order**: the tables you explored first ("Tables you
  explored"), then Pinned, Open, Running and Opened before (the newest
  eight), each project once, in the first group that has it; projects
  open at the last quit first in their groups. The head line stays:
  "Recent" and "2 open · 1 running · 1 pinned · 1 table explored", or
  "Nothing open, running, pinned or explored yet".
- **Every device**: Recent lists the projects of every connected device,
  each row naming its device, as today. Projects on devices that aren't
  connected are left out with today's line ("Projects on 1 device that
  isn't connected are not shown.").
- **A row**: the project's picture, its name over its device and folder,
  the live status words, then ⋯ and the star, and × under the pointer
  (always when its folder is gone). A press opens the project, bringing
  its device to the front of the main window; an open one comes forward.
- **The live status words**, unchanged: "Codex waiting for you" with the
  waiting mark, "Claude Code working", "Codex ready", "R and Python
  running", "Open", "opened today", "opened yesterday", "opened 3 days
  ago" or the date, "Folder not found"; a full pipeline's "Full pipeline:
  4 of 12 samples", "Counts ready", "Stopped: no space left", "Stopped: 3
  of 12 done"; single-cell reads' "Counting: library 2 of 4", "Cells
  ready · 4 samples · 12,345 cells", "Check the reads", "Stopped · 2 of 4
  libraries counted". They come from Sandhill's link to each device, which
  moves out of the Welcome window (stage 1).
- **The ⋯ menu** (also on right-click), unchanged and the same wherever a
  project row is (the Start page, the Start tab, a device's page in
  Settings): Save All Files, Stop All Kernels (asked first), Close
  Project, then Change Icon…, Reveal in Finder (projects on this Mac),
  Remove from Recent (closing an open project first, asked) and Delete
  Folder… (asked in the row: "Delete gbm?", "It goes to the Trash, with
  everything in it.", Cancel before the red Delete; not offered while
  kernels run, nor for the home folder or a folder holding it). Pin is the
  row's star, not a menu item, as today.
- **Empty**: with nothing to list, the Recent side says today's "Nothing
  here yet" and "Tables you explore, and projects you open, pin or run,
  show here." Its two buttons go, because Start an Analysis and Open
  Folder… are beside it on the same page.
- **Under the list**, today's footnote stays: "Kernels keep running after
  you close a project. Reopening it reattaches to them and restores your
  tabs."
- **Problems** (a folder that couldn't open, a row that couldn't be
  removed) show as today's red line under the list.

### Start an Analysis, in detail

- The Start side of the Start page begins with Start an Analysis: its
  title and line ("Sandhill guides you through it step by step…"), "What
  do you have?" and its choices: Data from my own experiment, A table
  someone gave me (Explore a Table), A study in GEO.
- **A project folder** is the same as Open Folder…, which sits under the
  choices on the same side ("Open Folder…" and "or drag folders here from
  Finder"), so that choice goes from the question. This changes the
  settled list of choices (below).
- Each choice continues where it was picked: the Start side's room grows
  to the page's width for every step after "What do you have?" (its own
  data's steps, GEO's, Explore a Table; question 438), as Welcome's page
  column does today, with the step's own Back. A study's lookup, downloads and checks keep running
  while another project is in front.
- What it makes opens as today: a guided analysis or an explored table
  opens as a project in the main window, in the guided layout, in the
  Start page's place.
- "This Mac needs a few things before an analysis can run." with Open R
  and Python stays, and opens Settings → R and Python on This Mac.
- The Guide's "Start Again in R…" and its Start Again link open Start an
  Analysis in the main window (a Start tab) instead of Welcome.

### R and Python

A row of the Settings window, after Agents. Every link that opens it
today opens it there, on the device the link speaks of (the device rule,
below). Its own words naming Welcome change ("You can also set up later
from R and Python in Settings.").

The first-run set-up (today: the first time Sandhill runs, Welcome opens
R and Python's three steps) moves with it. As Juanjose answered question
431: the Start page shows today's row "Set up R and Python"
/ "Choose where they come from and which kits to install." with Set Up…,
which opens the Settings window on step 1. The row stays until a choice is
made (Set up later included).

The line about an install cut off part way ("… stopped part way." with
Open R and Python, today at the top of Welcome's pages other than R and
Python) shows at the top of the Start page; R and Python itself still
offers to finish or undo it.

### Devices

- **Switching device** and **Connect to Server…** go in the This Mac menu
  (below).
- **Each device's page** goes in the Settings window, under a Devices
  heading: its name and state ("Connected · 3 projects · 2 kernels
  running"), Connect or Disconnect for a server, Connect automatically, its
  projects (with the same rows and ⋯ menu as Recent, pinned first), Open
  Folder… (opening in the main window, on that device) and, on This Mac,
  "or drag folders here from Finder". Double-click renames, as today; its
  right-click menu stays: Rename…, Connect or Disconnect, Remove from
  List.
- **Renaming** stays this Mac's setting, never written to the device.
- **Install**: Connect on a server's page still installs Sandhill there
  the first time, and again after an uninstall ("Use Connect to install
  Sandhill on this server again.").
- **Disconnect** on a server's page drops Sandhill's link to it; work on
  the server keeps running. It is still refused while a project on it is
  open, with new words: "Close projects on this server before
  disconnecting." (today "…before disconnecting Welcome.").

### The device rule

Unchanged, with Settings in Welcome's place: every Settings page about one
device (Agents and its tabs, R and Python, Sandhill's Files) shows the same
device tabs and the device chosen in Settings; choosing one there chooses
it for all of them and connects it, never a server Sandhill was
uninstalled from or one under maintenance. A link from a project window or
its AI pane brings that window's device; Explore a Table's and Start an
Analysis's links bring This Mac. While something runs in R and Python on
one device, that page stays on it.

The device chosen in Settings and the device in front of the main window
stay separate, as Welcome's and the main window's are today.

### Welcome's own parts

| Part | Where it goes |
|---|---|
| The crane, version and "Elegance in discovery." at the sidebar's foot | Stays at the foot of the Settings window's sidebar; the Start page shows it too, above Start an Analysis (question 430). |
| The title strip's theme button | Stays in the Settings window. |
| Connect to Server card | Shown over whichever window asked (the main window from the This Mac menu; the Settings window from Devices). |
| Rename card, Change Icon card | Over the window whose row asked. |
| "Open Folder on lab" while lab connects | Over the main window (Open Folder… on a server still connecting). |
| Sandhill's folder chooser for servers | Over the main window, where the folder opens. |
| Folders dragged from Finder | Dropped anywhere on the main window, they open as projects on this Mac. Files dropped on the Start page open in Explore a Table, as on Welcome today. Inside a project, a drop on its Files pane keeps today's meaning. |
| The quit question | In the main window, always there while Sandhill runs. |

### Links in a project window that open Welcome today

Every one opens the Settings window instead, on the same page and device,
except those about projects, which stay in the main window.

| Where | What it says | Today | New |
|---|---|---|---|
| Title bar | `+` ("Open a project") | Welcome, on the device's page | The `+` list |
| ☰ menu | Welcome | Welcome | Settings… (General) |
| Sandhill menu, ⌘, | Settings… | Welcome → General | Settings → General |
| Window menu | New Window | Welcome | Goes: one main window (question 434) |
| This Mac menu | Open on Another Device… | Welcome, on the device's page | Replaced by the device list and Connect to Server… |
| This Mac menu | Manage resources and storage… | Welcome → Resources and Storage, the device ticked | Settings → Resources and Storage, the device ticked |
| Kernel picker with no kernels | Open R and Python… | Welcome → R and Python, the window's device | Settings → R and Python, same device |
| A cell's, the Console's or a job's lock note | Open R and Python | Welcome → R and Python, the window's device | Settings, same |
| Explore a Table's card | Open R and Python; Set Up an AI Helper… | Welcome → R and Python; → Agents (This Mac) | Settings, same pages |
| The Guide (bulk, single-cell in Python, reads, full pipeline) | Open R and Python; Check and Repair | Welcome → R and Python, the project's device | Settings, same |
| The Guide's reads and pipeline | Free Up Space | Welcome → Resources and Storage | Settings, same |
| The Guide's reads | Use a Server… | Welcome, with Connect to Server open | The Connect to Server card over the main window |
| The Guide | Start Again (in a new analysis) | Welcome → Start an Analysis | A Start tab in the main window |
| Packages pane, install failures | Free Up Space | Welcome → Resources and Storage | Settings, same |
| Missing-packages bar | Free Up Space | Welcome → Resources and Storage | Settings, same |
| AI pane | Open Agents (signed out, or the agent not installed) | Welcome → Agents, the window's device | Settings → Agents, same |
| AI pane's model popup | Manage Accounts… | Welcome → Agents | Settings → Agents |
| AI pane's usage line | (the line itself) | Welcome → Agents → Usage | Settings → Agents → Usage |
| Last project closing | (closing) | Welcome comes back | The Start page |
| Quit question with no main window | (⌘Q) | Shown in Welcome | Always in the main window |
| Dock icon | (click) | Main window, else Welcome | Main window |

## The Start page

- **When it shows**: by itself only when nothing at all is open in the
  main window: at a first start, after a quit with no project open, and
  when the last project in the window closes. Otherwise when the This Mac
  menu switches to a device with no project open. When the last project
  on a device closes while another device still has projects open, one of
  those comes forward instead (question 441, "Closing a project" below).
  A project opened from it takes its place.
- **Its place** (question 428, answered A): the whole window below the
  title bar, on the middle column's surface (white in Light, #1E1E1E in
  Dark). The side columns step aside while it shows, since what they hold
  belongs to a project; they come back as they were when a project opens.
- **Two sides** (question 429, answered: Start on the left, Recent on the
  right): Start is 380 points wide and Recent takes the rest, up to 640;
  the two sit centred with 40 points between them. Below 900 points of
  window width they stack, Start above Recent.
- **The Start side**: the crane, "Sandhill" and the version (question
  430), then Start an Analysis with its line and three
  choices, then Open Folder… and "or drag folders here from Finder" (this
  Mac only). On a server, Open Folder… opens Sandhill's chooser on that
  server, titled "Open Folder on lab", as today. Before the first set-up,
  the R and Python row (question 431). Its buttons are the main window's
  own (question 437).
- **The Recent side**: Recent as described above, every device's projects.
- **Headings** at the title size (17, semibold), not Welcome's 26-point
  bold page titles: the main window has no page titles elsewhere.
- **The title bar** while it shows: the window's buttons, the device's
  capsule right after them (where the sidebar button stands in a project,
  since there is no left column to sit over), the Start tab and the device's
  project capsules when a project is also open, and the ☰ button at the
  right. The `+`, the column buttons and search are hidden while the Start
  page is alone (the page is itself the list, and there are no columns or
  files). The title bar's colour is the middle column's surface across.
- **The Start tab** (question 433, answered A): while a project is open,
  `+` → Start an Analysis… opens the Start page as a tab after the
  device's projects: a capsule with the house and "Start", picked, with
  its ×. At most one per device. Opening a project or making an analysis
  in it turns it into that project; its × goes back to the project used
  last. When it is alone (no project open on the device) no capsule is
  drawn: the page is all there is.
- **Keys**: ⌘O is Open Folder… on the device in front; ⌘W closes the
  Start tab when it stands beside projects, and does nothing on the Start
  page alone; Escape closes a question asked in a row.

## The `+` list

- **What**: a menu on the floating surface under the title bar's `+`,
  380 points wide, opening with the menus' short fade and grow; a press
  outside, Escape, or `+` again closes it.
- **Recent**, under a "Recent" heading: the same projects and order as
  the Start page's Recent, without those already open on the device in
  front (they are its capsules). About ten rows show; more scroll. A row:
  the project's picture, its name, its device when it isn't the one in
  front, and the live status words at the right (with the waiting mark).
  Rows only open (question 432): pin, ⋯, × and Delete stay on the Start
  page and in Settings.
- **Then**: Start an Analysis… (opens the Start tab, question 433) and
  Open Folder… ⌘O (on the device in front; on a server Sandhill's
  chooser).
- **A press on a row** opens the project: on another device, that device
  comes to the front (connecting it first if needed), as a press in Recent
  does today.
- **Empty**: with nothing recent, only Start an Analysis… and Open
  Folder….
- **Keys**: ↑ and ↓ move, Return opens.

## The This Mac menu

The device capsule's menu (`app/src/device_menu.rs`), also opened by the
☰ menu's device row. Its order stays, rings first, and it gains Welcome's
devices:

1. **Usage**: the rings, as today (while connected).
2. **Devices** (heading): every device, This Mac first, then each saved
   server, A to Z (no longer only those with open projects). A row: the
   device's logo, its name, then "· 2 projects" when projects are open
   there, or its state when it isn't connected ("Not connected",
   "Connecting…", "Connection failed"); the attention dot when one of its
   projects needs you; the device in front ticked.
   - **Choosing a device** brings back its project used last; a device
     with no project open shows its Start page. A server not connected is
     connected first, its row saying "Connecting…"; never a server Sandhill
     was uninstalled from or one under maintenance: their rows open the
     device's page in Settings, where Connect does that on purpose.
3. **Connect to Server…** (in the place of "Open on Another Device…"):
   the Connect to Server card over the main window. Once the server
   answers, it joins the list and comes to the front, on its Start page.
4. Then as today: the device in front with its state and grey line, its
   kernels, then Restart sandhilld (this Mac), Connect, Reconnect or
   Disconnect, Manage resources and storage…, Open the sandhilld log, and
   Sandhill's version.
   - **Connect, Reconnect and Disconnect** act as today on the project in
     front's link; with no project open on the device (its Start page) they
     act on Sandhill's link to it, which Recent and the Start page read.

It stays 420 points wide; with many servers the device rows scroll, about
six showing, as the kernels do.

## The Settings window

- **What**: today's Welcome window, renamed. Its title, which the Window
  menu and Mission Control show, is "Settings" (today "Welcome to
  Sandhill").
- **Its sidebar**, eight rows with two devices (Welcome has ten):
  - General, Agents, R and Python, Resources and Storage, Trusted Folders
    (no heading);
  - **Devices**: This Mac, each server, Connect to Server….
  - The crane, version and line at its foot, as today. Agents keeps its
    tabs (Skills, Connectors, Usage) and Resources and Storage still opens
    Sandhill's Files, each keeping its row selected.
- **Its size**: as Welcome's: as wide as its sidebar and widest page (1036
  points), half the display's height, at least 800 × 600. It opens on the
  screen of the Sandhill window used last, centred, and keeps its look
  (Welcome's glass sidebar and solid page).
- **How it opens**: ⌘, and Sandhill → Settings… (on General); the ☰
  menu's Settings…; every link above, on its page and device. Opening it
  again brings it forward, on the page asked for.
- **It never quits Sandhill**: its red button and ⇧⌘W hide it, and
  whatever it was doing (an install, Resources' stop or clean, an
  uninstall's report, a sign-in) goes on, as when Welcome hides today. The
  quit question is never asked from it.
- **Its own menus** while it is in front: Sandhill (as the main window's),
  File (Open Folder… on the device chosen in Settings, opening in the main
  window; Connect to Server…; Close Window, which hides it), Edit and
  Window.

## Starting, closing and quitting

- **At start**: Sandhill opens the main window only. It reopens the
  projects open at the last quit, each on its device, the one in front at
  quit in front again (Sandhill already saves this list as projects open
  and close). A first start, or a quit with no project open, shows the
  Start page. A folder named on the command line opens as well, in front.
- **Server projects at start**:
  - Each reopened project connects to its device as a project does today;
    one whose device doesn't answer stays, its device capsule's dot red
    and the This Mac menu offering Connect.
  - Projects on a server Sandhill was uninstalled from, or one under
    maintenance, are never reopened by themselves: connecting would install
    Sandhill there again. They stay in the saved list and first in Recent;
    a press opens the server's page, never connecting (question 445).
  - Each reopened project comes back with the files and tabs it had at
    the quit (question 446).
  - A server with Connect automatically off: question 435 (answered A:
    its projects come back as tabs, but connect only when that device is
    chosen in the This Mac menu or its Connect is pressed).
  - A folder that was Restricted stays Restricted.
- **Closing a project** (its ×, the ☰ menu's Close project, a row's Close
  Project) asks as today (Save and Close, Save, Stop Kernels and Close,
  Cancel). Another project on the same device comes forward, else one on
  another device.
- **Closing the last project** of the main window shows the Start page;
  the window stays.
- **Closing the main window** (its red button, ⇧⌘W) asks the quit
  question at once: "Quit Sandhill?" with Keep Running and Quit, Stop All
  and Quit, Cancel. Edited files are saved first, as for ⌘Q, an explored
  table with something made and not kept asks "Keep the plots and steps
  from…?" first, as for ⌘Q, and the open projects are remembered for next
  time exactly as ⌘Q remembers them. Cancel leaves everything as it was.
  The same on the Start page alone.
- **The background-work question** is today's card, unchanged; it now
  always shows in the main window, and covers every connected device
  (Sandhill's own links to devices and each project's).
- **The Dock icon**: a click brings the main window forward, un-minimised,
  as it does today while the main window is open; there is no longer a
  case with no main window.
- **Several main windows**: today there is exactly one main window
  (2026-11-12), and Window → New Window opens Welcome. Question 434
  (answered A): one main window is kept; New Window goes from the Window
  menu.

## Menus

- **Sandhill** (both windows): About Sandhill, Settings… ⌘, (the Settings
  window on General), Hide Sandhill, Hide Others, Show All, Quit Sandhill
  ⌘Q. Unchanged but for what Settings… opens.
- **File** (main window): New File… ⌘N, New Folder… ⌥⌘N, then Open
  Folder… ⌘O (on the device in front; on the Start page it opens the
  folder as a project there, replacing today's "into the empty project in
  front"), Start an Analysis… (new here: the Start page, or a Start tab),
  Connect to Server… (new here: Welcome's File menu had it), then Save, File
  History…, Close Tab ⌘W and Close Window ⇧⌘W (now the quit question).
- **File** (Settings window): Open Folder…, Connect to Server…, Close
  Window (hides it), as Welcome's File menu.
- **Edit, View, Run**: unchanged. View's items do nothing on the Start
  page alone.
- **Window**: Minimize, Zoom, Enter Full Screen; New Window per question
  434; macOS lists the open windows (Sandhill, Settings).
- **The ☰ menu**: Open project… ⌘O, **Settings…** (the cog; in the place
  of Welcome and its house), the device row (This Mac ›), then Show editor,
  Show console ⌘J, the Guide's rows, Project settings… and Close project
  (with a project in front), and Appearance. On the Start page alone it
  has Open project…, Settings…, the device row and Appearance.
- **The This Mac menu**: above.

## Underneath: two things that must change first

1. **Sandhill's links to devices leave the Welcome window.** Today the
   Welcome window holds them, and with them Recent's data (each device's
   projects, kernels and conversations), the pins, the maintenance
   guard, and long work started there (installs, Resources' stop and
   clean, an uninstall, sign-ins, GEO lookups). That only works because
   Welcome hides instead of closing while a project is open. The quit
   question, the device menu's maintenance check and the Guide's Use a
   Server… read the Welcome window directly. These move into one list of
   devices that lives as long as Sandhill does, connecting the servers
   Welcome connects today (This Mac, and each server with Connect
   automatically on, never one uninstalled from or under maintenance), and
   holding that work. The Start page, the `+` list, the This Mac menu, the
   Settings window and the quit question all read it.
2. **Closing the main window goes straight to the quit question.** Today
   it closes the projects one by one, which also rewrites the saved list
   of open projects; done that way, the list would be empty by the time
   Sandhill quits, and nothing would reopen next time. Asking the quit
   question first, as ⌘Q does, keeps the list.

## Settled decisions it replaces

Quoted from `docs/decisions/`; once Juanjose approves, each is rewritten
with the date and these words.

1. `window.md`, Title bar, windows and Welcome:
   > Windows (Juanjose, 2026-11-12): exactly one main window holds the
   > projects as capsules. […] Welcome is its own window, as wide as its
   > sidebar and widest page (1036px; Juanjose, 2026-11-13, after half the
   > display left empty space beside the lists) and half the display's
   > height, at least 800×600 and never resized smaller, never drawn inside
   > the main window. A new Sandhill window (the main window, Welcome, a
   > Data Explorer of its own) opens on the screen of the Sandhill window
   > used last […]. Sandhill starts on Welcome alone. The projects open at
   > the last quit appear first in their Recent groups, one click away, and
   > their kernels keep running if Keep Running was chosen (Juanjose,
   > 2026-11-25).

   Becomes: one main window (question 434); the Settings window (today's
   Welcome) keeps that size and placing, never drawn inside the main
   window; Sandhill starts on the main window, reopening the projects open
   at the last quit, or on the Start page.

2. `window.md`, the same paragraph:
   > `+` brings Welcome up beside the main window, as does the ☰ menu's
   > Welcome (the title bar's house button from Juanjose, 2026-11-13, until
   > 2026-11-29), and the project chosen opens there, closing Welcome;
   > closing the main window (or its last project) brings Welcome back;
   > closing Welcome alone quits (with the background-work question).

   Becomes: `+` opens the `+` list; the ☰ menu's Settings… opens the
   Settings window; closing the last project shows the Start page; closing
   the main window asks the background-work question and quits; closing
   the Settings window never quits.

3. `window.md`, the same paragraph:
   > Welcome's sidebar and content reach the window top; the sidebar is
   > Start (Recent, Start an Analysis, R and Python), Devices (each device,
   > Connect to Server…), then Settings (General, Agents, Resources and
   > Storage, Trusted Folders), one row selected with its page on the
   > right; it opens on Recent, or on Start an Analysis when nothing is
   > recent […]. Ten rows in three groups […].

   Becomes: the Settings window's sidebar is General, Agents, R and
   Python, Resources and Storage, Trusted Folders, then Devices (each
   device, Connect to Server…); it opens on General (⌘,) or the page a
   link asks for. Recent and Start an Analysis are the main window's.

4. `window.md`, the same paragraph, the device capsule's menu:
   > Its menu lists the devices with open projects (how many, a dot for
   > attention), choosing one brings back its project used last, then Open
   > on Another Device… (Welcome's Devices), then the connection.

   Becomes: it lists every device (how many projects, or its state, a dot
   for attention); choosing one brings back its project used last, or its
   Start page; then Connect to Server…, then the connection.

5. `window.md`, the title bar's buttons:
   > […] Home is the ☰ menu's Welcome, after Open project…, with the house
   > icon.

   and, in Layout and pane sizes, "The ☰ menu has a row with the device's
   name and logo (for example "This Mac"), after Welcome, […]". Become: the
   ☰ menu's Settings…, after Open project…, with the cog; the device row
   follows Settings….

6. `window.md`, the device rule:
   > every Welcome page about one device (Agents and its tabs, R and
   > Python, Sandhill's Files) shows the same device tabs and the device
   > chosen in Welcome […] (a server window's "Open R and Python" shows the
   > server's, also when Welcome wasn't open) […] While something runs in R
   > and Python on one device, that page stays on it and Welcome's choice
   > follows it.

   Becomes: the same rule for the Settings window's pages.

7. `window.md`, Recent's empty state and drops:
   > An empty Recent says what will show and offers Start an Analysis and
   > Open Folder…

   > folders dragged from Finder onto Welcome open as projects here.

   Become: an empty Recent says what will show (Start an Analysis and
   Open Folder… are beside it on the Start page); folders dropped on the
   main window open as projects on this Mac.

8. `window.md`, Settings:
   > Settings (Juanjose, 2026-11-15): Welcome's Settings group (called
   > Manage until 2026-11-27, when Juanjose named it as Sandhill →
   > Settings… and ⌘, which open it, question 190) starts with General,
   > […] ⌘, and Sandhill → Settings… open it; there is no separate settings
   > window.

   Becomes: the Settings window (Welcome, renamed) starts with General;
   ⌘, and Sandhill → Settings… open it. This reverses "there is no
   separate settings window": the settings window is Welcome itself.

9. `window.md`, Guided projects:
   > Start an Analysis asks "What do you have?" (data from my own
   > experiment, a table someone gave me, a study in GEO, a project folder)

   Becomes: three choices; a project folder is Open Folder…, beside them.

10. `devices.md`, Quitting and closing:
    > Closing a project alone still returns to Welcome.

    Becomes: closing the last project shows the Start page; closing the
    main window asks the quit question.

11. `devices.md`, What Sandhill has put here: "Sandhill's Files, the last
    row of Settings → Resources and Storage, opens […] with Resources and
    Storage still selected […]. It shows the device chosen in Welcome".
    Becomes: the device chosen in Settings.

12. `look.md`, Glass, colours and tabs: "Welcome keeps its look." Becomes:
    the Settings window keeps Welcome's look; the Start page uses the
    middle column's surface.

13. `window.md`, Recent's live words, the ⋯ menu, Delete Folder… and
    choosing folders: unchanged in what they say and do; "in Recent and on
    a device's page" now means the Start page, the Start tab and a
    device's page in Settings.

**Names only** (Welcome → Settings, nothing else changes):

| File | Line | Today | Becomes |
|---|---|---|---|
| `agents.md` | 17–18 | "…start a conversation: Settings, then Agents in Welcome." | "…start a conversation: Settings, then Agents." |
| `agents.md` | 43 | Welcome → General | Settings → General |
| `agents.md` | 171–178 | Welcome → Agents; the device chosen in Welcome | Settings → Agents; the device chosen in Settings |
| `agents.md` | 212, 296, 310, 327, 356, 369–379, 387 | Welcome → General / Agents / Skills / Connectors / Usage; "Plan limits on Welcome → Agents → Usage" | Settings → …; "Plan limits on Settings → Agents → Usage" |
| `editor-and-kernels.md` | 139, 173 | Welcome → R and Python; Welcome → Getting Ready | Settings → R and Python |
| `look.md` | 45, 51, 91, 93, 141, 152, 186, 281, 299 | Welcome's title strip, Welcome → General, Welcome's sidebar, lists, dialogs, rows, page titles | The Settings window's |
| `window.md` | 238–241 | A device has one name "in Welcome, title-bar capsules, cards and menus" | In Settings, the Start page, title-bar capsules, cards and menus |
| `window.md` | 248–249 | The selected page or device in Welcome's sidebar | In the Settings window's sidebar |
| `window.md` | 258–259 | Resources and Storage "is a Welcome page, also from a project window's device menu, never a dialog" | A Settings page, the same |
| `window.md` | 25, 809, 850 | Welcome keeps its own look; Signing in stays on Welcome → Agents; Welcome asks in three steps | Settings; and the first run per question 431 |

`CLAUDE.md`'s list of design docs gains this plan, and its "Welcome" in
the UI rules (`welcome::widgets::button` "in Welcome") reads "in the
Settings window", once built.

## Stages to build it

Each stage works on its own and gets `cargo fmt`, `cargo clippy
--all-targets -- -D warnings` and `cargo test` in `app/`. No daemon
change is needed. Juanjose sees each stage before the next.

1. **One list of devices for the whole app** (nothing changes on screen).
   Sandhill's links to devices, Recent's data, pins, the maintenance
   guard and the long work started in Welcome move out of the Welcome
   window into one list that lives as long as Sandhill. Welcome, the quit
   question and the device menu read it.
   Tests: the list connects This Mac and the servers with Connect
   automatically on, once each, never one uninstalled from or under
   maintenance; closing and reopening Welcome keeps the links and a
   running install; the quit question finds every connected device;
   today's Welcome tests pass unchanged.
2. **The Start page.** The main window shows the Start page instead of an
   empty project; closing the last project shows it instead of bringing
   Welcome back. Recent, Start an Analysis (GEO, FASTQ, Explore a Table)
   and Open Folder… work there; folders dropped on the window open as
   projects. Welcome still starts the app.
   Tests: Recent's grouping moves into a function tested on its own
   (explored tables first, each project once, last quit's first, the
   newest eight); closing the last project leaves the window on the Start
   page; Open Folder… opens on the device in front; a dropped folder opens
   on this Mac and a dropped table in Explore a Table; the check aid gains
   `start …` commands (a row, a choice, the ⋯ menu).
3. **The `+` list, the Start tab and the This Mac menu's devices.**
   Tests: the list leaves out projects open on the device in front and
   keeps the Start page's order; a row on another device switches device;
   Start an Analysis… opens one Start tab per device, which a project
   replaces; the device rows list every device with its count or state;
   choosing a device with nothing open shows its Start page; Connect to
   Server… works over the main window.
4. **Starting and quitting on the main window.** Sandhill starts on the
   main window, reopening last time's projects or the Start page; closing
   the window asks the quit question; the Dock brings the main window.
   Tests: the reopen list leaves out servers uninstalled from or under
   maintenance (and per question 435); a quit from the window keeps the
   saved list, and a quit with nothing open gives the Start page next time;
   closing the window never closes projects one by one; the first-run
   set-up row shows until a choice is made (question 431).
5. **Welcome becomes the Settings window.** Its Start group goes, R and
   Python joins Settings, Devices moves under it, its title becomes
   "Settings", its close button and ⇧⌘W only hide it, ⌘, and the ☰
   menu's Settings… open it, every link of the table above opens it on
   its page and device, and the words naming Welcome change.
   Tests: the sidebar's rows and order; closing it never asks to quit;
   each link opens its page with the right device; the check aid finds the
   window by its new title (`welcome/checks.rs` looks for "Welcome to
   Sandhill" today) and keeps `welcome …` commands working as another
   name for `settings …`.
6. **The settled decisions** rewritten with dates (the list above), and
   this plan moved to `docs/design/done/`.

## Risks

- **Moving the links out of Welcome** (stage 1) touches how and when
  servers connect. Done wrong, Sandhill could hold two links where it had
  one, or drop work that runs in Welcome (an install, an uninstall's
  report). Stage 1 changes nothing on screen, so it can be checked alone.
- **Closing the window now quits.** Someone used to closing it to get back
  to Welcome meets the quit question; Cancel keeps everything, and closing
  projects one by one ends on the Start page instead.
- **Reopening many projects at start** connects their devices at once: a
  slower start, and a server that doesn't answer shows its red dot at
  once rather than when chosen.
- **A Start page beside projects** (the Start tab) is new: it must not be
  confused with a project (no Files, no kernels, no AI).
- **Explore a Table and GEO's state** live in Welcome today; moving them
  must keep a lookup or download going while another project is in front.
- **Words**: the approved line in the AI pane ("…Settings, then Agents in
  Welcome.", question 392) changes, as do seven others below.
- **The check aid's recipes** use `welcome …` commands and the window
  title; they keep working under the old name until stage 6.
- **Lines on the middle's dark surface.** The groups' hairline
  (`look::group()`, #262626 in Dark) barely shows on the middle column's
  #1E1E1E, where the Start page sits; Welcome's page is #0A0A0A. The
  drawings use #333333 for the Start page's boxes and choices in Dark, one
  step stronger (Light is unchanged, #E5E5E5). This is a look detail for
  Juanjose to judge in the drawings; the plan builds whatever he picks.
- **Two cogs in the ☰ menu**: Settings… and Project settings… both take
  the settings icon. Both mean settings, so "one icon, one meaning" holds,
  but they sit four rows apart.

## New on-screen words

For Juanjose to approve (question 436). Words that only move are not
listed.

| Where | Today | New |
|---|---|---|
| ☰ menu | Welcome (house) | Settings… (cog) |
| Settings window's title | Welcome to Sandhill | Settings |
| This Mac menu | Open on Another Device… | Connect to Server… (Welcome's words) |
| This Mac menu, heading over the device rows | (none) | Devices (Welcome's word) |
| This Mac menu, a device row's state | (only devices with projects) | Not connected, Connecting…, Connection failed (Welcome's words) |
| Start tab's capsule (question 433) | (none) | Start |
| `+` list heading | (none) | Recent |
| File menu | (none) | Start an Analysis…, Connect to Server… |
| AI pane, signed out | …start a conversation: Settings, then Agents in Welcome. | …start a conversation: Settings, then Agents. |
| Explore a Table, no AI | …go to Settings, then Agents in Welcome. | …go to Settings, then Agents. |
| Explore a Table, R not ready | …Open R and Python in Welcome to see what's missing. | …Open R and Python in Settings to see what's missing. |
| An agent turned off | Choose an agent on Welcome → Agents. | Choose an agent on Settings → Agents. |
| Usage line (VoiceOver) | Plan limits on Welcome → Agents → Usage | Plan limits on Settings → Agents → Usage |
| R and Python's set-up | You can also set up later from R and Python in Welcome. | …from R and Python in Settings. |
| IRkernel's install card | …under R and Python in Welcome. | …under R and Python in Settings. |
| A server's page, Disconnect refused | Close projects on this server before disconnecting Welcome. | Close projects on this server before disconnecting. |
| A server's right-click Disconnect tip | Disconnect Welcome only. Server work keeps running. | Disconnect from this server. Its work keeps running. |
| A server's page, not connected | …keep running while Welcome is disconnected. | …keep running while Sandhill is disconnected. |
| Recent, under the rows, when some projects of devices not connected are listed (question 450) | Projects on 2 devices that aren't connected are not shown. | Other projects on 2 devices that aren't connected are not shown. |

The Start page itself uses only words Sandhill shows today (Start an
Analysis and its line and choices, Open Folder…, "or drag folders here from
Finder", Recent and its line, the groups, the empty state, the footnote,
and "Set up R and Python" / "Choose where they come from and which kits to
install." / Set Up… from R and Python).

## Open questions

None left: Juanjose answered all nine on 2026-11-30, each with its
proposed answer (A), and approved the plan (above, "His answers to the
open questions"). Kept as he was asked them:

- **Q428. The side columns while the Start page shows.** A (proposed):
  they step aside and the Start page uses the whole window. B: the three
  columns stay, the Start page in the middle, the side columns empty.
- **Q429. The Start page's sides.** A (proposed): Start on the left,
  Recent on the right. B: Recent on the left, Start on the right.
- **Q430. The crane on the Start page.** A (proposed): the crane,
  "Sandhill" and the version above Start an Analysis. B: none; the crane
  stays only in the Settings window.
- **Q431. The first-run R and Python set-up.** A (proposed): a "Set up R
  and Python" row on the Start page, opening Settings on step 1. B: the
  Settings window opens by itself on the set-up, once.
- **Q432. What the `+` list's rows do.** A (proposed): they open; pin, ⋯,
  × and Delete stay on the Start page and in Settings. B: each row has the
  star, ⋯ and × as on the Start page.
- **Q433. Start an Analysis… while a project is open.** A (proposed): a
  Start tab after the device's projects, which becomes the analysis. B: a
  card over the window, holding the whole flow.
- **Q434. More than one main window.** A (proposed): one main window, as
  settled on 2026-11-12; New Window goes from the Window menu. B: New
  Window opens another main window on its Start page; closing one that
  isn't the last only closes it.
- **Q435. Server projects at start when the server's Connect
  automatically is off.** A (proposed): they come back as tabs, waiting,
  and connect when that device is chosen. B: they stay closed, first in
  Recent.
- **Q436. Approve this plan?** Approve, or change it (say how in the
  note); approving also approves the new words above.

## Not changed

- Project settings stay with each project (☰ → Project settings…).
- What General, Agents (and its tabs), Resources and Storage, Sandhill's
  Files and Trusted Folders show and do.
- The quit, close and folder trust cards, their words and buttons.
- One device at a time in the title bar, and a device's one name
  everywhere.
- The ☰ menu's "Open project…" keeps its name, though Welcome, the Start
  page and the File menu say "Open Folder…" (a separate choice if wanted).
