//! Servers, reached with the system `ssh`.
//!
//! Connecting takes up to four ssh sessions. The first runs a short script
//! that reports the server's OS and CPU, the `PATH` its login shell sets up,
//! whether R is on it, and the sandhilld and Ark it has. If sandhilld is
//! missing or another build than the app's, the next copies the app's build
//! to `~/.sandhill/bin/sandhilld`; if the server has R, the same goes for Ark,
//! the R kernel, at [`ARK_PATH`]. Bundled ty and Ruff language servers are
//! installed in Sandhill's private bin directory as well. Builds the app
//! leaves out are downloaded first, before anything on the server changes.
//! The last runs `sandhilld attach --start --confirm-exit`, whose stdin and
//! stdout carry the protocol for as long as the connection lasts. The
//! required flag rejects older bridges that cannot confirm actual daemon
//! process exit.
//!
//! Remote scripts run in `sh` regardless of the login shell. The probe is
//! sent on stdin. Installation keeps stdin for the binary transfer, so the
//! script crosses the login shell as a single-line argument.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use sandhill_proto::{
    ARK_PATH, BIN_PATH, DAEMON_PATH, INSTALL_PATH, OLD_DAEMON_LAYOUT, OLD_DAEMON_PATH, RUFF_PATH,
    SANDHILL_DIR, STATE_PATH, TY_PATH,
};

use crate::downloads::{self, Download, List};
use crate::{Connection, Error, Helper, Missing, Options, Why};

/// Checking a server includes starting its login shell once.
const PROBE_TIMEOUT: Duration = Duration::from_secs(45);
/// A build is about 10 MB; this allows for a slow link.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);
/// ssh, then serializing startup/recovery and confirming the old daemon's exit.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(60);

/// An ssh destination as you would type it after `ssh`: a `Host` from
/// `~/.ssh/config`, a host name, or `user@host`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Destination(String);

