# One device at a time in the title bar

Juanjose, 2026-11-23. Status: approved by Juanjose (2026-11-23) with every
recommended answer: Tux for Linux and a drawn Mac, not Apple's logo; the
menu lists only devices with open projects, plus Open on Another Device….

## Why

Juanjose, 2026-11-23: put the project capsules next to the device capsule; give
the device its operating system's logo (today the device capsule and every
project capsule show the same laptop or server picture, in two sizes); let
the device capsule switch devices, local or remote, and show only that
device's projects.

## Today

- Title bar, left to right: traffic lights, the device capsule of the
  active project (laptop or server picture, name, connection dot), then
  every open project's capsule, centred in the free space, each with the
  same laptop or server picture, then the buttons at the right.
- The device capsule's menu is about the connection: state, Reconnect or
  Disconnect, CPU and memory, the daemon's log, Resources and Storage.
- Sandhill doesn't yet know a remote device's operating system.

## What changes

**Title bar, left to right:** traffic lights, the device capsule, then the
project capsules of that device only, starting right after it (no longer
centred), then the buttons at the right as today.

**The device capsule** shows the operating system's logo, the device's
name and its connection dot. The project capsules lose the device picture:
each shows the icon chosen for the project (Welcome → Change Icon…), else
a folder.

**Its menu** starts with the devices, the current one ticked:

- the devices with open projects, each with how many ("This Mac · 2
  projects", "lab-server · 1 project");
- Open on Another Device…, which opens Welcome's Devices page;
- then the connection part as today (state, Reconnect, CPU and memory,
  log, Resources and Storage) for the current device.

Choosing a device shows its project capsules and brings back the project
used last there. Opening a project from Welcome switches to its device.
Projects on the other devices keep running; their kernels, agents and
unsaved files are untouched. When a project on a hidden device needs
attention (an agent waiting, a problem), the device menu marks that device
with a dot, as the AI button does today.

**Where the operating system comes from:** each daemon reports its system
when the app connects (macOS, or Linux with its name from
`/etc/os-release`, such as Ubuntu 24.04), shown in the device menu and
the tooltip.

## Questions for Juanjose

1. The logos:
   - **Recommended:** Tux, Linux's penguin, for Linux (free to use, with
     credit to its artist, Larry Ewing, in the notices), and for a Mac a
     drawn Mac (a small laptop or iMac outline), not Apple's apple. Apple's
     trademark rules don't let other companies' apps show the Apple logo.
   - Or Apple's apple for a Mac anyway, accepting that risk.
   - Or also the distribution's own logo (Ubuntu, Rocky...) when known.
     Each is a trademark with its own rules, so each needs checking.
2. Choosing a device that has no open projects:
   - **Recommended:** only devices with open projects are listed; Open on
     Another Device… goes to Welcome's Devices page to open one.
   - Or every known device is listed; choosing one without open projects
     opens Welcome on its projects.

## How it is built

- `crates/proto` and the daemon: the system name in `PingReply`, the
  answer the app gets when it connects.
- `app/src/shell/app_window.rs`: a current device per main window,
  `render_project_tabs` keeping only its projects, switching on a project
  open or a device choice.
- `app/src/view/top_bar.rs`: the order (capsules after the device capsule,
  not centred).
- `app/src/connection.rs`: the logo, the device list at the top of the
  menu.
- `docs/design/ui/icons/catalog.json` and `vendor/`: the logos through
  `build.py`; the licence notice for Tux in `notices/`.
- Docs: `docs/decisions/window.md` (title bar), `docs/decisions/look.md`
  (icons).

## Checks

App fmt, clippy and tests; then on Juanjose's screen with a local and a remote
project open: the title bar shows one device's projects, switching shows
the other's, opening a project from Welcome switches devices, and a
waiting agent on the hidden device marks it in the menu.
