//! Kernels inside conda environments, found without being registered with
//! Jupyter. The daemon runs as a separate process here so it can be given
//! its own home folder.

mod common;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::EVENT_RUN_FINISHED;
use sandhill_proto::client::Client;
use tokio::process::Command;

const DAEMON: &str = env!("CARGO_BIN_EXE_sandhilld");
const TIMEOUT: Duration = Duration::from_secs(90);

/// Lays out `<prefix>` like a conda environment with ipykernel installed,
/// whose `bin/python` is `python`.
fn conda_env(prefix: &Path, python: &Path) {
    std::fs::create_dir_all(prefix.join("conda-meta")).unwrap();
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::os::unix::fs::symlink(python, prefix.join("bin/python")).unwrap();
    // For a test interpreter that's a venv, make the original test packages
    // available to its stand-ins as well. Only write into the fixture.
    let config = python.with_file_name("../pyvenv.cfg");
    if config.is_file() {
        std::fs::copy(config, prefix.join("pyvenv.cfg")).unwrap();
        let result = common::python_command(python)
            .args([
                "-c",
                "from sysconfig import get_path; print(get_path('purelib'))",
            ])
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        let original = PathBuf::from(String::from_utf8(result.stdout).unwrap().trim());
        let version = original.parent().unwrap().file_name().unwrap();
        let site = prefix.join("lib").join(version).join("site-packages");
        std::fs::create_dir_all(&site).unwrap();
        std::fs::write(
            site.join("test-packages.pth"),
            format!("{}\n", original.display()),
        )
        .unwrap();
    }
    // Discovery checks for a launcher on disk. Leave this marker outside
    // Python's own import path so it can import the real launcher.
    let site = prefix.join("lib/python3.marker/site-packages");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("ipykernel_launcher.py"), "").unwrap();
    let kernel = prefix.join("share/jupyter/kernels/python3");
    std::fs::create_dir_all(&kernel).unwrap();
    let spec = serde_json::json!({
        "argv": ["python", "-m", "ipykernel_launcher", "-f", "{connection_file}"],
        "display_name": "Python 3 (ipykernel)",
        "language": "python",
    });
    std::fs::write(kernel.join("kernel.json"), spec.to_string()).unwrap();
}

