//! Interpreter selection and kernel search limits shared by the test suites.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use crate::kernelspecs::program;
use jupyter_protocol::JupyterKernelspec;
use sandhill_proto::skips;

const TEST_ROOT: &str = "SANDHILL_TEST_KERNEL_ROOT";
const TEST_DEFAULT: &str = "SANDHILL_TEST_DEFAULT_KERNEL";
const TEST_PIN: &str = "SANDHILL_TEST_KERNEL_PIN";
const TEST_PYTHON: &str = "SANDHILL_TEST_PYTHON";
const TEST_CLAUDE: &str = "SANDHILL_TEST_CLAUDE";
const TEST_CODEX: &str = "SANDHILL_TEST_CODEX";

fn personal_environment(path: &Path) -> bool {
    // Temporary conda fixtures can use the same layout as a real install.
    if [
        "/tmp",
        "/private/tmp",
        "/var/folders",
        "/private/var/folders",
    ]
    .iter()
    .any(|dir| path.starts_with(dir))
    {
        return false;
    }
    path.ancestors().any(|part| {
        part.file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| {
                matches!(
                    name.to_ascii_lowercase().as_str(),
                    "miniforge"
                        | "miniforge3"
                        | "miniconda"
                        | "miniconda3"
                        | "anaconda"
                        | "anaconda3"
                        | "mambaforge"
                        | "micromamba"
                        | ".conda"
                        | ".pyenv"
                )
            })
    })
}

fn deliberate_program(path: &Path) -> bool {
    path.is_absolute()
        && !personal_environment(path)
        && path
            .canonicalize()
            .is_ok_and(|real| !personal_environment(&real))
        && crate::own_env::executable(path)
}

pub(crate) fn deliberate_python(path: &Path) -> bool {
    if !deliberate_program(path) {
        return false;
    }
    // A venv made with --copies can still be based on a personal interpreter.
    let config = path.with_file_name("../pyvenv.cfg");
    !std::fs::read_to_string(config).is_ok_and(|text| {
        text.lines()
            .filter_map(|line| line.split_once('='))
            .any(|(key, value)| {
                matches!(key.trim(), "home" | "executable" | "base-executable")
                    && (personal_environment(Path::new(value.trim()))
                        || Path::new(value.trim())
                            .canonicalize()
                            .is_ok_and(|p| personal_environment(&p)))
            })
    })
}

/// Cargo runs each test from its package directory. Find the checkout at
/// runtime so its absolute path never becomes a literal in sandhilld.
fn checkout_python() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors()
        .find(|dir| {
            dir.join("crates/daemon/Cargo.toml").is_file() && dir.join("app/Cargo.toml").is_file()
        })
        .map(|root| root.join("tests/.venv/bin/python"))
}

fn selected_python(fallback: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    let path = std::env::var_os(TEST_PYTHON)
        .map(PathBuf::from)
        .or_else(fallback)?;
    if !deliberate_python(&path) {
        return None;
    }
    Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?))
}

/// The Python for tests. A test that gets none says so here and returns, as
/// with every function below that finds what a test needs; a test that goes
/// on without it asks [`find_python`].
#[track_caller]
pub fn python() -> Option<PathBuf> {
    let selected = find_python();
    if selected.is_none() {
        skips::test(skips::python());
    }
    selected
}

pub fn find_python() -> Option<PathBuf> {
    selected_python(checkout_python)
}

pub fn python_command(python: &Path) -> Command {
    let mut command = Command::new(python);
    command.arg("-IB");
    command
}

