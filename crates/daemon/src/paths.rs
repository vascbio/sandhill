use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sandhill_proto::{OLD_DAEMON_LAYOUT, SANDHILL_DIR, STATE_PATH};

mod migration;

pub(crate) use migration::rename_exclusive;

pub(crate) fn legacy_path(current: &str) -> &str {
    OLD_DAEMON_LAYOUT
        .iter()
        .find_map(|(old, new)| (*new == current).then_some(*old))
        .expect("known Sandhill directory")
}

/// During a postponed move, continue looking in the old place if the
/// requested program or account directory hasn't appeared in the new one.
pub(crate) fn installed_path(home: &Path, dir: &str, name: &str) -> PathBuf {
    let current = home.join(dir).join(name);
    if !current.exists() {
        let old = home.join(legacy_path(dir)).join(name);
        if old.exists() {
            return old;
        }
    }
    current
}

pub(crate) fn discoverable_installed_program(home: &Path, name: &str) -> Option<PathBuf> {
    [
        sandhill_proto::BIN_PATH,
        legacy_path(sandhill_proto::BIN_PATH),
    ]
    .into_iter()
    .map(|dir| home.join(dir).join(name))
    .find(|path| discoverable_file(path))
}

/// Sanitized inherited PATH for automatic version and inventory probes.
pub(crate) fn discovery_path() -> Option<&'static std::ffi::OsStr> {
    static PATH: std::sync::LazyLock<Option<OsString>> = std::sync::LazyLock::new(|| {
        let path = program_path()?;
        if cfg!(target_os = "macos") {
            filter_discovery_path(&path, |dir| !privacy_guarded(dir))
        } else {
            Some(path)
        }
    });
    PATH.as_deref()
}

pub(crate) fn filter_discovery_path(
    path: &std::ffi::OsStr,
    permits: impl Fn(&Path) -> bool,
) -> Option<OsString> {
    std::env::join_paths(std::env::split_paths(path).filter(|dir| permits(dir))).ok()
}

/// Where the daemon keeps its state. Everything lives under one directory so
/// tests can point a daemon at a temp dir.
#[derive(Debug, Clone)]
pub struct StateDir {
    root: PathBuf,
}

impl StateDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        StateDir { root: root.into() }
    }

    /// `$SANDHILL_STATE_DIR`, otherwise `~/.sandhill/state`.
    pub fn default_location() -> Self {
        Self::location(
            std::env::var_os("SANDHILL_STATE_DIR"),
            std::env::var_os("HOME"),
        )
    }

    fn location(override_dir: Option<OsString>, home: Option<OsString>) -> Self {
        Self::new(override_dir.map(PathBuf::from).unwrap_or_else(|| {
            home.map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join(STATE_PATH)
        }))
    }

    #[doc(hidden)]
    pub fn legacy_location() -> Option<Self> {
        if std::env::var_os("SANDHILL_STATE_DIR").is_some() {
            return None;
        }
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(Self::new(home.join(legacy_path(STATE_PATH))))
    }

    /// Select the old location only while it still holds the state.
    #[doc(hidden)]
    pub fn existing_location(self) -> Self {
        if (!self.root.symlink_metadata().is_ok_and(|m| m.is_dir())
            || !self
                .root
                .parent()
                .is_some_and(|p| p.symlink_metadata().is_ok_and(|m| m.is_dir())))
            && let Some(old) = Self::legacy_location()
            && old.root.symlink_metadata().is_ok()
        {
            return old;
        }
        self
    }

    #[doc(hidden)]
    pub fn prepare_home(home: &Path) -> std::io::Result<PathBuf> {
        let folder = home.join(SANDHILL_DIR);
        let mut builder = std::fs::DirBuilder::new();
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
        match builder.create(&folder) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
        if !folder.symlink_metadata()?.is_dir() {
            return Err(std::io::Error::other(
                "Sandhill's folder is not a directory",
            ));
        }
        restrict_permissions(&folder)?;
        Ok(folder)
    }

    /// Called by the daemon start command while it owns the startup locks.
    #[doc(hidden)]
    pub fn migrate_home(home: &Path) -> Vec<String> {
        migration::migrate(home, migration::rename_exclusive)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn create(&self) -> std::io::Result<()> {
        for dir in [
            self.root.clone(),
            self.kernels_dir(),
            self.blobs_dir(),
            self.terminals_dir(),
            self.install_logs_dir(),
        ] {
            std::fs::create_dir_all(&dir)?;
            if !dir.symlink_metadata()?.is_dir() {
                return Err(std::io::Error::other(format!(
                    "{} is not a regular folder",
                    dir.display()
                )));
            }
            restrict_permissions(&dir)?;
        }
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        self.root.join("journal.sqlite")
    }

    pub fn blobs_dir(&self) -> PathBuf {
        self.root.join("blobs")
    }

    /// Connection files and kernel logs.
    /// The Guides' steps that go on or whose end nobody has seen yet.
    pub fn step_runs_dir(&self) -> PathBuf {
        self.root.join("step-runs")
    }

    pub fn kernels_dir(&self) -> PathBuf {
        self.root.join("kernels")
    }

    /// One folder per terminal (see `terminal`).
    pub fn terminals_dir(&self) -> PathBuf {
        self.root.join("terminals")
    }

    pub fn socket_path(&self) -> PathBuf {
        self.root.join("sandhilld.sock")
    }

    pub fn log_path(&self) -> PathBuf {
        self.root.join("sandhilld.log")
    }

    pub(crate) fn install_logs_dir(&self) -> PathBuf {
        self.root.join("log")
    }
}

