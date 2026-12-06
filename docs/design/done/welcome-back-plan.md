# Welcome comes back

Juanjose, 2026-12-06. Status: approved by Juanjose on 2026-12-06 with
his answers to questions Q724 to Q729, each the recommended one (below,
"His answers to the open questions"); built in the five stages below,
Juanjose seeing each before the next, the last on 2026-12-06, and moved
to `docs/design/done/`. The settled decisions it rewrites (below,
"Settled decisions it rewrites") are rewritten in `docs/decisions/`,
which win where this plan differs.

The drawings, in Light and Dark (the page's own switch flips them), with
the questions:
[docs/design/ui/welcome-back/plan-page.html](../ui/welcome-back/plan-page.html).

## Why

Juanjose, 2026-12-06, after using the new layout for a few days:
"能不能再改回去，现在看起来很不适应" ("Can it be changed back? It looks
very unfamiliar now, I can't get used to it.")

On 2026-11-30 he approved moving Welcome into the main window
([the Welcome move](welcome-to-main-window-plan.md)), built in six
stages and finished on 2026-12-01. He now wants **all five** of its parts
changed back:

1. **Starting:** Sandhill opens Welcome first, on Recent; the main window
   opens only once a project is picked.
2. **Recent and Start an Analysis** are in Welcome again, in its Start
   group with R and Python.
3. **Devices** are in Welcome again: its Devices group, each device's page,
   Connect to Server….
4. **The window is called Welcome again**, with three sidebar groups:
   Start, Devices, Settings; ⌘, opens its Settings group.
5. **Closing the last project brings Welcome back**, and the title bar's
   `+` and Window → New Window open Welcome.

The rule for this plan: **bring back what was there before 2026-12-01**,
unless something built since needs it to be a little different. Where that
happens, the plan says why and proposes the closest version. Where keeping
one of the new parts is a real choice, it is a question at the end.

## His answers to the open questions (2026-12-06)

He approved the plan with these answers, each the recommended one:

- **Q724**: reopening last time's projects at start **goes**; Welcome
  opens on Recent with them first, one click away.
- **Q725**: the This Mac menu goes **back to before**: the devices with
  open projects, then Open on Another Device…, which opens Welcome on the
  device's page.
- **Q726**: the **Start tab goes**; Start an Analysis happens in Welcome,
  and the Guide's Start Again opens Welcome there.
- **Q727**: the File menu's **Start an Analysis… and Connect to Server…
  stay**, opening Welcome on Start an Analysis and the Connect to Server
  card over Welcome.
- **Q728**: **folders dropped on the main window** keep opening as
  projects on this Mac, and dropping on Welcome works again too.
- **Q729**: the plan is **approved**, with its words on screen and the
  settled decisions' proposed wording.

## In short

- Sandhill starts on **Welcome**, on Recent (or on Start an Analysis when
  nothing is recent). The projects open at the last quit come first in
  Recent, one click away. The main window opens when a project is picked.
- Welcome's sidebar has **three groups** again: **Start** (Recent, Start an
  Analysis, R and Python), **Devices** (each device, Connect to Server…),
  **Settings** (General, Agents, Resources and Storage, Trusted Folders).
  Ten rows with two devices.
- Its title is **"Welcome to Sandhill"** again. ⌘, and Sandhill → Settings…
  open it on General.
- **Closing the last project**, or closing the main window, brings Welcome
  back. Closing Welcome while no project is open quits, after the usual
  "Quit Sandhill?" question.
- The title bar's **`+`**, the ☰ menu's **Welcome** (the house again) and
  **Window → New Window** open Welcome.
- **The Start page, the `+` list and the Start tab go** (question Q726).
  The This Mac menu goes back to the devices with open projects and Open
  on Another Device… (question Q725).
- **What stays from the move**, because nobody sees it or it fixed
  something: the one list of devices for the whole app (it keeps long work
  going when Welcome hides), a project reopened from Recent coming back
  with its tabs (question 446), another device's project coming forward
  when a device's last project closes (question 441), last time's projects
  on a server Sandhill was uninstalled from staying in Recent (question
  445), and Recent's "Other projects on…" line (question 450). A
  project's tabs are saved with the project itself, not in the list of
  last time's projects, so they still come back when it is reopened from
  Recent.
- Everything built since 2026-12-01 keeps working: images as a new kind of
  analysis, the Name and place page, sandhill-imaging in R and Python, the
  See-through slider, the pipe choice, the server's missing-helper line,
  the questions about linked data files. Section "What was built since
  2026-12-01" says where each one goes.

## The five parts

Each part says how it will look and behave after the change back, how it
worked before the move (until 2026-12-01), and how it works now.

### 1. Starting

**After the change back**

- Sandhill opens **Welcome alone**, on **Recent**. When nothing is recent
  (a first start, say), it opens on **Start an Analysis** instead, as long
  as you haven't picked a page yourself.
- **The projects open at the last quit come first** in their Recent groups
  (Pinned, Open, Running, Opened before), one click away, and their kernels
  are still running if you chose Keep Running when you quit (Juanjose,
  2026-11-25). Nothing reopens by itself.
- Reopening one of them brings back **the files and tabs it had**, as
  Recent's footnote says ("Reopening it reattaches to them and restores
  your tabs"; question 446 still holds for Recent).
- **Projects on a server Sandhill was uninstalled from**, or one under
  maintenance, stay first in Recent, saying Not connected; a press opens
  that server's page in Welcome, never connecting (question 445 still
  holds).
- **A folder named on the command line** opens in the main window, in
  front, as before.
- **The first time Sandhill runs**, once this Mac's helper program
  (sandhilld) answers, Welcome moves to **R and Python** on the first of
  its three set-up steps (where R and Python come from, what you'll work
  on, a review), unless you have already picked a page. Set up later puts
  it off, as before.
- The main window opens when you pick a project (or make an analysis, or
  open a folder) and Welcome hides behind it.

**Before the move:** the same.

**Now:** Sandhill opens the main window and reopens last time's projects
with their tabs; server projects whose server has Connect automatically
off come back as tabs that wait (question 435); with none, the main window
shows its Start page, with a "Set up R and Python" row at a first start
(question 431).

