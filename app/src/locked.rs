//! The note under an error the lock caused (`app/src/workbench/locked.rs`):
//! while Sandhill's own R and Python are chosen, what Sandhill starts can't
//! write into the user's other R, Python, conda and Homebrew, and a refused
//! write says so in plain words, with Open R and Python.

use nsh_core::prelude::*;
use sandhill_proto::{Call, EnvMode, InstallPrefs};
use serde_json::Value;

use crate::look::{self, palette};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::Workbench;

/// The daemon's plain sentence for a write the lock refused.
pub use sandhill_daemon::quick::install_failure::LOCKED_MESSAGE as LOCKED;

/// The words a refused write leaves in an error.
pub fn says_locked(text: &str) -> bool {
    text.contains("Operation not permitted") || text.contains("Read-only file system")
}

/// A stream's or a traceback's text: one string, or a list of them.
fn any_text(value: &Value) -> bool {
    match value {
        Value::String(text) => says_locked(text),
        Value::Array(lines) => lines.iter().filter_map(Value::as_str).any(says_locked),
        _ => false,
    }
}

/// A finished run ended with an error, or wrote one, that a refused write
/// causes.
pub fn locked_error(outputs: &[Value], finished: bool) -> bool {
    finished
        && outputs.iter().any(|out| match out["output_type"].as_str() {
            Some("error") => {
                any_text(&out["ename"]) || any_text(&out["evalue"]) || any_text(&out["traceback"])
            }
            Some("stream") => out["name"] == "stderr" && any_text(&out["text"]),
            _ => false,
        })
}

/// Reads whether Sandhill's own R and Python are chosen on this device:
/// when they are, the lock's errors get their note.
pub fn read_env_mode(wb: &Workbench) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let prefs = daemon.call::<InstallPrefs>(Call::InstallPrefs);
    let own_mode = wb.missing.own_mode;
    wb.task(async move {
        let own = prefs
            .await
            .is_ok_and(|prefs| prefs.mode == Some(EnvMode::Own));
        if own_mode.get_untracked() != own {
            own_mode.set(own);
        }
    });
}

/// The note under a cell's, the Console's or a job's error the lock caused,
/// shown while Sandhill's own R and Python are chosen
/// (`crate::missing_packages` decides where).
pub fn note(wb: &Workbench) -> View {
    let p = palette();
    let host = wb.host.clone();
    view()
        .flex_row()
        .items_center()
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .gap(px(look::GAP_8))
        .test_id("lock-hint")
        .child(
            text(LOCKED)
                .flex_1()
                .min_w(px(0.0))
                .text_size(move || px(look::small()))
                .text_color(p.muted),
        )
        .child(
            widgets::button("Open R and Python", None, Kind::Plain, Size::Row)
                .test_id("lock-open-r-and-python")
                .on_press(move || open_r_and_python(&host)),
        )
}

/// Brings Welcome up on R and Python for this window's device.
pub(crate) fn open_r_and_python(host: &str) {
    crate::welcome::show();
    if let Some(w) = crate::welcome::Welcome::current() {
        w.selected_host.set(host.to_string());
        w.show_page(crate::welcome::Page::Ready);
    } else {
        crate::welcome::show_page(crate::welcome::Page::Ready);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::locked_error;

    #[test]
    fn refused_writes_are_found_in_errors_and_warnings() {
        assert!(locked_error(
            &[json!({
                "output_type": "error",
                "ename": "PermissionError",
                "evalue": "[Errno 1] Operation not permitted: '/opt/homebrew/lib/python3.13'",
                "traceback": [],
            })],
            true
        ));
        assert!(locked_error(
            &[json!({
                "output_type": "stream",
                "name": "stderr",
                "text": ["Warning: cannot create file '/x/y', reason 'Read-only file system'\n"],
            })],
            true
        ));
        assert!(!locked_error(
            &[json!({
                "output_type": "stream",
                "name": "stdout",
                "text": "Operation not permitted is just text here",
            })],
            true
        ));
        let running = [json!({
            "output_type": "error",
            "ename": "OSError",
            "evalue": "Operation not permitted",
        })];
        assert!(!locked_error(&running, false));
    }
}
