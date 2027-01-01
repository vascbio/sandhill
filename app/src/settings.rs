//! Sandhill's settings on this Mac. Keep the original filenames in
//! `~/.sandhill/app`: `gpui.json` for preferences, `servers.json` for
//! servers, and `gpui-windows.json` for open project tabs.
//! Keeping the names and formats lets existing installations pick up
//! where they left off.
//!
//! A preference write changes one key, preserves the others, and replaces
//! the file atomically. The folders are `0700`, the file `0600`, and a
//! symbolic link in the file's place is refused.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// `~/.sandhill/app`, the home folder resolved first as today's app does
/// (on a Mac `/var` and `/tmp` are symbolic links).
fn app_dir() -> Option<PathBuf> {
    home().map(|h| h.canonicalize().unwrap_or(h).join(sandhill_proto::APP_PATH))
}

fn file(name: &str) -> Option<PathBuf> {
    app_dir().map(|d| d.join(name))
}

pub fn read() -> Value {
    file("gpui.json")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn ensure_directory(path: &Path) -> io::Result<()> {
    match std::fs::DirBuilder::new().mode(0o700).create(path) {
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            if std::fs::symlink_metadata(path)?.is_dir() {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "{} is not a regular folder",
                    path.display()
                )))
            }
        }
        result => result,
    }
}

/// Writes one of the app's files whole: `~/.sandhill` and its `app` folder
/// made first, the bytes into a private file beside it, then moved into
/// place. A symbolic link in the file's place is refused, not replaced.
fn write_file(name: &str, bytes: &[u8]) -> io::Result<()> {
    let dir = app_dir().ok_or_else(|| io::Error::other("Cannot find the home folder"))?;
    if let Some(root) = dir.parent() {
        ensure_directory(root)?;
    }
    ensure_directory(&dir)?;
    let target = dir.join(name);
    if std::fs::symlink_metadata(&target).is_ok_and(|m| !m.is_file()) {
        return Err(io::Error::other(format!(
            "{} is not a regular file",
            target.display()
        )));
    }
    let part = dir.join(format!("{name}.next"));
    let _ = std::fs::remove_file(&part);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&part)?
        .write_all(bytes)?;
    std::fs::rename(&part, &target)
}

#[cfg(not(test))]
thread_local! {
    /// Bumped whenever this app writes its settings, so what shows a
    /// choice follows it at once in every window (today's `choices.rs`).
    static CHANGED: nsh_core::prelude::Signal<u64> =
        nsh_core::prelude::Owner::detached().run(|| nsh_core::prelude::signal(0));
}

/// The settings' version: reading it inside a view's closure or an effect
/// makes it run again when a choice changes.
#[cfg(not(test))]
pub fn changed() -> u64 {
    CHANGED.with(|s| s.get())
}

#[cfg(not(test))]
fn bump() {
    CHANGED.with(|s| s.update(|n| *n += 1));
}

