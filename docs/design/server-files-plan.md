# Download server files when first needed

Juanjose, 2026-11-21. Status: approved by Juanjose (2026-11-21), with both
suggestions: keep the full download, and download as part of Connect
without a separate question.

Juanjose, 2026-11-25: ARM Linux server builds are dropped for now, so the packaging and download list cover x86-64 Linux only.

## Why

The Mac download is 143 MB (331 MB once unpacked). More than half of it is
files that only Linux servers use, each in two copies (Intel and ARM):

| File (for Linux servers) | Packed size, both copies |
|---|---|
| sandhilld, Sandhill's background program | 23 MB |
| ty, the Python checker | 27 MB |
| ruff, the Python linter and formatter | 18 MB |
| Ark, the R kernel | 13 MB |
| **Total** | **about 83 MB** |

Many users never connect a server, and those who do usually use one kind.
Leaving these files out makes the download about 60 MB, and the app about
170 MB on disk.

## What the user sees

Nothing changes until the first time they connect a Linux server of a kind
this Mac has no files for. Then the connecting line says, for example,
"Downloading Sandhill's files for Linux (Intel), 35 MB…", followed by
the usual "Installing sandhilld on lab-server…". The next server of the
same kind connects with no download.

Only what that server needs is downloaded: sandhilld, ty and ruff for its
kind, and Ark only if the server has R. Nothing is downloaded when the
server already has the right files (another Mac may have put them there):
the app knows each file's checksum without having the file.

## Where the files come from

- Each released version of Sandhill gets the Linux files attached to its
  GitHub release page (`github.com/vascbio/sandhill/releases`), packed
  with gzip.
- The app carries a small list (a few KB) of those files: name, size and
  SHA-256 checksum. A download that doesn't match its checksum is thrown
  away and never reaches a server, so a broken or altered download can't
  be installed. The app is signed, so the list can't be changed either.
- An app only downloads the files of its own version.
- Downloads go through the system's proxy, as Sandhill's other downloads
  do (`crates/daemon/src/quick/sources.rs`).

## Where they are kept

`~/.sandhill/cache/servers/<version>/`, inside Sandhill's one folder:

- What Sandhill Has Put on This Computer shows it as "Files for servers",
  with its size.
- Uninstall removes it with the rest of `~/.sandhill`.
- When a newer Sandhill starts, it deletes the files of older versions.
- A file is written under a temporary name and renamed only after its
  checksum matches, so a cancelled or broken download leaves nothing half
  written.

## When the download fails

The connection stops with a plain message: "Sandhill couldn't download its
files for Linux (Intel) from github.com: <reason>. Reconnect to try again,
or use the full download of Sandhill, which has these files inside: <the
release page>." There are two ways on from there:

- **Reconnect**, the button a failed connection already has, tries again.
- **The full download**, on the release page the message names, works
  with no internet at all (next section).

A server that already has the right sandhilld still connects. If only ty,
ruff or Ark can't be downloaded, the server works without them, as it does
today when one of them fails to install.

## Two downloads on the release page

- **Sandhill-<version>-macos-arm64.dmg**, about 60 MB: the new small one,
  for most people.
- **Sandhill-<version>-macos-arm64-full.dmg**, 143 MB: everything inside,
  as today. This one is for labs whose Macs can't reach GitHub, or that
  work offline.

The app always looks inside itself first, so the full one never downloads.
Test builds from `main` and local builds stay full, because there is no
release page to download from.

## What doesn't change

- The Mac's own ty and ruff stay inside the app: Python checking on the
  Mac needs them at once.
- The Linux desktop package doesn't carry server files today and is not
  changed.
- How files are installed on a server (the checksums, the ownership
  records, `~/.sandhill/bin`) stays as it is.

## Risk

Sandhill follows the system's proxy only when it is set as an address. It
does not follow a proxy set by an automatic configuration file (PAC), which
Juanjose's Mac uses. On such a Mac, the download goes straight to GitHub. From
China that can be slow or fail. Then the full download is the way around
it. Making Sandhill follow PAC proxies would help every download, not just
this one, and is a separate piece of work.

## Steps

1. **Release workflow** (`.github/workflows/mac-app.yml`):
   - for a version tag, pack the Linux files and attach them to the release;
   - write the list into the app, then make the small and the full disk
     image;
   - `main` builds stay as they are.
2. **Finding files** (`crates/link/src/ssh.rs`, `local.rs`):
   - a server's build is found in the app first;
   - otherwise in the download folder;
   - otherwise it comes from the list, and is downloaded only when it must
     be installed.
   - The checksum comparison with what the server has uses the list.
3. **Download** (`crates/link`):
   - fetch the file through the proxy;
   - unpack it and check its checksum;
   - write it under a temporary name, then rename it;
   - report progress on the connecting line;
   - give the plain failure message above.
4. **Folder and cleanup:**
   - `cache/servers` appears on What Sandhill Has Put on This Computer;
   - older versions' files are deleted when the app starts.
5. **Release notes and README:** they say which download to pick.
6. **Decision** written into `docs/decisions/devices.md` with its date.

## Checks

- **Tests in `crates/link`, against a small local web server:**
  - a missing file is downloaded, checked and installed;
  - a file with the wrong checksum is refused and nothing is left behind;
  - a server that already has the right file causes no download.
- **The workflow is tried on a test tag before a real release:** the
  release page should get the Linux files and both disk images.
- **No Mac app build** unless Juanjose asks for one.

## Questions for Juanjose

1. Keep the full download beside the small one? Suggested: yes, for
   offline labs and Macs that can't reach GitHub.
2. Download as part of Connect without a separate question? Suggested:
   yes. Connecting is already the request, the line says what is
   downloaded and how big, and it shows up in What Sandhill Has Put on
   This Computer. Asking "Download 35 MB?" first would add a step to
   every new kind of server.
