//! What Explore a Table needs on this computer: R, an R kernel and the R
//! packages its templates use, Claude Code and Codex for its AI helper,
//! the install tools found, and the job that installs an agent, recorded
//! (`record`) so Sandhill can later remove exactly what it installed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Result, bail};
use sandhill_proto::{
    KernelspecInfo, PubOmixRStatus, QUICK_R_MIN, QuickAgent, QuickPackage, QuickPackageSource,
    QuickR, QuickReadiness, QuickTool, RLibrary, RSource,
};

use super::record;
use crate::kernelspecs::{self, Search};
use crate::terminal::Launch;

/// Where a package of [`PACKAGES`] installs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Cran,
    Bioconductor,
    /// `remotes::install_github` of `owner/name@commit`: a pinned commit.
    Github(&'static str),
}

impl Source {
    fn proto(self) -> QuickPackageSource {
        match self {
            Self::Cran => QuickPackageSource::Cran,
            Self::Bioconductor => QuickPackageSource::Bioconductor,
            Self::Github(repo) => QuickPackageSource::Github { repo: repo.into() },
        }
    }
}

/// Juanjose's PubOmixR, pinned to one commit (Juanjose, 2026-11-21;
/// `docs/design/pubomixr-plan.md`): its updates reach Sandhill when this
/// pin moves.
pub const PUBOMIXR: &str = "vascbio/PubOmixR@1e7a62d436b5a05e06d41926a9e14e6f94997f47";

pub const PUBOMIXR_VERSION: &str = "0.2.0";

/// R package versions are whole numbers separated by dots or hyphens.
/// Missing trailing components are zero (0.2 and 0.2.0 compare equal).
pub(super) fn pubomixr_version(version: &str) -> std::cmp::Ordering {
    fn components(s: &str) -> Vec<u64> {
        let mut parts: Vec<_> = s
            .split(['.', '-'])
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        while parts.last() == Some(&0) {
            parts.pop();
        }
        parts
    }
    components(version).cmp(&components(PUBOMIXR_VERSION))
}

/// scop's reviewed API revision (see `docs/design/scop-plan.md`).
pub(super) const SCOP: &str = "mengxu98/scop@b889fd7c43324cfe0037bb31b23a9957ebf1abbc";
const THISUTILS: &str = "mengxu98/thisutils@6a1fc8eb68b645b0b754321134a246adf850e423";
const THISPLOT: &str = "mengxu98/thisplot@fe560df455779f1936978372a126f58314f34f72";

/// scop's Harmony (Correct for Sample Differences) runs
/// `check_r("immunogenomics/harmony")`, which replaces a harmony from CRAN
/// or conda with GitHub's newest while the analysis runs, and the running
/// R then fails ("harmony.rdb is corrupt"). Installed from this commit with
/// scop, it is already the GitHub one scop asks for (2.1.0, 2026-11-25).
const HARMONY: &str = "immunogenomics/harmony@7e21bd6629b628099735395f57a47d11f873b2ee";

/// Install the pinned dependencies before the package whose Remotes list
/// would otherwise choose their current GitHub revisions.
pub(super) const SCOP_PINS: &[&str] = &[THISUTILS, THISPLOT, HARMONY, SCOP];