// Unit tests run without nsh's reactive runtime: a plain count.
#[cfg(test)]
thread_local! {
    static CHANGED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub fn changed() -> u64 {
    CHANGED.get()
}

#[cfg(test)]
fn bump() {
    CHANGED.set(CHANGED.get() + 1);
}

/// Settings no longer read, taken out of the file the first time Sandhill
/// saves it: the Plots pane's auto-send, its list of plots sent by hand and
/// General's notebook plots switch, which went with the pane (Juanjose,
/// 2026-12-07, question 847). `plotSizing` stays: Export reads its sizes.
const GONE: [&str; 3] = ["consolePlots", "sentConsolePlots", "notebookPlots"];

/// Puts `value` under `key` in the settings, without those [`GONE`].
fn with_setting(all: &mut serde_json::Map<String, Value>, key: &str, value: Value) {
    for gone in GONE {
        all.remove(gone);
    }
    all.insert(key.to_string(), value);
}

fn write_setting(key: &str, value: Value) -> Result<(), String> {
    write_settings([(key, value)])
}

/// Several settings saved together, so that what follows them changes once.
fn write_settings<const N: usize>(values: [(&str, Value); N]) -> Result<(), String> {
    let mut all = read();
    let map = all
        .as_object_mut()
        .ok_or("Cannot read Sandhill's settings")?;
    for (key, value) in values {
        with_setting(map, key, value);
    }
    write_file("gpui.json", all.to_string().as_bytes())
        .map_err(|err| format!("Cannot save Sandhill's settings: {err}"))?;
    bump();
    Ok(())
}

fn write(key: &str, value: Value) {
    if let Err(err) = write_setting(key, value) {
        tracing::warn!("{err}");
    }
}

// ---- What the window reads at start-up ----------------------------------

/// Frosted glass (the default) or a solid window (General's choice); a
/// check can set `SANDHILL_GLASS`.
pub fn glass() -> bool {
    std::env::var("SANDHILL_GLASS")
        .ok()
        .map(|v| v != "0" && v != "off")
        .unwrap_or_else(glass_saved)
}

/// "light", "dark", or `None` to follow the system; a check can set
/// `SANDHILL_APPEARANCE`.
pub fn appearance() -> Option<String> {
    std::env::var("SANDHILL_APPEARANCE")
        .ok()
        .or_else(appearance_saved)
        .filter(|a| a == "light" || a == "dark")
}

/// Whether notebook and Quarto runs also appear in their kernel's Console.
pub(crate) fn notebook_console() -> bool {
    read()["notebookConsole"].as_bool().unwrap_or(false)
}

/// The AI pane's saved message box height, stored under `agent`.
pub(crate) fn agent_input_height() -> Option<f32> {
    read()["inputHeights"]["agent"].as_f64().map(|h| h as f32)
}

pub(crate) fn save_agent_input_height(height: Option<f32>) {
    if crate::checks::folder().is_some() || std::env::var_os("SANDHILL_APPEARANCE").is_some() {
        return;
    }
    let mut heights = read()["inputHeights"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(height) = height {
        heights.insert("agent".into(), json!(height.round()));
    } else {
        heights.remove("agent");
    }
    write("inputHeights", Value::Object(heights));
}

// ---- Devices -----------------------------------------------------------

/// The servers Welcome offers next to this Mac: ssh destinations.
pub fn servers() -> Vec<String> {
    file("servers.json")
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_servers(list: &[String]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(list).map_err(|err| err.to_string())?;
    write_file("servers.json", &bytes)
        .map_err(|err| format!("Cannot save the list of servers: {err}"))
}

/// Per-server automatic connections. Missing entries default to on.
pub fn server_auto_connect() -> BTreeMap<String, bool> {
    serde_json::from_value(read()["serverAutoConnect"].clone()).unwrap_or_default()
}

pub fn save_server_auto_connect(servers: &BTreeMap<String, bool>) {
    write("serverAutoConnect", json!(servers));
}

/// Servers Sandhill was uninstalled from: not reinstalled by an automatic
/// connection.
pub fn server_uninstalled(host: &str) -> bool {
    host != sandhill_link::LOCAL
        && serde_json::from_value::<BTreeSet<String>>(read()["uninstalledServers"].clone())
            .unwrap_or_default()
            .contains(host)
}

pub fn set_server_uninstalled(host: &str, uninstalled: bool) -> Result<(), String> {
    if host == sandhill_link::LOCAL {
        return Ok(());
    }
    let mut remembered: BTreeSet<String> =
        serde_json::from_value(read()["uninstalledServers"].clone()).unwrap_or_default();
    if remembered.contains(host) == uninstalled {
        return Ok(());
    }
    if uninstalled {
        remembered.insert(host.into());
    } else {
        remembered.remove(host);
    }
    write_setting("uninstalledServers", json!(remembered))
}

/// This Mac's names for devices, by host (Juanjose, 2026-11-12).
pub fn device_name(host: &str) -> Option<String> {
    read()["deviceNames"][host]
        .as_str()
        .map(str::to_string)
        .filter(|n| !n.is_empty())
}

/// Names a device; an empty name goes back to the default.
pub fn save_device_name(host: &str, name: &str) {
    let mut names: BTreeMap<String, String> =
        serde_json::from_value(read()["deviceNames"].clone()).unwrap_or_default();
    match name.trim() {
        "" => names.remove(host),
        name => names.insert(host.to_string(), name.to_string()),
    };
    write("deviceNames", json!(names));
}

// ---- Projects ----------------------------------------------------------

/// Pins belong to this Mac, by daemon host and absolute project path.
pub type ProjectPins = BTreeMap<String, BTreeSet<String>>;

pub fn pinned_projects() -> ProjectPins {
    serde_json::from_value(read()["pinnedProjects"].clone()).unwrap_or_default()
}

pub fn save_pinned_projects(pins: &ProjectPins) {
    write("pinnedProjects", json!(pins));
}

type ProjectIcons = BTreeMap<String, BTreeMap<String, String>>;

/// The icon chosen for a project: host → folder → icon path such as
/// `folders/folder-src` (Juanjose, 2026-11-12).
pub fn project_icon(host: &str, path: &str) -> Option<String> {
    read()["projectIcons"][host][path]
        .as_str()
        .map(str::to_string)
}

/// Sets a project's icon; `None` goes back to the default.
pub fn save_project_icon(host: &str, path: &str, icon: Option<&str>) {
    let mut icons: ProjectIcons =
        serde_json::from_value(read()["projectIcons"].clone()).unwrap_or_default();
    let device = icons.entry(host.to_string()).or_default();
    match icon {
        Some(icon) => device.insert(path.to_string(), icon.to_string()),
        None => device.remove(path),
    };
    if device.is_empty() {
        icons.remove(host);
    }
    write("projectIcons", json!(icons));
}

/// Explored tables' folders, which Recent lists as tables (phase 6 lists
/// them; phase 5 only leaves them out of the project groups).
pub fn quick_sessions() -> Vec<String> {
    read()["quickSessions"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// An explored table's kept folder joins Recent's tables, newest first.
pub fn remember_quick_session(path: &str) {
    let mut sessions = quick_sessions();
    sessions.retain(|p| p != path);
    sessions.insert(0, path.to_string());
    sessions.truncate(50);
    write("quickSessions", json!(sessions));
}

/// Recent's Remove on an explored table.
pub fn forget_quick_session(path: &str) {
    let mut sessions = quick_sessions();
    sessions.retain(|p| p != path);
    write("quickSessions", json!(sessions));
}

/// Each project's panes on this Mac (Juanjose, 2026-11-21;
/// `docs/design/guided-analysis-plan.md`): host → folder → panes, as
/// `guide::layout::Panes` writes them.
pub fn project_panes(host: &str, path: &str) -> Value {
    read()["projectPanes"][host][path].clone()
}

pub fn save_project_panes(host: &str, path: &str, panes: Value) {
    let mut all = read()["projectPanes"].clone();
    if !all.is_object() {
        all = json!({});
    }
    if !all[host].is_object() {
        all[host] = json!({});
    }
    all[host][path] = panes;
    write("projectPanes", all);
}

/// Where a Bulk ATAC-seq analysis's Signal tab was left, and whether it
/// was open (`panes/signal`): `{open, place, every}`.
pub fn project_signal(host: &str, path: &str) -> Value {
    read()["projectSignal"][host][path].clone()
}

pub fn save_project_signal(host: &str, path: &str, signal: Value) {
    let mut all = read()["projectSignal"].clone();
    if !all.is_object() {
        all = json!({});
    }
    if !all[host].is_object() {
        all[host] = json!({});
    }
    if all[host][path] == signal {
        return;
    }
    all[host][path] = signal;
    write("projectSignal", all);
}

/// When each version of a conversation was last shown on this Mac
/// (`docs/design/ai-branches-plan.md`), by conversation: a conversation
/// opens on its version shown last.
pub fn versions_shown() -> BTreeMap<String, i64> {
    read()["versionsShown"]
        .as_object()
        .map(|all| {
            all.iter()
                .filter_map(|(id, ms)| Some((id.clone(), ms.as_i64()?)))
                .collect()
        })
        .unwrap_or_default()
}

/// Notes that the version `id` was shown at `ms`, keeping the latest 500.
pub fn save_version_shown(id: &str, ms: i64) {
    let mut all = versions_shown();
    all.insert(id.to_string(), ms);
    while all.len() > 500 {
        let Some(oldest) = all
            .iter()
            .min_by_key(|(_, ms)| **ms)
            .map(|(id, _)| id.clone())
        else {
            break;
        };
        all.remove(&oldest);
    }
    write("versionsShown", json!(all));
}

/// Whether a project's settings were asked about on opening (once each).
pub fn settings_asked(project: &str) -> bool {
    read()["settingsAsked"]
        .as_array()
        .is_some_and(|list| list.iter().any(|p| p.as_str() == Some(project)))
}

pub fn save_settings_asked(project: &str) {
    let mut list: Vec<Value> = read()["settingsAsked"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !list.iter().any(|p| p.as_str() == Some(project)) {
        list.push(json!(project));
    }
    write("settingsAsked", Value::Array(list));
}

// ---- General -----------------------------------------------------------

/// The theme saved: "light", "dark", or `None` to follow the system.
pub fn appearance_saved() -> Option<String> {
    read()["appearance"]
        .as_str()
        .map(str::to_string)
        .filter(|a| a == "light" || a == "dark")
}

/// `None` follows the system again.
pub fn save_appearance(theme: Option<&str>) {
    write(
        "appearance",
        theme.map_or(Value::Null, |theme| json!(theme)),
    );
}

/// Glass as saved (General's switch), whatever a check sets.
pub fn glass_saved() -> bool {
    read()["glass"].as_bool().unwrap_or(true)
}

pub fn save_glass(on: bool) {
    write("glass", json!(on));
}

/// General's See-through at its default: Finder's sidebar, today's glass
/// (Juanjose, 2026-12-01: "Yes, I'd like to have it").
pub const SEE_THROUGH_DEFAULT: u8 = 50;
/// General's See-through at its most see-through; 0 is solid.
pub const SEE_THROUGH_MOST: u8 = 100;

/// How see-through the glass is, as saved (General's slider), 0 (solid,
/// as Glass off) to 100; [`SEE_THROUGH_DEFAULT`] when nothing usable is
/// saved.
pub fn see_through() -> u8 {
    see_through_of(&read()["glassSeeThrough"])
}

fn see_through_of(saved: &Value) -> u8 {
    saved
        .as_f64()
        .filter(|n| n.is_finite())
        .map_or(SEE_THROUGH_DEFAULT, |n| {
            n.round().clamp(0.0, f64::from(SEE_THROUGH_MOST)) as u8
        })
}

pub fn save_see_through(level: u8) {
    write("glassSeeThrough", json!(level.min(SEE_THROUGH_MOST)));
}

/// A part of the project window whose ground is on Liquid Glass or solid,
/// each with its own switch and depth in General (Juanjose, 2026-12-31,
/// `docs/design/liquid-glass-plan.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    /// The left column.
    Left,
    /// The middle and the right column, one sheet under both (Q1729).
    Middle,
}

impl Sheet {
    pub const ALL: [Sheet; 2] = [Sheet::Left, Sheet::Middle];

    /// The names its switch and its depth are saved under.
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Sheet::Left => ("glassLeftOn", "glassLeft"),
            Sheet::Middle => ("glassMiddleOn", "glassMiddle"),
        }
    }
}

/// A sheet as saved: on glass or solid, and how see-through, on the scale of
/// [`see_through`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetGlass {
    pub on: bool,
    pub level: u8,
}

impl Default for SheetGlass {
    fn default() -> Self {
        SheetGlass {
            on: true,
            level: SEE_THROUGH_DEFAULT,
        }
    }
}

/// `sheet` as saved. The left column's depth starts where See-through, the
/// slider before Liquid Glass, was moved to; that one is left as it is, for
/// Macs without the glass.
pub fn sheet_glass(sheet: Sheet) -> SheetGlass {
    let all = read();
    let (on, level) = sheet.keys();
    let level = match (&all[level], sheet) {
        (Value::Null, Sheet::Left) => &all["glassSeeThrough"],
        (level, _) => level,
    };
    SheetGlass {
        on: all[on].as_bool().unwrap_or(true),
        level: see_through_of(level),
    }
}

pub fn save_sheet_on(sheet: Sheet, on: bool) {
    write(sheet.keys().0, json!(on));
}

pub fn save_sheet_level(sheet: Sheet, level: u8) {
    write(sheet.keys().1, json!(level.min(SEE_THROUGH_MOST)));
}

/// How see-through menus, buttons and cards are on Liquid Glass, on the scale
/// of [`see_through`]: one level for all of them.
pub fn glass_floats() -> u8 {
    see_through_of(&read()["glassFloats"])
}

pub fn save_glass_floats(level: u8) {
    write("glassFloats", json!(level.min(SEE_THROUGH_MOST)));
}

/// General's Restore Defaults under Glass: every part as Sandhill comes.
pub fn restore_glass() {
    let usual = json!(SEE_THROUGH_DEFAULT);
    let (left, middle) = (Sheet::Left.keys(), Sheet::Middle.keys());
    if let Err(err) = write_settings([
        (left.0, json!(true)),
        (left.1, usual.clone()),
        (middle.0, json!(true)),
        (middle.1, usual.clone()),
        ("glassFloats", usual),
    ]) {
        tracing::warn!("{err}");
    }
}

/// The choices for every project that General shows, with today's
/// defaults (`app/src/prefs.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct General {
    pub appearance: Option<String>,
    pub notebook_console: bool,
    pub ghost_cells: bool,
    pub follow_agent: bool,
    pub use_pubomixr_for_ai_plots: bool,
    /// Agents suggest sections for the project notes, each as a card with
    /// Add to Notes (Juanjose, 2027-01-01: on by default).
    pub suggest_notes: bool,
    /// A macOS notification when an agent waits or a long turn ends
    /// (Juanjose, 2026-12-13, Q1307: on by default).
    pub agent_notifications: bool,
    pub tree_sort: String,
    pub plot_settings: bool,
    pub column_panel: bool,
}

pub const USE_PUBOMIXR_FOR_AI_PLOTS: &str = "usePubOmixRForAiPlots";
pub const SUGGEST_NOTES: &str = "suggestProjectNotes";
pub const AGENT_NOTIFICATIONS: &str = "agentNotifications";

pub fn general() -> General {
    let all = read();
    General {
        appearance: all["appearance"].as_str().map(str::to_string),
        notebook_console: all["notebookConsole"].as_bool().unwrap_or(false),
        ghost_cells: all["ghostCells"].as_bool().unwrap_or(false),
        use_pubomixr_for_ai_plots: all[USE_PUBOMIXR_FOR_AI_PLOTS].as_bool().unwrap_or(true),
        suggest_notes: all[SUGGEST_NOTES].as_bool().unwrap_or(true),
        follow_agent: all["followAgent"].as_bool().unwrap_or(true),
        agent_notifications: all[AGENT_NOTIFICATIONS].as_bool().unwrap_or(true),
        tree_sort: all["treeSort"].as_str().unwrap_or("name").to_string(),
        plot_settings: all["plotSettingsShown"].as_bool().unwrap_or(true),
        column_panel: all["deColumnStats"].as_bool().unwrap_or(true),
    }
}

/// Saves one of General's on-off choices under its key.
pub fn save_flag(key: &str, on: bool) {
    write(key, json!(on));
}

pub fn save_tree_sort(by: &str) {
    write("treeSort", json!(by));
}

/// Whether long lines wrap in files of `kind` (the editor's Wrap button).
pub fn editor_soft_wrap(kind: &str) -> bool {
    soft_wrap_in(&read()["editorSoftWrap"], kind)
}

fn soft_wrap_in(choices: &Value, kind: &str) -> bool {
    choices[kind]
        .as_bool()
        // Quarto pages wrap by default, as Markdown does (2026-12-04).
        .unwrap_or(matches!(kind, "markdown" | "text" | "quarto"))
}

pub fn save_editor_soft_wrap(kind: &str, on: bool) {
    let mut all = read()["editorSoftWrap"].clone();
    if !all.is_object() {
        all = json!({});
    }
    all[kind] = json!(on);
    write("editorSoftWrap", all);
}

/// The pipes ⇧⌘M can type in R: R's own (the default) and magrittr's, as
/// RStudio's "Use native pipe operator" chooses (Juanjose, 2026-12-04).
pub const R_PIPES: [&str; 2] = ["|>", "%>%"];

/// The pipe ⇧⌘M types in R, General's choice.
pub fn r_pipe() -> &'static str {
    r_pipe_of(&read()["rPipe"])
}