**What goes with it:** reopening last time's projects at start, and the
waiting tabs of question 435, which only exist because of that reopening.
Question Q724 asks whether to keep the reopening as a choice on General;
the plan recommends letting it go.

### 2. Recent and Start an Analysis in Welcome

**After the change back**

- **Recent** is Welcome's first row again, with its page as it was: the
  title "Recent" at Welcome's page-title size, its line ("2 open · 1
  running · 1 pinned · 1 table explored"), the tables you explored, then
  Pinned, Open, Running and Opened before, every connected device's
  projects, each row with its live words, ⋯ menu, star and ×, and the
  footnote. Everything a row does stays as it is today.
- **An empty Recent** says "Nothing here yet" / "Tables you explore, and
  projects you open, pin or run, show here." and offers **Start an
  Analysis** and **Open Folder…** again (today the Start page shows them
  beside it instead).
- **Start an Analysis** is the second row, with **four** choices again:
  Data from my own experiment, A table someone gave me, **A project
  folder** (it comes back: it opens the folder window), A study in GEO.
  Every step after "What do you have?" (bulk RNA-seq, single cell,
  ATAC-seq, the new microscope images, reads from FASTQ, a study in GEO,
  Name and place) shows in Welcome's page column, up to 720 points wide,
  as the Start page shows it today. A table someone gave me opens Explore
  a Table, with Start an Analysis still selected.
- What an analysis makes opens in the main window, in the guided layout,
  and Welcome hides, as before. A study's lookup, downloads and checks keep
  going while Welcome is hidden (they live in the app's list of devices
  since the move, which stays).
- "This Mac needs a few things before an analysis can run." with Open R
  and Python stays, and opens R and Python in Welcome on This Mac.
- **R and Python** is the third row of Start again, with everything it has
  today (sandhill-imaging and its rows included).
- **Folders dragged from Finder onto Welcome** open as projects on this
  Mac, and tables dropped on it open in Explore a Table, as before.

**Before the move:** the same, without the microscope images and the
single Name and place page, which were built after.

**Now:** Recent and Start an Analysis are on the main window's Start page
(three choices; "A project folder" is the Open Folder… button beside them),
in the `+` list under the title bar, and in a Start tab beside projects. R
and Python is a row of the Settings window.

**Why it can come back as it was:** the code that draws Recent, Start an
Analysis and Explore a Table in Welcome's page column is still there (the
Start page draws the same pages); the move only took their rows out of
Welcome's sidebar and sent their links to the Start page.

### 3. Devices in Welcome

**After the change back**

- **Welcome's Devices group**: This Mac, then each saved server with its
  dot, then **Connect to Server…**, as today in the Settings window.
- **Each device's page**, as today: its name and state ("Connected · 3
  projects · 2 kernels running"), Connect or Disconnect for a server,
  Connect automatically, its projects (pinned first, the same rows and ⋯
  menu as Recent), Open Folder… and, on This Mac, "or drag folders here
  from Finder". A server's page keeps the line about a missing helper
  (built 2026-12-06). Double-click renames; right-click has Rename…,
  Connect or Disconnect, Remove from List.
- **The This Mac menu** (the device capsule's menu, also from the ☰ menu's
  device row) goes back to before: the usage rings, then **the devices with
  projects open** (how many, a dot when one needs you), choosing one
  bringing back its project used last, then **Open on Another Device…**,
  which opens Welcome on the device in front's page, then the device in
  front and its connection, its kernels, Restart sandhilld, Connect,
  Reconnect or Disconnect, Manage resources and storage…, Open the
  sandhilld log and the version. (Question Q725: the plan recommends this;
  the other choice keeps today's list of every device and Connect to
  Server… there too.)

**Before the move:** the same.