/// The packages Quick Tools uses: `(name, where from, what for)`.
/// The organism packages for gene symbols are large and installed only
/// when wanted (Juanjose, 2026-11-19; `docs/design/gene-symbols-plan.md`), as
/// are the packages of the other enrichment choices (Juanjose, 2026-11-21).
pub const PACKAGES: &[(&str, Source, QuickTool)] = &[
    ("jsonlite", Source::Cran, QuickTool::Plot),
    ("ggplot2", Source::Cran, QuickTool::Plot),
    ("ggrepel", Source::Cran, QuickTool::Plot),
    ("pheatmap", Source::Cran, QuickTool::Plot),
    // Group colours: ggsci's D3 palettes (Juanjose, 2026-11-21).
    ("ggsci", Source::Cran, QuickTool::Plot),
    ("readxl", Source::Cran, QuickTool::Plot),
    ("writexl", Source::Cran, QuickTool::Plot),
    ("svglite", Source::Cran, QuickTool::Plot),
    // It draws the volcano plots.
    ("PubOmixR", Source::Github(PUBOMIXR), QuickTool::Plot),
    ("DESeq2", Source::Bioconductor, QuickTool::Differential),
    ("edgeR", Source::Bioconductor, QuickTool::Differential),
    ("limma", Source::Bioconductor, QuickTool::Differential),
    ("apeglm", Source::Bioconductor, QuickTool::Differential),
    ("sva", Source::Bioconductor, QuickTool::Differential),
    ("RUVSeq", Source::Bioconductor, QuickTool::Differential),
    (
        "clusterProfiler",
        Source::Bioconductor,
        QuickTool::Enrichment,
    ),
    ("tibble", Source::Cran, QuickTool::Enrichment),
    ("patchwork", Source::Cran, QuickTool::Enrichment),
    ("AnnotationDbi", Source::Bioconductor, QuickTool::Symbols),
    ("org.Hs.eg.db", Source::Bioconductor, QuickTool::Symbols),
    ("org.Mm.eg.db", Source::Bioconductor, QuickTool::Symbols),
    ("fgsea", Source::Bioconductor, QuickTool::MoreEnrichment),
    ("ggridges", Source::Cran, QuickTool::MoreEnrichment),
    ("gprofiler2", Source::Cran, QuickTool::MoreEnrichment),
    ("geneset", Source::Cran, QuickTool::MoreEnrichment),
    ("msigdbr", Source::Cran, QuickTool::MoreEnrichment),
    ("Seurat", Source::Cran, QuickTool::SingleCell),
    ("SeuratObject", Source::Cran, QuickTool::SingleCell),
    (
        "thisutils",
        Source::Github(THISUTILS),
        QuickTool::SingleCell,
    ),
    ("thisplot", Source::Github(THISPLOT), QuickTool::SingleCell),
    ("scop", Source::Github(SCOP), QuickTool::SingleCell),
    ("scDblFinder", Source::Bioconductor, QuickTool::SingleCell),
    ("hdf5r", Source::Cran, QuickTool::MoreSingleCell),
    (
        "harmony",
        Source::Github(HARMONY),
        QuickTool::MoreSingleCell,
    ),
    ("speckle", Source::Bioconductor, QuickTool::MoreSingleCell),
    ("enrichit", Source::Cran, QuickTool::MoreSingleCell),
];

/// Where a package of [`PACKAGES`] installs from.
pub fn source_of(name: &str) -> Option<Source> {
    PACKAGES
        .iter()
        .find(|(known, ..)| *known == name)
        .map(|&(_, source, _)| source)
}

/// The pinned `owner/name@commit` a package of [`PACKAGES`] installs
/// from GitHub.
pub fn github_pin(name: &str) -> Option<&'static str> {
    match source_of(name)? {
        Source::Github(repo) => Some(repo),
        _ => None,
    }
}

/// The package of [`PACKAGES`] pinned to `repo`.
pub fn pinned_name(repo: &str) -> Option<&'static str> {
    PACKAGES
        .iter()
        .find(|&&(_, source, _)| matches!(source, Source::Github(pinned) if pinned == repo))
        .map(|&(name, ..)| name)
}

/// One command for both the Agents page and the install job it starts.
pub(crate) fn agent_install(kind: &str) -> Option<(&'static str, &'static str)> {
    match kind {
        "claude" => Some(("native", "curl -fsSL https://claude.ai/install.sh | bash")),
        "codex" if super::install::brew(&Search::from_env()).is_some() => {
            Some(("brew", "brew install --cask codex"))
        }
        "codex" => Some(("npm", "npm install -g @openai/codex")),
        _ => None,
    }
}