pub fn write_python_script(executable: &Path, python: &Path, source: &str) {
    use crate::agents::shell_quote;
    use std::os::unix::fs::PermissionsExt as _;

    let script = executable.with_extension("py");
    std::fs::write(&script, source).unwrap();
    std::fs::write(
        executable,
        format!(
            "#!/bin/sh\nexec {} -IB {} \"$@\"\n",
            shell_quote(&python.to_string_lossy()),
            shell_quote(&script.to_string_lossy()),
        ),
    )
    .unwrap();
    std::fs::set_permissions(executable, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[track_caller]
pub fn python_with_ipykernel() -> Option<PathBuf> {
    let python = python()?;
    if !has_ipykernel(&python) {
        skips::test(skips::python_packages("ipykernel"));
        return None;
    }
    Some(python)
}

pub fn find_python_with_ipykernel() -> Option<PathBuf> {
    find_python().filter(|python| has_ipykernel(python))
}

fn has_ipykernel(python: &Path) -> bool {
    // Ordinary test probes can't depend on the daemon's Tokio runtime.
    // Keep this probe from caching the daemon's PATH before a test sets it.
    let mut command = python_command(python);
    command.env("PATH", "/usr/bin:/bin");
    crate::quick::install::probe_command_with(
        command,
        &["-c", "import ipykernel"],
        Duration::from_secs(15),
        false,
    )
    .is_some()
}

#[track_caller]
pub fn pinned_python(variable: &str) -> Option<PathBuf> {
    let program = find_pinned_python(variable);
    if program.is_none() {
        skips::test(format!("no sandhill-omicverse for tests ({variable})"));
    }
    program
}

pub fn find_pinned_python(variable: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|prefix| {
            prefix.file_name() == Some(OsStr::new("sandhill-omicverse"))
                && prefix.join("conda-meta").is_dir()
        })
        .map(|prefix| prefix.join("bin/python"))
        .filter(|python| deliberate_python(python))
}

/// Whether this Python has the modules a test imports, by the names pip
/// knows them by in what a skip says.
#[track_caller]
pub fn python_has(python: &Path, modules: &[&str]) -> bool {
    let lacks = python_lacks(python, modules);
    if !lacks.is_empty() {
        skips::test(skips::python_packages(lacks.join(", ")));
    }
    lacks.is_empty()
}

pub fn python_lacks(python: &Path, modules: &[&str]) -> Vec<String> {
    let code = "import importlib, sys\nfor name in sys.argv[1:]:\n    \
                try: importlib.import_module(name)\n    except Exception: print(name)";
    let mut command = python_command(python);
    command.args(["-c", code]);
    lacking(command, modules)
        .into_iter()
        .map(|module| match module {
            "PIL.Image" => "Pillow".into(),
            "skimage" => "scikit-image".into(),
            _ => module.into(),
        })
        .collect()
}

/// The R set aside for the tests that check R's own numbers.
#[track_caller]
pub fn test_rscript() -> Option<PathBuf> {
    let rscript = std::env::var_os("SANDHILL_TEST_RSCRIPT").map(PathBuf::from);
    if rscript.is_none() {
        skips::test(skips::test_r());
    }
    rscript
}

/// The R that draws figures in tests: that one, else Homebrew's.
#[track_caller]
pub fn figure_rscript() -> Option<PathBuf> {
    let rscript = std::env::var_os("SANDHILL_TEST_RSCRIPT")
        .map_or_else(|| "/opt/homebrew/bin/Rscript".into(), PathBuf::from)
        .canonicalize()
        .ok()
        .filter(|path| path.is_file());
    if rscript.is_none() {
        skips::test(skips::test_r());
    }
    rscript
}

/// Whether this R has the packages a test uses.
#[track_caller]
pub fn r_has(rscript: &Path, packages: &[&str]) -> bool {
    let lacks = r_lacks(rscript, packages);
    if !lacks.is_empty() {
        skips::test(skips::r_packages(lacks.join(", ")));
    }
    lacks.is_empty()
}

/// Whether R printed "MISSING" and the packages it lacks, for the tests whose
/// own script checks them. If so, says that the test was skipped.
#[track_caller]
pub fn r_said_missing(printed: &str) -> bool {
    let missing = printed.lines().find_map(|l| l.strip_prefix("MISSING"));
    if let Some(packages) = missing {
        skips::test(skips::r_packages(packages));
    }
    missing.is_some()
}

pub fn r_lacks<'a>(rscript: &Path, packages: &[&'a str]) -> Vec<&'a str> {
    let code = "for (p in commandArgs(TRUE)) if (!requireNamespace(p, quietly = TRUE)) \
                cat(p, '\\n', sep = '')";
    let mut command = Command::new(rscript);
    command.args(["--vanilla", "-e", code]);
    lacking(command, packages)
}