impl Destination {
    pub fn parse(host: &str) -> Result<Destination, Error> {
        // No spaces, quotes or leading dash: it must not read as an option.
        let ok = !host.is_empty()
            && host.len() <= 255
            && !host.starts_with('-')
            && host.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '.' | '_' | '-' | '@' | '[' | ']' | ':' | '%')
            });
        if ok {
            Ok(Destination(host.to_string()))
        } else {
            Err(Error::BadHost(host.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Destination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub(crate) async fn connect(
    destination: &Destination,
    options: &Options,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<Connection, Error> {
    let server = probe(destination, options).await?;
    if server.os == "Linux" && matches!(server.arch.as_str(), "aarch64" | "arm64") {
        return Err(Error::Failed(
            "ARM Linux servers aren't supported in this build of Sandhill.".into(),
        ));
    }
    if server.daemon_unreadable {
        return Err(Error::Failed(
            "Cannot read sandhilld. Check its file permissions and try again.".into(),
        ));
    }
    let builds = Builds::new(options);
    let mut daemon = builds.find(&server, "sandhilld")?;
    let has_daemon = matches!(
        (&daemon, &server.installed),
        (Some(build), Some(installed)) if server.current && installed.sha256 == build.sha256
    );
    let mut ark = if server.r {
        builds
            .find(&server, "ark")?
            .filter(|ark| server.ark.as_ref() != Some(&ark.sha256))
    } else {
        None
    };
    let mut ty = builds
        .find(&server, "ty")?
        .filter(|ty| server.ty.as_ref() != Some(&ty.sha256));
    let mut ruff = builds
        .find(&server, "ruff")?
        .filter(|ruff| server.ruff.as_ref() != Some(&ruff.sha256));
    // Download what the app leaves out before changing the server.
    let mut failed = match &builds.list {
        Some((list, _)) => {
            let mut needed = Vec::new();
            if !has_daemon && let Some(build) = daemon.as_mut() {
                needed.push(("sandhilld", build));
            }
            for (name, build) in [("ark", &mut ark), ("ty", &mut ty), ("ruff", &mut ruff)] {
                if let Some(build) = build.as_mut() {
                    needed.push((name, build));
                }
            }
            let platform = downloads::platform(&server.os, &server.arch);
            downloads::fetch(needed, &platform, list, options, progress).await
        }
        None => Vec::new(),
    };
    let daemon_failed = failed
        .iter()
        .position(|(name, _)| *name == "sandhilld")
        .map(|at| failed.remove(at).1.error);
    let program = match (&daemon, &server.installed) {
        _ if has_daemon => DAEMON_PATH,
        (Some(build), _) if build.download.is_some() => {
            return Err(daemon_failed.unwrap_or_else(|| {
                Error::Failed(format!("cannot download sandhilld for {destination}"))
            }));
        }
        (Some(build), _) => {
            progress(&format!("Installing sandhilld on {destination}…"));
            install(destination, options, build, DAEMON_PATH, progress).await?;
            DAEMON_PATH
        }
        (None, Some(_)) if server.current => DAEMON_PATH,
        (None, Some(installed)) => &installed.path,
        (None, None) => {
            return Err(Error::NoBuild {
                host: destination.to_string(),
                platform: format!("{} {}", server.os, server.arch),
            });
        }
    };
    let mut command = ssh(destination, options);
    command.arg(attach_command(program, server.path.as_deref())?);
    let mut connection = crate::attach(command, "ssh", ANSWER_TIMEOUT).await?;
    // A helper that couldn't come from a checked download is left out, and
    // named: the server works without it until a later Connect brings it.
    let mut missing: Vec<Missing> = failed
        .into_iter()
        .map(|(name, failed)| {
            tracing::warn!("{destination} works without {name}: {}", failed.error);
            Missing {
                helper: helper(name),
                why: if failed.damaged {
                    Why::Damaged
                } else {
                    Why::NotDownloaded
                },
            }
        })
        .collect();
    if program == DAEMON_PATH && server.legacy {
        remove_old_daemon(destination, options, progress).await;
    }
    // Attach first so startup can move any earlier helper installs before
    // we write into their new folders.
    if let Some(ark) = &ark
        && ark.download.is_none()
    {
        progress(&format!("Installing the R kernel on {destination}…"));
        // A server without Ark still works, just without that R kernel.
        if let Err(err) = install(destination, options, ark, ARK_PATH, progress).await {
            tracing::warn!("cannot install Ark on {destination}: {err}");
            missing.push(Missing {
                helper: Helper::Ark,
                why: Why::NotInstalled,
            });
        }
    }
    for (name, target, build) in [("ty", TY_PATH, &ty), ("ruff", RUFF_PATH, &ruff)] {
        if let Some(build) = build
            && build.download.is_none()
        {
            progress(&format!("Installing {name} on {destination}…"));
            if let Err(err) = install(destination, options, build, target, progress).await {
                tracing::warn!("cannot install {name} on {destination}: {err}");
                missing.push(Missing {
                    helper: helper(name),
                    why: Why::NotInstalled,
                });
            }
        }
    }
    missing.sort_by_key(|missing| missing.helper);
    connection.missing = missing;
    Ok(connection)
}

/// The helper a download or install of `name` is for.
fn helper(name: &str) -> Helper {
    match name {
        "ark" => Helper::Ark,
        "ty" => Helper::Ty,
        _ => Helper::Ruff,
    }
}

/// `ssh` for running one command on `destination`, without prompts: the
/// app has no terminal to ask in. A server seen for the first time is
/// added to `known_hosts`; one whose key changed is refused, as ssh does.
fn ssh(destination: &Destination, options: &Options) -> Command {
    let mut command = Command::new(options.ssh.as_deref().unwrap_or(Path::new("ssh")));
    command.arg("-T");
    for option in [
        "BatchMode=yes",
        "StrictHostKeyChecking=accept-new",
        "ConnectTimeout=15",
        // Notice a dead link (a laptop that slept) within a minute.
        "ServerAliveInterval=15",
        "ServerAliveCountMax=4",
    ] {
        command.arg("-o").arg(option);
    }
    command.arg("--").arg(destination.as_str());
    command.stdin(Stdio::null()).kill_on_drop(true);
    command
}

/// What the probe learned about a server.
#[derive(Debug, Default, PartialEq)]
struct Server {
    /// `uname -s` and `uname -m`.
    os: String,
    arch: String,
    /// The `PATH` an interactive login shell sets up (where conda, R and
    /// the user's tools are), which the daemon passes on to kernels.
    path: Option<String>,
    current: bool,
    legacy: bool,
    installed: Option<Installed>,
    daemon_unreadable: bool,
    /// Whether R is on that `PATH`.
    r: bool,
    /// The sha256 of the Ark the app installed, if there is one.
    ark: Option<String>,
    ty: Option<String>,
    ruff: Option<String>,
}

#[derive(Debug, PartialEq)]
struct Installed {
    path: String,
    sha256: String,
}

fn legacy_dir(current: &str) -> &'static str {
    OLD_DAEMON_LAYOUT
        .iter()
        .find_map(|(old, new)| (*new == current).then_some(*old))
        .expect("known Sandhill directory")
}

// Marker names match the daemon's finisher. The home hash isolates two
// independent installations under a single account, and the process start
// time ensures a reused PID cannot keep a crashed uninstall on hold.
const WAIT_FOR_UNINSTALL: &str = r#"
wait_for_uninstall() {
  home=$(cd -P -- "$HOME" && pwd -P) || return 1
  hash=$(printf '%s' "$home" | sha256sum 2>/dev/null) ||
    hash=$(printf '%s' "$home" | shasum -a 256) || return 1
  uid=$(id -u) || return 1
  deadline=$(($(date +%s) + 30))
  while :; do
    active=no
    for marker in "/tmp/sandhill-uninstall-$uid-${hash%% *}-"*; do
      [ -f "$marker" ] && [ ! -L "$marker" ] && [ -O "$marker" ] || continue
      pid=${marker##*-}
      case "$pid" in ''|*[!0-9]*) continue;; esac
      [ "$pid" -gt 0 ] || continue
      expected=$(cat "$marker") || continue
      current=$(LC_ALL=C /bin/ps -o lstart= -p "$pid" 2>/dev/null) || current=
      status=$(/bin/ps -o stat= -p "$pid" 2>/dev/null) || status=
      case "$status" in ''|*Z*) current=;; esac
      if [ -n "$current" ] && [ "$expected" = "$current" ]; then
        active=yes
      else
        rm -f -- "$marker"
      fi
    done
    [ "$active" = yes ] || return 0
    if [ "$(date +%s)" -ge "$deadline" ]; then
      echo 'Sandhill is still being removed from this computer. Try again in a moment.' >&2
      return 1
    fi
    sleep 0.1
  done
}
wait_for_uninstall || exit 1
"#;

/// Prints `key=value` lines. The login shell prints a fresh line before
/// the environment marker in case its profiles printed onto that line.
/// `timeout` guards against profiles that wait for input or start tmux.
const PROBE: &str = r#"
echo "os=$(uname -s)"
echo "arch=$(uname -m)"
t=
command -v timeout >/dev/null 2>&1 && t="timeout 10"
p=$($t "${SHELL:-/bin/sh}" -ilc "echo; echo $mark; env" </dev/null 2>/dev/null | sed -n "/^$mark\$/,\$ s/^PATH=//p" | head -n 1)
[ -n "$p" ] && echo "path=$p"
[ ! -e "$legacy" ] && [ ! -L "$legacy" ] || echo "legacy=yes"
if [ -f "$d" ] && [ -x "$d" ] && [ ! -L "$d" ]; then
  echo "current=yes"
else
  d=$(PATH="${p:-$PATH}"; command -v sandhilld 2>/dev/null)
fi
if [ -n "$d" ] && [ -x "$d" ]; then
  if [ -r "$d" ]; then
    h=$(sha256sum "$d" 2>/dev/null || shasum -a 256 "$d" 2>/dev/null)
    echo "installed=${h%% *} $d"
  else
    echo "daemon_unreadable=yes"
  fi
fi
(PATH="${p:-$PATH}"; command -v R >/dev/null 2>&1) && echo "r=yes"
a="$bin/ark"
[ -x "$a" ] || a="$old_bin/ark"
if [ -x "$a" ]; then
  h=$(sha256sum "$a" 2>/dev/null || shasum -a 256 "$a" 2>/dev/null)
  echo "ark=${h%% *}"
fi
for tool in ty ruff; do
  a="$bin/$tool"
  [ -x "$a" ] || a="$old_bin/$tool"
  if [ -x "$a" ]; then
    h=$(sha256sum "$a" 2>/dev/null || shasum -a 256 "$a" 2>/dev/null)
    echo "$tool=${h%% *}"
  fi
done
"#;

async fn probe(destination: &Destination, options: &Options) -> Result<Server, Error> {
    // Isolate this reply from banners and diagnostics printed by the shell.
    static NEXT_PROBE: AtomicU64 = AtomicU64::new(0);
    let request = NEXT_PROBE.fetch_add(1, Ordering::Relaxed);
    let marker = format!("__SANDHILL_PROBE_{}_{request}__", std::process::id());
    let mut command = ssh(destination, options);
    command
        .args(["sh", "-s"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|err| Error::Failed(format!("cannot run ssh: {err}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        // If ssh fails early, the write fails too; its exit says why.
        let script = probe_script(&marker);
        let _ = stdin.write_all(script.as_bytes()).await;
    }
    let output = tokio::time::timeout(PROBE_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| {
            Error::Failed(format!(
                "{destination} did not answer within {PROBE_TIMEOUT:?}"
            ))
        })?
        .map_err(|err| Error::Failed(format!("ssh failed: {err}")))?;
    if !output.status.success() {
        return Err(failure(&output.stderr, "ssh", output.status));
    }
    parse_probe(&String::from_utf8_lossy(&output.stdout), &marker).ok_or_else(|| {
        Error::Failed(format!(
            "Could not read the system information from {destination}."
        ))
    })
}

fn probe_script(marker: &str) -> String {
    let old_bin = legacy_dir(BIN_PATH);
    format!(
        "{WAIT_FOR_UNINSTALL}\nd=\"$HOME/{DAEMON_PATH}\"\nlegacy=\"$HOME/{OLD_DAEMON_PATH}\"\nbin=\"$HOME/{BIN_PATH}\"\nold_bin=\"$HOME/{old_bin}\"\nmark={marker}_ENV\nprintf '\\n%s\\n' '{marker}'\n{PROBE}\nprintf '%s\\n' '{marker}'\n"
    )
}

fn parse_probe(text: &str, marker: &str) -> Option<Server> {
    let mut lines = text.lines().skip_while(|line| *line != marker);
    lines.next()?;
    let mut server = Server::default();
    for line in lines {
        if line == marker {
            return (!server.os.is_empty() && !server.arch.is_empty()).then_some(server);
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "os" => server.os = value.trim().to_string(),
            "arch" => server.arch = value.trim().to_string(),
            "path" => server.path = Some(value.to_string()).filter(|p| !p.is_empty()),
            "r" => server.r = value.trim() == "yes",
            "ark" => server.ark = Some(value.trim().to_string()).filter(|h| h.len() == 64),
            "ty" => server.ty = Some(value.trim().to_string()).filter(|h| h.len() == 64),
            "ruff" => server.ruff = Some(value.trim().to_string()).filter(|h| h.len() == 64),
            "current" => server.current = value == "yes",
            "legacy" => server.legacy = value == "yes",
            "daemon_unreadable" => server.daemon_unreadable = value == "yes",
            "installed" => {
                server.installed = value.split_once(' ').and_then(|(sha256, path)| {
                    (sha256.len() == 64).then(|| Installed {
                        path: path.to_string(),
                        sha256: sha256.to_string(),
                    })
                })
            }
            _ => {}
        }
    }
    None
}

/// Rust target triples that run on a server, best first.
pub(crate) fn triples(os: &str, arch: &str) -> &'static [&'static str] {
    match (os, arch) {
        ("Linux", "x86_64") => &["x86_64-unknown-linux-musl", "x86_64-unknown-linux-gnu"],
        ("Darwin", "arm64" | "aarch64") => &["aarch64-apple-darwin"],
        _ => &[],
    }
}

pub(crate) struct Build {
    pub(crate) path: PathBuf,
    pub(crate) sha256: String,
    /// Set while the file is still to be downloaded to `path`.
    pub(crate) download: Option<Download>,
}

/// The app's builds for servers: inside it, else listed for download.
struct Builds<'a> {
    dir: Option<&'a Path>,
    /// The list of builds the app leaves out, and where they download to.
    list: Option<(List, &'a Path)>,
}

impl<'a> Builds<'a> {
    fn new(options: &'a Options) -> Self {
        let dir = options.builds.as_deref();
        let list = dir
            .zip(options.downloads.as_deref())
            .and_then(|(dir, downloads)| Some((List::read(dir)?, downloads)));
        Builds { dir, list }
    }

    /// `program`'s build for `server`.
    fn find(&self, server: &Server, program: &str) -> Result<Option<Build>, Error> {
        let Some(dir) = self.dir else {
            return Ok(None);
        };
        if let Some(build) = find_platform_build(dir, &server.os, &server.arch, program)? {
            return Ok(Some(build));
        }
        Ok(self
            .list
            .as_ref()
            .and_then(|(list, downloads)| list.find(downloads, &server.os, &server.arch, program)))
    }
}

/// The build of `program` inside the app.
pub(crate) fn find_platform_build(
    dir: &Path,
    os: &str,
    arch: &str,
    program: &str,
) -> Result<Option<Build>, Error> {
    let Some(path) = triples(os, arch)
        .iter()
        .map(|triple| dir.join(format!("{program}-{triple}")))
        .find(|path| path.is_file())
    else {
        return Ok(None);
    };
    let sha256 = sha256_file(&path)
        .map_err(|err| Error::Failed(format!("cannot read {}: {err}", path.display())))?;
    Ok(Some(Build {
        path,
        sha256,
        download: None,
    }))
}

pub(crate) fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(sandhill_proto::hex(&hasher.finalize()))
}

/// Preserves pre-manifest binaries before replacing them; recorded installs
/// must still match their owned checksum. A matching probed binary is reused
/// without adopting it. Only newly installed bytes receive ownership records.
async fn install(
    destination: &Destination,
    options: &Options,
    build: &Build,
    target: &str,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<(), Error> {
    let script = install_script(target, &build.sha256)?;
    let mut command = ssh(destination, options);
    command.arg(remote_script(&script));
    install_command(command, build, target, &destination.to_string(), progress).await
}

/// Local and SSH installs share the same ownership checks and transfer script.
pub(crate) async fn install_command(
    mut command: Command,
    build: &Build,
    target: &str,
    location: &str,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<(), Error> {
    let name = target.rsplit('/').next().unwrap_or(target);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|err| Error::Failed(format!("cannot run installer on {location}: {err}")))?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let copy = async move {
        let mut file = tokio::fs::File::open(&build.path).await?;
        tokio::io::copy(&mut file, &mut stdin).await?;
        stdin.shutdown().await
    };
    let (copied, output) = tokio::time::timeout(INSTALL_TIMEOUT, async {
        let copied = copy.await;
        (copied, child.wait_with_output().await)
    })
    .await
    .map_err(|_| Error::Failed(format!("copying {name} to {location} took too long")))?;
    let output = output.map_err(|err| Error::Failed(format!("installer failed: {err}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    for path in stdout
        .lines()
        .filter_map(|line| line.strip_prefix("backup="))
    {
        progress(&format!(
            "Preserved previous {name} on {location} at {path}"
        ));
    }
    if !output.status.success() {
        let failed = failure(&output.stderr, "installer", output.status);
        return Err(Error::Failed(format!(
            "cannot install {name} on {location}: {failed}"
        )));
    }
    if let Err(err) = copied {
        return Err(Error::Failed(format!(
            "cannot copy {name} to {location}: {err}"
        )));
    }
    if !installed(&stdout, &build.sha256) {
        return Err(Error::Failed(format!(
            "the copy of {name} on {location} does not match this app's"
        )));
    }
    Ok(())
}

/// Whether the installer's answer says it installed `sha256`: the script
/// prints the checksum last. A server's startup files can print before the
/// script does, even text without a line break, so the last line is read,
/// and only its end.
fn installed(stdout: &str, sha256: &str) -> bool {
    stdout
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim_end().ends_with(sha256))
}

/// Manifest paths and fields are shared with the daemon's lifecycle module.
/// Keep paths HOME-relative: a home directory need not be valid JSON text.
fn install_manifest(component: &str, target: &str, sha256: &str) -> String {
    format!(
        "{{\"version\":1,\"component\":\"{component}\",\"path\":\"{target}\",\"sha256\":\"{sha256}\"}}"
    )
}

/// The component an install script may put at `target`, if `target` is
/// one of its four paths and `sha256` is 64 lowercase hex digits: all the
/// script holds unquoted besides its own text. On its own so that Kani's
/// proof of that rule (`rules`) leaves out the writing of the script.
fn install_component(target: &str, sha256: &str) -> Result<&'static str, Error> {
    let component = match target {
        DAEMON_PATH => "sandhilld",
        ARK_PATH => "ark",
        TY_PATH => "ty",
        RUFF_PATH => "ruff",
        _ => return Err(Error::Failed("unsupported component install path".into())),
    };
    if sha256.len() != 64
        || !sha256
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return Err(Error::Failed("invalid component checksum".into()));
    }
    Ok(component)
}

pub(crate) fn install_script(target: &str, sha256: &str) -> Result<String, Error> {
    let component = install_component(target, sha256)?;
    let (dir, name) = target.rsplit_once('/').expect("allowlisted path");
    let manifest = install_manifest(component, target, sha256);
    let old_bin = legacy_dir(BIN_PATH);
    let old_install = legacy_dir(INSTALL_PATH);
    Ok(format!(
        r#"set -eu
umask 077
cd "$HOME"
{WAIT_FOR_UNINSTALL}
for p in {SANDHILL_DIR} {dir} {INSTALL_PATH}; do
  [ ! -L "$p" ] || {{ echo "refusing a linked install folder: $p" >&2; exit 1; }}
done
# While a move is postponed, leave any earlier helper with its manifest.
# Creating a replacement now would block its later move.
if [ "{component}" != sandhilld ] && [ ! -f {INSTALL_PATH}/sandhilld.json ] && \
   {{ [ -e {old_bin} ] || [ -L {old_bin} ] || [ -e {old_install} ] || [ -L {old_install} ]; }}; then
  echo "Sandhill will install {component} after its older files have moved." >&2
  exit 1
fi
if [ "{component}" != sandhilld ] && \
   {{ [ -e {old_bin}/{name} ] || [ -L {old_bin}/{name} ] || \
      [ -e {old_install}/{component}.json ] || [ -L {old_install}/{component}.json ]; }}; then
  echo "The older {component} is still in use or has not moved yet. Sandhill left it in place." >&2
  exit 1
fi
mkdir -p {dir} {INSTALL_PATH}
record={INSTALL_PATH}/{component}.json
[ ! -L "$record" ] || {{ echo "refusing symlinked ownership record" >&2; exit 1; }}
[ ! -e "$record" ] || [ -f "$record" ] || {{ echo "refusing non-regular ownership record" >&2; exit 1; }}
lock={INSTALL_PATH}/.{component}.lock
mkdir "$lock" || {{ echo "another component install is in progress" >&2; exit 1; }}
trap 'rmdir "$lock"' EXIT
stage={dir}/.{name}.install.$$
mkdir "$stage" || {{ echo "refusing component staging collision" >&2; exit 1; }}
new="$stage/{name}.new"
next="$lock/record.new"
legacy="$stage/legacy"
trap 'rm -f "$new" "$next" "$legacy"; rmdir "$stage"; rmdir "$lock"' EXIT
trap 'exit 1' HUP INT TERM
hash() {{ h=$(sha256sum "$1" 2>/dev/null || shasum -a 256 "$1"); printf '%s' "${{h%% *}}"; }}
old=
backup=
if [ -e {target} ] || [ -L {target} ]; then
  [ -f {target} ] && [ ! -L {target} ] || {{ echo "refusing non-regular component target" >&2; exit 1; }}
  old=$(hash {target})
  if [ -e "$record" ]; then
    expected=$(printf '{{"version":1,"component":"{component}","path":"{target}","sha256":"%s"}}' "$old")
    [ "$(cat "$record")" = "$expected" ] || {{ echo "refusing to replace a modified {component}; ownership record does not match" >&2; exit 1; }}
  else
    backup={target}.legacy-sha256-"$old"
  fi
else
  [ ! -e "$record" ] || {{ echo "refusing ownership record without component target" >&2; exit 1; }}
fi
(set -C; cat > "$new")
chmod 755 "$new"
[ "$(hash "$new")" = "{sha256}" ] || {{ echo "component transfer checksum mismatch" >&2; exit 1; }}
(set -C; printf '%s\n' '{manifest}' > "$next")
if [ -n "$backup" ]; then
  if [ ! -e "$backup" ] && [ ! -L "$backup" ]; then
    (set -C; cat {target} > "$legacy")
    [ "$(hash "$legacy")" = "$old" ] || {{ echo "legacy component changed during backup" >&2; exit 1; }}
    ln "$legacy" "$backup" || {{ echo "refusing legacy backup collision: $backup" >&2; exit 1; }}
  fi
  [ -f "$backup" ] && [ ! -L "$backup" ] || {{ echo "refusing non-regular legacy backup: $backup" >&2; exit 1; }}
  [ "$(hash "$backup")" = "$old" ] || {{ echo "refusing legacy backup checksum mismatch: $backup" >&2; exit 1; }}
  printf 'backup=%s/%s\n' "$HOME" "$backup"
fi
# Recheck the target after receiving the payload and preserving any legacy bytes.
if [ -n "$old" ]; then
  [ -f {target} ] && [ ! -L {target} ] && [ "$(hash {target})" = "$old" ] || {{ echo "component changed during install" >&2; exit 1; }}
else
  [ ! -e {target} ] && [ ! -L {target} ] || {{ echo "component appeared during install" >&2; exit 1; }}
fi
[ ! -L "$record" ] && {{ [ ! -e "$record" ] || [ -f "$record" ]; }} || {{ echo "ownership record changed during install" >&2; exit 1; }}
if [ -n "$old" ] && [ -z "$backup" ]; then
  [ -f "$record" ] && [ "$(cat "$record")" = "$expected" ] || {{ echo "ownership record changed during install" >&2; exit 1; }}
else
  [ ! -e "$record" ] || {{ echo "ownership record appeared during install" >&2; exit 1; }}
fi
mv -f "$new" {target}
mv -f "$next" "$record"
printf '%s\n' '{sha256}'
"#
    ))
}

async fn remove_old_daemon(
    destination: &Destination,
    options: &Options,
    progress: &(dyn Fn(&str) + Send + Sync),
) {
    let mut command = ssh(destination, options);
    command.arg(remote_script(&remove_old_daemon_script()));
    let output = tokio::time::timeout(PROBE_TIMEOUT, command.output()).await;
    match output {
        Ok(Ok(output)) if output.status.success() => {}
        Ok(Ok(output)) => progress(&format!(
            "The older sandhilld on {destination} was left in place: {}",
            failure(
                &output.stderr,
                "checking the older sandhilld",
                output.status
            )
        )),
        _ => progress(&format!(
            "Could not check the older sandhilld on {destination}."
        )),
    }
}

fn remove_old_daemon_script() -> String {
    let old_install = legacy_dir(INSTALL_PATH);
    let old_state = legacy_dir(STATE_PATH);
    let old_share = Path::new(old_install).parent().unwrap();
    let share = old_share.parent().unwrap();
    let bin = Path::new(OLD_DAEMON_PATH).parent().unwrap();
    let local = bin.parent().unwrap();
    let (old_share, share, bin, local) = (
        old_share.display(),
        share.display(),
        bin.display(),
        local.display(),
    );
    format!(
        r#"set -eu
cd "$HOME"
old={OLD_DAEMON_PATH}
[ -e "$old" ] || [ -L "$old" ] || exit 0
refuse() {{ echo "$1" >&2; exit 1; }}
hash() {{ h=$(sha256sum "$1" 2>/dev/null || shasum -a 256 "$1" 2>/dev/null) || return; printf '%s' "${{h%% *}}"; }}
[ ! -e {old_state} ] && [ ! -L {old_state} ] || refuse "The older state folder is still in use"
for p in {local} {bin} {share} {old_share} {old_install} {SANDHILL_DIR} {INSTALL_PATH}; do
  [ ! -L "$p" ] || refuse "An install folder is a link"
done
lock={INSTALL_PATH}/.sandhilld.lock
mkdir "$lock" || refuse "Another install is in progress"
trap 'rmdir "$lock"' EXIT
[ ! -e {old_install}/.sandhilld.lock ] && [ ! -L {old_install}/.sandhilld.lock ] || refuse "Another install is in progress"
[ -f "$old" ] && [ ! -L "$old" ] || refuse "The old path is not a regular file"
checksum=$(hash "$old")
expected=$(printf '{{"version":1,"component":"sandhilld","path":"{OLD_DAEMON_PATH}","sha256":"%s"}}' "$checksum")
record=
for p in {old_install}/sandhilld.json {INSTALL_PATH}/sandhilld.json; do
  if [ -f "$p" ] && [ ! -L "$p" ] && [ "$(cat "$p")" = "$expected" ]; then record="$p"; break; fi
done
[ -n "$record" ] || refuse "No ownership record matches the old file"
[ -f "$old" ] && [ ! -L "$old" ] && [ "$(hash "$old")" = "$checksum" ] && \
  [ -f "$record" ] && [ ! -L "$record" ] && [ "$(cat "$record")" = "$expected" ] || \
  refuse "The old file or its ownership record changed while being checked"
rm "$old"
rm "$record"
for p in {old_install} {old_share} {share} {bin} {local}; do
  rmdir "$p" 2>/dev/null || :
done
"#
    )
}

/// Run a Sandhill script with stdin available for the install payload. C
/// shells reject literal newlines in quotes and expand `!` even in single
/// quotes. Escape those, quotes and backslashes for `sh`'s `printf %b`.
fn remote_script(script: &str) -> String {
    let encoded = script
        .replace('\\', r"\0134")
        .replace('\n', r"\0012")
        .replace('\'', r"\0047")
        .replace('!', r"\0041");
    format!(r#"sh -c 'eval "$(printf %b "$1")"' sh '{encoded}'"#)
}

/// The command that attaches to the server's daemon, starting it with the
/// login shell's `PATH` when there is one that can be quoted safely.
fn attach_command(program: &str, path: Option<&str>) -> Result<String, Error> {
    let mut script = String::new();
    if let Some(path) = path.filter(|p| quotable(p)) {
        script.push_str(&format!("export PATH='{path}'; "));
    }
    if program == DAEMON_PATH {
        // The inner shell expands its own home, even if it has spaces or
        // characters unsuitable for embedding in the outer command.
        script.push_str(&format!(
            "exec ~/{DAEMON_PATH} attach --start --confirm-exit"
        ));
    } else if Path::new(program).is_absolute() && quotable(program) {
        script.push_str(&format!("exec '{program}' attach --start --confirm-exit"));
    } else {
        return Err(Error::Failed(
            "The server reported an unusable path to sandhilld".into(),
        ));
    }
    Ok(format!("sh -c \"{script}\""))
}

/// Whether `text` can sit in single quotes inside the double-quoted
/// `sh -c "..."` without any shell along the way changing it.
fn quotable(text: &str) -> bool {
    !text.is_empty()
        && !text
            .chars()
            .any(|c| matches!(c, '\'' | '"' | '$' | '`' | '\\' | '!') || c.is_control())
}

/// The reason a command failed: the last line it printed to stderr.
fn failure(stderr: &[u8], program: &str, status: std::process::ExitStatus) -> Error {
    let text = String::from_utf8_lossy(stderr);
    match text.lines().rev().find(|line| crate::worth_reporting(line)) {
        Some(line) => Error::Failed(line.trim().to_string()),
        None => Error::Failed(format!("{program} failed ({status})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const MARKER: &str = "__SANDHILL_PROBE_1_0__";
    const ARM_REPORT: &str = "os=Linux\narch=aarch64\n";

    fn reply(report: &str) -> String {
        format!("\n{MARKER}\n{report}{MARKER}\n")
    }

    proptest! {
        #[test]
        fn startup_and_exit_output_do_not_change_the_probe(
            before in any::<String>(),
            after in prop_oneof![any::<String>(), Just("os=Darwin\n".to_owned())],
        ) {
            let reply = reply(ARM_REPORT);
            prop_assert_eq!(
                parse_probe(&format!("{before}{reply}{after}"), MARKER),
                parse_probe(&reply, MARKER)
            );
        }
    }

    /// What a server's startup files can print before a script's own
    /// output: greetings, module messages, a title escape without a line
    /// break.
    fn startup_output() -> impl Strategy<Value = String> {
        prop::collection::vec(
            prop_oneof![
                Just("Welcome to the TP53 cluster\n".to_string()),
                Just("\u{1b}]0;lab\u{7}".to_string()),
                Just("Loading module R/4.4\n".to_string()),
                Just(format!("{}\n", "a".repeat(64))),
                "[ -~]{0,20}\n?",
            ],
            0..3,
        )
        .prop_map(|parts| parts.concat())
    }

    proptest! {
        /// The installer's answer starts with the script's own output
        /// (`installed`; `docs/design/property-tests-plan.md`, section
        /// 3.5): whatever a server's startup files print before it, the
        /// checksum the script prints last is found, after a line naming a
        /// preserved copy or not; and another checksum is never taken for
        /// it.
        #[test]
        fn the_installers_answer_is_read_past_startup_output(
            startup in startup_output(),
            backup in any::<bool>(),
            sha256 in "[0-9a-f]{64}",
            other in "[0-9a-f]{64}",
        ) {
            let mut stdout = startup;
            if backup {
                stdout.push_str(&format!("backup=/home/lab/.sandhill/bin/ark.legacy-sha256-{other}\n"));
            }
            let answer = format!("{stdout}{sha256}\n");
            prop_assert!(installed(&answer, &sha256), "{answer:?}");
            if other != sha256 {
                let wrong = format!("{stdout}{other}\n");
                prop_assert!(!installed(&wrong, &sha256), "{wrong:?}");
            }
        }
    }

    #[test]
    fn a_greeting_before_the_installers_answer_is_skipped() {
        // The input proptest shrank to, with a fixed checksum.
        let sha256 = "a0".repeat(32);
        let answer = format!("Welcome to the TP53 cluster\n{sha256}\n");
        assert!(installed(&answer, &sha256));
        assert!(installed(&format!("\u{1b}]0;lab\u{7}{sha256}\n"), &sha256));
        assert!(!installed(&format!("{sha256}\nGAPDH\n"), &sha256));
        assert!(!installed("", &sha256));
    }

    #[test]
    fn a_line_after_the_report_cannot_replace_the_system() {
        let text = format!("{}os=Darwin\n", reply(ARM_REPORT));
        assert_eq!(parse_probe(&text, MARKER).unwrap().os, "Linux");
    }

    #[test]
    fn the_probe_requires_a_complete_system_report() {
        assert_eq!(parse_probe(ARM_REPORT, MARKER), None);
        assert_eq!(
            parse_probe(&format!("{MARKER}\n{ARM_REPORT}"), MARKER),
            None
        );
        assert_eq!(parse_probe(&reply("arch=aarch64\n"), MARKER), None);
    }

    #[test]
    fn destinations_are_hosts_not_options() {
        for ok in ["lab", "juanjose@10.0.0.5", "gpu-01.example.org", "me@[::1]"] {
            assert!(Destination::parse(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "-oProxyCommand=touch x",
            "lab server",
            "lab;rm",
            "a'b",
            "local\n",
        ] {
            assert!(Destination::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn probe_output_is_read_line_by_line() {
        let hash = "a".repeat(64);
        let text = format!(
            "os=Linux\narch=x86_64\npath=/opt/conda/bin:/usr/bin\ncurrent=yes\nlegacy=yes\ninstalled={hash} /home/me/{DAEMON_PATH}\nr=yes\nark={hash}\n"
        );
        assert_eq!(
            parse_probe(&reply(&text), MARKER).unwrap(),
            Server {
                os: "Linux".into(),
                arch: "x86_64".into(),
                path: Some("/opt/conda/bin:/usr/bin".into()),
                current: true,
                legacy: true,
                installed: Some(Installed {
                    path: format!("/home/me/{DAEMON_PATH}"),
                    sha256: hash.clone(),
                }),
                daemon_unreadable: false,
                r: true,
                ark: Some(hash),
                ty: None,
                ruff: None,
            }
        );
        // Nothing installed, and a shell that gave no PATH.
        assert_eq!(
            parse_probe(&reply(ARM_REPORT), MARKER).unwrap(),
            Server {
                os: "Linux".into(),
                arch: "aarch64".into(),
                ..Server::default()
            }
        );
    }

    #[test]
    fn the_probe_looks_for_ark_where_it_is_installed() {
        assert!(probe_script(MARKER).contains(&format!("bin=\"$HOME/{BIN_PATH}\"")));
        assert!(PROBE.contains("a=\"$bin/ark\""));
    }

    #[test]
    fn servers_get_static_linux_builds_first() {
        assert_eq!(triples("Linux", "x86_64")[0], "x86_64-unknown-linux-musl");
        assert!(triples("Linux", "aarch64").is_empty());
        assert!(triples("Linux", "arm64").is_empty());
        assert_eq!(triples("Darwin", "arm64"), ["aarch64-apple-darwin"]);
        assert!(triples("FreeBSD", "amd64").is_empty());
    }

    #[test]
    fn attach_quotes_what_it_can() {
        assert_eq!(
            attach_command(DAEMON_PATH, Some("/opt/conda/bin:/usr/bin")).unwrap(),
            format!(
                "sh -c \"export PATH='/opt/conda/bin:/usr/bin'; exec ~/{DAEMON_PATH} attach --start --confirm-exit\""
            )
        );
        // A PATH that can't be quoted safely is left out; the daemon then
        // gets ssh's default PATH.
        assert_eq!(
            attach_command(DAEMON_PATH, Some("/a:$HOME/bin")).unwrap(),
            format!("sh -c \"exec ~/{DAEMON_PATH} attach --start --confirm-exit\"")
        );
    }

    fn install_in(
        home: &Path,
        target: &str,
        bytes: &[u8],
        checksum: Option<&str>,
    ) -> std::process::Output {
        use std::io::Write as _;
        let checksum = checksum
            .map(str::to_owned)
            .unwrap_or_else(|| sandhill_proto::hex(&Sha256::digest(bytes)));
        let mut child = std::process::Command::new("sh")
            .args(["-c", &install_script(target, &checksum).unwrap()])
            .env("HOME", home)
            .env_remove("SANDHILL_STATE_DIR")
            .env_remove("XDG_STATE_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A refusal may close the pipe before the payload is written.
        let _ = child.stdin.take().unwrap().write_all(bytes);
        child.wait_with_output().unwrap()
    }

    #[test]
    fn installation_records_checksums_and_protects_modified_components() {
        let home = tempfile::tempdir().unwrap();
        for (target, component) in [
            (DAEMON_PATH, "sandhilld"),
            (ARK_PATH, "ark"),
            (TY_PATH, "ty"),
            (RUFF_PATH, "ruff"),
        ] {
            let output = install_in(home.path(), target, b"first build", None);
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let hash = sandhill_proto::hex(&Sha256::digest(b"first build"));
            assert_eq!(
                std::fs::read_to_string(
                    home.path()
                        .join(INSTALL_PATH)
                        .join(format!("{component}.json"))
                )
                .unwrap()
                .trim(),
                install_manifest(component, target, &hash)
            );
            assert!(
                install_in(home.path(), target, b"updated build", None)
                    .status
                    .success()
            );
            std::fs::write(home.path().join(target), b"user replacement").unwrap();
            let output = install_in(home.path(), target, b"third build", None);
            assert!(!output.status.success());
            assert!(String::from_utf8_lossy(&output.stderr).contains("modified"));
            assert_eq!(
                std::fs::read(home.path().join(target)).unwrap(),
                b"user replacement"
            );
            let record = home
                .path()
                .join(INSTALL_PATH)
                .join(format!("{component}.json"));
            assert_eq!(
                std::fs::read_to_string(record).unwrap().trim(),
                install_manifest(
                    component,
                    target,
                    &sandhill_proto::hex(&Sha256::digest(b"updated build"))
                )
            );
        }
    }

    #[test]
    fn installation_preserves_legacy_bytes_before_claiming_only_the_new_build() {
        for (target, component) in [
            (DAEMON_PATH, "sandhilld"),
            (ARK_PATH, "ark"),
            (TY_PATH, "ty"),
            (RUFF_PATH, "ruff"),
        ] {
            let home = tempfile::tempdir().unwrap();
            let path = home.path().join(target);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let original = b"legacy installation\0with unknown bytes";
            std::fs::write(&path, original).unwrap();
            let old = sandhill_proto::hex(&Sha256::digest(original));
            let backup = home.path().join(format!("{target}.legacy-sha256-{old}"));
            let output = install_in(home.path(), target, b"app build", None);
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(std::fs::read(&backup).unwrap(), original);
            assert_eq!(std::fs::read(&path).unwrap(), b"app build");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                format!(
                    "backup={}\n{}\n",
                    backup.display(),
                    sandhill_proto::hex(&Sha256::digest(b"app build"))
                )
            );
            let record = home
                .path()
                .join(INSTALL_PATH)
                .join(format!("{component}.json"));
            assert_eq!(
                std::fs::read_to_string(&record).unwrap().trim(),
                install_manifest(
                    component,
                    target,
                    &sandhill_proto::hex(&Sha256::digest(b"app build"))
                )
            );
            let output = install_in(home.path(), target, b"next build", None);
            assert!(output.status.success());
            assert_eq!(std::fs::read(&path).unwrap(), b"next build");
            assert_eq!(std::fs::read(&backup).unwrap(), original);
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                format!("{}\n", sandhill_proto::hex(&Sha256::digest(b"next build")))
            );
        }
    }

    fn make_fifo(path: &Path) {
        assert!(
            std::process::Command::new("mkfifo")
                .arg(path)
                .status()
                .unwrap()
                .success()
        );
    }

    #[test]
    fn installation_reuses_only_an_exact_regular_legacy_backup() {
        for target in [DAEMON_PATH, ARK_PATH, TY_PATH, RUFF_PATH] {
            for collision in ["matching", "different", "symlink", "directory", "fifo"] {
                let home = tempfile::tempdir().unwrap();
                let path = home.path().join(target);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, b"legacy build").unwrap();
                let old = sandhill_proto::hex(&Sha256::digest(b"legacy build"));
                let backup = home.path().join(format!("{target}.legacy-sha256-{old}"));
                match collision {
                    "matching" => std::fs::write(&backup, b"legacy build").unwrap(),
                    "different" => std::fs::write(&backup, b"unrelated backup").unwrap(),
                    "symlink" => std::os::unix::fs::symlink(&path, &backup).unwrap(),
                    "directory" => std::fs::create_dir(&backup).unwrap(),
                    "fifo" => make_fifo(&backup),
                    _ => unreachable!(),
                }
                let output = install_in(home.path(), target, b"app build", None);
                assert_eq!(
                    output.status.success(),
                    collision == "matching",
                    "{target}, {collision}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                if collision == "matching" {
                    assert_eq!(std::fs::read(&path).unwrap(), b"app build");
                    assert_eq!(std::fs::read(&backup).unwrap(), b"legacy build");
                } else {
                    assert_eq!(std::fs::read(&path).unwrap(), b"legacy build");
                    assert!(String::from_utf8_lossy(&output.stderr).contains("legacy backup"));
                    assert!(
                        std::fs::read_dir(home.path().join(INSTALL_PATH))
                            .unwrap()
                            .next()
                            .is_none()
                    );
                    match collision {
                        "different" => {
                            assert_eq!(std::fs::read(&backup).unwrap(), b"unrelated backup");
                        }
                        "symlink" => assert_eq!(std::fs::read_link(&backup).unwrap(), path),
                        "directory" => {
                            assert!(std::fs::read_dir(&backup).unwrap().next().is_none());
                        }
                        "fifo" => {
                            use std::os::unix::fs::FileTypeExt as _;
                            assert!(backup.symlink_metadata().unwrap().file_type().is_fifo());
                        }
                        _ => unreachable!(),
                    }
                }
            }
        }
    }

    #[test]
    fn installation_rejects_bad_transfers_without_touching_legacy_bytes() {
        for target in [DAEMON_PATH, ARK_PATH, TY_PATH, RUFF_PATH] {
            let home = tempfile::tempdir().unwrap();
            let path = home.path().join(target);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"legacy build").unwrap();
            let output = install_in(
                home.path(),
                target,
                b"partial transfer",
                Some(&"0".repeat(64)),
            );
            assert!(!output.status.success());
            assert!(String::from_utf8_lossy(&output.stderr).contains("transfer checksum mismatch"));
            assert_eq!(std::fs::read(&path).unwrap(), b"legacy build");
            let old = sandhill_proto::hex(&Sha256::digest(b"legacy build"));
            assert!(
                !home
                    .path()
                    .join(format!("{target}.legacy-sha256-{old}"))
                    .exists()
            );
            assert!(
                std::fs::read_dir(home.path().join(INSTALL_PATH))
                    .unwrap()
                    .next()
                    .is_none()
            );
        }
    }

    #[test]
    fn installation_refuses_nonregular_targets_and_existing_locks() {
        for target in [DAEMON_PATH, ARK_PATH, TY_PATH, RUFF_PATH] {
            for kind in ["symlink", "directory", "fifo", "lock"] {
                let home = tempfile::tempdir().unwrap();
                let path = home.path().join(target);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                match kind {
                    "symlink" => std::os::unix::fs::symlink("missing", &path).unwrap(),
                    "directory" => std::fs::create_dir(&path).unwrap(),
                    "fifo" => make_fifo(&path),
                    "lock" => {
                        std::fs::write(&path, b"legacy build").unwrap();
                        let component = target.rsplit('/').next().unwrap();
                        std::fs::create_dir_all(
                            home.path()
                                .join(INSTALL_PATH)
                                .join(format!(".{component}.lock")),
                        )
                        .unwrap();
                    }
                    _ => unreachable!(),
                }
                let output = install_in(home.path(), target, b"app build", None);
                assert!(!output.status.success(), "{target}, {kind}");
                assert!(path.symlink_metadata().is_ok());
                if kind == "lock" {
                    assert_eq!(std::fs::read(&path).unwrap(), b"legacy build");
                } else {
                    assert!(
                        String::from_utf8_lossy(&output.stderr).contains("non-regular component")
                    );
                }
            }
        }
    }

    #[test]
    fn installation_refuses_symlinked_directories() {
        let home = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), home.path().join(SANDHILL_DIR)).unwrap();
        assert!(
            !install_in(home.path(), ARK_PATH, b"build", None)
                .status
                .success()
        );
        assert!(
            !outside
                .path()
                .join(Path::new(BIN_PATH).file_name().unwrap())
                .exists()
        );
    }

    #[test]
    fn installation_waits_for_uninstall_and_clears_its_stale_marker() {
        use std::os::unix::ffi::OsStrExt as _;
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let uid = std::process::Command::new("id").arg("-u").output().unwrap();
        let uid = std::str::from_utf8(&uid.stdout).unwrap().trim();
        let hash = sandhill_proto::hex(&Sha256::digest(home.as_os_str().as_bytes()));
        let mut finisher = std::process::Command::new("sleep")
            .arg("10")
            .spawn()
            .unwrap();
        let pid = finisher.id();
        let start = std::process::Command::new("/bin/ps")
            .args(["-o", "lstart=", "-p", &pid.to_string()])
            .env("LC_ALL", "C")
            .output()
            .unwrap();
        assert!(start.status.success());
        let marker = PathBuf::from(format!("/tmp/sandhill-uninstall-{uid}-{hash}-{pid}"));
        std::fs::write(&marker, start.stdout).unwrap();
        let install_home = home.clone();
        let worker =
            std::thread::spawn(move || install_in(&install_home, DAEMON_PATH, b"build", None));
        std::thread::sleep(Duration::from_millis(300));
        let waiting = !home.join(SANDHILL_DIR).exists() && marker.exists();
        finisher.kill().unwrap();
        finisher.wait().unwrap();
        let output = worker.join().unwrap();
        assert!(waiting, "the installer didn't wait for the finisher");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(home.join(DAEMON_PATH).is_file());
        assert!(!marker.exists());
    }

    #[test]
    fn install_script_accepts_only_fixed_paths_and_lowercase_checksums() {
        assert!(install_script("../sandhilld", &"a".repeat(64)).is_err());
        assert!(install_script(ARK_PATH, &"A".repeat(64)).is_err());
        assert!(install_script(ARK_PATH, "bad").is_err());
    }

    /// The link's commands and records that a property test can try
    /// (`docs/design/property-tests-plan.md`, section 3.5), read by a real
    /// `/bin/sh`.
    mod read_by_sh {
        use super::*;
        use proptest::test_runner::TestRunner;
        use std::os::unix::fs::PermissionsExt;

        fn runner() -> TestRunner {
            TestRunner::new(ProptestConfig {
                source_file: Some(file!()),
                ..ProptestConfig::default()
            })
        }

        /// Characters a folder or a PATH can hold on a server, the ones
        /// shells treat specially among them.
        fn word() -> impl Strategy<Value = String> {
            prop::collection::vec(
                prop_oneof![
                    3 => prop::sample::select(vec!['a', 'T', 'P', '5', '3', '_', '-', '.', '/']),
                    2 => prop::sample::select(vec![
                        ' ', ';', '&', '|', '*', '?', '#', '~', '%', '(', ')', '<', '>', '{', '}',
                        '[', ']', '=', ':', ',', '^', '@', 'µ', 'é', '🧬',
                    ]),
                    1 => prop::sample::select(vec!['\'', '"', '$', '`', '\\', '!', '\n', '\t']),
                ],
                1..12,
            )
            .prop_map(|chars| chars.into_iter().collect())
        }

        /// The command that attaches holds only constants or text that
        /// passes the quoting check, and a program path that can't be
        /// quoted is refused (`attach_command`): run by a shell, it starts
        /// exactly that program with exactly that PATH, or with the
        /// server's own PATH when the login shell's can't be quoted.
        #[test]
        fn the_attach_command_starts_exactly_its_program() {
            let dir = tempfile::tempdir().unwrap();
            let home = dir.path().join("home");
            std::fs::create_dir_all(home.join(DAEMON_PATH).parent().unwrap()).unwrap();
            // The stand-in daemon prints its PATH and its arguments.
            let stand_in = "#!/bin/sh\nprintf 'PATH=%s\\n' \"$PATH\"\nprintf '<%s>\\n' \"$@\"\n";
            let make = |path: &Path| {
                std::fs::write(path, stand_in).unwrap();
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
            };
            make(&home.join(DAEMON_PATH));
            let case = std::cell::Cell::new(0u32);
            let inputs = (
                prop_oneof![Just(None), word().prop_map(|w| Some(format!("TP53 {w}"))),],
                prop::option::of(word()),
            );
            runner()
                .run(&inputs, |(folder, path)| {
                    case.set(case.get() + 1);
                    // A folder of the case's own, named with the word.
                    let program = folder.map(|folder| {
                        let place = dir.path().join(format!("case-{}", case.get()));
                        let name = folder.replace(['/', '\0'], "_");
                        (place.join(name), place)
                    });
                    let program_text = match &program {
                        Some((program, _)) => program.to_string_lossy().into_owned(),
                        None => DAEMON_PATH.to_string(),
                    };
                    let command = attach_command(&program_text, path.as_deref());
                    let usable = program.is_none() || quotable(&program_text);
                    prop_assert_eq!(command.is_ok(), usable, "{:?}", command);
                    let Ok(command) = command else {
                        return Ok(());
                    };
                    if let Some((program, place)) = &program {
                        std::fs::create_dir_all(place).unwrap();
                        make(program);
                    }
                    let output = std::process::Command::new("/bin/sh")
                        .arg("-c")
                        .arg(&command)
                        .env_clear()
                        .env("HOME", &home)
                        .env("PATH", "/usr/bin:/bin")
                        .output()
                        .unwrap();
                    prop_assert!(output.status.success(), "{command}: {:?}", output);
                    let expected_path = path
                        .filter(|p| quotable(p))
                        .unwrap_or_else(|| "/usr/bin:/bin".into());
                    let expected =
                        format!("PATH={expected_path}\n<attach>\n<--start>\n<--confirm-exit>\n");
                    prop_assert_eq!(
                        String::from_utf8_lossy(&output.stdout),
                        expected,
                        "{}",
                        command
                    );
                    Ok(())
                })
                .unwrap();
        }

        /// The ownership record's text is the same in the Rust code
        /// (`install_manifest`), in the install script that checks a record
        /// before replacing a program, and in the script that removes the
        /// old daemon; and it reads as the record the daemon checks
        /// (version 1, the component, its path, its checksum).
        #[test]
        fn the_ownership_record_reads_the_same_everywhere() {
            let targets = prop::sample::select(vec![
                (DAEMON_PATH, "sandhilld"),
                (ARK_PATH, "ark"),
                (TY_PATH, "ty"),
                (RUFF_PATH, "ruff"),
            ]);
            let checksum = prop::collection::vec(any::<u8>(), 32)
                .prop_map(|bytes| sandhill_proto::hex(&bytes));
            runner()
                .run(&(targets, checksum), |((target, component), sha256)| {
                    let written = install_manifest(component, target, &sha256);
                    let record: serde_json::Value = serde_json::from_str(&written).unwrap();
                    prop_assert_eq!(
                        record,
                        serde_json::json!({
                            "version": 1, "component": component, "path": target, "sha256": sha256,
                        })
                    );
                    let expected_line = |script: &str| -> String {
                        script
                            .lines()
                            .find_map(|line| line.trim().strip_prefix("expected=$(printf "))
                            .and_then(|rest| rest.strip_suffix(')'))
                            .unwrap()
                            .to_string()
                    };
                    let mut scripts =
                        vec![(install_script(target, &sha256).unwrap(), target, component)];
                    if target == DAEMON_PATH {
                        scripts.push((remove_old_daemon_script(), OLD_DAEMON_PATH, "sandhilld"));
                    }
                    for (script, path, component) in scripts {
                        // The script's own `printf`, with the checksum it hashed.
                        let line = expected_line(&script)
                            .replace("\"$old\"", "\"$1\"")
                            .replace("\"$checksum\"", "\"$1\"");
                        let output = std::process::Command::new("/bin/sh")
                            .arg("-c")
                            .arg(format!("printf '%s' \"$(printf {line})\""))
                            .arg("sh")
                            .arg(&sha256)
                            .output()
                            .unwrap();
                        prop_assert!(output.status.success(), "{:?}", output);
                        let shell = String::from_utf8(output.stdout).unwrap();
                        prop_assert_eq!(shell, install_manifest(component, path, &sha256));
                    }
                    Ok(())
                })
                .unwrap();
        }
    }
}

/// Rules Kani proves for every short input, and the property tests try for
/// longer ones (`docs/design/property-tests-plan.md`, sections 3.5 and
/// 3.8). Each rule is one function that asserts it, so both check the same
/// thing. Kani runs only in GitHub's Deep checks; normal builds leave out
/// the `proofs` module.
///
/// The removal script (`remove_old_daemon_script`) takes no input, so it
/// holds only its constants; its tests read it as it is.
#[cfg(any(test, kani))]
mod rules {
    use super::*;

    /// The four places the install script may put a program.
    const TARGETS: [&str; 4] = [DAEMON_PATH, ARK_PATH, TY_PATH, RUFF_PATH];

    /// 64 lowercase hex digits, the only checksum the install script takes.
    fn lowercase_sha256(text: &str) -> bool {
        text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    /// A server name that passes the check never starts with `-` and holds
    /// only letters, digits and `._-@[]:%`, so ssh never reads it as an
    /// option; and every such name of up to 255 bytes passes.
    pub(super) fn destination_is_a_host_not_an_option(host: &str) {
        let host_like = !host.is_empty()
            && host.len() <= 255
            && !host.starts_with('-')
            && host.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '.' | '_' | '-' | '@' | '[' | ']' | ':' | '%')
            });
        match Destination::parse(host) {
            Ok(destination) => {
                assert!(host_like);
                assert_eq!(destination.as_str(), host);
            }
            Err(_) => assert!(!host_like),
        }
    }

    /// What the install script holds unquoted comes only from one of its
    /// four paths and a 64-character lowercase checksum: any other target
    /// or checksum is refused before the script is written, by the check
    /// the script starts with (`install_component`).
    pub(super) fn install_script_refuses_other_inputs(target: &str, sha256: &str) {
        if TARGETS.contains(&target) && lowercase_sha256(sha256) {
            return;
        }
        assert!(install_component(target, sha256).is_err());
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use proptest::prelude::*;

        /// Names made of what a server name holds, what it mustn't, and a
        /// leading dash now and then; some past the 255-byte limit.
        fn host() -> impl Strategy<Value = String> {
            let char = prop_oneof![
                4 => prop::sample::select(vec!['l', 'a', 'b', '0', '1', '.', '_', '-', '@']),
                2 => prop::sample::select(vec!['[', ']', ':', '%', 'Z']),
                1 => prop::sample::select(vec![
                    ' ', '\'', '"', ';', '$', '/', '=', '\n', '\t', 'é', '🧬',
                ]),
            ];
            prop_oneof![
                prop::collection::vec(char, 0..20).prop_map(|c| c.into_iter().collect()),
                (250usize..260).prop_map(|n| "a".repeat(n)),
            ]
        }

        /// One of the four paths, one changed a little, or other text.
        fn target() -> impl Strategy<Value = String> {
            prop_oneof![
                prop::sample::select(TARGETS.to_vec()).prop_map(String::from),
                (
                    prop::sample::select(TARGETS.to_vec()),
                    "[./a-zA-Z ]{0,2}",
                    any::<bool>()
                )
                    .prop_map(|(path, change, before)| if before {
                        format!("{change}{path}")
                    } else {
                        format!("{path}{change}")
                    }),
                "[./a-z]{0,24}",
            ]
        }

        /// A real checksum, one with a wrong digit or length, or other text.
        fn sha256() -> impl Strategy<Value = String> {
            let valid =
                prop::collection::vec(any::<u8>(), 32).prop_map(|b| sandhill_proto::hex(&b));
            prop_oneof![
                valid.clone(),
                (
                    valid.clone(),
                    0usize..64,
                    prop::sample::select(vec!['A', 'F', 'g', ' ', '/', 'é'])
                )
                    .prop_map(|(sha, at, c)| {
                        let mut chars: Vec<char> = sha.chars().collect();
                        chars[at] = c;
                        chars.into_iter().collect()
                    }),
                valid.clone().prop_map(|sha| sha[1..].to_string()),
                valid.prop_map(|sha| format!("{sha}0")),
                ".{0,8}",
            ]
        }

        proptest! {
            #[test]
            fn a_destination_that_passes_never_reads_as_an_option(host in host()) {
                destination_is_a_host_not_an_option(&host);
            }

            #[test]
            fn the_install_script_takes_only_its_four_paths_and_lowercase_checksums(
                target in target(),
                sha256 in sha256(),
            ) {
                install_script_refuses_other_inputs(&target, &sha256);
                // The script is written exactly when its check passes.
                prop_assert_eq!(
                    install_script(&target, &sha256).is_ok(),
                    install_component(&target, &sha256).is_ok()
                );
                if TARGETS.contains(&target.as_str()) && lowercase_sha256(&sha256) {
                    prop_assert!(install_script(&target, &sha256).is_ok());
                }
            }
        }
    }

    /// Kani's proofs: every input up to the size in each one's comment,
    /// one length at a time, so that Kani knows each input's length
    /// (`crate::kani_inputs`). Each unwind limit is the longest loop the
    /// proof can reach, plus one or two. The second run (2026-12-06) ran
    /// out of time or memory on all three: a server name's marks were
    /// looked up with a text search for each character, a loop within a
    /// loop, and the install script's own text (some 50 parts of
    /// `format!`) stayed within Kani's reach. The marks are now matched
    /// directly, and the install proofs check the script's input check
    /// (`install_component`), which writes nothing.
    #[cfg(kani)]
    mod proofs {
        use super::*;
        use crate::kani_inputs::{ascii_text, every_ascii_text, every_text};

        /// Every name of up to 4 bytes of UTF-8 (was 6, and 8 before):
        /// a leading dash, `user@host` names ("a@b"), brackets and colons
        /// ("[a]:"), and characters of up to four bytes among them. The
        /// 255-byte limit is left to the property test. The unwind limit
        /// is the 5 lengths tried, plus one.
        #[kani::proof]
        #[kani::unwind(6)]
        fn a_destination_that_passes_never_reads_as_an_option() {
            every_text::<4>(destination_is_a_host_not_an_option);
        }

        /// Every ASCII target of up to 24 characters (the longest path is
        /// 23), with a valid checksum. Read from the code, not proved
        /// here: the four paths are ASCII and the check compares whole
        /// texts, so a target with a byte past ASCII is refused too. The
        /// unwind limit is the valid checksum's 64 digits, which the rule
        /// reads, plus two.
        #[kani::proof]
        #[kani::unwind(66)]
        fn the_install_script_takes_only_its_four_paths() {
            let sha256 = "0123456789abcdef".repeat(4);
            every_ascii_text::<24>(|target| install_script_refuses_other_inputs(target, &sha256));
        }

        /// Every ASCII checksum text of 63, 64 or 65 characters, each
        /// length its own text, for the daemon's path. Read from the code,
        /// not proved here: the check reads the length first and then byte
        /// by byte, so a text of any other length, or with a byte past
        /// ASCII, is refused the same way. The unwind limit is the 64
        /// digits, plus two.
        #[kani::proof]
        #[kani::unwind(66)]
        fn the_install_script_takes_only_lowercase_checksums() {
            let check = |sha256: &str| install_script_refuses_other_inputs(DAEMON_PATH, sha256);
            ascii_text::<63>(check);
            ascii_text::<64>(check);
            ascii_text::<65>(check);
        }
    }
}
