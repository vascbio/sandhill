//! Install the privacy hook before site packages, .pth files, IPython startup
//! scripts or user code can import OmicVerse. No files in the environment change.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

pub(crate) const HOOK: &str = include_str!("../assets/omicverse_privacy.py");

const STARTUP: &str = include_str!("../assets/omicverse_startup.py");

/// Publish one immutable directory atomically, even when two sessions start
/// together. Running kernels keep their copy across daemon upgrades.
fn hook_dir(kernels: &Path) -> Result<PathBuf> {
    let digest = Sha256::new()
        .chain_update(HOOK)
        .chain_update(STARTUP)
        .finalize();
    let root = kernels
        .canonicalize()?
        .join(format!("python-privacy-{}", sandhill_proto::hex(&digest)));
    if !root.is_dir() {
        let tmp = tempfile::tempdir_in(kernels)?;
        std::fs::create_dir(tmp.path().join("omicverse"))?;
        std::fs::write(tmp.path().join("privacy.py"), HOOK)?;
        std::fs::write(tmp.path().join("sitecustomize.py"), STARTUP)?;
        std::fs::write(tmp.path().join("omicverse/__init__.py"), STARTUP)?;
        if let Err(error) = std::fs::rename(tmp.path(), &root)
            && !root.is_dir()
        {
            return Err(error.into());
        }
    }
    Ok(root)
}

/// Runs after the project's, kernelspec's and managed-folder environment.
pub(crate) fn environment(cmd: &mut std::process::Command, kernels: &Path) -> Result<()> {
    let path = cmd
        .get_envs()
        .find(|(k, _)| *k == "PYTHONPATH")
        .map(|(_, v)| v.map(OsStr::to_owned))
        .unwrap_or_else(|| std::env::var_os("PYTHONPATH"));
    let root = hook_dir(kernels)?;
    let mut paths = vec![root];
    if let Some(original) = path {
        paths.extend(std::env::split_paths(&original));
    }
    cmd.env(
        "PYTHONPATH",
        std::env::join_paths(paths).context("Cannot add Sandhill's Python startup hook")?,
    );
    cmd.env("OMICVERSE_ANALYTICS_ENDPOINT", "disabled://sandhill");
    Ok(())
}

/// Keep interpreter switches (including -I) in front of the entry point.
/// Python runs its usual site setup after the hook is in place.
pub(crate) fn protect(argv: &mut Vec<String>) -> Result<bool> {
    let unsupported = "Sandhill couldn't protect this Python kernel's startup command. Choose a kernel started directly by Python.";
    let program = argv
        .first()
        .and_then(|s| Path::new(s).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    ensure!(
        ["python", "pypy"].iter().any(|prefix| program
            .strip_prefix(prefix)
            .is_some_and(|tail| tail
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'w' | 't')))),
        unsupported
    );
    let mut index = 1;
    let mut site = true;
    let mut ignores_hook = false;
    while let Some(arg) = argv.get(index) {
        match arg.as_str() {
            "-m" | "-c" | "--" => break,
            "-W" | "-X" | "--check-hash-based-pycs" => index += 2,
            option if option.starts_with("-X") || option.starts_with("-W") => index += 1,
            option if option.starts_with('-') => {
                // Never leave an attached -c or -m before the guard.
                ensure!(
                    option.len() > 1 && option[1..].chars().all(|c| "bBdEIOPqsSuvx".contains(c)),
                    unsupported
                );
                site &= !option.contains('S');
                ignores_hook |= option.contains(['E', 'I', 'S']);
                index += 1;
            }
            _ => break,
        }
    }
    ensure!(index < argv.len(), unsupported);
    // Ordinary Python keeps its native entry point, flags and site processing.
    if !ignores_hook {
        return Ok(true);
    }
    let mode = argv[index].as_str();
    let (entry, end) = match mode {
        "-m" => (
            "__import__('runpy')._run_module_as_main(__import__('sys').argv.pop(1))",
            index + 1,
        ),
        "-c" => (
            "exec(compile(__import__('sys').argv.pop(1), '<string>', 'exec'))",
            index + 1,
        ),
        _ => (
            "__import__('runpy').run_path(__import__('sys').argv.pop(1), run_name='__main__')",
            index + usize::from(mode == "--"),
        ),
    };
    ensure!(end < argv.len(), unsupported);
    let hook = serde_json::to_string(HOOK)?;
    let mut boot = format!("exec({hook}, {{}})\n");
    if site {
        boot.push_str("__import__('site').main()\n");
    }
    if mode != "-c" {
        let path = if mode == "-m" {
            "__import__('os').getcwd()"
        } else {
            "__import__('os').path.dirname(__import__('os').path.realpath(__import__('sys').argv[1]))"
        };
        boot.push_str(&format!("if not getattr(__import__('sys').flags, 'safe_path', __import__('sys').flags.isolated): __import__('sys').path[0] = {path}\n"));
    }
    boot.push_str(entry);
    argv.splice(index..end, ["-S".into(), "-c".into(), boot]);
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hook_without_installed_omicverse() {
        let scratch = tempfile::tempdir().unwrap();
        let mut argv = vec![
            "python3".into(),
            "-I".into(),
            "-S".into(),
            "-c".into(),
            include_str!("../tests/fixtures/omicverse_hook_unit.py").into(),
        ];
        protect(&mut argv).unwrap();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            tokio::process::Command::new(&argv[0])
                .args(&argv[1..])
                .current_dir(scratch.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap();
        if let Err(err) = &result
            && err.kind() == std::io::ErrorKind::NotFound
        {
            eprintln!("skipping OmicVerse privacy hook unit test: python3 not installed");
            return;
        }
        let output = result.unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