**Now:** each device's page is under Devices in the Settings window; the
This Mac menu lists every device (with its state when it isn't connected)
and Connect to Server…, and switching to a device with nothing open shows
its Start page.

**What changes because of work since:** a server's words about
disconnecting stay as they are today ("Close projects on this server
before disconnecting.", "Disconnect from this server. Its work keeps
running.", "…keep running while Sandhill is disconnected."). Before the
move they named Welcome ("…before disconnecting Welcome."), because
Welcome held the link to the server. Since the move the link belongs to
Sandhill's one list of devices, which stays, so the old words would no
longer be true.

### 4. The window is called Welcome again

**After the change back**

- Its title, which the Window menu and Mission Control show, is
  **"Welcome to Sandhill"**.
- **Its sidebar**, ten rows with two devices, all showing at 600 points
  high (Juanjose, 2026-11-27):
  - **Start**: Recent, Start an Analysis, R and Python;
  - **Devices**: each device, Connect to Server…;
  - **Settings**: General, Agents, Resources and Storage, Trusted Folders.
  - Agents keeps its tabs (Skills, Connectors, Usage) and Resources and
    Storage still opens Sandhill's Files, each keeping its row selected.
  - The crane, the version and "Elegance in discovery." at its foot.
- **Its size and look** stay as they are: 1036 points wide, half the
  display high, at least 800 × 600, a glass sidebar and a solid page,
  opening on the screen of the Sandhill window used last.
- **How it opens**: at start (Recent); ⌘, and Sandhill → Settings… (on
  General); the ☰ menu's Welcome, the title bar's `+` (on the device in
  front's page) and Window → New Window; every link from a project window
  on its page and device, as today (R and Python, Agents, Resources and
  Storage…). Opening it again brings it forward on the page asked for.
- **The device rule** stays, with Welcome in Settings' place: every page
  about one device (Agents and its tabs, R and Python, Sandhill's Files)
  shows the same device tabs and the device chosen in Welcome; a link from
  a project window brings that window's device; the device chosen in
  Welcome and the device in front of the main window stay separate.

**Before the move:** the same.

**Now:** the window is called Settings; its sidebar is General, Agents, R
and Python, Resources and Storage, Trusted Folders, then Devices; it opens
on General.

**Built since, and kept:** General's See-through slider and the pipe ⇧⌘M
types in R, Settings' own scroll for long pages, its menus staying up while
the main window's Edit items change, and sandhill-imaging under R and
Python. They are parts of pages that move as they are.

### 5. Closing

**After the change back**

- **Closing a project** (its ×, the ☰ menu's Close project, a row's Close
  Project) asks as today: Save and Close, Save, Stop Kernels and Close,
  Cancel; "Save changes to the original?" for an edited linked data file;
  "Keep the plots and steps from…?" for an explored table. Another project
  on the same device comes forward, else one on another device (question
  441, kept).
- **Closing the last project** closes the main window and **brings Welcome
  back**, as it was left.
- **Closing the main window** (its red button, File → Close Window ⇧⌘W)
  closes its projects one by one, each asking what its × asks, then brings
  Welcome back. Cancel on any of them stops there: the window stays with
  the projects not yet closed.
- **Closing Welcome** (its red button, ⇧⌘W) hides it while the main window
  is open, whatever it runs going on (an install, a clean, a sign-in).
  With **no main window open** it quits Sandhill, after the quit question
  ("Quit Sandhill?": Keep Running and Quit, Stop All and Quit, Cancel).
- **The quit question** (⌘Q) shows in the main window while it is open,
  else in Welcome.
- **The title bar's `+`** opens Welcome on the device in front's page (its
  projects and Open Folder…). **The ☰ menu's Welcome** (the house, after
  Open project…) opens Welcome as it was left. **Window → New Window**
  opens Welcome, in both windows' Window menus.
- **The Dock icon** brings the main window forward, else Welcome.

**Before the move:** the same, without the linked data file question,
which was built after (closing a project already asks it).

**Now:** closing the last project shows the Start page and the window
stays; closing the main window asks the quit question at once; closing the
Settings window never quits; `+` opens the `+` list; there is no New
Window.

## Which parts of the new layout stay or go

| Part | After the change back | Why |
|---|---|---|
| The Start page | **Goes.** The main window always holds a project; with none, Welcome is the window. | Parts 1, 2 and 5. |
| The Start tab (Start an Analysis… beside open projects) | **Goes** (question Q726). The Guide's Start Again and a single-sample ATAC result's Start an Analysis… open Welcome on Start an Analysis, on the analysis's device, as before. | Welcome's Start an Analysis does the same job. |
| The `+` list | **Goes.** `+` opens Welcome on the device in front's page. | Part 5. |
| The This Mac menu's every-device list and Connect to Server… | **Back to before** (question Q725): the devices with open projects and Open on Another Device…. | Part 3. |
| Reopening last time's projects at start, with their tabs; waiting tabs (question 435) | **Goes** (question Q724). Last time's projects come first in Recent; a project reopened from Recent still comes back with its tabs. | Part 1. |
| Closing the main window quits | **Goes.** It closes the projects and brings Welcome back. | Part 5. |
| The Settings window's rows: General, Agents, Resources and Storage, Trusted Folders | **Stay as they are**, as Welcome's Settings group. | Part 4. |
| R and Python | **Back in Start.** | Part 2. |
| The File menu's Start an Analysis… and Connect to Server… (question 447) | **Stay**, opening Welcome on Start an Analysis and the Connect to Server card over Welcome (question Q727). | Nothing is lost, and they are one more way to Welcome. |
| Folders dropped anywhere on the main window open as projects on this Mac | **Stay** (question Q728), and dropping on Welcome works again as before. | Handy, and nothing else uses that drop. |
| ⌘O in the main window: Open Folder… on the device in front | **Stays.** | It already did this before the move. |
| The one list of devices for the whole app (the move's stage 1) | **Stays.** | Nobody sees it, and it keeps long work (an install, a GEO download, a sign-in) going when Welcome hides or closes. |
| Another device's project comes forward when a device's last project closes (question 441) | **Stays.** Only the very last project brings Welcome. | It agrees with part 5. |
| Last time's projects on an uninstalled server stay in Recent (question 445); the "Other projects on…" line (question 450) | **Stay.** | They are Recent's. |
| The Start page's stronger hairline in Dark (`look::start_line`, #333333) | **Goes** with the Start page. | Welcome's page is #0A0A0A, where the usual line shows. |

## What was built since 2026-12-01, and where it goes

From `git log --since=2026-12-01`, and a search of the code for every way
into the Start page, the `+` list, the Start tab, the This Mac menu's
devices, the Settings window and the reopening at start.

| What | When | Where it is now | After the change back |
|---|---|---|---|
| Microscope (immunofluorescence) images as the fourth kind of analysis, and its steps | 2026-12-01 (`62b82b5d`) | Start an Analysis on the Start page | Welcome → Start an Analysis. Its page already draws in Welcome's column. |
| One Name and place page for images, reads and tables | 2026-12-04 (`c45e729f`) | Start an Analysis on the Start page | Welcome → Start an Analysis. |
| "Data from my own experiment" now says "Files from sequencing or a microscope…" | 2026-12-01 | Start an Analysis | Kept. |
| Bulk ATAC-seq | 2026-11-29, before the move | Started from Start an Analysis; a single-sample result's Start an Analysis… opens a Start tab | Started from Welcome → Start an Analysis; that link opens Welcome on Start an Analysis, on the analysis's device. |
| sandhill-imaging, cell finding, Cellpose, Bio-Formats and the NVIDIA card under R and Python | 2026-12-01 to 12-02 (`3c03d69a`, `858f5a4a`, `148a1d29`) | Settings → R and Python | Welcome → R and Python (Start group). Two of its lines name Settings and change (words below). |
| Cell finding on a server without the internet: Download on This Mac and Send | 2026-12-02 (`008bfe1a`) | The Guide's Find the cells step | **Not affected.** "From This Mac" means the download happens on this Mac and is sent to the server; it lives in the Guide and uses neither the This Mac menu nor Welcome. |
| A server's missing helper named on its page, and Connect without a damaged helper download (question 707) | 2026-12-06 (`12721128`, `b42ca890`, `830f0f3d`, `894779e5`) | The server's page in Settings | The server's page in Welcome's Devices. The decision's "in Settings" becomes "in Welcome". |
| General's See-through slider | 2026-12-01 (`dafb8f2f`, `a55e71ba`, `f9022aa4`) | Settings → General | Welcome → Settings → General. Its decision's "the Settings window's sidebar" becomes "Welcome's sidebar". |
| The pipe ⇧⌘M types in R, chosen on General | 2026-12-04 (`cd7afd69`) | Settings → General | The same page in Welcome. |
| Settings' own scroll for long pages | 2026-12-02 (`73ed8025`) | The Settings window | Welcome's page column keeps it. |
| Settings' menus stay up while the main window's Edit items change | 2026-12-04 (`b0cb8cb8`) | The Settings window | Welcome's menus, the same. |
| Asking about each linked data file before quitting, and before saving | 2026-12-05 (`c308c13e`, `5095b110`) | The quit card in the main window brings each file's project forward | Kept. The quit card shows in Welcome only when no main window is open, and then no file is open. Closing the main window closes its projects one by one, and closing a project already asks "Save changes to the original?" (`5095b110`). |
| Every window card's width from look; the Start Again card | 2026-12-06 (`00dcd8a3`, `ff84e4ef`) | Cards | Not affected; what Start Again opens changes (Welcome, not a Start tab). |
| Only the latest connect attempt for a device is applied | 2026-12-06 (`501ae51e`) | The app's list of devices | Not affected. |
| A project reopened from Recent comes back with its tabs (question 446) | 2026-11-30 (`079c495a`, `8a10583e`) | Recent, and the reopening at start | Kept for Recent; the reopening at start goes. |
| The title bar's column buttons in Apple's look | 2026-12-06 (`9d48a330`) | The main window's title bar | Not affected; the drawings use them. |
| The Quarto page, the cell map, completion blanks, the Console, Edit menu fixes, imaging's Guide | 2026-12-01 to 12-06 | Projects | Not affected. |

Nothing he uses today is lost. The only things that disappear are the
parts of the move itself: the Start page, the `+` list, the Start tab, the
every-device list in the This Mac menu, and the reopening at start.

## Menus and keys

| Where | Now | After the change back |
|---|---|---|
| Sandhill → Settings… ⌘, | The Settings window on General | Welcome on General (its Settings group) |
| ⌘N | New File… in the main window; nothing in Settings | The same; New Window has no key, as before |
| Window menu (both windows) | Minimize, Zoom, Full Screen | The same, then **New Window** (opens Welcome) |
| File (main window) | New File… ⌘N, New Folder… ⌥⌘N, Open Folder… ⌘O, Start an Analysis…, Connect to Server…, Save ⌘S, File History…, Close Tab ⌘W, Close Window ⇧⌘W (the quit question) | The same items (per question Q727); Start an Analysis… and Connect to Server… open Welcome; ⌘W no longer closes a Start tab; Close Window closes the projects one by one, then Welcome |
| File (Welcome) | Open Folder… ⌘O, Connect to Server…, Close Window ⇧⌘W (hides) | The same; Close Window hides it while the main window is open, else asks to quit |
| The ☰ menu | Open project… ⌘O, **Settings…** (cog), This Mac ›, … | Open project… ⌘O, **Welcome** (house), This Mac ›, …; the shorter Start-page-alone menu goes |
| The This Mac menu | Rings, Devices (every device), Connect to Server…, the device in front… | Rings, the devices with open projects, **Open on Another Device…**, the device in front… (per question Q725) |
| The title bar's `+` | The `+` list | Welcome, on the device in front's page |
| Dock icon | The main window | The main window, else Welcome |

## Words on screen

Words that only move (Recent and its groups, Start an Analysis and its
steps, the device pages, General, Agents…) stay as they are. These change
back, or change because their page moves:

| Where | Now | After the change back |
|---|---|---|
| The window's title | Settings | Welcome to Sandhill |
| ☰ menu | Settings… (cog) | Welcome (house) |
| This Mac menu | Connect to Server…; a Devices heading; Not connected, Connecting…, Connection failed | Open on Another Device…; no heading; only devices with open projects (question Q725) |
| Start an Analysis | three choices | a fourth again: **A project folder** / "Open it as a project, with everything Sandhill has." |
| Recent, empty | "Nothing here yet" and its line, no buttons | The same with **Start an Analysis** and **Open Folder…** |
| AI pane, signed out (question 392's words) | …start a conversation: Settings, then Agents. | …start a conversation: Settings, then Agents in Welcome. |
| Explore a Table, no AI | …go to Settings, then Agents. | …go to Settings, then Agents in Welcome. |
| Explore a Table, R not ready | …Open R and Python in Settings to see what's missing. | …Open R and Python in Welcome to see what's missing. |
| An agent turned off | Choose an agent on Settings → Agents. | Choose an agent on Welcome → Agents. |
| The usage line, read aloud | Plan limits on Settings → Agents → Usage | Plan limits on Welcome → Agents → Usage |
| R and Python's set-up | You can also set up later from R and Python in Settings. | …from R and Python in Welcome. |
| IRkernel's install card | …under R and Python in Settings. | …under R and Python in Welcome. |
| Imaging's review (new since the move) | …Check and Repair is on R and Python in Settings. | …Check and Repair is on R and Python in Welcome. |
| Imaging's added note (new since the move) | In Settings → R and Python it shows under sandhill-imaging. | In Welcome → R and Python it shows under sandhill-imaging. |
| The Start tab's capsule, the `+` list's heading | Start; Recent | (gone with them) |

**Kept as they are today**, though they named Welcome before the move,
because the link to a server is Sandhill's now, not Welcome's: "Close
projects on this server before disconnecting.", "Disconnect from this
server. Its work keeps running.", "Connect to see this device's projects.
Kernels and other work on the server keep running while Sandhill is
disconnected." Also kept: Recent's "Other projects on 2 devices that
aren't connected are not shown." (question 450).

## Settled decisions it rewrites

Rewritten only when building (the last stage), each keeping its earlier
date and saying until when, as the move's rewrite did. Proposed words:

1. **`window.md`, the file's first line**: "…the title bar, the Start page
   and the Settings window (Welcome until 2026-12-01)" becomes "…the title
   bar and Welcome (the Settings window from 2026-12-01 to 2026-12-06)".
   The heading "Title bar, windows, the Start page and Settings" becomes
   "Title bar, windows and Welcome".
2. **`window.md`, Layout**: "The Settings window (Welcome, renamed on
   2026-12-01) keeps Welcome's own look." becomes "Welcome keeps its own
   look." The ☰ menu's device row comes "after Welcome (Settings… from
   2026-12-01 to 2026-12-06)".
3. **`window.md`, the title bar's buttons**: "Home is the ☰ menu's
   Settings…, after Open project…, with the cog (its Welcome, with the
   house icon, until 2026-12-01)" becomes "Home is the ☰ menu's Welcome,
   after Open project…, with the house icon (Juanjose, 2026-12-06; its
   Settings…, with the cog, from 2026-12-01 to 2026-12-06)".
4. **`window.md`, the device capsule's menu** (if question Q725 is A): "Its
   menu lists the devices with open projects (how many, a dot for
   attention), choosing one brings back its project used last, then Open
   on Another Device… (Welcome on the device in front's page), then the
   connection (Juanjose, 2026-12-06, `docs/design/done/welcome-back-plan.md`;
   from 2026-12-01 to 2026-12-06 it listed every device and Connect to
   Server…)."
5. **`window.md`, Windows**: "There is one main window: Window → New Window
   went (… question 434 …)" becomes "There is one main window; Window → New
   Window opens Welcome (it was gone from 2026-12-01 to 2026-12-06,
   question 434)". "The Settings window (Welcome until 2026-12-01) is its
   own window" becomes "Welcome is its own window"; "(the main window,
   Settings, a Data Explorer of its own)" becomes "(the main window,
   Welcome, a Data Explorer of its own)".
6. **`window.md`, Starting and quitting**, rewritten whole: "Starting and
   quitting (Juanjose, 2026-12-06: "能不能再改回去，现在看起来很不适应";
   `docs/design/done/welcome-back-plan.md`): Sandhill starts on Welcome alone,
   on Recent, or on Start an Analysis when nothing is recent and no page
   was picked. The projects open at the last quit appear first in their
   Recent groups, one click away, and their kernels keep running if Keep
   Running was chosen (Juanjose, 2026-11-25); reopening one brings back
   its files and tabs (question 446). Projects on a server Sandhill was
   uninstalled from, or one under maintenance, stay first in Recent,
   saying Not connected, and a press opens the server's page in Welcome,
   never connecting (question 445). A folder named on the command line
   opens in the main window. `+` brings Welcome up beside the main window
   on the device in front's page, as do the ☰ menu's Welcome and Window →
   New Window, and the project chosen opens there, Welcome hiding. Closing
   the main window closes its projects one by one, each asking as its ×
   does, and brings Welcome back, as closing its last project does;
   closing Welcome while the main window is open hides it, and with none
   open quits, after the quit question. The Dock brings the main window
   forward, else Welcome. From 2026-12-01 to 2026-12-06 Sandhill started
   on the main window, reopening last time's projects (questions 435 and
   446) or showing its Start page, and closing the main window asked the
   quit question."
7. **`window.md`, The Start page**, removed, leaving one line of history:
   "The main window's Start page, the `+` list and the Start tab
   (Juanjose, 2026-11-30, questions 428–433) went on 2026-12-06; the File
   menu keeps Open Folder… ⌘O (on the device in front), Start an
   Analysis… and Connect to Server…, which open Welcome (question 447;
   question Q727)." Closing a project keeps "brings forward another on its
   device, else one on another device (question 441)", ending "else
   Welcome comes back".
8. **`window.md`, the Settings window paragraph** becomes Welcome's:
   "Welcome's sidebar and content reach the window top; the sidebar is
   Start (Recent, Start an Analysis, R and Python), Devices (each device,
   Connect to Server…), then Settings (General, Agents, Resources and
   Storage, Trusted Folders), one row selected with its page on the right
   (Juanjose, 2026-11-19 to 2026-11-27, and again 2026-12-06; from
   2026-12-01 to 2026-12-06 it was the Settings window, opening on
   General). ⌘, and Sandhill → Settings… open it on General. Ten rows with
   two devices (…questions 189–191)…", the rest as today.
9. **`window.md`, the device rule and one name**: "every Settings page",
   "the device chosen in Settings", "also when Settings wasn't open",
   "Settings' choice" and "The device chosen in Settings and the device in
   front of the main window" say Welcome; a device's one name shows "in
   Welcome, title-bar capsules, cards and menus".
10. **`window.md`, Recent**: "Recent (on the Start page, and the `+` list)
    lists…" becomes "Recent lists…"; "The selected page or device in the
    Settings window's sidebar" becomes "in Welcome's sidebar"; "An empty
    Recent says what will show (Start an Analysis and Open Folder… are
    beside it on the Start page, 2026-12-01; it offered them itself until
    then)" becomes "An empty Recent says what will show and offers Start an
    Analysis and Open Folder… (they stood beside it on the Start page from
    2026-12-01 to 2026-12-06)"; "Resources and Storage is a Settings page"
    becomes "a Welcome page"; the ⋯ menu is "the same in Recent and on a
    device's page" (no Start page or Start tab).
11. **`window.md`, Choosing folders**: "folders dropped anywhere on the
    main window open as projects on this Mac, also over an open project,
    and a table dropped on the Start page opens in Explore a Table
    (2026-12-01; onto Welcome until then)" becomes "folders dragged from
    Finder onto Welcome open as projects on this Mac and tables open in
    Explore a Table; folders dropped anywhere on the main window open as
    projects on this Mac too (2026-12-01, kept on 2026-12-06, question
    Q728)".
12. **`window.md`, Settings**: "the Settings window (Welcome's Settings
    group until 2026-12-01, called Manage until 2026-11-27 …) starts with
    General" becomes "Welcome's Settings group (called Manage until
    2026-11-27 …; a window of its own from 2026-12-01 to 2026-12-06)
    starts with General"; "This reverses "there is no separate settings
    window" (2026-11-15): the Settings window is Welcome itself (Juanjose,
    2026-11-30)" becomes "There is no separate settings window (2026-11-15,
    again since 2026-12-06)".
13. **`window.md`, Guided projects**: "(data from my own experiment, a
    table someone gave me, a study in GEO; a project folder is Open
    Folder…, beside them on the Start page, since 2026-12-01)" becomes
    "(data from my own experiment, a table someone gave me, a project
    folder, a study in GEO; from 2026-12-01 to 2026-12-06 a project folder
    was Open Folder…, beside them on the Start page)".
