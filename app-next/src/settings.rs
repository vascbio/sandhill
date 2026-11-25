//! The GPUI app's settings on this Mac (`~/.sandhill/app/gpui.json`), which
//! Sandhill Next shares with it (nsh rewrite plan, Juanjose's answer 1).
//!
//! Only settings both apps share are written, each in the shape the GPUI
//! app writes it (`app/src/prefs.rs`), keeping every other key; the window
//! list it restores (`gpui-windows.json`) is never touched.

use std::path::PathBuf;

use serde_json::{Value, json};

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn file() -> Option<PathBuf> {
    home().map(|h| h.join(sandhill_proto::APP_PATH).join("gpui.json"))
}

fn read() -> Value {
    file()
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

/// Writes one setting, keeping the others: the whole file again, through a
/// file beside it moved into place, so the GPUI app never reads half of it.
fn write(key: &str, value: Value) -> Result<(), String> {
    let file = file().ok_or("Cannot find the home folder")?;
    let mut all = read();
    let map = all
        .as_object_mut()
        .ok_or("Cannot read Sandhill's settings")?;
    map.insert(key.to_string(), value);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let part = file.with_extension("json.next");
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        // Private to its owner, as the GPUI app writes it.
        let _ = std::fs::remove_file(&part);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)
            .and_then(|mut f| f.write_all(all.to_string().as_bytes()))
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(&part, &file).map_err(|e| format!("Cannot save Sandhill's settings: {e}"))
}

/// The title bar's theme button: `Some("light")`, `Some("dark")`, or `None`
/// to follow the system again (`app/src/prefs.rs` `save_appearance`).
pub fn save_appearance(theme: Option<&str>) {
    if std::env::var_os("SANDHILL_APPEARANCE").is_some() {
        // Checks set it; they leave this Mac's choice alone.
        return;
    }
    let _ = write("appearance", theme.map_or(Value::Null, |t| json!(t)));
}

/// Whether notebook and Quarto runs also appear in their kernel's Console.
pub(crate) fn notebook_console() -> bool {
    read()["notebookConsole"].as_bool().unwrap_or(false)
}

pub(crate) fn console_input_height() -> Option<f32> {
    read()["inputHeights"]["console"].as_f64().map(|h| h as f32)
}

pub(crate) fn save_console_input_height(height: Option<f32>) {
    if crate::checks::folder().is_some() || std::env::var_os("SANDHILL_APPEARANCE").is_some() {
        return;
    }
    let mut heights = read()["inputHeights"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(height) = height {
        heights.insert("console".into(), json!(height));
    } else {
        heights.remove("console");
    }
    let _ = write("inputHeights", Value::Object(heights));
}