/// The names that `command` prints of those it is given: all of them when it
/// cannot say.
fn lacking<'a>(mut command: Command, names: &[&'a str]) -> Vec<&'a str> {
    let asked = command.args(names).stdin(Stdio::null()).output();
    let said = asked.ok().filter(|asked| asked.status.success());
    let said = said.map(|said| String::from_utf8_lossy(&said.stdout).into_owned());
    let lacks = |name: &str| said.as_ref().is_none_or(|s| s.lines().any(|l| l == name));
    names.iter().copied().filter(|name| lacks(name)).collect()
}

/// The variable that names a real agent for the few tests that start one.
fn agent_variable(kind: &str) -> Option<&'static str> {
    match kind {
        crate::agents::CLAUDE => Some(TEST_CLAUDE),
        crate::agents::CODEX => Some(TEST_CODEX),
        _ => None,
    }
}

pub(crate) fn named_agent(kind: &str) -> Option<PathBuf> {
    std::env::var_os(agent_variable(kind)?)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && crate::agents::is_executable(path))
}

/// The real agent named for this test run, with the variable that hands it
/// to a test daemon whose environment was cleared.
#[track_caller]
pub fn real_agent(kind: &str) -> Option<(&'static str, PathBuf)> {
    let named = find_real_agent(kind);
    if named.is_none() {
        skips::test(lacks_agent(kind));
    }
    named
}

pub fn find_real_agent(kind: &str) -> Option<(&'static str, PathBuf)> {
    Some((agent_variable(kind)?, named_agent(kind)?))
}

/// Why a test goes without this real agent.
pub fn lacks_agent(kind: &str) -> String {
    skips::agent(kind, agent_variable(kind).unwrap_or_default())
}

pub fn daemon_env(
    root: &Path,
    default_kernel: bool,
) -> impl IntoIterator<Item = (&'static str, OsString)> {
    let base = [
        (TEST_ROOT, root.as_os_str().to_owned()),
        (TEST_DEFAULT, if default_kernel { "1" } else { "0" }.into()),
        (
            TEST_PYTHON,
            selected_python(checkout_python)
                .unwrap_or_default()
                .into_os_string(),
        ),
        ("PYTHONDONTWRITEBYTECODE", "1".into()),
        ("PYTHONNOUSERSITE", "1".into()),
    ];
    // The kernels the test finds with these (`system_r`), its daemon does too.
    let named = ["SANDHILL_TEST_ARK", "SANDHILL_TEST_RSCRIPT"]
        .into_iter()
        .filter_map(|name| Some((name, std::env::var_os(name)?)));
    let isolated_r = std::env::var_os("SANDHILL_TEST_R_LIBS");
    base.into_iter()
        .chain(named)
        .chain(isolated_r.into_iter().flat_map(|dir| {
            [
                ("R_LIBS", dir.clone()),
                ("R_LIBS_SITE", dir.clone()),
                ("R_LIBS_USER", dir),
                ("R_PROFILE_USER", "/dev/null".into()),
                ("R_ENVIRON_USER", "/dev/null".into()),
            ]
        }))
}

pub fn pin_env(python: &Path) -> (&'static str, &OsStr) {
    (TEST_PIN, python.as_os_str())
}

static IN_PROCESS: OnceLock<Scope> = OnceLock::new();

/// Also used by daemon integration tests that open the daemon in-process.
pub fn enable() {
    IN_PROCESS
        .get_or_init(|| Scope::new(std::env::temp_dir(), true, selected_python(checkout_python)));
}

pub async fn find_kernel(
    name: &str,
    project: Option<&Path>,
) -> anyhow::Result<jupyter_zmq_client::KernelspecDir> {
    enable();
    crate::kernel::find_kernelspec(name, project).await
}

pub async fn list_kernels() -> Vec<sandhill_proto::KernelspecInfo> {
    enable();
    crate::kernel::list_kernelspecs(None).await
}