14. **`window.md`, Sandhill's own R and Python**: "the first time Sandhill
    runs, the Start page shows a "Set up R and Python" row … its Set Up…
    opens Settings → R and Python on the first of three steps (…question
    431; Welcome asked by itself until then)" becomes "the first time
    Sandhill runs, Welcome asks in three steps (on R and Python; from
    2026-12-01 to 2026-12-06 the Start page's "Set up R and Python" row
    offered it, question 431)". "Getting Ready is renamed R and Python
    (Settings → R and Python since 2026-12-01; Start → R and Python in
    Welcome until then)" becomes "(Start → R and Python in Welcome;
    Settings → R and Python from 2026-12-01 to 2026-12-06)". "Signing in
    stays on Settings → Agents" stays (Agents is in Welcome's Settings
    group).
15. **`devices.md`, Quitting and closing**: "Closing the last project shows
    the main window's Start page, and closing the main window … asks the
    quit question at once … The quit question always shows in the main
    window; closing the Settings window only hides it and never asks"
    becomes "Closing a project alone still returns to Welcome when it is
    the last; closing the main window closes its projects one by one,
    asking as each one's × does, and brings Welcome back (Juanjose,
    2026-12-06; from 2026-12-01 to 2026-12-06 closing the last project
    showed the Start page and closing the main window asked the quit
    question at once). The quit question shows in the main window while it
    is open, else in Welcome; closing Welcome while the main window is
    open only hides it."