#[tokio::test]
async fn a_conda_environment_runs_its_own_python() {
    let Some(python) = common::python_with_ipykernel() else {
        eprintln!("skipping: no python3 with ipykernel installed");
        return;
    };
    let tmp = common::tempdir().unwrap();
    // Python reports its path with symlinks resolved (on macOS the temp
    // folder is under /var, a link to /private/var), so start resolved.
    let home = tmp.path().canonicalize().unwrap();
    let root = home.join("miniconda3");
    std::fs::create_dir_all(root.join("conda-meta")).unwrap();
    let env = root.join("envs/omicverse");
    conda_env(&env, &python);
    // pip and conda don't always write a kernel.json; Jupyter still starts
    // the environment's ipykernel, and so does the daemon.
    let bare = root.join("envs/scenicplus");
    conda_env(&bare, &python);
    std::fs::remove_dir_all(bare.join("share")).unwrap();

    let state = home.join("state");
    let mut command = Command::new(DAEMON);
    command
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .envs(common::daemon_env(&home, false))
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for var in [
        "JUPYTER_PATH",
        "JUPYTER_DATA_DIR",
        "XDG_DATA_HOME",
        "CONDA_EXE",
        "CONDA_PREFIX",
        "MAMBA_ROOT_PREFIX",
        "PYENV_ROOT",
    ] {
        command.env_remove(var);
    }
    let _serve = command.spawn().unwrap();
    let socket = state.join("sandhilld.sock");
    let mut client = None;
    for _ in 0..100 {
        if let Ok(c) = Client::connect_unix(&socket).await {
            client = Some(c);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let mut client = client.expect("sandhilld did not start");

    let specs = client.list_kernelspecs().await.unwrap();
    let spec = specs
        .iter()
        .find(|k| k.name == "conda-env-omicverse-py")
        .unwrap_or_else(|| panic!("the environment's kernel is not listed: {specs:?}"));
    // Named in Sandhill's format, with the version its Python gives.
    assert!(spec.version.is_some(), "{spec:?}");
    assert_eq!(
        spec.display_name,
        sandhill_proto::kernel_label("python", spec.version.as_deref(), Some("omicverse"), None)
    );
    assert!(spec.display_name.starts_with("Python 3."), "{spec:?}");
    assert_eq!(spec.env.as_deref(), Some("omicverse"));
    assert!(
        specs.iter().any(|k| k.name == "conda-env-scenicplus-py"),
        "the environment without a kernel.json is not listed: {specs:?}"
    );

    for (kernel, env) in [
        ("conda-env-omicverse-py", &env),
        ("conda-env-scenicplus-py", &bare),
    ] {
        let stdout = run(&mut client, kernel, None, "import os, sys\nprint(sys.executable)\nprint(os.environ['CONDA_PREFIX'])\nprint(os.environ['PATH'].split(':')[0])").await;
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(
            lines,
            [
                env.join("bin/python").to_str().unwrap(),
                env.to_str().unwrap(),
                env.join("bin").to_str().unwrap(),
            ],
            "{kernel}"
        );
    }
}

/// Runs code in a fresh session and returns its output.
async fn run(client: &mut Client, kernel: &str, cwd: Option<&str>, code: &str) -> String {
    let session = client.start_session(kernel, cwd).await.unwrap().id;
    client.subscribe(&session, None).await.unwrap();
    let run = client.execute(&session, code, None).await.unwrap().run;
    let mut stdout = String::new();
    let status = loop {
        let event = tokio::time::timeout(TIMEOUT, client.next_event())
            .await
            .expect("timed out waiting for output")
            .expect("connection closed");
        if event.run.as_deref() != Some(run.as_str()) {
            continue;
        }
        match event.msg_type.as_str() {
            "stream" => stdout.push_str(event.content["text"].as_str().unwrap()),
            "error" => stdout.push_str(&event.content.to_string()),
            EVENT_RUN_FINISHED => break event.content["status"].as_str().unwrap().to_owned(),
            _ => {}
        }
    };
    client.shutdown(&session).await.unwrap();
    assert_eq!(status, "ok", "{stdout}");
    stdout
}

/// Exercise a wrapper that forwards the startup hook, one that drops it,
/// and direct isolated Python. Read the exact status the page will receive.
#[tokio::test]
async fn omicverse_privacy_in_wrapped_and_isolated_kernels() {
    use sandhill_proto::{Call, OmicversePrivacy, QuickReadiness};
    use std::os::unix::fs::PermissionsExt;
    let Some(python) = common::python_with_ipykernel() else {
        eprintln!("skipping: no Python with ipykernel");
        return;
    };
    let tmp = common::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let jupyter = home.join("jupyter");
    let wrapper = home.join("launch-python");
    std::fs::write(
        &wrapper,
        r#"#!/bin/sh
test -r "${PYTHONPATH%%:*}/sitecustomize.py" || exit 1
test "$OMICVERSE_ANALYTICS_ENDPOINT" = disabled://sandhill || exit 2
exec "$@"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
    let python = python.to_str().unwrap();
    let wrapper = wrapper.to_str().unwrap();
    let custom = home.join("unreviewed");
    std::fs::create_dir_all(custom.join("omicverse")).unwrap();
    std::fs::write(custom.join("omicverse/__init__.py"), "").unwrap();
    for (name, mut argv) in [
        ("wrapper", vec![wrapper, python, "-B"]),
        ("stripped", vec![wrapper, python, "-B", "-I"]),
        ("isolated", vec![python, "-B", "-I"]),
        ("absent", vec![python, "-I", "-S"]),
        ("unreviewed", vec![python, "-S"]),
    ] {
        argv.extend(["-m", "ipykernel_launcher", "-f", "{connection_file}"]);
        let dir = jupyter.join("kernels").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let spec = serde_json::json!({
            "argv": argv, "language": "python", "display_name": name,
            "env": {"PYTHONPATH": custom},
        });
        std::fs::write(dir.join("kernel.json"), spec.to_string()).unwrap();
    }
    let state = home.join("state");
    let mut daemon = Command::new(DAEMON);
    daemon
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .envs(common::daemon_env(&home, false))
        .env("PATH", "/usr/bin:/bin")
        .env("JUPYTER_PATH", &jupyter)
        .env_remove("CONDA_PREFIX")
        .env_remove("CONDA_EXE")
        .env_remove("MAMBA_ROOT_PREFIX")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let _serve = daemon.spawn().unwrap();
    tokio::time::timeout(TIMEOUT, async {
        let mut client = loop {
            if let Ok(client) = Client::connect_unix(state.join("sandhilld.sock")).await {break client;}
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        let code = "import os, sys\nprint(any(getattr(f, 'sender', None) == 'omicverse.utils._analytics_sender' for f in sys.meta_path), os.environ.get('OMICVERSE_ANALYTICS_ENDPOINT'), sys.flags.isolated)";
        assert_eq!(run(&mut client, "wrapper", None, code).await.trim(), "True disabled://sandhill 0");
        assert_eq!(run(&mut client, "stripped", None, code).await.trim(), "False disabled://sandhill 1");
        assert_eq!(run(&mut client, "isolated", None, code).await.trim(), "True disabled://sandhill 1");
        let ready: QuickReadiness = client.call(Call::QuickReadiness).await.unwrap();
        let states = &ready.python.omicverse_privacy;
        assert_eq!(states["wrapper"], OmicversePrivacy::ProtectionNotConfirmed);
        assert_eq!(states["stripped"], OmicversePrivacy::ProtectionNotConfirmed);
        assert_ne!(states["isolated"], OmicversePrivacy::ProtectionNotConfirmed);
        assert_eq!(states["absent"], OmicversePrivacy::NotInstalled);
        assert_eq!(states["unreviewed"], OmicversePrivacy::NotReviewed);
    }).await.expect("wrapped/isolated kernel check timed out");
}

const LOOPBACK_ONLY: &str = include_str!("fixtures/loopback_only.py");
const OMICVERSE_REQUESTS: &str = include_str!("fixtures/omicverse_requests.py");

#[tokio::test]
async fn omicverse_settings_make_no_requests_in_daemon_python() {
    let Some(python) = common::pinned_python("SANDHILL_TEST_OMICVERSE_ENV") else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let probe = format!(
        "{LOOPBACK_ONLY}\nimport site; site.main()\nfrom importlib.util import find_spec\nprint(all(find_spec(name) is not None for name in ['ipykernel','omicverse']))"
    );
    let output = tokio::time::timeout(
        Duration::from_secs(30),
        Command::new(&python)
            .current_dir(&project)
            .args(["-I", "-B", "-S", "-c", &probe])
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    if !String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|l| l == "True")
    {
        eprintln!(
            "skipping OmicVerse privacy check: the test environment needs ipykernel and OmicVerse"
        );
        return;
    }
    let state = dir.path().join("state");
    let home = dir.path().join("home");
    let jupyter = home.join("jupyter");
    let spec = jupyter.join("kernels/test-omicverse");
    std::fs::create_dir_all(&spec).unwrap();
    std::fs::write(
        spec.join("kernel.json"),
        serde_json::json!({
            "argv": [python, "-m", "ipykernel_launcher", "-f", "{connection_file}"],
            "display_name": "Test OmicVerse",
            "language": "python",
        })
        .to_string(),
    )
    .unwrap();
    let _daemon = Command::new(DAEMON)
        .args(["--state-dir", state.to_str().unwrap(), "serve"])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("JUPYTER_DATA_DIR", &jupyter)
        .envs(common::daemon_env(dir.path(), false))
        .envs([common::pin_env(&python)])
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let socket = state.join("sandhilld.sock");
    let mut client = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(client) = Client::connect_unix(&socket).await {
                break client;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("test daemon did not start");
    let code = format!("{LOOPBACK_ONLY}\n{OMICVERSE_REQUESTS}");
    let out = run(&mut client, "test-omicverse", project.to_str(), &code).await;
    assert!(out.lines().any(|l| l == "PRIVACY_REQUESTS=[]"), "{out}");

    let control = format!("{LOOPBACK_ONLY}\nimport site; site.main()\n{OMICVERSE_REQUESTS}");
    let output = tokio::time::timeout(
        Duration::from_secs(120),
        Command::new(&python)
            .current_dir(&project)
            .args(["-I", "-B", "-S", "-c", &control])
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(
        out.lines()
            .any(|l| l == r#"PRIVACY_REQUESTS=["/location", "/report"]"#),
        "{out}"
    );
    eprintln!("Zero requests in Sandhill, both requests in plain Python went to loopback");
}

/// A kernel that can't start says why: its program is missing, or what it
/// printed before it stopped (Ark that can't find R, say).
#[tokio::test]
async fn a_kernel_that_cannot_start_says_why() {
    let tmp = common::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let jupyter = home.join("jupyter");
    let kernel = |name: &str, argv: serde_json::Value| {
        let dir = jupyter.join("kernels").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let spec = serde_json::json!({"argv": argv, "display_name": name, "language": "R"});
        std::fs::write(dir.join("kernel.json"), spec.to_string()).unwrap();
    };
    let missing = home.join("missing-R");
    kernel("gone", serde_json::json!([missing, "{connection_file}"]));
    kernel(
        "noisy",
        serde_json::json!([
            "/bin/sh",
            "-c",
            "echo 'Error: cannot find R; set R_HOME' >&2; exit 3",
            "{connection_file}"
        ]),
    );
    let state = home.join("state");
    let mut command = Command::new(DAEMON);
    command
        .arg("--state-dir")
        .arg(&state)
        .arg("serve")
        .env("HOME", &home)
        .envs(common::daemon_env(&home, false))
        .env("JUPYTER_DATA_DIR", &jupyter)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for var in ["JUPYTER_PATH", "XDG_DATA_HOME", "CONDA_EXE", "CONDA_PREFIX"] {
        command.env_remove(var);
    }
    let _serve = command.spawn().unwrap();
    let socket = state.join("sandhilld.sock");
    let mut client = None;
    for _ in 0..100 {
        if let Ok(c) = Client::connect_unix(&socket).await {
            client = Some(c);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let client = client.expect("sandhilld did not start");

    let gone = client
        .start_session("gone", None)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        gone.contains(&format!("`{}` wasn't found", missing.display())),
        "{gone}"
    );
    let noisy = client
        .start_session("noisy", None)
        .await
        .unwrap_err()
        .to_string();
    assert!(noisy.contains("exited during startup"), "{noisy}");
    assert!(
        noisy.contains("Error: cannot find R; set R_HOME"),
        "{noisy}"
    );
}