/// What is there: the R an R kernel runs (IRkernel before Ark, the newest
/// first), else the newest R found, its packages, the agents (from
/// `ListAgents`' descriptions) and what Sandhill's `record` says it
/// installed.
pub fn readiness(
    search: &Search,
    record_path: &Path,
    agents: Vec<sandhill_proto::AgentInfo>,
) -> QuickReadiness {
    let prefs = super::install::prefs(record_path);
    let own = super::own::readiness(search, record_path, Path::new(&prefs.own_folder));
    let scoped = search.clone().in_own(
        (prefs.mode == Some(sandhill_proto::EnvMode::Own))
            .then(|| PathBuf::from(&prefs.own_folder)),
    );
    let search = &scoped;
    let installed_by_sandhill = record::inspect(record_path, search);
    let installed_by_sandhill: Vec<_> = installed_by_sandhill
        .into_iter()
        .filter(|item| item.kind != record::AGENT_FOLDER)
        .collect();
    let developer_tools = super::own::developer_tools(search);
    let own_r = own.as_ref().and_then(|env| env.r.as_ref());
    let kernel = if let Some(folder) = &search.own {
        own_r.filter(|r| !r.kernel.is_empty()).map(|r| {
            (
                r.kernel.clone(),
                crate::own_env::prefix(folder, "r").join("bin/R"),
            )
        })
    } else {
        r_kernels(search).into_iter().next()
    };
    let r = match &kernel {
        Some((_, program)) => Some(program.clone()),
        None if search.own.is_some() => own_r.map(|r| Path::new(&r.prefix).join("bin/R")),
        None => newest_r(search),
    };
    let r = r.map(|path| {
        let version = if search.own.is_some() {
            own_r.map(|r| r.version.clone())
        } else {
            crate::irkernel::r_version(&path)
        }
        .unwrap_or_default();
        let listed = installed(&path, search);
        (
            QuickR {
                pubomixr: listed.pubomixr(),
                new_enough: new_enough(&version),
                source: source(&path),
                path: path.to_string_lossy().into_owned(),
                version,
                binaries: listed.binaries,
                can_build: developer_tools,
                libraries: listed.libraries,
            },
            listed.packages,
        )
    });
    let installed = r.as_ref().map(|(_, p)| p.clone()).unwrap_or_default();
    let r = r.map(|(r, _)| r);
    let packages = quick_packages(&installed, &installed_by_sandhill);
    let npm = crate::agents::find("npm").is_some();
    let agents = ["claude", "codex"]
        .into_iter()
        .filter_map(|kind| {
            let (how, _) = agent_install(kind)?;
            let info = agents.iter().find(|a| a.kind == kind)?;
            Some(QuickAgent {
                kind: kind.into(),
                name: info.name.clone(),
                path: info.path.clone(),
                version: info.version.clone(),
                install: info.install.clone(),
                installable: how != "npm" || npm,
                by_sandhill: installed_by_sandhill
                    .iter()
                    .any(|i| i.kind == record::AGENT && i.name == kind && i.ours),
            })
        })
        .collect();
    let python = super::python::readiness(search, &super::sources::chosen(record_path));
    let (tools, brew, brew_version) = super::install::readiness_tools(search, python.tool.as_ref());
    QuickReadiness {
        omicverse_report_blocked: true,
        r,
        kernel: kernel.map(|(name, _)| name),
        packages,
        agents,
        installed: installed_by_sandhill,
        python,
        tools,
        brew,
        brew_version,
        prefs,
        own,
        developer_tools,
        interrupted: super::interrupted::list(record_path),
    }
}

/// [`PACKAGES`] as Getting Ready lists them, with where each installs
/// from and the version R found (`installed`: name, version, library). A
/// GitHub package counts as installed whatever its commit: the report
/// states the commit it ran with.
fn quick_packages(
    installed: &[(String, String, String)],
    by_sandhill: &[sandhill_proto::QuickInstalled],
) -> Vec<QuickPackage> {
    PACKAGES
        .iter()
        .map(|&(name, source, tool)| {
            let found = installed.iter().find(|(n, ..)| n == name);
            let version = found.map(|(_, v, _)| v.clone());
            let library = found.map(|(.., l)| l.clone());
            QuickPackage {
                name: name.to_string(),
                source: source.proto(),
                tool,
                by_sandhill: by_sandhill.iter().any(|i| {
                    i.kind == record::R_PACKAGE
                        && i.ours
                        && i.name == name
                        && Some(&i.version) == version.as_ref()
                        && Some(&i.place) == library.as_ref()
                }),
                version,
                library,
            }
        })
        .collect()
}

/// Where an R came from, by where it is installed.
pub(super) fn source(r: &Path) -> RSource {
    let real = std::fs::canonicalize(r).unwrap_or_else(|_| r.to_path_buf());
    let text = real.to_string_lossy();
    if text.starts_with("/Library/Frameworks/R.framework") {
        RSource::Cran
    } else if text.starts_with("/opt/homebrew/")
        || text.starts_with("/usr/local/Cellar/")
        || text.starts_with("/home/linuxbrew/")
    {
        RSource::Homebrew
    } else if real.ancestors().any(|dir| dir.join("conda-meta").is_dir()) {
        RSource::Conda
    } else {
        RSource::Other
    }
}

/// `4.4.0` and later.
fn new_enough(version: &str) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    (major, minor) >= QUICK_R_MIN
}