/// Connection files contain the kernel's signing key, so the state directory
/// is private to the user.
fn restrict_permissions(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

/// Automatic discovery only. A signed build hung in `read_dir` at the macOS
/// Downloads prompt on 2026-11-22 after finding a tool there through PATH.
/// Explicitly chosen projects, files and environments must not use this guard.
pub(crate) fn privacy_guarded(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        static ROOTS: std::sync::LazyLock<Vec<PathBuf>> = std::sync::LazyLock::new(|| {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            privacy_roots(home.as_deref())
        });
        guarded_path(path, &ROOTS, &mut PathBuf::new(), &mut 40)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

#[cfg(any(target_os = "macos", test))]
fn privacy_roots(home: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Volumes")];
    let mut resolved = PathBuf::new();
    if let Some(home) = home.filter(|home| home.is_absolute()) {
        // Resolve the home spelling too (for instance /var -> /private/var).
        let guarded = guarded_path(home, &roots, &mut resolved, &mut 40);
        for dir in ["Desktop", "Downloads", "Library/Mobile Documents"] {
            roots.push(home.join(dir));
            if !guarded && resolved != home {
                roots.push(resolved.join(dir));
            }
        }
    }
    roots
}

#[cfg(any(target_os = "macos", test))]
fn guarded_path(path: &Path, roots: &[PathBuf], resolved: &mut PathBuf, links: &mut u8) -> bool {
    use std::path::Component;

    if resolved.as_os_str().is_empty() && path.is_relative() {
        return std::env::current_dir()
            .is_ok_and(|cwd| guarded_path(&cwd.join(path), roots, resolved, links));
    }
    for part in path.components() {
        match part {
            Component::RootDir => {
                resolved.clear();
                resolved.push("/");
            }
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                resolved.push(name);
                let spelling = resolved.as_os_str().as_encoded_bytes();
                let data = b"/System/Volumes/Data";
                let spelling = if spelling.len() > data.len()
                    && spelling[..data.len()].eq_ignore_ascii_case(data)
                    && spelling[data.len()] == b'/'
                {
                    &spelling[data.len()..]
                } else {
                    spelling
                };
                if roots
                    .iter()
                    .any(|root| spelling.eq_ignore_ascii_case(root.as_os_str().as_encoded_bytes()))
                {
                    return true;
                }
                // Follow links a component at a time: canonicalizing the full
                // path could already walk into a protected link target.
                if let Ok(target) = std::fs::read_link(&*resolved) {
                    let Some(remaining) = links.checked_sub(1) else {
                        return true;
                    };
                    *links = remaining;
                    resolved.pop();
                    if guarded_path(&target, roots, resolved, links) {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

pub(crate) fn discoverable_file(path: &Path) -> bool {
    !privacy_guarded(path) && path.is_file()
}

pub(crate) fn discoverable_dir(path: &Path) -> bool {
    !privacy_guarded(path) && path.is_dir()
}

pub(crate) fn explicitly_in(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|relative| {
        !relative
            .components()
            .any(|part| part == std::path::Component::ParentDir)
    })
}

/// The `PATH` kernels run with, and that kernels' programs (R, Python) are
/// looked for on: the daemon's own, then on a Mac the usual places R and
/// Python are installed that it lacks. An app opened from the Finder has
/// only the system folders, and reading the login shell's `PATH` can fail
/// or take too long, which left R out: Ark, which looks for R there, aborted,
/// and IRkernel's `R` wasn't found.
pub fn program_path() -> Option<OsString> {
    static PATH: OnceLock<Option<OsString>> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = std::env::var_os("PATH");
        if cfg!(target_os = "macos") {
            with_dirs(path, &mac_dirs())
        } else {
            path
        }
    })
    .clone()
}

/// What a Mac login shell adds (`/etc/paths` and `/etc/paths.d`, which
/// path_helper reads), Homebrew's folders and CRAN R's.
fn mac_dirs() -> Vec<PathBuf> {
    let mut files = vec![PathBuf::from("/etc/paths")];
    if !privacy_guarded(Path::new("/etc/paths.d"))
        && let Ok(entries) = std::fs::read_dir("/etc/paths.d")
    {
        let mut more: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        more.sort();
        files.extend(more);
    }
    let mut dirs: Vec<PathBuf> = files
        .iter()
        .filter(|f| !privacy_guarded(f))
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .flat_map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(PathBuf::from)
                .collect::<Vec<_>>()
        })
        .collect();
    dirs.extend(
        [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/Library/Frameworks/R.framework/Resources/bin",
        ]
        .map(PathBuf::from),
    );
    dirs
}

/// `path` with the folders of `extra` that exist and it lacks, after its own.
fn with_dirs(path: Option<OsString>, extra: &[PathBuf]) -> Option<OsString> {
    let mut dirs: Vec<PathBuf> = path
        .as_ref()
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    for dir in extra {
        if !dirs.contains(dir) && discoverable_dir(dir) {
            dirs.push(dir.clone());
        }
    }
    if dirs.is_empty() {
        return path;
    }
    std::env::join_paths(dirs).ok().or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_location_uses_only_home_and_explicit_override() {
        let home = Some(OsString::from("/home/sandhill-test"));
        let state = StateDir::location(None, home.clone());
        assert_eq!(
            state.root(),
            Path::new("/home/sandhill-test").join(STATE_PATH)
        );
        assert_eq!(state.socket_path(), state.root().join("sandhilld.sock"));
        assert_eq!(state.log_path(), state.root().join("sandhilld.log"));
        assert_eq!(state.db_path(), state.root().join("journal.sqlite"));
        assert_eq!(state.kernels_dir(), state.root().join("kernels"));
        assert_eq!(state.blobs_dir(), state.root().join("blobs"));
        assert_eq!(state.terminals_dir(), state.root().join("terminals"));
        assert_eq!(state.install_logs_dir(), state.root().join("log"));
        assert_eq!(
            StateDir::location(Some(OsString::from("/elsewhere")), home).root(),
            Path::new("/elsewhere")
        );
    }

    #[test]
    fn usual_folders_come_after_the_path_once() {
        let dir = tempfile::tempdir().unwrap();
        let extra = dir.path().to_path_buf();
        let missing = dir.path().join("missing");
        let path = Some(OsString::from("/usr/bin:/bin"));
        let joined = with_dirs(
            path.clone(),
            &[PathBuf::from("/bin"), missing, extra.clone()],
        )
        .unwrap();
        let dirs: Vec<PathBuf> = std::env::split_paths(&joined).collect();
        assert_eq!(dirs, [PathBuf::from("/usr/bin"), "/bin".into(), extra]);
        assert_eq!(with_dirs(path.clone(), &[]), path);
    }

    #[test]
    fn guarded_paths_are_rejected_before_following_links_into_them() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        let roots = privacy_roots(Some(&home));
        let guarded = |path: &Path| guarded_path(path, &roots, &mut PathBuf::new(), &mut 40);
        for path in [
            home.join("Downloads/google-cloud-sdk/bin"),
            home.join("desktop/file"),
            home.join("Library/Mobile Documents/iCloud~project"),
            home.join("./Downloads/../Documents"),
            PathBuf::from("/Volumes/External/bin"),
            PathBuf::from("/System/Volumes/Data/Volumes/External/bin"),
        ] {
            assert!(guarded(&path), "{}", path.display());
        }
        for path in [
            home.join("Documents/script.R"),
            home.join("Downloads-other/bin"),
            home.join("shared/Downloads/bin"),
            PathBuf::from("/Volumes-extra/bin"),
        ] {
            assert!(!guarded(&path), "{}", path.display());
        }
        std::os::unix::fs::symlink("home/Downloads", temp.path().join("tools")).unwrap();
        assert!(guarded(&temp.path().join("tools/nonexistent/bin")));
        std::os::unix::fs::symlink(home.join("Documents"), home.join("Downloads/escape")).unwrap();
        assert!(guarded(&home.join("Downloads/escape/bin")));
    }
}