16. **`devices.md`**: Sandhill's Files "shows the device chosen in
    Settings" becomes "in Welcome"; the damaged helper "the server's page
    in Settings says" becomes "in Welcome says"; imaging's CUDA runtime
    "list it in Settings" becomes "list it in Welcome's R and Python".
17. **`editor-and-kernels.md`**: "On Settings → R and Python" (two places)
    becomes "On Welcome → R and Python".
18. **`agents.md`**: the signed-out line goes back to "…Settings, then
    Agents in Welcome." (question 392's words; "…Agents." from 2026-12-01
    to 2026-12-06); "the device chosen in Settings" becomes "in Welcome".
    "Settings → Agents", "Settings → General" and the like stay: Settings
    is Welcome's group again, and ⌘, opens it.
19. **`look.md`**: "The Settings window (Welcome, renamed on 2026-12-01)
    keeps Welcome's look. The main window's Start page uses the middle
    column's surface …, its boxes and choices with a stronger hairline in
    Dark, #333333 (`look::start_line` …)" becomes "Welcome keeps its look
    (the main window's Start page, with its stronger #333333 hairline in
    Dark, went on 2026-12-06)". "The Settings window's" becomes
    "Welcome's" in the title strip, the See-through slider's reach, the
    selected sidebar row, the groups of rows, the dialogs, the close
    button's rows and the page titles; "and the Start page's" goes from
    the groups and close-button lines, and "(the Start page's headings are
    at the title size, semibold)" goes.