fn r_pipe_of(saved: &Value) -> &'static str {
    R_PIPES
        .into_iter()
        .find(|pipe| saved.as_str() == Some(*pipe))
        .unwrap_or(R_PIPES[0])
}

pub fn save_r_pipe(pipe: &str) {
    write("rPipe", json!(r_pipe_of(&json!(pipe))));
}

/// A project the main window holds (today's `Place`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Place {
    pub host: String,
    pub path: String,
}

/// The main window's projects and the one in front, saved in
/// `gpui-windows.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub tabs: Vec<Place>,
    pub current: Option<Place>,
}

/// The projects open at the last quit and the one in front then: reopened
/// as Sandhill starts, and first in Recent (`crate::last_open`).
pub(crate) fn last_open_places() -> Places {
    file("gpui-windows.json")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|v| merge_windows(windows_from(&v)))
        .unwrap_or_default()
}

/// Bring older lists with several windows into the one main window, in the
/// same order as today's app.
fn merge_windows(windows: Vec<Places>) -> Option<Places> {
    let mut merged = Places::default();
    for window in windows {
        if merged.current.is_none() {
            merged.current = window.current;
        }
        for place in window.tabs {
            if !merged.tabs.contains(&place) {
                merged.tabs.push(place);
            }
        }
    }
    (!merged.tabs.is_empty()).then_some(merged)
}

