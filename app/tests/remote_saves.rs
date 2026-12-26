//! Blot figures and Explore sessions saved in a server project, through
//! the real daemon and a stand-in SSH process with a home of its own.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Child, Stdio};
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{
    BlotFigure, Call, GuidedAnalysis, GuidedBlots, GuidedKind, GuidedLanguage, GuidedStatus,
    GuidedStepId,
};
use serde_json::json;

use crate::{common, support};

struct TestDaemon(Child);

impl Drop for TestDaemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn three_server_save_actions_use_the_project_chooser() {
    let Some(exe) = support::sandhilld() else {
        return;
    };
    let root = common::tempdir_in(Path::new("/tmp")).unwrap();
    let mac = root.path().join("mac");
    let remote = root.path().join("remote");
    let state = root.path().join("server-state");
    let app_state = root.path().join("app-state");
    let checks = root.path().join("checks");
    let installed = remote.join(sandhill_proto::DAEMON_PATH);
    for dir in [
        mac.join(".sandhill/app"),
        installed.parent().unwrap().into(),
        checks.clone(),
    ] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(mac.join(".sandhill/app/servers.json"), r#"["test-server"]"#).unwrap();
    fs::write(
        mac.join(".sandhill/app/gpui.json"),
        r#"{"environmentSetupDeferred":true}"#,
    )
    .unwrap();
    if fs::hard_link(&exe, &installed).is_err() {
        fs::copy(&exe, &installed).unwrap();
    }
    let ssh = root.path().join("ssh");
    fs::write(
        &ssh,
        format!(
            "#!/bin/sh\n\
             while [ \"$#\" -gt 0 ] && [ \"$1\" != -- ]; do shift; done\n\
             shift 2 || exit 1\n\
             exec /usr/bin/env -i HOME='{remote}' SANDHILL_STATE_DIR='{state}' \
             PATH=/usr/bin:/bin SHELL=/bin/sh SANDHILL_TEST_KERNEL_ROOT='{root}' \
             SANDHILL_TEST_DEFAULT_KERNEL=0 /bin/sh -c \"$*\"\n",
            remote = remote.display(),
            state = state.display(),
            root = root.path().display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o700)).unwrap();

    let blot = remote.join("blot");
    fs::create_dir_all(blot.join(".sandhill")).unwrap();
    fs::create_dir_all(blot.join("results")).unwrap();
    fs::write(blot.join("results/blot.tif"), b"saved TIFF").unwrap();
    fs::write(blot.join("results/blot.pdf"), b"saved PDF").unwrap();
    let mut analysis: GuidedAnalysis = serde_json::from_value(json!({
        "version": 1, "kind": GuidedKind::WesternBlot, "language": GuidedLanguage::R,
        "name": "blot", "inputs": [], "steps": [],
        "blots": GuidedBlots {
            figure: Some(BlotFigure {
                tiff: "results/blot.tif".into(),
                pdf: "results/blot.pdf".into(),
                ..BlotFigure::default()
            }),
            ..GuidedBlots::default()
        },
    }))
    .unwrap();
    analysis.add_missing_steps();
    let compare = analysis
        .steps
        .iter()
        .position(|step| step.id == GuidedStepId::CompareGroups)
        .unwrap();
    analysis.steps[compare].status = GuidedStatus::Done;
    fs::write(
        blot.join(sandhill_proto::GUIDED_RECORD),
        serde_json::to_vec(&analysis).unwrap(),
    )
    .unwrap();

    let source = remote.join("Airway");
    let kept_to = source.join("Exports");
    fs::create_dir_all(&kept_to).unwrap();
    let samples = source.join("samples.csv");
    let csv = "sample,treatment\nSRR1039508,untreated\nSRR1039509,dexamethasone\n";
    fs::write(&samples, csv).unwrap();
    let _server = TestDaemon(support::recovery::serve(&installed, &remote, &state, None));
    let socket = state.join("sandhilld.sock");
    let scratch: String = support::recovery::call(
        &socket,
        Call::QuickStart {
            tables: vec![samples.to_string_lossy().into_owned()],
            new_table: false,
        },
    );
    let mut card: sandhill_proto::QuickCard = support::recovery::call(
        &socket,
        Call::QuickCard {
            project: scratch.clone(),
        },
    );
    let explore = remote.join("Explore");
    fs::create_dir_all(explore.join(".sandhill")).unwrap();
    fs::write(explore.join("samples.csv"), csv).unwrap();
    card.scratch = false;
    card.tables.push(
        serde_json::from_value(json!({
            "name": "samples",
            "file": "samples.csv",
            "kind": {"value": "sample_sheet", "from": "found"},
        }))
        .unwrap(),
    );
    let page = sandhill_proto::FigurePage::new("Figure 1".into());
    card.pages.push(page);
    fs::write(
        explore.join(".sandhill/quick.json"),
        serde_json::to_vec(&card).unwrap(),
    )
    .unwrap();
    let _local = TestDaemon(support::start_daemon(
        support::daemon_command(&exe, &app_state)
            .env("HOME", &mac)
            .envs(common::daemon_env(root.path(), false))
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
        &app_state.join("sandhilld.sock"),
    ));
    // SAFETY: this screen test owns its process environment.
    unsafe {
        std::env::set_var("HOME", &mac);
        std::env::set_var("SANDHILL_SSH", &ssh);
        std::env::set_var("SANDHILL_CHECKS", &checks);
        std::env::set_var("SANDHILL_DAEMON_BUILDS", root.path().join("empty-builds"));
        support::set_daemon(&root, &exe, &app_state, false);
    }
    sandhill::init().unwrap();
    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    let wait = Duration::from_secs(45);
    app.wait_for_within("id:device-test-server", wait).unwrap();
    app.press("id:device-test-server").unwrap();
    app.wait_for_within("id:open-folder", wait).unwrap();
    let send = |line: &str| {
        let mut commands = OpenOptions::new()
            .create(true)
            .append(true)
            .open(checks.join("commands"))
            .unwrap();
        writeln!(commands, "{line}").unwrap();
    };
    let open = |app: &mut Headless, path: &Path, trusted: bool| {
        send(&format!("welcome open test-server {}", path.display()));
        if !trusted {
            app.wait_for_within("id:trust-folder", wait).unwrap();
            app.press("id:trust-folder").unwrap();
        }
    };

    open(&mut app, &blot, false);
    let compare_step = format!("id:guided-step-{}", compare + 1);
    app.wait_for_within(&compare_step, wait).unwrap();
    app.press(&compare_step).unwrap();
    app.wait_for_within("id:blots-save-figure", wait).unwrap();
    app.press("id:blots-save-figure").unwrap();
    app.wait_for_within("id:chooser-results", wait).unwrap();
    app.press("id:chooser-open").unwrap();
    app.wait_for_gone("id:chooser-save-name", wait).unwrap();
    assert_eq!(
        fs::read(blot.join("blot-figure.tif")).unwrap(),
        b"saved TIFF"
    );

    open(&mut app, &explore, false);
    let save_archive = |app: &mut Headless| {
        app.clear("id:chooser-save-name").unwrap();
        app.type_text("id:chooser-save-name", "Airway review")
            .unwrap();
        app.press("id:chooser-open").unwrap();
    };
    app.wait_for_within("id:quick-save-one-file", wait).unwrap();
    app.press("id:quick-save-one-file").unwrap();
    app.wait_for_within("id:chooser-samples.csv", wait).unwrap();
    save_archive(&mut app);
    app.wait_for_gone("id:chooser-save-name", wait).unwrap();
    let packed = explore.join("Airway review.sandhill-session");
    let zip = fs::read(&packed).unwrap();
    assert!(zip.starts_with(b"PK"));
    app.press("id:quick-save-one-file").unwrap();
    app.wait_for_within("id:chooser-Airway review.sandhill-session", wait)
        .unwrap();
    save_archive(&mut app);
    app.wait_for_within("id:chooser-replace-row", wait).unwrap();
    assert_eq!(fs::read(&packed).unwrap(), zip);
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:chooser-replace-row", wait).unwrap();
    assert_eq!(fs::read(&packed).unwrap(), zip);
    app.press("id:chooser-open").unwrap();
    app.wait_for_within("id:chooser-replace-row", wait).unwrap();
    app.press("id:chooser-replace").unwrap();
    app.wait_for_gone("id:chooser-save-name", wait).unwrap();
    assert!(fs::read(&packed).unwrap().starts_with(b"PK"));

    // A figure page opens with a press on its name, which is drawn again
    // at once: the page's state isn't the button's.
    app.press("text:Figure 1").unwrap();
    app.wait_for_within("text:No panels yet.", wait)
        .expect("a figure page stays open after the press that opened it");

    open(&mut app, Path::new(&scratch), true);
    app.wait_for_within("text:Save Session…", wait).unwrap();
    app.press("text:Save Session…").unwrap();
    app.press("id:quick-keep-change").unwrap();
    app.wait_for_within("id:chooser-Exports", wait).unwrap();
    app.press("id:chooser-Exports").unwrap();
    app.wait_for_within("id:chooser-empty", wait).unwrap();
    app.press("id:chooser-open").unwrap();
    app.wait_for_within("id:quick-keep-confirm", wait).unwrap();
    app.press("id:quick-keep-confirm").unwrap();
    app.wait_for_gone("id:quick-keep-confirm", wait).unwrap();
    let kept = fs::read_dir(&kept_to)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(fs::read_to_string(kept.join("samples.csv")).unwrap(), csv);
    assert!(kept.join(".sandhill/quick.json").is_file());
}