20. **`CLAUDE.md`** (fixed when building, not now): the decisions list's
    "the title bar, windows, the Start page, the Settings window, choosing
    folders" becomes "the title bar, windows, Welcome, the Settings group,
    choosing folders"; the UI rules' "`welcome::widgets::button` in the
    Settings window" becomes "in Welcome"; the design docs list gains this
    plan.

## Stages to build it

Each stage leaves the app working, gets `cargo fmt`, `cargo clippy
--all-targets -- -D warnings` and `cargo test` in `app/`, and Juanjose sees
it before the next. No change to the daemon is needed. Much of the old code
comes back from git as it was before the move: `git show dca53975^:<file>`
(Welcome's sidebar, first-run offer, quit card, opening on Start an
Analysis when nothing is recent), `git show 4dcf092f^:<file>` (starting on
Welcome, closing projects one by one, New Window) and
`git show 23a68728^:app/src/device_menu.rs` (the old This Mac menu).

1. **Welcome holds Recent and Start an Analysis again.** Its sidebar is ten
   rows in three groups; its title is "Welcome to Sandhill"; it opens on
   Recent, or on Start an Analysis when nothing is recent and no page was
   picked; Start an Analysis has its fourth choice; an empty Recent offers
   its two buttons; folders and tables dropped on Welcome open; the quit
   question shows in Welcome when no main window is open. Links that ask
   for Recent, Start an Analysis or Explore a Table open Welcome's own
   pages instead of the Start page. The Start page is still there this
   stage. The check aid finds the window by its old title, and `settings
   …` stays another name for `welcome …`.
   Tests: the sidebar's ten rows and three headings in order
   (`welcome_sidebar`); opening on Recent and on Start an Analysis when
   nothing is recent, unless a page was picked; ⌘, on General
   (`welcome`); the empty Recent's buttons; a folder and a table dropped
   on Welcome; A project folder opening the folder window; the microscope
   images and Name and place steps from Welcome (`images_start`, moved).
   Built on 2026-12-06 (tests `welcome_start`, `welcome_sidebar`,
   `welcome`, `images_start`). One thing the plan didn't say: Welcome
   reads the devices' projects again as its window opens, as bringing it
   back already did, because the main window's Start page may have read
   them first; without it Welcome never learnt that nothing was recent.
