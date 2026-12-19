# Files pane change notices

Plan for Juanjose's 2026-12-18 request to replace the Files pane's once-a-second folder check with system change notices.

**Not built.** The idle baseline below showed the once-a-second check already costs almost nothing (0.10% of one core for the app, 0.05% for the daemon), so Juanjose chose to keep it (Q1519, 2026-12-18). The plan and the measurement are kept as a record.

- Keep the existing listings and tree state. Send the project root and currently expanded, listed folders to the daemon over the project's existing connection. Keep a non-recursive watch for each of those folders until it leaves that set or the connection closes.
- Use notify with FSEvents on macOS and inotify on Linux. Check the actual dependency versions for both targets and generate the existing licence notices. On macOS, filter the stream to the watched directory and its immediate entries.
- Coalesce notices by folder after a short quiet interval. Send invalidated directories over the connection and reload their listings in the app. Install a new watch before reconciling the directory listing, handle lost events by reconciling the affected directories, and keep the existing protection against stale listing replies.
- Use a 30-second check only for folders whose watches cannot be maintained. Detect mounted network file systems and watch registration failures at the daemon. If the daemon predates the watch request, use the existing file calls. While the Files tab is hidden, hold changes and reload them when the tab shows.
- Check create, rename, delete, watch removal, fallback, and a 1,000-file burst in isolated tests. Measure the same 60-second idle window on local `main` and the changed code on This Mac and on the lab server. Record total requests and Files requests separately so the device monitor's traffic is visible.

## Licence check

The existing cargo-about notice generator accepted notify 8.2.2 (CC0-1.0) and its macOS and Linux dependency trees. The generated notice includes notify-types, inotify, inotify-sys and the macOS FSEvents bindings. The [notify documentation](https://docs.rs/notify/8.2.2/notify/) describes the watch backends and the limitations on network file systems.

## Idle baseline

The baseline is local `main` at `84c90ed2`, using release executables and an isolated project with counts, notes and results expanded. CPU is measured as a percentage of one core. The connection bridge counts request names without writing to the project.

| Project | Sample | App CPU | Daemon CPU | Files requests | Other requests |
| --- | ---: | ---: | ---: | ---: | ---: |
| This Mac | 60 s | 0.10% | 0.05% | 60 | 12 |
| Lab server | 60 s | — | 0.03% | 56 | 12 |

All Files requests in these samples were `StatFiles`; all other requests were `ListSessions`. The server sample used Sandhill's check aid to open the project, so the table records only the server daemon's CPU for that sample.