fn windows_from(v: &Value) -> Vec<Places> {
    v["windows"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|w| {
                    let tabs: Vec<Place> =
                        serde_json::from_value(w["tabs"].clone()).unwrap_or_default();
                    // `current` is a project, or (older files) a device name.
                    let current = match &w["current"] {
                        Value::String(host) => tabs.iter().find(|p| &p.host == host).cloned(),
                        other => serde_json::from_value(other.clone()).ok(),
                    };
                    Places { tabs, current }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Saves the main window's projects, as today's app writes them.
pub fn save_windows(windows: &[Places]) {
    let list: Vec<Value> = windows
        .iter()
        .filter(|w| !w.tabs.is_empty())
        .map(|w| json!({ "tabs": w.tabs, "current": w.current }))
        .collect();
    if let Err(err) = write_file(
        "gpui-windows.json",
        json!({ "windows": list }).to_string().as_bytes(),
    ) {
        tracing::warn!(%err, "could not save the open projects");
    }
}

/// How a text file is coloured, chosen in its editor's action row (Juanjose,
/// 2026-11-14): per device and file on this Mac, as today's
/// `prefs::text_colouring`. `None`: its type's own.
pub fn text_colouring(host: &str, path: &str) -> Option<String> {
    read()["textColourings"][host][path]
        .as_str()
        .map(str::to_string)
}

pub fn save_text_colouring(host: &str, path: &str, choice: Option<&str>) {
    let mut all = read()["textColourings"].clone();
    if !all.is_object() {
        all = json!({});
    }
    if !all[host].is_object() {
        all[host] = json!({});
    }
    if let Some(device) = all[host].as_object_mut() {
        match choice {
            Some(choice) => {
                device.insert(path.to_string(), json!(choice));
            }
            None => {
                device.remove(path);
            }
        }
        if device.is_empty()
            && let Some(all) = all.as_object_mut()
        {
            all.remove(host);
        }
    }
    write("textColourings", all);
}

/// The code font and the two text sizes (Juanjose, 2026-11-18), and
/// whether code is drawn with italic and ligatures (Juanjose, 2026-11-29:
/// "add a switch in setting to enable/disable italic font in syntax
/// highligting, as well as a ligature switch").
#[derive(Clone, Debug, PartialEq)]
pub struct Typography {
    pub code_font: Option<String>,
    pub code_size: f32,
    pub ui_size: f32,
    /// Syntax colouring's italic (argument names, R's `library()`,
    /// Python's import words, Markdown emphasis): off by default
    /// (Juanjose, 2026-11-29: "set both to false for default").
    pub italic: bool,
    /// The code font's ligatures (`->`, `!=`, `|>` drawn as one sign in
    /// fonts that have them): off by default, as `italic`.
    pub ligatures: bool,
}

/// The default Interface and code size: 14 (Juanjose, 2026-11-26; the Text
/// design of `docs/design/look-refresh-plan.md`; 15 before).
pub const DEFAULT_SIZE: f32 = 14.0;
/// The version of the saved `fonts`: 2 since the default became 14, so a
/// 15 saved after that is told from the old default.
const FONTS_VERSION: u64 = 2;
pub const CODE_SIZES: std::ops::RangeInclusive<f32> = 10.0..=24.0;
pub const UI_SIZES: std::ops::RangeInclusive<f32> = 12.0..=18.0;

pub fn typography() -> Typography {
    let all = read();
    let fonts = &all["fonts"];
    // Clamp saved sizes to the range General offers today.
    let size = |key: &str, range: &std::ops::RangeInclusive<f32>| {
        fonts[key]
            .as_f64()
            .map_or(DEFAULT_SIZE, |s| s as f32)
            .clamp(*range.start(), *range.end())
    };
    Typography {
        code_font: fonts["code"]
            .as_str()
            .filter(|f| !f.is_empty())
            .map(str::to_string),
        code_size: size("codeSize", &CODE_SIZES),
        ui_size: size("interfaceSize", &UI_SIZES),
        // Off until General turns them on, also in fonts saved before the
        // switches (Juanjose, 2026-11-29: "set both to false for default").
        italic: fonts["italic"].as_bool().unwrap_or(false),
        ligatures: fonts["ligatures"].as_bool().unwrap_or(false),
    }
}

pub fn save_typography(picked: &Typography) {
    write(
        "fonts",
        json!({
            "code": picked.code_font,
            "codeSize": picked.code_size,
            "interfaceSize": picked.ui_size,
            "italic": picked.italic,
            "ligatures": picked.ligatures,
            "version": FONTS_VERSION,
        }),
    );
}

/// Once, on the first start after the default became 14 (the plan's
/// "After the update"): General saves all three font choices whenever one
/// changes, so a saved 15 can't be told from the old default. A saved
/// Interface or code size of 15 becomes 14, any other is kept, and the
/// file records that this was done (`fonts.version: 2`); from then on a 15
/// chosen on General stays. Called at start-up, before any window reads
/// the sizes.
pub fn move_old_default_sizes() {
    let mut all = read();
    let Some(fonts) = all.get_mut("fonts").and_then(Value::as_object_mut) else {
        // Nothing saved: the sizes are the new default already.
        return;
    };
    if fonts
        .get("version")
        .and_then(Value::as_u64)
        .is_some_and(|v| v >= FONTS_VERSION)
    {
        return;
    }
    for key in ["interfaceSize", "codeSize"] {
        if fonts.get(key).and_then(Value::as_f64) == Some(15.0) {
            fonts.insert(key.into(), json!(DEFAULT_SIZE));
        }
    }
    fonts.insert("version".into(), json!(FONTS_VERSION));
    if let Err(err) = write_file("gpui.json", all.to_string().as_bytes()) {
        tracing::warn!("Cannot save Sandhill's settings: {err}");
    }
}

pub fn file_history_limits() -> sandhill_proto::FileHistoryLimits {
    serde_json::from_value(read()["fileHistoryLimits"].clone()).unwrap_or_default()
}

pub fn save_file_history_limits(limits: sandhill_proto::FileHistoryLimits) {
    write("fileHistoryLimits", json!(limits));
}

// ---- Storage -----------------------------------------------------------

/// The app's own settings files: the only app storage that can be
/// removed (`app/src/prefs.rs`'s `storage_inventory`).
const OWNED: [&str; 3] = ["gpui.json", "gpui-windows.json", "servers.json"];

/// A plain file under no symbolic link, and its size.
fn safe_regular_file(path: &Path) -> Result<u64, String> {
    for ancestor in path.ancestors() {
        match std::fs::symlink_metadata(ancestor) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err("Symbolic links are protected".into());
            }
            _ => {}
        }
    }
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.is_file() {
        Ok(meta.len())
    } else {
        Err("Not a regular file".into())
    }
}

fn measured_bytes(path: &Path) -> Result<u64, String> {
    for ancestor in path.ancestors() {
        if std::fs::symlink_metadata(ancestor)
            .map_err(|error| error.to_string())?
            .file_type()
            .is_symlink()
        {
            return Err("Symbolic links are not followed".into());
        }
    }
    let meta = std::fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if meta.is_file() {
        return Ok(meta.len());
    }
    if !meta.is_dir() {
        return Err("Unsupported app-support entry".into());
    }
    let mut bytes = 0_u64;
    for entry in std::fs::read_dir(path).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        bytes = bytes.saturating_add(measured_bytes(&entry.path())?);
    }
    Ok(bytes)
}