2. **Sandhill starts on Welcome.** No reopening at start; last time's
   projects first in Recent; a folder on the command line opens the main
   window; Welcome's first-run R and Python offer comes back; the Start
   page's set-up row, the reopen list and the waiting tabs go.
   Tests: a first start shows Welcome moving to R and Python's first step
   until Set up later (`first_start`, rewritten); a start after a quit with
   projects open shows Welcome with them first in Recent and none reopened,
   their tabs coming back when one is opened (`start_reopen`, rewritten,
   with `tabs_back`); an uninstalled server's projects stay first and don't
   connect. Only the automatic reopening goes: the list of last time's
   projects stays (Recent puts them first from it), and each project's
   saved tabs, kept with the project, stay untouched. The 30 test files that wait for the Start page as they begin
   wait for Welcome instead and press ⌘O there: 8 of them through the
   shared helper `support::open_project`, which changes once, the rest
   in their own first lines.
   Built on 2026-12-06 (tests `first_start` and `start_reopen`, rewritten;
   `tabs_back`, `welcome`, `welcome_start`, `guided`, `python_choice`,
   `geo` and `server_helpers` starting on Welcome; 19 files that begin
   with ⌘O, and the shared helpers `support::open_project` and
   `support::recovery`, waiting for Welcome instead of the Start page).
   What the plan didn't say:
   - **Closing Welcome alone asks to quit**, as before 2026-12-01: with
     Sandhill starting on Welcome and no main window open, Welcome's red
     button would otherwise leave Sandhill running with no window. This is
     the one part of stage 3 brought forward; the rest of stage 3 (the
     last project or the main window closing bringing Welcome back, New
     Window) is still to build.
   - **The three tests of the Start page itself** (`start_page`,
     `plus_list`, `device_menu`) start the main window on its Start page
     through a test helper (`support::start_page_config`), as Sandhill
     started until now, instead of waiting for Welcome: they test the Start
     page, the `+` list and the This Mac menu's devices, which go in
     stage 4.
   - **A folder named on the command line** opens the main window alone,
     as before 2026-12-01, without Welcome.
   - **Last time's projects on an uninstalled server** (question 445) stay
     in the saved list as before: as Sandhill starts it notes them
     (`shell::keep_left_out`) and the main window keeps them when it saves
     its own.
3. **Closing as before.** Closing the last project closes the main window
   and brings Welcome back; closing the main window closes the projects
   one by one, Cancel stopping it; closing Welcome hides it while the main
   window is open, else asks to quit; Window → New Window opens Welcome;
   the Dock brings the main window, else Welcome.
   Tests: the last project closing brings Welcome back and the main window
   is gone; closing the window with an unsaved file asks, and Cancel keeps
   the window; with an edited linked data file it asks "Save changes to the
   original?"; closing Welcome alone asks "Quit Sandhill?"; closing Welcome
   with the main window open hides it; New Window shows Welcome.
   Built on 2026-12-06 (new test `closing`; `tabs_back`, `welcome`,
   `plus_list` and `start_page` changed where they closed the last
   project). Closing Welcome alone was built in stage 2, and the Dock was
   already right. What the plan didn't say:
   - **The Start page and the Start tab are still there until stage 4.**
     Once no project is left, the main window closes and any Start page or
     Start tab goes with it; closing the window when it holds only a Start
     page closes it at once. ⌘W still does nothing on a Start page alone.
   - **"As it was left"** is the page Welcome was on when it stepped
     aside. Opening a folder from Welcome leaves it on that device's page,
     so that is where it comes back, unless another page was picked since.
   - **An explored table's "Keep the plots and steps…?"**, asked while
     the window closes, closes that project alone when answered; the other
     projects stay open, as before 2026-12-01.
   - **The first risk below is back**: each project that closes leaves the
     list of open projects, so after closing the window and quitting from
     Welcome, Recent puts nothing first at the next start.
   - **The Start page's own tests** couldn't close the last project to get
     the page back. `start_page` now checks Explore a Table and the narrow
     layout before any project opens, and the dropped folder and the
     Recent row on a Start tab beside a project. `plus_list` opens atac
     before closing gbm.
   - **A main window opened from Welcome just as the old one closed**
     keeps its own place in the app: the old one, going, no longer clears
     it.
   - The check aid's `window` is Window → New Window again, and
     `close-window` closes the projects one by one.
4. **The main window's own ways back, and the new parts removed.** `+`
   opens Welcome on the device in front's page; the ☰ menu's Welcome with
   the house; the This Mac menu as before (question Q725); the Guide's
   Start Again and ATAC's Start an Analysis… open Welcome's Start an
   Analysis on the analysis's device, and Use a Server… opens Welcome with
   the Connect to Server card. Then the Start page, the `+` list, the
   Start tab, the Start page's look and the check aid's `start …` commands
   are removed (code list below).
   Tests: the This Mac menu lists the devices with open projects, and Open
   on Another Device… opens Welcome on the device's page (`device_menu`);
   `+` opens Welcome on the device's page; the Guide's links open Welcome
   (`start_again`); `start_page.rs` and `plus_list.rs` tests are deleted.
   Built on 2026-12-06 (tests `device_menu`, with `+`, and `start_again`
   rewritten; `window_frame` and `welcome` for the ☰ menu's Welcome;
   `start_page.rs`, `plus_list.rs` and the test helper that opened the
   main window on its Start page deleted). What the plan didn't say:
   - **The two menus' own words came with them**: the ☰ menu's Welcome
     with the house, and the This Mac menu's Open on Another Device…,
     with no Devices heading and no device states. The other words in the
     table above wait for stage 5.
   - **Open Folder… from the main window** (⌘O, the ☰ menu's Open
     project…) shows this Mac's folder window as before, leaving Welcome
     as it is. On a server it now opens Welcome on that server's page with
     Sandhill's chooser, since the chooser drew over the main window from
     the Start page.
   - **A folder dropped on the main window** still opens on this Mac
     (question Q728); a problem opening it shows in Welcome.
   - **The main window only ever holds projects.** It never opens empty;
     should it ever be asked to, Welcome shows instead.
   - **Gone with the Start page as well**: its own link to a device
     (followed by the This Mac menu's Connect, Disconnect and Restart on a
     Start page), the "Devices" check of every device's state, and the
     server just added coming to the front in the main window; once added,
     Welcome stays on the server's page.
   - **Boxes keep the usual line** (`widgets::box_line`, which gave the
     Start page its stronger line in Dark).
   - The check aid's `welcome open HOST PATH` still works while Welcome's
     window is closed; `welcome analysis-…` now needs Welcome open. A new
     check aid command, `plus`, presses the title bar's `+` (for the
     pictures of stage 4).
   - **The `welcome` screen test waits about a second and a half** after
     the ☰ menu brings Welcome back on This Mac's page: Welcome reads the
     projects again as it comes back, and a row pressed meanwhile could be
     lost. No sign says when that reading ends.
