//! Save as CSV in a server project, with a test-owned daemon behind SSH, and
//! a rendered text's links to files of it.

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use nsh_testing::Headless;
use sandhill_proto::{Call, RunStarted, SessionInfo, SessionRuns};

use crate::{common, support};

#[test]
fn a_server_table_saves_in_its_project_and_asks_before_replacing() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let root = common::tempdir_in(Path::new("/tmp")).unwrap();
    let home = root.path().join("mac");
    let remote = root.path().join("remote");
    let project = remote.join("project");
    let state = root.path().join("server-state");
    let app_state = root.path().join("app-state");
    let checks = root.path().join("checks");
    let installed = remote.join(sandhill_proto::DAEMON_PATH);
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&checks).unwrap();
    fs::create_dir_all(home.join(".sandhill/app")).unwrap();
    let Some(r) = support::r_with(&["IRkernel"], &remote) else {
        return;
    };
    support::write_kernelspec(
        &remote.join("jupyter"),
        "ir",
        serde_json::json!({
            "argv": [r, "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
            "display_name": "Test R",
            "language": "R"
        }),
    );
    if fs::hard_link(&exe, &installed).is_err() {
        fs::copy(&exe, &installed).unwrap();
    }
    fs::write(
        home.join(".sandhill/app/servers.json"),
        r#"["test-server"]"#,
    )
    .unwrap();
    fs::write(
        home.join(".sandhill/app/gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();
    let ssh = root.path().join("ssh");
    fs::write(
        &ssh,
        format!(
            "#!/bin/sh\n\
             while [ \"$#\" -gt 0 ] && [ \"$1\" != -- ]; do shift; done\n\
             shift 2 || exit 1\n\
             exec /usr/bin/env -i HOME='{remote}' SANDHILL_STATE_DIR='{state}' \
             JUPYTER_PATH='{remote}/jupyter' PATH=/usr/bin:/bin SHELL=/bin/sh \
             SANDHILL_TEST_KERNEL_ROOT='{root}' SANDHILL_TEST_DEFAULT_KERNEL=0 /bin/sh -c \"$*\"\n",
            remote = remote.display(),
            state = state.display(),
            root = root.path().display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o700)).unwrap();
    let mut server = support::recovery::serve(&installed, &remote, &state, None);
    let mut local = support::start_daemon(
        support::daemon_command(&exe, &app_state)
            .env("HOME", &home)
            .envs(common::daemon_env(root.path(), false))
            .stdin(Stdio::null())
            .stderr(Stdio::null()),
        &app_state.join("sandhilld.sock"),
    );
    // SAFETY: this screen test has its own process and sets overrides
    // before the app starts.
    unsafe {
        std::env::set_var("HOME", &home);
        support::set_daemon(&root, &exe, &app_state, false);
        std::env::set_var("SANDHILL_SSH", &ssh);
        std::env::set_var("SANDHILL_DAEMON_BUILDS", root.path().join("empty-builds"));
        std::env::set_var("SANDHILL_CHECKS", &checks);
    }
    sandhill::init().unwrap();

    let mut config = support::app_config(1650.0, 962.0);
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(60);
    app.wait_for_within("id:device-test-server", wait).unwrap();
    app.press("id:device-test-server").unwrap();
    app.wait_for_within("id:open-folder", wait).unwrap();
    app.press("id:open-folder").unwrap();
    app.wait_for_within("id:chooser-project", wait).unwrap();
    app.press("id:chooser-project").unwrap();
    app.wait_for_within("id:chooser-empty", wait).unwrap();
    app.press("id:chooser-open").unwrap();
    app.wait_for_within("id:trust-folder", wait).unwrap();
    app.press("id:trust-folder").unwrap();
    if app
        .wait_for_within("text:Not now", Duration::from_secs(4))
        .is_ok()
    {
        app.press("text:Not now").unwrap();
    }
    let socket = state.join("sandhilld.sock");
    let project_path = project
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let session: SessionInfo = support::recovery::call(
        &socket,
        Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(project_path.clone()),
            project: Some(project_path),
        },
    );
    let _: RunStarted = support::recovery::call(&socket, Call::Execute {
        session: session.id.clone(),
        code: "samples <- data.frame(sample = c('SRR1039508', 'SRR1039509'), treatment = c('untreated', 'dexamethasone'))".into(),
        cell: None, quiet: false, by: None, quarto_text: None,
 chunk_lines: None,
    });
    let deadline = Instant::now() + wait;
    loop {
        let runs: SessionRuns = support::recovery::call(
            &socket,
            Call::SessionRuns {
                session: session.id.clone(),
                limit: Some(1),
            },
        );
        if runs
            .runs
            .last()
            .is_some_and(|run| run.finished_ms.is_some())
        {
            break;
        }
        assert!(Instant::now() < deadline, "R did not define samples");
        app.next_change(Duration::from_millis(50)).unwrap();
    }
    fs::write(
        checks.join("commands"),
        format!("data-open {} samples\n", session.id),
    )
    .unwrap();
    app.wait_for_within("id:data-grid >> text:SRR1039508", wait)
        .unwrap();

    let choose_csv = |app: &mut Headless| {
        app.press("id:data-export").unwrap();
        app.choose_menu_item("Save as CSV…").unwrap();
        app.wait_for_within("id:chooser-save-name", wait).unwrap();
    };
    let file = project.join("samples.csv");
    choose_csv(&mut app);
    app.wait_for_within("id:chooser-empty", wait).unwrap();
    assert!(!file.exists());
    app.press("id:chooser-open").unwrap();
    app.wait_for_gone("id:chooser-save-name", wait).unwrap();
    app.wait_for_within("id:file-samples.csv", wait).unwrap();
    let exported = fs::read_to_string(&file).unwrap();
    assert!(exported.contains("SRR1039508") && exported.contains("dexamethasone"));

    fs::write(&file, "Keep the original until Replace is confirmed.\n").unwrap();
    choose_csv(&mut app);
    app.wait_for_within("id:chooser-samples.csv", wait).unwrap();
    app.press("id:chooser-open").unwrap();
    app.wait_for_within("id:chooser-replace-row >> text:Replace samples.csv?", wait)
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:chooser-replace-row", wait).unwrap();
    assert!(app.shows("Save as CSV"));
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "Keep the original until Replace is confirmed.\n"
    );
    app.press("id:chooser-open").unwrap();
    app.wait_for_within("id:chooser-replace", wait).unwrap();
    app.press("id:chooser-replace").unwrap();
    app.wait_for_gone("id:chooser-save-name", wait).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), exported);
    // Links to files count from the document's folder, on the server.
    let docs = project.join("docs");
    fs::create_dir(&docs).unwrap();
    fs::write(docs.join("cells.txt"), "Airway muscle\n").unwrap();
    let links = "[The cells](docs/cells.txt)\n\n[Gone](docs/gone.txt)\n";
    fs::write(project.join("links.md"), links).unwrap();
    app.wait_for_within("id:file-links.md", wait).unwrap();
    app.press("id:file-links.md").unwrap();
    app.wait_for_within("id:markdown-view", wait).unwrap();
    app.press("id:markdown-view").unwrap();
    let page = "id:markdown-page";
    app.wait_for_within(&format!("{page} >> text:Gone"), wait)
        .unwrap();
    app.press(&format!("{page} >> text:Gone")).unwrap();
    let says = support::literal("No such file in this project: docs/gone.txt");
    app.wait_for_within(&format!("id:problem-card >> text:{says}"), wait)
        .unwrap();
    app.press(&format!("{page} >> text:The cells")).unwrap();
    app.wait_for_within("id:document >> text:/Airway muscle/", wait)
        .unwrap();
    let _: serde_json::Value = support::recovery::call(
        &socket,
        Call::Shutdown {
            session: session.id,
        },
    );
    drop(app);
    server.kill().unwrap();
    server.wait().unwrap();
    local.kill().unwrap();
    local.wait().unwrap();
}
