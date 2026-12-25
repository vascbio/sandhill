# Building Sandhill for Mac

Sandhill is drawn with the Mac's own views through nsh. It runs on Apple
silicon with macOS 14 (Sonoma) or later. The Linux desktop app is on hold.
Sandhill connects to x86-64 Linux servers over ssh.

## Run from the source

Use Rust 1.97 or later and Zig 0.17 on PATH. You can also give Zig's full
path in `ZIG`. The app has its own Cargo workspace and lockfile.

```sh
cargo build --locked -p sandhill-daemon
cd app
GHOSTTY_VT_FROM_SOURCE=1 cargo run -- /path/to/project
```

The folder is optional. With no folder the app opens Welcome. The
development app uses `target/debug/sandhilld` built at the repository root,
unless `SANDHILL_DAEMON` points elsewhere. To bundle server tools for
development without using a signed app, run this from the repository root:

```sh
sh app/build-server-daemons.sh app/target/debug/daemons
```

## Make Sandhill.app

Install `cargo-zigbuild`, `cargo-about` 0.9, `jq`, `curl` and `unzip`.
Run these commands from the repository root:

```sh
rustup target add x86_64-unknown-linux-musl
export RUSTFLAGS="--remap-path-prefix=$HOME=~"
MACOSX_DEPLOYMENT_TARGET=14.0 GHOSTTY_VT_FROM_SOURCE=1 cargo build --locked --release -p sandhill-daemon
(cd app && MACOSX_DEPLOYMENT_TARGET=14.0 GHOSTTY_VT_FROM_SOURCE=1 cargo build --locked --release)
sh app/bundle-mac.sh
```

The script puts the ad-hoc signed bundle in
`app/target/release/Sandhill.app`, beside the `sandhill` program. It includes
sandhilld for this Mac, the icon catalog and fallback icon, and the
programs and notices for servers. It replaces an existing bundle at that
path. `RUSTFLAGS` keeps this Mac's home folder out of the programs, whose
panic messages name the source files they were built from; the script
refuses a program built without it.

GitHub builds of `main` and local builds include all server tools. A release
also has a small download that fetches the x86-64 Linux tools on first use.
The full download includes those tools. Both include ty and Ruff for Apple
silicon. See [the device decisions](../docs/decisions/devices.md) for how
Sandhill checks downloaded files.

## Checks

Run `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
`../tools/test.sh` inside `app/`. The app tests include simulated screen actions
and use a separate background program. Build the debug sandhilld at the
repository root first. Set `SANDHILL_TEST_PYTHON` to the absolute path
of a dedicated test interpreter, or put a test virtual environment at
`tests/.venv` from the repository root. Both suites use that interpreter
for Python and look for `ipykernel` there when they need a live kernel.
Install any optional test packages, such as pandas and matplotlib, in
that test environment. A test that lacks what it needs is skipped, and
the run ends with how many were skipped, which and why. The test daemons only offer test Python kernels, test fixtures
and system R kernels. Python bytecode writes are disabled. The optional
Python Guide checks that need OmicVerse use `SANDHILL_TEST_OMICVERSE_ENV`
to select a dedicated `sandhill-omicverse` test environment.

From a worktree, point both test suites at the main checkout's test Python
before running them.

```sh
export SANDHILL_TEST_PYTHON="$(git worktree list --porcelain | sed -n '1s/^worktree //p')/tests/.venv/bin/python"
```

To drive a packaged app with the check helper, launch its executable
directly with `SANDHILL_CHECKS` set to the folder with the helper's
`commands` file. Give the run a test home, state folder and daemon socket.
See [the helper's commands](src/checks.rs).
