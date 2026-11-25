# Switch checklist: devices.md

Every screen and action named in `docs/decisions/devices.md`, ticked in
Sandhill Next (`app-next/`) before the switch, and the plan's other
"Before the switch" checks that belong to no decisions file. Checked on
2026-11-25 by Agent K1 against `main` with nsh 0.7.0, the second round on nsh 0.7.1. Marks and the ways of
checking (live, code, test, daemon) are as in [window.md](window.md).

**Count** (after the second round of fixes): 12 ✅, 4 ⚠️, 1 ❌, 4 ⏸ (and 2 more ⏸ checks with real keys at the end).

## The daemon

- ✅ **The app reaches the daemon only through `sandhilld attach --start`;
  it never opens notebooks or kernels itself.** code (`daemon.rs:97` through
  `sandhill_link::connect`; no other way in), live (the test app's
  `attach --start --confirm-exit` processes).
- ✅ **Sandhill writes no login item; the app starts the daemon when it
  connects** (2026-11-20). live (the test daemon was started by the link),
  daemon.
- ✅ **Every kernel output is journaled; clients replay.** live: after Keep
  Running and Quit and a new start, the project reattached to its running R
  kernel and its variables (picture `light`), daemon.

## Quitting and closing

- ⚠️ **Quitting keeps background work by default; Stop All stops kernels,
  terminals, jobs and agents, then the daemons; edits saved first; a failure
  keeps the app open; no force without a separate confirmation**
  (2026-11-08). live: Keep Running and Quit quit the app and left the
  daemon and R kernel running ✅. code: saving first, Stop All and failures
  ✅ (`quit.rs:204-303`); Sandhill Next doesn't first check devices it
  holds but has lost ("Checking connected devices…" in today's). Stop All
  was not pressed (it would act on the connected daemon).
- ✅ **The quit card: 380 wide, the crane and "Quit Sandhill?" on one row,
  one sentence naming the devices, Keep Running and Quit (default), Stop All
  and Quit, Cancel; a failure shows a red line, Show details and Force Stop
  and Quit** (2026-11-13). live (picture `quitv`) and code (`quit.rs:316-439`)
  ✅. Space didn't answer Keep as in today's app; it does now (fixed in
  `94e6191`).
- ✅ **Disconnect and Reconnect keep processes; closing a project alone
  returns to Welcome.** live (closing the last project brought Welcome
  back), code (`welcome/devices.rs:110,344`).
- ❌ **Closing a file whose kernel or AI conversations still run shows "Close
  x?" with a box to shut the kernel down and one per conversation, all
  unticked; unsaved edits fold in** (2026-11-15). code: there is no such card;
  `close_file` asks only about unsaved edits (`workbench.rs:664`). Today's
  app: `app/src/shell/close_file.rs:183-360`. Needs a port (about half a
  day), and Sandhill Next holds one file per project (see `window.md`).
- ⚠️ **Files with nothing running ask only about unsaved edits, as before.**
  code, test (`headless.rs`): ✅ asks; the card reads "Save changes to x?"
  with Cancel, Don't Save, Save in a row, where today's says "Running code
  keeps running either way." with Save, Don't save, Cancel.

## Device management

- ✅ **Resources and Storage lists resources, affected projects, storage
  paths and sizes and per-device results; the current device by default;
  cleanup keeps history and `.sandhill`.** live (picture `wel-resources`),
  code (a port of `resource_manager.rs`). Sandhill Next doesn't list its
  media-preview cache. Offline devices weren't checked (no server).
- ✅ **What Sandhill Installed: the record with ticks, none ticked, removing
  only items still as Sandhill left them** (2026-11-19, 2026-11-20). live
  (picture `wel-footprint`: "No installs recorded", What Sandhill
  Installed), code (`welcome/ready/mod.rs:1995-2200`), daemon. Nothing was
  removed.
- ⚠️ **One folder, `~/.sandhill`; old folders moved there once; said on
  Resources and Storage if not; no login item** (2026-11-20). code: Sandhill
  Next never moves the old folders (its notes are always empty,
  `settings.rs:563`); it relies on today's app having moved them. Harmless
  while both apps exist; matters after the switch only for someone who
  never ran today's app with this layout.
- ⚠️ **On This Computer: Sandhill's folder part by part, the system's
  places, agent entries, old places, installs, agents; Uninstall Sandhill
  with ticks, a review, the finisher; servers uninstalled from are
  remembered** (2026-11-20). live (picture `wel-footprint`), code
  (`welcome/footprint.rs`, a port). Uninstalling from Sandhill Next puts only
  Sandhill Next.app in the Trash, not Sandhill.app (`footprint.rs:502`);
  right after the switch it is the only app, so this fixes itself.
  Uninstall itself was not pressed.
  ⏸ Juanjose (only on a spare account or Mac): On This Computer → Review… →
  Uninstall, and check that the projects stay and the folder goes.
- ⏸ **Files for servers: Connect downloads a server's Linux builds into
  `~/.sandhill/cache/servers/<release>`, with the size on the connecting
  line, checked against the checksum** (2026-11-21). daemon and link, shared.
  Sandhill Next's bundle carries none (`make-app.sh:5`), so every server
  connects by download, and it never tidies older versions' downloads
  (today's app does). Juanjose: connect to an ssh server from Sandhill
  Next.app; the connecting line names the download and its size, and
  Connect finishes.

## Folder trust

- ✅ **The first open of a folder asks once; trust kept by the daemon and
  covering the folders inside; Restricted Mode shows files, saved outputs
  and previews only, enforced by the daemon** (2026-11-12). live (picture
  `trust`: Restricted chip, panes saying "Restricted Mode: trust this folder
  to…"), test (`headless.rs`). Sandhill Next asks again on each open of a
  folder left restricted; today's app doesn't ask again after a reconnect.
- ✅ **The trust card: the project's icon and "Trust x?", the device and the
  folder it is in, one sentence, Trust Folder (default, Enter) and Open in
  Restricted Mode (Escape, or a click outside)** (2026-11-16). live (picture
  `trust`) ✅ in layout. It always said "This Mac" and showed the plain
  project icon; it now names the device and shows the project's chosen
  icon (fixed in `daaa98c`; live, picture `trust2`, "Desk" after a rename).
  Enter, Escape and the click outside: ⏸ below.
- ✅ **An Explore a Table session starts in Sandhill's own storage; "Keep the
  plots and steps from <table>?" with Keep, Don't Keep, Cancel; a kept
  folder is trusted alone** (2026-11-19). code (`quick/view/mod.rs:386-470`,
  a port), daemon.
- ✅ **A Start an Analysis folder is trusted alone; `data/` holds links, not
  copies; a moved original is named with Locate…** (2026-11-21,
  2026-11-22). code (`quick/guided/links.rs`), daemon, test (`guided.rs`,
  `geo.rs`).

## The plan's other checks before the switch

- ✅ **A full guided analysis from a GSE number to the report.** Ran end to
  end with real R on 2026-11-25 (GSE159851, in
  `~/Library/Caches/sandhill-next-test/projects`), test (`geo.rs`).
- ⏸ **An ssh server.** Juanjose: Welcome → Connect to Server… with a server you
  use, open a project there, run a cell, close the project, quit with Keep
  Running and Quit, start again and reopen it: the kernel is still there.
- ⏸ **The zipped `Sandhill.app` opening on a clean Mac account with macOS
  14.** Needs the switch's build and a macOS 14 account.
- ⏸ **The first release's notes say it needs macOS 14 or later.** Written at
  the switch (`docs/releases/<tag>.md`).

## For Juanjose to check (real keys and clicks)

- ⏸ **The trust card's keys**: open a folder Sandhill hasn't seen; press
  Enter: trusted. Open another; press Escape: Restricted. Open a third; click
  outside the card: Restricted.
- ⏸ **The quit card's keys**: ⌘Q; Enter answers Keep Running and Quit;
  ⌘Q again and Escape answers Cancel.
