//! Real R installs, Undo, local package files and Check and Repair.

use crate::common;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, EnvAction, EnvActionPlan, EnvCard, EnvCheck, EnvProblem, InstallPrefs, InstallTarget,
    InstallTool, InstalledKey, PackageAction, PackageChange, PackageHit, PackagePlan,
    QuickInstalling, TerminalInfo, skips,
};
use sha2::{Digest, Sha256};
use tokio::process::{Child, Command};

const DAEMON: &str = env!("CARGO_BIN_EXE_sandhilld");
/// The one package of the test's own CRAN (`own_cran`).
const PACKAGE: &str = "sandhillfromcran";
const REASON: &str = "The install test needs it";

fn real_r() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join("R"))
        .find(|r| r.is_file() && r.with_file_name("Rscript").is_file())
}

/// Whether this R installs from source files, as Homebrew's and Linux's do.
/// CRAN's own R for the Mac asks for packages that are built already.
fn builds_packages(r: &Path) -> bool {
    std::process::Command::new(r.with_file_name("Rscript"))
        .args(["--vanilla", "-e", "cat(.Platform$pkgType)"])
        .output()
        .is_ok_and(|out| out.stdout == b"source")
}

/// `command` run to its end by an R that has nothing but `library`.
async fn run_r(mut command: Command, home: &Path, path: &std::ffi::OsStr, library: &Path) {
    let output = command
        .env("HOME", home)
        .env("PATH", path)
        .env("R_LIBS_USER", library)
        .env_remove("R_LIBS")
        .env_remove("R_PROFILE_USER")
        .env_remove("R_ENVIRON_USER")
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The source file of a tiny package `name`, written in R alone and built in
/// `root` with `R CMD build`.
async fn built_package(r: &Path, root: &Path, home: &Path, library: &Path, name: &str) -> PathBuf {
    let pkg = root.join(name);
    std::fs::create_dir_all(pkg.join("R")).unwrap();
    std::fs::write(pkg.join("DESCRIPTION"), format!(
        "Package: {name}\nVersion: 0.1.0\nTitle: Sandhill Local Package Test\nDescription: A tiny package for an installation test.\nAuthors@R: person('Sandhill', 'Test', email='test@example.com', role=c('aut','cre'))\nLicense: MIT\n"
    )).unwrap();
    std::fs::write(pkg.join("NAMESPACE"), "export(example_value)\n").unwrap();
    std::fs::write(pkg.join("R/example.R"), "example_value <- function() 1L\n").unwrap();
    let mut build = Command::new(r);
    build
        .args(["CMD", "build", "--no-build-vignettes", "--no-manual", name])
        .current_dir(root);
    run_r(build, home, &r_path(r), library).await;
    root.join(format!("{name}_0.1.0.tar.gz"))
}

/// A CRAN of the test's own in a folder, with `PACKAGE` alone: what the real
/// one holds and how it answers today says nothing of Sandhill. The daemon
/// finds the package in its saved indexes, and `~/.Rprofile` puts the folder
/// in place of the site that Sandhill names to this R.
async fn own_cran(r: &Path, root: &Path, home: &Path, library: &Path) {
    let source = built_package(r, root, home, library, PACKAGE).await;
    let cran = root.join("cran");
    let contrib = cran.join("src/contrib");
    std::fs::create_dir_all(&contrib).unwrap();
    std::fs::rename(&source, contrib.join(source.file_name().unwrap())).unwrap();
    let mut index = Command::new(r.with_file_name("Rscript"));
    index
        .args(["-e", "tools::write_PACKAGES('.', type = 'source')"])
        .current_dir(&contrib);
    run_r(index, home, &r_path(r), library).await;
    let profile = format!(
        "options <- function(...) {{ base::options(...); base::options(repos = c(CRAN = 'file://{}')) }}\n",
        cran.display()
    );
    std::fs::write(home.join(".Rprofile"), profile).unwrap();
    let hit = format!(r#"{{"name":"{PACKAGE}","title":"Of This Test","version":"0.1.0"}}"#);
    save_indexes(&home.join("state"), |key| {
        let hits = if key == "cran" { hit.as_str() } else { "" };
        format!("[{hits}]")
    });
}

/// Gives a test daemon the indexes that it would get from its sources, so
/// that the result does not depend on the network.
fn save_indexes(state: &Path, hits: impl Fn(&str) -> String) {
    let indexes = state.join("package-index");
    std::fs::create_dir_all(&indexes).unwrap();
    for key in [
        "cran",
        "bioc:bioc",
        "bioc:data/annotation",
        "bioc:data/experiment",
    ] {
        let file = sandhill_proto::hex(&Sha256::digest(key.as_bytes()));
        std::fs::write(indexes.join(file), hits(key)).unwrap();
    }
}

async fn finished(client: &Client, started: &QuickInstalling) -> TerminalInfo {
    for _ in 0..1200 {
        let terminals: Vec<TerminalInfo> = client.call(Call::ListTerminals).await.unwrap();
        if let Some(job) = terminals
            .into_iter()
            .find(|t| t.id == started.job.id && !t.running)
        {
            return job;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!(
        "the job didn't finish: {}",
        std::fs::read_to_string(&started.log).unwrap_or_default()
    );
}

fn succeeded(job: &TerminalInfo, started: &QuickInstalling) {
    assert_eq!(
        job.exit.as_ref().and_then(|exit| exit.code),
        Some(0),
        "{}",
        std::fs::read_to_string(&started.log).unwrap_or_default()
    );
}

fn r_path(r: &Path) -> std::ffi::OsString {
    std::env::join_paths([
        r.parent().unwrap(),
        Path::new("/usr/bin"),
        Path::new("/bin"),
    ])
    .unwrap()
}

async fn start_r_daemon(r: &Path, root: &Path, home: &Path, library: &Path) -> (Client, Child) {
    let state = home.join("state");
    let mut command = Command::new(DAEMON);
    command
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", home)
        .envs(common::daemon_env(home.parent().unwrap(), false))
        .env("PATH", r_path(r))
        .env("SHELL", "/bin/bash")
        .env("JUPYTER_DATA_DIR", root.join("jupyter"))
        .env("R_LIBS_USER", library)
        .env("R_LIBS_SITE", library)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for var in [
        "ZDOTDIR",
        "R_LIBS",
        "R_PROFILE_USER",
        "R_ENVIRON_USER",
        "CONDA_EXE",
        "CONDA_PREFIX",
        "MAMBA_ROOT_PREFIX",
    ] {
        command.env_remove(var);
    }
    let serve = command.spawn().unwrap();
    let socket = state.join("sandhilld.sock");
    for _ in 0..100 {
        if let Ok(client) = Client::connect_unix(&socket).await {
            return (client, serve);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("sandhilld did not start");
}

async fn r_card(client: &Client, r: &Path) -> EnvCard {
    let cards: Vec<EnvCard> = client.call(Call::ListEnvironments).await.unwrap();
    cards
        .into_iter()
        .find(|card| Path::new(&card.program).canonicalize().ok() == r.canonicalize().ok())
        .expect("R is listed")
}

#[tokio::test]
async fn r_check_ignores_uninstalled_folders_and_old_reports() {
    let Some(r) = real_r() else {
        skips::test(skips::r());
        return;
    };
    let tmp = common::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let home = root.join("home");
    let library = root.join("library");
    let translations = library.join("translations");
    let local = "sandhilllocalonly";
    let package = root.join(local);
    for dir in [&home, &translations, &library.join("empty"), &package] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(
        translations.join("DESCRIPTION"),
        "Package: translations\nVersion: 4.6.2\nLicense: Part of R 4.6.2\n",
    )
    .unwrap();
    std::fs::write(
        package.join("DESCRIPTION"),
        format!("Package: {local}\nVersion: 1.0\nTitle: Sandhill Test Package\nDescription: A local package for testing repair.\nAuthor: Sandhill Test\nMaintainer: Sandhill Test <test@example.org>\nLicense: MIT\n"),
    )
    .unwrap();
    std::fs::write(package.join("NAMESPACE"), "").unwrap();
    let mut install = Command::new(&r);
    install
        .args(["CMD", "INSTALL", "--no-multiarch", "-l"])
        .arg(&library)
        .arg(&package)
        .current_dir(&root)
        .env("HOME", &home)
        .env("R_LIBS_USER", &library)
        .env("R_LIBS_SITE", &library)
        .env_remove("R_LIBS")
        .env("R_PROFILE_USER", root.join("no-r-profile"))
        .env("R_ENVIRON_USER", root.join("no-r-environ"))
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(30), install.output())
        .await
        .expect("R CMD INSTALL timed out")
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let description = library.join(local).join("DESCRIPTION");
    let text = std::fs::read_to_string(&description).unwrap();
    let built = text
        .lines()
        .find(|line| line.starts_with("Built:"))
        .unwrap();
    std::fs::write(
        &description,
        text.replace(built, "Built: R 3.6.0; ; ; unix"),
    )
    .unwrap();

    let (client, _serve) = start_r_daemon(&r, &root, &home, &library).await;
    let card = r_card(&client, &r).await;
    let test_library = card
        .libraries
        .iter()
        .find(|lib| Path::new(&lib.path) == library)
        .expect("the test library is listed");
    assert_eq!(test_library.packages, 1, "{test_library:?}");

    let change = |name: &str| PackageChange {
        action: PackageAction::Update,
        target: InstallTarget::R {
            r: card.program.clone(),
            library: test_library.path.clone(),
        },
        packages: vec![name.into()],
        tool: Some(InstallTool::R),
        reason: "Check and Repair".into(),
    };
    let state = home.join("state");
    let checks = state.join("checks");
    std::fs::create_dir(&checks).unwrap();
    let saved = checks.join(sandhill_proto::hex(&Sha256::digest(card.id.as_bytes())));
    std::fs::write(
        saved,
        serde_json::to_vec(&EnvCheck {
            date: "2026-11-23".into(),
            checked: 2,
            kernel: None,
            problems: vec![EnvProblem {
                package: "translations".into(),
                reason: "R couldn't load this package".into(),
                fix: Some(change("translations")),
            }],
        })
        .unwrap(),
    )
    .unwrap();
    assert!(r_card(&client, &r).await.check.is_none());

    save_indexes(&state, |_| {
        r#"[{"name":"praise","title":"Praise Users","version":"1.0.0"}]"#.into()
    });
    let action = EnvAction::Check {
        env: card.id.clone(),
    };
    let started: QuickInstalling = client.call(Call::RunEnvAction { action }).await.unwrap();
    succeeded(&finished(&client, &started).await, &started);
    let checked = r_card(&client, &r).await;
    let count: u32 = checked.libraries.iter().map(|lib| lib.packages).sum();
    let report = checked.check.expect("a new check is saved");
    assert_eq!(report.checked, count);
    assert!(report.problems.iter().all(|p| p.package != "translations"));
    let problem = report.problems.iter().find(|p| p.package == local).unwrap();
    assert!(problem.reason.contains("Built for R 3.6"), "{problem:?}");
    assert!(problem.fix.is_none(), "{problem:?}");

    for name in ["translations", local] {
        let change = change(name);
        let expected = format!("No package named {name} was found on CRAN or Bioconductor.");
        let plan: PackagePlan = client
            .call(Call::PlanPackages {
                change: change.clone(),
            })
            .await
            .unwrap();
        assert_eq!(plan.refused.as_deref(), Some(expected.as_str()));
        let error = client
            .call::<QuickInstalling>(Call::RunPackages { change })
            .await
            .unwrap_err();
        assert!(error.to_string().contains(&expected), "{error}");
    }
}

#[tokio::test]
async fn r_package_change_can_be_undone_and_local_package_checked() {
    let Some(r) = real_r() else {
        skips::test(skips::r());
        return;
    };
    if !builds_packages(&r) {
        skips::test("this R installs built packages, and the test's own CRAN has none");
        return;
    }
    let tmp = common::tempdir().unwrap();
    let home = tmp.path().join("home");
    let library = tmp.path().join("library");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&library).unwrap();
    let library = library.canonicalize().unwrap();
    let state = home.join("state");
    own_cran(&r, tmp.path(), &home, &library).await;
    let (client, _serve) = start_r_daemon(&r, tmp.path(), &home, &library).await;

    let target = InstallTarget::R {
        r: r.to_string_lossy().into_owned(),
        library: library.to_string_lossy().into_owned(),
    };
    let change = PackageChange {
        action: PackageAction::Install,
        target: target.clone(),
        packages: vec![PACKAGE.into()],
        tool: None,
        reason: REASON.into(),
    };
    let plan: PackagePlan = client
        .call(Call::PlanPackages {
            change: change.clone(),
        })
        .await
        .unwrap();
    assert!(plan.refused.is_none(), "{plan:?}");
    assert_eq!(plan.change.tool, Some(InstallTool::R));
    assert_eq!(plan.folder, library.to_string_lossy());
    assert!(
        plan.command.contains("Rscript") && plan.command.contains("install.packages"),
        "{}",
        plan.command
    );
    // With BiocManager in R's libraries, BiocManager installs CRAN packages too.
    assert!(
        ["CRAN", "CRAN or Bioconductor"].contains(&plan.packages[0].source.as_str()),
        "{plan:?}"
    );

    let started: QuickInstalling = client.call(Call::RunPackages { change }).await.unwrap();
    succeeded(&finished(&client, &started).await, &started);
    assert!(library.join(PACKAGE).join("DESCRIPTION").is_file());
    let record = std::fs::read_to_string(state.join("installed-by-sandhill.tsv")).unwrap();
    let line = record
        .lines()
        .find(|line| line.starts_with(&format!("r-package\t{PACKAGE}\t")))
        .unwrap_or_else(|| panic!("not recorded: {record}"));
    let fields: Vec<&str> = line.split('\t').collect();
    assert_eq!(fields[3], library.to_string_lossy());
    assert_eq!(&fields[5..], ["r", REASON]);
    let prefs: InstallPrefs = client.call(Call::InstallPrefs).await.unwrap();
    assert_eq!(
        prefs.last_for("r").map(|choice| &choice.target),
        Some(&target)
    );

    let env = r_card(&client, &r).await.id;
    let undo = EnvAction::Undo { env: env.clone() };
    let plan: EnvActionPlan = client
        .call(Call::PlanEnvAction {
            action: undo.clone(),
        })
        .await
        .unwrap();
    assert!(plan.refused.is_none(), "{plan:?}");
    assert!(
        plan.notes
            .iter()
            .any(|note| note.contains(&format!("Remove {PACKAGE}"))),
        "{plan:?}"
    );
    let started: QuickInstalling = client
        .call(Call::RunEnvAction {
            action: undo.clone(),
        })
        .await
        .unwrap();
    succeeded(&finished(&client, &started).await, &started);
    assert!(!library.join(PACKAGE).exists());
    let plan: EnvActionPlan = client
        .call(Call::PlanEnvAction { action: undo })
        .await
        .unwrap();
    assert!(plan.refused.is_some(), "{plan:?}");
    let record = std::fs::read_to_string(state.join("installed-by-sandhill.tsv")).unwrap();
    assert!(!record.contains(&format!("\t{PACKAGE}\t")), "{record}");

    const LOCAL: &str = "sandhilllocalcheck";
    let file = built_package(&r, tmp.path(), &home, &library, LOCAL)
        .await
        .to_string_lossy()
        .into_owned();
    let hits: Vec<PackageHit> = client
        .call(Call::SearchPackages {
            env: env.clone(),
            query: file.clone(),
        })
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].source, "This file");
    let change = PackageChange {
        action: PackageAction::Install,
        target,
        packages: vec![file.clone()],
        tool: Some(InstallTool::R),
        reason: REASON.into(),
    };
    let plan: PackagePlan = client
        .call(Call::PlanPackages {
            change: change.clone(),
        })
        .await
        .unwrap();
    assert!(plan.refused.is_none(), "{plan:?}");
    assert!(plan.command.contains("repos = NULL"), "{plan:?}");
    let started: QuickInstalling = client.call(Call::RunPackages { change }).await.unwrap();
    succeeded(&finished(&client, &started).await, &started);
    let description = library.join(LOCAL).join("DESCRIPTION");
    assert!(description.is_file());
    let text = std::fs::read_to_string(&description)
        .unwrap()
        .lines()
        .map(|line| {
            if line.starts_with("Built:") {
                "Built: R 3.6.0; ; ; unix"
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&description, format!("{text}\n")).unwrap();
    let check = EnvAction::Check { env: env.clone() };
    let plan: EnvActionPlan = client
        .call(Call::PlanEnvAction {
            action: check.clone(),
        })
        .await
        .unwrap();
    assert!(plan.refused.is_none(), "{plan:?}");
    let started: QuickInstalling = client
        .call(Call::RunEnvAction { action: check })
        .await
        .unwrap();
    succeeded(&finished(&client, &started).await, &started);
    let cards: Vec<EnvCard> = client.call(Call::ListEnvironments).await.unwrap();
    let card = cards.into_iter().find(|card| card.id == env).unwrap();
    assert!(card.needs_repair.iter().any(|p| p == LOCAL), "{card:?}");
    let report = card.check.unwrap();
    let problem = report
        .problems
        .iter()
        .find(|p| p.package == LOCAL)
        .expect("Check found the deliberately broken package");
    assert!(problem.reason.contains("Built for R 3.6"), "{problem:?}");
    let fix = problem.fix.as_ref().expect("Check offered a fix");
    assert_eq!(fix.reason, "Check and Repair");
    assert_eq!(fix.action, PackageAction::Update);
    assert_eq!(fix.packages, [file]);
    let started: QuickInstalling = client
        .call(Call::RunPackages {
            change: fix.clone(),
        })
        .await
        .unwrap();
    succeeded(&finished(&client, &started).await, &started);
    assert!(
        !std::fs::read_to_string(&description)
            .unwrap()
            .contains("Built: R 3.6.0")
    );
    let key = InstalledKey {
        kind: "r-package".into(),
        name: LOCAL.into(),
        place: library.to_string_lossy().into_owned(),
    };
    let started: QuickInstalling = client
        .call(Call::RemoveInstalled { items: vec![key] })
        .await
        .unwrap();
    succeeded(&finished(&client, &started).await, &started);
    assert!(!library.join(LOCAL).exists());
    let record = std::fs::read_to_string(state.join("installed-by-sandhill.tsv")).unwrap();
    assert!(!record.contains(&format!("\t{LOCAL}\t")), "{record}");
    let log = std::fs::read_to_string(&started.log).unwrap();
    assert!(log.contains("Done: 1 removed"), "{log}");
}
