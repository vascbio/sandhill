# Window

Settled decisions about the window, its panes, the title bar and Welcome
(the Settings window from 2026-12-01 to 2026-12-06).
Moved here unchanged from `CLAUDE.md` on 2026-11-15; where an older plan
differs, this wins.

## Layout and pane sizes
- Window layout (Juanjose, 2026-11-28, his own design, drawn from his
  picture: `docs/design/xcode-layout-plan.md`, drawings in
  `docs/design/ui/xcode-layout/layout-page.html`; it replaces the three
  columns 1:2:1 and two pane groups of 2026-11-02): three flat columns,
  the left one 260 points wide and the rest 3 : 2 between the middle and
  the right (Juanjose, 2026-12-31, Q1728, "Column widths" below; 2 : 5 : 3
  of the window's width until then, question 326), meeting edge to edge
  with no line between them (Juanjose, 2026-11-29: "remove the grey
  vertical grey lines between column panes"; split by thin lines until
  then; on Liquid Glass the middle and the right one look the same, with
  a thin line between them: Juanjose, 2026-12-31, Q1729, look.md's Liquid
  Glass): their backgrounds set them apart, and their edges still drag,
  with an ink line on hover and while dragging (Q1501 A, 2026-12-18).
  The highlight spans the whole shared edge, from below the title bar
  to the bottom on both sides and across the middle above the Console,
  even when folded (Juanjose, 2026-12-29). Nothing floats. The line over
  the Console and lines inside panes stay. Their backgrounds are Finder's
  (Juanjose, 2026-11-29: "I'd like to have left and right column of
  sandhill the same left background pane settings of finder, and the mid
  column has the same background settings as right column of finder"):
  the left and right columns are Finder's sidebar, the middle Finder's
  file list (how, in look.md's Glass, colours and tabs). This replaces his
  note after stage 2 (2026-11-28): "use the same pane style of welcome for
  main windown. mid and right columns in main window same as the righ pane
  in welcome." Welcome keeps its own look. Left: Files, Variables, Git
  and Packages as icon tabs at its top, one shown at a time (question
  322; Kernels was a fifth tab until Juanjose, 2026-11-29: "move the
  kernels tab in the left column to the device capsule": the kernels are
  in the device menu, below, and a project saved on Kernels opens on
  Files). The side columns' tabs are Xcode's (Juanjose, 2026-11-29: "use
  xcode's style of tabs in left and right columns"; how, in look.md's
  Tabs and capsules). Middle: the editor, with the Console panel under it, whose header
  holds Console, Terminal and Jobs as tabs (question 323) and what the
  one in front puts beside them: the Console's kernel picker and tools,
  the Terminal's "+" and its terminals' tabs (Juanjose, 2026-12-14,
  Q1354, Q1355; `editor-and-kernels.md`). Right: the AI,
  the Viewer and Help as icon tabs (question 324; Plots was the second
  until Juanjose removed it, 2026-12-07, question 847). A pane with
  tools (Files, Git, Packages) keeps them in a row under the icon
  tabs that names the pane (question 354). The pane's name shows only on
  its picked tab, and the row no longer repeats it: the row holds the
  tools alone, at its right as before, and keeps its height when it has
  none (Git outside a repository); it names the pane again only while
  the column is too narrow for the tab to show the name, and the screen
  reader hears it as the pane's toolbar (Juanjose, 2026-12-20). There is no status bar
  (Juanjose, 2026-11-23; `docs/design/no-status-bar-plan.md`): the panes reach
  the bottom of the window. A small popup stack over the bottom right
  shows problems until dismissed with ×, notices for a few seconds, and
  compress or extract progress until the task ends. The newest is at the
  bottom. While the AI shows, the stack is above its message box and a
  card over that (Run, Trust), so that it covers neither Send nor Run
  (Juanjose, 2026-12-25, Q1835). Each card floats on the shared surface and has a small mark of
  its kind: a problem's warning in red, a notice's tick and an archive's
  folder, faint (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`). The device menu starts with resource rings, CPU and memory
  first, for the project's device. Selecting a ring opens its details.
  Below are the device and its connection, its running kernels and the
  files using them, and its existing connection actions. Resource usage
  is measured while the menu or its resource details are open. Since
  the Kernels tab moved there (Juanjose, 2026-11-29: "move the kernels
  tab in the left column to the device capsule") the kernels are
  everything that tab had, for the whole device: this project's first,
  each row its language, name, a dot while busy and what uses it (this
  window's document and Console, another open project by its name, or
  "unused"), its Shut down asked in the row (Escape is Cancel), Try again
  or Force stop for one that didn't stop, "Shut down N unused sessions",
  and a press on a row shows the kernel in its project's Console. "Shut
  down N unused sessions" stops only this project's idle kernels that
  nothing open uses, as the Kernels tab did (Juanjose, 2026-11-29, his
  answer); other projects' kernels, those kept running at quit too, are
  safe from it, and each row's own Shut down still works for any kernel.
  A long list scrolls, about six rows showing ("and N more" went, so
  every kernel can be shut down); "No kernels running" when there are
  none. The menu's order stays, rings first. It is 420 points wide, so a
  kernel's Shut down question names it whole ("Shut down Python 3.13?";
  Juanjose, 2026-11-29; 340 before cut it short), and Escape closes it
  wherever the keyboard is, the Console's input included (Juanjose,
  2026-11-29; the input kept Escape before). The words "A kernel didn't
  stop when asked. It is still in the device menu: Try again, or Force
  stop." are his (2026-11-29). The ☰ menu has a row with the device's
  name and logo (for example "This Mac"), after Welcome (Settings… from
  2026-12-01 to 2026-12-06), that opens the
  same menu under the ☰ button (Juanjose, 2026-11-29: another way in,
  shown always, not only while the left column is hidden; no item in
  the Mac's menu bar), so the device menu and its kernels are reached
  with the left column hidden too.
  An ordinary project shows every column at first (the guided layout,
  below, starts with fewer). Columns hide (Juanjose, 2026-11-28,
  question 327) by the title bar's sidebar button (the left column), the
  two buttons at its right (the Console and the right column; in one
  capsule until 2026-11-29), the Console's fold button, which minimizes
  Console, Terminal and Jobs to their tab bar and the Console's input line
  (Juanjose, 2026-11-29; `editor-and-kernels.md`; "Fold the Console",
  "Unfold the Console";
  question 362; a tab picked there opens them again), and by dragging a
  column's edge past half its narrowest; the Console minimizes instead, and a
  column hidden so comes back at the width it had (Juanjose, 2026-11-29,
  question 388). The window never hides a column by itself. A hidden
  column's room goes to the editor. The narrowest widths are 180 points
  for the left column, 360 for the middle and 240 for the right (question
  358). The open Console is never lower than its tabs, the prompt and one
  line over it, also in a low window: 92 points at the usual text sizes
  (Juanjose, 2026-12-25; 80 hid that line under the tabs). View has Left Panel ⌘B, Right Panel ⌘I (question 358) and Console
  ⌘J; the ☰ menu's Show editor hides the middle, whose room goes to the
  right column, or the left when the right is hidden; one column always
  stays, and opening or running a document shows the middle again
  (Juanjose, 2026-11-13).
  The panes' size buttons (2026-11-13 to 2026-11-26: fold to the title row,
  fill the column, maximize) are gone with the design. A pane fills the
  window below the title bar instead (Juanjose, 2026-11-28, question 363;
  how, 2026-11-29, question 379): a double-click on its top row (a side
  column's icon tabs, the editor's bar, the Console's tabs), or View ▸
  "Fill the Window" ⌃⌘↩, which fills the pane last clicked in, or the
  editor (question 388). The same again, or Escape once popups are
  closed, brings the other panes back; while a pane fills the window, a
  column's button brings the panes back with that column shown, or hidden
  if it was the one filling (question 388). Filling the window is never
  saved.
  The title bar's buttons that show and hide columns follow Apple's look
  (Juanjose, 2026-12-06: "I want Apple's look"; this replaces the
  three-column family of 2026-11-26), drawn for Sandhill in Lucide's
  line, not copied from Apple's symbols: the left panes' is a window with
  a narrow sidebar on the left, set off by a line, with three short list
  lines in it ("Show or hide the left panes" ⌘B), the right panes' its
  mirror ("Show or hide the right panes" ⌘I; question 358), and the
  Console's the same window with a panel along the bottom and a short
  line of text in it ("Show or hide the Console" ⌘J; question 388). As in
  Apple's apps, a button stays the same whether its column is shown or
  hidden, in the same muted colour as search and the menu beside it: the
  column appearing or going is the only sign. The middle column's button
  went with the design (2026-11-28). The
  AI tab's conversation row shows the conversation's name
  as plain text, then its buttons, as drawn (2026-11-28); AI replies
  colour code blocks in Python, R, shell, JSON, YAML, TOML, Markdown, SQL,
  diff, HTML, CSS and JavaScript.
- Column widths (Juanjose, 2026-12-31, Q1728, "左栏需要固定宽度吗？";
  `docs/design/liquid-glass-plan.md`):
  - The left column is 260 points, whatever the window's size. Dragged, it
    keeps the points it was dragged to, and the right one stays as wide;
    only the middle gives or takes.
  - The middle and the right share the rest 3 : 2. Dragged, the right one
    keeps its part of what the left one leaves, so it grows with the
    window. A hidden left column's room goes to the middle.
  - In a window too narrow for all three the right column gives way first,
    down to its narrowest, then the left. Not dragged, the left keeps its
    260 points down to a window of 860.
  - Widths dragged before then are kept: each opens once as wide as it was,
    then follows these rules. A column never dragged takes its new width.
  - Beside the AI, a Guide's notes stand next to its results from a window
    of about 1,520 points. In a smaller one they go under the results until
    the right column is dragged narrower or hidden.

## Title bar, windows and Welcome
- Title bar (Juanjose, 2026-11-06): one capsule per project, including multiple
  projects on the same device. The active capsule shows the project name,
  and its open files are tabs of their own after it, as high as the
  capsules, the picked one raised with its × (Juanjose, 2026-11-28, his
  design; question 388; they were inside the capsule after a divider);
  inactive ones show the name and file icons. The editor's bar names the
  file in front too (question 360; until 2026-11-28 file labels weren't
  repeated in the editor pane). The title bar follows the columns under
  it (Juanjose, 2026-11-29, his words: "align the splitter of device and
  project capsules to the splitter of left and mid column. When hiding
  the left column, also hide the device capsule. Reduce the capsule
  height by 2px."; "remove the home button in the title bar. User can
  open it from the three-line button in the most upper right corner of
  the window. Do not use the capsule style for the buttons above the
  right column." [the buttons stay plain; since 2026-12-21 the Guided |
  Full capsule stands before them (Juanjose, Q1542 A), below]; then his note: "this mac capsule is next to the
  splitter instead of the traffic lights. do not show space splitter
  between this mac and the project capsules."). Over the left column:
  the Mac's traffic lights and the sidebar button at its start, the
  current device's capsule at its end, its right edge 6 points before
  the edge between the left column and the next, as the projects start
  6 points after it. No divider is drawn there: the thin divider of
  question 388, over that edge from earlier on 2026-11-29, is gone, and
  the columns' backdrops meet at the edge (no line below it either since
  his later note). This Mac follows the edge as the column is dragged. Short of room it cuts its name short; at the
  left column's narrowest (180 points) only its logo and connection dot
  show, the tooltip still naming it; narrower still (a window at its
  narrowest, 720 points, with both side columns shown: they give way
  together and the left column is 154 points) even the logo and dot
  don't fit beside the sidebar button, so the capsule steps aside rather
  than be cut off or reach the sidebar button; it comes back from 158
  points. While the left column is the only one on screen (it fills the
  window) there is no line, and This Mac stays where the line comes
  back. With the left column hidden (its button, a drag, another pane
  filling the window) the device capsule hides too, its menu closing
  unless the ☰ menu opened it, and the projects follow the sidebar
  button. Over the middle and right, after the line: Restricted when
  shown, the project capsules and their file tabs, and a round +. These
  never go past the line between the middle and right columns (Juanjose,
  2026-12-16: "中间栏的标题栏如果打开胶囊过多不能超过中间栏和右边栏的分界线，
  所有胶囊保持在中间栏内"): over the right column the bar holds only its
  buttons [and, since 2026-12-21, the layout capsule and the usage at the
  start of its part (Juanjose, Q1542 A, Q1543), below], and the + stops 6 points short of the line, as the projects
  start 6 after the left one; with the right column hidden the buttons
  end their room. The project in front's tabs (the Guide, the Signal,
  the Pipeline map, the files, a Git diff) show at their own width while
  they all fit, a name at most 240 points; when they don't, they fold
  into one tab naming the one in front, raised as the picked tab, with a
  chevron, whose list has every tab with its ×, and come back as soon as
  they fit: the Terminal's rule (Q1356, `terminal-redesign-plan.md`).
  Folded, they come back only with room left over, where nothing has
  given way: a few points later than the open tabs alone need when the
  folded tab is the wider (Juanjose, 2026-12-21, Q1547: counted with the
  room the other projects' names gave up, the tabs opened and folded
  again every frame, taking a core and a half and about 30 MB a second).
  Short of room even then, the other projects' names give way, then the
  folded tab's and the project's own; the + and Restricted never do.
  Before, the tabs cut their names short and ran on over the right
  column. Juanjose kept this as built (2026-12-16, B1 A on
  `docs/design/ui/title-quota/title-bar.html`). Over the right column, at
  the start of its part, the AI usage: a ring, what is left and when it
  resets (Juanjose, 2026-12-16, U1–U8, `agents.md`'s Accounts and quota),
  going with the right column. [Replaced on 2026-12-21 (Juanjose, Q1542
  A, Q1543, `docs/design/ai-pane-start-plan.md`, after "右边栏顶部工具栏添加
  一个布局切换胶囊，向导模式和完整模式。放在额度显示的左边"): in a project with a
  Guide (a guided analysis or an explored table) the part starts with a
  Guided | Full capsule, the Console's tab track with its white plate,
  its edge in line with the conversation's text, and the usage follows
  it. A press does what View → Guided Layout and Full Layout do. With
  less room its words give way to icons (the Guide's wand, a pane), then
  the usage's reset goes to its tooltip, then the capsule gives way and
  the menus still switch; its room is worked out from the right column's
  width, so it never pushes the bar over the middle column's part. While
  the right column is hidden it stays, just before the buttons, and the
  usage goes. An ordinary project has no capsule.] The right end has plain
  icon buttons, no capsule around any: the Console's and the right
  column's, then search and menu, two groups set apart by space (10
  points, 2 between the buttons of a group). This replaces his design
  of 2026-11-28, "Three groups set apart by space: Home; one capsule
  holding the Console's and the right column's buttons; then search and
  menu" (which replaced question 16's six buttons of 2026-11-26): Home
  is the ☰ menu's Welcome, after Open project…, with the house icon
  (Juanjose, 2026-12-06; its Settings…, with the cog, from 2026-12-01 to
  2026-12-06).
  Everything in the title bar sits as far from its top as from the
  panes (Juanjose after stage 1, 2026-11-28), 5 points each way, the
  space under the capsules being the clear gap he asked for above the
  panes ("build it", question 358; 8 points until Juanjose, 2026-11-29:
  "reduce the 8-point gap to 5"). The capsules and file tabs are a fifth
  taller than a control less 2 points, 28 points at the default size
  (30 from Juanjose after stage 2, 2026-11-28, until 2026-11-29), growing
  with General's Interface size, so the title bar is 38 points at the
  default size and the traffic lights stay centred on the capsules.
  Behind its contents the title bar matches the columns
  below it (Juanjose, 2026-11-29: "Match what's below"), as Finder's top
  follows what is under it: Finder's sidebar above the left and right
  columns, the middle's surface above the middle, each as wide as its
  column and following it as columns hide, are dragged or fill the
  window, with Glass on or off, Light or Dark, in front or behind. Colour
  only: its shape, contents and 5-point gaps stay, and the line under it
  stays. The side columns keep their flat shape below the title bar
  (Juanjose, 2026-11-29: "Keep them flat"), not Finder's rounded,
  inset sidebar of macOS 26. The theme is in the ☰ menu
  (Appearance: System, Light or Dark) and on General. Linux keeps its window controls at the far
  right (Juanjose, 2026-11-23; `docs/design/no-status-bar-plan.md`). One device
  at a time (Juanjose, 2026-11-23; `docs/design/device-switch-plan.md`): the
  current device is the active project's; only its projects' capsules
  show, right after the device capsule, each with the project's chosen
  icon or a folder. The device capsule has the system's logo (Tux for
  Linux, a drawn Mac for macOS, never Apple's logo), name and connection
  dot, and a dot when a project on another device needs attention. Its
  menu lists the devices with open projects (how many, a dot for
  attention), choosing one brings back its project used last, then Open
  on Another Device… (Welcome on the device in front's page), then the
  connection (Juanjose, 2026-12-06, `docs/design/done/welcome-back-plan.md`;
  from 2026-12-01 to 2026-12-06 it listed every device and Connect to
  Server…). Each daemon
  reports its system. Windows (Juanjose, 2026-11-12):
  exactly one main window holds the projects as capsules. It first opens
  at a 13-inch MacBook Air's screen size, 1470 × 956 points, centred and
  never larger than the screen, and after that where it was left, as big
  as it was (Juanjose, 2026-11-28, question 357; it opened maximized, and
  the design drew two thirds of the screen). There is
  one main window; Window → New Window opens Welcome (it was gone from
  2026-12-01 to 2026-12-06, question 434 of
  `docs/design/done/welcome-to-main-window-plan.md`). Welcome is its own
  window, as wide as
  its sidebar and widest page (1036px; Juanjose, 2026-11-13, after half
  the display left empty space beside the lists) and half the display's
  height, at least 800×600 and never resized smaller, never drawn inside
  the main window. A new Sandhill window (the main window, Welcome, a
  Data Explorer of its own) opens on the screen of the Sandhill window
  used last (Juanjose, 2026-11-22: with two monitors the main window
  opened on the other one). [2026-12-04: a cell map of its own is such a
  window too; `docs/design/done/cell-map-plan.md`.]
  Starting and quitting (Juanjose, 2026-12-06: "能不能再改回去，现在看起来很不适应";
  `docs/design/done/welcome-back-plan.md`): Sandhill starts on Welcome
  alone, on Recent, or on Start an Analysis when nothing is recent and no
  page was picked. The projects open at the last quit appear first in
  their Recent groups, one click away, and their kernels keep running if
  Keep Running was chosen (Juanjose, 2026-11-25; from phase 1 of
  `docs/design/done/guide-background-plan.md` on, all but the Guide's own idle
  one, Q1802: "The Guide's own R or Python", below); reopening one brings
  back its files and tabs (question 446). Projects on a server Sandhill
  was uninstalled from, or one under maintenance, stay first in Recent,
  saying Not connected, and a press opens the server's page in Welcome,
  never connecting (question 445). A folder named on the command line
  opens in the main window. `+` brings Welcome up beside the main window
  on the device in front's page, and the ☰ menu's Welcome and Window →
  New Window bring it up on the page it was last left on; the project
  chosen opens there, Welcome hiding. Closing the main window closes its
  projects one by one, each asking as its × does, and brings Welcome
  back, as closing its last project does;
  closing Welcome while the main window is open hides it, and with none
  open quits, after the quit question. The Dock brings the main window
  forward, else Welcome. From 2026-12-01 to 2026-12-06 Sandhill started
  on the main window, reopening last time's projects (questions 435 and
  446) or showing its Start page, and closing the main window asked the
  quit question.
  The main window's Start page, the `+` list and the Start tab (Juanjose,
  2026-11-30, questions 428–433) went on 2026-12-06; the File menu keeps
  Open Folder… ⌘O (on the device in front), Start an Analysis… and
  Connect to Server…, which open Welcome (question 447; question Q727).
  Closing a project brings forward another on its device, else one on
  another device (question 441), else Welcome comes back.
  Welcome's sidebar and content reach the window top; the sidebar is
  Start (Recent, Start an Analysis, R and Python), Devices (each device,
  Connect to Server…), then Settings (General, Agents, Resources and
  Storage, Trusted Folders), one row selected with its page on the right
  (Juanjose, 2026-11-19 to 2026-11-27, and again 2026-12-06; from
  2026-12-01 to 2026-12-06 it was the Settings window, opening on
  General, with Recent and Start an Analysis in the main window). ⌘, and
  Sandhill → Settings… open it on General, and the links from project
  windows on their page and device.
  Ten rows with two devices (eight from 2026-12-01 to 2026-12-06; Juanjose,
  2026-11-27, `docs/design/ui/welcome-sidebar/sidebar-page.html`,
  direction B, questions 189–191): Skills, Connectors and Usage are tabs
  of Agents, and Sandhill's Files opens from Resources and Storage, each
  keeping its row selected, so at 600 points high every row shows and
  the column doesn't scroll (before, Manage had eight rows of four kinds
  and its last four were out of sight on a MacBook). The
  device rule (Juanjose, 2026-11-27): every Welcome page about one device
  (Agents and its tabs, R and Python, Sandhill's Files) shows the same
  device tabs and the device chosen in Welcome, and choosing one there
  chooses it for all of them and connects it, but never a server
  Sandhill was uninstalled from or one under maintenance (connecting
  would install Sandhill there again; the page's Connect does that); a
  link from a project window or its AI pane
  brings that window's device (a server window's "Open R and Python"
  shows the server's, also when Welcome wasn't open), and the links that
  speak of this Mac (Explore a Table's, Start an Analysis's) bring This
  Mac. While something runs in R and Python on one device, that page
  stays on it and Welcome's choice follows it. The device chosen in
  Welcome and the device in front of the main window stay separate. A
  device has one name everywhere (Juanjose, 2026-11-15): the one given
  it, else "This Mac" ("This computer" off a Mac) or the server's ssh
  name, in Welcome, title-bar capsules, cards and menus. Recent lists the
  tables
  explored, then Pinned
  (the star on any device's projects), Open, Running (live kernels or
  agents, not open) and Opened before (the newest few), each project once.
  Devices not connected are left out, with a line under the rows:
  "Projects on 2 devices that aren't connected are not shown.", or "Other
  projects on …" once some of theirs are listed all the same (Juanjose,
  2026-12-01, question 450).
  Rows show live kernels and agent conversations, in a few quiet words at
  the row's right (Juanjose, 2026-11-26; `docs/design/look-refresh-plan.md`,
  idea C): "Codex waiting for you" with the waiting mark, "Claude Code
  working", "Codex ready", "R and Python running", else Open or when it
  was opened. The selected page or device in Welcome's sidebar is raised
  and neutral, like the picked tab, not filled with the accent
  (`look::selected()`, question 7). An empty Recent says what will show
  and offers Start an Analysis and Open Folder… (they stood beside it on
  the Start page from 2026-12-01 to 2026-12-06); Trusted Folders' × shows
  on reach; Resources asks Stop, Force Stop and Clean on a card over the
  dimmed window, since they affect everything running on the device (Juanjose,
  2026-11-26; first asked in the action's row): the card says what will
  stop or be deleted, then Cancel and the red verb; Escape, or a press on
  the dimmed window, is Cancel. Devices can be renamed and
  projects given a built-in folder/file icon; both are this Mac's app
  settings, never written to the device or folder. Resources and Storage is
  a Welcome page, also from a project window's device menu, never a dialog.
  Project rows (Juanjose, 2026-11-14) have a ⋯ menu (also on right-click): Save
  All Files, Stop All Kernels (confirmed), Close Project, Change Icon,
  Remove from Recent (Juanjose, 2026-11-21), the same in Recent and on a
  device's page. In Recent and on this Mac's
  device page, local projects also have Reveal in Finder (Juanjose,
  2026-11-25).
  Every row in Recent, explored tables included, has a × while the pointer
  is over it (always, when its
  folder is gone) that takes it off the list and leaves the folder as it
  is; a project with kernels running stays under Running until they stop.
  The rows of projects on a server Sandhill was uninstalled from, listed
  while it isn't connected (question 445), have no star, ⋯ or ×, which
  need the server's link; a press opens the server's page, and Pin and
  Remove from Recent come back once Sandhill is installed there again
  (2026-12-01, as built in stage 5).
  The menu's Delete Folder… (Juanjose, 2026-11-21), in Recent and on a
  device's page, asks in the row, "Delete gbm?", with Cancel before the
  red Delete; the folder goes to that device's Trash with everything in
  it, and the project leaves the list. An open project is closed first,
  as closing asks; it isn't offered while kernels run, nor for the home
  folder or a folder holding it, which the daemon also refuses.
  Closing a project with unsaved files or running kernels asks once: Save
  and Close (default, kernels keep running), Save, Stop Kernels and Close,
  or Cancel. Removing an open project from the list asks to close it first.
  The Guide's own R or Python (Juanjose, 2026-12-23, Q1802 B,
  `docs/design/done/guide-background-plan.md`, whose phase 1 built it the same
  day): the kernel that a Guide or a
  kept explored table started for itself ends once its project is closed, no
  step runs, and only Sandhill has run anything in it. One that the user or
  an agent used stays, as notebooks' and scripts' kernels do. Quitting
  counts as closing, also with Keep Running and Quit; a crash or a lost
  connection doesn't. When such an idle kernel is all that runs, closing
  doesn't ask; unsaved files still do. Settled by the plan (section 6), not
  asked: a project is closed once no window has it open, another Mac's
  included; a step an agent asked for, and what Sandhill looks up quietly,
  don't count as use.
  Closing while a step runs (Juanjose, 2026-12-23, Q1801 A and Q1804 A,
  the same plan) says what becomes of the step; the buttons stay, Close
  the default. Every step has the same words since phase 4 (built the same
  day): "Quality check is running and goes on after you close. Its result
  will be here when you open PBMC again." New cutoffs, figures drawn again
  and the Signal's figures have them too. What the window still runs itself
  stops with it and is named so, "Closing stops it, and it will need to run
  again.": a run that still waits for R to start, a plot that is only shown,
  and an explored table's own work.
  Choosing folders (Juanjose, 2026-11-14): on this Mac, the system's folder
  window; folders dragged from Finder onto Welcome open as projects on
  this Mac and tables open in Explore a Table; folders dropped anywhere
  on the main window open as projects on this Mac too (2026-12-01, kept
  on 2026-12-06, question Q728).
  Servers keep Sandhill's own chooser, read through the daemon, with
  places, a clickable path, filter/typed paths, keyboard, New Folder,
  hidden-name toggle, faded files and Git/Sandhill marks; an empty folder
  says "This folder is empty" with a New Folder button beside it (Juanjose,
  2026-11-26, the look refresh). Files are chosen
  the same way (Juanjose, 2026-11-18): Variables' Import asks for its dataset
  in the system's window on this Mac and in Sandhill's chooser, in its file
  mode, on servers, instead of a file list of its own.
  Save as CSV… in a server project opens the same chooser at the project's
  folder, with the table's usual file name. An existing file asks for
  Replace in its row. This Mac uses the system save panel (Juanjose,
  2026-12-18).
  The server chooser also saves a Western blot figure or an Explore a Table
  session file, with the same Replace question. Save Session… → Change…
  chooses a server folder (Juanjose, 2026-12-18). An unkept Explore session
  starts by its source table, since the working folder is temporary.
- Settings (Juanjose, 2026-11-15): Welcome's Settings group (called
  Manage until 2026-11-27, when Juanjose named it as Sandhill → Settings…
  and ⌘, which open it, question 190; a window of its own from 2026-12-01
  to 2026-12-06) starts with
  General, this Mac's choices for every project: the theme (System, Light,
  Dark), Glass and how see-through it is (look.md's Glass, colours and
  tabs, 2026-12-01; each column and what floats by itself on Liquid
  Glass, 2026-12-31), notebooks' runs in the Console (and their plots in
  Plots until 2026-12-07, question 847), suggesting the
  next cell, following the AI's edits, wrapping long lines per kind of
  file, the pipe ⇧⌘M types in R (2026-12-04), the Files sort order, and whether plot windows' settings column and
  the Data Explorer's column panel show at first. ⌘, and Sandhill →
  Settings… open it. There is no separate settings window (2026-11-15, again
  since 2026-12-06). Each choice
  also stays beside what it changes, and changing it anywhere applies to
  every open project at once. Project settings stay per project, in a
  card drawn the same way (Juanjose, 2026-11-15): Kernels, Running and AI
  groups, the round kernel picker with a floating list, capsule tabs for
  two-way choices, and a Save button, as it writes a file collaborators
  may share.
  The File history group (Juanjose, 2026-11-18) sets the days to keep, versions
  per file, largest file size and space on each computer. These are this
  Mac's choices. Sandhill sends them on connect and when they change; each
  daemon keeps the last limits it received.
- Explore a Table (Juanjose, 2026-11-19, renamed from Quick Tools the same
  day; `docs/design/quick-tools-plan.md`): Explore a Table takes
  tables, Getting Ready checks for R, its kernel and the packages and
  installs what is missing, and Recent lists the tables explored. Make
  Plots, Find Changed Genes and Find Enriched Pathways (2026-11-21) work
  from the Guide. They run Sandhill's own R templates (R only);
  everything works without an AI account. Sandhill carries no R or
  packages. An AI suggestion takes a click before a plot uses it.
  Guided projects in the main window (Juanjose, 2026-11-21;
  `docs/design/guided-analysis-plan.md`, replacing Explore's own window
  of 2026-11-19): an explored table, and an analysis made by Start an
  Analysis, open as a project in the main window, in the guided layout.
  The Guide is the first tab of the editor in the middle column, in front
  of files, notebooks and the Data Explorer, only in guided projects
  (Juanjose, 2026-11-22, `docs/design/guide-in-editor-plan.md`, replacing the
  first tab of the Variables group: the Guide was too small and hid
  Variables). The project's own table is read a while after the project
  opens; what was opened meanwhile stays in front, and the table's tab
  opens behind it (Juanjose, 2026-12-23). The Guide tab has no × (Juanjose, 2026-11-23: closed by
  accident, it was hard to bring back); Close Guide and Show Guide stay in
  the project's menu. The left column starts hidden in the guided layout
  (Juanjose, 2026-11-23: the Guide shows the plots; the title bar's
  sidebar button shows it), with the editor taking its room, and the
  Console panel starts minimized, as in every project window (Juanjose,
  2026-11-29). The right column opens on
  the AI, which says how to sign in while no agent is (Juanjose,
  2026-11-29, question 390, replacing the 2026-11-23 rule that kept the AI
  hidden without one; on the AI since 2026-12-07, question 847, with
  question 821, when Plots went; its words in `agents.md`, question 392).
  A sign-in not yet checked counts as signed out (question 395). The
  switch from Plots to the AI when an agent signed in (question 394) went
  with Plots. The columns are as wide as in every window (Q1728). The
  Guide's tab leads the project's file tabs in the title bar, and its header row takes the editor bar's place. Explored tables' Guide (What
  we know) is a tab there too. "Your samples" starts with a summary line,
  its table grows with its samples and the page scrolls past it, as the
  Guide's other tables do (Juanjose, 2026-12-14, "页面没有充分利用，当样品
  很多时还要滚动", replacing rows that scrolled on their own after about 8,
  2026-11-22); the table fills the step's middle column, its factor
  columns sharing the room past their widths so long levels show whole,
  and the cards beside it (the sample sheet, gene symbols, the sample
  table) are the right column of 30% from the title down, under the table
  in a step narrower than 760 points, as a finished step's notes
  (Juanjose, 2026-12-14, "宽度是否也会充分利用"); changing the samples
  keeps the page and the table where they were scrolled, and Open as Table
  shows the sample sheet in the Data Explorer, also in Variables as
  `samples`. The Guide uses the editor's width (Juanjose, 2026-11-22,
  `docs/design/guide-editor-plan.md`, mockup `docs/design/ui/guide-editor.html`):
  a header row with the analysis's facts and its input files, a column of
  steps on the left with each step's mark and one-line result, and the
  open step on the right with a bar at its bottom (its state, Change…,
  Continue) [2026-12-07: and Stop while a step runs, Q925]. Your
  samples is a table with a column per factor (the
  column's menu renames it, opens Levels… and removes it), its values
  plain text with a small arrow that opens the same menu, beside one
  group of rows for the sample sheet (by its file name), gene symbols and
  Open as Table (2026-12-14, Q1339; three cards and a capsule round each
  value until then); a finished step shows its numbers as plain figures
  in the Guide's colours, without boxes (2026-12-14, Q1338; number tiles
  until then, and Quality check's Warnings and Libraries tiles went),
  thumbnails of its plots saved
  in `results/figures/` (a click opens the plot's zoom window, Juanjose,
  2026-11-23), and its tables. In the Bulk RNA-seq and ATAC-seq Guides,
  each figure Sandhill draws from a saved table has Options… under its
  thumbnail: its colours, labels, text size, axes and titles, in a dialog
  over the window (a card on the floating surface that dims what is
  behind it a little, the figure at its left and the options at its
  right; Escape is Cancel), the step left as it was under it. A change
  draws nothing while it is made, so typing keeps the keyboard: Preview
  draws the figure with the options as they are, Keep draws it when it
  wasn't previewed and saves them with the figure, Cancel forgets them,
  and Reset to Sandhill's brings back Sandhill's (drawn by Preview or
  Keep). After Keep or Cancel the page is where it was scrolled. They are
  kept with the project, also when the step runs again (Juanjose,
  2026-12-07, question 864, with question 831;
  `docs/design/figure-options-plan.md`; the dialog, Preview and the page
  kept where it was: Juanjose, 2026-12-15, "向导里，在option里修改火山图
  或者其他图的参数会立即应用，有时候还没有输完就失去输入焦点了" and
  "向导里，滚动到下面的图设置完参数确认后会自动跳到页面最上面，而不是当前
  打开设置的位置。最好用新对话窗口来设置参数，而不是新的页面。"; until
  then a panel in the place of the step's figures, the figure drawn again
  half a second after each change).
  Every other figure with Options… of its own opens the same dialog:
  Western blot's blot for a figure (its membrane, strips, lanes and the
  taller cut), the image Guide's SuperPlots (for every SuperPlot, opened
  on the one pressed; the groups' names, and with one SuperPlot its title
  and axis, typed in the dialog) and Statistics and graphs' figures in
  Explore a Table (its graph options). A change draws nothing; Preview
  draws the figure into the project's previews and keeps nothing (the
  blot's and the SuperPlots' numbers the same); Keep cuts the blot again,
  compares the image groups again or runs the table again with the
  options, as Cut Again, Draw Again and Keep did, which Preview and Keep
  replace; Cancel and Escape leave everything as it was (Statistics and
  graphs draws its figure again as it was only after a Preview); the page
  under the dialog stays where it was scrolled (Juanjose, 2026-12-15,
  Q1378: "A 也改成对话框"; until then a card in the step above the
  blot's or the SuperPlots' figures, and Statistics and graphs' options
  in the result's place, drawn again half a second after each change).
  RT-qPCR's figures (the Cq and fold changes by group, the reference
  genes' Cq and stability) and Western blot's Normalise figures take the
  Guides' own Options… under their thumbnails, so they open the Guide
  figures' dialog above.
  Quality check's figures that show the samples by group (the PCA,
  library sizes and count distribution, in the Bulk
  RNA-seq, ATAC-seq and ChIP-seq / CUT&RUN / CUT&Tag Guides) have
  "Colour by…" in Options…: any factor of the analysis, the grouping (the
  first factor) by default; the PCA also has "Shape by…": none, or any
  factor, so one plot can show treatment in colour and batch in shape
  (Juanjose, 2026-12-14, Q1363, A+B). They only draw the figure again:
  the grouping stays and no step runs. They are kept with the figure as
  its other options are, into the report, the slides and its script.
  The colours are the project's group colours for that factor's levels,
  the colour-blind choice included, and each shape is told apart in its
  own legend. A factor chosen that is removed or renamed falls back to
  the grouping (and to one shape), and the panel says so.
  In Options… for a sample heatmap, Colour by… can choose several
  factors (Juanjose, 2026-12-15, Q1369). Each chosen factor gets its
  own bar and the same level colours as its other plots. Samples are
  sorted by the chosen factors in order, with gaps between levels of
  the first factor. Correlation heatmaps use that order on both axes.
  On expression heatmaps only the sample order changes; the gene or
  region rows keep their existing order or clustering. The default
  keeps one grouping bar and the previous ordering. A missing factor
  is skipped and the panel says so. Chosen factors and their sample
  assignments are saved with the figure for the report, slides and
  scripts. This applies to the correlation and most-variable-feature
  heatmaps in Quality check and the heatmaps in Find changed genes or
  regions, including the Guides that share those plots. Heatmaps whose
  columns are clusters or motif bins have no sample bars.
  The Colours section in a sample heatmap can choose a palette for
  each of its factors (Juanjose, 2026-12-15, Q1370). Keep saves the
  choice for the whole project and redraws its saved figures. Every
  plot coloured by that factor uses its palette, and the report, slides
  and figure scripts use the same colours. Project palette restores the
  project defaults for that factor. A factor palette takes precedence
  over the project's default scheme and individual group swatches.
  Changing the default scheme keeps the factor palettes. Factors
  without a choice use the project defaults. NPG, Okabe–Ito, Set2 and
  Dark2 repeat in the factor's level order after their last colour.
  Viridis spans the full level order evenly. A figure showing only
  some levels keeps their colours from the full factor; a sample without
  a level uses grey. The heatmap's value scale stays with the project's
  change colours.
  The AI in the Guide (Juanjose, 2026-12-13, Q1320–Q1322;
  `docs/design/ai-guide-plan.md`; its rules in `agents.md`): while an
  agent is signed in and the right column shows, the open step has Ask AI
  at the end of its title line (a labelled button with the `sparkle.ai`
  icon), the same icon as a button beside each figure's name (after
  Options… where the figure has it; "Ask AI About This Figure") and at
  the end of each warning's line in the notes ("Ask AI About This
  Warning"). A change an agent suggested is a card at the top of its
  step, under the title, on the floating surface and no wider than a
  Guide card (560 points): who suggests, the title, the reason, the
  changes on a quiet block (the choice, what the step ran with, an arrow,
  what it would be), what Apply will cost, then Dismiss and Apply as
  plain card buttons. The step list shows "1 suggestion" with the icon
  under that step's line.
  A finished step's notes, its checks and What to look at, sit in a
  right column beside its results that is 30% of the step's width
  (Juanjose, 2026-12-07, Q919, `docs/design/done/guide-side-columns-plan.md`,
  replacing a notes column of 40% of the step; the same day he turned
  down the plan's first four layouts, among them the steps and notes in
  the window's side columns). The same column holds what a step's
  choices mean while they show: Find changed genes' before a run and
  after Change…, above its checks (Juanjose, 2026-12-15, F1).
  The right column starts at the step's title: the title, the
  explanation and the step's one-line messages wrap in the middle
  column, so no text runs into the right column, and its checks,
  warnings first, start beside the title. Nothing in the middle column
  is drawn past its edge. A step narrower than 760 points (the room
  right of the step list, inside its padding) puts the notes, warnings
  included, under the results, as before. This holds wherever the
  notes sit beside the results: the Bulk RNA-seq, ATAC-seq and
  single-cell Guides, in R and Python, and their reads pages. The
  immunofluorescence Guide follows the same rule: its notes take 30%
  of the step from the title down and go under the results below a
  760-point step (Juanjose, 2026-12-07, replacing a fixed 300-point
  notes column that went under results narrower than 420 points), and
  they list their warnings first, before what passed, in Find the
  cells, Positive cells, Positive areas and Compare groups (2026-12-07,
  as part of that rule). A step's figures sit two to a row, each as
  wide as the middle column allows, up to 560 points, the size the
  Options… dialog draws them (Juanjose, 2026-12-07, Q920, replacing at
  most 280 points in a row of at most 566): 261 points on a 1512-point
  window with the AI shown, 417 with it hidden, and 513 on a
  2560-point window with the AI shown.
  Explanations, run messages, checklists and the sample progress bar
  start at the tables' left edge and fill the step's middle column up to
  the editor's reading width (Juanjose, 2026-12-08, Q1039, “文字跟表格一样宽”).
  The reading width follows General's text size.
  A calmer step page (Juanjose, 2026-12-14, Q1335–Q1340, every
  recommendation, `docs/design/guide-calm-plan.md`), in every Guide that
  uses the shared step page (Bulk RNA-seq, ATAC-seq, ChIP-seq / CUT&RUN /
  CUT&Tag, single-cell in R and Python; Q1340): each fact is said once
  (Your samples' groups in one line, "8 samples in 2 groups: untreated 4
  (the reference) and dexamethasone 4.", how to change the reference under
  it in the muted colour, and the bold summary only when samples are left
  out or a warning takes that line's place; Find changed genes' notes leave
  out Your samples' passed groups line, their warnings staying; a skipped
  Experiment design says "Skipped" in the step list, why on its page, and
  its footer has Fill In only; a run page says its progress over its bar,
  its footer what runs and the time so far ("Full pipeline running · 5h
  20m so far"), Show Log and Stop, and the study's own steps are a small
  table under the samples'; Quality check says "No warnings · 8 libraries"
  under its title). A finished
  step's explanation folds under "About this step", open before the step
  has run (Q1336). Passed checks fold into one line ("2 checks passed")
  that opens them; warnings are always shown, written whole, each in a
  tinted row (Q1337). A step with a warning says "1 warning · you can
  still continue" in its footer with the warning mark. Figures sit on
  white without an edge in dark (a hairline in light), so a figure that
  isn't 4:3 never shows grey or black bands; each figure's name starts at
  its left edge and its Options… (and Ask AI) sit at its right (Western
  blot's and immunofluorescence's pictures keep their own look). A step's
  tables are one line: "Tables" and a button named for each. A finished
  step's results are 12 points apart, Find changed genes' numbers, figures
  and tables 16 (Q1335). Every "What to look at" sentence starts with a
  capital.
  While a step runs (Juanjose, 2026-12-07, Q925,
  `docs/design/done/running-indicator-plan.md`), it never shows the warning
  triangle, which stays for problems; Starting R…, Waiting for R. and
  Python's progress lines get the busy mark too. In the step list, the
  step that runs has the running mark for its mark (the working spinner
  until 2026-12-13, when it stood still, Q1292–Q1294,
  `docs/design/static-running-mark-plan.md`) and "Running · 1m 12s" for
  its line; the reads and images steps, followed by their own running
  state, keep their own running line ("Sample 5 of 12 · counting") with
  the running mark; work that belongs to no step (a plot drawn again, gene
  symbols added) marks nothing there and has no Stop. The footer shows
  the running mark, its line and, from 1 second (3 until 2026-12-13,
  Q1294), the time so far ("Finding
  changed genes… · 1m 12s so far"), then "· last time 1m 52s" for a
  step that ran before; Python's progress lines keep their place, the
  time after them. Stop is asked in the footer's row ("Stop finding
  changed genes? It will need to run again.", Cancel, then the red
  Stop), then "Stopping…" until R or Python answers, then "Stopped
  after 1m 12s. Run it again to continue.". A double click on Run, or on
  the Stop that asks, doesn't reach the Stop that takes its place; so too
  in the Guides' transfers, in Jobs and in the Viewer (Juanjose, 2026-12-25).
  The same for every red button, in a row that asks ("Remove name?") or on
  a card: the second click of a double click never lands on it (Juanjose,
  2026-12-25). One press meant for it acts at once, also soon after, and
  the keyboard as before. Sandhill's own red buttons are made only with that
  rule in them (`widgets::red_button`, `window::danger_button`); the Mac's
  own dialogs, such as the one that stops a project's kernels, don't have it.
  "Throw away? Click again" over a diff, which asks in its own place, follows
  the same rule.
  Stop ends the step at any moment, also before R or Python has taken it
  up, and leaves the line "Stopped by you after 1m 12s" in the step's
  History (Juanjose, 2026-12-22). Whatever ends a run early, the older files
  of a step that the background program carries stay as they were (Juanjose,
  2026-12-23, `docs/design/done/guide-background-plan.md`, "Old results stay
  whole"), also where `results` is on another disk; when the
  disk clearly has no room for the new ones beside them, the step says so
  before it begins. A run that finished but whose result couldn't be kept
  (the folder was renamed, or a newer run came first) says so on the page and
  in History: "Run by you · 2 s · result not saved: …".
  After Stop, a step that had finished before goes on showing its older
  results and stays done, and the steps after it and the report stay as they
  were (Juanjose, 2026-12-23, Q1807). Its page says over them "You stopped
  this step’s last run after 1m 12s. These results are from the run before
  it.", or, when the page's choices are no longer the ones they were made
  with, "These results are from the settings before it. Not used yet: Method
  and Design.", until the step runs again. This holds only where the older
  files are certain to be whole: a step stopped once its new tables were in
  place, or by an older Sandhill that wrote file by file, is out of date. A
  step stopped before it ever finished stays "not run", with its line in
  History. An earlier step run again, or other sample groups, put it out of
  date as always. RT-qPCR's and Western blot's Compare groups still puts its
  older comparison away after Stop.
  In the single-cell Guides, in R and in Python, the same holds after a
  changed setting (Juanjose, 2026-12-24, Q1812). The change puts the step and
  the steps after it out of date before Run, as always. After Run and then
  Stop, the step shows its older results again and is done, with the same
  words over them ("Not used yet: Resolution."), and so are the steps after
  it and the report. Only that comes back: whatever else put a step out of
  date in the meantime keeps it so, and a step after it whose own setting
  changed too waits for its own run. In the Bulk Guides a suggestion of the AI
  that was applied counts like such a change (Juanjose, 2026-12-24): Stop gives
  Find changed genes, or regions, its older results back.
  A step whose new tables are in place without all their figures (after Stop,
  a lost R or a figure that failed) offers Draw Missing Figures beside
  "Figures still to be drawn: Volcano and Heatmap.", on its own page and on the
  Report's (Juanjose, 2026-12-24, `docs/design/done/guide-background-plan.md`,
  "Drawing only the missing figures"). It draws those alone, from the tables in
  place and with the choices they were made with, and is carried like any run:
  also with the project closed, told in Recent, with Stop. The step is then
  done, as if one run had made it. Once the tables, an earlier step, the
  samples' groups or the cutoffs have changed, there is no button, and the line
  ends with "Run the step again to draw them."
  A step that went on without its window (Juanjose, 2026-12-23, Q1801 A,
  `docs/design/done/guide-background-plan.md`; every step since
  its phase 4, built the same day):
  opening the project while it runs shows its page as if it had never been
  left, with the mark, the time so far and Stop. Opened after it ended,
  the page has its results, and the footer "Finished at 22:14, while this
  project was closed." until something else is done; or "R stopped at
  22:14, so this step didn't finish.", with the settled words in red.
  How a finished step is told (Juanjose, 2026-12-23, Q1803 A, the same plan;
  its phase 5 built it on 2026-12-24): a macOS notification when a
  run of a minute or more ends, finished or not, while the step isn't on
  screen ("PBMC: quality check finished", "Ran on This Mac in 2m 10s.";
  "PBMC: quality check didn't finish", "R stopped after 1m 12s. Nothing
  already saved was changed."). Each end is told once, only while Sandhill
  runs, by the rule agents' turns have (`agents.md`), and General can turn
  it off. Recent says what runs ("Checking cell quality · 2m 10s") and,
  until the project is opened, how it ended ("Find changed genes finished",
  or "Quality check didn't finish" with the waiting mark), also for a
  shorter run and for one that ended while Sandhill was quit. The device
  menu names the step beside its R ("· Quality check", or "· Quality check
  in PBMC" for another project's, open or closed). Settled as it was built,
  not asked: only a step's own Run notifies, the analyst's or an agent's;
  reading the samples, new cutoffs, figures drawn again and a figure saved
  from the Signal show in Recent alone. A step the analyst stopped says
  "stopped", without the mark. A click opens the project on that step.
  An agent's card is told outside its project too (the same plan's phase 6,
  2026-12-24; settled as it was built, not asked). Recent says "Codex asks to run
  Quality check" with the waiting mark, before anything else about that
  project, and of a step that needs the project "Motifs waits until you open
  it". A card that comes while the project is closed gives one notification
  ("PBMC: Codex asks to run quality check", "Open the project
  to press Run or Don't Run."), under the same switch in General. A
  click opens the project; the answer is given only there.
  Where the work can be counted, a thin bar counts one named phase
  ("Choosing a resolution", the bar, "9 of 14") and goes when that
  phase ends, never a whole step's share (Q927). The end notice says
  "Find changed genes finished in 1m 52s", in the settled time format
  (it said "112 s"), and the step keeps how long its last run took.
  "+ Factor" offers the sample sheet's
  columns, then Combine Factors…, then New Factor… (Juanjose, 2026-11-23).
  Your samples (Juanjose, 2026-11-23, `docs/design/your-samples-plan.md`):
  Levels… is a panel below the table where a round button picks the
  reference and ↑ ↓ move a level, with Add Level and Remove for unused
  levels; a Keep tick column (all ticked at first) leaves unticked samples
  out of every step from the Quality check on, with an optional reason the
  report gives; Combine Factors… joins two or more factors or sheet columns
  into one ("genotype / treatment", groups "Wildtype / No treatment"...,
  the parts' references first), keeping the originals. Several samples
  at once (Juanjose, 2026-12-14, Q1360, A+B): a click on a row of the
  table selects it, Shift-click the rows from the last one clicked, and
  ⌘-click adds or takes out a row, in the Data Explorer's selection
  colour; a level chosen from the small arrow on any selected row sets
  it for every selected sample (on a row not selected, that row alone,
  as before), and Escape or Clear Selection in a factor's menu lets the
  selection go; Keep's tick and each row's own menu work as before.
  Fill from Names… in a factor's menu finds the part of the sample names
  that differs between them (between _ - . or spaces, else the first
  character that differs; a number that ends every name counts the
  samples and makes no groups) and proposes rows of "names containing
  TEXT → level LEVEL" with how many samples each gets, another part of
  the names one press away; a level can be renamed, a row dropped or
  its text changed, and nothing changes before Apply; samples nothing
  matched, or more than one row matched, stay as they were and are
  counted ("3 samples matched nothing"); with no useful part it says so
  and offers nothing. A level can be renamed, the default group factor's
  too (Juanjose, 2026-12-14, Q1361, A): each level in Levels… has
  Rename…, edited in place in its row as Rename… edits a factor, Escape
  cancelling; every sample in it follows the new name, the reference and
  the order stay, and a name that is empty or another level's of that
  factor is refused, the row's one line saying why. The steps that
  already ran with the old name (Quality check, Find changed genes,
  Pathways, the Report) are marked to run again, as changed groups mark
  them; their results are never renamed, while what the next run uses
  follows the new name (the comparisons chosen in Find changed genes,
  the comparison the card records, the project's colour for the group).
  ATAC-seq's and ChIP-seq's groups, named in Your reads where nf-core
  used them, keep their levels' names. The factor columns can be
  reordered (Juanjose, 2026-12-14, Q1362, A): a factor's column is
  dragged by its name, a line in the accent (ink since 2026-12-18,
  Q1501 A) showing where it will land,
  and its menu has Move Left and Move Right. The first factor is the
  grouping: it drives the groups' line, Quality check's groups and Find
  changed genes' first comparison, the others going into the model with
  it, and the page says which ("Grouped by treatment, the first
  column"); moving another factor first makes it the grouping and marks
  the steps that already ran with the old one to run again, as a changed
  choice does, and Find changed genes' comparisons chosen for the old
  grouping give way to the new first factor's (a guided analysis compares
  its first factor, no longer one guessed by its name), while reordering
  only the others changes no result and marks nothing. A single-cell
  analysis, in R and in Python, follows the same rule: the factor in the
  first column is the condition its Compare conditions compares, said
  "Grouped by …" on the page, and moving another factor first marks the
  finished steps that used the old one to run again (Juanjose,
  2026-12-14, Q1364, replacing a factor named condition going first
  wherever its column stood). No factor moves past ATAC-seq's groups,
  set in Your reads. Quality check also shows
  each sample's count distribution; the sample correlation heatmap uses
  the project's colours, PubOmixR's blue-to-red map unless the project
  chose others (Juanjose, 2026-12-07, question 864); Add Gene Symbols puts
  gene_symbol first (Juanjose, 2026-11-23). Controls keep their natural width;
  a narrow editor folds the steps into a row of chips. Explored tables'
  Guide uses the same frame.
  The View menu switches a project between
  Guided Layout and Full Layout, which opens or collapses panes and never
  changes widths; a guided project keeps its Guide tab in both. [Since
  2026-12-21 the title bar's Guided | Full capsule switches them too, and
  the layout also decides whether the AI pane adds the Guide chip by
  itself and shows Start with's row for the step: only in the guided
  layout (Juanjose, Q1542–Q1544; `agents.md`, "The Guide chip").]
  [Replaced on 2027-01-01 (Juanjose, Q1745, after "从Guided布局换到Full布局怎么只是打开左边栏？和完整布局不一样"):
  "opens or collapses panes". Guided to Full, by the capsule, the View
  menu or the ☰ menu, now opens the project as an ordinary one: the left
  column on Files (it stayed on the guided layout's Variables), the file
  last looked at in the middle, the Console open, and the right column
  open on the tab it has. The Guide stays in front while no file is open
  or the file is gone from disk, and a table or a diff in front stays too.
  Full to Guided brings the Guide back to the front, with the left column
  hidden, the Console folded and the right column on the AI, as before.
  Each switch does the same whatever was picked or folded by hand since;
  the layout already there chosen again opens its panes and leaves what
  shows. An explored table's session is no exception: a table's tab isn't
  a file, so its Guide stays. Widths never change, and a project still
  opens in its last layout with the Console folded (2026-11-29).] Close
  Guide and Show Guide in the project's menu hide and bring back the tab.
  Only that menu's choice to hide the Guide is remembered. Older saved
  settings that say it was closed are ignored, since Close Tab and the
  Guide's × could close it too (2026-11-23).
  Which layout, the open panes and the column widths are this Mac's, per
  project; panes saved before Juanjose's design for the window are read
  once into its places, the widths starting again at the first ones
  (2026-11-28). Guided analyses saved under the old rule, with the right
  column hidden, open once on the AI (on Plots until 2026-12-07); after
  that the user's own choice is kept (Juanjose, 2026-11-29, question 396).
  A project saved on Plots opens on the AI, with the rest as saved
  (Juanjose, 2026-12-07, question 847). Ordinary projects have no
  Guide tab. Start an Analysis asks "What do you have?" (an experiment
  I'm planning, data from my own experiment, a table someone gave me, a
  project folder, a study in GEO; from 2026-12-01 to 2026-12-06 a
  project folder was Open Folder…, beside them on the Start page); bulk
  RNA-seq from a count table, and single-cell RNA-seq with Seurat from
  Cell Ranger output (Juanjose, 2026-11-21). An experiment I'm planning,
  its first choice (Juanjose, 2026-12-07, question 845, with question
  840; `docs/design/done/experiment-design-plan.md`), asks what will be
  sequenced (Bulk RNA-seq or Bulk ATAC-seq: question 882; until then
  Bulk RNA-seq only, with a line saying Bulk ATAC-seq came later:
  question 859, question 861; and ChIP-seq, CUT&RUN or CUT&Tag as one
  row, the method Experiment design's first question with Not decided
  yet: Juanjose, 2026-12-11, Q1248, `docs/design/chip-cut-plan.md`,
  phase 5), then its name and place
  with "Keep it on:" (a connected server first for Bulk ATAC-seq and
  ChIP-seq, CUT&RUN or CUT&Tag), and
  makes an analysis with no data yet, which opens on Experiment design.
  Bulk RNA-seq also starts from FASTQ on the device that holds the reads
  (Juanjose, 2026-11-27, [Bulk RNA-seq from FASTQ files](../design/fastq-bulk-plan.md)).
  In the Guide, Experiment design, Your reads, Count the reads and Read
  quality come before Your samples. Experiment design comes first in
  every new Bulk RNA-seq and ATAC-seq analysis: answered in a planned
  one; skipped in one made from FASTQ files or a count table, where it
  can be filled in later (Juanjose, 2026-12-07, question 845, with
  question 844); a GEO study's count table too, and filled in later it
  is done once its sheet is made, as a plan's is (question 859). Analyses made before it keep their steps. People may
  name sample groups while counting runs.
  Its screens (Juanjose, 2026-11-27: the drawings in
  `docs/design/ui/fastq-bulk/screens-page.html`, built as drawn; phase 1
  built the same day). Bulk RNA-seq's line names both starts, and "What
  do you start from?" is a step of its own: "A count table" or "FASTQ
  files (reads from the sequencer)". Your reads has "Count on:", built
  like GEO's "Download on:" (plain words when this Mac is the only
  device), the reads folder (the Mac's own folder window on this Mac,
  Sandhill's chooser on a server), an optional sample sheet, and one line
  on what was found and what was set aside; an nf-core sheet's samples
  are used as written. Name and place is today's, on the device that
  counts. The Guide's header names the organism and the GENCODE release,
  with one chip for the reads folder and one for the sheet. Your reads
  shows the samples (Count tick, name, single or paired, files, size, and
  a ⋯ menu with Change Files… and Rename…), Organism as two pills, the
  sample sheet's card, a sheet's guesses confirmed as in GEO's matching
  table, and the files set aside with their reasons; the samples are
  fixed once counting starts. Count the reads says what will happen in up
  to three lines, Change… holds Cores to use and Keep the trimmed reads,
  and Set Up and Count (Count the Reads once the tools and reference are
  there) opens the review in place: the device's lines with a tick or a
  cross, the tools and their pinned versions (tximport comes inside
  sandhill-rnaseq, so the person's own R is left alone), the reference
  with its folder and Change…, the total download, free space and time,
  and the script behind Show the Script. A refusal gives the numbers,
  drops the verb and offers Use a Server…, Free Up Space or Change…; on a
  cluster's login node the verb waits for "I'm allowed to run this here".
  While counting, the page has a top line in the settled time format
  ("Sample 5 of 12 · counting · 1h 12m so far", the time left only once a
  sample is done), the reference's line and a row per sample, and under
  the top line a thin bar of the samples done, 4 points high in the
  accent like the compress card's [green, the colour of work, since
  2026-12-18 (Juanjose, Q1499 A), moving in 0.2 s] (4 of 12 while sample 5 is counted;
  Juanjose, 2026-12-07, Q927, `docs/design/done/running-indicator-plan.md`,
  replacing "no bar", which stood when Q221 went unanswered);
  Stop is asked in the footer's row; picking up again is "Continue
  Counting", since Continue goes to the next step. Done hands the count
  table (`results/reads/gene_counts.tsv`) to Your samples and the steps
  after it, which say they open once the reads are counted until then.
  The sizes and times are the background program's measured ones. Until
  phase 2, Read quality isn't drawn (its step stays in the record), Your
  samples waits for the counts, and the quick check, the failure pages,
  Clean Up, the notification and the R and Python and Storage rows are
  left out. Juanjose approved phase 1's new wording on 2026-11-27.
  Since 2026-11-28 (built with the full pipeline's screens, below), Read
  quality is drawn for the quick count as approved for phase 2 (its two
  figures, checks, table, Open the Full Report and the "no alignments"
  line), R and Python has a sandhill-rnaseq row, Sandhill's Files lists
  the references, and a macOS notification says when counting ends,
  stops or fails. Since 2026-11-28 (phase 2's remaining screens, built
  as drawn), the quick check runs as counting's first part with Checked
  and Checking rows; when a sample looks wrong it stops before the long
  run with Don't Count, Go On, Choose the Files in Your Reads, or Change
  the Organism… once when no sample matches, and Your reads keeps its
  result (checksums, library type, the Checksums and Quick check cards,
  the warning on its rail line). Each failure has its drawn top line, the
  background program's sentence and one way forward; a sample cut short
  fails while the others go on, and Leave Out a Sample… and Clean Up are
  asked in their rows. Your samples opens while the quick count runs.
  Juanjose approved phase 3's screens and wording as built on
  2026-11-28 ([his answers](../design/fastq-bulk-plan.md#juanjoses-answers-on-the-built-phase-23-screens-2026-11-28),
  questions 296 to 299): pills for Human, Mouse, Zebrafish, Rat and Your
  Own Files, the Your reference card, and Download on This Mac and Send.
  To share one way with single-cell, the quick count now uses
  single-cell's approved phase 3 screens instead (below): Organism gains
  Other…, which opens Choose a reference and Use Your Own Files… (for
  the quick count also a transcript FASTA, with the genome or instead of
  it), and Download on This Mac and Send is single-cell's transfer.
  Juanjose chose this shared way on 2026-11-28 (questions 307, 301 and
  308): single-cell's Other… list and own-files form for both kinds,
  single-cell's Download on This Mac and Send for both, and the quick
  count's three own-files lines (the transcript FASTA line, "Choose
  Transcript FASTA…" and its file-picker line) as built.
  The full pipeline (Juanjose, 2026-11-27,
  [the nf-core plan](../design/fastq-nfcore-plan.md)): on a server, Count
  the reads offers nf-core/rnaseq with nf-core's default settings as a
  second way, under its three lines ("Use the Full Pipeline…", and "Use
  the Quick Count" back); not on a Mac. After a quick count, Read
  quality's "no alignments" line offers Also Run the Full Pipeline…. An
  analysis can hold both counts, compared at the end of Read quality; the
  first stays the analysis's counts until Use These Counts. Picking up
  again stays Continue Counting. The alignments are kept, with "Delete
  the Alignments…" asked in their row.
  Its screens (Juanjose, 2026-11-27: the drawings in
  `docs/design/ui/fastq-nfcore/screens-page.html`, built as drawn on
  2026-11-28). On a server, Count the reads' page has the line "Counted
  the quick way, with Salmon. Need alignments for a genome browser?" with
  Use the Full Pipeline… under its three lines, and the pipeline's page
  "Counted with the full pipeline, which keeps the alignments. Only need
  the counts?" with Use the Quick Count; a Mac shows neither. The
  pipeline's page has three lines on what will happen, What this step
  makes (gene counts, the alignments, nf-core's MultiQC report) and
  Change… with Cores to use and Where the work folder goes (remembered
  for that server). Set Up and Count (Count the Reads once everything is
  there) opens the review in place: the server against the line (16
  cores, 64 GB, about 500 GB), a line per disk with what goes on it, the
  container system found or the administrator line (Podman noticed, not
  used), sandhill-nextflow, the pipeline with nf-core's default settings
  and its tools' images, the reference with "STAR index: built by this
  run, then kept", the work folder with Change…, In all, where downloads
  come from (nothing needs an administrator's password), that sizes and
  times are estimates, and the four files behind Show the Files. A
  refusal gives the numbers and offers Use the Quick Count (and Free Up
  Space and Change… for a disk); a login node's verb waits for its tick.
  On a cluster with Slurm only (Juanjose, 2026-12-22, Q1646,
  `docs/design/slurm-plan.md`; it takes effect when the cluster work is
  built), there is no tick when Nextflow runs in a job of its own, since
  nothing heavy is on the login node then. The tick stays when Nextflow
  runs on the login node, and everywhere else it is asked.
  While it runs: the top line ("4 of 12 samples done · 3 aligning · 5h
  20m so far", the time left once samples finish), setting-up lines
  while they matter, a row per sample (Waiting, Checking the reads,
  Trimming, Aligning, Counting, Measuring quality, Done with its read
  pairs and share aligned, "Failed · out of memory", "Trying again with
  more memory") and the study's three rows, with a thin bar of the
  samples done under the top line (Juanjose, 2026-12-07, Q927,
  `docs/design/done/running-indicator-plan.md`, replacing "no bar"). Under
  the top line, its bar and the setting-up or reference line, and above
  the rows, the metro map (Juanjose, 2026-12-09, Q1090, Q1091; built in
  phase 1 of `docs/design/metro-map-plan.md`): nf-core/rnaseq's map drawn
  by Sandhill from the release's own stations and lines, as wide as the
  column, at most 2 points per unit of the map and 560 points tall, its
  station names and box titles growing with it from 12 to 16 points
  (Juanjose, 2026-12-13, Q1311; up to 1,100 points before), under a "Map"
  heading whose chevron folds it away (remembered). This run's line is green, faint ahead of the work;
  the routes and stations it doesn't take are grey; a station fills as
  its samples finish and shows "STAR 5/8" while part done; a working
  station has a thicker green outline and, while the run works, a still
  green ring around it, both solid (Juanjose, 2026-12-13, Q1295; a dot
  travelled into it before; cyan until Juanjose, 2026-12-18: "地铁图里的
  药丸也不要用青色" and "地铁的药丸不用虚线"); failed is
  red with a ring and its name in red; steps kept by Continue Counting
  are a paler green. A line under it names the states the run has
  (Done, Running, Waiting, Reused or Failed when there are any, Not in
  this run) and "nf-core/rnaseq 3.28.0 · STAR and Salmon". On a cluster
  with Slurm only, it also names In the queue while a step waits there
  (Juanjose, 2026-12-22, Q1649; the marks are in `look.md`; it takes effect
  when the cluster work is built). Under 640
  points of room it is one line, "The map needs a wider window to be
  read here." (under 720 for the CUT&RUN and CUT&Tag map, where
  "Correlation" and "bigWig tracks" would meet and one be left out, so
  every name stays readable: 2026-12-13, with Q1308; kept by Juanjose,
  2026-12-13, Q1331, rather than 640 with a name left out; the quick
  count's small map under 360); a step with no place on the map is named in a muted line
  under it. It shows from Nextflow's first step, stays under a stop's or
  failure's lines, and is not on the finished page, which has a "Show
  the Map" line instead. The pointer over a station gives its name and
  count in the hover box ("STAR · 5 of 8 done · 2 running"); a click
  opens a popup under it with what it does and a row for each sample
  (its state, time and Log, which opens that step's own log in the
  Viewer and shows the Viewer's column, as Show the Step's Log does);
  after the work folder is deleted it says the logs went with it; Escape
  or a click elsewhere closes it (Q1095). Open the Map, at the end of the
  legend line and after the narrow window's line, and Show the Map open
  the "Pipeline map" tab beside the Guide, as the Signal tab is: every
  station named, the map across the top of the tab (at most 2 points per
  unit, its names growing to 16 points), the legend's line under it with
  what each state means on hover, the rows under that with at most 42% of
  the tab (the map smaller when they are long), − + and Fit always in its
  bar (its long status line giving way), a drag or two fingers to move, a
  pinch or ⌘-scroll to zoom; another project closes it (built in phase 2,
  2026-12-09; the map at the top since Juanjose's answer to Q1310,
  2026-12-13, where it sat in the middle with the legend in the corner). The
  rows stay. The
  quick count on This Mac has a small map of Sandhill's own in the same
  place (fastp, Salmon, tximport, MultiQC; Juanjose, 2026-12-09, Q1096),
  its line across the column up to 1,100 points (Q1312, 2026-12-13),
  with the hover box and, since Juanjose's answer to Q1181 (2026-12-09),
  the popup: each sample's fastp and Salmon state, time and Log; no tab.
  The ChIP-seq run page has the map too (phase 4, 2026-12-09, Q1201):
  Sandhill's own map of nf-core/chipseq, laid out by nf-metro with three
  boxes in each row and each box drawn round its stations by Sandhill's
  converter (Juanjose, 2026-12-13, Q1308, as for ATAC-seq's and
  CUT&RUN's; Bulk RNA-seq's stays as nf-core drew it, Q1309), each
  sample's line green and each control's blue as far as MACS3, which calls
  each sample's peaks against its control; the legend line says "controls
  in blue"; stations nf-core runs only for some sheets (the antibody's
  merged peaks with more than one sample, DESeq2's check with two groups
  and replicates) are not in the run otherwise, and the study rows read
  the map, a row with no part in the run left out.
  Helper steps join the station they serve, and preparing the reference
  stays in the setting-up lines (Q1094). Stop
  is asked in the
  footer's row ("Stop the pipeline? Finished steps are kept.");
  Continue Counting says how many finished steps it reused. Each failure
  has its words and one way forward (Use the Quick Count, Free Up Space,
  Leave Out a Sample… asked in its row, Show the Step's Log, Try Again,
  Check and Repair, Change the Organism…). When the server can't
  download the reference, Download on This Mac and Send comes before
  Change…: single-cell's review, progress and stop, carrying only the
  genome FASTA and GTF the server still lacks. The server checks each
  against its pin; Continue Counting then uses them (Juanjose,
  2026-12-06, [the reference from This
  Mac](../design/reference-from-mac-plan.md)). After any stop or failure the
  work folder's size and Delete are asked in its row ("The next start
  begins from the start."). When it ends: the hand-over and "Files the
  run kept": the alignments with Delete the Alignments (size)… and the
  work folder with Delete the Work Folder (412 GB)…, in title case like
  every button, each asked in its row; deleting the work folder runs as
  a job; a sample nf-core left out is named. Read quality for the full
  pipeline has four figures (read pairs per sample, reads on ribosomal RNA
  genes, where the reads fall, coverage along genes), the cutoffs
  Juanjose approved (uniquely aligned usually above 70%, a warning under
  50%, the organism asked about under 30%, a warning when more than one
  read in five lands between genes), the table with exons, introns and
  between genes, and Open the Full Report with nf-core's MultiQC page in
  the Viewer. With both counts, two pills, "Quick count" and "Full
  pipeline", switch Count the reads and Read quality; the Guide's header
  names the count in use ("· full pipeline", and "· quick count" only
  when both exist; a quick count alone keeps the header). Elsewhere: R and
  Python has a sandhill-nextflow row on servers (Make… with its review,
  Ready for, Check and Repair); Sandhill's Files lists Nextflow's
  pipelines in Sandhill's folder, the STAR index and the tools' images
  under References and a Work folders group, each with Remove asked in
  its row and refused while a run holds it; Recent says "Full pipeline:
  4 of 12 samples", "Counts ready" or "Stopped: no space left"; the
  macOS notification names the analysis and the server.
  Several unrelated experiments in one reads folder (Juanjose,
  2026-12-17, Q1448–Q1455, every recommendation,
  [plan](../design/experiment-groups-plan.md)): Your reads gains an
  Experiment column, guessed from the sub-folders, a sample sheet's
  Experiment, Project or Sample_Project column or the first part of the
  names, and confirmed by the person; a folder with one experiment shows
  no column, only Several Experiments… under the table. The samples and
  their experiments are fixed once counting starts. The reads are counted
  once; the quick check and Read quality compare each sample with its own
  experiment, and each experiment's counts are added up from its own
  samples. A run with several experiments has no Experiment design step
  and ends at a step called Experiments, which after counting makes one
  ordinary Bulk RNA-seq analysis per experiment beside the run's (Make
  the Analyses), each with its own copy of its samples' counted results;
  a counted sample may be in no experiment, and Move to… puts a sample
  right after counting. In such a run the table of all samples is for
  Read quality only. Recent says "Counts ready · 3 experiments" for the
  run, and an experiment's ⋯ menu has Open the Run. One organism per
  run; Bulk ATAC-seq, ChIP-seq, CUT&RUN and CUT&Tag are left for a plan
  of their own.
  Phase 3 (Juanjose, 2026-12-21, Q1551–Q1555, all A): Sample similarity
  is folded below the table on the run's Experiments step. Into the Plan…
  lets the person choose an existing Bulk RNA-seq plan, with a same-name
  candidate first. The review lists missing and unexpected IDs and requires
  exact agreement. Only a plan waiting for reads can receive counts,
  including a plan whose Experiment design is complete. A plan on another
  device continues on the counting device through Continue on…, with an
  Open It link from the original. The continued Guide opens on Your samples
  with the planned groups, pairs and batches and that experiment's own
  count table. Make the Analyses skips an experiment already handed over.
  Edits to the run leave the received table in the plan intact. The
  [finished screens and human-data check](../design/experiment-groups-plan.md#built-and-checked-2026-12-21)
  were completed on 2026-12-21.
  Bulk ATAC-seq starts from FASTQ on the connected server holding the
  reads (Juanjose, 2026-11-29, [ATAC-seq plan](../design/atacseq-plan.md)),
  or from a plan made before sequencing, which continues on a server
  when the reads come (Juanjose, 2026-12-07, question 845); offered
  since Juanjose tried Bulk RNA-seq's planning (question 882; it waited
  for that: question 859, question 861).
  Your reads confirms the groups and replicates before Find the peaks.
  Its run page has the metro map as Bulk RNA-seq's does, with the hover
  box, the popup and the tab (phase 3 of `docs/design/metro-map-plan.md`,
  2026-12-09, Q1182): Sandhill's own map of nf-core/atacseq, laid out by
  nf-metro, each sample's line green and, when a group has more than one
  sample, each group's line blue (its replicates merged), a station
  counting its samples and its groups ("MACS3 4/6").
  The first phase then opens Read quality with MultiQC and ataqv for the
  Viewer. The run resumes with Continue Finding Peaks. After a reference
  download fails, Find the peaks offers the same Download on This Mac
  and Send; Continue Finding Peaks then uses the checked files
  (Juanjose, 2026-12-06). The phase 1
  screens (Juanjose, 2026-11-29, questions 382–387) show all eleven step
  names, Experiment design first, with the seven later ones faint (ten
  until Experiment design came first, 2026-12-07, question 845). The
  provisional 8-core, 32-GB
  estimate warns and lets the run start. When only one sample has
  peaks, Find the peaks finishes and Read quality opens. Measurements
  a single-end sample lacks show a dash with one explanatory line.
  MultiQC and ataqv each have a button. Leaving a sample out of a
  finished run removes its count column and keeps the consensus regions.
  Read quality counts only failed checks as warnings (question 778,
  2026-12-06). Acceptable values appear as plain notes. In Read quality
  the Leave Out a Sample… menu offers samples with failed checks.
  TSS enrichment uses ENCODE's v1.8.0 method on filtered, deduplicated
  alignments (question 779, 2026-12-06). The ataqv report remains available.
  The Guide after the peaks (Juanjose, 2026-12-06, questions 788–792,
  `docs/design/ui/atacseq/phase2-screens-page.html`), in R: Your samples,
  Quality check, Nearby genes, Find changed regions, Motifs, Pathways and
  Report, the RNA-seq steps made to work on regions where they have a twin.
  Read quality's footer says Ready to continue. Your samples takes the
  groups from Your reads and leaves only Levels…; a Regions card replaces
  Gene symbols. The Quality check's library sizes are usable fragments, the
  part in regions drawn inside each bar. Find changed regions normalises by
  usable fragments (Reads in regions under Change…), shows the MA plot
  first, says opened and closed, labels regions by their nearest gene, and
  counts a region changed with an adjusted p below 0.05 and more than
  2-fold. Motifs bins closed and opened regions apart (two and three bins)
  and reads at most 2,000 regions from each. Pathways uses the nearest gene
  of every changed region by default, with only regions at promoters as a
  choice, and offers no GSEA for regions. Motifs also tests every motif in
  20,000 open regions picked the same way every time against the genome
  outside the open regions (monaLisa's genome background), always, with
  no setting; the opened, unchanged and closed regions against the genome
  go in its table only; near-identical motifs share one row of its
  figure; and it loads PubOmixR's style itself (Juanjose, 2026-12-07,
  Q903–Q907, Q910, `docs/design/motifs-against-the-genome-plan.md`). The report has an ATAC-seq
  methods card. Find changed regions' volcano labels each gene once, at
  its most significant changed region, and never an unchanged region
  (Juanjose, 2026-12-06, question 829).
  The signal is seen in the Signal tab (Juanjose, 2026-12-07, Q940–Q947,
  `docs/design/done/genome-browser-plan.md`, replacing answer 10 of the
  ATAC-seq plan): a tab beside the Guide's in the title bar, with the
  bigWig wave as its mark and an ×, belonging to the analysis as the Guide
  does; it takes the editor's place while picked, and Close Tab closes it.
  Its two ways in are Show the Signal in Read quality and Show the Signal
  in Find changed regions, with a short table of its five most changed
  regions, biggest change first, the wave at the end of a row opening the
  Signal at that region (built 2026-12-08). Its bar: the gene or place field, the place and its
  width, − and +, Groups | Every sample, Save as Figure…, and ⋯ with Open
  in a New Window, Copy the Place and Copy the Tracks to This Mac…,
  which gives the tracks' size ("(1.6 GB)"). Of the ATAC-seq plan's
  phase 3, Open
  in IGV went (Q945); Copy the Tracks to This Mac stays as an extra in the
  ⋯ menu with an IGV session in its folder; the region figure is drawn by
  R and kept with Find changed regions (Q944); the Storage rows, Recent's
  words and the notification's stay. Built 2026-12-08: Copy the Tracks'
  review is a form card over the Signal (over its own window when the
  Signal is in one), Escape or a click outside is Cancel, and the copy's
  progress card, with Stop, is in the window's stack of notices, so it
  stays when the tab is closed; a copy that ends is shown in Finder.
  Sandhill's Files lists "Gene file, GENCODE 50" under References,
  beside its release. Recent says "Finding peaks: 4 of 6 samples",
  "Peaks ready", "Stopped: no space left" or "Stopped: 4 of 6 done" for
  a Bulk ATAC-seq analysis, its Find the peaks job counted as a running
  pipeline; the notification is titled "GM12878 vs K562: peaks ready, 4
  samples" and says "Found the peaks with the full pipeline on
  lab-server in 6h 12m.", or "GM12878 vs K562: the pipeline stopped"
  with the reason. The figures (built 2026-12-08): Save
  as Figure… draws the stretch on screen in R as "Signal at KLK3" (the
  gene in view, else the place), kept with Find changed regions and opened
  in the plot window, dimmed until that step has run; Find changed regions
  draws "Signal at the most changed regions", its six most changed
  regions, beside its heatmap; the saved figures are listed under "Saved
  from the Signal" in the step, each with Options… and Remove asked in its
  row. Both kinds go into the report, the slides and the scripts, and
  their options are colours, the tracks shown, the scale (fitted or up to
  a number), gene names, text size and title.
  The Report of the Bulk RNA-seq and ATAC-seq Guides in R (Juanjose,
  2026-12-06, Q807–Q812, `docs/design/report-slides-plan.md`): one
  button, Write the Report, makes report.qmd, its HTML page and the slides
  with their scripts; Make the HTML goes from these two Guides. The report
  places the figures and tables the steps saved and shows each step's code
  folded but not run, and says so near its top. No Run It All Again
  button: scripts/00-whole-analysis.R runs every step again into
  results-again/. The slides place the step's saved pictures as they are
  and need no R; results come first, then the quality figures under
  "Quality", one methods slide per step and the references. When
  Experiment design was answered, its methods paragraph comes first in
  the report and its methods slide first among the methods slides
  (Juanjose, 2026-12-07, question 845). Each figure's
  script is a named call to a drawing function in
  scripts/sandhill-figures.R; every figure in the deck has one, RNA-seq's
  Read quality and the two countings included (question 829). A Guide
  figure's options go into its script as named arguments, written even
  when they are Sandhill's, and keeping a figure with new options puts the
  Report out of date (Juanjose, 2026-12-07, question 864). So does a
  notebook's figure added to the report or removed from it (Juanjose,
  2026-12-22). In every Guide the Report's footer then says "Write the
  report again to finish." beside Write Again.
  Where the Report step previews the Methods (every Bulk RNA-seq since
  2026-12-23, from a count table and the full pipeline too), the preview is
  what report.qmd says, whole and word for word. Immunofluorescence's says where
  the rest is: how the pictures for the paper were made is in the Methods
  file only (Juanjose, 2026-12-23).
  Reopening the analysis never reads the Report's methods.txt, at the
  project's top, as a table, nor the sheet of reads: they are the
  Guide's own files, not tables to explore (Juanjose, 2026-12-07,
  question 876).
  Experiment design (Juanjose, 2026-12-07, question 845, with questions
  840–844; `docs/design/done/experiment-design-plan.md`, drawings in
  `docs/design/ui/experiment-design/`): the first step of the Bulk
  RNA-seq and ATAC-seq Guides, used before sequencing. Its questions are
  answered with pills on one page, the suggestions under them changing
  as the answers change (question 841); the pills start unanswered and
  the suggestions appear once every question is answered (question
  859): the library, reads per sample,
  read length and single or paired reads, strandedness, samples per
  group, batches, and spike-ins or UMIs when they matter, each with a
  one-line reason, its source and the date it was checked, and "rule of
  thumb" when its number isn't one a source states. The rules are one
  file of Sandhill's own, worked out by the daemon: the step needs no R,
  Python, server or AI account. Samples per group always gives the rule
  (at least 3, 6 recommended, 12 when small changes matter) and offers
  Work It Out, Hart et al.'s published formula worked out by Sandhill
  itself, never below 3, with its limits said under the answer
  (question 842). Once Work It Out is used, a number above the planned
  group size gets one plain line under the Samples suggestion saying so
  (question 860). Beside In batches, Batches sets how many; the sheet's
  Batch column is then filled in, every group spread over the batches
  as evenly as it can be and a person's samples kept in one batch
  (question 860). The samples are dealt to the batches in turn (1, 2,
  3, 1, 2…, carrying on from one group to the next), not at random
  (Juanjose, 2026-12-07, question 871). Make the Sheet writes the request for the sequencing
  facility as a PDF when Quarto 1.4 or later is on the device, and
  always as plain text, with the planned samples' sheet and a design
  summary, in `design/` (question 843). The answers fill Your reads and
  are compared with the reads: where they differ, the reads win, one
  plain line in the step that sees it says so, never a warning of its
  own, and the report says both. Your reads in a plan has "Count on:"
  ("Find the peaks on:" for Bulk ATAC-seq, servers only); reads on
  another device than the plan's continue the analysis there, with the
  plan copied into it, and the plan says where it went, with Open It
  (question 882). A planned sample that didn't come gets no sample sheet
  warning: the plan's plain line already says it is missing; a sheet
  name the plan doesn't explain still warns (question 902). The choices
  made building phases 2 and 3 stay as built (question 900; listed in
  the plan). Kinds Sandhill can't analyse yet (small
  RNA; splicing, isoforms and new transcripts; ATAC-seq footprints and
  nucleosome positions) still get the advice and the sheet, with one
  line saying so; for small RNA the steps after Your reads stay faint.
  It is advice only: it never blocks, names no kit, price or sequencer,
  and says the facility's own advice comes first. Built in phases: Bulk
  RNA-seq first (question 845), then the answers carried into the later
  steps, then Bulk ATAC-seq; the last two built together on 2026-12-07
  (question 882).
  Both counts (built 2026-11-28, phase 4b of the plan): Read quality ends
  with "Both counts, side by side": two cards with Use These Counts, per
  sample, per gene with the figure and the genes that differ most, the
  changed genes both ways (Find changed genes' groups and settings on
  both tables, started on their own once it has run), what is expected
  to differ, no winner, and a tick for the report's paragraph. Use These
  Counts keeps the other table and puts the steps after Read quality out
  of date. A study counted with the full pipeline first offers Also Count
  the Quick Way… at the end of its Read quality; that quick count waits
  beside the pipeline's counts. The review and the waiting page name the
  analysis building a STAR index, the done page says how long the build
  took, and Sandhill's Files says which analyses use the tools' images and
  Nextflow's pipelines.
  A study in GEO (Juanjose, 2026-11-22,
  `docs/design/geo-bulk-plan.md`; single-cell below) is looked up
  by its GSE number and set up from GEO's own ready counts when it has them
  (NCBI-generated, which NCBI makes for human studies; gene symbols from
  GEO's annotation, else org.Hs.eg.db or org.Mm.eg.db), else from the
  authors' own count files (Juanjose, 2026-11-23,
  `docs/design/geo-author-counts-plan.md`; "Use the authors' file instead"
  also offered). Sandhill lists the names and sizes before downloading
  the chosen whole-study table or per-sample files (featureCounts,
  HTSeq, RSEM, Salmon, kallisto). The preview describes the counts;
  estimated counts are rounded and reported, and FPKM, TPM, CPM and log
  values are refused with the reason. Columns that do not each match
  one sample are matched in a table, where word guesses must be confirmed
  and a signed-in AI helper's suggestions can be accepted with a click,
  one row at a time or all together ("Confirm 12 Guesses", "Use 12 AI
  Suggestions"; Juanjose, 2026-11-23). Guesses that name the same sample are
  left for the user to choose.
  A study with neither source still offers its GEO page. The user ticks the
  samples to keep (all at first) and picks the label that holds the groups
  (Juanjose, 2026-11-22: the sample titles without their number are a choice
  too; sex, age and IDs are never suggested; a control-like level is the
  reference; the place starts in Documents), under What to compare as
  "Compare:", with a sentence naming the groups, their sizes and the
  reference; "Also use:" ticks more varying labels, each a further factor
  after the compared one, none ticked at first (Juanjose, 2026-11-23,
  `docs/design/geo-factors-plan.md`); Compare's Combine Labels… compares
  the combinations of two or more labels instead, with Also use hidden
  (Juanjose, 2026-11-23, `docs/design/your-samples-plan.md`). The sample table scrolls down
  through the rows and sideways through every label, handing the wheel back
  to the page at its ends (Juanjose, 2026-11-23);
  samples are named by their GEO titles, with the GSM numbers and, when
  used, original count column names in the samples sheet. The samples
  sheet, series matrix and any GEO gene annotation are kept in `data/`
  along with the selected ready counts or the prepared author count table.
  The report says where and when the counts came from and, for the
  authors' files, how the columns were matched. GEO file downloads retry
  once after a brief pause on a 403, 429, server error or connection reset
  (2026-11-23). Single-cell studies from GEO (Juanjose, 2026-11-23,
  `docs/design/geo-single-cell-plan.md`): GEO's library label for the
  samples and the files decide single-cell or bulk, and the user can
  switch. Each sample's filtered 10x files (three matrix files or a
  filtered `.h5`, found by sample number in its folder or the `_RAW.tar`
  list) download one by one, never the whole `_RAW.tar`, into the layout
  the single-cell steps read; raw matrices are refused and antibody or
  hashtag rows set aside, with the reason. The samples page is the bulk
  one without Also use, with each sample's size, the total and the
  device's free space. Create is refused only if the free space after
  downloading would fall below the reserve. The reserve is the smaller
  of 10% of the disk and 20 GB (Juanjose, 2026-11-26, after a 345-byte download was
  refused with 31 GB free). Studies with only whole-study `.h5ad`, `.rds`
  or tables list them and explain that the guided analysis needs one 10x
  output per sample for now.
  Single-cell FASTQ counting uses simpleaf only, with Sandhill's own
  cell finding: no STAR, STARsolo or Cell Ranger (Juanjose, 2026-11-28).
  The PBMC comparison missed only the gene-family mark, and Juanjose
  accepted it the same day, so building carries on. Ambient RNA is not
  removed: people do that later in R or Python, from the kept
  `raw_feature_bc_matrix/` (Juanjose, 2026-11-28). The hand-over is the
  same filtered folders the Guide already opens.
  The FASTQ route opens Your reads, Count the reads and Read quality
  before the existing single-cell steps in either language. Human GENCODE
  50 keeps the X models of pseudoautosomal genes and drops their duplicate
  Y models. Phase 2 adds 10x 5′ v1–v3 gene expression, and Your reads
  lets libraries share a sample name. Each library is counted separately.
  The joined raw and filtered matrices give each library its own barcode
  suffix, and Your samples has one row per sample even during counting.
  Start Again copies the counted matrices into the new analysis.
  The Mac review requires 16 GB for a fresh index and 8 GB with a prepared
  index (Juanjose, 2026-11-28). With a compact annotation and disk scratch,
  the low-memory build peaked at 11.19 GB of memory charged by macOS.
  The four-thread PBMC count peaked at 4.60 GB of resident memory. Linux
  uses 24 GB to build and 16 GB to count until measured.
  [Single-cell FASTQ plan and measurements](../design/fastq-singlecell-plan.md#phase-2-memory-measurements-2026-11-28)
  Phase 3 (Juanjose, 2026-11-28) adds Ensembl 116 zebrafish and rat and
  a person's own genome FASTA and GTF in Your reads. Count the reads'
  review has Change… for the device's reference folder. After a server
  download fails, Download on This Mac and Send reviews both devices
  and carries the missing published files and pinned barcode lists. The
  server checks each file and builds the index. A stop keeps what the
  server received, and Send Again picks up from there; the card names
  the server, as cell finding's does (Juanjose, 2026-12-06). When this
  Mac can't download the files either, the card says so with the
  download's own sentence, names the site from the files' addresses,
  and offers Close, Show in Finder (this Mac's reference folder) and
  Try Again. This Mac keeps its copy, listed in Sandhill's Files.
  [Phase 3 plan and zebrafish measurement](../design/fastq-singlecell-plan.md#phase-3-ensembl-index-measurement-2026-11-28)
  **Focus on human and mouse; other species and own files stay as
  options, never tested** (Juanjose, 2026-11-28: "keep the option for
  other species and your own files. But never test them in the future.
  Sandhill will only focus on human and mouse. For the test, just use
  human dataset for the test. I'll test mouse myself"). This replaces his
  earlier message the same day ("sandhill will only support human and
  mouse…"): zebrafish, rat and Your Own Files stay in Your reads, but no
  check, test run, measurement or download is ever done on them; real-data
  checks use human data only, and Juanjose tests mouse himself. The
  zebrafish and rat test files made earlier were deleted.
  A single-cell analysis takes one Cell Ranger output per sample
  (an `outs` folder or the one above it, a `filtered_feature_bc_matrix`
  folder or its `.h5`), links only the filtered matrix into
  `data/<sample>/` (never a BAM; a raw matrix is refused), and names each
  sample after the folder Cell Ranger wrote. Add Samples… picks several
  at once (Juanjose, 2026-11-22). In R, its steps are Your samples
  (cells, genes, raw counts, organism from MT-/mt- names, conditions),
  Quality check, Clusters
  (30 PCA dimensions, resolution 0.5, optional Correct for Sample
  Differences with Harmony; clusters counted from 1), Marker genes
  (exploratory, never evidence of a condition's effect), Name the
  clusters (the user's names, "Unknown" allowed; an AI suggestion names
  at least two of the cluster's top markers and takes a click), Compare
  conditions and Pathways (below), Report.
  Each step reads the files the step before saved (`results/*.rds`),
  never the session's objects.
  scop does the work (Juanjose, 2026-11-22; `docs/design/scop-plan.md`):
  every single-cell step where scop has a function runs it (`RunCellQC`,
  `RunStandardWorkflow` or `RunIntegration`, `RunDEtest`,
  `RunProportionTest`, `RunEnrichment`), with scop's figures in D3
  colours; scop is pinned to a commit and moved on purpose. Harmony is
  pinned too (Juanjose, 2026-11-25): GitHub commit 7e21bd6 (version 2.1.0),
  installed together with scop, so scop can't swap it during an analysis
  (scop replaced conda's harmony mid-run and Correct for Sample
  Differences failed; `crates/daemon/src/quick/setup.rs`). The Quality
  check uses scop's outlier rule in each sample (2.5 median absolute
  deviations below or 5 above the median log10 counts and genes), more
  than 20% mitochondrial, and removes doublets found with scDblFinder; all
  changeable, and scop's fixed 3000 counts and 1000 genes are never used.
  While scDblFinder runs, Sandhill gives its PCA the normalised matrix
  worked out once (Juanjose, 2026-12-12, Q1264: only the slow step, the
  method and the results unchanged; `docs/design/performance-plan.md`):
  scuttle 1.22 hands back a matrix that works itself out again at every
  multiplication, which took 45 of PBMC3k's 62 s. Every cell's doublet
  score and every pass or fail stayed the same to the last bit on PBMC3k
  and on Kang 2018's 16 samples; a test compares the two ways.
  (This replaces Sandhill's 3-deviation cutoffs and "doublets not
  checked" of 2026-11-21.) It also always shows % hemoglobin and %
  ribosomal per cell (Juanjose, 2026-11-22): Remove red blood cells (above 5%
  hemoglobin) is a switch, off at first, suggested when at least 1% of a
  sample's cells are above it; ribosomal reads are shown, never used,
  unless the user sets a cutoff. Both count named genes only (the
  hemoglobin genes, not HBEGF or HBS1L; cytosolic RPS/RPL, not MRPS/MRPL).
  Compare conditions in a single-cell analysis (Juanjose, 2026-11-22;
  `docs/design/pseudobulk-plan.md`): each sample's cells of a cell type
  are added up (pseudobulk), so the test compares samples, never cells.
  Cell types are the names from Name the clusters (clusters of one name
  together, each "Unknown" apart). A sample with fewer than 10 cells of a
  type is left out of it, and a type is compared only when every
  condition keeps 2 samples; then scop's `RunDEtest` runs with DESeq2
  (or edgeR, limma), `~ condition`. With one sample in a condition, the
  step says why it can't test and shows only each sample's share of each
  cell type; with one condition, it is skipped. The condition is the
  factor in Your samples' first column (Juanjose, 2026-12-14, Q1364).
  When every condition has 2 samples, propeller tests whether each cell
  type's share changed (this
  replaces "shown, never tested" of earlier the same day). Pathways runs
  for every compared cell type with changed genes, with scop's
  enrichment; bulk keeps PubOmixR.
  The single-cell Guide's report in R (Juanjose, 2026-12-12,
  Q1271–Q1274, `docs/design/performance-plan.md`): like the Bulk Guides'
  report, it places the figures each step saved, as the files they are
  with their names under them, and shows each step's code folded but not
  run, saying so near its top; `steps.R` is what runs the analysis
  again. Making the report runs no step and writes no result file (it
  ran every step again before: 38 s on PBMC3k, 4 min 21 s on Kang 2018's
  16 samples; now about 3 s). A saved figure or table that has gone is
  named in its place with the step to run again. Only the report this
  time: no slides or scripts for single-cell. The Python Guide's report
  still replays its steps, to be asked again once it can be timed.
  Pathways saves one figure for the genes higher and one for the genes
  lower in each comparison, each named for its direction first; in one wide
  picture the terms' names ran into one another. Only how the figure is
  saved changed, not the terms or their tables.
  Clustering after several samples are integrated magnifies the last
  digits of the arithmetic (Juanjose, 2026-12-12, Q1276–Q1277, measured
  on Kang 2018): another matrix library, another R or another number of
  threads puts about one cell in a hundred in another cluster. Sandhill
  says it and records it, and changes no number: every single-cell step's
  methods in R end by naming the matrix library its session found first
  and whether its threads were limited; the report's note says it when
  the analysis integrated its samples; and `steps.R` says it above an
  integrating Clusters step. The saved results are the record.
  In Python (Juanjose, 2026-11-26,
  `docs/design/single-cell-python-plan.md`), OmicVerse runs its own
  workflow with its defaults and the agreed cutoffs. The nine steps are
  Your samples, Quality check, Normalise, Clusters, Marker genes, Name
  the clusters, Compare conditions, Pathways and Report. The analysis
  records its language once at the start. Older records read as R.
  Start Again in the other language makes a new analysis beside the first
  with the same data and samples and an empty results folder. Both
  languages can open the tables. R saves its objects as `.rds` and Python
  as `.h5ad`, and each uses its own objects.
  Its screens (Juanjose, 2026-11-27: the drawings in
  `docs/design/ui/single-cell-python/screens-page.html`, built as drawn).
  The language is chosen in a step of its own after Single-cell RNA-seq
  in Start an Analysis, "Work in R or Python?", each choice with one line
  on what it needs (for Python: sandhill-omicverse ready, not made yet
  with its measured size, or the person's own OmicVerse and its version)
  and "How the two differ" opening the comparison; a GEO study asks with a
  "Work in: R / Python" row built like its "Download on:" row. "Start
  Again in R…" (or Python) is a ☰ menu row asked in a card; nothing is
  removed. R and Python offers sandhill-omicverse as its own row with
  Make…, reviewed first like every install (what and why, the packages,
  the measured download, free space and time, the tool, both commands,
  the privacy line); made, its card reads "Ready for single-cell in
  Python" with the pinned versions, which move only after Sandhill's
  tests, and its Check and Repair compares it with the shipped list and
  reinstalls that list after the same kind of review. A person's own
  OmicVerse 2.4.x runs with a note, an older one is refused with the
  reason and the pinned environment offered, a missing package is named,
  and a wrapper kernel gets the settled "Protection not confirmed…" line.
  The Single-cell in Python kit stays Scanpy for notebooks, with a line
  pointing to the guided analysis's own environment. The Guide is the R
  Guide: the header names Python and OmicVerse's version, the rail has
  the nine steps, and its busy line follows what the step prints. Your
  samples says "OmicVerse 2.4.3 in sandhill-omicverse, the version
  Sandhill tested." or, for a wrapper kernel, "Protection not confirmed
  for this kernel (…): its launcher may drop Sandhill's OmicVerse block.
  The methods will say so." (both approved by Juanjose, 2026-11-27). The Quality check's Change… offers Fixed cutoffs
  (OmicVerse's own) or Deviations in each sample, the three numbers and
  Remove doublets, with no Remove red blood cells; its rules say what
  OmicVerse keeps (a cell exactly on a cutoff is removed), and its table
  names the doublet method that ran. Normalise and Clusters are as drawn.
  SCSA's and the AI helper's suggestions show side by side, SCSA's first,
  each marked with where it comes from and with its own Use; neither
  fills a name without a click (Juanjose, 2026-11-27). The later steps as
  built (2026-11-27): every Python step has its screen, so the "isn't
  ready in Python yet" line is gone. A one-time download (SCSA's
  database on Name the clusters, a gene set library on Pathways) is said
  in a line with its measured size before anything runs; its review (what
  and the folder inside the analysis, why, size and free space, the
  source) opens on the step's page, in place, and the download runs as a
  job there (Juanjose, 2026-11-27). Pathways' button reads "Download and
  Find Pathways" until the library is in the analysis, and Pathways runs
  once it is downloaded. "Suggest Names with SCSA" works the same way
  (Juanjose, 2026-11-27): before SCSA's database is in the analysis the
  press opens its review under the button, and once it is downloaded SCSA
  suggests the names; there is no separate Get the Database button.
  Open Table in a Python analysis loads the step's saved table into the
  Console's Python with pandas and opens it in the Data Explorer, as in R
  (Juanjose, 2026-11-27). The Report shows the methods as the report wrote
  them under the file it wrote. R and Python offers the scCODA add-on as a
  row on the card of the sandhill-omicverse Sandhill made, with Add
  scCODA… and its review. Juanjose approved these screens' new wording on
  2026-11-27: the two downloads' reviews and their Download and "Download
  and Find Pathways" buttons, the downloads' progress lines ("Getting the
  SCSA database", "Getting ‹library›"), "Finding pathways…", the reasons a
  cell type wasn't compared said as sentences, and the scCODA row's lines,
  its review and "Adding scCODA to sandhill-omicverse".
  When the Guide's R or Python stops (2026-11-27), by a crash or from the
  Console, the step that was running says so in its footer and on its
  page: which language stopped, that the step didn't finish, and that
  nothing already saved was changed, never the background program's own
  error. Its Run (Read Again on Your samples, which has no Run) starts the
  same kernel again in the project and runs the step again; earlier steps
  keep their saved results. A kernel that stops between steps needs no
  words: the next Run starts it. The same for R and Python, in the Guide
  only; the Console and notebooks restart their own kernels. Juanjose
  approved these words, and the Python screens' other new lines (the
  "isn't ready in Python yet" line, Python's start and wait lines, the
  own-environment and repair lines on R and Python, and the Quality
  check's corrected rules line), on 2026-11-27.
  No step starts before the sample sheet has been read (Juanjose,
  2026-12-23, `docs/design/done/guide-background-plan.md`, phase 3), so that no
  comparison runs on groups guessed from the samples' names. In every
  Guide with a sample sheet, Run in the footer and on an agent's card is
  off while the footer says "Reading the sample sheet…", and an approved
  card's next step waits. With R stopped, Run starts it, reads the sheet
  again and only then makes the step's request. If the sheet can't be read
  and the groups are still that guess, Quality check and Find changed
  genes stay off and say so, until the groups are set in Your samples.
  The Guide keeps the R its tables were read into while that R runs,
  as it keeps its Python: when the Console moves to a notebook's or
  script's own kernel, or to another session picked in its kernel
  picker, the Guide stays where it is, and Show in Console brings the
  Guide's session back to the Console. Running a notebook in a guided
  analysis used to move the Guide to the notebook's R while the cell
  ran, where the count table couldn't be read, and left a table tab
  saying "no variable named" (fixed at Juanjose's request, 2026-12-07).
  From phase 1 of `docs/design/done/guide-background-plan.md` on (Juanjose,
  2026-12-23, Q1804 A) this also holds when a project is opened again: the
  Guide takes back only the R or Python it started itself, never a
  notebook's, and starts one when its own is gone.
  Python calculations (Juanjose, 2026-11-27): Quality check starts
  at 500 counts, 250 genes and 20% mitochondrial, with Python
  scDblFinder per sample. Hemoglobin and ribosomal percentages are
  shown for context. In Sandhill's pin a fallback to Scrublet stops
  the step. The pin uses one OpenMP library, also checked during
  Repair. Normalise keeps raw counts and log values for every kept
  gene. PCA starts at 50 dimensions from the variable genes, and
  Harmony starts off. Clusters shows the automatic resolution curve
  and supports a fixed resolution. Cell-cycle phase is shown.
  Marker genes uses exploratory Wilcoxon on all kept genes. SCSA
  uses an approved one-time reference download saved with the
  analysis. Compare conditions uses PyDESeq2 and the same sample
  and changed-gene rules as R. The scCODA add-on (Juanjose,
  2026-11-27) is a separate, measured, asked-first install for
  Sandhill's pinned Python. Check and Repair checks it after approval.
  With the add-on and at least two samples per condition, Compare
  conditions also tests changes in cell type shares, one pair of
  conditions at a time. It shows scCODA's reference and credible
  changes. The shares figure is descriptive when the model cannot run.
  Pathways uses the tested genes as background and adjusted p-values. Its dated
  libraries are individually approved, stored with the analysis and
  reused offline. A mouse result explains which references were made
  for mouse and which used human gene names in mouse spelling.
  Python Report (Juanjose, 2026-11-27) uses saved steps, makes its
  figures and gives the versions, CPU mode, environment and privacy
  state once in the methods, followed by one paragraph per step.
  It keeps an edited report and writes a
  numbered copy. A GEO single-cell analysis uses the same steps and
  includes the original download details in its report.
  Your samples uses the same sample-sheet import for R and Python.
  If two conda installations have a `sandhill-omicverse`, the Guide
  prefers the folder in Sandhill's install record and says which
  folder ran the analysis (Juanjose, 2026-11-27).
  Comparisons in a guided analysis (Juanjose, 2026-11-21): the samples step
  names the reference, the group the others are compared with; Find
  Changed Genes says what it compares before it runs and, with three or
  more groups, starts with each group against the reference; Pathways
  runs for every comparison, and the report gives each its own heading.
  Getting Ready (Juanjose, 2026-11-19; `docs/design/explore-next-plan.md`)
  always shows the whole card, not a single "Ready" line: R's version,
  where it came from (CRAN, Homebrew, conda or other) and its path, how it
  installs packages, R's libraries (`.libPaths()`), the kernel,
  each package with its version and whether Sandhill installed it, and
  Claude Code and Codex: installed or not, and signed in as Agents last
  saw (never asked here). Signing in stays on Settings → Agents.
  R libraries (Juanjose, 2026-11-19): before installing R packages or
  IRkernel, Sandhill lists R's own libraries and asks which one, every
  time (Getting Ready and the kernel picker's Install IRkernel). It never
  creates a library (no more `R_LIBS_USER` folder made for the user);
  with no library it can write to, it says how to make one and stops.
  One exception (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`):
  a project that carries its own `renv.lock` is set up inside the
  project (`<project>/renv/library`, renv's own way), shown and asked
  first, so its pinned versions never change the user's other work. In
  "Everything in one folder" that library lives in Sandhill's folder.
  Python for notebooks (Juanjose, 2026-11-19; `docs/design/python-ready-plan.md`):
  a Getting Ready box between R and the AI helpers shows the Python
  kernels Sandhill finds and the mamba (else conda) it uses. It offers
  Create a Python Environment… (name, default `sandhill-python`; Python
  3.12, 3.11 or 3.13; Data analysis and Single-cell package sets, both
  ticked by default), Add ipykernel… for environments with Python but no
  kernel, and Install Miniforge… only when there is no mamba or conda.
  Each shows its exact command before it runs; packages come from
  conda-forge only, and Miniforge's installer leaves the shell's settings
  alone.
  Asking before installing (Juanjose, 2026-11-20;
  `docs/design/clean-footprint-plan.md`): nothing installs, updates or is
  removed in the user's own R or Python until its row has shown what
  (packages, where each comes from, versions when known), which tool
  (from those that suit the target: R's own installer, mamba/conda, pip,
  uv; the suggested one first), which folder (full path) and the exact
  command; then Cancel or the verb. Getting Ready lists the tools found
  (mamba/conda, uv, Homebrew). Without R it offers R from CRAN (Mac),
  Homebrew or a conda environment; a new Python environment can be made
  with mamba/conda or uv, in a folder the user can change; Install
  Miniforge… shows only when there is neither. Install Without Asking
  (off by default) reuses the last target and tool chosen for that
  language, only for installs into that same target, and says afterwards
  what it did; updates and removals always ask. Every install goes in
  the record with its tool, date and reason. What Sandhill Installed
  replaces Remove What Sandhill Installed: the record with ticks, none
  ticked, removing the ticked items still as Sandhill left them, each
  with the tool that installed it.
  Sandhill's own R and Python (Juanjose, 2026-11-20;
  `docs/design/clean-footprint-plan.md`): the first time Sandhill runs,
  Welcome asks in three steps (on R and Python; from 2026-12-01 to
  2026-12-06 the Start page's "Set up R and Python" row offered it,
  question 431), each with its suggested answer picked:
  where R and Python come from (what's on this computer, or everything
  in one folder, `~/.sandhill/environment` unless the user picks
  another), what the user will work on (the five kits: Bulk RNA-seq,
  Single-cell in R, Single-cell in Python, Plots and reports, Pathways
  and gene sets, with a core always included; Bulk RNA-seq and Plots and
  reports ticked; Bulk ATAC-seq joined later, and Statistics, with
  emmeans, multcomp and mvtnorm for the Guides' Compare groups, on
  2026-12-09 as `docs/design/stats-graphs-plan.md` asks), and a review
  (what, where, download size, free space, about how long) before Set
  Up. Set up later skips it. Until the user
  chooses, Sandhill behaves as before. The folder is made with
  micromamba from conda-forge and bioconda, and nothing outside it
  changes. Getting Ready shows the choice at its top, can switch at any
  time (switching removes nothing), adds kits, and removes the folder
  (asked in its row). GSVA, which bioconda doesn't build for
  Apple-silicon Macs, is built there with Apple's developer tools,
  offered by Install Developer Tools; without them the set-up goes on
  without it and says so.
  The pinned `sandhill-omicverse` environment for the Python Guide is an
  exception to the conda-only rules above (Juanjose, 2026-11-26). Its
  OmicVerse and a few packages come from PyPI through pip at exact
  versions. The review shows both commands before Make: conda first,
  then pip. The owner can also choose an existing OmicVerse environment
  for the Guide. Sandhill checks that environment without changing it.
  R and Python (Juanjose, 2026-11-20; `docs/design/clean-footprint-plan.md`):
  Getting Ready is renamed R and Python (Start → R and Python in Welcome;
  Settings → R and Python from 2026-12-01 to 2026-12-06). It shows
  the choice above, the tools and Install Without Asking, one card per
  environment (Sandhill's own, else each R and each Python with a
  kernel), and What Sandhill Installed. A card's line says in plain
  words what it is ready for or what is missing or needs repair; opened,
  it has Add Packages (one search over CRAN, Bioconductor, conda-forge,
  bioconda and PyPI, a GitHub owner/repo or a downloaded package file,
  and kits), Updates, Check and Repair (each problem with a plain reason
  and Repair), Undo Last Change (Sandhill's last change to it), and More
  (New Environment, Duplicate, Export, Import, Delete, asked in its row).
  Every action shows its plan and command before it runs. Claude Code and
  Codex moved to Settings → Agents.
  A simpler R and Python page (Juanjose, 2026-11-22;
  `docs/design/r-and-python-page-plan.md`): the page first answers
  whether R and Python are ready. Where they come from is one line under
  the title with Change…; the install tools move into Advanced, which
  also holds the where-from choice; What Sandhill Installed is one closed
  row with its count. A card is two lines, its name and status; a
  problem shows there in amber with its one fix (Install…, Repair…,
  Reinstall Packages…, Install IRkernel…), and a ready card has no
  button. Opened, a card starts with "Ready for": one row per thing the
  user does, the kits joined with Explore a Table's package groups,
  ticked or with Add…, each opening to its packages. Then Add Packages…
  (the search opens only then), Updates, Check and Repair and More, which
  now holds Undo; Details (closed) holds the kernel, the package folders,
  the size and the folder. This replaces the layout above (the choice's
  two buttons at the top, the tools on the page, Undo Last Change as its
  own row, the record always open).
  Switching to Sandhill's own (Juanjose, 2026-11-20): Sandhill asks whether
  its own R and Python start with only what Sandhill needs or also copy
  the packages of the user's current R and Python. A copy first shows a
  table of where each copy comes from (conda at the same or another
  version, CRAN or Bioconductor, PyPI, GitHub, or can't be copied and
  why); the user's R and Python are only read; a report afterwards
  lists what failed, each with its reason and fix. Project Settings can
  Save This Project's Packages (`renv.lock`, `environment.yml` or
  `requirements.txt` in the project, written by Sandhill from what the
  project's code uses) and Set Up This Project's Packages from such a
  file; the missing-packages bar offers the set-up when the project
  carries one.
  The lock and Advanced (Juanjose, 2026-11-20; plan sections 3, 10, 11):
  while Sandhill's own R and Python are chosen, kernels, the Terminal,
  jobs and agents run under the system's sandbox (Apple's on a Mac,
  bubblewrap on Linux when it works) so they can't write into the
  user's other R, Python, conda and Homebrew; a refused write says so
  in plain words. On a Mac an agent with its own sandbox on (Codex
  outside Full access, Claude Code with its sandbox enabled) runs under
  that instead, since sandboxes can't nest there (Juanjose, 2026-11-21).
  On Linux, with Sandhill's own R and Python chosen, the lock has one
  pipeline exception (Juanjose, 2026-12-07, Q893). It applies only to the
  full ATAC-seq and Bulk RNA-seq pipelines run with Apptainer. The
  pipeline worker, Nextflow, Java, the Apptainer launcher, and Read
  quality's R run outside the lock. They can write wherever the account
  normally can, including the user's other R, Python, conda and Homebrew
  folders when those are writable by the account. Apptainer gives
  Nextflow's tasks read-only inputs and writable work and temporary
  folders. The user's home and the host's temporary folders are left
  out of the default mounts. The separate ATAC gene-start quality check
  asks Apptainer for a clean environment and private temporary folders,
  leaves out the user's home, and gets the pipeline results read-only.
  A narrower version is possible later, with only a small helper that
  launches Apptainer running outside the lock.
  R and Python → Advanced holds the download sources
  (the fastest working one chosen by Sandhill, China's Tsinghua and
  USTC mirrors included, the system's proxy followed), the suggested
  tool per language, each R's Bioconductor release, Install Without
  Asking, and Open Terminal Here. Installs check free space first;
  installs cut off part way are offered to finish or undo on the next
  start; after an R upgrade, the packages the old R had are offered for
  reinstall from their sources. The page works for servers too.
  The AI pane (Juanjose, 2026-11-19; `docs/design/explore-next-plan.md`)
  showed, until the user hid or showed it, only with a signed-in Claude
  Code or Codex; since 2026-11-29 the right column shows anyway, on the
  AI saying how to sign in while none is signed in (on Plots until
  2026-12-07, question 847; questions 390 and 392 to 396, in the guided
  layout above and `agents.md`). The Guide points to Getting Ready when neither helper is ready.
  Explore's own window, its 2:1:1 layout with movable panels and its AI
  switch shared by Explore windows retired on 2026-11-21 for the main
  window's guided layout.
  Explore and guided analyses get their shared theme and colours from the pinned
  PubOmixR package. Each figure keeps its own labels, limits and layout.
  (Juanjose, 2026-11-26) These are Sandhill's choices; in the Bulk RNA-seq
  and ATAC-seq Guides each figure's options can change its labels,
  limits, titles and text size, and the project's colours its colours
  (Juanjose, 2026-12-07, question 864, with question 832).
  Explore's plot style (Juanjose, 2026-11-19): Sandhill's own plots take the
  look of PubOmixR, Juanjose's package (public on GitHub since 2026-11-21):
  `theme_classic` at 13 pt, a thin black frame, black axis text, no grid;
  up red `#E41A1C`, down blue `#1F78B4`, their light shades, grey for the
  rest; dashed grey cutoff lines with bold counts; enrichment dots outlined
  in black, red to white, on banded rows. Groups and other categories take
  ggsci's NPG colours for up to ten groups (Juanjose, 2026-12-08:
  “将不超过10组默认用NPG配色，其它不变”). In order, `pal_npg("nrc")` gives
  `#E64B35`, `#4DBBD5`, `#00A087`, `#3C5488`, `#F39B7F`, `#8491B4`,
  `#91D1C2`, `#DC0000`, `#7E6148`, and `#B09C85`. Past ten the default
  is D3 category20, with `hcl.colors(n - 20, "Dark 3")` added past twenty.
  In the Bulk RNA-seq and ATAC-seq Guides each figure's
  options can change its text size from 13 points, and the project can
  choose Colour-blind safe colours (Okabe and Ito's) or its own for every
  figure; when two colours a figure uses look alike to colour-blind
  readers, its options say so and offer the safe ones. Only colours
  picked by hand under Your own warn: Sandhill's and the colour-blind
  safe ones never do, and a pair warns only when one of its colours was
  picked (Juanjose, 2026-12-07, question 873). Explore's Make Plots keeps
  the defaults.
  The sample correlation heatmap's scale runs from the lowest correlation
  (down to the next 0.05) to 1 when all are above 0, in PubOmixR's blue to
  red (Juanjose, 2026-11-23; it was white to red), or in the project's
  colours when it chose others (Juanjose, 2026-12-07, question 864); a
  negative one brings back the -1 to 1 scale. In a guided analysis, Your
  samples offers Add Gene Symbols for Ensembl or Entrez IDs, and each step
  adds them again after reading the counts. PubOmixR itself (Juanjose,
  2026-11-21; `docs/design/pubomixr-plan.md`, replacing "recipes still run
  without it") draws the volcano plot (`vizVolcano()`) and the plots of
  Find Enriched Pathways (`vizEnrichment()`), and runs the enrichment
  (`runEnrichment()`); Getting Ready installs it from GitHub, pinned to one
  commit: 0.3.9's since 2026-12-16 (its pathway figures, Juanjose's
  answer P4 to `docs/design/pathways-plan.md`). Volcano plots
  automatically label the most significant genes on each side that pass
  the adjusted p-value cutoff and are beyond the fold-change cutoff. In a
  gene volcano's Options…, Also label can still name a gene anywhere on
  the figure.
  The Bulk RNA-seq Guide's MA plot labels genes by the same rule
  (Juanjose, 2026-12-15). Options… starts at 10 per side and Also label
  can add genes by name. Both the volcano and MA scripts record the
  options used to draw the saved figures.
  Only genes beyond the fold-change cutoff is on by default
  (Juanjose, 2026-12-15). Turning it off lets significant genes inside
  the fold-change cutoff be selected too. Keep saves the switch with
  the figure and its setting goes into the report, slides and scripts.
  From 2026-12-15 the MA plot uses the volcano's four fold-change
  bands and colours, with the numerator in the upper right and the
  reference group in the lower right. The fold-change axis carries no
  comparison name. Dot size shows −log₁₀ FDR, with a size key and no
  colour key. Figure axes use subscripted log bases and a real minus
  sign. Log-scaled ticks use powers of ten, and linear ticks use full
  decimals.
  From 2026-12-16 the MA and volcano plots use the same group-name size,
  1.2 times the figure's text size. The report and slides place the saved
  figure.
  Version 0.3.4 keeps a colour bar's tick
  labels from touching and colours GSEA bars and ridges by direction
  (question 930), after 0.3.3's, which writes no text of any
  figure in bold, 0.3.2's, which wrote the volcanoes' up and down counts
  in plain type, 0.3.1's (question 916), which keeps
  the colour bars' labels apart, names both groups on every volcano and
  takes the size legend's title, and 0.3.0's, which added the text
  size and the pathway plots' colours (question 875). The selected R's card shows it (Juanjose, 2026-11-26;
  `docs/design/plot-style-plan.md`): Install PubOmixR while missing, the
  installed version with Update to the pinned one while older, the version
  once ready, nothing when the check isn't available; the change goes
  through the package confirmation, and after an update the row asks to
  restart R that was running. When PubOmixR isn't installed, Explore's
  charts that only take its style (the Up/Down chart) still draw, in
  ggplot2's plain style, and their summary says the full style comes
  after installing PubOmixR from Getting Ready; the volcano and pathway
  plots, which PubOmixR draws, still need it (Juanjose, 2026-11-27).
  When the data can't support one of a step's figures (a heatmap, volcano
  or MA plot, PCA, correlation or pathway plot), the step keeps its result
  and says in one line which figure was skipped and why, never an error
  (Juanjose, 2026-11-27, approving the wording). Options that leave
  nothing to draw do the same in the Options… dialog, and the figure keeps
  its picture (Juanjose, 2026-12-07, question 864).
  Enrichment tables from other programs keep Sandhill's copy of
  the look. A gene counts as changed when its adjusted p is below the
  cutoff and its |log2 fold change| is greater than the threshold (Juanjose,
  2026-11-21; it was "at least"), the same rule as PubOmixR's.
  The volcano's log2 fold-change limits are symmetric by default, and each
  group name is centred above its shaded high-change region (Juanjose, 2026-11-23),
  alone, without "Higher in", and wrapped onto more lines when it is too
  long for its region (Juanjose, 2026-11-23). In a Guide, the volcano's
  options can set its limits and the names shown above it, and how many
  genes are labelled (10 on each side by default) and which (Juanjose,
  2026-12-07, question 864).
  Find changed genes also draws, per comparison, a heatmap of the 50 most
  significant genes up and the 50 down (row z-scores of the normalized
  expression, samples grouped by condition, PubOmixR's blue to red), saved
  beside the volcano and MA plots and in the report (Juanjose, 2026-11-23).
  Its options show 10, 25 or 50 on each side, with or without the gene
  names, and its colours are the project's (Juanjose, 2026-12-07,
  question 864).
  Find Enriched Pathways' choices (Juanjose, 2026-11-21), in Explore and in a
  guided analysis: over-representation with clusterProfiler (default) or
  g:Profiler (which sends the gene lists to its website, and says so), or
  GSEA with fgsea (seeded); gene sets GO biological process (default), GO
  cellular component or molecular function, KEGG, Reactome, WikiPathways,
  transcription factor targets (TRANSFAC with g:Profiler, MSigDB's GTRD
  sets otherwise), or the user's own GMT file; the term cutoff, gene set
  sizes and merging similar GO terms. Over-representation's background is
  every gene tested. Downloaded gene sets are saved in the project as GMT
  files and used from there, so results repeat offline. A guided analysis
  shows and edits the changed-genes cutoffs in its Find changed genes
  step. Volcano and MA Options… edit those same adjusted p-value and
  absolute log₂ fold-change cutoffs (Juanjose, 2026-12-15, Q1368).
  Keep applies them to every comparison in the step. The dashed lines,
  colours, automatic labels and Changed genes table follow the saved
  cutoffs. Sandhill selects the genes again from the saved test results,
  updates the open Changed genes tables and redraws the figures without
  fitting the model again.
  Only genes with names starts on in the gene-label options
  (Juanjose, 2026-12-15, Q1371). The changed-gene heatmap fills each
  side from the most significant named genes, and the variable-gene
  heatmap takes the most variable named genes. Volcano and MA plots
  keep all points and count the same changes. An absent, empty or NA
  name, or one matching the gene's ID with or without its version,
  does not label a gene. Turning the switch off lets those genes use
  their versionless IDs. Reports, slides and scripts use the figure's
  recorded choice. Tables keep every row and the original gene ID for
  lookup, with the versionless ID in the name column when there is
  no name.
  Gene symbols (Juanjose, 2026-11-19; `docs/design/gene-symbols-plan.md`):
  for a gene column of Ensembl or Entrez IDs in a human or mouse table,
  the card offers Add Gene Symbols. It adds a symbol column as the first
  (left-most) column (Juanjose, 2026-11-23) in the session's copy (the file is never changed), from
  org.Hs.eg.db or org.Mm.eg.db via `AnnotationDbi::mapIds` (version
  endings dropped, the first symbol when there are several), says how
  many genes got one, and plots then label genes by symbol. A gene with
  no symbol has its ID in the symbol column, never NA (Juanjose,
  2026-11-19). Use IDs Instead goes back. The organism packages (about
  90 MB each) install on their own from Getting Ready, into the library
  the user picks.
  Find Changed Genes (Juanjose, 2026-11-19; `docs/design/find-changed-genes-plan.md`)
  starts from raw counts and named sample factors. Every annotation
  column in a sample sheet is a factor; the first level is the reference
  and can be moved. Ready-made designs cover one or two factors, their
  interaction and numeric dose trends; Compare chosen pairs ticks one or
  more pairs of groups, each its own results table (Juanjose, 2026-11-23,
  replacing Compare two groups). Before Find Changed Genes runs,
  Sandhill checks the included samples for empty combinations the
  design needs, overlapping factors that cannot be separated, and
  groups with fewer than two samples (Juanjose, 2026-12-15). Designs
  that cannot run are greyed out, with the reason and a second factor
  that would work when one exists. The same checks cover straightforward
  written formulas. R checks the remaining formula terms and any further
  design errors are explained in plain language.
  The Guide's Find changed genes page (Juanjose, 2026-12-15, "这个find
  changed genes页面有点乱，能否重新设计一下"; part 3 of the plan, F1–F7, all
  as recommended): before a run its choices show at once, short, at the
  left, and what the chosen ones mean takes the step's right 30% column
  (the chosen design's name, formula, test and when to use it; Wald or
  LRT; the chosen batch handling's line; Normalise by's lines); Explore
  a Table, which shares the form, puts that help under the choices. The
  two factor rows are "Compare" and "Within each", and the ready-made
  designs are one list named from the factors and their levels
  ("dexamethasone vs untreated within each cell_line"), not fixed words;
  the design those words describe comes first and is chosen until
  another is, the recommended start of 2026-11-19 (the drug within each
  genotype, with the drug under Compare). Only the chosen design's
  formula, test and when-to-use line show, replacing "each showing the
  formula and test it runs and one line on when to use it" of
  2026-11-19. Each different reason a design can't run is said once,
  above the designs it greys; the footer only asks for a design that
  can run. Batch handling is a menu. Chosen pairs have one tick each,
  with Swap for the direction. Run closes the choices and the cutoffs,
  and while the step runs one line says what runs ("DESeq2 ·
  dexamethasone vs untreated within each cell_line · 4 results tables ·
  no batch correction · changed: adjusted p below 0.05 and more than
  2-fold"); after a run Change… shows the choices above the results and
  Hide Choices closes them, and a failed run shows them again under one
  plain line, R's own message folded under it, the footer saying only
  that it stopped. Past two comparisons the page gives their count and
  the design's name, the whole list under Show all; the cutoffs line
  says the fold change once ("Changed: adjusted p below 0.05 and more
  than 2-fold.") and has its own Change…. Every step that uses the
  shared step page says what it makes in one sentence after what it is
  for, where it listed every output with a line each.
  The Guide's Pathways page (Juanjose, 2026-12-16, "Pathways页面也太乱，
  按钮太多，需要重新设计"; `docs/design/pathways-plan.md`, P1 C with his
  note "Method也改成下拉列表框的形式", P2–P5 A) reads like Find changed
  genes: before a run its choices show at the left, short, Method and
  Gene sets each a menu (KEGG's licence in its help, not its name), the
  cutoffs one line ("Terms: adjusted p below 0.05, gene sets of 10 to
  500 genes, similar GO terms not merged.") with its own Change…, and
  what the chosen ones mean takes the right 30% column (the method, the
  gene sets, merging similar GO terms when it applies); Explore a Table's
  Find Enriched Pathways, which shares the form, puts that help under the
  choices. A choice the method doesn't take isn't shown (no sizes with
  g:Profiler; Merge similar GO terms only with clusterProfiler on GO);
  its help says so. Run closes the choices to one line of what runs; a
  finished step says once, over its results, what they were found with
  ("Found with Over-representation (clusterProfiler) · GO biological
  process · terms with …"), and after other choices the footer says
  "Your changes apply when it runs again.", on Find changed genes too.
  With several comparisons each is a row with its numbers ("N080611 vs
  N61311 · 180 higher · 0 lower · 180 in all"), the first open and the
  others folded, on Pathways and Find changed genes alike; "Term hits"
  is "In all". Its figures are PubOmixR 0.3.9's: a dot plot with no terms
  on one side is the other side's panel alone, and the bar plot names its
  sides in a key, has no empty half with one side, names the gene sets
  in words and is drawn taller when its names need two lines.
  The methods are DESeq2, edgeR and limma-voom. Batch handling can use
  fixed terms for batches or donors, SVA, RUVg, ComBat-seq or ComBat-ref.
  Bulk RNA-seq's Find changed genes offers an optional low-expression
  filter before fitting (Juanjose, 2026-12-15, Q1377). All three methods
  keep a gene if its original count is at least X in at least N included
  samples, before any batch correction. N and X are positive whole
  numbers and N cannot exceed the number of included samples. When
  enabled, this takes the place of edgeR's and limma-voom's
  `filterByExpr`. With the option off, those two methods keep using
  `filterByExpr` and DESeq2 keeps fitting without a pre-filter. DESeq2
  keeps its independent filtering with either choice. The
  [DESeq2 authors' guide](https://bioconductor.org/packages/release/bioc/vignettes/DESeq2/inst/doc/DESeq2.html#pre-filtering)
  uses an optional raw-count filter before fitting and
  [independent filtering](https://bioconductor.org/packages/release/bioc/vignettes/DESeq2/inst/doc/DESeq2.html#independent-filtering-of-results)
  on average normalized counts when adjusting p-values to improve power.
  The right column explains the chosen filter and shows how many genes
  entered the last fit, how many were removed and how many got a p-value
  for each comparison. Applying a different filter requires Run Again.
  The run's tables, volcano, MA and heatmap use the retained genes.
  Methods, reports, slides and scripts use the recorded run's settings
  and results. Changes to the adjusted p-value and fold-change cutoffs
  still reuse the fitted results.
  `removeBatchEffect()` is for PCA and heatmap values only. Each comparison
  adds a results table with its direction and gene symbols carried over.
  Omnibus tests report a fold change for a separately chosen comparison.
  New comparisons in the Guides and Explore a Table have Shrink fold
  changes with apeglm ticked for DESeq2 (Juanjose, 2026-12-15). Reopening
  a Guide keeps the setting and results of its last run. If apeglm cannot
  shrink a displayed comparison, the step keeps the unshrunk fold changes
  and says so. The test's p-values are retained, including for LRT.
  The exact run is in `steps.R`, which names each table's reading once,
  however often the project is opened, and again only when what is read has
  changed; it runs from top to bottom in a fresh R (Juanjose, 2026-12-23).
  Methods include the design, test, batch
  handling and package versions. The packages install on demand from
  Getting Ready into the library the user picks.
  Compressed tables (Juanjose, 2026-11-19; `docs/design/find-changed-genes-plan.md`):
  CSV, TSV, TAB and TXT also open gzipped. For ZIP, TAR and gzipped TAR,
  choose which tables to copy into the session; the archive stays as it is.
  For one counts file per sample, Combine into One Counts Table keeps the
  genes found in every sample, lists the gene counts, and saves a CSV
  and the recipe in `steps.R`.
- Linux (Juanjose, 2026-11-18): Sandhill comes to Linux by way of Ubuntu
  (`docs/design/linux-plan.md`); other Linux systems and desktops wait.
  There Sandhill draws close, minimise and maximise in its title bar, on
  the right as Ubuntu puts them, and all three always show, whatever the
  desktop's own button setting says.
- Linux on hold (Juanjose, 2026-11-18): the Ubuntu version works (checked on
  Juanjose's Ubuntu 26.04), but it waits until the Mac app is as stable as
  possible. The Ubuntu version was the GPUI app's; the nsh app is Mac-only
  until Linux resumes on nsh's GTK 4 backend, in a plan of its own (Juanjose,
  2026-11-26). The GitHub workflow still starts only by hand. No `.deb`
  is released.

### Immunofluorescence images

Juanjose, 2026-12-01, questions 476 and 480 to 494. The analysis starts from
a folder on This Mac or a connected server, with Your images, Channels,
Your samples, Image quality, Find the cells, Check the cells, Positive
cells, Positive areas, Compare groups and Report. Phase 1 processes the
first four steps. Your images confirms field-to-sample and control
assignments, optionally records how fields were chosen (484), and offers
projection or the sharpest slice (467, 483). Your samples records what each
sample represents and how it is grouped. Channels names markers and their
uses (487).

The view uses the same per-channel brightness range across analysis fields,
with Auto for a single field (471, 488 and 489). Image quality keeps field
exclusion reasons. It warns about uneven light (492), records examples and
the autofluorescence choice (494), and leaves bleed-through for the later
steps (493).

Phase 2 (Juanjose, 2026-12-01, questions 465–470, 474, 486–487
and 493–494). Find the cells defaults to InstanSeg, with a trial of up to
three fields. Check the cells shows sampled patches per sample, permits
corrections and a hand count, and flags correlated marker brightness
when there are no single-stained controls. The Image quality
autofluorescence choice acts on the cells. Channels chooses Positive
cells in the nucleus or whole cell. One threshold is set per marker
across the experiment, with groups hidden by default. The double-positive
share starts with the first marker's positive cells as its base (Q513).
Comparisons use samples as the unit and show fields and samples in
SuperPlots. The Report keeps the methods and same-brightness paper panels.
A comparison that starts puts the one before away: Compare groups and the
Report are out of date until one runs to its end, so after an error, Stop or
a lost program no older result shows, as in RT-qPCR and Western blot (Q1334).
What was measured in the images stays, and a report already written can
still be opened (Juanjose, 2026-12-23).

Phase 2 screen answers (Juanjose, 2026-12-01, Q501–Q517).

- Q501 and Q502. Measure offers Whole cell, Nucleus only and Not measured.
  Recognized nuclear markers start at Nucleus only, marked Guess until
  changed or continued.
- Q503–Q506. Setup follows the finder. Try on a Few Fields is optional.
  The comparison trial suggests the classical way at 95% agreement.
  Cellpose is the third finder in Change… and shows its review in the
  step. A graphics-chip failure stops the run and offers a fresh whole
  run on the processor or the chip.
- Q507 and Q508. Check the cells offers Remove, Merge, Split and Draw,
  with Undo for the last cell fix. Show the List can undo a chosen fix
  and its dependent fixes (Q522, 2026-12-01). Draw uses the same polygon tool as
  Exclude a Region. This replaces Q470 and Q474's decision to draw missed
  cells through QuPath in phase 3. Find Again asks before dropping the
  cell fixes, keeps their history, and keeps regions and left-out fields.
- Q509–Q511. Count a Few by Hand hides the outlines until the person
  finishes. Bleed-through warnings name the marker pair beside affected
  results in Positive cells, Compare groups and the Report. Image
  quality and Check the cells share one autofluorescence switch.
  Changing it puts Positive cells and later steps out of date.
- Q512–Q514. A line uses the cell's mean brightness. The median stays in
  the table. Double-positive share defaults to the first marker's
  positive cells, with the second marker and all cells as choices.
  Outlines by offers either marker or both, with double-positive
  outlines white in the combined view.
- Q515–Q517. Three or more matched groups use ANOVA with the experiment
  as a block, followed by Dunnett's comparisons. Brightness measures
  start unticked when microscope settings follow the groups. The
  reason is shown and Test Anyway carries it into the result. Paper
  figures start with the field closest to each group's median for the
  first measure. Picking by eye stays available and is recorded.
- Q522. Compare groups' Change… starts at Holm adjustment across measures
  and warns below two fields or 100 cells. A sample with a value still
  counts. The person can change all three settings.

Phase 3 background (Juanjose, 2026-12-02, Q530). Channels chooses
Positive area and vessels per marker (Q487, 2026-12-01), with another
marker for coverage. Positive areas keeps one line per marker across
the experiment, hidden group names by default and the control or by-eye
choice recorded (Q466). Each drawn or imported region gets its own
results. Compare groups pools whole fields within each biological sample
(Q469). Image quality offers Correct All Fields the Same Way for uneven
light (Q492), with one recorded flat-field per channel. The measured
bleed-through from single stains follows the affected measures into
Compare groups and the Report (Q510).

Phase 3 screen answers (Juanjose, 2026-12-02, Q532–Q543 and Q548).

- Q532–Q533. Channels has one Measure menu with ticks for the cell
  compartment, positive area, vessels and coverage. Vessel and coverage
  marker names suggest choices marked as guesses, in the same way as
  the nucleus and whole-cell guesses.
- Q534–Q536. Correct All Fields the Same Way refreshes brightness,
  positive areas and vessels while keeping cell outlines and fixes.
  Positive cells and subsequent results become out of date. Flat-field
  correction uses the sample fields or the lab's bright and dark reference
  images. Single-stained controls have a stained marker in Your samples.
  The directional leakage is shown with the control. Correction starts off
  and is suggested above 5%.
- Q537–Q539. A marker has a separate pixel line for positive area, vessels
  or coverage, starting with the control. Positive area shows its outline
  in the marker's colour. Vessel profiles touching the top or left count
  unless they touch the bottom or right. The number left out is recorded.
  Sizes use complete profiles.
- Q540–Q541. Name regions before measurements in Image quality. A region
  can be a drawn shape, a QuPath annotation or the rest of the tissue.
  Exclusions apply to all regions. Measure the whole tissue and each
  region for cells as well as areas and vessels. Compare two named
  regions within the same samples. Compare groups inside a region when
  each group has measurements there. Keep the whole-tissue comparison.
- Q542–Q543. Remeasure QuPath outlines with the confirmed Sandhill lines.
  Keep QuPath's values and classes in the table and warn above 5%
  classification disagreement. Record QuPath changes as undoable fixes
  whose source reads “in QuPath”.
- Q548. Gain that follows the groups carries a caution on the marker's
  positive cells, positive areas and vessels in the comparison results
  and the Report. Exposure differences that follow the groups carry
  the same caution.

- Q564–Q565 (Juanjose, 2026-12-02). Marker names start without the dye
  in new analyses, including phase 2 result columns and the nucleus
  guess. “CD31 AF532” starts as “CD31”, and “FOXP3 eF570” guesses
  Nucleus only. Add endomucin (EMCN) and VE-cadherin (CDH5 and CD144)
  to the vessel guesses, including VE-cadherin without its hyphen.
- The pixel size (Juanjose, 2026-12-26, Q1848). The microscope's own file,
  OME data and ImageJ's calibration are trusted, whatever the size. A plain
  TIFF's resolution counts only up to 10 µm per pixel: above it, it is a
  print resolution (dpi), and the size is asked for. Your images says where
  the size comes from; one typed under Type Another… wins for every image.
  An older analysis made with a print resolution is out of date and says
  why, and its numbers stay until its steps are run again.
- A TIFF with one channel in 8 bits and a colour table that only draws it in
  shades of one colour, grey included, is a microscope's channel as a grey
  TIFF is: its numbers are the channel's own. It joins the others by the
  file names' endings, and brightness can be measured (Q1848). Other colour
  tables stay pictures for display (question 481), and join too.
- A channel has one colour everywhere, in Channels, in the pictures on
  screen and in the saved ones (Q1848): the one chosen, else the file's,
  else its light's, else by its place, where two channels are green and
  magenta (`ImageChannel::drawn_colour`). A saved merge adds the colours up,
  as the picture on screen does, so it shows where two channels overlap.
- Explanations and hints name only what Channels' Measure chose (Juanjose,
  2026-12-27): no vessels where only areas are measured, no cells where none
  are counted. The pages where that is chosen still explain every choice.
- The tissue that areas and vessel densities are a share of (Juanjose,
  2026-12-27, Q1853, as the approved drawing of Positive areas says; the
  measures are in `docs/design/immunostaining-plan.md`):
  - It is where the channels in use, smoothed by 10 µm, are above their
    background, so that the dim tissue between nuclei counts. Near the edge
    the picture smoothed by 1 µm says where the tissue ends, so that the
    edge doesn't move out onto the glass (1.7 µm in the median of 51 real
    8-bit fields, 4.5 µm before). A quarter of a grey level is the least
    that counts as above the glass, so that uneven tiles of a stitched 8-bit
    slide are no tissue. At 12 or 16 bits it does next to nothing: there a
    channel with next to no signal can still make such tiles tissue.
  - Dark gaps and holes up to 50 µm wide are tissue (a round hole of up to
    about 2,000 µm²). Wider ones, such as tears, are not. The width
    replaces the drawing's 1,000 µm² (Juanjose, 2026-12-27), which was
    counted on the smoothed picture, where a hole looks smaller than it is.
  - A vessel's lumen is tissue whatever its size: a dark place that one
    vessel's profile closes round. It is added when the vessels are
    measured. Without a vessel marker a wide open lumen can't be told from a
    tear, and is left out.
  - Areas measured by the older rule, and the comparisons and report made
    from them, are out of date with one line that says why. Their numbers
    stay until they are measured again.

### Brightfield tissue

Juanjose, 2026-12-30. Q1707 A allows graded points, hand outlines and
QuPath nuclear outlines. Q1708 A requires reviewing the entire chosen
area in tiles, without sampling. Q1709 A requires the arithmetic and
handling checks in the manual scoring plan, with independent validation before enabling
either measured colour score. Q1710 A rules out machine suggestions.
Q1711 A approves building this separate manual route. Merging still
requires a separate decision.

Juanjose, 2026-12-30. After Q1706 A, Juanjose said “想做” about
option B, a separate route where people mark nuclei or import outlines
and Sandhill calculates scores. Plan this route for review first.
Automatic finding stays paused with its original reference and targets.
See the [manual scoring plan](../design/brightfield-manual-plan.md).

Juanjose, 2026-12-30, Q1706 A. Keep automatic nucleus finding paused
after the Cellpose check. Preserve the phase 1 work and the existing
accuracy requirements. Leave the Guide out of main.

Juanjose, 2026-12-22, Q1661 A. Show only DAB in the first release of
Brightfield. Add H&E and QuPath when they work.

Juanjose, 2026-12-22, Q1621–Q1625. Give brightfield its own Guide next
to Immunofluorescence images under Images, blots and qPCR. Phase 1
opens TIFF, PNG and JPEG microscope photos on This Mac. Review the
nuclei and their staining, then compare the share of DAB-positive
nuclei and the H-score by donor. See the
[Brightfield plan](../design/brightfield-plan.md), section 9.

### RT-qPCR

Juanjose, 2026-12-08, Q1016 to Q1034, phase 0's answers Q1043 to Q1051
and the phase 1 screens' Q1052 to Q1056
(`docs/design/western-qpcr-plan.md`). Start an Analysis asks "What kind
of data?" in two short lists under two pills, Sequencing (Bulk RNA-seq,
Single-cell RNA-seq, Bulk ATAC-seq) and Images, blots and qPCR
(Immunofluorescence images, RT-qPCR; Western blot joins it in phase 3),
opening on the pill last used. "Data from my own experiment" reads
"Files from sequencing, a microscope, a gel imager or a qPCR machine".
RT-qPCR runs on the device that holds the exports in seven steps: Your
plates, Targets, Your samples, Replicates and blanks, Reference genes,
Compare groups and Report (phase 2 built the last three on 2026-12-08,
Q1060; R starts once Replicates and blanks is done).

- Your plates reads each machine's export with Sandhill's own readers.
  When Sample and Target look the wrong way round (sample names in
  Target, a well's place in Sample), one box asks Swap Sample and Target
  or Keep Them as Read, each plate's target typed once and guessed from
  the file's name; Continue waits for the answer (Q1052). Wells can be
  marked as another target; Sandhill points at them when a sample has
  more wells than the others and they melt more than 1 °C from the
  target's usual peak, naming another plate's target that melts there
  (Q1053). A plain table's layout is guessed from its headings, marked
  Guess and confirmed (Q1054); with one Cq column per replicate, the
  person is always asked whether the columns are one sample's wells or
  separate experiments (Q1055). Not a Plate sets a stray spreadsheet
  aside.
- Replicates and blanks suggests, never drops, a well: one far from its
  two agreeing partners, or more than 3 cycles from both of the others
  whatever they do (Q1045); the person ticks it, with a reason.
- Every Cq shown is rounded half up, as papers print it; the tables
  written to files keep every digit (Q1056).
- Reference genes (phase 2, as drawn in `reference-genes`): each
  reference gene's Cq by group and geNorm's M, and a table of its mean
  Cq, its shift with each group measured against the others (flagged
  above 0.5 cycles) and a Use tick; every one is ticked until the person
  unticks one. With one reference gene the warning stays in Compare
  groups and the report (Q1028). With one or two, the Cq by group is
  still drawn, and a line under it says why the stability figure was
  skipped: it needs three (Juanjose, 2026-12-22). The figures drawn before
  go as a new draw starts; the numbers are Sandhill's own and stand
  whatever R does.
- Compare groups (as drawn in `fold-change`): each target by group,
  every sample a dot with the mean and its 95% interval on a doubling
  scale, bars as an option in Options… (Q1031), and every fold change
  with its interval, in the project's colours; the efficiency's pills
  open Targets, and the 100% efficiency warning stays while it is
  assumed (Q1027). The p-values are adjusted by Holm across every
  comparison shown. Change… chooses the reference group, matched
  samples (pairs or blocks) and each group against the reference
  (Dunnett's) or every pair (Tukey's). A run that fails or is stopped
  leaves the step out of date, and Run Again runs the comparison last
  chosen. While it is out of date, from that or from a change in an
  earlier step, its older sentence, figures and table are not shown, as
  in the other Guides (Q1334) (Juanjose, 2026-12-22).
- When R can't draw a figure, stops, is stopped or isn't there, the footer
  of Reference genes and Compare groups says so, a figure not drawn in
  Western blot's words with R's own message, whole under the pointer
  (Juanjose, 2026-12-22).
- Western blot's Normalise and Compare groups keep the same rules, from the
  same code: a run that fails or is stopped leaves Compare groups out of
  date with nothing older shown but the blot for a figure, which R doesn't
  make; Normalise keeps its numbers and stays done, and Draw the Figure is
  in its footer while it has none (Juanjose, 2026-12-22).
- A Western blot has one control group: the group Normalise's folds are of is
  the one Compare groups compares with, and both pages name it. Change… on
  either page sets it for both; the newest choice wins. Another control puts
  the older comparison away and leaves it and the report out of date; pairs
  picked for the control before are cleared, and the test and blocks stay.
  An analysis an older version saved with two controls opens with its
  comparison out of date and says which group it was with; opening it changes
  nothing in the file. RT-qPCR's control is chosen in Compare groups only, and
  Immunofluorescence's is the first group in Your samples (Juanjose,
  2026-12-23). It follows that Normalise's figure goes as another control is
  chosen and is drawn with it after the comparison, or as the project opens
  when it was closed meanwhile (built with
  `docs/design/done/guide-background-plan.md`, "Old results stay whole").
- In RT-qPCR and Western blot the control group follows its new name, whether
  the group was typed anew or its samples were, and so do the pairs picked
  and a comparison being chosen in Change…. Only when the group is really
  gone (no sample of it is compared any more, or they went to several groups
  or into another one) is the control the group that Sandhill guesses again,
  and the page says so (Juanjose, 2026-12-26, in place of 2026-12-23's rule
  for a control renamed away). A name that is still a group's is never taken
  for another: when two groups swap names, the control stays by its name and
  the page says where the samples it had are. An analysis compared before
  this has no record of who was in its groups: a control that is gone from
  it is guessed again, and the page names the one it uses.
- What a person says of a sample in RT-qPCR and Western blot belongs to its
  wells or its lanes, not to its name: a sample left out stays out, and a
  group typed stays, when its name is corrected, emptied for a moment or
  doubled. Your samples then says which names it read anew, and waits for
  its Continue: Confirm in Lanes no longer settles it by itself. A gene's
  use, its typed efficiency and a reference gene's tick stay with its wells
  too. An older analysis whose left-out sample has lost its name says so in
  Your samples (2026-12-26, after Q1844).
- Immunofluorescence keeps the same rules, with each sample's images in the
  place of its wells: ticks, groups, roles and the reason why an image was
  left out stay with the images, whatever they are named and however often
  they are read again. Its control is still the first group in Your samples:
  a row keeps its place when its name changes or it is left out, so another
  group is the control only when none of the first one's samples is
  compared any more. Compare groups then says which group is the control now
  and which the last comparison was with. A comparison an older Sandhill made
  with another group, as it did once the first sample was left out, is out of
  date and says so as the project opens. Pairs picked and the figure's
  colours and names go with their groups to new names; a pair whose group is
  gone is left out of the test and the page says so (2026-12-26).
- Read Again in the three Guides looks at the files' contents. When nothing
  changed, nothing goes out of date. When something did, the results after it
  are out of date and one line on their pages says what changed: which wells,
  which pictures or which images. What was said by hand stays with the
  samples, membranes and images that are still there, and one that can't be
  read for a while has it back when it can (2026-12-26).
- In Western blot what is chosen for a protein (what it is divided by, its
  place in the figure) belongs to its place on the membrane and stays when
  its name changes. Names typed for the lanes of a confirmed membrane are
  saved on leaving Lanes, and what was worked out from the older ones goes
  out of date (2026-12-26).
- Western blot's Normalise table is as wide as its words: every sample and
  group name is whole on one line, and what doesn't fit is reached by
  scrolling the table sideways, as in the other Guides' wide tables. A line
  beside a button wraps inside its column (Juanjose, 2026-12-23).
- A Guide's table wider than its page scrolls, and its edge fades
  (`look.md`): it is never cut off at the right with no way there. This
  follows from the fade Juanjose asked for on 2026-12-23. A question asked in
  such a table's row stands by its buttons, in sight at the last column.
- The comparison tables of RT-qPCR, Western blot and Immunofluorescence are
  one table with the same rule. When room is short its columns first give up
  what their words don't need, so the p-values are in sight whenever they can
  be; then it scrolls. The bold line that names Immunofluorescence's test
  wraps (Juanjose, 2026-12-23).
- Group names under these two steps' figures stand side by side while they
  fit, else at 45° as in the other Guides, a very long one on two lines;
  none is shortened, on screen or in the saved figure. The note at the
  bottom takes another line when it is wider than the figure; a figure at
  its own size grows by it, one on a chosen paper size doesn't (Juanjose,
  2026-12-22).
- The Report is the Bulk Guides' own, with slides and scripts, the
  plates' methods with each target's threshold (Q1026), the wells left
  out and the MIQE 2.0 list, the rows only the bench can answer left
  to fill in by hand.

### Statistics and graphs

Juanjose, 2026-12-08, Q1065 to Q1078, every recommendation
(`docs/design/stats-graphs-plan.md`): statistics and graphs for bench
data, the way GraphPad Prism is used (a small table typed or pasted, a
test chosen from the design, a figure with its marks).

- It lives in Explore a Table (Q1065). A table of measurements is a kind
  of table Explore understands, What we know holds its design, and
  Compare Groups (later Fit a Curve, Compare Survival, Test the Counts)
  is what can be made. New Table… lets a person type or paste. A file of
  its own, opening as a tab in any project, can follow on the same engine
  if tables inside ordinary projects turn out to matter. After groups
  come two things varied and the same subjects again (Q1066).
- Sample size (Juanjose, 2026-12-24, Q1831 B, Q1832 A,
  [five steps](../design/done/animal-numbers-plan.md)). Start an Analysis has
  a separate Plan sample size row on This Mac. No input file is required.
  Begin with independent groups and pairs, then groups and factors,
  proportions and time to event, repeated measurements, then RT-qPCR and
  Western blot. Leave sequencing’s Work It Out unchanged.
  Plan prospectively with the test Compare groups will use. Count independent
  units, distinguish evaluable numbers from preparation after loss, and
  show uncertainty in pilot SDs. Never use an observed effect to explain
  a completed study by calculating its power. Keep the assumptions,
  English justification and reproducible R calculation with the plan.
- Sample size, step 2 (Juanjose, 2026-12-24, Q1832 A). Size the
  comparisons the experiment needs, with the same family as Compare
  groups. Use Dunnett for a common control, Tukey for all pairs and
  Holm for selected pairs or across the two rows. Keep a difference
  between changes distinct from two within-row comparisons. A day used
  only for scheduling differs from a complete block. For pooled sexes
  balance the allocation. For separate effects use sex as a factor.
  Count whole cages or litters when assigned together and analysed as
  means. Recalculate for a smaller shared control. Count a descriptive
  sham separately and give no power claim for it. Explain combinations
  without a matching analysis before giving any count.
- Sample size, step 3 (Juanjose, 2026-12-25, Q1832 A). Keep a
  fixed-day event percentage separate from the event-free percentage
  at follow-up. Scan integer counts for two-sided Fisher and show dips.
  For time to an event, show Schoenfeld events before animal counts.
  Confirm with the unweighted log-rank rule used in Compare groups,
  including ties and independent censoring. Apply Holm across all pairs
  for three groups. Count deaths under study as events. Stop for
  competing deaths, crossing risks or related dropout. Use the existing
  Statistics package notice for missing survival (Q1072).
- Sample size, step 4 (Juanjose, 2026-12-25, Q1832 A). With repeated
  visits, distinguish the group by day interaction from a prespecified
  day with Holm across visits. Match the Statistics random-intercept
  model and its degrees of freedom. Keep observed readings after an
  unrelated missed visit. Stop for death or outcome-related dropout.
  For individual measurement goals, take the largest preparation count
  per compatible batch, allowing for common loss once. Separate terminal
  days or mutually exclusive tissue need separate batches. A claim that
  all differences will be detected needs a joint model of outcomes and
  shared losses. Use the existing Statistics kit notices (Q1072).
- Sample size, step 5 (Juanjose, 2026-12-25, Q1832 A). Read only the
  selected completed bench analysis. Use normalised log2 values per
  independent sample and target. Never count wells or lanes. Preserve
  Compare groups' reference, pairs, test, blocks, within-target adjustment
  and Holm across tested rows. Refuse unsupported designs including fixed
  point. Show pilot uncertainty and prospective detectable folds. A shared
  animal batch can combine independent two-group assays for individual
  goals only. Recalculate with shared loss once.
- The ways in: Start an Analysis ▸ "a table someone gave me" gains New
  Table… (its new line, "A table of numbers: someone's results, or my
  own measurements", is a proposal); Images, blots and qPCR gains a last
  row, Other measurements, opening the same page; each bench Guide's
  Compare groups gains Explore This Table; a `.csv` or `.xlsx` in any
  project gets Open in Explore a Table on its right-click menu.
- A result is drawn as a Guide's step is: a title, a sentence, the
  figure, the table, a notes column with warnings first and What to look
  at, and a bar with Change…. A small typed table also shows in the
  Guide tab beside its figure.
- What one row is (a separate sample, one experiment or person with
  every group in it, or repeats of one sample) is always asked, once for
  each table, before the first test. Sandhill's guess is marked Guess
  and waits for the person (Q1067).
- The test follows the design, as the Guides choose it, never a test of
  normality. The rank tests are behind Change…, each with when it fits,
  and the checks warn in words (Q1068).
- Over each bracket goes the p-value, exact as journals ask; stars are a
  choice in Options… (Q1069). A bracket is drawn only for a comparison
  that was tested, never for the overall test.
- The bar, when nothing is chosen, is the mean's 95% confidence
  interval; the SD and the SEM are one click away, and the line under
  the figure says which it is (Q1070).
- Scale in group plots follows the selection for Bars as for Dots
  (Juanjose, 2026-12-15). Even is linear, Doubling uses log₂, and
  Tenfold uses log₁₀. The default is Even for differences and Doubling
  for ratios. The axis name and ends are independent settings.
- A changed number is worked out again by itself, half a second after
  the last change, while the session's R runs; otherwise the result
  says "Out of date: run it again" (Q1071).
- One engine, `assets/quick/stats.R`, for this and for every Guide's
  Compare groups (Q1073). The image and RT-qPCR Guides move onto it in
  the plan's phase 2, behind a gate that their numbers do not change;
  RT-qPCR's phase 2 finishes on `compare.R` first (Q1077).
- The Guides keep their table laid out for Prism, with Explore This
  Table beside it (Q1074).
- The image Guide's Compare groups (Q1078): until the engine, its words
  say what `compare.R` runs. For three groups or more that is Dunnett's
  test of each group against the first in the samples' order, never
  Tukey's; no rank test is offered for three groups or more; the
  figure's one bracket carries the overall test's p, and the page says
  so; the methods say the same. The real fixes come with the engine in
  phase 2. Changed on 2026-12-09.
- The plan's numbers marked "proposal" (2,000 typed cells, the control
  names, Benjamini and Hochberg from ten measures, a cloud past 200
  dots) are tried in phase 0 and asked before the phase that uses them.
- Phase 0's answers (Juanjose, 2026-12-09, Q1097, Q1098, Q1084–Q1087):
  Dunnett's p is Sandhill's own exact calculation, the same on every
  run, and Tukey's with unequal groups is Tukey–Kramer, R's own `ptukey`;
  phase 1 installs nothing; phase 2 extends the Statistics kit already
  in Sandhill's install list (emmeans, multcomp, mvtnorm, added for the
  Guides' Compare groups on 2026-12-09) with survival and nlme, rather
  than making a second kit;
  phase 2's gate against `compare.R` allows 0.001 in a Dunnett's p and
  0.002 in its interval; the warning that groups do not vary alike uses
  a limit set by the number of groups and their sizes, so that it comes
  1 time in 20 when they truly vary alike (it replaces the proposed 3
  times); New Table… takes typing and pasting, with a text box always
  waiting in the active cell, as in Excel.
- Phase 1's screens (Juanjose, 2026-12-09, Q1100–Q1105, as drawn in
  `docs/design/ui/stats-graphs/p1-*.png`): in the grid Return keeps a
  value and moves down, Tab moves right, the arrows move, Escape puts
  back what was there, a double-click changes part of a cell, ⌘V pastes
  from the cell picked and ⌘Z undoes a change, a whole paste at once
  (Q1100); no test runs while a cell cannot be read, until each is a
  number or left out with a reason (Q1101); a matched table where an
  experiment lacks a group tests only the complete experiments and says
  which was left out and why (Q1102); after Friedman's test each group
  is compared with the control by the rank sums within each experiment,
  with Holm's adjustment (Q1103); a result changing while a number is
  typed dims and is worked out again half a second after the typing
  stops; "repeats of one sample" with nothing else says nothing can be
  tested and why; Change… shows the mixed model as not fitting until
  phase 2 extends the Statistics kit.
- Phase 2's screens (Juanjose, 2026-12-09, Q1146–Q1153, as drawn in
  `docs/design/ui/stats-graphs/p2-*.png`): the image Guide's bar is the
  mean's 95% interval like every other figure (Q1146); across measures
  Holm's adjusts every comparison together, in the image Guide too
  (Q1147); the mixed model is nlme's, by REML with nlme's degrees of
  freedom, wherever one is used (Q1148); Western blot's Compare groups
  moves onto the engine with RT-qPCR's, its uneven blocks keeping the
  seeded multivariate t (Q1149); Explore This Table opens a new Explore
  session on the table the Guide writes, kept in the Guide's project
  folder (Q1150); two things varied compares each column with the
  control inside each row (Dunnett's), then Holm's across the rows
  (Q1151). Q1152 replaces Q1102 once the Statistics kit is in R: a
  matched table with a gap then uses the mixed model and every value
  counts; without the kit it tests only the complete experiments, as
  Q1102 said, and offers the kit. Changed on 2026-12-09.
- One experiment counts once (Juanjose, 2026-12-27, Q1849, "先平均再比较"): in
  a table of two things varied, and in one of several measures, the
  values of one experiment in a place or a group (its wells) are
  averaged before they are compared, as in a table of one measure; so
  are those of one subject. The figure shows them faint behind the mean,
  and the page and the methods say it. Where two values in one place
  have no name, the page asks for their names first. A result from
  before, which counted each value on its own (so its p can be too
  small), says that it is out of date and stays until the person has it
  worked out again.
- What is compared is said as it is (Juanjose, 2026-12-27, "Do it"): where
  every pair, every place or pairs picked by hand are compared, no group
  is called the control; What we know and the notes name what is compared
  ("Every pair of groups"), and Change… marks the choice that is in use,
  picked pairs too. A table in which every place is compared with every
  other has no column for Holm's adjustment, which it did not get. Counts
  have a control only in two rows by two columns: of three rows or more
  each pair is compared, or all of them by one test. Empty
  cells are counted in every kind of table before any page says that none
  is missing.
- An adjustment is named, and its paper is listed, only where R used it
  (Juanjose, 2026-12-27, "Do it"): Holm's (1979) where more than one p was
  adjusted by it (across measures or rows, between curves, survival curves
  or rows of counts), as Dunnett's (1955) only beside Dunnett's test. One
  chosen pair has nothing to adjust, so no adjustment is named; pairs that
  a Guide compared by Tukey's test say Tukey's.
- The cards over Your numbers are the same on every page (Juanjose,
  2026-12-27, "Do it"): each says what its layout holds and what this table
  lacks for it, and can be picked only when the table fits; none says that
  it comes later. A table of two things varied has a column for each
  repeat, so Groups side by side can't be picked for it.
- The first sentence of compared curves gives each curve's own number (its
  IC50 or half-life) against the first curve's, with its p; with more than
  four curves it gives the first and counts and names those of the rest
  that differ. With Every number it then names which other numbers differ
  after Holm's. The Methods and the notes name every number that was
  compared, and none that was fixed (Juanjose, 2026-12-27, "Do it"). A
  curve whose p is 0.05 or more is said not to be told from the first by
  this test, as for groups. Where nothing is compared (Nothing in Change…,
  or straight lines) each curve's own number is given by its name.
- Phase 3's screens, X and Y (Juanjose, 2026-12-09, Q1173–Q1180, as drawn
  in `docs/design/ui/stats-graphs/p3-*.png`): a curve whose end is not
  reached is fitted anyway, with a warning saying how wide the guess is
  and Change… offering the bottom fixed at 0 or the top at 100; Sandhill
  never fixes an end by itself (Q1174). Two curves are compared from the
  experiments: each experiment's IC50s, their ratio with its interval
  and p, paired when an experiment held both (Q1175). Two measures of
  the same people or samples give the line (slope, interval, band) and
  Pearson's r with its interval together, Spearman's in Change… (Q1176).
  A standard curve's line is suggested from the standards: four numbers
  for an S on the tenfold axis, a straight line when they lie on one
  (Q1177). A sample outside the standards is not read off; it is said as
  below or above, never 0 (Q1178). Each standard is read back from the
  curve, with a warning outside 80 to 120% of what it is (75 to 125% at
  the lowest) (Q1179). With several comparisons of curves (three curves
  or more, or every number compared) the table gives each p as tested
  and after Holm's adjustment, and the first sentence the adjusted one,
  as the plan for phase 3 and the methods say; one comparison has
  nothing to adjust, and no word of it. The intervals are each
  comparison's own. A result from before gave the p unadjusted: it says
  that it is out of date and stays until the person has it worked out
  again (Juanjose, 2026-12-27, "Do it").
- A dose curve of four or three numbers that rises is the falling one upside
  down (Juanjose, 2026-12-29: "修，一起做"): its top is the end at the highest
  doses and its bottom the end at the lowest, the sentence says that it rises, a
  guess and its advice name the end that isn't reached, and the slope is
  above 0 either way, for how steep it is. Before, R's nls wrote such a curve
  either way for each experiment: the ends could be swapped, or averaged
  with one another, and an end called a guess that wasn't. The IC50 was right
  all the same, and it stays to the last digit, but for three numbers with
  both ends fixed, where it was wrong. No number of a curve that falls
  changes. A result of values that rise from before says that it is out of
  date (`kept::upside_down`). Five numbers are as they were.
- A good dose curve, decay or rise isn't refused for how R searches (Juanjose,
  2026-12-29). R's nls takes its slopes from small differences,
  which are only rounding where an end comes out near 0, and it starts a curve
  that rises to or from one fixed end upside down. Where it finds none, a second
  try takes the exact slopes, from an upright start (`fit_late` in `stats.R`):
  four and three numbers, a decay and a rise, with ends fixed or free. A
  curve that nls finds is kept to the last digit, but where four numbers
  with one end fixed have one that is clearly closer to the values.
  - Values without a response must not get an IC50 or a half-life by it. The
    curve is taken only where the values settle all its numbers, its middle
    lies inside the doses or times measured above 0, and it describes their
    means clearly better than one value for all (F test, P < 0.01).
  - A step between two doses is still refused: no slope can be told
    from it. Five numbers aren't tried again.
- Values that don't show a response get no IC50 and no half-life (Juanjose,
  2026-12-30: "不给数，写明为什么"). R finds a curve through scatter as well, and
  it had an IC50 all the same: in a made-up table of cells that a drug doesn't
  change, 0.22 nM with a 95% interval of 0.14 to 0.34 (`no_response` in
  `stats.R`):
  - From the lowest dose to the highest, or the first time to the last, the
    curve must change by at least 3 times what the mean at one X scatters by
    chance. That scatter comes from the table itself: how far a value lies from
    its own curve (the residual standard deviation), over the root of how many
    values there are at an X. 3 SD is the line from which a compound counts as
    having an effect in Inglese et al. 2006. Several experiments are
    judged together, by the mean of their curves.
  - A decay must go down as well. One that goes up has no half-life, and that is
    said. A rise's half-life is the same formula upside down, so the same goes
    for it: it must go up. With an end fixed, a curve can get steeper all the
    way: that has no half-life either.
  - It goes for four, three and five numbers, a decay and a rise, and since
    later that day for a saturating curve (next point). A straight line isn't
    judged.
  - The page, the figure, the methods and `parameters.tsv` say why, and
    none of them has the number, its interval or the curve; the figure has the
    dots. It is said that the values can't tell it, never that the drug does
    nothing.
  - Beside other series, one without its number isn't compared, and the others
    are compared as before; with fewer comparisons their p after Holm's
    adjustment can be smaller. Where it is the first, which the others are
    compared with, nothing is compared: never with the next one instead.
  - Where there are as many numbers in the curve as values, nothing tells the
    scatter, and the number is given as before, but not for a decay that goes up.
  - An IC50, a half-life, an interval and a p that are still given are the
    same to the last digit, but for that p after Holm's. A result made before is
    worked out anew when it is opened, and a box over it says that an older
    Sandhill gave a number and to look at any copied again. One that is out of
    date for another reason says so first, and the box comes once it is worked
    out again.
  - What it stops, on public human data: of dose curves that PubChem calls
    inactive 1,709 of 2,631 (four numbers) and 5,683 of 7,299 (three), of the
    clearly active ones 0 of 1,471 and 2 of 1,929. Of genes whose mRNA is still
    there at 90% or more, 385 of 386; at half or less, 1 of 55.
  - What it costs: a real response that is weak and measured once can be
    stopped. Of real curves that end less than 30% down it stops 45 of 257
    and 83 of 477 (CCLE, four and three numbers). In simulated single
    experiments a 25% effect is stopped in 11 to 21 of 100, a 50% effect in 1 to
    4; in three experiments a 25% effect in under 5 of 100. So repeats help most;
    higher doses or later times help where the effect comes late.
  - It doesn't stop all scatter: of simulated tables without any effect that R
    finds a curve for, 2 to 18 of 100 still get a number.
  - Turned down: giving the number with a note beside it, stopping only decays
    that go up, and leaving it as it was.
- The same rule for a saturating curve (Michaelis–Menten, binding): values that
  don't show a rise get no half-maximal X (a Km or a Kd) and no plateau
  (Juanjose, 2026-12-30, with the rule above):
  - This curve is 0 at X = 0 whatever the values are, so its change is counted
    from the lowest X above 0 to the highest: from 0 any level would look like
    a rise. It is said that the curve changes by little more than the values
    lie from it, never that the values do, because values with a background
    left on do change. The warning says to take a background off first.
  - Values that go down have a half-maximal X below 0. That stopped the
    figure, and with it every result of the table, those of the other series
    too, with a line of R's own. Now it is said that they go down and this
    curve goes up, and the others have their numbers.
  - Values that go from 0 down to a plateau, as a quenched probe's can, do have
    a half-maximal X, and it is given as before.
  - A result made before is worked out anew when it is opened, and the box over
    it says so where one was given and now isn't. Dose curves, decays and rises
    don't ask again. The numbers that are still given are the same to the
    last digit, but for p after Holm's adjustment.
  - What it stops, on public human data (SH2 domains and phosphopeptides by
    fluorescence polarization, less the plate's blank; Ronan et al. 2020, who
    say which bind): of 400 runs without binding 141 had a number and 207 none
    but an error; 12 still have one. Of 400 with binding 370 had a number, and
    10 lose it: each was more than 50 times away from the authors' own Kd. No
    public human enzyme kinetics with true repeats were found, so those are
    simulated only.
  - What it costs, simulated in the same tables as dose curves: in single
    experiments a 25% rise loses its number in 32 of 100, where three numbers
    of a dose curve lose it in 23 and four in 8. Fewer had none before, so in
    all 38 have no number, against 37 and 63. A 50% rise loses it in 6; in
    three experiments a 25% rise in 4, and a 50% rise in none.
  - With the blank left on, the half-maximal X was more than 10 times off in all
    400 of those with binding; 382 have none now.
- A half-maximal X beyond the highest X measured is given, and said to be a
  guess (Juanjose, 2026-12-30: "加一句提醒"). The curve isn't halfway to its plateau
  there, so both are read off a part of it that nobody measured:
  - Said where a dose curve's end that isn't reached is said, in the same
    words: in the warning, the sentence and the table of numbers ("a guess").
    Also in the methods, under the figure and in `parameters.tsv`. The warning
    gives the plateau's 95% interval and asks for a higher X.
  - Asked of the number that is given, so of the mean of the experiments. A
    plateau that the person fixed is no guess, and only the half-maximal X is
    said to be one.
  - No number, interval or p changes, and of the figure only the words under it.
    An older result is worked out anew when it is opened, with the rule for one
    experiment that goes up (next point).
  - How often, on the public binding data above: 99 of the 360 runs with a
    number. The authors' own Kd lies beyond the highest X in 66 of them. In the
    other 33 it lies inside, and so does the lower end of Sandhill's 95%
    interval. The interval is 19-fold wide, mostly, against 4 in the others.
  - What it misses: it knows only its own number. Of the 261 without the reminder
    the authors' Kd lies beyond the highest X in 28. In simulated tables with the
    true one there, 61 to 68 of 100 numbers have it; the others came out too low.
    With the true one at half the highest X or less, 2 of 100 have it, all with a
    number more than twice too high.
  - A saturating curve's page speaks of X and its plateau, never of doses, a top or
    an IC50. A rise and a straight line have their own words too.
- One experiment of a decay that goes up leaves no half-life, and is named
  (Juanjose, 2026-12-30: "不给数，写明是哪一次往上走"). A half-life is the mean of
  the experiments' own, on the log scale. One that goes up has none, only how
  fast it rises, and that was a part of the mean without a word: in a made-up
  table with one of three going from 100 to 114, 1.5 h with a 95% interval of 0.35
  to 6.1, where the other two alone have 2.0 h (`no_response` in `stats.R`):
  - An experiment goes up where its own curve ends higher than it starts,
    by however little. The rule above is asked first, so where the mean of the
    experiments hardly changes or goes up itself, that is said. The same upside
    down for a rise.
  - It is asked only where each of several experiments has a curve of its own:
    not of a single experiment, of wells of one experiment, or of one curve
    through every value.
  - The page, the figure, the methods and `parameters.tsv` name the experiment,
    and the series isn't compared, as above. The warning asks to look at
    that experiment. None is left out by itself: that is the person's to decide.
  - Where nls finds no curve for one of the experiments there is no
    half-life either, as before. It was said that the values hardly
    change. Now one that clearly goes up is named: along a straight line it
    changes by 3 times what its values lie from the line, or more.
  - Every other number is the same to the last digit. An older result that gave a
    half-life is worked out anew when it is opened, with the box above.
  - How often, with the start fixed at 100 as Sandhill asks where each experiment
    is a per cent of its own time 0: of 814 human mRNAs with a half-life 13 (12 of 69
    in 293T with two repeats, 0 of 298 and 1 of 447 in K562 with two and three).
    With one experiment made to stay or to rise by 15 to 60%, about half of the
    simulated tables had a half-life. Of two experiments 28 in 100 were more than
    2 times off, of three 18, of four 7 and of six 3; the 95% interval held the
    true one in 95 to 97, and was mostly too wide to use with two or three.
  - What it costs: of 1,255 simulated decays that had a half-life, slow, weak and
    scattered ones too, it stops none; of 5,279 with the start fitted, 6.
    Later times and the mean of more wells at each time make a decay clearer.
    More experiments alone don't: each of them has to go down.
  - Turned down: giving the number with a note, and leaving it as it was. An
    experiment that hardly changes isn't judged by itself: that would stop more
    than half of the real half-lives.
- Experiments of a dose curve, a decay, a rise or a saturating curve that read
  exactly the same get a warning (Juanjose, 2026-12-30). One experiment typed
  as three counted as three: its IC50's 95% interval was as narrow as the
  number itself, 2.3 to 2.3 nM where one experiment gives 1.9 to 2.7. The
  warning names them, says that each counts as an experiment of its own, and
  asks to type the experiment once (`copied` in `stats.R`).
  - Every set of two or more is named, so also two that agree beside a third.
    Every value at every X must be the same, to the last digit. Wells of one
    experiment aren't asked: they are averaged, and a copy changes nothing.
  - It only warns, as for the standards below: no IC50, half-life, interval or p
    changes, none is withheld, and no experiment is left out by itself. It is there
    too where no number is given. An older result has it once it is opened, but for
    one that says it is out of date.
  - Whether they agree by chance is judged as for the standards, by the steps that
    the values are written in: under one in a thousand. A value of 0, 1 or 100
    counts for nothing, because a control is that in every experiment.
  - Of 17,936 pairs of real human experiments (cell killing, SH2 binding, mRNA
    decays), written to 0.01, 0.1, 1, 2, 5 and 10%, 48 agreed in all, in steps of 1%
    or more, and none was warned of. One typed twice is found nearly always when
    written to 0.1%. Written to 1% that is 53% with 4 times and about 90% or more
    with 7 values or more; to 5 or 10% it is seldom or never found. Typed three
    times it is found more often: 90% or more to 1%, 25 to 55% to 5%, and hardly
    ever to 10%.
  - Of 605 simulated tables of real experiments, 145 had two that agreed, and 2
    were warned of: both of experiments that scatter by only 1%.
  - The samples of a standard curve are judged all together, and warned of in the
    same words. Two wells of one sample agree by chance too often: of 2,480
    picked from 62 real ELISA plates, 4.5% as written and 29% to 0.01. Of 81,486
    sets of 1 to 24 samples from them, in two wells or three, none was warned of,
    though 11,335 agreed. Copied into two wells and as written, 8 samples are
    found in 99.9%, 2 in 48% and one alone never.
  - Groups compared, straight lines and survival times: see the next entry.
- Samples typed more than once get a warning in every table where a copy
  counts as a sample (Juanjose, 2026-12-30). Three samples typed twice counted
  as six, and p came out too small without a word. The warning names the group
  and the samples (by row, column or name), says that each counts as a sample,
  and asks to type it once: "a sample measured again is still one sample"
  (`typed_again` in `stats.R`).
  - It only warns. No p, mean, error bar or figure changes and no sample is left
    out: 4,000 tables worked out before and after, 220 of them with their
    figure, differ by nothing but the warning. An older result has it once it is
    opened, but for one that says it is out of date.
  - Where: groups side by side, as rows or from a column of names; matched
    experiments; several measures; two things varied; a straight line; survival
    times. Not where a copy changes nothing: repeats of one sample, the wells of
    one experiment, and rows of a line with the same name and X are averaged
    first. Counts are typed as totals: there is no sample to compare.
  - Whether samples agree by chance is judged as above, under one in a thousand
    for the whole table, by the digits that each value is written in, and by the
    steps left by a change of unit. 0, 1 and 100 tell nothing. Nor do a
    measure's lowest and highest, which may be the reader's limits, unless the
    whole group is there twice, or two more values agree and no other sample has
    the same limit. Measures that go together count only for what each adds.
  - One value of its own that two samples share is common in real samples, so it
    is hardly ever warned of: only a long whole number, such as a light reading
    of 121345. Otherwise groups side by side are asked for whole rows typed
    again, or for a whole group.
  - Of 49,326 tables of real human data (blood tests and blood pressure of
    NHANES, cell killing, binding, mRNA of K562), 8,756 had samples that agreed,
    and 6 were warned of wrongly. Five of those are two or three people measured
    several times (blood pressure, read in steps of 2): 5 of 2,651 such tables,
    about 1 in 530, so more than the one in a thousand aimed at.
  - The same tables with copies put in: a whole table typed twice is found in 80
    to 100% of them. In groups side by side one group typed twice is found in 3%
    with 2 samples, 30% with 3 and 38% with more, and one row in about a third.
    In matched experiments, several measures and two things varied one group is
    found in 93% or more, and one sample or experiment in 45 to 50%. One subject
    or one row of a line is found in about 1%, but for 2 subjects a group (35%).
    Written to two digits a whole table is found in 44 to 97%, to one digit in 2
    to 31%. So no warning doesn't mean no copies.
  - Survival times of real people: 3 of 6,000 tables were warned of wrongly. Whole
    tables typed twice are found in 82 to 100% in days or weeks and in about 10%
    in months; one person typed twice hardly ever.
- A standard curve gives an amount only where it knows it (Juanjose,
  2026-12-29: "读数有多准，20%", "不给浓度，写明为什么", "写出可能的范围").
  How well is worked out from the curve's own numbers and the wells'
  scatter, as a coefficient of variation (the delta method on log10 of the
  concentration), by one piece of code for four numbers and for a straight
  line (`read_error` in `stats.R`):
  - Where no place from the lowest to the highest standard has 20% or
    less (the limit of the drLumi package, Sanz et al. 2017), the standards
    can't tell a low amount from a high one. No sample is read off or told
    to be diluted, and the page, the figure, the table, the methods and the
    file say why; the standards and the curve are still drawn.
  - On a curve that can, a sample that may be more than 20% off keeps its
    amount and has its 95% range beside it, "10.6 (5.9 to 19)", a line on the
    figure and columns of their own in `unknowns.tsv`; an end outside the
    standards is "<3.125". It is never called unreliable.
  - With as many numbers in the curve as standards' wells (four single
    wells) nothing can be checked: the amounts are given as before, and that
    is said, unless the four readings go up and down. Then nothing is read
    off, and the page, the figure, the methods and the file say why
    (Juanjose, 2026-12-29).
  - Nor is anything read off a curve whose four numbers the standards don't
    settle (Juanjose, 2026-12-29). A plate without a signal often makes a step
    between two standards: its place looks known to within 20%, and many
    other curves fit as well. The limit is one part in a million
    (`settled` in `stats.R`); no real plate tried came within a thousand times
    of it. Four single standards of which two or three are at the top make
    such a step too. Together these two rules stop most plates of scatter that
    were given amounts, not all: a few whose readings happen to go one
    way are still read off.
  - Nor is anything read off a straight line whose standards change by little
    more than wells differ by chance (Juanjose, 2026-12-29: stop most
    plates without a signal, as long as good ones hardly suffer). A few
    standards of a plate without a signal can happen to lie close to a line,
    which then looks well known. So the 20% above is asked once more with a
    well scattering by at least 3% of what the standards read, and by at
    least 0.005 where absorbance had its blank taken off (a reading of 0 or
    below) (`hardly_changes` in `stats.R`). It decides only whether anything
    is read off; amounts, ranges and the four-number curve go by the
    scatter seen, as before.
    - No paper gives these two numbers. They are Sandhill's own, from 63
      public BCA and Bradford curves with repeated wells: the wells of one
      standard scatter by 3% (the middle one) to 5% (all together).
    - Of simulated absorbance plates without a signal that were given
      amounts, it stops 95% in single wells, 81% typed twice and 90% in two
      real wells; with the blank taken off 76%, 65% and 52%; fluorescence 60%,
      47% and 40%. Fluorescence with its blank taken off isn't helped:
      nothing in the table says how high the blank was.
    - Of weak plates that do have a signal it refuses 0.05% (absorbance,
      single wells), 0.1% (fluorescence) and 1.1% (blank taken off), and
      of ordinary ones none. No real plate with a full signal was refused,
      in any choice of 4 to 6 of its standards. Of real ones whose signal
      an additive had weakened it refuses 58 of 430 choices in single wells,
      35 of 575 typed twice and 6 of 256 in two real wells: in single wells
      their standards rise by 5 to 23%, and a third of the amounts were
      within 20%.
    - Real plates without a signal are 8 Bradford curves whose signal an
      additive had killed. As read, it stops every choice of their standards
      that was given amounts (7 in single wells, 28 typed twice). With the
      blank taken off it stops few: 2 of 7 and 2 of 28.
    - Turned down: a slope with P < 0.01 (stops half) or P < 0.001
      (refuses a quarter of the weak plates), the highest reading at least
      1.2 times the lowest (stops one in seven with the blank taken off),
      and readings that must all go one way (refuses half of the weak ones).
  - The amounts themselves are worked out as before, but for the weights
    below. A result made before says that it is out of date and which
    amounts to look at again. One that gave amounts where nothing is read off
    now says so for as long as that is so: opened again, it is worked out anew
    by itself, and would otherwise lose them without a word.
  - Standards that go on rising at the highest, so that four numbers find no
    curve, are said to do that, not to hardly change. A straight line that is
    suggested because the standards span under 30-fold isn't said to
    describe them.
- Standards of which one reading was typed more than once get a warning
  (Juanjose, 2026-12-30). Each copy counts as a well, so the plate looks more
  exact than it is: ranges come out too narrow, and four single standards
  typed twice lose the warning that nothing checks their amounts. It asks to
  type each reading once, in the same words for four numbers and a straight
  line (`typed_twice` in `stats.R`).
  - It only warns. No amount, range or p changes and none is withheld: 7,372
    tables worked out before and after differ by nothing but this warning.
    An older result has it once it is worked out again: opening it does that,
    but for one that says it is out of date, which waits for the person.
  - Only where the wells of every standard are exactly the same, however many
    wells there are. One standard whose wells differ, by the last digit even,
    and there is none. The blank isn't asked, nor a standard with a single
    well left, but more than half of the standards must have repeats.
  - Real wells can agree by chance where they are read in coarse steps. So
    the chance that all of them do must be under one in a thousand, with
    wells that scatter by the 3% above and the step that the readings are
    written in. A highest or lowest reading that several standards share is
    the reader's limit, and tells nothing.
  - Of 155 real curves with two wells or more (65 BCA and Bradford, 60 ELISA,
    30 fluorescence), none has all its wells alike as written. Rounded to 0.1,
    11 of 120 do. With the rule none of 1,474 tables made from them (as written
    and rounded, whole and cut to 4 to 6 standards) was warned of, though in 69
    all the wells agreed; of 1,048 simulated ones 2 were, 64 agreeing.
  - Typed twice, every one of them is found as written, and 84% written to
    0.01. Written to 0.1 none is: nothing tells it from real wells. Of
    simulated plates without a signal, about three in four are.
- How much each well weighs in a four-number standard curve goes by the
  highest standard's reading, the mean of its wells (Juanjose, 2026-12-29:
  "自动选"). A straight line and RT-qPCR's standard curves have no weights.
  - Up to 10 it is absorbance: every well weighs the same, as before, and
    no amount changes. Above 10 it is fluorescence or luminescence, which
    scatter more the higher they read: 1/Y², Y being the curve's own reading
    at each standard, as in Prism and as recommended for such assays
    (Azadeh et al. 2018). On the public fluorescence plate that it was tried
    on (30 analytes, drLumi's), 53 of 120 low standards were then read to
    within 20%, against 3.
  - The page, the figure, the methods and `unknowns.tsv` say which, and the
    page also what it was judged by. Absorbance typed in thousandths (2,500
    for 2.5) is taken for fluorescence: the same sentence says so, and
    where to change it.
  - Change… has Automatic, "Every well the same (as before)", 1/Y and 1/Y².
    The second gives exactly the numbers from before.
  - A standard that reads 0 or below, or no curve found that way: every well
    weighs the same, and that is said as a warning.
  - An older result above 10 opens with the amounts it had, and a box over
    it says that every well weighs the same, with "Weight by 1/Y²" and "Keep
    It So". An older script gives what it gave.
  - The 20% rule and the ranges go by the weights as well. They don't find
    every misread sample: of the 38 low standards on that plate still off by
    more than 20%, 6 had no range beside them.
- The blank (X = 0) of a standard curve is compared with every standard
  before anything is said of it (Juanjose, 2026-12-29).
  - What reads no further from the blank than its wells' mean plus 2 SD
    can't be told from it; where the readings fall as the amount goes up it
    is the mean minus 2 SD. That is how the makers of the kits set the
    lowest amount that one detects (R&D Systems, 20 zero wells; Thermo
    Fisher's IL-6 kit, 32). The mean alone would pass a sample with nothing
    in it half the time. Few wells tell the SD only roughly: a limit that
    allows for that (Student's t) would take in good standards on a plate
    with two blank wells, half of those 5 SD above it. One well is taken as
    it reads, and that is said.
  - A blank below every standard (above, where they fall) is said to be so,
    with the readings. Otherwise a warning names the standards that aren't
    told from it and the amount up to which a sample isn't either: the limit
    read back on the curve, or the highest of the lowest standards that it
    takes in, whichever is more. The samples under it are named, and marked
    in the table ("like the blank") and in `unknowns.tsv`; the figure and the
    methods say the amount.
  - A blank past every standard is probably the wrong row (in a competitive
    assay, the wells for non-specific binding): it says to look at that.
  - No amount changes and none is withheld. Without a blank, or where the
    standards tell nothing, none is spoken of. Four numbers and a straight
    line go by the same code (`against_blank` in `stats.R`).
- A standard curve is refused only when there is none to find (Juanjose,
  2026-12-29). R's nls takes its slopes from small differences, which are
  rounding alone where the readings start near 0; a refused curve is tried
  once more with the slopes worked out exactly (`fit_exactly` in `stats.R`).
  Every curve that was found before is found as it was, to the last digit.
  - A curve found so, or by weights, counts only where the standards settle
    all four of its numbers; one found as before is drawn, and nothing is
    read off it (above).
- An empty X is a missing value (Juanjose, 2026-12-27, "Do it"): it is
  counted as one, the page and the result say which rows aren't used for
  want of it, and the layout that was read or picked stays. Rows without
  an X are a standard curve's samples only where the rows with one are
  named as standards (Standard, Std, Blank, Calibrator), or their X's go
  one way in a dilution's or in even steps with the samples all under or
  over them; Change… has the other reading where that is wrong. Two
  groups side by side, the first with fewer values, are groups. An older
  table that was taken for a standard curve is read again when it is
  opened, and its result says that it is out of date.
- Times to an event name everyone who can't be counted, before anything is
  calculated (Juanjose, 2026-12-27, "Do it"): an event but no time, a time
  but no event or no group, a time below 0. Leave Out… goes to them one by
  one. None of these, nor a mistyped cell, makes another column the time
  or Prism's layout another one; an older result that read the wrong
  columns says so and is out of date. A row with neither a time nor an
  event is not counted, and the page and the result say which. A time of 0
  counts, as R's survival counts it, and both say who has one.
- Survival's sentence says of each group how many had the event by when
  (Juanjose, 2026-12-27, "Do it"): "On placebo, 21 of 21 relapsed by 23
  weeks (median 8 weeks); on drug, none of the 4 died by 15 months." The
  time is that of the group's last person seen. "Fewer than half" is said
  only where the curve has no median, and the median never as "half had
  died": with people last seen early, the curve comes to half before half
  of them had the event.
- The Methods, the references and "What it needs" say what did the work
  (Juanjose, 2026-12-27, "Do it"): R's survival package draws the curves and
  fits Cox's model, and the log-rank and the other tests of curves are
  Sandhill's own code, with the papers of the test that was used. "The
  tests use R alone" stands only where that is so: the mixed model names
  nlme, and Dunnett's test mvtnorm where it needed it.
- The words about a figure follow Options… (Juanjose, 2026-12-27, "Do it"):
  the line under it and the Methods name the line, the bar and the box or
  violin as they are drawn. On an axis of doublings or tens the line is
  "the geometric mean", with an SD or SEM "on the log scale".
- In Change… the suggested test's name goes on over lines beside its
  "Suggested", so that no page cuts it (Juanjose, 2026-12-27, "Do it").
- The line under a curve's figure names what its dashed line marks: the
  IC50, the half-life or the half-maximal X. A straight line has none
  (Juanjose, 2026-12-27, "Do it").
- Every layout can be left for another and picked again, with the same
  result (Juanjose, 2026-12-27): what was chosen and answered in a layout
  stays with the table (`MeasureFacts::layouts`), also when Sandhill is
  opened again. Two things varied and Several measures can be picked where
  the table was that or has its shape. What we know's Table offers them,
  also of a table of two things varied (those that it fits or was): beside
  a result there are no cards to pick from. An empty table is laid out again as
  it was, Groups side by side too.
- One X that is no number, mistyped (`1o`) or a name (`Vehicle`), changes
  nothing for the other rows (Juanjose, 2026-12-27, Q1665): the table is
  read by its other X's, that row is not used, and the page and the result
  name it. Two or more make the column names, unless X and Y was picked.
  A first column whose one cell in words could as well be a value of a
  group (no steps, unit or repeats beside it that say X) is a group still,
  and waits for that cell; so are standards known by their steps alone when
  any is mistyped (2027-01-01, below). Groups side by side picked for such a
  table makes each row a group, as for any X and Y.
  A result made before that did not read that column as X is out of date;
  where the cell was left out with a reason, the column stays the group it
  was, with its result, until X and Y is picked: then that row is not used,
  as without the reason.
- A number gone wrong in X makes no table a standard curve by itself
  (Juanjose asked for it, 2027-01-01, W77). With a row without an X too, the
  other X's could look like a dilution by chance (266.5 mistyped, then 186.1,
  114.4, 70.9 and 42.2; or 1, 2, 4, 8 and `1o`), and two measures of the same
  people were read as standards and samples. Now the table is the line it is
  when X and Y is picked, or groups that wait for that cell, and the page
  names the cell.
  - Real standard curves are known as before. Three rows named as standards
    (Standard, Std, Blank, Calibrator) are enough, whatever is mistyped. Where
    only the steps tell, a word for X that is no number gone wrong changes
    nothing: a blank ("Blank", "0 (blank)"), a unit or a sign beside a number
    ("400 pg/mL", ">400"; the number has to fit the steps), and a name or a
    mark (a sample's name, "NC", "n/a", "-") by the samples or past the lowest
    standard. What counts as gone wrong: what starts as a number (a digit, or
    an o, l or I typed for one) and has no more than one other letter in it
    (`1oo`, `4b`, `12..5`), or a single letter. Short names and dilutions are
    names: `P1`, `K562`, `22Rv1`, `786-O`, `1:10`, and whole digits with one
    capital letter after them (`293T`, `1A`; so is `12S`, were it typed for 125).
  - The price: a real curve that only its steps tell, with one standard
    mistyped, is known once that cell is corrected. Until then that standard
    was left out of the curve anyway.
  - A standard curve that was picked in Change… stays one, whatever is typed
    for an X after it. A result made before this stays as it was, with the
    line that names the cell; the cell put right, its table is read as one
    typed today. Groups side by side that are a table's rows stay its rows.
- No name in a figure, nor the p of a bracket, lies over another or runs
  out of it (Juanjose, 2026-12-27, "Do it"). The groups' names under it stand side by side
  where they fit, else on lines, else at an angle; the colours' names over
  it take as many rows as they need. They are smaller than the size asked
  for only where they would take the figure's room, and so are all its
  words where those around the panel would take half of its height (three
  quarters for survival curves, with their rows of numbers under the axis).
  A name is never shortened.
- What R can't work out is said in plain words (Juanjose, 2026-12-27, "Do
  it"): a mixed model that finds no answer, a curve that can't be fitted,
  a test of values without any scatter, a hazard ratio where a group has
  no event (Methods then claims none, and names Cox's model and its paper
  only where the result holds a ratio of it).
  Over the numbers, or in a check where the rest has an answer: what
  happened, that nothing was calculated or put in its place, and what one
  can do, with R's own words under the pointer. Change… opens on what was
  asked. No other test, adjustment or curve takes its place without a
  word: where the first curve can't be fitted, nothing is compared with
  the next one, and Dunnett's test without the Statistics kit says that it
  needs it. Values that leave no scatter have no p-value, where R's models
  gave one made of rounding. In Explore, on a figure page, and in the
  RT-qPCR, Western blot and Immunofluorescence Guides.
- The labels of a figure's dashed lines (each IC50, half-life) never lie
  over one another (Juanjose, 2026-12-27, "Do it"): each stands beside its
  own line at the bottom, to its right, else to its left, else a row
  higher, out of the way of the curves and dots where there is room. R
  works that out as it draws, from the figure's real width and text size,
  so it holds on the screen, in a saved PDF or PNG, in the plot window and
  on a figure page.
- Two things varied, Change…: every way to compare is whole at every
  width down to the middle column's narrowest (Juanjose, 2026-12-27, "Do
  it"). They stand in one track while they fit, else in as few under one
  another as hold them, under the word Compare where the longest has no
  room beside it; a way wider than the page has its words on lines.
- Change… of X and Y offers and says only what R does (Juanjose,
  2026-12-27, "Do it"): a straight line has no "Compare: The IC50s", as R
  compares nothing of it; with "One curve through every value" the reasons
  say one fit, and no test between the curves. RT-qPCR's table names
  Holm's only where it adjusted more than one p-value: one target's
  comparisons, "p, 2 comparisons (Holm’s)", or all those of its targets,
  "p, 3 targets (Holm’s)".
- Where an experiment lacks a group, everything names the test that ran
  (Juanjose, 2026-12-27): the page, Change…, Methods and the saved script
  say the mixed model, also for two groups (then without a test after it,
  as there is one comparison) and after averaged wells. Change… goes by
  what the last result shows of R: the mixed model, or the ANOVA of the
  experiments with every group where R lacks the Statistics kit, or both
  where no result has shown it yet. Of several measures each is named by
  its own test. The numbers are as before.
- New table: the line over the empty grid names the card that is picked
  and says how that card's own grid is filled in (Juanjose, 2026-12-27);
  it was Groups side by side's whatever was picked. Two things varied
  stays on this page too until a number is typed, as its own names in the
  empty grid are none.
- What we know says "Still needed" only of what a result waits for
  (Juanjose, 2026-12-27). A name for the values or for Y is optional and
  says so ("Not named"), and a curve with one value at each X has "No
  repeats".
- Survival's words fit how many people they are said of (Juanjose,
  2026-12-27): "1 person on control was still alive", on the page, in
  Change… and in Methods; where everyone had the event, nothing is said of
  people last seen without it, nor of ticks under the figure. A group
  named by a number alone is said with its column's name, else as "group
  1", after "on" too.
- The line under survival's figure stands over the figure's whole width,
  not under the curves alone, so that the groups' names beside the numbers
  at risk never push it out at the right (Juanjose, 2026-12-27).
- Every number at risk under survival's curves is whole (Juanjose,
  2026-12-28): each column, each group, one digit or four, at every text
  size, on the screen, in a saved picture or PDF and on a figure page. The
  figure gives the room, and no number is shortened, left out or smaller
  than the figure's other words for it: first more space between a group's
  name and its numbers, then the name over its row, then every second
  column a line lower, with its time on the axis. On a figure page, where
  the words have one size, the panel is taller. Before, the curves' frame
  cut the first number and "2500" read "500", at the usual size too.
- Two things varied draws the kind picked in Options…, as the plan's
  table of figures says (Juanjose, 2026-12-27): bars, boxes or violins
  behind the dots, one for each group in each row's cluster; a column
  stands on 0, or on 1 of an axis in steps. The line under the figure and
  Methods say which. Dots stay the first.
- Order and "Leave out those above 0.05" change the figure of two things
  varied as they do the figure of one, as the plan says (Juanjose,
  2026-12-28). By the mean, the order is one for every cluster: the mean
  over the rows, each row counting the same (on a doubling or tenfold axis,
  on its steps). The marks go by the p-value they show, Holm's across the
  rows, and the line under the figure says that only those below 0.05 are
  marked.
- The lines that join one experiment's dots have their switch for two things
  varied too, as the approved drawing of Options… has it under Kind
  (Juanjose, 2026-12-28): "Join each experiment's dots", or "each
  subject's" where the same one is followed down its column; on at first.
  A table of several wells an experiment has it as well, for the lines
  between its experiments' means.
- Two things varied marks its other two comparisons as well (Juanjose,
  2026-12-28); one bracket for each comparison (Q1069) stays the rule inside
  each row.
  - Every place with every other: brackets as long as there are at most six
    places (15 comparisons). With more, the figure has none, and Options…
    says in place of the marks' choices: "28 comparisons are too many to
    mark on the figure. Their p-values are in the table."
  - The columns over every row: the p-value after the colour's name, "R1881,
    p = 0.04", as no bracket could stand over every cluster at once; the
    line under the figure says with what, and that it is over every row.
    Those above 0.05 show until "Leave out those above 0.05" is ticked.
    Where a script compares with more than one column, each p says with
    which.
- Survival's curves may be low (large text, long names, many groups): the
  axis's name and its numbers stay whole and apart (Juanjose, 2026-12-28).
  A name longer than the room beside the curves goes on two lines, down past
  the time axis at most to over "Number at risk", and on three only when two
  would be much smaller; numbers that would touch are left out (0, 50, 100,
  then 0, 100), and every tick stays. A figure with room for them looks as
  before, and a figure page gives each figure the height it needs instead.
- On a figure page, where the words have one size, the p-values over a figure
  stay clear of one another and whole (Juanjose, 2026-12-28): they are drawn
  for the room that a panel has on the finished page, and a row is taller
  where they need it. No height helps a panel narrower than a p-value (several
  measures in a narrow column): the page's notes name it and say what does,
  the whole width, fewer columns or stars. Several measures in one row there
  leave their dots about as much height as a panel is wide, between five and
  ten lines of text (Juanjose, 2026-12-29): over the whole width six measures
  with every pair of four groups are 79 mm high, not 68.
- Names have the room they have there too (Juanjose, 2026-12-28): a measure's
  name wider than its panel goes on more lines, and the names of groups that
  would lie over one another at an angle stand upright, in a row tall enough
  for the dots. A word that is wider than its panel, and groups closer than
  a line of text, no height helps: the same note names them.
- In one figure of several measures every word is whole, at any width that it is
  saved at, on the screen and in every format (Juanjose, 2026-12-28), as on a
  figure page: a measure's name wider than its panel goes on more lines, and is
  smaller only where one of its words is wider (at least 5 points, and more
  in a PNG or TIFF of under 111 dpi, where R leaves smaller letters out);
  p-values move in from the panel's edge before the width makes them smaller
  than that; groups' names stand upright where they would lie over one another
  at an angle; the axis's name and the title go on more lines. Where that is not
  enough, all the figure's words are smaller, and the line under Size says so. A
  figure whose words are all whole with room to spare stays as it was.
- P-values keep their 5 points in a low figure too, of one measure, several or
  two things varied (Juanjose, 2026-12-29). Where many brackets would make them
  smaller, the figure's other words are smaller first, down to 5 points for the
  line under it. Where that isn't enough, Size in Options… says how small they
  are: "The figure is too low for its p-values: they are drawn at 4.2 points."
- Several measures stand in two rows of panels only where one row would cut a
  p-value or a name, or have its groups' names lie over one another (Juanjose,
  2026-12-29: picked over always two rows from five measures on, and over
  never). The figure then grows by itself, to the height that its words and dots
  need, in whole millimetres and at most a journal's page (247 mm): six
  measures at 89 mm go from 102 to about 140 mm. A figure that fits in one row
  stays as it was, to the byte. The rule counts words, not measures: three or
  four in a narrow figure do the same. A height typed in Save, or in the script,
  is kept: two rows where they fit in it and leave the dots three lines of
  text, else one row, which says what is cut. So does a figure that two rows
  don't help either. Under Size in Options…, and after Save: "One row would be
  too narrow for its p-values: its measures are in two rows, and it is 140 mm
  tall." On a figure page a figure does this in the place it has there, its row
  of the page grows with it, and the notes say so. Under a panel with no panel
  below it, the groups' names stand upright where they would lean into the
  one beside it.
- The buttons under a figure, Add to Page and Options…, are there whatever its
  name is, as is the status in the title row of an Options… dialog, the Guides'
  too: a name that names many measures gives way to them, on one line that ends
  in "…", with the whole of it in its tooltip (Juanjose, 2026-12-29).
- A figure of one measure does the same with its title and the names of its
  axes (Juanjose, 2026-12-29), whatever its kind: Groups side by side, Two
  factors, X and Y, Counts and Survival, and an Immunofluorescence comparison,
  which is the same figure. One that runs out of the figure goes on up to three
  lines, then gets smaller, with the other words where they would leave the
  panel too little height. A short unit, as (ng/ml), is not broken. A figure
  whose words were all inside it stays as it was, to the byte. On a figure page
  a name stays inside its own figure, clear of the panels' letters; a survival
  figure's row is taller where the name beside its curves needs it.
- A figure with Chinese, Japanese or Korean letters is drawn in a font of the
  computer that has them (Juanjose, 2026-12-29), on the screen, in every saved
  format and on a figure page, where one such panel gives the whole page that
  font: on a Mac Arial Unicode MS, which a PDF carries in itself, so it reads
  the same on another computer. A figure with none of them stays as it was, to
  the byte. No font file and no R package is added. Their words are measured in
  that font, also where R borrows the letters by itself (R with Pango: Linux's
  and conda's); a line may end after any of their letters, but none begins with a
  closing mark or ends with an opening one. Where the computer has no such
  font (a device with Linux), the boxes are not drawn in silence: under the
  figure stands "Each empty box is a letter that R finds no font for on this
  computer.", under Size in Options… and in a figure page's notes which letters
  they are. The Guides' figures made in R take the font at the same place, and
  their step's sentence says it. So do Read quality's figures (Bulk RNA-seq and
  ATAC-seq), whose legends name the groups: there the sentence stands in the
  picture's last line, and the page's notes name the letters. So do all of the
  Immunofluorescence comparison's figures, whose page names the letters among
  its warnings. So do the figures that Python draws, each letter from the first
  of the computer's fonts that has it: the Python Guide's, whose step's
  sentence names the letters without a font; the blot for a figure and the
  uncropped blots, with the sentence on the picture; and the names on the
  Immunofluorescence pictures for a paper, with the letters among the Report
  step's warnings. A cell map's figure finds the font in its own code, in R
  and in Python.
- What no size makes fit is said, never cut in silence (Juanjose, 2026-12-28):
  under the figure, in every saved format, "This figure is too narrow for its
  measures' names, which are cut." (or its p-values, or its groups' names,
  which lie over one another), or "This figure is too small for its title,
  which is cut.", and under Size in Options… where the figure on
  the screen is. An English name without a space, _ or / is never broken.
  A measure's name a hair wider than its panel is not cut: it stands whole
  over the panel's edge, clear of its neighbour's, and nothing is said of it
  (Juanjose, 2026-12-29).
- An axis's end typed in Options… keeps the brackets and their p-values clear
  of one another (Juanjose, 2026-12-28): their steps are measured on the axis
  as it is shown, not on the values alone. A high "To" leaves them the size
  they have without it; a lower one has them closer, their words smaller, as
  long as the words can be read (5 points). Below that the axis cuts them, as
  it cuts dots.
- The figure is drawn with the ends that are typed, and what they cut off is
  said (Juanjose, 2026-12-28), in one wording for both ends, under From and
  To: "3 p-values and 1 dot are above 230: the figure cuts them off." It counts
  p-values that are not whole, dots, and the ends of bars, and writes the end
  as it was typed. A figure page says it in its notes, for each panel.
  Bars are the one exception: see the next rule.
- Columns always start at 0 (Juanjose, 2026-12-28): a "From" above 0, or a
  "To" below 0 over columns that hang down, would cut their foot and show
  heights in a false proportion, so it is not used, and a line under From and
  To says so as it is typed: "Columns start at 0: 40 is not used." Doubling
  and Tenfold have no 0: there the ends are used as typed, and the line under
  the figure says "The columns do not start at 0: this axis has none."
- What an axis's end cuts off a figure is also said under the figure itself
  (Juanjose, 2026-12-28), only when something is cut: "2 p-values, 2 dots and
  the end of 1 bar lie above 150, where the axis ends." It is there on the
  screen and in every saved format, counted at the size that is saved, also
  with the line about the dots switched off. On a figure page it goes into the
  figure's legend, and Methods says it too.
- Doubling and Tenfold have no place for 0 or less (Juanjose, 2026-12-28).
  Every p-value that the table gives stays on the figure. A value of 0 or
  less, and the mean, bar, column, box or violin of a group that holds one,
  are left out, never worked out from the others, and counted under the
  figure, in Methods and under Scale: "This axis has no place for 0 or less:
  1 value, 1 line and 1 bar are not drawn." A median and its quartiles stand
  wherever they are above 0 themselves. An end of 0 or less typed for such an
  axis is not used, and the line under From and To says so.
- Such an axis is numbered as far as its values go, with at most one number
  over the highest (Juanjose, 2026-12-28), not up along the p-values, where
  it read tens of millions. A "To" typed in Options… is numbered up to there.
- Where a Size would leave the figure too little room, all its words are
  smaller, and a line under Size says so, only then (Juanjose, 2026-12-28):
  "28 points would leave the figure too little room: its words are drawn at
  18.6."
- Both lines are about the figure as it is drawn: they go while another number
  is typed, until Preview.
- The switch that joins each experiment's dots shows only where the figure
  draws those lines (Juanjose, 2026-12-28): not for the one-way ANOVA without
  the experiments, which takes each value for itself.
- The words under a figure never go to the next line inside "p = 0.05",
  "n = 5", "95% interval" or "10 nM" (Juanjose, 2026-12-28): a number stays
  with its sign and its unit, on the screen and in every format. The words are
  the same, and no line is longer than before. The same holds for the
  sentences of a result on its page and in Options…: "p < 0.0001",
  "F(2, 8) = 54.6" and "95% interval" stay on one line there.
- A number reads the same in the tables of a result as in its sentence, on
  its figure and in Methods (Juanjose, 2026-12-28): R writes those, Sandhill
  the tables, both from the 15 digits that R hands over and both rounding
  as R does, so 4.425 is 4.42 in each. Where a drawing gives a table more
  digits than its sentence (a hazard ratio to three, a slope to three), it
  keeps them.
- A table copied whole and pasted into the empty grid of Two things varied
  is named by its own headings (Juanjose, 2026-12-27), whatever cell is
  picked: the groups in its first row, over each repeat or once over a
  merged cell, the repeats in its second where it has them, else Exp 1,
  Exp 2…, and the rows in its first column. Headings that are only the
  repeats' names keep the grid's Group A and Group B, and rows without
  names keep those typed. A first row of numbers names the groups where
  each is written over every one of its repeats ("Dose, 0, 0, 10, 10"),
  over the repeats' names, or under an empty corner; beside a name with
  blanks after each ("Dose, 0, blank, 10, blank") it could as well be
  values and is read as them. A table without headings goes where it
  always did.

### RT-qPCR standard curves (Juanjose, 2026-12-29, Q1671–Q1673)

Use a standard curve automatically only for a negative slope, efficiency
90–110% inclusive and R² at least 0.99. Flag a span under five logs and
a missing or outlying 95% efficiency interval without rejecting the curve
on those grounds alone. For a failed curve wait for a sourced manual
value, explicit 100% or new standards. No measurement still defaults to
100% with the existing warning. Apply the same checks to agent requests.
Keep the choice and cautions with results, figures, methods and scripts.
Preserve old results and keep the affected targets and original values
visible until the user resolves them and reruns the comparison.
