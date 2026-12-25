//! Exercise the folder guard while a detached daemon and its kernel are live.

use crate::common;

use std::path::Path;
use std::time::Duration;

use sandhill_daemon::lifecycle::ProcessIdentity;
use sandhill_proto::client::Client;
use sandhill_proto::skips;
use tokio::{net::UnixStream, process::Command};

#[tokio::test]
async fn a_panicking_test_stops_its_daemon_and_kernel() {
    let dir = common::tempdir().unwrap();
    let state = dir.path().to_path_buf();
    let exe = Path::new(env!("CARGO_BIN_EXE_sandhilld"));
    let launcher = dir.app_daemon(exe).unwrap();
    let mut attach = Command::new(exe);
    // A state folder passed as a whole argument used to escape the scan.
    attach
        .envs(common::daemon_env(dir.path(), true))
        .arg("--state-dir")
        .arg(&state)
        .args(["attach", "--start", "--confirm-exit"]);
    let (client, bridge) = Client::connect_command(attach).await.unwrap();
    let pid = bridge.id().unwrap();
    let bridge_id = ProcessIdentity::read(pid).unwrap();
    tokio::time::timeout(Duration::from_secs(30), client.ping())
        .await
        .unwrap()
        .unwrap();
    let peer = UnixStream::connect(state.join("sandhilld.sock"))
        .await
        .unwrap();
    let daemon_id = ProcessIdentity::read(peer.peer_cred().unwrap().pid().unwrap() as u32).unwrap();
    assert!(daemon_id.alive());
    let kernel_id = if common::find_kernel("python3", None).await.is_ok() {
        let session = client
            .start_session("python3", state.to_str())
            .await
            .unwrap();
        let identity = ProcessIdentity::read(session.pid.unwrap()).unwrap();
        assert!(identity.alive());
        Some(identity)
    } else {
        skips::part("a kernel", skips::kernel("python3"));
        None
    };

    let result = std::panic::catch_unwind(move || {
        let _dir = dir;
        panic!("simulate an assertion failing before shutdown");
    });
    assert!(result.is_err());
    assert!(!daemon_id.alive(), "daemon still running");
    assert!(!bridge_id.alive(), "attach helper still running");
    assert!(
        kernel_id.is_none_or(|identity| !identity.alive()),
        "kernel still running"
    );
    assert!(!state.exists(), "temporary state folder still present");
    assert!(std::process::Command::new(launcher).spawn().is_err());
    drop((client, bridge));
}