5. **Words and decisions.** The on-screen words above; the settled
   decisions rewritten with their dates; `CLAUDE.md`'s lines; this plan
   moved to `docs/design/done/`.
   Tests: the tests that check those words; every `app/` check.
   Built on 2026-12-06. What the plan didn't say:
   - **No screen test checked these sentences**, so `first_start` now
     checks the first start's "You can also set up later from R and
     Python in Welcome."; the others are words only.
   - **The window's title, the ☰ menu's Welcome, the This Mac menu's
     Open on Another Device…, the fourth choice and the empty Recent's
     buttons** came back with stages 1 and 4, where those parts were
     built.
   - **The decisions' wording is the plan's**, with the links pointing at
     this plan in `docs/design/done/`. In `window.md` the opening of the
     old Settings window paragraph (the ☰ menu's Settings… and closing it
     only hiding it) went too: both are in the new Starting and quitting
     paragraph. In `look.md` the Start page's sentence, which named the
     main window's own Button for it (question 437), went whole.
   - **Comments in the code** that called Welcome the Settings window say
     Welcome.

### Code that goes, comes back, or stays

- **Goes**: `app/src/welcome/start_page.rs` (the Start page, 569 lines),
  `app/src/welcome/plus_list.rs` (the `+` list, 231 lines), Recent's
  `plus_rows`, the Start tab in `app/src/shell.rs` and
  `app/src/shell/rules.rs`, the reopening at start (`shell::at_start`,
  `rules::reopen`) and the waiting tabs (`Shell::waiting`, `wake`,
  `waits`), the `Surface::Start` view of Welcome and its `is_start()`
  branches (in `welcome/projects.rs`, `welcome/start_analysis/mod.rs`,
  `welcome/devices.rs`, `quick/welcome.rs`), `widgets::OnStartPage`,
  `look::start_line` and the `START_…` sizes, the check aid's `start …`
  commands, and the tests `app/tests/start_page.rs`, `plus_list.rs` and
  `start_reopen.rs` (rewritten as a start-on-Welcome test).
- **Comes back** (from git, as it was): Welcome's three-group sidebar and
  its title, `ready::offer_first_setup` and the first-run steps, opening on
  Start an Analysis when nothing is recent (`welcome::fetched`,
  `page_chosen`), the quit card in Welcome, `Shell::close_all` (closing the
  window's projects one by one), New Window in the menus, and the old This
  Mac menu's device rows and Open on Another Device….
- **Stays** and is shared by Welcome: the app's one list of devices
  (`crate::devices`), Recent's grouping function and its test, the device
  pages, the pages of General, Agents, R and Python, Resources and Storage
  and Trusted Folders, the Connect to Server card, the restoring of tabs
  when a project reopens, and Recent's lines for devices not connected.

## Risks

- **Closing the main window one by one empties the list of last time's
  projects.** Each project that closes leaves the list Sandhill keeps for
  "open at the last quit", so after closing the main window and then
  quitting from Welcome, Recent puts no project first next time. That is
  how it was before the move; the move's stage 4 only fixed it because the
  window then quit instead.
- **Tests.** 30 test files start by waiting for the Start page (8 of
  them through one shared helper); each test's first screen becomes
  Welcome. Tests of the Start tab, the `+` list and the reopening
  at start are deleted or rewritten.
- **Habits of the last five days.** ⌘, still opens the settings, and ⌘O
  still opens a folder from the main window; `+` now brings up a window
  instead of a list, and closing the window no longer quits.
- **Long work in Welcome** (installs, GEO downloads, sign-ins) lives in the
  app's list of devices since the move, which stays, so hiding Welcome
  never stops it. Done wrong, closing Welcome alone could quit while such
  work runs; the quit question already names running work.
- **Words written since the move** name Settings (imaging's two lines,
  the helper decision); they are in the lists above so none is missed.
- **The decisions get longer**: each rewritten one keeps its dates, as the
  move's did.

## Open questions

None left: Juanjose answered all six on 2026-12-06, each with its
recommended answer (A), and approved the plan (above, "His answers to the
open questions"). Kept as he was asked them:

- **Q724. Reopening last time's projects at start.** A (recommended): it
  goes; Welcome opens on Recent with those projects first, one click away,
  as before 2026-12-01 and as part 1 asks. B: keep it as a choice on
  General, "Reopen last time's projects at start", off unless you turn it
  on; with it on, they reopen with their tabs and Welcome stays hidden.
  Why A: you asked for Welcome first; B is extra to build and test.
- **Q725. The This Mac menu's devices.** A (recommended): as before: the
  devices with open projects, then Open on Another Device…, which opens
  Welcome on the device's page. B: keep today's list of every device with
  its state, and Connect to Server…, in the menu as well as in Welcome.
  Why A: part 3 puts devices back in Welcome; B keeps two places for the
  same list.
- **Q726. The Start tab.** A (recommended): it goes; Start an Analysis
  happens in Welcome, and the Guide's Start Again opens Welcome there. B:
  keep it, so Start an Analysis… from the File menu or the Guide opens a
  Start tab beside your projects instead of Welcome. Why A: Welcome's
  Start an Analysis does the same job, and you asked for it back there.
- **Q727. The File menu's Start an Analysis… and Connect to Server…**
  (added 2026-12-01). A (recommended): keep them, opening Welcome on Start
  an Analysis and the Connect to Server card over Welcome. B: remove them,
  as before. Why A: nothing is lost and they are one more way to Welcome.
- **Q728. Folders dropped on the main window** (open as projects on this
  Mac, added 2026-12-01). A (recommended): keep it, and dropping on Welcome
  works again too. B: only on Welcome, as before. Why A: handy, and
  nothing else uses that drop.
- **Q729. Approve this plan?** Approve, or change it (say how in the
  note). Approving also approves the words above and the decisions'
  proposed wording; building then starts with stage 1.

## Not changed

- Project settings stay with each project (☰ → Project settings…).
- What General, Agents (and its tabs), R and Python, Resources and
  Storage, Sandhill's Files and Trusted Folders show and do.
- The quit, close and folder trust cards, their words and buttons.
- One main window; one device at a time in the title bar; a device's one
  name everywhere.
- The ☰ menu's "Open project…" keeps its name.