/// This Mac's app storage as Resources and Storage lists it: only the
/// known settings files are removable; anything else in the folder stays
/// visible and protected.
pub fn storage_inventory() -> Value {
    let Some(app) = app_dir() else {
        return json!({
            "entries": [],
            "errors": ["Cannot locate the app settings folder: no home directory"],
        });
    };
    let owned: BTreeSet<PathBuf> = OWNED.iter().map(|n| app.join(n)).collect();
    let mut paths = owned.clone();
    let mut errors = Vec::new();
    if app
        .ancestors()
        .any(|a| std::fs::symlink_metadata(a).is_ok_and(|m| m.file_type().is_symlink()))
    {
        errors.push(format!("Protected symbolic-link path: {}", app.display()));
    } else {
        match std::fs::read_dir(&app) {
            Ok(entries) => {
                for entry in entries {
                    match entry {
                        Ok(entry) => {
                            paths.insert(entry.path());
                        }
                        Err(error) => errors.push(error.to_string()),
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => errors.push(format!("{}: {error}", app.display())),
        }
    }
    let mut entries = Vec::new();
    for path in paths {
        if std::fs::symlink_metadata(&path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
            continue;
        }
        let inspected = safe_regular_file(&path);
        let measured = measured_bytes(&path);
        if let Err(error) = &measured {
            errors.push(format!("{}: size unknown: {error}", path.display()));
        }
        let is_owned = owned.contains(&path);
        let removable = is_owned && inspected.is_ok();
        let reason = if !is_owned {
            Some("Unknown app-support content is protected".to_string())
        } else {
            inspected.as_ref().err().cloned()
        };
        entries.push(json!({
            "id": path.to_string_lossy(), "category": "app_settings",
            "path": path.to_string_lossy(), "bytes": measured.unwrap_or(0),
            "removable": removable, "reason": reason,
        }));
    }
    json!({
        "entries": entries,
        "errors": errors,
        "locations": [{ "label": "App settings", "path": app.to_string_lossy() }],
        "notes": [],
    })
}

/// Removes the app's settings files (Clean with App settings ticked); the
/// app then closes, as today's does.
pub fn clean_storage() -> Value {
    let Some(app) = app_dir() else {
        return json!({
            "success": false, "results": [],
            "errors": ["Cannot locate the app settings folder: no home directory"],
        });
    };
    let mut results = Vec::new();
    let mut errors = Vec::new();
    for name in OWNED {
        let path = app.join(name);
        if std::fs::symlink_metadata(&path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
            continue;
        }
        let result = safe_regular_file(&path)
            .and_then(|_| std::fs::remove_file(&path).map_err(|e| e.to_string()));
        if let Err(error) = &result {
            errors.push(format!("{}: {error}", path.display()));
        }
        results.push(json!({"path": path.to_string_lossy(), "removed": result.is_ok(), "error": result.err()}));
    }
    json!({"success": errors.is_empty(), "results": results, "errors": errors})
}

pub(crate) fn side_preference(key: &str) -> Value {
    read()[key].clone()
}

pub(crate) fn save_side_preference(key: &str, value: Value) {
    if crate::checks::folder().is_none() && std::env::var_os("SANDHILL_APPEARANCE").is_none() {
        write(key, value);
    }
}

/// Saves as [`save_side_preference`] does, but under the check aid too,
/// which otherwise saves nothing: for a check that reopens what was
/// saved, in the test copy's own home (`cellmap keep`).
pub(crate) fn save_side_preference_for_check(key: &str, value: Value) {
    write(key, value);
}

pub(crate) fn agents_off() -> BTreeSet<String> {
    saved_agents_off(&read()["agentsOff"])
}

fn saved_agents_off(value: &Value) -> BTreeSet<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|kind| crate::agents::kind_of(kind).is_some())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn set_agent_off(kind: &str, off: bool) -> Result<(), String> {
    let mut kinds = agents_off();
    if off {
        kinds.insert(kind.to_owned());
    } else {
        kinds.remove(kind);
    }
    write_setting("agentsOff", json!(kinds))
}

pub(crate) fn agent_account(host: &str, kind: &str) -> Option<String> {
    crate::agents::kind_of(kind)?;
    read()["agentAccounts"][host][kind]
        .as_str()
        .map(str::to_owned)
}

pub(crate) fn set_agent_account(
    host: &str,
    kind: &str,
    account: Option<&str>,
) -> Result<(), String> {
    let read = read();
    let mut devices = read["agentAccounts"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let saved = devices.entry(host.to_owned()).or_insert_with(|| json!({}));
    if !saved.is_object() {
        *saved = json!({});
    }
    if let Some(account) = account {
        saved[kind] = json!(account);
    } else if let Some(saved) = saved.as_object_mut() {
        saved.remove(kind);
    }
    write_setting("agentAccounts", json!(devices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plots_panes_settings_go_the_first_time_the_file_is_saved() {
        let mut all = json!({
            "consolePlots": {"local": true},
            "sentConsolePlots": [["local", "s1", "r1:ab"]],
            "notebookPlots": true,
            "plotSizing": {"local": {"/p": {"mode": "fixed", "widthIn": 7.0}}},
            "plotFolder": {"local": {"/p": "/p/figures"}},
            "plotRecipe": true,
        });
        with_setting(all.as_object_mut().unwrap(), "glassSeeThrough", json!(3));
        assert_eq!(
            all,
            json!({
                "plotSizing": {"local": {"/p": {"mode": "fixed", "widthIn": 7.0}}},
                "plotFolder": {"local": {"/p": "/p/figures"}},
                "plotRecipe": true,
                "glassSeeThrough": 3,
            })
        );
    }

    #[test]
    fn agent_settings_keep_supported_choices_from_older_files() {
        assert_eq!(
            saved_agents_off(&json!(["retired-agent", "codex", null])),
            BTreeSet::from(["codex".into()])
        );
    }

    #[test]
    fn the_window_list_reads_as_todays_app_writes_it() {
        let v = json!({"windows": [{"tabs": [{"host": "local", "path": "/a"},
            {"host": "lab", "path": "/b"}], "current": {"host": "lab", "path": "/b"}},
            {"tabs": [{"host": "local", "path": "/c"}], "current": "local"}]});
        let w = windows_from(&v);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].tabs.len(), 2);
        assert_eq!(w[0].current.as_ref().map(|p| p.path.as_str()), Some("/b"));
        assert_eq!(w[1].current.as_ref().map(|p| p.path.as_str()), Some("/c"));
        assert!(windows_from(&json!({})).is_empty());
    }

    #[test]
    fn recent_can_combine_projects_from_multiple_saved_windows() {
        let v = json!({ "windows": [
            { "tabs": [{ "host": "local", "path": "/a" }], "current": "local" },
            { "tabs": [{ "host": "local", "path": "/a" }, { "host": "lab", "path": "/b" }],
              "current": "lab" }
        ] });
        let restored = merge_windows(windows_from(&v)).unwrap();
        assert_eq!(
            restored
                .tabs
                .iter()
                .map(|p| p.path.as_str())
                .collect::<Vec<_>>(),
            ["/a", "/b"]
        );
        assert_eq!(restored.current, Some(restored.tabs[0].clone()));
        assert!(merge_windows(windows_from(&json!({ "windows": [{ "tabs": [] }] }))).is_none());
    }

    /// Runs `f` with `HOME` at a new temporary folder. Tests in this
    /// module share the process's `HOME`, so they run one at a time.
    fn with_home(f: impl FnOnce(&Path)) {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let old = std::env::var_os("HOME");
        // SAFETY: tests that read HOME hold LOCK.
        unsafe { std::env::set_var("HOME", dir.path()) };
        f(dir.path());
        // SAFETY: as above.
        unsafe {
            match old {
                Some(h) => std::env::set_var("HOME", h),
                None => std::env::remove_var("HOME"),
            }
        }
    }

    #[test]
    fn the_saved_projects_come_back_and_nothing_open_saves_nothing() {
        with_home(|_| {
            let (a, b) = (
                Place {
                    host: "local".into(),
                    path: "/a".into(),
                },
                Place {
                    host: "lab".into(),
                    path: "/b".into(),
                },
            );
            let open = Places {
                tabs: vec![a, b.clone()],
                current: Some(b),
            };
            save_windows(std::slice::from_ref(&open));
            assert_eq!(last_open_places(), open);
            // No project open: the list saved is empty, and Recent puts
            // nothing first at the next start.
            save_windows(&[Places::default()]);
            assert_eq!(last_open_places(), Places::default());
        });
    }

    #[test]
    fn writes_keep_keys_this_app_does_not_know_and_use_private_files() {
        with_home(|home| {
            let app = home.join(".sandhill/app");
            std::fs::create_dir_all(&app).unwrap();
            std::fs::write(
                app.join("gpui.json"),
                r#"{"plotRecipe":true,"deviceNames":{"lab":"Lab"}}"#,
            )
            .unwrap();
            save_device_name("local", "Desk");
            save_device_name("lab", "");
            let all = read();
            assert_eq!(all["plotRecipe"], json!(true));
            assert_eq!(all["deviceNames"], json!({"local": "Desk"}));
            assert_eq!(device_name("local").as_deref(), Some("Desk"));
            assert_eq!(device_name("lab"), None);
        });
    }

    #[test]
    fn servers_are_a_pretty_array_and_settings_are_made_from_nothing() {
        with_home(|home| {
            assert!(servers().is_empty());
            save_servers(&["lab".into(), "you@hpc".into()]).unwrap();
            let text = std::fs::read_to_string(home.join(".sandhill/app/servers.json")).unwrap();
            assert!(text.contains("\n"), "pretty-printed");
            assert_eq!(servers(), ["lab", "you@hpc"]);
            use std::os::unix::fs::PermissionsExt as _;
            for made in ["servers.json", ""] {
                let path = home.join(".sandhill/app").join(made);
                let mode = std::fs::metadata(&path).unwrap().permissions().mode();
                let want = if made.is_empty() { 0o700 } else { 0o600 };
                assert_eq!(mode & 0o777, want, "{}", path.display());
            }
            let mut pins = ProjectPins::new();
            pins.entry("local".into()).or_default().insert("/a".into());
            save_pinned_projects(&pins);
            assert_eq!(pinned_projects(), pins);
            save_project_icon("local", "/a", Some("folders/folder-src"));
            assert_eq!(
                project_icon("local", "/a").as_deref(),
                Some("folders/folder-src")
            );
            save_project_icon("local", "/a", None);
            assert_eq!(read()["projectIcons"], json!({}));
        });
    }

    #[test]
    fn a_symbolic_link_is_never_written_through() {
        with_home(|home| {
            let app = home.join(".sandhill/app");
            std::fs::create_dir_all(&app).unwrap();
            let elsewhere = home.join("elsewhere.json");
            std::fs::write(&elsewhere, "{}").unwrap();
            std::os::unix::fs::symlink(&elsewhere, app.join("gpui.json")).unwrap();
            assert!(write_setting("glass", json!(false)).is_err());
            assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "{}");
        });
    }

    #[test]
    fn storage_lists_owned_files_as_removable_and_others_as_protected() {
        with_home(|home| {
            let app = home.join(".sandhill/app");
            std::fs::create_dir_all(&app).unwrap();
            std::fs::write(app.join("gpui.json"), "{}").unwrap();
            std::fs::write(app.join("notes.txt"), "mine").unwrap();
            let inv = storage_inventory();
            let entries = inv["entries"].as_array().unwrap();
            let find = |name: &str| {
                entries
                    .iter()
                    .find(|e| e["path"].as_str().unwrap().ends_with(name))
                    .unwrap()
                    .clone()
            };
            assert_eq!(find("gpui.json")["removable"], json!(true));
            assert_eq!(find("notes.txt")["removable"], json!(false));
            let cleaned = clean_storage();
            assert_eq!(cleaned["success"], json!(true));
            assert!(!app.join("gpui.json").exists());
            assert!(app.join("notes.txt").exists(), "only Sandhill's files go");
        });
    }

    #[test]
    fn general_has_todays_defaults() {
        with_home(|_| {
            let g = general();
            assert!(g.use_pubomixr_for_ai_plots);
            save_flag(USE_PUBOMIXR_FOR_AI_PLOTS, false);
            assert!(!general().use_pubomixr_for_ai_plots);
            assert!(g.suggest_notes);
            save_flag(SUGGEST_NOTES, false);
            assert!(!general().suggest_notes);
            assert!(g.follow_agent && g.plot_settings && g.column_panel);
            assert!(g.agent_notifications);
            save_flag(AGENT_NOTIFICATIONS, false);
            assert!(!general().agent_notifications);
            assert!(!g.ghost_cells && !g.notebook_console);
            assert_eq!(g.tree_sort, "name");
            assert!(editor_soft_wrap("markdown"));
            assert!(!editor_soft_wrap("python"));
            save_editor_soft_wrap("python", true);
            assert!(editor_soft_wrap("python"));
            assert!(glass_saved());
            assert_eq!(see_through(), SEE_THROUGH_DEFAULT);
            assert_eq!(typography().code_size, DEFAULT_SIZE);
        });
    }

    #[test]
    fn see_through_is_saved_and_read_within_its_range() {
        with_home(|_| {
            assert_eq!(see_through(), 50, "Finder's sidebar when nothing is saved");
            save_see_through(80);
            assert_eq!(see_through(), 80);
            save_see_through(0);
            assert_eq!(see_through(), 0);
            save_see_through(250);
            assert_eq!(see_through(), 100, "saved no higher than the most");
            assert!(glass_saved(), "Glass itself stays as it was");
        });
        // What a hand-edited file may hold.
        for (saved, read) in [
            (json!(-20), 0),
            (json!(130), 100),
            (json!(62.6), 63),
            (json!("70"), 50),
            (json!(null), 50),
            (json!(true), 50),
        ] {
            assert_eq!(see_through_of(&saved), read, "{saved}");
        }
    }

    /// The plan's "What was saved is kept" (Juanjose, 2026-12-31).
    #[test]
    fn a_moved_see_through_becomes_the_left_columns_alone() {
        with_home(|_| {
            let usual = SheetGlass::default();
            assert_eq!(Sheet::ALL.map(sheet_glass), [usual, usual]);
            save_see_through(80);
            assert_eq!(
                Sheet::ALL.map(|s| sheet_glass(s).level),
                [80, 50],
                "80 was nearer Clear and still is; the middle was never see-through"
            );
            save_sheet_level(Sheet::Left, 20);
            save_sheet_on(Sheet::Middle, false);
            assert_eq!(
                Sheet::ALL.map(sheet_glass),
                [
                    SheetGlass {
                        on: true,
                        level: 20
                    },
                    SheetGlass {
                        on: false,
                        level: 50
                    },
                ]
            );
            assert_eq!(see_through(), 80, "the old slider's own stays");
            assert_eq!(glass_floats(), 50, "nor do menus follow it");
            save_glass_floats(0);
            assert_eq!(glass_floats(), 0);
            restore_glass();
            assert_eq!(Sheet::ALL.map(sheet_glass), [usual, usual]);
            assert_eq!(glass_floats(), 50);
            save_sheet_level(Sheet::Middle, 250);
            assert_eq!(sheet_glass(Sheet::Middle).level, 100);
            assert!(glass_saved(), "Glass itself stays as it was");
        });
    }

    #[test]
    fn the_pipe_is_rs_own_until_magrittrs_is_chosen() {
        with_home(|_| {
            assert_eq!(r_pipe(), "|>", "R's own pipe when nothing is saved");
            save_r_pipe("%>%");
            assert_eq!(r_pipe(), "%>%");
            save_r_pipe("|>");
            assert_eq!(r_pipe(), "|>");
        });
        // What a hand-edited file may hold.
        for (saved, read) in [
            (json!("%>%"), "%>%"),
            (json!("|>"), "|>"),
            (json!("%in%"), "|>"),
            (json!(true), "|>"),
            (json!(null), "|>"),
        ] {
            assert_eq!(r_pipe_of(&saved), read, "{saved}");
        }
    }

    fn fonts_file(home: &Path, fonts: Value) {
        let app = home.join(".sandhill/app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("gpui.json"), json!({ "fonts": fonts }).to_string()).unwrap();
    }

    #[test]
    fn a_saved_15_moves_to_14_once_and_other_sizes_stay() {
        with_home(|home| {
            // No file: 14 for both.
            move_old_default_sizes();
            assert_eq!(typography().ui_size, 14.0);
            assert_eq!(typography().code_size, 14.0);
            // The old default, saved: each 15 moves, each other size stays.
            fonts_file(home, json!({"interfaceSize": 15, "codeSize": 15}));
            move_old_default_sizes();
            assert_eq!((typography().ui_size, typography().code_size), (14.0, 14.0));
            fonts_file(home, json!({"interfaceSize": 17, "codeSize": 15}));
            move_old_default_sizes();
            assert_eq!((typography().ui_size, typography().code_size), (17.0, 14.0));
            fonts_file(home, json!({"interfaceSize": 15, "codeSize": 12}));
            move_old_default_sizes();
            assert_eq!((typography().ui_size, typography().code_size), (14.0, 12.0));
            assert_eq!(read()["fonts"]["version"], json!(2));
            // 15 chosen on General afterwards stays, start after start.
            save_typography(&Typography {
                code_size: 15.0,
                ui_size: 15.0,
                ..typography()
            });
            move_old_default_sizes();
            move_old_default_sizes();
            assert_eq!((typography().ui_size, typography().code_size), (15.0, 15.0));
        });
    }

    #[test]
    fn italic_and_ligatures_are_off_until_turned_on_and_survive_size_changes() {
        with_home(|home| {
            // Nothing saved, or fonts saved before the switches: both off
            // (Juanjose, 2026-11-29: "set both to false for default").
            assert!(!typography().italic && !typography().ligatures);
            fonts_file(home, json!({"codeSize": 13, "version": 2}));
            assert!(!typography().italic && !typography().ligatures);
            // Each switch is kept apart from the other.
            save_typography(&Typography {
                italic: true,
                ..typography()
            });
            assert!(typography().italic && !typography().ligatures);
            save_typography(&Typography {
                ligatures: true,
                ..typography()
            });
            assert!(typography().italic && typography().ligatures);
            // General saves the whole record when a size or the font
            // changes: the switches stay as they were.
            save_typography(&Typography {
                code_size: 18.0,
                code_font: Some("Menlo".into()),
                ..typography()
            });
            let now = typography();
            assert_eq!(now.code_size, 18.0);
            assert!(now.italic && now.ligatures);
            // The size move at start-up keeps them too.
            move_old_default_sizes();
            assert!(typography().italic && typography().ligatures);
            assert_eq!(read()["fonts"]["italic"], json!(true));
            assert_eq!(read()["fonts"]["ligatures"], json!(true));
            // Turned off again, they read off.
            save_typography(&Typography {
                italic: false,
                ligatures: false,
                ..typography()
            });
            assert!(!typography().italic && !typography().ligatures);
        });
    }
}