/// The R kernels on the machine with the R each runs: IRkernel before Ark,
/// newer R first.
fn r_kernels(search: &Search) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(KernelspecInfo, PathBuf)> = kernelspecs::list(search)
        .into_iter()
        .filter(|info| info.language.eq_ignore_ascii_case("r"))
        .filter_map(|info| {
            let dir = kernelspecs::find(search, &info.name)?;
            let program = crate::irkernel::spec_r(&dir.kernelspec, search)?;
            Some((info, program))
        })
        .collect();
    found.sort_by(|(a, _), (b, _)| {
        let irkernel = |i: &KernelspecInfo| i.engine.as_deref() == Some("IRkernel");
        irkernel(b)
            .cmp(&irkernel(a))
            .then_with(|| version_key(&b.version).cmp(&version_key(&a.version)))
    });
    found
        .into_iter()
        .map(|(info, program)| (info.name, program))
        .collect()
}

pub(super) fn version_key(version: &Option<String>) -> Vec<u32> {
    version
        .as_deref()
        .unwrap_or("")
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// The newest R installed, with or without IRkernel.
fn newest_r(search: &Search) -> Option<PathBuf> {
    crate::irkernel::find(search)
        .into_iter()
        .filter(|c| c.how == crate::irkernel::How::Plain)
        .max_by_key(|c| version_key(&Some(c.version.clone())))
        .map(|c| c.r)
}

/// What R said about its packages.
#[derive(Debug, Default, PartialEq)]
struct Listed {
    /// The packages of [`PACKAGES`] it has: name, version, library.
    packages: Vec<(String, String, String)>,
    /// It installs ready-built packages (`.Platform$pkgType` isn't
    /// `source`).
    binaries: bool,
    /// R's libraries, in R's order.
    libraries: Vec<RLibrary>,
}

impl Listed {
    fn pubomixr(&self) -> Option<PubOmixRStatus> {
        if self.libraries.is_empty() {
            return None;
        }
        Some(
            match self.packages.iter().find(|(name, ..)| name == "PubOmixR") {
                None => PubOmixRStatus::Missing,
                Some((_, version, _)) if pubomixr_version(version).is_lt() => {
                    PubOmixRStatus::Older {
                        version: version.clone(),
                    }
                }
                Some((_, version, _)) => PubOmixRStatus::Ready {
                    version: version.clone(),
                },
            },
        )
    }
}

/// Ask R about its library paths and package type. Read package descriptions
/// only after the automatic discovery guard has checked the library path.
fn installed(r: &Path, search: &Search) -> Listed {
    let code = format!(
        "cat('SANDHILL_PKGTYPE\\t', .Platform$pkgType, '\\n', sep = ''); {}",
        crate::irkernel::LIBRARY_PATHS_CODE
    );
    let Some(out) = super::install::probe_in(
        r,
        &["--no-save", "--no-restore", "-s", "-e", &code],
        search.own.as_deref(),
    ) else {
        return Listed::default();
    };
    parse_installed(&out, |path| search.permits(path))
}

fn parse_installed(out: &str, permits: impl Fn(&Path) -> bool) -> Listed {
    let libraries = super::environments::discovered_libraries(out, &permits);
    let packages = PACKAGES
        .iter()
        .filter_map(|&(name, ..)| {
            libraries.iter().find_map(|library| {
                let description =
                    record::r_package_description(Path::new(&library.path), name, &permits)?;
                let version = record::r_field(&description, "Version")?;
                Some((name.to_owned(), version.to_owned(), library.path.clone()))
            })
        })
        .collect();
    let binaries = out.lines().any(|line| {
        line.strip_prefix("SANDHILL_PKGTYPE\t")
            .is_some_and(|kind| !matches!(kind.trim(), "" | "source"))
    });
    Listed {
        packages,
        binaries,
        libraries,
    }
}

/// Whether packages can be built from source here: Apple's developer tools
/// on a Mac (`xcode-select -p` names them), a C compiler elsewhere.
pub(super) fn can_build() -> bool {
    if cfg!(target_os = "macos") {
        Command::new("/usr/bin/xcode-select")
            .arg("-p")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    } else {
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path)
                .any(|dir| dir.join("cc").is_file() || dir.join("gcc").is_file())
        })
    }
}

