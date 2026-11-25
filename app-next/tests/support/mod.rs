//! What the screen tests share beyond `crates/daemon/tests/common`.

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

/// Waits until the test's own daemon (`serve`) accepts connections on
/// `socket`, for up to a minute, and fails if it ends first.
///
/// The app connects through `sandhilld attach --start`, which starts a
/// daemon of its own when the socket doesn't answer. A wait that gave up
/// early (5 s for the socket file to appear, as these tests had) let a
/// slow first start of a freshly built daemon race the app's: two daemons
/// on one state folder, the app's with the test's process HOME, and left
/// running after the test (2026-11-25).
pub fn wait_for_daemon(socket: &Path, serve: &mut Child) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(60) {
        if UnixStream::connect(socket).is_ok() {
            return;
        }
        if let Ok(Some(status)) = serve.try_wait() {
            panic!("the test daemon ended before it listened: {status}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!(
        "the test daemon didn't listen on {} within a minute",
        socket.display()
    );
}