#[derive(Debug, Clone)]
pub struct Scope {
    root: Option<PathBuf>,
    python: Option<PathBuf>,
    pin: Option<PathBuf>,
    default_kernel: bool,
}

impl Scope {
    fn new(root: PathBuf, default_kernel: bool, python: Option<PathBuf>) -> Self {
        Self {
            root: root
                .canonicalize()
                .ok()
                .filter(|root| root.is_absolute() && !personal_environment(root)),
            python,
            pin: std::env::var_os(TEST_PIN)
                .map(PathBuf::from)
                .filter(|p| deliberate_python(p)),
            default_kernel,
        }
    }

    pub(crate) fn current() -> Option<Self> {
        IN_PROCESS.get().cloned().or_else(|| {
            let root = std::env::var_os(TEST_ROOT)?;
            let default = std::env::var_os(TEST_DEFAULT).as_deref() == Some(OsStr::new("1"));
            // The test that started this daemon has already chosen Python.
            Some(Self::new(root.into(), default, selected_python(|| None)))
        })
    }

    pub(crate) fn for_discovery() -> Option<Self> {
        Self::current().or_else(|| cfg!(test).then(|| Self::new(std::env::temp_dir(), false, None)))
    }

    pub(crate) fn fixture(&self, path: &Path) -> bool {
        self.root
            .as_ref()
            .is_some_and(|root| path.canonicalize().is_ok_and(|p| p.starts_with(root)))
    }

    /// The coding agent a test provides: a stand-in in its own folder that
    /// is on its `PATH`, or the real one named for this run. The person's
    /// own are never found, wherever they are: starting one uses their
    /// account and writes to their settings.
    pub(crate) fn agent(&self, kind: &str) -> Option<PathBuf> {
        std::env::var_os("PATH")
            .iter()
            .flat_map(std::env::split_paths)
            .map(|dir| dir.join(kind))
            .find(|path| crate::agents::is_executable(path) && self.fixture(path))
            .or_else(|| named_agent(kind))
    }

    pub(crate) fn prefix(&self, path: &Path) -> bool {
        self.fixture(path)
            || self
                .pin
                .as_deref()
                .and_then(Path::parent)
                .and_then(Path::parent)
                .is_some_and(|prefix| crate::own_env::inside(prefix, path))
    }

    pub(crate) fn image_python(&self) -> Option<&Path> {
        self.root.as_ref()?;
        self.python.as_deref()
    }

    pub(crate) fn default_python(&self) -> Option<&Path> {
        static HAS_IPYKERNEL: OnceLock<bool> = OnceLock::new();
        self.python.as_deref().filter(|python| {
            self.root.is_some()
                && self.default_kernel
                && *HAS_IPYKERNEL.get_or_init(|| has_ipykernel(python))
        })
    }

    pub(crate) fn default_spec_path(&self) -> Option<PathBuf> {
        Some(self.root.as_ref()?.join("jupyter/kernels/python3"))
    }

    pub(crate) fn permit_spec(
        &self,
        source: &Path,
        spec: &mut JupyterKernelspec,
        search: &crate::kernelspecs::Search,
    ) -> bool {
        let Some(path) = program(spec, search) else {
            // Keep missing-program errors for specs that the test created.
            return self.fixture(source)
                && spec.argv.first().is_some_and(|arg| {
                    let path = Path::new(arg);
                    path.is_absolute()
                        && path.parent().is_some_and(|dir| self.fixture(dir))
                        && path
                            .symlink_metadata()
                            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
                });
        };
        let r = spec.language.eq_ignore_ascii_case("r");
        if !(r && system_r(&path) || self.prefix(source) && self.fixture_program(&path)) {
            return false;
        }

        // Freeze the resolved path before launch, whose environment may
        // otherwise have a different PATH. -B also works with -I and -E.
        spec.argv[0] = path.to_string_lossy().into_owned();
        self.prepare_spec(spec, search);
        true
    }

