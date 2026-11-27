//! Real ipykernels with slow exit cleanup or a shutdown that hangs before
//! replying. The only test here sets `JUPYTER_PATH` for the whole binary.

mod common;

use std::sync::Arc;
use std::time::Duration;

use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{Call, SessionStatus};
use tokio::net::UnixListener;

const STUCK: &str = r#"
import time
from ipykernel.ipkernel import IPythonKernel
from ipykernel.kernelapp import IPKernelApp

class Stuck(IPythonKernel):
    def do_shutdown(self, restart):
        time.sleep(120)
        return {"status": "ok", "restart": restart}

IPKernelApp.launch_instance(kernel_class=Stuck)
"#;

const SLOW_EXIT: &str = r#"
import atexit
import sys
import time
from threading import Event

import ipykernel
from ipykernel.iostream import IOPubThread, OutStream
from ipykernel.ipkernel import IPythonKernel
from ipykernel.kernelapp import IPKernelApp

# Give the fixture one controlled delay after the normal shutdown reply.
OutStream.flush_timeout = 1
atexit.register(time.sleep, 10)

if ipykernel.__version__.startswith(("6.", "7.")):
    output_stopping = Event()
    stop_output = IOPubThread.stop

    def observe_stop(thread):
        output_stopping.set()
        stop_output(thread)

    IOPubThread.stop = observe_stop

    class SlowExit(IPythonKernel):
        def _publish_status(self, status, channel, parent=None):
            finishing = (status == "idle" and channel == "control"
                         and self.get_parent(channel)["header"]["msg_type"] == "shutdown_request")
            # Give the main thread time to reach exit cleanup before the final status.
            if finishing and output_stopping.wait(1):
                print("Output closed before the shutdown handler finished", file=sys.__stderr__, flush=True)
                return
            super()._publish_status(status, channel, parent)
            if finishing:
                print("Shutdown handler finished with output still open", file=sys.__stderr__, flush=True)

    IPKernelApp.launch_instance(kernel_class=SlowExit)
else:
    print("Skipping the shutdown ordering check", file=sys.__stderr__, flush=True)
    IPKernelApp.launch_instance()
"#;

#[tokio::test]
async fn acknowledged_shutdown_can_finish_slowly_and_a_stuck_kernel_needs_force() {
    let Ok(python) = sandhill_daemon::kernel::find_kernelspec("python3", None).await else {
        eprintln!("skipping: Jupyter kernel \"python3\" is not installed");
        return;
    };
    let dir = common::tempdir().unwrap();
    for (name, code) in [("stuck", STUCK), ("slow_exit", SLOW_EXIT)] {
        let spec = dir.path().join("kernels/kernels").join(name);
        std::fs::create_dir_all(&spec).unwrap();
        let argv = [
            python.kernelspec.argv[0].as_str(),
            "-c",
            code,
            "-f",
            "{connection_file}",
        ];
        std::fs::write(
            spec.join("kernel.json"),
            serde_json::json!({"argv": argv, "display_name": name, "language": "python"})
                .to_string(),
        )
        .unwrap();
    }
    // SAFETY: the only test in this binary, set before anything reads it.
    unsafe { std::env::set_var("JUPYTER_PATH", dir.path().join("kernels")) };

    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).unwrap();
    let daemon = Daemon::open(StateDir::new(&state)).await.unwrap();
    let socket = state.join("test.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    tokio::spawn({
        let daemon: Arc<Daemon> = daemon.clone();
        async move {
            let _ = daemon.serve(listener).await;
        }
    });
    let client = Client::connect_unix(&socket).await.unwrap();
    let stuck = client.start_session("stuck", None).await.unwrap();
    let slow = client.start_session("slow_exit", None).await.unwrap();

    let (clean_exit, stuck_exit) = tokio::join!(
        client.shutdown(&slow.id),
        tokio::time::timeout(Duration::from_secs(10), client.shutdown(&stuck.id)),
    );
    clean_exit.unwrap();
    assert!(!sandhill_daemon::kernel::pid_alive(slow.pid.unwrap()));
    let log =
        std::fs::read_to_string(state.join("kernels").join(format!("{}.log", slow.id))).unwrap();
    if log.contains("Skipping the shutdown ordering check") {
        eprintln!("skipping the shutdown ordering check: it requires ipykernel 6 or 7");
    } else {
        assert!(
            log.contains("Shutdown handler finished with output still open"),
            "{log}"
        );
    }

    let err = stuck_exit
        .expect("a kernel that never replied was given extra time")
        .unwrap_err()
        .to_string();
    assert!(err.contains("did not stop gracefully"), "{err}");
    let listed = client.list_sessions().await.unwrap();
    let still = listed.iter().find(|s| s.id == stuck.id).unwrap();
    assert_eq!(still.status, SessionStatus::Running);
    let pid = stuck.pid.unwrap();
    assert!(sandhill_daemon::kernel::pid_alive(pid));

    let _: serde_json::Value = client
        .call(Call::ForceStop {
            session: stuck.id.clone(),
        })
        .await
        .unwrap();
    assert!(!sandhill_daemon::kernel::pid_alive(pid));
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let sessions = client.list_sessions().await.unwrap();
            if sessions
                .iter()
                .any(|s| s.id == stuck.id && s.status == SessionStatus::Ended)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the forced session was never marked ended");
}