/// The job that installs Claude Code or Codex with its own command, its
/// output also in `log`, and records it.
pub fn install_agent(
    exe: &Path,
    kind: &str,
    reviewed: Option<&str>,
    log: &Path,
    record_path: &Path,
) -> Result<Launch> {
    let Some((how, command)) = agent_install(kind) else {
        bail!("{kind} isn't an agent Sandhill installs");
    };
    let name = if kind == "claude" {
        "Claude Code"
    } else {
        "Codex"
    };
    if reviewed.is_some_and(|reviewed| reviewed != command) {
        bail!(
            "The way to install {name} changed since you looked (now: {command}). Check it and try again."
        );
    }
    if crate::agents::find(kind).is_some() {
        bail!("it is already installed");
    }
    if how == "npm" && crate::agents::find("npm").is_none() {
        bail!("Codex needs Node.js, which isn't installed");
    }
    let job = super::install::Job::Agent {
        command: command.into(),
        name: kind.into(),
        method: how.into(),
    };
    super::install::launch(exe, record_path, job, log, &format!("Install {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r_versions_from_4_4_are_new_enough() {
        assert!(new_enough("4.4.0"));
        assert!(new_enough("4.6.2"));
        assert!(new_enough("5.0.1"));
        assert!(!new_enough("4.3.3"));
        assert!(!new_enough(""));
    }

    #[test]
    fn readiness_reads_packages_only_in_allowed_libraries() {
        let temp = tempfile::tempdir().unwrap();
        let allowed = temp.path().join("allowed");
        let guarded = temp.path().join("guarded");
        for (library, name, version) in [
            (&allowed, "ggplot2", "4.0.3"),
            (&guarded, "readxl", "1.4.5"),
        ] {
            let package = library.join(name);
            std::fs::create_dir_all(&package).unwrap();
            std::fs::write(
                package.join("DESCRIPTION"),
                format!("Package: {name}\nVersion: {version}\nBuilt: R 4.6.2; ; ; unix\n"),
            )
            .unwrap();
        }
        let out = format!(
            "Loading profile\nSANDHILL_PKGTYPE\tmac.binary.big-sur-arm64\nSANDHILL_LIBPATH\t{}\tno\t0\nSANDHILL_LIBPATH\t{}\tno\t0\n",
            guarded.display(),
            allowed.display(),
        );
        let listed = parse_installed(&out, |path| !path.starts_with(&guarded));
        assert!(listed.binaries);
        assert_eq!(listed.libraries.len(), 1);
        assert_eq!(listed.libraries[0].packages, 1);
        assert_eq!(
            listed.packages,
            [(
                "ggplot2".into(),
                "4.0.3".into(),
                allowed.display().to_string()
            )]
        );
        assert!(!parse_installed("SANDHILL_PKGTYPE\tsource\n", |_| true).binaries);
    }

    #[test]
    fn pubomixr_status_follows_the_selected_rs_library_order() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("second");
        for lib in [&first, &second] {
            std::fs::create_dir_all(lib.join("PubOmixR")).unwrap();
        }
        let output = format!(
            "SANDHILL_LIBPATH\t{}\tyes\t0\nSANDHILL_LIBPATH\t{}\tyes\t0\n",
            first.display(),
            second.display()
        );
        let status = || parse_installed(&output, |_| true).pubomixr().unwrap();
        assert_eq!(status(), PubOmixRStatus::Missing);
        for (lib, version, ready) in [
            (&second, "0.2.0", true),
            (&first, "0.1.0", false),
            (&first, "0.2", true),
            (&first, "0.10.0", true),
        ] {
            std::fs::write(
                lib.join("PubOmixR/DESCRIPTION"),
                format!("Package: PubOmixR\nVersion: {version}\nBuilt: R 4.6.2; ; ; unix\n"),
            )
            .unwrap();
            let version = version.into();
            assert_eq!(
                status(),
                if ready {
                    PubOmixRStatus::Ready { version }
                } else {
                    PubOmixRStatus::Older { version }
                }
            );
        }
        assert_eq!(Listed::default().pubomixr(), None);
    }

    #[test]
    fn only_supported_agents_can_be_installed() {
        let record = Path::new("/tmp/record.tsv");
        let err = install_agent(
            Path::new("/sandhilld"),
            "pi",
            None,
            Path::new("/tmp/x.log"),
            record,
        )
        .unwrap_err();
        assert!(err.to_string().contains("isn't an agent Sandhill installs"));
    }

    #[test]
    fn agent_install_requires_review_when_the_command_changed() {
        let err = install_agent(
            Path::new("/sandhilld"),
            "claude",
            Some("old command"),
            Path::new("/not-run/install.log"),
            Path::new("/not-run/record.tsv"),
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "The way to install Claude Code changed since you looked (now: curl -fsSL https://claude.ai/install.sh | bash). Check it and try again."
        );
    }

    #[test]
    fn r_sources_are_read_from_where_r_is() {
        assert_eq!(
            source(Path::new("/Library/Frameworks/R.framework/Resources/bin/R")),
            RSource::Cran
        );
        assert_eq!(source(Path::new("/opt/homebrew/bin/R")), RSource::Homebrew);
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("conda-meta")).unwrap();
        std::fs::create_dir_all(dir.path().join("bin")).unwrap();
        assert_eq!(source(&dir.path().join("bin/R")), RSource::Conda);
        assert_eq!(source(Path::new("/usr/bin/R")), RSource::Other);
    }

    #[test]
    fn getting_ready_lists_each_package_with_where_it_installs_from() {
        let library = "/opt/homebrew/lib/R/4.6/site-library".to_string();
        let installed = vec![
            ("PubOmixR".to_string(), "0.1.0".to_string(), library.clone()),
            ("fgsea".to_string(), "1.38.0".to_string(), library.clone()),
        ];
        let packages = quick_packages(&installed, &[]);
        let find = |name: &str| packages.iter().find(|p| p.name == name).unwrap();
        // Installed whatever its commit; installed from its pinned commit.
        let pubomixr = find("PubOmixR");
        assert_eq!(pubomixr.version.as_deref(), Some("0.1.0"));
        assert_eq!(pubomixr.library.as_deref(), Some(library.as_str()));
        assert_eq!(pubomixr.tool, QuickTool::Plot);
        assert_eq!(
            pubomixr.source,
            QuickPackageSource::Github {
                repo: "vascbio/PubOmixR@1e7a62d436b5a05e06d41926a9e14e6f94997f47".into()
            }
        );
        for (name, source, tool) in [
            (
                "clusterProfiler",
                QuickPackageSource::Bioconductor,
                QuickTool::Enrichment,
            ),
            ("tibble", QuickPackageSource::Cran, QuickTool::Enrichment),
            ("patchwork", QuickPackageSource::Cran, QuickTool::Enrichment),
            (
                "fgsea",
                QuickPackageSource::Bioconductor,
                QuickTool::MoreEnrichment,
            ),
            (
                "ggridges",
                QuickPackageSource::Cran,
                QuickTool::MoreEnrichment,
            ),
            (
                "gprofiler2",
                QuickPackageSource::Cran,
                QuickTool::MoreEnrichment,
            ),
            (
                "geneset",
                QuickPackageSource::Cran,
                QuickTool::MoreEnrichment,
            ),
            (
                "msigdbr",
                QuickPackageSource::Cran,
                QuickTool::MoreEnrichment,
            ),
            (
                "DESeq2",
                QuickPackageSource::Bioconductor,
                QuickTool::Differential,
            ),
            ("Seurat", QuickPackageSource::Cran, QuickTool::SingleCell),
            (
                "SeuratObject",
                QuickPackageSource::Cran,
                QuickTool::SingleCell,
            ),
            ("hdf5r", QuickPackageSource::Cran, QuickTool::MoreSingleCell),
            (
                "scDblFinder",
                QuickPackageSource::Bioconductor,
                QuickTool::SingleCell,
            ),
            (
                "speckle",
                QuickPackageSource::Bioconductor,
                QuickTool::MoreSingleCell,
            ),
            (
                "harmony",
                QuickPackageSource::Github {
                    repo: HARMONY.into(),
                },
                QuickTool::MoreSingleCell,
            ),
        ] {
            let package = find(name);
            assert_eq!((&package.source, package.tool), (&source, tool), "{name}");
        }
        assert!(find("fgsea").version.is_some());
        assert!(find("ggridges").version.is_none());
        assert_eq!(github_pin("PubOmixR"), Some(PUBOMIXR));
        assert_eq!(pinned_name(PUBOMIXR), Some("PubOmixR"));
        for (&pin, name) in SCOP_PINS
            .iter()
            .zip(["thisutils", "thisplot", "harmony", "scop"])
        {
            assert_eq!(github_pin(name), Some(pin));
            assert_eq!(pinned_name(pin), Some(name));
            assert!(matches!(
                find(name).tool,
                QuickTool::SingleCell | QuickTool::MoreSingleCell
            ));
        }
        assert_eq!(github_pin("ggplot2"), None);
    }
}