    pub(crate) fn prepare_spec(
        &self,
        spec: &mut JupyterKernelspec,
        search: &crate::kernelspecs::Search,
    ) {
        let vars = spec.env.get_or_insert_with(Default::default);
        if let Some(path) = vars.get("PATH").map(OsStr::new).or(search.path.as_deref())
            && let Some(path) = self.clean_path(path)
        {
            vars.insert("PATH".into(), path.to_string_lossy().into_owned());
        }
        if spec.language.to_ascii_lowercase().starts_with("python") {
            self.protect_python(spec);
        }
    }

    fn fixture_program(&self, path: &Path) -> bool {
        let Some(real) = path.canonicalize().ok() else {
            return false;
        };
        self.fixture(&real)
            || self
                .python
                .iter()
                .chain(&self.pin)
                .any(|p| same_path(p, &real))
            || system_r(&real)
            || ["/bin/sh", "/bin/bash"]
                .iter()
                .any(|p| same_path(Path::new(p), &real))
    }

    fn protect_python(&self, spec: &mut JupyterKernelspec) {
        if crate::python_privacy::direct(&spec.argv).is_some()
            && spec.argv.get(1).is_none_or(|arg| arg != "-B")
        {
            spec.argv.insert(1, "-B".into());
        }
        let vars = spec.env.get_or_insert_with(Default::default);
        vars.insert("PYTHONDONTWRITEBYTECODE".into(), "1".into());
        vars.insert("PYTHONNOUSERSITE".into(), "1".into());
        vars.entry("PYTHONPATH".into()).or_default();
        // Override an inherited PYTHONHOME without discarding fixture variables.
        vars.entry("PYTHONHOME".into()).or_default();
    }

    pub(crate) fn clean_path(&self, path: &OsStr) -> Option<OsString> {
        std::env::join_paths(
            std::env::split_paths(path).filter(|p| self.fixture(p) || deliberate_program_dir(p)),
        )
        .ok()
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.canonicalize()
        .ok()
        .zip(b.canonicalize().ok())
        .is_some_and(|(a, b)| a == b)
}

fn deliberate_program_dir(path: &Path) -> bool {
    path.is_absolute()
        && !personal_environment(path)
        && path
            .canonicalize()
            .is_ok_and(|real| !personal_environment(&real))
        && !path
            .parent()
            .is_some_and(|p| p.join("conda-meta").is_dir() || p.join("pyvenv.cfg").is_file())
}

fn system_r(path: &Path) -> bool {
    if !deliberate_program(path) {
        return false;
    }
    let name = path.file_name().and_then(OsStr::to_str);
    if name == Some("ark") {
        return std::env::var_os("SANDHILL_TEST_ARK")
            .is_some_and(|ark| same_path(Path::new(&ark), path))
            || [
                "/usr/bin/ark",
                "/usr/local/bin/ark",
                "/opt/homebrew/bin/ark",
            ]
            .iter()
            .any(|p| same_path(Path::new(p), path));
    }
    let Some(name @ ("R" | "Rscript")) = name else {
        return false;
    };
    // The R a test named on purpose (`SANDHILL_TEST_RSCRIPT`, such as
    // Sandhill's own R made for the tests), as `SANDHILL_TEST_ARK` names
    // ark: its `R` beside it or under `lib/R/bin`.
    if let Some(rscript) = std::env::var_os("SANDHILL_TEST_RSCRIPT").map(PathBuf::from)
        && let Some(bin) = rscript.parent()
        && [
            bin.join(name),
            bin.parent()
                .map_or_else(PathBuf::new, |p| p.join("lib/R/bin").join(name)),
        ]
        .iter()
        .any(|p| same_path(p, path))
    {
        return true;
    }
    [
        "/usr/bin",
        "/usr/lib/R/bin",
        "/usr/local/bin",
        "/usr/local/lib/R/bin",
        "/opt/homebrew/bin",
        "/Library/Frameworks/R.framework/Resources/bin",
    ]
    .iter()
    .any(|dir| {
        let installed = Path::new(dir).join(name);
        same_path(&installed, path)
            || installed
                .canonicalize()
                .ok()
                .and_then(|p| Some(p.parent()?.parent()?.join("lib/R/bin").join(name)))
                .is_some_and(|p| same_path(&p, path))
    })
}
