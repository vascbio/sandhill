//! Finds the container system in the login shell the run will use, as in
//! the person's Terminal (modules and start-up files included). Sandhill
//! never installs, sets up or changes a container system.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sandhill_proto::{PipelineContainer, PipelineContainerKind as Kind, PipelineContainers};

/// Prints one tab-separated line per system found: its name, path, first
/// line of its version and whether this account may use it. Docker is
/// usable only when `docker info` works without `sudo`.
const PROBE: &str = r#"for tool in apptainer singularity docker podman; do
  found=$(command -v "$tool" 2>/dev/null) || continue
  case "$tool" in
    docker)
      version=$(docker version --format '{{.Client.Version}}' 2>/dev/null | head -n 1)
      if docker info --format '{{.ServerVersion}}' >/dev/null 2>&1; then usable=yes; else usable=no; fi ;;
    podman)
      version=$(podman --version 2>/dev/null | head -n 1); usable=no ;;
    *)
      version=$("$tool" --version 2>/dev/null | head -n 1); usable=yes ;;
  esac
  printf 'SANDHILL_CONTAINER\t%s\t%s\t%s\t%s\n' "$tool" "$found" "$version" "$usable"
done
"#;

/// The line the review shows when nothing usable was found.
pub(crate) const ADMINISTRATOR: &str = "The full pipeline needs Apptainer, Singularity or Docker on this server. Its administrator can install one.";

/// Finds the systems through the user's login shell, started as an
/// interactive one as jobs are, so the same modules and start-up files apply.
pub(crate) fn find() -> PipelineContainers {
    let mut command = Command::new(crate::jobs::login_shell());
    command.args(["-l", "-i", "-c"]);
    probe(command)
}

fn probe(mut command: Command) -> PipelineContainers {
    command
        .arg(PROBE)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let output = run(command, Duration::from_secs(30)).unwrap_or_default();
    choose(parse(&output))
}

fn run(mut command: Command, limit: Duration) -> Option<String> {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                // A start-up file waiting on something: give up, quietly.
                // SAFETY: signalling the probe's own process group.
                unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
                let _ = child.wait();
                break;
            }
        }
    }
    reader.join().ok()
}

fn parse(output: &str) -> Vec<PipelineContainer> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.trim_end_matches('\r').split('\t');
            if fields.next()? != "SANDHILL_CONTAINER" {
                return None;
            }
            let kind = match fields.next()? {
                "apptainer" => Kind::Apptainer,
                "singularity" => Kind::Singularity,
                "docker" => Kind::Docker,
                "podman" => Kind::Podman,
                _ => return None,
            };
            let path = fields.next()?.to_owned();
            let version = fields
                .next()
                .and_then(|text| text.split_whitespace().last())
                .map(|word| word.trim_start_matches('v').to_owned())
                .filter(|word| word.chars().next().is_some_and(|c| c.is_ascii_digit()));
            let usable = fields.next() == Some("yes");
            let note = match (kind, usable) {
                (Kind::Docker, false) => Some(
                    "Docker is here, but this account may not use it. Sandhill never asks for the docker group, which grants root-level privileges."
                        .to_owned(),
                ),
                (Kind::Podman, _) => Some(
                    "Podman needs entries only an administrator adds, so Sandhill doesn't use it."
                        .to_owned(),
                ),
                _ => None,
            };
            Some(PipelineContainer {
                kind,
                version,
                path,
                usable: usable && kind != Kind::Podman,
                note,
            })
        })
        .collect()
}

/// Apptainer or Singularity first: they run as the person and their images
/// are plain files Sandhill keeps. Docker second, if this account may use it.
pub(crate) fn choose(found: Vec<PipelineContainer>) -> PipelineContainers {
    let chosen = [Kind::Apptainer, Kind::Singularity, Kind::Docker]
        .into_iter()
        .find_map(|kind| {
            found
                .iter()
                .find(|system| system.kind == kind && system.usable)
                .cloned()
        });
    PipelineContainers {
        problem: chosen.is_none().then(|| ADMINISTRATOR.to_owned()),
        chosen,
        found,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    fn tool(folder: &Path, name: &str, script: &str) {
        let path = folder.join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn found(folder: &Path) -> PipelineContainers {
        let mut command = Command::new("/bin/sh");
        command.env_clear().env("PATH", folder).arg("-c");
        probe(command)
    }

    #[test]
    fn apptainer_comes_first_and_docker_needs_permission() {
        let dir = crate::quick::test_common::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        // The probe only calls head to get the first line of a version.
        tool(
            &bin,
            "head",
            r#"IFS= read -r line && printf '%s\n' "$line""#,
        );
        let missing = found(&bin);
        assert!(missing.found.is_empty(), "{:?}", missing.found);
        assert_eq!(missing.problem.as_deref(), Some(ADMINISTRATOR));

        tool(
            &bin,
            "docker",
            r#"case "$1" in version) echo 27.3.1;; info) echo "permission denied" >&2; exit 1;; esac"#,
        );
        tool(&bin, "podman", "echo 'podman version 5.2.0'");
        let none = found(&bin);
        assert!(none.chosen.is_none());
        assert_eq!(none.problem.as_deref(), Some(ADMINISTRATOR));
        let docker = none.found.iter().find(|s| s.kind == Kind::Docker).unwrap();
        assert!(!docker.usable && docker.note.as_ref().unwrap().contains("docker group"));
        assert_eq!(docker.version.as_deref(), Some("27.3.1"));
        assert!(
            none.found
                .iter()
                .any(|s| s.kind == Kind::Podman && !s.usable)
        );

        tool(
            &bin,
            "docker",
            r#"case "$1" in version) echo 27.3.1;; info) echo 27.3.1;; esac"#,
        );
        let docker = found(&bin);
        assert_eq!(docker.chosen.as_ref().unwrap().kind, Kind::Docker);
        assert!(docker.problem.is_none());

        tool(&bin, "singularity", "echo 'singularity-ce version 4.1.0'");
        tool(&bin, "apptainer", "echo 'apptainer version 1.3.4'");
        let both = found(&bin);
        let chosen = both.chosen.unwrap();
        assert_eq!(chosen.kind, Kind::Apptainer);
        assert_eq!(chosen.version.as_deref(), Some("1.3.4"));
        assert_eq!(chosen.path, bin.join("apptainer").to_string_lossy());
        assert_eq!(both.found.len(), 4);
    }

    #[test]
    fn a_shell_that_hangs_gives_up() {
        let mut command = Command::new("/bin/sh");
        // The shell blocks reading from a pipe held open by the parent.
        command
            .env_clear()
            .args(["-c", "read -r line; printf 'The pipe closed\\n'"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let limit = Duration::from_millis(200);
        let started = Instant::now();
        assert_eq!(run(command, limit).as_deref(), Some(""));
        let elapsed = started.elapsed();
        assert!(elapsed >= limit, "the shell exited after {elapsed:?}");
        assert!(
            elapsed < Duration::from_secs(10),
            "giving up took {elapsed:?}"
        );
    }
}
