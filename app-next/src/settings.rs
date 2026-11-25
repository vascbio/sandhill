//! The GPUI app's settings on this Mac (`~/.sandhill/app/gpui.json`), which
//! Sandhill Next shares with it (nsh rewrite plan, Juanjose's answer 1).
//!
//! Phase 1 only reads them: nothing here writes a setting in a shape the
//! GPUI app would not expect, and the window list it restores
//! (`gpui-windows.json`) is never touched.

use std::path::PathBuf;

use serde_json::{Value, json};

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn read() -> Value {
    home()
        .map(|h| h.join(sandhill_proto::APP_PATH).join("gpui.json"))
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| json!({}))
}

/// Frosted glass (the default) or a solid window (General's choice).
pub fn glass() -> bool {
    std::env::var("SANDHILL_GLASS")
        .ok()
        .map(|v| v != "0" && v != "off")
        .unwrap_or_else(|| read()["glass"].as_bool().unwrap_or(true))
}

/// "light", "dark", or `None` to follow the system.
pub fn appearance() -> Option<String> {
    std::env::var("SANDHILL_APPEARANCE")
        .ok()
        .or_else(|| read()["appearance"].as_str().map(str::to_string))
        .filter(|a| a == "light" || a == "dark")
}
